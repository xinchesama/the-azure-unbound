//! Binary sidecar persistence for `MtWorld` (`TAUS` magic, version **6**).
//!
//! Isolated cleanly from legacy `v1..=v5` snapshots (`crates/tau_core/src/persist.rs`).
//! Preserves all dynamic six-class population, 16-slot industry, 7-owner property,
//! 6 continuous infra, sector stockpile/price, shadow treasury, and per-province
//! `base_size_per_dev` anchors with byte-identical round-trip fidelity.

use super::goods::NUM_MT_GOODS;
use super::industry::{IndustrySlot, MAX_SLOTS, NUM_LABOR_KINDS, NUM_PROP_CATS};
use super::population::NUM_CLASSES;
use super::property::{NUM_INFRA, NUM_OWNERS};
use super::trade::SectorTradeState;
use super::world::MtWorld;
use crate::persist::PersistError;
use tau_bridge_api::Eu4Date;

const MAGIC: [u8; 4] = *b"TAUS";
pub const TAUS_V6_VERSION: u32 = 6;

struct Sink {
    buf: Vec<u8>,
}

impl Sink {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(8_000_000),
        }
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn i8(&mut self, v: i8) {
        self.buf.push(v as u8);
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
    fn f64s(&mut self, s: &[f64]) {
        for &v in s {
            self.f64(v);
        }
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
    fn u8(&mut self) -> Result<u8, PersistError> {
        Ok(self.take(1)?[0])
    }
    fn i8(&mut self) -> Result<i8, PersistError> {
        Ok(self.u8()? as i8)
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
    fn f64s(&mut self, out: &mut [f64]) -> Result<(), PersistError> {
        for v in out {
            *v = self.f64()?;
        }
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
}

/// Serialize `MtWorld` into a deterministic `TAUS v6` binary blob.
pub fn to_bytes_v6(w: &MtWorld) -> Vec<u8> {
    let mut o = Sink::new();
    o.buf.extend_from_slice(&MAGIC);
    o.u32(TAUS_V6_VERSION);
    o.u8(u8::from(w.initialized));
    o.u32(w.month_index);
    o.i32(w.last_date.raw_hours);
    o.i32(w.last_date.year);
    o.u8(w.last_date.month);
    o.u8(w.last_date.day);
    o.u64(w.campaign_fingerprint);
    o.u32(w.num_provs as u32);

    // Active bitset
    for &a in &w.active {
        o.u8(u8::from(a));
    }
    o.u64s(&w.owner);
    o.u64s(&w.controller);
    o.f64s(&w.autonomy);
    o.f64s(&w.devastation);
    o.f64s(&w.proximity);
    o.u16s(&w.bldg_econ);
    o.u16s(&w.bldg_civic);
    o.u16s(&w.bldg_estate);

    // Development anchors & state
    for arr in [&w.base_size_per_dev, &w.cur_dev, &w.expected_dev, &w.dev_smooth] {
        for row in arr {
            o.f64s(row);
        }
    }
    for row in &w.pending_dev_delta {
        for &d in row {
            o.i8(d);
        }
    }

    // 6-class demographics & fills
    for arr in [
        &w.pop,
        &w.pop_year_start,
        &w.birth_rate_pct,
        &w.death_rate_pct,
        &w.class_wealth,
        &w.class_year_income,
        &w.class_month_spent,
        &w.fill_food,
        &w.fill_life,
        &w.fill_lifec,
        &w.fill_comfort,
        &w.fill_luxury,
        &w.fill_knowledge,
    ] {
        for row in arr {
            o.f64s(row);
        }
    }
    for row in &w.pop_mig_ytd {
        o.f64s(row);
    }
    for row in &w.wages {
        o.f64s(row);
    }
    for row in &w.prod_fill {
        o.f64s(row);
    }
    o.f64s(&w.slaves_credit);

    // 16 industry slots per province
    o.buf.extend_from_slice(&w.num_slots);
    for prov_slots in &w.slots {
        for s in prov_slots {
            o.u8(s.kind);
            o.u8(s.prop_cat);
            o.f64(s.size);
            o.f64(s.size_cur);
            o.f64(s.soph);
            o.f64(s.skill_cap);
            o.f64(s.month_income);
            o.f64(s.month_spend);
            o.f64(s.year_income);
            o.f64(s.year_spend);
        }
    }

    // 7-owner property shares & accumulators
    for mat in &w.shares {
        for row in mat {
            o.f64s(row);
        }
    }
    for mat in &w.owner_maint_paid_yr {
        for row in mat {
            o.f64s(row);
        }
    }
    for row in &w.bu_invested_cat_yr {
        o.f64s(row);
    }
    for row in &w.cat_year_income {
        o.f64s(row);
    }
    for row in &w.last_expansion_desire {
        o.f64s(row);
    }

    // 6 continuous infra, granary, mines & tax/trade caches
    for arr in [
        &w.infra_size,
        &w.infra_decay,
        &w.infra_goods_fill_acc,
        &w.infra_fund_fill_acc,
    ] {
        for row in arr {
            o.f64s(row);
        }
    }
    o.f64s(&w.prov_infra_wealth);
    for row in &w.farm_reserve {
        o.f64s(row);
    }
    for row in &w.monthly_food_baseline {
        o.f64s(row);
    }
    o.f64s(&w.mine_amount);
    o.f64s(&w.mine_start);
    o.f64s(&w.mined_year);
    o.f64s(&w.last_annual_net_tax);
    o.f64s(&w.last_month_trade_val);
    o.u64s(&w.prev_mt_sig);

    // Sectors
    o.u32(w.sectors.len() as u32);
    for idx in 0..w.num_provs {
        o.u32(w.prov_to_sector[idx] as u32);
    }
    for s in &w.sectors {
        o.u16(s.domain_id);
        o.u64(s.owner_tag);
        o.u8(s.cot_level);
        o.u8(u8::from(s.coastal));
        o.u8(u8::from(s.is_top_in_domain));
        o.f64(s.avg_bu_pow);
        o.f64(s.monthly_sply51);
        o.f64(s.harbour_sum);
        o.f64(s.food_fill_avg);
        o.f64(s.mer_cash);
        o.f64(s.trade_profit);
        o.f64(s.trade_value);
        o.f64s(&s.stock);
        o.f64s(&s.stockpile_size);
        o.f64s(&s.prices);
    }

    // Countries (shadow treasury & TaxAI)
    o.u32(w.country_tags.len() as u32);
    for c in 0..w.country_tags.len() {
        o.u64(w.country_tags[c]);
        o.f64(w.country_treasury[c]);
        o.f64(w.country_annual_tax[c]);
        o.f64(w.country_annual_tariff[c]);
        o.f64(w.country_tax_effort[c]);
        o.u8(w.country_overheat_cat[c].map_or(255, |v| v as u8));
    }

    // Conservation audit metrics
    o.f64(w.max_goods_residual);
    o.f64(w.max_money_residual);

    o.buf
}

/// Restore `MtWorld` from a `TAUS v6` binary snapshot.
pub fn from_bytes_v6(w: &mut MtWorld, bytes: &[u8]) -> Result<Eu4Date, PersistError> {
    let mut i = Src::new(bytes);
    if i.take(4)? != MAGIC {
        return Err(PersistError::BadMagic);
    }
    let version = i.u32()?;
    if version != TAUS_V6_VERSION {
        return Err(PersistError::UnsupportedVersion(version));
    }
    let initialized = i.u8()? != 0;
    let month_index = i.u32()?;
    let date = Eu4Date {
        raw_hours: i.i32()?,
        year: i.i32()?,
        month: i.u8()?,
        day: i.u8()?,
    };
    let campaign_fingerprint = i.u64()?;
    let num_provs = i.u32()? as usize;
    if num_provs != w.num_provs {
        return Err(PersistError::TopologyMismatch);
    }

    w.active_indices.clear();
    w.active_pids.clear();
    for idx in 0..num_provs {
        let a = i.u8()? != 0;
        w.active[idx] = a;
        if a {
            w.active_indices.push(idx);
            w.active_pids.push(w.geo.provs[idx].pid);
        }
    }
    i.u64s(&mut w.owner)?;
    i.u64s(&mut w.controller)?;
    i.f64s(&mut w.autonomy)?;
    i.f64s(&mut w.devastation)?;
    i.f64s(&mut w.proximity)?;
    i.u16s(&mut w.bldg_econ)?;
    i.u16s(&mut w.bldg_civic)?;
    i.u16s(&mut w.bldg_estate)?;

    for arr in [
        &mut w.base_size_per_dev,
        &mut w.cur_dev,
        &mut w.expected_dev,
        &mut w.dev_smooth,
    ] {
        for row in arr.iter_mut() {
            i.f64s(row)?;
        }
    }
    for row in &mut w.pending_dev_delta {
        for d in row.iter_mut() {
            *d = i.i8()?;
        }
    }

    for arr in [
        &mut w.pop,
        &mut w.pop_year_start,
        &mut w.birth_rate_pct,
        &mut w.death_rate_pct,
        &mut w.class_wealth,
        &mut w.class_year_income,
        &mut w.class_month_spent,
        &mut w.fill_food,
        &mut w.fill_life,
        &mut w.fill_lifec,
        &mut w.fill_comfort,
        &mut w.fill_luxury,
        &mut w.fill_knowledge,
    ] {
        for row in arr.iter_mut() {
            i.f64s(row)?;
        }
    }
    for row in &mut w.pop_mig_ytd {
        i.f64s(row)?;
    }
    for row in &mut w.wages {
        i.f64s(row)?;
    }
    for row in &mut w.prod_fill {
        i.f64s(row)?;
    }
    i.f64s(&mut w.slaves_credit)?;

    let ns_bytes = i.take(num_provs)?;
    w.num_slots.copy_from_slice(ns_bytes);
    for prov_slots in &mut w.slots {
        for s in prov_slots.iter_mut() {
            *s = IndustrySlot {
                kind: i.u8()?,
                prop_cat: i.u8()?,
                size: i.f64()?,
                size_cur: i.f64()?,
                soph: i.f64()?,
                skill_cap: i.f64()?,
                month_income: i.f64()?,
                month_spend: i.f64()?,
                year_income: i.f64()?,
                year_spend: i.f64()?,
            };
        }
    }

    for mat in &mut w.shares {
        for row in mat.iter_mut() {
            i.f64s(row)?;
        }
    }
    for mat in &mut w.owner_maint_paid_yr {
        for row in mat.iter_mut() {
            i.f64s(row)?;
        }
    }
    for row in &mut w.bu_invested_cat_yr {
        i.f64s(row)?;
    }
    for row in &mut w.cat_year_income {
        i.f64s(row)?;
    }
    for row in &mut w.last_expansion_desire {
        i.f64s(row)?;
    }

    for arr in [
        &mut w.infra_size,
        &mut w.infra_decay,
        &mut w.infra_goods_fill_acc,
        &mut w.infra_fund_fill_acc,
    ] {
        for row in arr.iter_mut() {
            i.f64s(row)?;
        }
    }
    i.f64s(&mut w.prov_infra_wealth)?;
    for row in &mut w.farm_reserve {
        i.f64s(row)?;
    }
    for row in &mut w.monthly_food_baseline {
        i.f64s(row)?;
    }
    i.f64s(&mut w.mine_amount)?;
    i.f64s(&mut w.mine_start)?;
    i.f64s(&mut w.mined_year)?;
    i.f64s(&mut w.last_annual_net_tax)?;
    i.f64s(&mut w.last_month_trade_val)?;
    i.u64s(&mut w.prev_mt_sig)?;

    let n_sec = i.u32()? as usize;
    if n_sec > num_provs {
        return Err(PersistError::TopologyMismatch);
    }
    for idx in 0..num_provs {
        w.prov_to_sector[idx] = i.u32()? as usize;
    }
    w.sectors.clear();
    w.sectors.reserve(n_sec);
    for _ in 0..n_sec {
        let mut st = SectorTradeState::default();
        st.domain_id = i.u16()?;
        st.owner_tag = i.u64()?;
        st.cot_level = i.u8()?;
        st.coastal = i.u8()? != 0;
        st.is_top_in_domain = i.u8()? != 0;
        st.avg_bu_pow = i.f64()?;
        st.monthly_sply51 = i.f64()?;
        st.harbour_sum = i.f64()?;
        st.food_fill_avg = i.f64()?;
        st.mer_cash = i.f64()?;
        st.trade_profit = i.f64()?;
        st.trade_value = i.f64()?;
        i.f64s(&mut st.stock)?;
        i.f64s(&mut st.stockpile_size)?;
        i.f64s(&mut st.prices)?;
        w.sectors.push(st);
    }

    // Reconstruct CSR `sector_offsets` / `sector_provs_flat` from restored `prov_to_sector`
    let mut buckets: Vec<Vec<usize>> = vec![Vec::new(); n_sec];
    for &idx in &w.active_indices {
        let s = w.prov_to_sector[idx];
        if s >= n_sec {
            return Err(PersistError::TopologyMismatch);
        }
        buckets[s].push(idx);
    }
    w.sector_offsets.clear();
    w.sector_provs_flat.clear();
    w.sector_offsets.push(0);
    for b in &buckets {
        w.sector_provs_flat.extend_from_slice(b);
        w.sector_offsets.push(w.sector_provs_flat.len() as u32);
    }
    w.sector_dirty = false;

    let n_countries = i.u32()? as usize;
    if n_countries > 8192 {
        return Err(PersistError::TopologyMismatch);
    }
    w.country_tags.clear();
    w.country_tag_to_idx.clear();
    w.country_treasury.clear();
    w.country_annual_tax.clear();
    w.country_annual_tariff.clear();
    w.country_tax_effort.clear();
    w.country_overheat_cat.clear();
    for c in 0..n_countries {
        let tag = i.u64()?;
        let tr = i.f64()?;
        let tax = i.f64()?;
        let tar = i.f64()?;
        let eff = i.f64()?;
        let oh_raw = i.u8()?;
        let oh = if oh_raw == 255 { None } else { Some(oh_raw as usize) };
        w.country_tags.push(tag);
        w.country_tag_to_idx.insert(tag, c);
        w.country_treasury.push(tr);
        w.country_annual_tax.push(tax);
        w.country_annual_tariff.push(tar);
        w.country_tax_effort.push(eff);
        w.country_overheat_cat.push(oh);
    }

    w.max_goods_residual = i.f64()?;
    w.max_money_residual = i.f64()?;
    w.initialized = initialized;
    w.month_index = month_index;
    w.last_date = date;
    w.campaign_fingerprint = campaign_fingerprint;
    w.refresh_caches();

    let _ = (NUM_MT_GOODS, MAX_SLOTS, NUM_LABOR_KINDS, NUM_PROP_CATS, NUM_CLASSES, NUM_INFRA, NUM_OWNERS);
    Ok(date)
}
