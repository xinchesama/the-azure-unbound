use crate::{
    config::Config,
    eu4_mem::{CountryTable, Image, ScanBuffer, Variables, World},
    log::{Clock, Log},
};
use std::collections::HashMap;
use tau_bridge_api::{CountryFeedback, EngineMode, ProvinceFeedback, RpcCommand, VarWrite};
use tau_core::ShadowEngine;

const SENTINEL_KEY: &str = "TAU_native_active";
const CAMPAIGN_KEYS: [&str; 4] = [
    "TAU_campaign_fp_0", "TAU_campaign_fp_1", "TAU_campaign_fp_2", "TAU_campaign_fp_3",
];
const POP_KEYS: [&str; 15] = [
    "population", "population_show", "pop_tax", "pop_production", "pop_manpower",
    "pop_tax_show", "pop_production_show", "pop_manpower_show", "NE_ec_sol_tier",
    "TAU_pop_sf", "TAU_pop_nm", "TAU_pop_re", "TAU_pop_bg", "TAU_pop_no", "TAU_pop_cl",
];
const UNWRITTEN: i32 = i32::MIN;
const COUNTRY_VAR_COUNT: usize = 4;

pub(crate) struct Bridge {
    image: Image,
    variables: Variables,
    engine: ShadowEngine,
    scan: ScanBuffer,
    province_feedback: Vec<ProvinceFeedback>,
    country_feedback: Vec<CountryFeedback>,
    ui_writes: Vec<VarWrite>,
    world_id: Option<(usize, usize)>,
    init_hours: Option<i32>,
    last_month: Option<i32>,
    prox_cache: Vec<i32>,
    bldg_econ_cache: Vec<Option<u16>>,
    bldg_civic_cache: Vec<Option<u16>>,
    bldg_estate_cache: Vec<Option<u16>>,
    last_pop_sol: Vec<[i32; 15]>,
    last_country: HashMap<u64, [i32; COUNTRY_VAR_COUNT]>,
    prox_phase: u16,
    player_tag: u64,
    player_provs: Vec<u16>,
    player_ui_cursor: usize,
    faulty: bool,
    clock: Clock,
    pub log: Log,
}

impl Bridge {
    pub fn new(image: Image, variables: Variables, config: Config, log: Log) -> Self {
        Self {
            image,
            variables,
            log,
            engine: ShadowEngine::new(config.engine),
            scan: ScanBuffer::default(),
            province_feedback: Vec::new(),
            country_feedback: Vec::new(),
            ui_writes: Vec::with_capacity(560),
            world_id: None,
            init_hours: None,
            last_month: None,
            prox_cache: vec![-1; tau_bridge_api::MAX_PROVINCE_ID],
            bldg_econ_cache: vec![None; tau_bridge_api::MAX_PROVINCE_ID],
            bldg_civic_cache: vec![None; tau_bridge_api::MAX_PROVINCE_ID],
            bldg_estate_cache: vec![None; tau_bridge_api::MAX_PROVINCE_ID],
            last_pop_sol: vec![[UNWRITTEN; 15]; tau_bridge_api::MAX_PROVINCE_ID],
            last_country: HashMap::new(),
            prox_phase: 0,
            player_tag: 0,
            player_provs: Vec::with_capacity(256),
            player_ui_cursor: 0,
            faulty: false,
            clock: Clock::new(),
        }
    }

