//! Compact binary sidecar persistence (`TAUS` magic, writes version 4; compatible with v1..=v5).
//!
//! Pure `std`; fixed-width little-endian layout, no serde / no external crate.
//! Snapshots are byte-for-byte comparable, which the round-trip test relies on.

use crate::world::World;
use std::fmt;
use std::path::Path;
use tau_bridge_api::{EngineMode, Eu4Date, MAX_PROVINCE_ID};

const MAGIC: [u8; 4] = *b"TAUS";
const VERSION: u32 = 4;
const MAX_READ_VERSION: u32 = 5;

#[derive(Debug)]
pub enum PersistError {
    Io(std::io::Error),
    BadMagic,
    UnsupportedVersion(u32),
    Truncated,
    TopologyMismatch,
}

impl fmt::Display for PersistError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "snapshot I/O error: {e}"),
            Self::BadMagic => write!(f, "snapshot magic is not TAUS"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported snapshot version {v}"),
            Self::Truncated => write!(f, "snapshot is truncated"),
            Self::TopologyMismatch => write!(f, "snapshot topology does not match current world"),
        }
    }
}

impl std::error::Error for PersistError {}

impl From<std::io::Error> for PersistError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

struct Sink {
    buf: Vec<u8>,
}

impl Sink {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(4_000_000),
        }
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn u16(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn u32(&mut self, v: u32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn i32(&mut self, v: i32) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn u64(&mut self, v: u64) {
        self.buf.extend_from_slice(&v.to_le_bytes());
    }
    fn f64(&mut self, v: f64) {
        self.u64(v.to_bits());
    }
    fn u8s(&mut self, s: &[u8]) {
        self.buf.extend_from_slice(s);
    }
    fn u16s(&mut self, s: &[u16]) {
        for &v in s {
            self.u16(v);
        }
    }
    fn u64s(&mut self, s: &[u64]) {
        for &v in s {
            self.u64(v);
        }
    }
    fn f64s(&mut self, s: &[f64]) {
        for &v in s {
            self.f64(v);
        }
    }
    fn zeros_f64(&mut self, count: usize) {
        self.buf.resize(self.buf.len() + count * 8, 0);
    }
    fn f64_3s(&mut self, s: &[[f64; 3]]) {
        for a in s {
            self.f64s(a);
        }
    }
    fn f64_8s(&mut self, s: &[[f64; 8]]) {
        for a in s {
            self.f64s(a);
        }
    }
    fn f64_3x8s(&mut self, s: &[[[f64; 8]; 3]]) {
        for a in s {
            self.f64_8s(a);
        }
    }
    fn u8_3s(&mut self, s: &[[u8; 3]]) {
        for a in s {
            self.u8s(a);
        }
    }
    fn u8_8s(&mut self, s: &[[u8; 8]]) {
        for a in s {
            self.u8s(a);
        }
    }
}

struct Src<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Src<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Result<&'a [u8], PersistError> {
        let end = self.pos.checked_add(n).ok_or(PersistError::Truncated)?;
        let s = self.buf.get(self.pos..end).ok_or(PersistError::Truncated)?;
        self.pos = end;
        Ok(s)
    }
    fn skip(&mut self, n: usize) -> Result<(), PersistError> {
        let _ = self.take(n)?;
        Ok(())
    }
    fn u8(&mut self) -> Result<u8, PersistError> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, PersistError> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, PersistError> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn i32(&mut self) -> Result<i32, PersistError> {
        Ok(self.u32()? as i32)
    }
    fn u64(&mut self) -> Result<u64, PersistError> {
        let b = self.take(8)?;
        Ok(u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }
    fn f64(&mut self) -> Result<f64, PersistError> {
        Ok(f64::from_bits(self.u64()?))
    }
    fn u8s(&mut self, out: &mut [u8]) -> Result<(), PersistError> {
        let n = out.len();
        out.copy_from_slice(self.take(n)?);
        Ok(())
    }
    fn u16s(&mut self, out: &mut [u16]) -> Result<(), PersistError> {
        for v in out {
            *v = self.u16()?;
        }
        Ok(())
    }
    fn u64s(&mut self, out: &mut [u64]) -> Result<(), PersistError> {
        for v in out {
            *v = self.u64()?;
        }
        Ok(())
    }
    fn f64s(&mut self, out: &mut [f64]) -> Result<(), PersistError> {
        for v in out {
            *v = self.f64()?;
        }
        Ok(())
    }
    fn f64_3s(&mut self, out: &mut [[f64; 3]]) -> Result<(), PersistError> {
        for a in out {
            self.f64s(a)?;
        }
        Ok(())
    }
    fn f64_8s(&mut self, out: &mut [[f64; 8]]) -> Result<(), PersistError> {
        for a in out {
            self.f64s(a)?;
        }
        Ok(())
    }
    fn f64_3x8s(&mut self, out: &mut [[[f64; 8]; 3]]) -> Result<(), PersistError> {
        for a in out {
            self.f64_8s(a)?;
        }
        Ok(())
    }
    fn u8_3s(&mut self, out: &mut [[u8; 3]]) -> Result<(), PersistError> {
        for a in out {
            self.u8s(a)?;
        }
        Ok(())
    }
    fn u8_8s(&mut self, out: &mut [[u8; 8]]) -> Result<(), PersistError> {
        for a in out {
            self.u8s(a)?;
        }
        Ok(())
    }
}

