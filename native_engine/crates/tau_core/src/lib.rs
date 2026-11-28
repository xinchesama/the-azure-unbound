//! `tau_core` — Shadow Rust Economy & Victoria 3 simulation engine.
//!
//! Pure `std` (the only dependency is the local `tau_bridge_api` data-contract
//! crate).  All heavy state lives in dense preallocated SoA buffers so the
//! monthly hot loop performs zero heap allocations.

mod json;
pub mod mt_econ;
mod params;
mod persist;
mod topology;
mod ui_keys;
mod ui_project;
mod world;

use mt_econ::world::MtWorld;
use params::*;
use persist::PersistError;
use std::hash::RandomState;
use std::path::{Path, PathBuf};
use tau_bridge_api::{
    CountryFeedback, EngineConfig, EngineMode, Eu4Date, ProvinceFeedback, ProvinceInput, RpcCommand,
    TickStats, VarWrite,
};
use topology::Topology;
use world::World;

pub struct ShadowEngine {
    /// Public for the WinMM bridge; its exact signature is part of the Phase 1B contract.
    pub config: EngineConfig,
    pub(crate) world: World,
    pub(crate) mt_world: MtWorld,
    pub(crate) last_stats: TickStats,
    pub(crate) last_date: Eu4Date,
}

impl ShadowEngine {
    pub fn new(config: EngineConfig) -> Self {
        let topology = Topology::load(config.data_dir.as_deref());
        let mt_world = MtWorld::new(&topology);
        let world = World::new(topology);
        Self {
            config,
            world,
            mt_world,
            last_stats: TickStats::default(),
            last_date: Eu4Date::default(),
        }
    }

    pub fn mt_world(&self) -> &MtWorld {
        &self.mt_world
    }

    pub fn init_world(&mut self, date: Eu4Date, inputs: &[ProvinceInput]) -> TickStats {
        self.last_date = date;
        if self.config.mode == EngineMode::MtEcon {
            self.mt_world.init(date, inputs);
            self.last_stats = TickStats {
                date: self.mt_world.last_date,
                active_provinces: self.mt_world.active_indices.len() as u32,
                active_markets: self.mt_world.sectors.len() as u32,
                max_accounting_residual: self
                    .mt_world
                    .max_goods_residual
                    .max(self.mt_world.max_money_residual),
                total_pop_k: self.mt_world.total_pop_k(),
                avg_sol_lower: self.mt_world.avg_fill_lifec() * 10.0,
                ..TickStats::default()
            };
            return self.last_stats;
        }
        self.world.init(date, inputs);
        self.last_stats = TickStats {
            date,
            active_provinces: self.world.active_provs.len() as u32,
            active_markets: self.world.num_domains as u32,
            max_accounting_residual: self.world.max_residual,
            total_pop_k: self.world.total_pop(),
            ..TickStats::default()
        };
        self.last_stats
    }

    pub fn compute_initial_snapshot(
        &mut self,
        date: Eu4Date,
        inputs: &[ProvinceInput],
        prov_feedback: &mut Vec<ProvinceFeedback>,
        country_feedback: &mut Vec<CountryFeedback>,
    ) -> TickStats {
        self.last_date = date;
        if self.config.mode == EngineMode::MtEcon {
            self.last_stats = self.mt_world.compute_initial_snapshot(
                date,
                inputs,
                prov_feedback,
                country_feedback,
                &self.config,
            );
            return self.last_stats;
        }
        self.last_stats = self.world.compute_initial_snapshot(
            date,
            inputs,
            prov_feedback,
            country_feedback,
            &self.config,
        );
        self.last_stats
    }

    pub fn step_month(
        &mut self,
        date: Eu4Date,
        inputs: &[ProvinceInput],
        prov_feedback: &mut Vec<ProvinceFeedback>,
        country_feedback: &mut Vec<CountryFeedback>,
    ) -> TickStats {
        self.last_date = date;
        if self.config.mode == EngineMode::MtEcon {
            self.last_stats = self.mt_world.step_month(
                date,
                inputs,
                prov_feedback,
                country_feedback,
                &self.config,
            );
            return self.last_stats;
        }
        self.last_stats = self
            .world
            .step(date, inputs, prov_feedback, country_feedback, &self.config);
        self.last_stats
    }