    pub fn dispatch(&mut self, raw: &str, scope: usize) {
        let Some(command) = RpcCommand::parse(raw) else {
            self.log.line(format_args!("NACK invalid RPC"));
            return;
        };
        match command {
            RpcCommand::Init | RpcCommand::Tick | RpcCommand::Ui { .. } => {
                if self.engine.config.mode == EngineMode::Disabled || self.faulty {
                    return;
                }
                let Some(world) = World::read(&self.image) else {
                    self.log
                        .line(format_args!("NACK {command:?}: invalid world"));
                    return;
                };
                match command {
                    RpcCommand::Init => self.init(&world, scope),
                    RpcCommand::Tick => self.tick(&world, scope),
                    RpcCommand::Ui { province_id } => self.ui(&world, province_id, scope),
                    _ => unreachable!(),
                }
            }
            RpcCommand::Status => {
                let s = self.engine.last_stats();
                self.log.line(format_args!(
                    "STATUS mode={:?} faulty={} date={:04}-{:02}-{:02} provs={} mkts={} pop_k={:.1} avg_sol={:.2} last_compute_us={} max_resid={:.2e}",
                    self.engine.config.mode,
                    self.faulty,
                    s.date.year,
                    s.date.month,
                    s.date.day,
                    s.active_provinces,
                    s.active_markets,
                    s.total_pop_k,
                    s.avg_sol_lower,
                    s.compute_us,
                    s.max_accounting_residual
                ));
            }
            RpcCommand::Unknown => self.log.line(format_args!("NACK unknown RPC")),
            _ => {
                let (ack, resolved_owner, resolved_pid) = if self.faulty {
                    (false, 0, None)
                } else {
                    self.dispatch_policy_command(&command, scope)
                };
                self.log.line(format_args!(
                    "{} {command:?} owner={resolved_owner:#x} pid={resolved_pid:?}",
                    if ack { "ACK" } else { "NACK" }
                ));
            }
        }
    }

    fn init(&mut self, world: &World, scope: usize) {
        if self.world_id == Some(world.identity()) && self.init_hours == Some(world.date.raw_hours)
        {
            return;
        }
        let start = self.clock.stamp();
        if !self.scan.scan(world) {
            self.log
                .line(format_args!("NACK INIT: province scan failed"));
            return;
        }
        self.prox_cache.fill(-1);
        self.bldg_econ_cache.fill(None);
        self.bldg_civic_cache.fill(None);
        self.bldg_estate_cache.fill(None);
        self.last_pop_sol.fill([UNWRITTEN; 15]);
        self.last_country.clear();
        self.refresh_proximity(world, true);
        let scanned = self.clock.stamp();
        let persist = self.engine.config.state_dir.is_some();
        let marker = if persist { read_campaign(world, &mut self.variables) } else { None };
        let restored = marker.is_some_and(|identity| {
            self.engine.try_restore_campaign_snapshot(world.date, &self.scan.inputs, Some(identity))
        });
        self.province_feedback.clear();
        self.country_feedback.clear();
        let stats = if restored {
            self.engine.refresh_feedback(&mut self.province_feedback, &mut self.country_feedback);
            self.engine.last_stats()
        } else {
            let _ = self.engine.init_world(world.date, &self.scan.inputs);
            if persist {
                self.engine.bind_campaign(marker);
            }
            self.engine.compute_initial_snapshot(
                world.date,
                &self.scan.inputs,
                &mut self.province_feedback,
                &mut self.country_feedback,
            )
        };
        let computed = self.clock.stamp();
        self.player_tag = 0;
        if let Some(pid) = world.scope_province(scope) {
            let tag = self.engine.province_owner(pid);
            if tag != 0 {
                self.player_tag = tag;
            }
        }
        self.player_ui_cursor = 0;
        if self.world_id != Some(world.identity())
            || self.last_month != Some(world.date.year_month_key())
        {
            self.last_month = None;
        }
        self.world_id = Some(world.identity());
        self.init_hours = Some(world.date.raw_hours);
        let mut sentinel = false;
        let mut init_fb = 0usize;
        let mut init_ui_provs = 0usize;
        if self.can_write() && self.engine.config.write_gameplay_feedback {
            if let Some(list) = world.province_variables(1) {
                sentinel = self.variables.write(list, SENTINEL_KEY, 1000);
                self.faulty = !sentinel;
                let fingerprint = self.engine.campaign_fingerprint();
                if sentinel && self.engine.config.state_dir.is_some() {
                    apply_writes(
                        &mut self.variables,
                        list,
                        CAMPAIGN_KEYS.into_iter().enumerate().map(|(i, key)| {
                            (key, ((fingerprint >> (16 * i)) & 0xffff) as i32 * 1000)
                        }),
                        &mut self.faulty,
                        &mut self.log,
                    );
                }
            }
            if !self.faulty {
                init_fb = self.apply_feedback(world);
            }
        }
        if self.can_write() {
            for index in 0..self.engine.active_province_ids().len() {
                let pid = self.engine.active_province_ids()[index];
                if self.project(world, pid) > 0 {
                    init_ui_provs += 1;
                }
                if self.faulty {
                    break;
                }
            }
        }
        let end = self.clock.stamp();
        self.log.line(format_args!(
            "INIT mode={:?} date={:04}-{:02}-{:02} provinces={} active={} markets={} scan_us={} compute_us={} total_us={} sentinel={} restored={} fb_writes={init_fb} ui_provs={init_ui_provs} player={:#x}",
            self.engine.config.mode,
            world.date.year,
            world.date.month,
            world.date.day,
            self.scan.inputs.len(),
            stats.active_provinces,
            stats.active_markets,
            self.clock.us(start, scanned),
            self.clock.us(scanned, computed),
            self.clock.us(start, end),
            sentinel,
            restored,
            self.player_tag
        ));
    }