pub(crate) fn to_bytes(w: &World, mode: EngineMode, date: Eu4Date) -> Vec<u8> {
    let mut o = Sink::new();
    o.u8s(&MAGIC);
    o.u32(VERSION);
    o.u32(mode as u32);
    o.u8(if w.initialized { 1 } else { 0 });
    o.u32(w.month_index);
    o.i32(date.raw_hours);
    o.i32(date.year);
    o.u8(date.month);
    o.u8(date.day);
    o.u32(w.num_domains as u32);
    o.u32(w.active_provs.len() as u32);
    o.u16s(&w.active_provs);

    let active_bytes: Vec<u8> = w.active.iter().map(|&v| v as u8).collect();
    o.u8s(&active_bytes);
    o.u16s(&w.domain);
    o.u8s(&w.local_good);
    o.u8_3s(&w.step_reached);

    for a in [
        &w.dev,
        &w.base_tax,
        &w.base_prod,
        &w.base_mp,
        &w.autonomy,
        &w.devastation,
        &w.proximity,
        &w.mapi,
        &w.literacy,
    ] {
        o.f64s(a);
    }
    // Zero placeholders preserve v1..=v5 fixed-offset layout for removed radicals/loyalists arrays.
    o.zeros_f64(MAX_PROVINCE_ID * 2);
    for a in [
        &w.employed,
        &w.revenue,
        &w.tax_paid,
        &w.wage,
        &w.rent,
        &w.profit,
        &w.prod_rate,
    ] {
        o.f64s(a);
    }
    o.u64s(&w.owner);
    o.u64s(&w.controller);
    o.f64_3s(&w.pop);
    o.f64_3s(&w.wealth);
    o.f64_3s(&w.spent);
    o.f64_3x8s(&w.bought);
    o.f64_3x8s(&w.sat);
    o.f64_3s(&w.sol);
    o.f64_3s(&w.sol_eff);
    o.f64_8s(&w.output);
    o.f64_8s(&w.local_stock);
    o.f64_8s(&w.local_price);
    for a in &w.profession {
        o.f64s(a);
    }
    o.u8_8s(&w.pm);
    o.f64_8s(&w.subsidy);
    o.f64_8s(&w.b_employed);
    o.f64_8s(&w.b_profit);

    o.f64_8s(&w.dom_stock);
    o.f64_8s(&w.dom_paid);
    o.f64_8s(&w.dom_price);
    o.f64_8s(&w.dom_demand);
    o.f64_8s(&w.dom_topdem);
    o.f64_8s(&w.dom_unmet);
    o.f64_8s(&w.dom_sales);
    o.f64_8s(&w.dom_import);
    o.f64_8s(&w.dom_export);
    o.f64_8s(&w.dom_consumed);
    o.f64_8s(&w.dom_loss);
    o.f64_8s(&w.dom_spoil);
    o.f64_8s(&w.dom_out);
    o.f64_8s(&w.dom_rate);
    o.f64_8s(&w.dom_rate_vic3);
    o.f64_8s(&w.mer_stock);
    o.f64_8s(&w.mer_cost);
    o.f64_8s(&w.mer_buy);
    o.f64_8s(&w.mer_sell);

    o.u8s(&w.dom_policy);
    for a in [
        &w.dom_tariff,
        &w.dom_cum_tariff,
        &w.mer_pop,
        &w.mer_cap,
        &w.mer_rev,
        &w.mer_pay,
        &w.mer_profit,
        &w.mer_cum_profit,
        &w.mer_short,
        &w.mer_borrow,
    ] {
        o.f64s(a);
    }
    for a in &w.dom_tax_rate {
        o.f64s(a);
    }
    o.f64(w.max_residual);
    o.f64(w.migration_residual);
    o.f64s(&w.prov_tax_rate);
    o.u32(w.country_tax_overrides.len() as u32);
    for &(tag, rate) in &w.country_tax_overrides {
        o.u64(tag);
        o.f64(rate);
    }
    o.u32(w.manual_tax_tags.len() as u32);
    o.u64s(&w.manual_tax_tags);
    let mpol: Vec<u8> = w.manual_policy_doms.iter().map(|&b| u8::from(b)).collect();
    o.u8s(&mpol);
    o.f64_3s(&w.pop_year_start);
    o.f64_3s(&w.pop_mig_ytd);
    o.f64_3s(&w.pop_nat_ytd);
    o.u8s(&w.infra_road);
    o.u8s(&w.infra_port);
    o.u8s(&w.infra_granary);
    o.u64s(&w.prev_mt_sig);
    o.u64(w.campaign_fingerprint);
    // Preserve v4 wire layout with 0 estate investment entries.
    o.u32(0);
    o.buf
}