    pub fn project_province_ui(&self, province_id: u16, out: &mut Vec<VarWrite>) {
        if self.config.mode == EngineMode::MtEcon {
            self.mt_world.project_province_ui(province_id, out);
            return;
        }
        ui_project::project(&self.world, self.config.mode, province_id, out);
    }

    pub fn active_province_ids(&self) -> &[u16] {
        if self.config.mode == EngineMode::MtEcon {
            return &self.mt_world.active_pids;
        }
        &self.world.active_provs
    }

    pub fn campaign_fingerprint(&self) -> u64 {
        if self.config.mode == EngineMode::MtEcon {
            return self.mt_world.campaign_fingerprint;
        }
        self.world.campaign_fingerprint
    }

    /// Bind a live campaign to its EU4 save marker. A fresh game gets its own
    /// identity even when its opening owner map matches another campaign.
    pub fn bind_campaign(&mut self, marker: Option<u64>) {
        use std::hash::BuildHasher;
        if self.config.mode == EngineMode::MtEcon {
            self.mt_world.campaign_fingerprint = marker.unwrap_or_else(|| {
                RandomState::new()
                    .hash_one(self.mt_world.campaign_fingerprint)
                    .max(1)
            });
            return;
        }
        self.world.campaign_fingerprint = marker.unwrap_or_else(|| {
            RandomState::new().hash_one(self.world.campaign_fingerprint).max(1)
        });
    }

    pub fn refresh_feedback(
        &mut self,
        provinces: &mut Vec<ProvinceFeedback>,
        countries: &mut Vec<CountryFeedback>,
    ) {
        if self.config.mode == EngineMode::MtEcon {
            self.mt_world
                .emit_feedback(provinces, countries, &self.config, true);
            return;
        }
        self.world.refresh_feedback(self.last_date, self.config.mode, provinces, countries);
    }

    pub fn set_province_estate_mask(&mut self, province_id: u16, estate: u16) {
        self.mt_world.set_province_estate_mask(province_id, estate);
    }

    pub fn sync_province_buildings(
        &mut self,
        province_id: u16,
        econ: u16,
        civic: u16,
    ) -> Option<ProvinceFeedback> {
        self.sync_province_buildings_all(province_id, econ, civic, 0)
    }

    pub fn sync_province_buildings_all(
        &mut self,
        province_id: u16,
        econ: u16,
        civic: u16,
        estate: u16,
    ) -> Option<ProvinceFeedback> {
        match self.config.mode {
            EngineMode::MtEcon => self
                .mt_world
                .sync_province_buildings(province_id, econ, civic, estate),
            EngineMode::Vic3 => self.world.sync_province_buildings(province_id, econ, civic),
            _ => None,
        }
    }

    pub fn provinces_of_owner(&self, owner_tag: u64, out: &mut Vec<u16>) {
        out.clear();
        if owner_tag == 0 {
            return;
        }
        if self.config.mode == EngineMode::MtEcon {
            for &idx in &self.mt_world.active_indices {
                if self.mt_world.owner[idx] == owner_tag {
                    out.push(self.mt_world.geo.provs[idx].pid);
                }
            }
            return;
        }
        for &pid in &self.world.active_provs {
            if self.world.owner[pid as usize] == owner_tag {
                out.push(pid);
            }
        }
    }