    fn tick(&mut self, world: &World, scope: usize) {
        if self.world_id != Some(world.identity()) {
            self.init(world, scope);
            if self.world_id != Some(world.identity()) || self.faulty {
                return;
            }
        }
        let month = world.date.year_month_key();
        if self.last_month == Some(month) {
            return;
        }
        let start = self.clock.stamp();
        if !self.scan.scan(world) {
            self.log
                .line(format_args!("NACK TICK: province scan failed"));
            return;
        }
        self.refresh_proximity(world, false);
        let scanned = self.clock.stamp();
        self.last_month = Some(month);
        self.province_feedback.clear();
        self.country_feedback.clear();
        let stats = self.engine.step_month(
            world.date,
            &self.scan.inputs,
            &mut self.province_feedback,
            &mut self.country_feedback,
        );
        if let Some(pid) = world.scope_province(scope) {
            let tag = self.engine.province_owner(pid);
            if tag != 0 {
                self.player_tag = tag;
            }
        }
        let computed = self.clock.stamp();
        let feedback = if self.can_write() && self.engine.config.write_gameplay_feedback {
            self.apply_feedback(world)
        } else {
            0
        };
        let wrote_feedback = self.clock.stamp();
        let mut ui_count = 0usize;
        if self.can_write() && self.engine.config.lazy_ui_projection {
            let sel = world.selected_province(&self.image);
            if let Some(id) = sel {
                ui_count += self.project(world, id);
            }
            if !self.faulty && self.player_tag != 0 {
                self.engine.provinces_of_owner(self.player_tag, &mut self.player_provs);
                let n = self.player_provs.len();
                if n > 0 {
                    let batch = n.min(16);
                    for _ in 0..batch {
                        let pid = self.player_provs[self.player_ui_cursor % n];
                        self.player_ui_cursor = (self.player_ui_cursor + 1) % n;
                        if Some(pid) == sel {
                            continue;
                        }
                        ui_count += self.project(world, pid);
                        if self.faulty {
                            break;
                        }
                    }
                }
            }
        }
        if world.date.month == 1 && self.engine.config.state_dir.is_some() && self.can_write() {
            let _ = self.engine.save_default_snapshot();
        }
        let end = self.clock.stamp();
        self.log.line(format_args!(
            "TICK date={:04}-{:02}-{:02} scan_us={} compute_us={} feedback_us={} ui_us={} total_us={} feedback_writes={feedback} ui_writes={ui_count} pop_k={:.1} avg_sol={:.2}",
            world.date.year,
            world.date.month,
            world.date.day,
            self.clock.us(start, scanned),
            self.clock.us(scanned, computed),
            self.clock.us(computed, wrote_feedback),
            self.clock.us(wrote_feedback, end),
            self.clock.us(start, end),
            stats.total_pop_k,
            stats.avg_sol_lower
        ));
    }