/// Restores the serialized world state; returns date/mode from the header.
pub(crate) fn from_bytes(w: &mut World, bytes: &[u8]) -> Result<(EngineMode, Eu4Date), PersistError> {
    let mut i = Src::new(bytes);
    if i.take(4)? != MAGIC {
        return Err(PersistError::BadMagic);
    }
    let version = i.u32()?;
    if version < 1 || version > MAX_READ_VERSION {
        return Err(PersistError::UnsupportedVersion(version));
    }
    let mode = match i.u32()? {
        0 => EngineMode::Disabled,
        1 => EngineMode::DryRun,
        2 => EngineMode::Parity,
        _ => EngineMode::Vic3,
    };
    let initialized = i.u8()? != 0;
    let month_index = i.u32()?;
    let date = Eu4Date {
        raw_hours: i.i32()?,
        year: i.i32()?,
        month: i.u8()?,
        day: i.u8()?,
    };
    let num_domains = i.u32()? as usize;
    let n_prov = i.u32()? as usize;
    if num_domains != w.num_domains || n_prov > MAX_PROVINCE_ID {
        return Err(PersistError::TopologyMismatch);
    }
    w.active_provs.resize(n_prov, 0);
    i.u16s(&mut w.active_provs)?;

    let mut active = vec![0u8; MAX_PROVINCE_ID];
    i.u8s(&mut active)?;
    for (d, s) in w.active.iter_mut().zip(active.iter()) {
        *d = *s != 0;
    }
    i.u16s(&mut w.domain)?;
    i.u8s(&mut w.local_good)?;
    i.u8_3s(&mut w.step_reached)?;
    if w.active_provs.windows(2).any(|pair| pair[0] >= pair[1])
        || w.active_provs.iter().any(|&pid| {
            let p = usize::from(pid);
            p >= MAX_PROVINCE_ID || !w.active[p] || w.domain[p] != w.topology.prov_to_domain[p]
                || usize::from(w.domain[p]) >= w.num_domains
        })
    {
        return Err(PersistError::TopologyMismatch);
    }

    for out in [
        &mut w.dev,
        &mut w.base_tax,
        &mut w.base_prod,
        &mut w.base_mp,
        &mut w.autonomy,
        &mut w.devastation,
        &mut w.proximity,
        &mut w.mapi,
        &mut w.literacy,
    ] {
        i.f64s(out)?;
    }
    // Skip legacy radicals/loyalists slots from v1..=v5 wire layout.
    i.skip(MAX_PROVINCE_ID * 8 * 2)?;
    for out in [
        &mut w.employed,
        &mut w.revenue,
        &mut w.tax_paid,
        &mut w.wage,
        &mut w.rent,
        &mut w.profit,
        &mut w.prod_rate,
    ] {
        i.f64s(out)?;
    }
    i.u64s(&mut w.owner)?;
    i.u64s(&mut w.controller)?;
    i.f64_3s(&mut w.pop)?;
    i.f64_3s(&mut w.wealth)?;
    i.f64_3s(&mut w.spent)?;
    i.f64_3x8s(&mut w.bought)?;
    i.f64_3x8s(&mut w.sat)?;
    i.f64_3s(&mut w.sol)?;
    i.f64_3s(&mut w.sol_eff)?;
    i.f64_8s(&mut w.output)?;
    i.f64_8s(&mut w.local_stock)?;
    i.f64_8s(&mut w.local_price)?;
    for a in &mut w.profession {
        i.f64s(a)?;
    }
    i.u8_8s(&mut w.pm)?;
    i.f64_8s(&mut w.subsidy)?;
    i.f64_8s(&mut w.b_employed)?;
    i.f64_8s(&mut w.b_profit)?;

    i.f64_8s(&mut w.dom_stock)?;
    i.f64_8s(&mut w.dom_paid)?;
    i.f64_8s(&mut w.dom_price)?;
    i.f64_8s(&mut w.dom_demand)?;
    i.f64_8s(&mut w.dom_topdem)?;
    i.f64_8s(&mut w.dom_unmet)?;
    i.f64_8s(&mut w.dom_sales)?;
    i.f64_8s(&mut w.dom_import)?;
    i.f64_8s(&mut w.dom_export)?;
    i.f64_8s(&mut w.dom_consumed)?;
    i.f64_8s(&mut w.dom_loss)?;
    i.f64_8s(&mut w.dom_spoil)?;
    i.f64_8s(&mut w.dom_out)?;
    i.f64_8s(&mut w.dom_rate)?;
    i.f64_8s(&mut w.dom_rate_vic3)?;
    i.f64_8s(&mut w.mer_stock)?;
    i.f64_8s(&mut w.mer_cost)?;
    i.f64_8s(&mut w.mer_buy)?;
    i.f64_8s(&mut w.mer_sell)?;

    i.u8s(&mut w.dom_policy)?;
    for out in [
        &mut w.dom_tariff,
        &mut w.dom_cum_tariff,
        &mut w.mer_pop,
        &mut w.mer_cap,
        &mut w.mer_rev,
        &mut w.mer_pay,
        &mut w.mer_profit,
        &mut w.mer_cum_profit,
        &mut w.mer_short,
        &mut w.mer_borrow,
    ] {
        i.f64s(out)?;
    }
    for a in &mut w.dom_tax_rate {
        i.f64s(a)?;
    }
    w.max_residual = i.f64()?;
    w.migration_residual = i.f64()?;
    if version >= 2 {
        i.f64s(&mut w.prov_tax_rate)?;
        let n_ov = (i.u32()? as usize).min(1024);
        w.country_tax_overrides.clear();
        for _ in 0..n_ov {
            let tag = i.u64()?;
            let rate = i.f64()?;
            w.country_tax_overrides.push((tag, rate));
        }
        let n_mt = (i.u32()? as usize).min(1024);
        w.manual_tax_tags.resize(n_mt, 0);
        i.u64s(&mut w.manual_tax_tags)?;
        let mut mpol = vec![0u8; w.num_domains];
        i.u8s(&mut mpol)?;
        for (dst, src) in w.manual_policy_doms.iter_mut().zip(mpol.iter()) {
            *dst = *src != 0;
        }
    } else {
        w.country_tax_overrides.clear();
        w.manual_tax_tags.clear();
        w.manual_policy_doms.fill(false);
        w.sync_prov_tax_rates();
    }

    if version >= 3 {
        i.f64_3s(&mut w.pop_year_start)?;
    } else {
        w.pop_year_start.copy_from_slice(&w.pop);
    }

    if version >= 4 {
        i.f64_3s(&mut w.pop_mig_ytd)?;
        i.f64_3s(&mut w.pop_nat_ytd)?;
        i.u8s(&mut w.infra_road)?;
        i.u8s(&mut w.infra_port)?;
        i.u8s(&mut w.infra_granary)?;
        i.u64s(&mut w.prev_mt_sig)?;
        w.campaign_fingerprint = i.u64()?;
        let n_estates = i.u32()? as usize;
        if n_estates > MAX_PROVINCE_ID {
            return Err(PersistError::TopologyMismatch);
        }
        // Skip legacy estate investment records from v4/v5 snapshots.
        i.skip(n_estates * (8 + 4 * 8))?;
    } else {
        w.pop_mig_ytd.fill([0.0; 3]);
        w.pop_nat_ytd.fill([0.0; 3]);
        w.infra_road.fill(0);
        w.infra_port.fill(0);
        w.infra_granary.fill(0);
        w.prev_mt_sig.fill(u64::MAX);
        w.campaign_fingerprint = w.ownership_fingerprint();
    }
    if version >= 5 {
        // Safely skip removed v5 trailing fields (pop_war_ytd, famine_months, epidemic, epidemic_cooldown).
        i.skip(MAX_PROVINCE_ID * (8 + 1 + 4 + 1))?;
        let n_auto = i.u32()? as usize;
        if n_auto > MAX_PROVINCE_ID {
            return Err(PersistError::TopologyMismatch);
        }
        i.skip(n_auto * (8 + 1))?;
        let n_relief = i.u32()? as usize;
        if n_relief > MAX_PROVINCE_ID {
            return Err(PersistError::TopologyMismatch);
        }
        i.skip(n_relief * (8 + 1))?;
    }
    w.bldg_econ.fill(0);
    w.bldg_civic.fill(0);
    w.restore_feedback_state();
    w.initialized = initialized;
    w.month_index = month_index;
    w.any_subsidy = w.subsidy.iter().any(|a| a.iter().any(|&v| v > 0.0));
    Ok((mode, date))
}