    pub fn handle_command(&mut self, cmd: &RpcCommand) -> bool {
        match cmd {
            RpcCommand::Init
            | RpcCommand::Tick
            | RpcCommand::Ui { .. }
            | RpcCommand::SyncBuildings { .. }
            | RpcCommand::Status => true,
            RpcCommand::SetMode(mode) => {
                self.set_mode(*mode);
                true
            }
            RpcCommand::SetTax {
                country_tag,
                kind,
                rate_milli,
            } => {
                let k = *kind as usize;
                if k >= NUM_TAX_KINDS {
                    return false;
                }
                let rate = clamp(*rate_milli as f64 / 1000.0, 0.0, TAX_MAX);
                if *country_tag != 0 {
                    if !self.world.manual_tax_tags.contains(country_tag) {
                        self.world.manual_tax_tags.push(*country_tag);
                    }
                    if let Some(entry) = self
                        .world
                        .country_tax_overrides
                        .iter_mut()
                        .find(|(t, _)| *t == *country_tag)
                    {
                        entry.1 = rate;
                    } else if self.world.country_tax_overrides.len() < 512 {
                        self.world.country_tax_overrides.push((*country_tag, rate));
                    }
                } else {
                    for rates in self.world.dom_tax_rate.iter_mut() {
                        rates[k] = rate;
                    }
                }
                if k == 0 {
                    self.world.sync_prov_tax_rates();
                }
                true
            }
            RpcCommand::SetTariffPolicy { market_id, policy } => {
                let d = *market_id as usize;
                if d >= self.world.num_domains || *policy > 2 {
                    return false;
                }
                self.world.dom_policy[d] = *policy;
                self.world.manual_policy_doms[d] = true;
                true
            }
            RpcCommand::SwitchPm {
                province_id,
                building_slot,
                pm_level,
            } => {
                let i = *province_id as usize;
                let b = *building_slot as usize;
                if i >= self.world.pm.len() || b >= NUM_BUILDINGS || *pm_level > 2 {
                    return false;
                }
                if !self.world.active[i] {
                    return false;
                }
                self.world.pm[i][b] = *pm_level;
                true
            }
            RpcCommand::SetSubsidy {
                province_id,
                building_slot,
                amount_milli,
            } => {
                let i = *province_id as usize;
                let b = *building_slot as usize;
                if i >= self.world.subsidy.len() || b >= NUM_BUILDINGS {
                    return false;
                }
                if !self.world.active[i] {
                    return false;
                }
                let amt = *amount_milli as f64 / 1000.0;
                self.world.subsidy[i][b] = amt;
                if amt > 0.0 { self.world.any_subsidy = true; }
                true
            }
            RpcCommand::SaveSnapshot => self.save_snapshot(self.default_snapshot_path()).is_ok(),
            RpcCommand::Unknown => false,
        }
    }

    // -------------------------------------------------------------- helpers
    pub fn last_stats(&self) -> TickStats {
        self.last_stats
    }

    pub fn set_mode(&mut self, mode: EngineMode) {
        self.config.mode = mode;
    }

    pub fn province_owner(&self, province_id: u16) -> u64 {
        if self.config.mode == EngineMode::MtEcon {
            return self
                .mt_world
                .geo
                .index_of(province_id)
                .map_or(0, |idx| self.mt_world.owner[idx]);
        }
        let i = province_id as usize;
        if i < self.world.owner.len() {
            self.world.owner[i]
        } else {
            0
        }
    }

    pub fn set_country_tariff_policy(&mut self, owner_tag: u64, policy: u8) -> bool {
        if owner_tag == 0 || policy > 2 {
            return false;
        }
        let mut touched = false;
        for &pid in &self.world.active_provs {
            let i = pid as usize;
            if self.world.owner[i] == owner_tag {
                let d = self.world.domain[i] as usize;
                if d < self.world.num_domains {
                    self.world.dom_policy[d] = policy;
                    self.world.manual_policy_doms[d] = true;
                    touched = true;
                }
            }
        }
        touched
    }

    pub fn set_country_subsidy(&mut self, owner_tag: u64, building_slot: u8, amount_milli: i32) -> bool {
        let b = building_slot as usize;
        if owner_tag == 0 || b >= NUM_BUILDINGS {
            return false;
        }
        let amt = (amount_milli as f64 / 1000.0).max(0.0);
        let mut touched = false;
        for &pid in &self.world.active_provs {
            let i = pid as usize;
            if self.world.owner[i] == owner_tag {
                self.world.subsidy[i][b] = amt;
                touched = true;
            }
        }
        touched
    }