    fn ui(&mut self, world: &World, province_id: Option<u16>, scope: usize) {
        if !self.can_write() {
            return;
        }
        if self.world_id != Some(world.identity()) {
            self.init(world, scope);
            if self.world_id != Some(world.identity()) || self.faulty {
                return;
            }
        }
        let start = self.clock.stamp();
        let id = province_id
            .filter(|&id| world.province_variables(id).is_some())
            .or_else(|| world.scope_province(scope))
            .or_else(|| world.selected_province(&self.image));
        if let Some(id) = id {
            let count = self.project(world, id);
            let end = self.clock.stamp();
            self.log.line(format_args!(
                "UI province={id} writes={count} ui_us={} total_us={}",
                self.clock.us(start, end),
                self.clock.us(start, end)
            ));
        } else {
            self.log.line(format_args!("NACK UI: no valid province"));
        }
    }

    /// Samples EU5 `proximity` (0..100, stored as 0..100000 fixed-point) and
    /// real EU4 building bitmasks (`TAU_bldg_econ`, `TAU_bldg_civic`) from
    /// province variables. Full pass on INIT; staggered 1/4 slice per month on
    /// TICK to keep scan overhead < 0.1 ms/month.
    fn refresh_proximity(&mut self, world: &World, full: bool) {
        let phase = self.prox_phase & 3;
        if !full {
            self.prox_phase = self.prox_phase.wrapping_add(1);
        }
        for inp in &mut self.scan.inputs {
            if !inp.is_city {
                continue;
            }
            let pid = inp.province_id;
            let idx = pid as usize;
            if idx >= self.prox_cache.len() {
                continue;
            }
            if full || (pid & 3) == phase {
                if let Some(list) = world.province_variables(pid) {
                    if let Some(val) = self.variables.read(list, "proximity") {
                        self.prox_cache[idx] = if val > 0 { val.min(100_000) } else { -1 };
                    }
                    let econ = self
                        .variables
                        .read(list, "TAU_bldg_econ")
                        .map_or(0, decode_bldg_mask);
                    let civic = self
                        .variables
                        .read(list, "TAU_bldg_civic")
                        .map_or(0, decode_bldg_mask);
                    let estate = self
                        .variables
                        .read(list, "TAU_bldg_estate")
                        .map_or(0, decode_bldg_mask);
                    self.bldg_econ_cache[idx] = Some(econ);
                    self.bldg_civic_cache[idx] = Some(civic);
                    self.bldg_estate_cache[idx] = Some(estate);
                    self.engine.set_province_estate_mask(pid, estate);
                }
            }
            inp.proximity_fp = self.prox_cache[idx];
            inp.bldg_econ = self.bldg_econ_cache[idx];
            inp.bldg_civic = self.bldg_civic_cache[idx];
        }
    }

    fn project(&mut self, world: &World, id: u16) -> usize {
        let Some(list) = world.province_variables(id) else {
            return 0;
        };
        self.engine.project_province_ui(id, &mut self.ui_writes);
        let pop_cache = self.last_pop_sol.get_mut(usize::from(id));
        let mut pop_cache = pop_cache;
        let writes = self.ui_writes.iter().filter_map(|var| {
            if let Some(index) = POP_KEYS.iter().position(|&key| key == var.key) {
                if let Some(cache) = pop_cache.as_deref_mut() {
                    if !changed(&mut cache[index], var.value_fp) {
                        return None;
                    }
                }
            }
            Some((var.key, var.value_fp))
        });
        apply_writes(&mut self.variables, list, writes, &mut self.faulty, &mut self.log)
    }

    fn can_write(&self) -> bool {
        !self.faulty
            && !matches!(
                self.engine.config.mode,
                EngineMode::Disabled | EngineMode::DryRun
            )
    }