pub(crate) fn write_file(path: impl AsRef<Path>, bytes: &[u8]) -> Result<(), PersistError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    use std::io::Write;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
    let serial = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_extension(format!("taus-{}-{serial}.tmp", std::process::id()));
    let result = (|| {
        let mut output = std::fs::OpenOptions::new().write(true).create_new(true).open(&temp)?;
        output.write_all(bytes)?;
        output.sync_all()?;
        drop(output);
        std::fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(temp);
    }
    result
}

pub(crate) fn read_file(path: impl AsRef<Path>) -> Result<Vec<u8>, PersistError> {
    Ok(std::fs::read(path)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::Topology;

    #[test]
    fn v4_round_trip_is_byte_identical_and_retains_economy_state() {
        let mut world = World::new(Topology::load(None));
        world.init(Eu4Date::default(), &[]);
        let pid = 684;
        world.pop_mig_ytd[pid] = [0.5, -0.05, 0.12];
        world.pop_nat_ytd[pid] = [2.0, 1.0, -0.4];
        world.infra_road[pid] = 2;
        world.infra_port[pid] = 3;
        world.infra_granary[pid] = 1;
        world.prev_mt_sig[pid] = 0x0012_3456;
        let date = Eu4Date { year: 1444, month: 11, day: 11, ..Eu4Date::default() };
        let bytes = to_bytes(&world, EngineMode::Vic3, date);
        assert_eq!(&bytes[..8], b"TAUS\x04\0\0\0");
        let mut restored = World::new(world.topology.clone());
        assert_eq!(from_bytes(&mut restored, &bytes).unwrap(), (EngineMode::Vic3, date));
        assert_eq!(restored.campaign_fingerprint, world.campaign_fingerprint);
        assert_eq!(restored.pop_mig_ytd[pid], [0.5, -0.05, 0.12]);
        assert_eq!(restored.pop_nat_ytd[pid], [2.0, 1.0, -0.4]);
        assert_eq!(restored.infra_road[pid], 2);
        assert_eq!(restored.infra_port[pid], 3);
        assert_eq!(restored.infra_granary[pid], 1);
        assert_eq!(restored.prev_mt_sig[pid], 0x0012_3456);
        assert_eq!(to_bytes(&restored, EngineMode::Vic3, date), bytes);
    }

    #[test]
    fn v1_through_legacy_v5_snapshots_restore_cleanly() {
        let mut world = World::new(Topology::load(None));
        let date = Eu4Date::default();
        world.init(date, &[]);
        world.pop_year_start[684][0] -= 10.0;
        world.infra_road[684] = 2;
        let snapshot = to_bytes(&world, EngineMode::Vic3, date);
        // Older versions are exact prefixes of the v4 wire format apart from the version field.
        let v4_end = snapshot.len();
        let v3_end = v4_end - (MAX_PROVINCE_ID * (6 * 8 + 3 + 8) + 8 + 4);
        let v2_end = v3_end - MAX_PROVINCE_ID * 3 * 8;
        let v1_end = v2_end - (MAX_PROVINCE_ID * 8 + 4 + 4 + world.num_domains);
        for (version, end) in [(1u32, v1_end), (2, v2_end), (3, v3_end), (4, v4_end)] {
            let mut bytes = snapshot[..end].to_vec();
            bytes[4..8].copy_from_slice(&version.to_le_bytes());
            let mut restored = World::new(world.topology.clone());
            from_bytes(&mut restored, &bytes).unwrap();
            assert_eq!(restored.infra_road[684], if version >= 4 { 2 } else { 0 });
            assert_eq!(restored.infra_granary[684], 0);
            assert_eq!(restored.infra_port[684], 0);
            assert_eq!(restored.pop_mig_ytd[684], [0.0; 3]);
            assert_eq!(restored.pop_nat_ytd[684], [0.0; 3]);
            assert_eq!(restored.campaign_fingerprint, world.campaign_fingerprint);
            assert_eq!(restored.pop_year_start[684], if version >= 3 {
                world.pop_year_start[684]
            } else {
                world.pop[684]
            });
        }

        // Synthesize a legacy v5 snapshot containing non-empty estate investments & removed trailing tables.
        let mut v5 = snapshot[..v4_end - 4].to_vec();
        v5[4..8].copy_from_slice(&5u32.to_le_bytes());
        v5.extend_from_slice(&1u32.to_le_bytes()); // 1 legacy estate record
        v5.extend_from_slice(&42u64.to_le_bytes());
        for v in [1.0f64, 0.0, 0.5, 0.0] {
            v5.extend_from_slice(&v.to_bits().to_le_bytes());
        }
        v5.resize(v5.len() + MAX_PROVINCE_ID * (8 + 1 + 4 + 1), 0x33);
        v5.extend_from_slice(&2u32.to_le_bytes()); // 2 auto_invest entries
        v5.extend_from_slice(&42u64.to_le_bytes());
        v5.push(2);
        v5.extend_from_slice(&7u64.to_le_bytes());
        v5.push(1);
        v5.extend_from_slice(&1u32.to_le_bytes()); // 1 relief entry
        v5.extend_from_slice(&42u64.to_le_bytes());
        v5.push(1);
        let mut restored_v5 = World::new(world.topology.clone());
        assert_eq!(from_bytes(&mut restored_v5, &v5).unwrap(), (EngineMode::Vic3, date));
        assert_eq!(restored_v5.infra_road[684], 2);
        assert_eq!(restored_v5.campaign_fingerprint, world.campaign_fingerprint);

        // Truncated v5 snapshot is rejected.
        let mut bad_v5 = v5;
        bad_v5.pop();
        assert!(matches!(from_bytes(&mut restored_v5, &bad_v5), Err(PersistError::Truncated)));
    }
}