    pub fn migration_residual(&self) -> f64 {
        self.world.migration_residual
    }

    pub fn mapped_province_ids(&self) -> Vec<u16> {
        self.world.topology.mapped_province_ids()
    }

    pub fn domain_count(&self) -> usize {
        self.world.num_domains
    }

    pub fn trade_edges(&self) -> &[(u16, u16)] {
        &self.world.topology.trade_edges
    }

    pub fn snapshot_bytes(&self) -> Vec<u8> {
        if self.config.mode == EngineMode::MtEcon {
            return mt_econ::persist::to_bytes_v6(&self.mt_world);
        }
        persist::to_bytes(&self.world, self.config.mode, self.last_date)
    }

    pub fn restore_snapshot_bytes(&mut self, bytes: &[u8]) -> Result<(), PersistError> {
        if bytes.len() >= 8
            && &bytes[0..4] == b"TAUS"
            && u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]])
                == mt_econ::persist::TAUS_V6_VERSION
        {
            let mut probe = MtWorld::new(&self.world.topology);
            let date = mt_econ::persist::from_bytes_v6(&mut probe, bytes)?;
            self.mt_world = probe;
            self.config.mode = EngineMode::MtEcon;
            self.last_date = date;
            self.last_stats = TickStats {
                date,
                active_provinces: self.mt_world.active_indices.len() as u32,
                active_markets: self.mt_world.sectors.len() as u32,
                max_accounting_residual: self
                    .mt_world
                    .max_goods_residual
                    .max(self.mt_world.max_money_residual),
                total_pop_k: self.mt_world.total_pop_k(),
                avg_sol_lower: self.mt_world.avg_fill_lifec() * 10.0,
                ..TickStats::default()
            };
            return Ok(());
        }
        let mut probe = World::new(self.world.topology.clone());
        let (mode, date) = persist::from_bytes(&mut probe, bytes)?;
        self.world = probe;
        self.config.mode = mode;
        self.last_date = date;
        self.last_stats = TickStats {
            date,
            active_provinces: self.world.active_provs.len() as u32,
            active_markets: self.world.num_domains as u32,
            ..TickStats::default()
        };
        Ok(())
    }

    pub fn save_snapshot(&self, path: impl AsRef<Path>) -> Result<(), PersistError> {
        persist::write_file(path, &self.snapshot_bytes())
    }

    pub fn load_snapshot(&mut self, path: impl AsRef<Path>) -> Result<(), PersistError> {
        let bytes = persist::read_file(path)?;
        self.restore_snapshot_bytes(&bytes)
    }

    pub fn save_default_snapshot(&self) -> bool {
        self.save_snapshot(self.default_snapshot_path()).is_ok()
    }

    pub fn try_restore_matching_snapshot(&mut self, date: Eu4Date) -> bool {
        self.try_restore_campaign_snapshot(date, &[], None)
    }

    /// Match the save month, live owner map, and initial campaign identity.
    pub fn try_restore_campaign_snapshot(
        &mut self,
        date: Eu4Date,
        inputs: &[ProvinceInput],
        campaign: Option<u64>,
    ) -> bool {
        if self.config.mode == EngineMode::MtEcon {
            let observed = self.mt_world.input_ownership_fingerprint(inputs);
            let expected = campaign.unwrap_or(observed);
            let path = self.snapshot_path(expected);
            let legacy = self.snapshot_path(0);
            let Ok(bytes) = persist::read_file(&path).or_else(|_| persist::read_file(legacy))
            else {
                return false;
            };
            let mut probe = MtWorld::new(&self.world.topology);
            let Ok(saved_date) = mt_econ::persist::from_bytes_v6(&mut probe, &bytes) else {
                return false;
            };
            if saved_date.year_month_key() != date.year_month_key()
                || probe.campaign_fingerprint != expected
                || probe.compute_ownership_fingerprint() != observed
            {
                return false;
            }
            self.mt_world = probe;
            self.last_date = saved_date;
            self.last_stats = TickStats {
                date: saved_date,
                active_provinces: self.mt_world.active_indices.len() as u32,
                active_markets: self.mt_world.sectors.len() as u32,
                max_accounting_residual: self
                    .mt_world
                    .max_goods_residual
                    .max(self.mt_world.max_money_residual),
                total_pop_k: self.mt_world.total_pop_k(),
                avg_sol_lower: self.mt_world.avg_fill_lifec() * 10.0,
                ..TickStats::default()
            };
            return true;
        }
        let observed = self.world.input_ownership_fingerprint(inputs);
        let expected = campaign.unwrap_or(observed);
        let path = self.snapshot_path(expected);
        let legacy = self.snapshot_path(0);
        let Ok(bytes) = persist::read_file(&path).or_else(|_| persist::read_file(legacy)) else {
            return false;
        };
        let mut probe = World::new(self.world.topology.clone());
        let Ok((mode, saved_date)) = persist::from_bytes(&mut probe, &bytes) else {
            return false;
        };
        if saved_date.year_month_key() != date.year_month_key()
            || probe.campaign_fingerprint != expected
            || probe.ownership_fingerprint() != observed
        {
            return false;
        }
        // Refresh the country-table slots from the live save without changing the initial identity.
        probe.refresh_input_owners(inputs);
        self.world = probe;
        self.config.mode = mode;
        self.last_date = saved_date;
        self.last_stats = TickStats {
            date: saved_date,
            active_provinces: self.world.active_provs.len() as u32,
            active_markets: self.world.num_domains as u32,
            max_accounting_residual: self.world.max_residual,
            total_pop_k: self.world.total_pop(),
            ..TickStats::default()
        };
        true
    }

    pub fn default_snapshot_path(&self) -> PathBuf {
        self.snapshot_path(self.campaign_fingerprint())
    }

    fn snapshot_path(&self, fingerprint: u64) -> PathBuf {
        let name = if fingerprint == 0 {
            "shadow_engine.taus".to_owned()
        } else {
            format!("shadow_engine_{fingerprint:016x}.taus")
        };
        Path::new(self.config.state_dir.as_deref().unwrap_or("")).join(name)
    }

    /// Cheap invariant audit used by the integration tests.
    pub fn validate_state(&self) -> Option<&'static str> {
        if self.config.mode == EngineMode::MtEcon {
            return self.mt_world.validate_state();
        }
        let w = &self.world;
        for &pid in &w.active_provs {
            let i = pid as usize;
            for t in 0..NUM_TIERS {
                if !w.pop[i][t].is_finite() || w.pop[i][t] < 0.0 {
                    return Some("population");
                }
                if !w.sol_eff[i][t].is_finite() || !w.sol[i][t].is_finite() {
                    return Some("sol");
                }
                for g in 0..NUM_GOODS {
                    if !w.sat[i][t][g].is_finite() {
                        return Some("satisfaction");
                    }
                }
            }
        }
        for d in 0..w.num_domains {
            for g in 0..NUM_GOODS {
                let p = w.dom_price[d][g];
                if !p.is_finite() || p < PRICE_HARD_MIN - 1e-9 || p > PRICE_HARD_MAX + 1e-9 {
                    return Some("price");
                }
                if !w.dom_stock[d][g].is_finite() || w.dom_stock[d][g] < -1e-6 {
                    return Some("stock");
                }
            }
        }
        if !w.max_residual.is_finite() || w.max_residual >= 1e-6 {
            return Some("accounting_residual");
        }
        if !w.migration_residual.is_finite() || w.migration_residual >= 1e-6 {
            return Some("migration_residual");
        }
        None
    }
}

pub use params::{NUM_GOODS, NUM_TIERS};
pub use topology::DomainMeta;