    fn dispatch_policy_command(&mut self, command: &RpcCommand, scope: usize) -> (bool, u64, Option<u16>) {
        let world = World::read(&self.image);
        let scope_pid = world.as_ref().and_then(|w| w.scope_province(scope));
        if matches!(
            command,
            RpcCommand::SwitchPm { .. } | RpcCommand::SyncBuildings { .. }
        ) {
            let Some(world) = world else { return (false, 0, None); };
            if self.world_id != Some(world.identity()) && self.engine.config.mode != EngineMode::Disabled {
                self.init(&world, scope);
            }
            if self.world_id != Some(world.identity()) || !self.can_write() {
                return (false, 0, None);
            }
            let explicit_pid = match *command {
                RpcCommand::SwitchPm { province_id, .. }
                | RpcCommand::SyncBuildings { province_id } => province_id,
                _ => unreachable!(),
            };
            let pid = if explicit_pid == 0 { scope_pid } else { Some(explicit_pid) };
            let Some(pid) = pid else { return (false, 0, None); };
            let owner = self.engine.province_owner(pid);
            return (self.apply_province_command(&world, pid, command), owner, Some(pid));
        }
        let scope_owner = scope_pid
            .map(|pid| self.engine.province_owner(pid))
            .unwrap_or(0);
        let ok = match command {
            RpcCommand::SetTax {
                country_tag: 0,
                kind,
                rate_milli,
            } if scope_owner != 0 => self.engine.handle_command(&RpcCommand::SetTax {
                country_tag: scope_owner,
                kind: *kind,
                rate_milli: *rate_milli,
            }),
            RpcCommand::SetTariffPolicy {
                market_id,
                policy,
            } if *market_id == u16::MAX => {
                if scope_owner != 0 {
                    self.engine.set_country_tariff_policy(scope_owner, *policy)
                } else {
                    let n = self.engine.domain_count();
                    for m in 0..n {
                        self.engine.handle_command(&RpcCommand::SetTariffPolicy {
                            market_id: m as u16,
                            policy: *policy,
                        });
                    }
                    n > 0
                }
            }
            RpcCommand::SetSubsidy {
                province_id: 0,
                building_slot,
                amount_milli,
            } if scope_owner != 0 => {
                self.engine
                    .set_country_subsidy(scope_owner, *building_slot, *amount_milli)
            }
            _ => self.engine.handle_command(command),
        };
        (ok, scope_owner, scope_pid)
    }

    fn apply_province_command(&mut self, world: &World, pid: u16, command: &RpcCommand) -> bool {
        let Some(list) = world.province_variables(pid) else { return false; };
        match *command {
            RpcCommand::SwitchPm { building_slot, pm_level, .. } => {
                if !self.engine.handle_command(&RpcCommand::SwitchPm {
                    province_id: pid, building_slot, pm_level,
                }) {
                    return false;
                }
            }
            RpcCommand::SyncBuildings { .. } => {
                let econ = self
                    .variables
                    .read(list, "TAU_bldg_econ")
                    .map_or(0, decode_bldg_mask);
                let civic = self
                    .variables
                    .read(list, "TAU_bldg_civic")
                    .map_or(0, decode_bldg_mask);
                let estate = self
                    .variables
                    .read(list, "TAU_bldg_estate")
                    .map_or(0, decode_bldg_mask);
                let idx = usize::from(pid);
                if idx < self.bldg_econ_cache.len() {
                    self.bldg_econ_cache[idx] = Some(econ);
                    self.bldg_civic_cache[idx] = Some(civic);
                    self.bldg_estate_cache[idx] = Some(estate);
                }
                let Some(feedback) = self.engine.sync_province_buildings_all(pid, econ, civic, estate) else {
                    return false;
                };
                self.write_province_feedback(list, feedback);
                if !self.faulty && world.selected_province(&self.image) == Some(pid) {
                    self.project(world, pid);
                }
                return !self.faulty;
            }
            _ => return false,
        }
        !self.faulty && self.project(world, pid) > 0 && !self.faulty
    }

    fn write_province_feedback(&mut self, list: usize, delta: ProvinceFeedback) -> usize {
        let pop_total = delta.pop_tax_fp.saturating_add(delta.pop_prod_fp).saturating_add(delta.pop_mp_fp);
        let values = [
            pop_total, pop_total, delta.pop_tax_fp, delta.pop_prod_fp, delta.pop_mp_fp,
            delta.pop_tax_fp, delta.pop_prod_fp, delta.pop_mp_fp, i32::from(delta.sol_tier) * 1000,
            delta.pop_classes_fp[0], delta.pop_classes_fp[1], delta.pop_classes_fp[2],
            delta.pop_classes_fp[3], delta.pop_classes_fp[4], delta.pop_classes_fp[5],
        ];
        let cache = &mut self.last_pop_sol[usize::from(delta.province_id)];
        let writes = POP_KEYS.into_iter().zip(values).zip(cache).filter_map(|((key, value), old)| {
            changed(old, value).then_some((key, value))
        });
        let mut count = apply_writes(
            &mut self.variables, list, writes, &mut self.faulty, &mut self.log,
        );
        if self.faulty {
            return count;
        }
        let dev_writes = [
            ("TAU_delta_tax", delta.delta_tax),
            ("TAU_delta_prod", delta.delta_prod),
            ("TAU_delta_mp", delta.delta_mp),
        ].into_iter().filter_map(|(key, value)| {
            (value != 0).then_some((key, i32::from(value) * 1000))
        });
        count += apply_writes(&mut self.variables, list, dev_writes, &mut self.faulty, &mut self.log);
        if delta.mt_dirty && !self.faulty {
            count += apply_writes(&mut self.variables, list, mt_writes(&delta), &mut self.faulty, &mut self.log);
        }
        count
    }

    fn write_country_feedback(&mut self, countries: &CountryTable, delta: &CountryFeedback) -> usize {
        let Some(list) = countries.variables(delta.owner_tag, &self.scan.tags) else {
            return 0;
        };
        apply_writes(
            &mut self.variables,
            list,
            country_writes(delta)
                .into_iter()
                .zip(self.last_country.entry(delta.owner_tag).or_insert([UNWRITTEN; COUNTRY_VAR_COUNT]))
                .filter_map(|((key, value), old)| changed(old, value).then_some((key, value))),
            &mut self.faulty,
            &mut self.log,
        )
    }

    fn apply_feedback(&mut self, world: &World) -> usize {
        let mut count = 0;
        for i in 0..self.province_feedback.len() {
            let delta = self.province_feedback[i];
            if let Some(list) = world.province_variables(delta.province_id) {
                count += self.write_province_feedback(list, delta);
                if self.faulty {
                    return count;
                }
            }
        }
        if !self.country_feedback.is_empty() {
            if let Some(countries) = CountryTable::read(&self.image) {
                for i in 0..self.country_feedback.len() {
                    let delta = self.country_feedback[i];
                    count += self.write_country_feedback(&countries, &delta);
                    if self.faulty {
                        break;
                    }
                }
            }
        }
        count
    }
}

fn changed(old: &mut i32, new: i32) -> bool {
    let previous = std::mem::replace(old, new);
    previous != new
}

fn read_campaign(world: &World, variables: &mut Variables) -> Option<u64> {
    let list = world.province_variables(1)?;
    let mut fingerprint = 0;
    for (index, key) in CAMPAIGN_KEYS.into_iter().enumerate() {
        let value = variables.read(list, key)?;
        if value % 1000 != 0 {
            return None;
        }
        let part = u16::try_from(value / 1000).ok()?;
        fingerprint |= u64::from(part) << (index * 16);
    }
    (fingerprint != 0).then_some(fingerprint)
}

fn decode_bldg_mask(val: i32) -> u16 {
    (f64::from(val) / 1000.0).round().clamp(0.0, 65535.0) as u16
}

fn mt_writes(delta: &ProvinceFeedback) -> [(&'static str, i32); 3] {
    [
        ("TAU_mt_tax_mask", i32::from(delta.mt_tax_mask) * 1000),
        ("TAU_mt_trd_mask", i32::from(delta.mt_trd_mask) * 1000),
        ("TAU_mt_dirty", 1000),
    ]
}

fn apply_writes(
    variables: &mut Variables,
    list: usize,
    writes: impl IntoIterator<Item = (&'static str, i32)>,
    faulty: &mut bool,
    log: &mut Log,
) -> usize {
    let mut count = 0;
    for (key, value) in writes {
        if !variables.write(list, key, value) {
            *faulty = true;
            log.line(format_args!(
                "NACK native SetVariable fault at {key}; bridge disabled"
            ));
            break;
        }
        count += 1;
    }
    count
}

fn country_writes(delta: &CountryFeedback) -> [(&'static str, i32); COUNTRY_VAR_COUNT] {
    [
        ("NE_ec_net_tax", delta.net_tax_fp),
        ("NE_ec_tax_total", delta.tax_total_fp),
        ("NE_ec_tariff", delta.tariff_fp),
        ("NE_ec_subsidy", delta.subsidy_fp),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn feedback_keys_encode_fixed_point_and_publish_dirty_last() {
        let writes: Vec<_> = mt_writes(&ProvinceFeedback {
            mt_tax_mask: 255,
            mt_trd_mask: 63,
            infra_road: 3,
            ..ProvinceFeedback::default()
        })
        .into_iter()
        .collect();
        assert_eq!(writes, vec![
            ("TAU_mt_tax_mask", 255_000),
            ("TAU_mt_trd_mask", 63_000),
            ("TAU_mt_dirty", 1000),
        ]);
        assert!(POP_KEYS.contains(&"TAU_pop_sf"));
        assert!(POP_KEYS.contains(&"TAU_pop_nm"));
        assert!(POP_KEYS.contains(&"TAU_pop_re"));
        assert!(POP_KEYS.contains(&"TAU_pop_bg"));
        assert!(POP_KEYS.contains(&"TAU_pop_no"));
        assert!(POP_KEYS.contains(&"TAU_pop_cl"));
        assert!(writes.iter().all(|(k, _)| !k.starts_with("NE_ec_infra_")));
        assert!(writes.iter().all(|(k, _)| !matches!(
            *k,
            "TAU_mt_mp_mask"
                | "TAU_mt_slr_mask"
                | "TAU_mt_adm_tier"
                | "TAU_crisis_mask"
                | "TAU_priv_build_cmd"
                | "TAU_state_build_cmd"
        )));
        assert_eq!(writes.last(), Some(&("TAU_mt_dirty", 1000)));

        assert_eq!(decode_bldg_mask(-5000), 0);
        assert_eq!(decode_bldg_mask(0), 0);
        assert_eq!(decode_bldg_mask(13_499), 13);
        assert_eq!(decode_bldg_mask(13_500), 14);
        assert_eq!(decode_bldg_mask(90_000_000), 65535);

        let country = CountryFeedback {
            net_tax_fp: 12_345,
            tax_total_fp: 23_456,
            tariff_fp: 3_456,
            subsidy_fp: 1_234,
            ..CountryFeedback::default()
        };
        let vars: HashMap<_, _> = country_writes(&country).into_iter().collect();
        assert_eq!(vars.len(), COUNTRY_VAR_COUNT);
        assert_eq!(vars["NE_ec_net_tax"], 12_345);
        assert_eq!(vars["NE_ec_tax_total"], 23_456);
        assert_eq!(vars["NE_ec_tariff"], 3_456);
        assert_eq!(vars["NE_ec_subsidy"], 1_234);
        assert!(vars.keys().all(|k| !k.starts_with("ne_ec_c_")
            && !k.starts_with("NE_ec_estate_")
            && !matches!(
                *k,
                "TAU_mil_supply_tier"
                    | "TAU_est_stance"
                    | "NE_ec_admin"
                    | "NE_ec_radical"
                    | "NE_ec_loyalist"
                    | "NE_ec_manpower_pool"
            )));

        let mut cached = UNWRITTEN;
        assert!(changed(&mut cached, 0));
        assert!(!changed(&mut cached, 0));
        assert!(changed(&mut cached, 1000));
    }
}
