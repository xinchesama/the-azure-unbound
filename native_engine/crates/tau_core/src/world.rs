//! Dense structure-of-arrays world state and the monthly simulation core.
//!
//! Every per-province / per-domain buffer is allocated exactly once in
//! `World::init`.  `step_month` only rewrites existing slots and reusable
//! scratch buffers: no `Vec::push`, `String`, `HashMap::insert` or other heap
//! allocation happens in the hot loop.

use crate::params::*;
use crate::topology::Topology;
use std::collections::BTreeMap;
use tau_bridge_api::{
    CountryFeedback, EngineConfig, EngineMode, Eu4Date, ProvinceFeedback, ProvinceInput, TickStats,
};

const EPS: f64 = 1e-12;
const MONTHS: f64 = 12.0;
const DUCATS_PER_SHADOW_MONEY: f64 = 0.6;
const TRADE_VALUE_SCALE: f64 = 3.60;

#[derive(Debug, Clone, Default)]
pub(crate) struct CountryAcc {
    pub tag: u64,
    pub used: bool,
    pub net_tax: f64,
    pub tax_total: f64,
    pub tariff: f64,
    pub subsidy: f64,
    pub pop_total: f64,
    pub devast_pop: f64,
    sol_weighted: f64,
    gdp: f64,
}

const COUNTRY_HASH_CAP: usize = 1024;
const COUNTRY_HASH_MASK: usize = COUNTRY_HASH_CAP - 1;

#[derive(Debug)]
struct Scratch {
    open_local: Vec<[f64; 8]>,
    open_mer: Vec<[f64; 8]>,
    post_prod: Vec<[f64; 8]>,
    dom_wealth: Vec<f64>,
    dom_open_wealth: Vec<f64>,
    dom_pop: Vec<f64>,
    dom_tier_pop: Vec<[f64; 3]>,
    dom_trade_cost: Vec<f64>,
    dom_tariff_rebate: Vec<f64>,
    dom_export_rev: Vec<[f64; 8]>,
    country: Vec<CountryAcc>,
    country_hash: Vec<u16>,
    country_hash_touched: Vec<u16>,
    mt_channels: Vec<u64>,
    last_fb_sol: Vec<u8>,
    last_fb_pop: Vec<[i32; 3]>,
}

impl Scratch {
    fn new(n: usize, max_prov: usize) -> Self {
        Self {
            open_local: vec![[0.0; 8]; n],
            open_mer: vec![[0.0; 8]; n],
            post_prod: vec![[0.0; 8]; n],
            dom_wealth: vec![0.0; n],
            dom_open_wealth: vec![0.0; n],
            dom_pop: vec![0.0; n],
            dom_tier_pop: vec![[0.0; 3]; n],
            dom_trade_cost: vec![0.0; n],
            dom_tariff_rebate: vec![0.0; n],
            dom_export_rev: vec![[0.0; 8]; n],
            country: Vec::with_capacity(256),
            country_hash: vec![u16::MAX; COUNTRY_HASH_CAP],
            country_hash_touched: Vec::with_capacity(256),
            mt_channels: vec![0; max_prov],
            last_fb_sol: vec![0u8; max_prov],
            last_fb_pop: vec![[0i32; 3]; max_prov],
        }
    }

    #[inline]
    fn clear_countries(&mut self) {
        for &slot in &self.country_hash_touched {
            self.country_hash[slot as usize] = u16::MAX;
        }
        self.country_hash_touched.clear();
        self.country.clear();
    }

    #[inline]
    fn country_slot(&mut self, tag: u64) -> usize {
        let mut h = ((tag.wrapping_mul(0x9E37_79B9_7F4A_7C15)) >> 54) as usize & COUNTRY_HASH_MASK;
        for _ in 0..COUNTRY_HASH_CAP {
            let entry = self.country_hash[h];
            if entry == u16::MAX {
                let idx = self.country.len();
                self.country.push(CountryAcc { tag, used: true, ..CountryAcc::default() });
                self.country_hash[h] = idx as u16;
                self.country_hash_touched.push(h as u16);
                return idx;
            }
            let idx = entry as usize;
            if self.country[idx].tag == tag {
                return idx;
            }
            h = (h + 1) & COUNTRY_HASH_MASK;
        }
        if let Some(idx) = self.country.iter().position(|c| c.tag == tag && c.used) {
            idx
        } else {
            let idx = self.country.len();
            self.country.push(CountryAcc { tag, used: true, ..CountryAcc::default() });
            idx
        }
    }
}

pub(crate) struct World {
    pub topology: Topology,
    pub num_domains: usize,
    pub active_provs: Vec<u16>,
    pub initialized: bool,
    pub month_index: u32,

    // ---- per province -------------------------------------------------
    pub active: Vec<bool>,
    pub domain: Vec<u16>,
    pub dev: Vec<f64>,
    pub base_tax: Vec<f64>,
    pub base_prod: Vec<f64>,
    pub base_mp: Vec<f64>,
    pub autonomy: Vec<f64>,
    pub devastation: Vec<f64>,
    pub proximity: Vec<f64>,
    pub owner: Vec<u64>,
    pub controller: Vec<u64>,
    pub local_good: Vec<u8>,
    pub prod_rate: Vec<f64>,
    pub pop: Vec<[f64; 3]>,
    pub pop_year_start: Vec<[f64; 3]>,
    pub pop_mig_ytd: Vec<[f64; 3]>,
    pub pop_nat_ytd: Vec<[f64; 3]>,
    pub bldg_econ: Vec<u16>,
    pub bldg_civic: Vec<u16>,
    pub infra_road: Vec<u8>,
    pub infra_port: Vec<u8>,
    pub infra_granary: Vec<u8>,
    pub prev_mt_sig: Vec<u64>,
    pub campaign_fingerprint: u64,
    pub wealth: Vec<[f64; 3]>,
    pub spent: Vec<[f64; 3]>,
    pub bought: Vec<[[f64; 8]; 3]>,
    pub sat: Vec<[[f64; 8]; 3]>,
    pub sol: Vec<[f64; 3]>,
    pub sol_eff: Vec<[f64; 3]>,
    pub step_reached: Vec<[u8; 3]>,
    pub output: Vec<[f64; 8]>,
    pub revenue: Vec<f64>,
    pub tax_paid: Vec<f64>,
    pub wage: Vec<f64>,
    pub rent: Vec<f64>,
    pub profit: Vec<f64>,
    pub employed: Vec<f64>,
    pub mapi: Vec<f64>,
    pub local_stock: Vec<[f64; 8]>,
    pub local_price: Vec<[f64; 8]>,
    pub literacy: Vec<f64>,
    pub profession: Vec<[f64; NUM_PROFESSIONS]>,
    pub pm: Vec<[u8; NUM_BUILDINGS]>,
    pub subsidy: Vec<[f64; NUM_BUILDINGS]>,
    pub b_employed: Vec<[f64; NUM_BUILDINGS]>,
    pub b_profit: Vec<[f64; NUM_BUILDINGS]>,

    // ---- per domain ---------------------------------------------------
    pub dom_stock: Vec<[f64; 8]>,
    pub dom_paid: Vec<[f64; 8]>,
    pub dom_price: Vec<[f64; 8]>,
    pub dom_demand: Vec<[f64; 8]>,
    pub dom_topdem: Vec<[f64; 8]>,
    pub dom_unmet: Vec<[f64; 8]>,
    pub dom_sales: Vec<[f64; 8]>,
    pub dom_import: Vec<[f64; 8]>,
    pub dom_export: Vec<[f64; 8]>,
    pub dom_consumed: Vec<[f64; 8]>,
    pub dom_loss: Vec<[f64; 8]>,
    pub dom_spoil: Vec<[f64; 8]>,
    pub dom_out: Vec<[f64; 8]>,
    pub dom_rate: Vec<[f64; 8]>,
    pub dom_rate_vic3: Vec<[f64; 8]>,
    pub dom_policy: Vec<u8>,
    pub dom_tariff: Vec<f64>,
    pub dom_cum_tariff: Vec<f64>,
    pub dom_tax_rate: Vec<[f64; NUM_TAX_KINDS]>,
    pub mer_pop: Vec<f64>,
    pub mer_cap: Vec<f64>,
    pub mer_stock: Vec<[f64; 8]>,
    pub mer_cost: Vec<[f64; 8]>,
    pub mer_buy: Vec<[f64; 8]>,
    pub mer_sell: Vec<[f64; 8]>,
    pub mer_rev: Vec<f64>,
    pub mer_pay: Vec<f64>,
    pub mer_profit: Vec<f64>,
    pub mer_cum_profit: Vec<f64>,
    pub mer_short: Vec<f64>,
    pub mer_borrow: Vec<f64>,

    // ---- diagnostics --------------------------------------------------
    pub prov_tax_rate: Vec<f64>,
    pub country_tax_overrides: Vec<(u64, f64)>,
    pub manual_tax_tags: Vec<u64>,
    pub manual_policy_doms: Vec<bool>,
    pub any_subsidy: bool,
    pub max_residual: f64,
    pub migration_residual: f64,
    scratch: Scratch,
}

/// Borrows only the topology field (not `&self`), so callers can mutate the
/// simulation arrays while iterating a domain's member list.
#[inline]
fn province_slice(t: &Topology, d: usize) -> &[u16] {
    let a = t.member_offsets[d] as usize;
    let b = t.member_offsets[d + 1] as usize;
    &t.members_flat[a..b]
}

#[inline]
fn era_freight_mul(year: i32) -> f64 {
    let dt = (year - 1444).max(0) as f64;
    clamp(1.0 - dt * (0.40 / 377.0), 0.60, 1.0)
}

#[inline]
fn era_lit_mul(year: i32) -> f64 {
    let dt = (year - 1520).max(0) as f64;
    clamp(1.0 + dt * (0.50 / 230.0), 1.0, 1.50)
}

#[inline]
fn era_pm_tfp(year: i32) -> f64 {
    let dt = (year - 1600).max(0) as f64;
    clamp(1.0 + dt * (0.28 / 221.0), 1.0, 1.28)
}

#[inline]
fn domain_climate_food_mul(d: usize, year: i32) -> f64 {
    let phase = (year as f64) * 0.47 + (d as f64) * 1.618_033_988_75;
    let wave = 0.08 * phase.sin() + 0.04 * (phase * 0.37 + (d as f64) * 0.73).cos();
    let lia = if (1580..=1660).contains(&year) {
        let dist = ((year - 1620).abs() as f64) / 40.0;
        -0.035 * (1.0 - dist).max(0.0)
    } else {
        0.0
    };
    clamp(1.0 + wave + lia, 0.84, 1.16)
}

impl World {
    pub fn new(topology: Topology) -> Self {
        let n = tau_bridge_api::MAX_PROVINCE_ID;
        let d = topology.domains.len();
        Self {
            topology,
            num_domains: d,
            active_provs: Vec::with_capacity(n),
            initialized: false,
            month_index: 0,
            active: vec![false; n],
            domain: vec![u16::MAX; n],
            dev: vec![0.0; n],
            base_tax: vec![0.0; n],
            base_prod: vec![0.0; n],
            base_mp: vec![0.0; n],
            autonomy: vec![0.0; n],
            devastation: vec![0.0; n],
            proximity: vec![-1.0; n],
            owner: vec![0u64; n],
            controller: vec![0u64; n],
            local_good: vec![u8::MAX; n],
            prod_rate: vec![0.0; n],
            pop: vec![[0.0; 3]; n],
            pop_year_start: vec![[0.0; 3]; n],
            pop_mig_ytd: vec![[0.0; 3]; n],
            pop_nat_ytd: vec![[0.0; 3]; n],
            bldg_econ: vec![0; n],
            bldg_civic: vec![0; n],
            infra_road: vec![0; n],
            infra_port: vec![0; n],
            infra_granary: vec![0; n],
            prev_mt_sig: vec![u64::MAX; n],
            campaign_fingerprint: 0,
            wealth: vec![[0.0; 3]; n],
            spent: vec![[0.0; 3]; n],
            bought: vec![[[0.0; 8]; 3]; n],
            sat: vec![[[1.0; 8]; 3]; n],
            sol: vec![[0.0; 3]; n],
            sol_eff: vec![[0.0; 3]; n],
            step_reached: vec![[0u8; 3]; n],
            output: vec![[0.0; 8]; n],
            revenue: vec![0.0; n],
            tax_paid: vec![0.0; n],
            wage: vec![0.0; n],
            rent: vec![0.0; n],
            profit: vec![0.0; n],
            employed: vec![0.0; n],
            mapi: vec![1.0; n],
            local_stock: vec![[0.0; 8]; n],
            local_price: vec![[1.0; 8]; n],
            literacy: vec![0.15; n],
            profession: vec![[0.0; NUM_PROFESSIONS]; n],
            pm: vec![[0u8; NUM_BUILDINGS]; n],
            subsidy: vec![[0.0; NUM_BUILDINGS]; n],
            b_employed: vec![[0.0; NUM_BUILDINGS]; n],
            b_profit: vec![[0.0; NUM_BUILDINGS]; n],
            dom_stock: vec![[0.0; 8]; d],
            dom_paid: vec![[0.0; 8]; d],
            dom_price: vec![[1.0; 8]; d],
            dom_demand: vec![[0.0; 8]; d],
            dom_topdem: vec![[0.0; 8]; d],
            dom_unmet: vec![[0.0; 8]; d],
            dom_sales: vec![[0.0; 8]; d],
            dom_import: vec![[0.0; 8]; d],
            dom_export: vec![[0.0; 8]; d],
            dom_consumed: vec![[0.0; 8]; d],
            dom_loss: vec![[0.0; 8]; d],
            dom_spoil: vec![[0.0; 8]; d],
            dom_out: vec![[0.0; 8]; d],
            dom_rate: vec![[0.0; 8]; d],
            dom_rate_vic3: vec![[0.0; 8]; d],
            dom_policy: vec![POLICY_DEFAULT; d],
            dom_tariff: vec![0.0; d],
            dom_cum_tariff: vec![0.0; d],
            dom_tax_rate: vec![[TAX_DEFAULT; NUM_TAX_KINDS]; d],
            mer_pop: vec![0.0; d],
            mer_cap: vec![0.0; d],
            mer_stock: vec![[0.0; 8]; d],
            mer_cost: vec![[0.0; 8]; d],
            mer_buy: vec![[0.0; 8]; d],
            mer_sell: vec![[0.0; 8]; d],
            mer_rev: vec![0.0; d],
            mer_pay: vec![0.0; d],
            mer_profit: vec![0.0; d],
            mer_cum_profit: vec![0.0; d],
            mer_short: vec![0.0; d],
            mer_borrow: vec![0.0; d],
            prov_tax_rate: vec![TAX_DEFAULT; n],
            country_tax_overrides: Vec::with_capacity(64),
            manual_tax_tags: Vec::with_capacity(16),
            manual_policy_doms: vec![false; d],
            any_subsidy: false,
            max_residual: 0.0,
            migration_residual: 0.0,
            scratch: Scratch::new(d, n),
        }
    }

    pub fn init(&mut self, _date: Eu4Date, inputs: &[ProvinceInput]) {
        // Clear all mutable state so `init_world` is deterministic and
        // snapshot restore -> init never leaves stale values behind.
        self.active_provs.clear();
        self.active.fill(false);
        self.pop_mig_ytd.fill([0.0; 3]);
        self.pop_nat_ytd.fill([0.0; 3]);
        self.bldg_econ.fill(0);
        self.bldg_civic.fill(0);
        self.infra_road.fill(0);
        self.infra_port.fill(0);
        self.infra_granary.fill(0);
        self.prev_mt_sig.fill(u64::MAX);
        self.dev.fill(0.0);
        self.base_tax.fill(0.0);
        self.base_prod.fill(0.0);
        self.base_mp.fill(0.0);
        self.autonomy.fill(0.0);
        self.devastation.fill(0.0);
        self.proximity.fill(-1.0);
        self.owner.fill(0);
        self.controller.fill(0);
        self.local_good.fill(u8::MAX);
        self.prod_rate.fill(0.0);
        for a in self.pop.iter_mut() {
            *a = [0.0; 3];
        }
        for a in self.pop_year_start.iter_mut() {
            *a = [0.0; 3];
        }
        for a in self.wealth.iter_mut() {
            *a = [0.0; 3];
        }
        for a in self.spent.iter_mut() {
            *a = [0.0; 3];
        }
        for a in self.bought.iter_mut() {
            *a = [[0.0; 8]; 3];
        }
        for a in self.sat.iter_mut() {
            *a = [[1.0; 8]; 3];
        }
        for a in self.sol.iter_mut() {
            *a = [0.0; 3];
        }
        for a in self.sol_eff.iter_mut() {
            *a = [0.0; 3];
        }
        for a in self.step_reached.iter_mut() {
            *a = [0; 3];
        }
        for a in self.output.iter_mut() {
            *a = [0.0; 8];
        }
        self.revenue.fill(0.0);
        self.tax_paid.fill(0.0);
        self.wage.fill(0.0);
        self.rent.fill(0.0);
        self.profit.fill(0.0);
        self.employed.fill(0.0);
        self.mapi.fill(1.0);
        for a in self.local_stock.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.local_price.iter_mut() {
            *a = [1.0; 8];
        }
        self.literacy.fill(0.15);
        for a in self.profession.iter_mut() {
            *a = [0.0; NUM_PROFESSIONS];
        }
        for a in self.pm.iter_mut() {
            *a = [0; NUM_BUILDINGS];
        }
        for a in self.subsidy.iter_mut() {
            *a = [0.0; NUM_BUILDINGS];
        }
        for a in self.b_employed.iter_mut() {
            *a = [0.0; NUM_BUILDINGS];
        }
        for a in self.b_profit.iter_mut() {
            *a = [0.0; NUM_BUILDINGS];
        }
        for a in self.dom_stock.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_paid.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_price.iter_mut() {
            *a = [1.0; 8];
        }
        for a in self.dom_demand.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_topdem.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_unmet.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_sales.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_import.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_export.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_consumed.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_loss.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_spoil.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_out.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.dom_rate.iter_mut() {
            *a = [0.0; 8];
        }
        self.dom_policy.fill(POLICY_DEFAULT);
        self.dom_tariff.fill(0.0);
        self.dom_cum_tariff.fill(0.0);
        for a in self.dom_tax_rate.iter_mut() {
            *a = [TAX_DEFAULT; NUM_TAX_KINDS];
        }
        self.mer_pop.fill(0.0);
        self.mer_cap.fill(0.0);
        for a in self.mer_stock.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.mer_cost.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.mer_buy.iter_mut() {
            *a = [0.0; 8];
        }
        for a in self.mer_sell.iter_mut() {
            *a = [0.0; 8];
        }
        self.mer_rev.fill(0.0);
        self.mer_pay.fill(0.0);
        self.mer_profit.fill(0.0);
        self.mer_cum_profit.fill(0.0);
        self.mer_short.fill(0.0);
        self.mer_borrow.fill(0.0);
        self.prov_tax_rate.fill(TAX_DEFAULT);
        self.country_tax_overrides.clear();
        self.manual_tax_tags.clear();
        self.manual_policy_doms.fill(false);
        self.any_subsidy = false;
        self.max_residual = 0.0;
        self.migration_residual = 0.0;
        self.month_index = 0;

        let t = &self.topology;
        for pid in t.mapped_province_ids() {
            let i = pid as usize;
            self.active[i] = true;
            self.domain[i] = t.prov_to_domain[i];
            self.dev[i] = t.reg_dev[i];
            self.local_good[i] = t.reg_good[i];
            if self.local_good[i] == u8::MAX {
                self.local_good[i] = 0;
            }
            let p = t.reg_pops[i];
            self.pop[i] = if p[0] + p[1] + p[2] > EPS {
                p
            } else {
                [50.0, 10.0, 1.0]
            };
            self.literacy[i] = clamp(0.12 + 0.008 * self.dev[i], 0.05, 0.95);
        }

        // Live EU4 inputs override the static registry where available.
        for inp in inputs {
            let i = inp.province_id as usize;
            if i >= tau_bridge_api::MAX_PROVINCE_ID {
                continue;
            }
            if !inp.is_city {
                continue;
            }
            let d = self.topology.prov_to_domain[i];
            if d == u16::MAX {
                continue;
            }
            self.active[i] = true;
            self.domain[i] = d;
            let tax = inp.base_tax_fp as f64 / 1000.0;
            let prod = inp.base_production_fp as f64 / 1000.0;
            let mp = inp.base_manpower_fp as f64 / 1000.0;
            self.base_tax[i] = tax;
            self.base_prod[i] = prod;
            self.base_mp[i] = mp;
            if self.dev[i] <= EPS {
                self.dev[i] = tax + prod + mp;
            }
            if self.dev[i] <= EPS {
                self.dev[i] = 5.0;
            }
            self.autonomy[i] = clamp(inp.local_autonomy_fp as f64 / 100000.0, 0.0, 1.0);
            self.devastation[i] = clamp(inp.devastation_fp as f64 / 100000.0, 0.0, 1.0);
            self.proximity[i] = if inp.proximity_fp < 0 {
                -1.0
            } else {
                clamp(inp.proximity_fp as f64 / 100000.0, 0.0, 1.0)
            };
            if self.owner[i] != inp.owner_tag {
                self.owner[i] = inp.owner_tag;
                let d = self.domain[i] as usize;
                let fallback = clamp(self.dom_tax_rate[d][0], 0.0, TAX_MAX);
                self.prov_tax_rate[i] = country_tax_for(&self.country_tax_overrides, inp.owner_tag, fallback);
            }
            self.controller[i] = inp.controller_tag;
            if inp.trade_good_id >= 0 {
                if let Some(g) = good_index_from_id(inp.trade_good_id) {
                    self.local_good[i] = g as u8;
                }
            }
            if let Some(econ) = inp.bldg_econ {
                self.bldg_econ[i] = econ;
            }
            if let Some(civic) = inp.bldg_civic {
                self.bldg_civic[i] = civic;
            }
            if inp.bldg_econ.is_some() || inp.bldg_civic.is_some() {
                self.sync_infra_mirrors(i);
            }
        }

        for i in 0..tau_bridge_api::MAX_PROVINCE_ID {
            if !self.active[i] {
                continue;
            }
            self.active_provs.push(i as u16);
            if self.dev[i] <= EPS {
                self.dev[i] = 5.0;
            }
            let mut prof = [0.0; NUM_PROFESSIONS];
            const TIER_PROF_INV: [f64; 3] = [1.0 / 5.0, 1.0 / 6.0, 1.0 / 5.0];
            for (p, &tier) in PROF_TIER.iter().enumerate() {
                prof[p] = self.pop[i][tier] * TIER_PROF_INV[tier];
            }
            self.profession[i] = prof;
            for t in 0..NUM_TIERS {
                let annual = NEEDS[t].iter().zip(PRICE.iter()).map(|(n, p)| n * p).sum::<f64>() / 1000.0;
                self.wealth[i][t] = self.pop[i][t] * annual * INIT_STOCK_SHARE;
            }
            self.pop_year_start[i] = self.pop[i];
            const INIT_JOB_W: [f64; NUM_BUILDINGS] = [0.32, 0.14, 0.14, 0.09, 0.10, 0.05, 0.06, 0.10];
            let init_jobs = self.province_jobs(i, EngineMode::Vic3);
            let init_emp = init_jobs.min(self.pop[i][0]);
            self.employed[i] = init_emp;
            for b in 0..NUM_BUILDINGS {
                self.b_employed[i][b] = init_emp * INIT_JOB_W[b];
            }
        }

        // Aggregate domain demand / top demand and production rates.
        for d in 0..self.num_domains {
            let start = self.topology.member_offsets[d] as usize;
            let end = self.topology.member_offsets[d + 1] as usize;
            let members = &self.topology.members_flat[start..end];
            let mut labor = [0.0; NUM_GOODS];
            let mut labor_v3 = [0.0; NUM_GOODS];
            for &pid in members {
                let i = pid as usize;
                let jobs = self.dev[i] * K_JOB_PER_DEV;
                let emp = jobs.min(self.pop[i][0]);
                let jobs_v3 = self.province_jobs(i, EngineMode::Vic3);
                let emp_v3 = jobs_v3.min(self.pop[i][0]);
                let g = self.local_good[i] as usize;
                labor[g] += emp;
                // Victoria 3 early-modern multi-sector split (sums to 1.00):
                // rural hinterland (42% food, 10% daily), urban crafts (6% tool,
                // 8% cloth, 5% drink, 6% utensil), and 23% regional specialty.
                labor_v3[0] += emp_v3 * 0.42;
                labor_v3[1] += emp_v3 * 0.10;
                labor_v3[2] += emp_v3 * 0.06;
                labor_v3[3] += emp_v3 * 0.08;
                labor_v3[4] += emp_v3 * 0.05;
                labor_v3[5] += emp_v3 * 0.06;
                labor_v3[g] += emp_v3 * 0.23;
                for t in 0..NUM_TIERS {
                    for g in 0..NUM_GOODS {
                        self.dom_demand[d][g] += self.pop[i][t] / 1000.0 * NEEDS[t][g];
                        self.dom_topdem[d][g] += self.pop[i][t] / 1000.0 * NEEDS[t][g] * TOP[t][g];
                    }
                }
            }
            let domain_pop = self.domain_pop(d).max(EPS);
            for g in 0..NUM_GOODS {
                let loss_comp = 1.0 + INIT_STOCK_SHARE * LOSS_RATE_PER_YEAR[g];
                self.dom_rate[d][g] = if labor[g] > EPS {
                    self.dom_topdem[d][g] * loss_comp / (labor[g] * MER_PROD_SHARE)
                } else {
                    0.0
                };
                self.dom_rate_vic3[d][g] = if labor_v3[g] > EPS {
                    self.dom_topdem[d][g] * loss_comp / (labor_v3[g] * MER_PROD_SHARE)
                } else {
                    0.0
                };
                self.dom_stock[d][g] = self.dom_demand[d][g] * STOCK_CAP_YEARS * INIT_STOCK_SHARE;
                for &pid in members {
                    let share = self.pop[pid as usize].iter().sum::<f64>()
                        / domain_pop;
                    self.local_stock[pid as usize][g] = self.dom_stock[d][g] * share;
                }
            }
            self.recompute_sol_for_domain(d);
        }
        for &pid in &self.active_provs {
            let i = pid as usize;
            let d = self.domain[i] as usize;
            self.prod_rate[i] = self.dom_rate[d][self.local_good[i] as usize];
        }
        self.campaign_fingerprint = self.ownership_fingerprint();
        self.scratch.clear_countries();
        self.scratch.mt_channels.fill(0);
        self.scratch.last_fb_sol.fill(0);
        self.scratch.last_fb_pop.fill([0; 3]);
        self.initialized = true;
    }

    #[inline]
    fn domain_pop(&self, d: usize) -> f64 {
        let s = self.topology.member_offsets[d] as usize;
        let e = self.topology.member_offsets[d + 1] as usize;
        let mut sum = 0.0;
        for &pid in &self.topology.members_flat[s..e] {
            for v in self.pop[pid as usize] {
                sum += v;
            }
        }
        sum
    }

    fn recompute_sol_for_domain(&mut self, d: usize) {
        let s = self.topology.member_offsets[d] as usize;
        let e = self.topology.member_offsets[d + 1] as usize;
        for k in s..e {
            let i = self.topology.members_flat[k] as usize;
            for t in 0..NUM_TIERS {
                let sat = &self.sat[i][t];
                let food = sat[0];
                let life = (sat[1] + sat[2]) * 0.5;
                let comfort = (sat[3] + sat[4] + sat[5]) / 3.0;
                let luxury = (sat[6] + sat[7]) * 0.5;
                self.sol[i][t] = 10.0 * (0.45 * food + 0.30 * life + 0.17 * comfort + 0.08 * luxury);
                self.sol_eff[i][t] = self.sol[i][t];
            }
        }
    }

    #[inline]
    pub(crate) fn road_tier(&self, i: usize) -> u8 {
        ((self.bldg_econ[i] & 7) as u8).min(4)
    }

    #[inline]
    pub(crate) fn dock_tier(&self, i: usize) -> u8 {
        (((self.bldg_econ[i] >> 3) & 3) as u8).min(2)
    }

    #[inline]
    pub(crate) fn ship_tier(&self, i: usize) -> u8 {
        (((self.bldg_econ[i] >> 5) & 3) as u8).min(2)
    }

    #[inline]
    pub(crate) fn port_tier(&self, i: usize) -> u8 {
        (self.dock_tier(i) + self.ship_tier(i)).min(4)
    }

    #[inline]
    pub(crate) fn water_bits(&self, i: usize) -> u8 {
        ((self.bldg_econ[i] >> 7) & 7) as u8
    }

    #[inline]
    pub(crate) fn water_tier(&self, i: usize) -> u8 {
        self.water_bits(i).count_ones() as u8
    }

    #[inline]
    pub(crate) fn prod_tier(&self, i: usize) -> u8 {
        (((self.bldg_econ[i] >> 10) & 3) as u8).min(2)
    }

    #[inline]
    pub(crate) fn trade_tier(&self, i: usize) -> u8 {
        (((self.bldg_econ[i] >> 12) & 3) as u8).min(3)
    }

    #[inline]
    #[allow(dead_code)]
    pub(crate) fn admin_tier(&self, i: usize) -> u8 {
        ((self.bldg_civic[i] & 3) as u8).min(3)
    }

    #[inline]
    #[allow(dead_code)]
    pub(crate) fn court_tier(&self, i: usize) -> u8 {
        (((self.bldg_civic[i] >> 2) & 3) as u8).min(3)
    }

    #[inline]
    pub(crate) fn edu_tier(&self, i: usize) -> u8 {
        (((self.bldg_civic[i] >> 4) & 3) as u8).min(3)
    }

    #[inline]
    pub(crate) fn health_tier(&self, i: usize) -> u8 {
        (((self.bldg_civic[i] >> 6) & 3) as u8).min(3)
    }

    #[inline]
    fn sync_infra_mirrors(&mut self, i: usize) {
        self.infra_road[i] = self.road_tier(i);
        self.infra_port[i] = self.port_tier(i);
        self.infra_granary[i] = self.water_tier(i);
    }

    pub fn sync_province_buildings(&mut self, pid: u16, econ: u16, civic: u16) -> Option<ProvinceFeedback> {
        let i = usize::from(pid);
        if !self.active.get(i).copied().unwrap_or(false) {
            return None;
        }
        self.bldg_econ[i] = econ;
        self.bldg_civic[i] = civic;
        self.sync_infra_mirrors(i);
        self.refresh_mapi(i);
        Some(self.immediate_feedback(pid))
    }

    /// Province job capacity: linear in Parity, quadratic urban agglomeration in Vic3
    /// matching Canglong's `F_tax(n) = n^2 + 3n` population curve for great metropolises.
    #[inline]
    pub(crate) fn province_jobs(&self, pid: usize, mode: EngineMode) -> f64 {
        let dev = self.dev[pid];
        if mode == EngineMode::Vic3 {
            (dev * K_JOB_PER_DEV + 0.16 * dev * dev) * (1.0 + 0.06 * f64::from(self.water_tier(pid)))
        } else {
            dev * K_JOB_PER_DEV
        }
    }

    pub(crate) fn ownership_fingerprint(&self) -> u64 {
        ownership_fingerprint(self.active_provs.iter().copied(), &self.owner)
    }

    pub(crate) fn input_ownership_fingerprint(&self, inputs: &[ProvinceInput]) -> u64 {
        let mut owners = vec![0; self.owner.len()];
        for inp in inputs.iter().filter(|inp| inp.is_city) {
            if let Some(owner) = owners.get_mut(usize::from(inp.province_id)) {
                *owner = inp.owner_tag;
            }
        }
        ownership_fingerprint(self.topology.mapped_province_ids(), &owners)
    }

    pub(crate) fn refresh_input_owners(&mut self, inputs: &[ProvinceInput]) {
        let mut live_tags = BTreeMap::new();
        for inp in inputs {
            let i = usize::from(inp.province_id);
            if inp.is_city && self.active.get(i).copied().unwrap_or(false) {
                self.owner[i] = inp.owner_tag;
                self.controller[i] = inp.controller_tag;
                live_tags.insert(inp.owner_tag as u32, inp.owner_tag);
                if let Some(econ) = inp.bldg_econ {
                    self.bldg_econ[i] = econ;
                }
                if let Some(civic) = inp.bldg_civic {
                    self.bldg_civic[i] = civic;
                }
                if inp.bldg_econ.is_some() || inp.bldg_civic.is_some() {
                    self.sync_infra_mirrors(i);
                    self.refresh_mapi(i);
                }
            }
        }
        let live_tag = |tag: u64| live_tags.get(&(tag as u32)).copied().unwrap_or(tag);
        for (tag, _) in &mut self.country_tax_overrides {
            *tag = live_tag(*tag);
        }
        for tag in &mut self.manual_tax_tags {
            *tag = live_tag(*tag);
        }
        self.sync_prov_tax_rates();
    }

    pub(crate) fn restore_feedback_state(&mut self) {
        self.scratch.open_local.copy_from_slice(&self.dom_stock);
        for &pid in &self.active_provs {
            let i = usize::from(pid);
            let saved = self.prev_mt_sig[i];
            self.scratch.mt_channels[i] = if saved == u64::MAX {
                mt_signature(&self.calculate_mt(i))
            } else {
                saved
            };
        }
    }

    #[inline]
    fn proximity_access(&self, i: usize) -> f64 {
        if self.proximity[i] < 0.0 {
            1.0 - self.autonomy[i]
        } else {
            0.40 + 0.60 * self.proximity[i]
        }
    }

    #[inline]
    fn accessibility(&self, i: usize) -> f64 {
        self.proximity_access(i)
            + 0.06 * f64::from(self.road_tier(i))
            + 0.05 * f64::from(self.dock_tier(i))
    }

    #[inline]
    fn occupied(&self, i: usize) -> bool {
        self.controller[i] != 0 && self.owner[i] != 0 && self.controller[i] != self.owner[i]
    }

    fn private_investment(&mut self) {
        for &pid in &self.active_provs {
            let i = pid as usize;
            let tag = self.owner[i];
            let threshold = 6.0 * (self.pop[i][1] + self.pop[i][2]).max(1.0) * 0.05;
            let wealth = self.wealth[i][1] + self.wealth[i][2];
            if tag == 0 || wealth <= threshold || self.devastation[i] >= 0.15 || self.pm[i][2] >= 2 {
                continue;
            }
            self.pm[i][2] += 1;
            let fraction = (wealth - threshold) / wealth;
            self.wealth[i][2] -= self.wealth[i][2] * fraction;
            self.wealth[i][1] -= self.wealth[i][1] * fraction;
        }
    }

    fn immediate_feedback(&mut self, pid: u16) -> ProvinceFeedback {
        let i = usize::from(pid);
        self.scratch.mt_channels[i] = mt_signature(&self.calculate_mt(i));
        let mut fb = self.province_feedback(pid, EngineMode::Vic3);
        fb.mt_dirty = true;
        self.prev_mt_sig[i] = mt_signature(&fb);
        (self.scratch.last_fb_pop[i], self.scratch.last_fb_sol[i]) =
            (province_feedback_pop(&fb), fb.sol_tier);
        fb
    }

    /// Day-1 baseline snapshot immediately after `init_world`: populates live SoL,
    /// satisfaction, output, revenue, factor shares, merchant capital, and full
    /// province/country feedback without advancing `month_index` or drifting initial
    /// stocks/wealth/population.
    pub fn compute_initial_snapshot(
        &mut self,
        date: Eu4Date,
        inputs: &[ProvinceInput],
        prov_feedback: &mut Vec<ProvinceFeedback>,
        country_feedback: &mut Vec<CountryFeedback>,
        config: &EngineConfig,
    ) -> TickStats {
        let started = std::time::Instant::now();
        let mut stats = TickStats {
            date,
            active_provinces: self.active_provs.len() as u32,
            active_markets: self.num_domains as u32,
            ..TickStats::default()
        };
        if !self.initialized || config.mode == EngineMode::Disabled {
            stats.compute_us = started.elapsed().as_micros() as u64;
            return stats;
        }
        let saved_wealth = self.wealth.clone();
        let saved_dom_stock = self.dom_stock.clone();
        let saved_dom_paid = self.dom_paid.clone();
        let saved_dom_price = self.dom_price.clone();
        let saved_dom_cum_tariff = self.dom_cum_tariff.clone();
        let saved_mer_stock = self.mer_stock.clone();
        let saved_mer_cost = self.mer_cost.clone();
        let saved_mer_cum_profit = self.mer_cum_profit.clone();

        self.apply_inputs(inputs);
        if config.mode == EngineMode::Vic3 {
            self.vic3_pre_step();
        }
        self.begin_month();
        self.produce(config.mode, date.year, date.month);
        self.refresh_demand();
        self.trade_passes(config.mode, date.year);
        self.merchant_cycle(config.mode);
        if config.mode == EngineMode::Vic3 {
            self.consume::<true>();
        } else {
            self.consume::<false>();
        }
        self.allocate_revenue(config.mode);
        let (pop_sum, lower, lower_weight) = if config.mode == EngineMode::Vic3 {
            self.vic3_post_step()
        } else {
            let mut ps = 0.0;
            let mut lw = 0.0;
            let mut lww = 0.0;
            for &pid in &self.active_provs {
                let i = pid as usize;
                let p = self.pop[i];
                ps += p[0] + p[1] + p[2];
                lw += self.sol_eff[i][0] * p[0];
                lww += p[0];
            }
            (ps, lw, lww)
        };
        self.wealth = saved_wealth;
        self.dom_stock = saved_dom_stock;
        self.dom_paid = saved_dom_paid;
        self.dom_price = saved_dom_price;
        self.dom_cum_tariff = saved_dom_cum_tariff;
        self.mer_stock = saved_mer_stock;
        self.mer_cost = saved_mer_cost;
        self.mer_cum_profit = saved_mer_cum_profit;

        if config.write_gameplay_feedback && config.mode != EngineMode::DryRun {
            self.emit_feedback(date, true, true, config.mode, prov_feedback, country_feedback);
        }
        stats.total_pop_k = pop_sum;
        stats.avg_sol_lower = if lower_weight > EPS { lower / lower_weight } else { 0.0 };
        stats.max_accounting_residual = 0.0;
        stats.feedback_provinces = prov_feedback.len() as u32;
        stats.compute_us = started.elapsed().as_micros() as u64;
        stats
    }

    /// Monthly tick.  All heavy buffers are preallocated; this function never
    /// grows a `Vec` owned by `World`.
    pub fn step(
        &mut self,
        date: Eu4Date,
        inputs: &[ProvinceInput],
        prov_feedback: &mut Vec<ProvinceFeedback>,
        country_feedback: &mut Vec<CountryFeedback>,
        config: &EngineConfig,
    ) -> TickStats {
        let started = std::time::Instant::now();
        let mut stats = TickStats {
            date,
            active_provinces: self.active_provs.len() as u32,
            active_markets: self.num_domains as u32,
            ..TickStats::default()
        };
        if !self.initialized || config.mode == EngineMode::Disabled {
            stats.compute_us = started.elapsed().as_micros() as u64;
            return stats;
        }

        self.apply_inputs(inputs);
        self.month_index += 1;

        if date.month == 1 {
            for &pid in &self.active_provs {
                let i = pid as usize;
                self.pop_year_start[i] = self.pop[i];
                self.pop_mig_ytd[i] = [0.0; 3];
                self.pop_nat_ytd[i] = [0.0; 3];
            }
            if config.mode == EngineMode::Vic3 {
                self.private_investment();
            }
        }

        if config.mode == EngineMode::Vic3 {
            self.vic3_pre_step();
        }

        self.begin_month();
        self.produce(config.mode, date.year, date.month);
        self.refresh_demand();
        self.trade_passes(config.mode, date.year);
        self.merchant_cycle(config.mode);
        if config.mode == EngineMode::Vic3 {
            self.consume::<true>();
        } else {
            self.consume::<false>();
        }
        self.allocate_revenue(config.mode);
        self.update_prices(config.mode);
        self.settle_stock(config.mode);
        let pop_before_mig = self.population_feedback(config.mode, date.year);
        self.migrate(config.mode);
        let (pop_sum, lower, lower_weight) = if config.mode == EngineMode::Vic3 {
            let agg = self.vic3_post_step();
            if self.month_index % 6 == 0 {
                self.vic3_ai_governor();
            }
            agg
        } else {
            let mut ps = 0.0;
            let mut lw = 0.0;
            let mut lww = 0.0;
            for &pid in &self.active_provs {
                let i = pid as usize;
                let p = self.pop[i];
                ps += p[0] + p[1] + p[2];
                lw += self.sol_eff[i][0] * p[0];
                lww += p[0];
            }
            (ps, lw, lww)
        };

        if config.write_gameplay_feedback && config.mode != EngineMode::DryRun {
            self.emit_feedback(date, false, false, config.mode, prov_feedback, country_feedback);
        }
        self.migration_residual = (pop_sum - pop_before_mig).abs();
        stats.total_pop_k = pop_sum;
        stats.avg_sol_lower = if lower_weight > EPS {
            lower / lower_weight
        } else {
            0.0
        };
        stats.max_accounting_residual = self.max_residual.max(self.migration_residual);
        stats.feedback_provinces = prov_feedback.len() as u32;
        stats.compute_us = started.elapsed().as_micros() as u64;
        stats
    }

    fn apply_inputs(&mut self, inputs: &[ProvinceInput]) {
        for inp in inputs {
            let i = inp.province_id as usize;
            if i >= tau_bridge_api::MAX_PROVINCE_ID || !self.active[i] {
                continue;
            }
            let tax = inp.base_tax_fp as f64 / 1000.0;
            let prod = inp.base_production_fp as f64 / 1000.0;
            let mp = inp.base_manpower_fp as f64 / 1000.0;
            self.base_tax[i] = tax;
            self.base_prod[i] = prod;
            self.base_mp[i] = mp;
            if tax + prod + mp > EPS {
                self.dev[i] = self.dev[i] * 0.995 + (tax + prod + mp) * 0.005;
            }
            self.autonomy[i] = clamp(inp.local_autonomy_fp as f64 / 100000.0, 0.0, 1.0);
            self.devastation[i] = clamp(inp.devastation_fp as f64 / 100000.0, 0.0, 1.0);
            self.proximity[i] = if inp.proximity_fp < 0 {
                -1.0
            } else {
                clamp(inp.proximity_fp as f64 / 100000.0, 0.0, 1.0)
            };
            if self.owner[i] != inp.owner_tag {
                self.owner[i] = inp.owner_tag;
                let d = usize::from(self.domain[i]);
                self.prov_tax_rate[i] = country_tax_for(&self.country_tax_overrides, inp.owner_tag, self.dom_tax_rate[d][0]);
            }
            self.controller[i] = inp.controller_tag;
            if inp.trade_good_id >= 0 {
                if let Some(g) = good_index_from_id(inp.trade_good_id) {
                    self.local_good[i] = g as u8;
                }
            }
            if let Some(econ) = inp.bldg_econ {
                self.bldg_econ[i] = econ;
            }
            if let Some(civic) = inp.bldg_civic {
                self.bldg_civic[i] = civic;
            }
            if inp.bldg_econ.is_some() || inp.bldg_civic.is_some() {
                self.sync_infra_mirrors(i);
            }
        }
    }

    fn begin_month(&mut self) {
        for d in 0..self.num_domains {
            self.dom_sales[d] = [0.0; 8];
            self.dom_import[d] = [0.0; 8];
            self.dom_export[d] = [0.0; 8];
            self.dom_consumed[d] = [0.0; 8];
            self.dom_loss[d] = [0.0; 8];
            self.dom_spoil[d] = [0.0; 8];
            self.dom_out[d] = [0.0; 8];
            self.dom_tariff[d] = 0.0;
            self.mer_buy[d] = [0.0; 8];
            self.mer_sell[d] = [0.0; 8];
            self.mer_rev[d] = 0.0;
            self.mer_pay[d] = 0.0;
            self.mer_profit[d] = 0.0;
            self.mer_short[d] = 0.0;
            self.mer_borrow[d] = 0.0;
            self.scratch.open_local[d] = self.dom_stock[d];
            self.scratch.open_mer[d] = self.mer_stock[d];
            let mut dw = 0.0;
            let mut tp = [0.0; 3];
            for &pid in province_slice(&self.topology, d) {
                let i = pid as usize;
                let w = self.wealth[i];
                let pop = self.pop[i];
                dw += w[0] + w[1] + w[2];
                tp[0] += pop[0];
                tp[1] += pop[1];
                tp[2] += pop[2];
                self.revenue[i] = 0.0;
                self.tax_paid[i] = 0.0;
                self.wage[i] = 0.0;
                self.rent[i] = 0.0;
                self.profit[i] = 0.0;
            }
            self.scratch.dom_wealth[d] = dw;
            self.scratch.dom_open_wealth[d] = dw;
            self.scratch.dom_tier_pop[d] = tp;
            self.scratch.dom_pop[d] = tp[0] + tp[1] + tp[2];
        }
    }

    #[inline]
    pub(crate) fn province_slice(&self, d: usize) -> &[u16] {
        let a = self.topology.member_offsets[d] as usize;
        let b = self.topology.member_offsets[d + 1] as usize;
        &self.topology.members_flat[a..b]
    }

    /// Opening local market stock for the current month (UI `open_stock`).
    #[inline]
    pub(crate) fn scratch_open_local(&self, d: usize, g: usize) -> f64 {
        self.scratch.open_local[d][g]
    }

    // ------------------------------------------------------------------
    // Vic3 pre-step: buildings, PMs, MAPI.
    // ------------------------------------------------------------------
    #[inline]
    fn refresh_mapi(&mut self, i: usize) {
        let terrain = 0.72 + 0.28 * (self.dev[i] * (1.0 / 25.0)).min(1.0);
        let occupation = if self.occupied(i) { 0.65 } else { 1.0 };
        self.mapi[i] = clamp(
            self.accessibility(i) * terrain * (1.0 - DEVASTATION_MAPI_PENALTY * self.devastation[i]) * occupation,
            MAPI_MIN,
            MAPI_MAX,
        );
    }

    fn vic3_pre_step(&mut self) {
        const JOB_W: [f64; NUM_BUILDINGS] = [0.32, 0.14, 0.14, 0.09, 0.10, 0.05, 0.06, 0.10];
        const TIER_PROF_INV: [f64; 3] = [1.0 / 5.0, 1.0 / 6.0, 1.0 / 5.0];
        let phase6 = (self.month_index as usize) % 6;
        for d in 0..self.num_domains {
            let check_pm = (d % 6) == phase6;
            let refresh_prof = ((d + 3) % 6) == phase6;
            let dp = self.dom_price[d];
            let tool_dom_px = dp[2] * PRICE[2];
            let ma = self.topology.member_offsets[d] as usize;
            let mb = self.topology.member_offsets[d + 1] as usize;
            for k in ma..mb {
                let i = self.topology.members_flat[k] as usize;
                let devast = self.devastation[i];
                self.refresh_mapi(i);

                let jobs = self.province_jobs(i, EngineMode::Vic3);
                let lg = self.local_good[i] as usize;
                let pms = &mut self.pm[i];
                let b_emp = &mut self.b_employed[i];
                let mut total_employed = 0.0;
                if check_pm {
                    let unit_gross_base = self.prod_rate[i] * PRICE[lg];
                    let b_prof = &mut self.b_profit[i];
                    let subs = self.subsidy[i];
                    let lit_ws = (1.0 - 0.35 * self.literacy[i]).max(0.55);
                    for b in 0..NUM_BUILDINGS {
                        let pm = pms[b] as usize;
                        let mul = PM_MULTIPLIER[pm.min(2)];
                        let target = jobs * JOB_W[b] * mul;
                        let cur = b_emp[b];
                        let diff = target - cur;
                        let next = (cur + diff * if diff > 0.0 { NU_HIRE } else { NU_FIRE }).max(0.0);
                        b_emp[b] = next;
                        total_employed += next;
                        let gross = target * unit_gross_base * mul;
                        let input_cost = if b == 2 && pm > 0 {
                            target * 0.015 * (pm as f64) * tool_dom_px
                        } else {
                            0.0
                        };
                        let prof = gross - target * 0.35 - input_cost + subs[b];
                        b_prof[b] = prof;
                        let lit_factor = if b == 2 || b == 3 { lit_ws } else { 1.0 };
                        if devast > 0.35 && pm > 0 {
                            pms[b] = (pm - 1) as u8;
                        } else if prof > (target * 0.08 + 0.5) * lit_factor && self.wealth[i][1] > 1.0 && pm < 2 {
                            pms[b] = (pm + 1) as u8;
                            self.wealth[i][1] -= 0.5;
                        } else if prof < -0.5 && pm > 0 {
                            pms[b] = (pm - 1) as u8;
                        }
                    }
                    self.employed[i] = total_employed.min(self.pop[i][0].max(EPS));
                } else if (d % 3) == (self.month_index as usize % 3) || self.month_index <= 3 {
                    const NU_HIRE_3: f64 = 1.0 - (1.0 - NU_HIRE) * (1.0 - NU_HIRE) * (1.0 - NU_HIRE);
                    const NU_FIRE_3: f64 = 1.0 - (1.0 - NU_FIRE) * (1.0 - NU_FIRE) * (1.0 - NU_FIRE);
                    for b in 0..NUM_BUILDINGS {
                        let mul = PM_MULTIPLIER[(pms[b] as usize).min(2)];
                        let target = jobs * JOB_W[b] * mul;
                        let cur = b_emp[b];
                        let diff = target - cur;
                        let next = (cur + diff * if diff > 0.0 { NU_HIRE_3 } else { NU_FIRE_3 }).max(0.0);
                        b_emp[b] = next;
                        total_employed += next;
                    }
                    self.employed[i] = total_employed.min(self.pop[i][0].max(EPS));
                } else {
                    self.employed[i] = self.employed[i].min(self.pop[i][0].max(EPS));
                }
                if refresh_prof {
                    let pop = self.pop[i];
                    let pf = &mut self.profession[i];
                    for p in 0..NUM_PROFESSIONS {
                        let tier = PROF_TIER[p];
                        pf[p] = pop[tier] * TIER_PROF_INV[tier];
                    }
                }
                let _ = lg;
            }
        }
    }

    // ------------------------------------------------------------------
    // Production
    // ------------------------------------------------------------------
    fn produce(&mut self, mode: EngineMode, year: i32, month: u8) {
        // Zero-mean early-modern seasonal harvest cycle (mean = 1.0000):
        // winter drawdown (Jan-Mar, Nov-Dec) & late-summer/autumn harvest peak (Jul-Oct).
        const HARVEST_SEASON: [f64; 12] = [
            0.88, 0.85, 0.90, 0.95, 1.00, 1.05, 1.12, 1.18, 1.22, 1.08, 0.92, 0.85,
        ];
        let base_season = HARVEST_SEASON[month.saturating_sub(1).min(11) as usize];
        let pm_era_bonus = era_pm_tfp(year) - 1.0;
        const INV_MONTHS: f64 = 1.0 / MONTHS;
        const SCALE_CONST: f64 = MER_PROD_SHARE / MONTHS;
        let is_vic3 = mode == EngineMode::Vic3;
        for d in 0..self.num_domains {
            let season_food = base_season * domain_climate_food_mul(d, year);
            let rates_v3 = self.dom_rate_vic3[d];
            let r0 = 0.42 * rates_v3[0] * season_food;
            let r1 = 0.10 * rates_v3[1];
            let r2 = 0.06 * rates_v3[2];
            let r3 = 0.08 * rates_v3[3];
            let r4 = 0.05 * rates_v3[4];
            let r5 = 0.06 * rates_v3[5];
            let mut d_out = self.dom_out[d];
            let mut d_stock = self.dom_stock[d];
            let mut d_cons = self.dom_consumed[d];
            let ma = self.topology.member_offsets[d] as usize;
            let mb = self.topology.member_offsets[d + 1] as usize;
            for k in ma..mb {
                let i = self.topology.members_flat[k] as usize;
                let mut out_i = [0.0; 8];
                let jobs = self.province_jobs(i, mode);
                let g = self.local_good[i] as usize;
                if is_vic3 {
                    let emp = self.employed[i].min(self.pop[i][0]);
                    self.employed[i] = emp;
                    let ratio = if jobs > EPS { emp / jobs } else { 1.0 };
                    let pms = self.pm[i];
                    let avg_pm = (pms[0] as f64 + pms[1] as f64 + pms[2] as f64 + pms[3] as f64) * 0.25;
                    let tfp = (1.0 + 0.30 * (self.literacy[i] - 0.15).max(0.0))
                        * (1.0 + pm_era_bonus * (avg_pm * 0.5).min(1.0));
                    let mut mul = (1.0 + K_LAND_ELASTICITY * (1.0 - ratio).max(0.0))
                        * (1.06 + 0.12 * avg_pm)
                        * tfp;
                    let devst = self.devastation[i];
                    if devst > 0.0 {
                        mul *= 1.0 - 0.5 * devst;
                    }
                    if self.controller[i] != 0 && self.owner[i] != 0 && self.controller[i] != self.owner[i] {
                        mul *= 0.70;
                    }
                    let scale = emp * mul * SCALE_CONST;
                    let food_bonus = 1.0 + 0.10 * f64::from(self.water_tier(i));
                    let prod_bonus = 1.0 + 0.08 * f64::from(self.prod_tier(i));
                    let o0 = scale * r0 * food_bonus;
                    let o1 = scale * r1 * prod_bonus;
                    let o2 = scale * r2 * prod_bonus;
                    let o3 = scale * r3 * prod_bonus;
                    let o4 = scale * r4 * prod_bonus;
                    let o5 = scale * r5 * prod_bonus;
                    out_i[0] += o0; d_out[0] += o0; d_stock[0] += o0;
                    out_i[1] += o1; d_out[1] += o1; d_stock[1] += o1;
                    out_i[2] += o2; d_out[2] += o2; d_stock[2] += o2;
                    out_i[3] += o3; d_out[3] += o3; d_stock[3] += o3;
                    out_i[4] += o4; d_out[4] += o4; d_stock[4] += o4;
                    out_i[5] += o5; d_out[5] += o5; d_stock[5] += o5;
                    let og = scale * (0.23 * rates_v3[g] * if g == 0 { season_food * food_bonus } else { prod_bonus });
                    if og > EPS {
                        out_i[g] += og;
                        d_out[g] += og;
                        d_stock[g] += og;
                    }
                    let ws_pm = pms[2] as usize;
                    if ws_pm > 0 {
                        let be2 = self.b_employed[i][2];
                        if be2 > EPS {
                            let want_tools = be2 * (0.0012 * INV_MONTHS) * (ws_pm as f64);
                            let used_tools = want_tools.min((d_stock[2] * 0.15).max(0.0));
                            if used_tools > EPS {
                                d_stock[2] -= used_tools;
                                d_cons[2] += used_tools;
                                let bonus_cloth = used_tools * 1.10 * prod_bonus;
                                let bonus_utensil = used_tools * 0.45 * prod_bonus;
                                out_i[3] += bonus_cloth;
                                d_out[3] += bonus_cloth;
                                d_stock[3] += bonus_cloth;
                                out_i[5] += bonus_utensil;
                                d_out[5] += bonus_utensil;
                                d_stock[5] += bonus_utensil;
                            }
                        }
                    }
                    let mine_pm = pms[3] as usize;
                    if mine_pm > 0 {
                        let be3 = self.b_employed[i][3];
                        if be3 > EPS {
                            let bonus_tool = be3 * (0.0010 * INV_MONTHS) * (mine_pm as f64) * mul;
                            out_i[2] += bonus_tool;
                            d_out[2] += bonus_tool;
                            d_stock[2] += bonus_tool;
                        }
                    }
                } else {
                    let emp = jobs.min(self.pop[i][0]);
                    self.employed[i] = emp;
                    let out = emp * self.prod_rate[i] * SCALE_CONST;
                    if out > EPS {
                        out_i[g] = out;
                        d_out[g] += out;
                        d_stock[g] += out;
                    }
                }
                self.output[i] = out_i;
            }
            self.dom_out[d] = d_out;
            self.dom_stock[d] = d_stock;
            self.dom_consumed[d] = d_cons;
            self.scratch.post_prod[d] = d_stock;
        }
    }

    fn refresh_demand(&mut self) {
        for d in 0..self.num_domains {
            let tp = self.scratch.dom_tier_pop[d];
            let p0 = tp[0] * 0.001;
            let p1 = tp[1] * 0.001;
            let p2 = tp[2] * 0.001;
            for g in 0..NUM_GOODS {
                let a0 = p0 * NEEDS[0][g];
                let a1 = p1 * NEEDS[1][g];
                let a2 = p2 * NEEDS[2][g];
                let dem = a0 + a1 + a2;
                self.dom_demand[d][g] = dem;
                self.dom_topdem[d][g] = a0 * TOP[0][g] + a1 * TOP[1][g] + a2 * TOP[2][g];
                self.dom_unmet[d][g] = dem;
            }
        }
    }

    // ------------------------------------------------------------------
    // Two-pass inter-market trade with per-hop freight + policy tariffs.
    // ------------------------------------------------------------------
    fn trade_passes(&mut self, mode: EngineMode, year: i32) {
        let freight_era = if mode == EngineMode::Vic3 { era_freight_mul(year) } else { 1.0 };
        self.scratch.dom_trade_cost.fill(0.0);
        self.scratch.dom_tariff_rebate.fill(0.0);
        for slot in &mut self.scratch.dom_export_rev {
            *slot = [0.0; 8];
        }
        for d in 0..self.num_domains {
            self.scratch.dom_wealth[d] = self.scratch.dom_open_wealth[d] * 0.35;
        }
        let edges = self.topology.directed_edges.len();
        for _pass in 0..2 {
            for e in 0..edges {
                let (a, b) = self.topology.directed_edges[e];
                let (a, b) = (a as usize, b as usize);
                let mut avail_b = self.scratch.dom_wealth[b];
                if avail_b <= EPS {
                    continue;
                }
                let freight = POLICY_FREIGHT[(self.dom_policy[a] as usize).min(2)] * freight_era;
                let tariff = POLICY_TARIFF[(self.dom_policy[b] as usize).min(2)];
                for g in 0..NUM_GOODS {
                    if self.dom_price[a][g] + freight >= self.dom_price[b][g] {
                        continue;
                    }
                    let ref_a = self.dom_demand[a][g] * (STOCK_CAP_YEARS * TRADE_REF_SHARE);
                    let surplus_a = self.dom_stock[a][g] - ref_a;
                    if surplus_a <= EPS {
                        continue;
                    }
                    let ref_b = self.dom_demand[b][g] * (STOCK_CAP_YEARS * TRADE_REF_SHARE);
                    let gap_b = ref_b - self.dom_stock[b][g];
                    if gap_b <= EPS {
                        continue;
                    }
                    let mut amount = surplus_a.min(gap_b);
                    let unit = PRICE[g] * self.dom_price[a][g];
                    let cost0 = amount * unit;
                    if cost0 > avail_b && cost0 > EPS {
                        amount *= avail_b / cost0;
                    }
                    if amount <= EPS {
                        continue;
                    }
                    let cost = amount * unit;
                    avail_b = (avail_b - cost).max(0.0);
                    self.scratch.dom_trade_cost[b] += cost;
                    self.dom_stock[a][g] -= amount;
                    self.dom_stock[b][g] += amount;
                    self.dom_paid[b][g] += amount;
                    self.dom_export[a][g] += amount;
                    self.dom_import[b][g] += amount;
                    let fee = cost * tariff;
                    self.dom_tariff[b] += fee;
                    self.dom_cum_tariff[b] += fee;
                    self.scratch.dom_tariff_rebate[b] += fee;
                    self.scratch.dom_export_rev[a][g] += cost - fee;
                    self.dom_unmet[b][g] = (self.dom_unmet[b][g] - amount).max(0.0);
                    if avail_b <= EPS {
                        break;
                    }
                }
                self.scratch.dom_wealth[b] = avail_b;
            }
        }
        for d in 0..self.num_domains {
            let cost = self.scratch.dom_trade_cost[d];
            let rebate = self.scratch.dom_tariff_rebate[d];
            let mut unit_rev = [0.0; NUM_GOODS];
            let mut any_export = false;
            for g in 0..NUM_GOODS {
                let rev = self.scratch.dom_export_rev[d][g];
                let out = self.dom_out[d][g];
                if rev > EPS && out > EPS {
                    unit_rev[g] = rev / out;
                    any_export = true;
                }
            }
            if cost <= EPS && rebate <= EPS && !any_export {
                continue;
            }
            let open_w = self.scratch.dom_open_wealth[d];
            let retain = if cost > EPS && open_w > EPS { (1.0 - cost / open_w).max(0.0) } else { 1.0 };
            let rebate_per_pop = if rebate > EPS && self.scratch.dom_pop[d] > EPS {
                rebate / self.scratch.dom_pop[d]
            } else {
                0.0
            };
            for &pid in province_slice(&self.topology, d) {
                let i = pid as usize;
                if retain < 1.0 {
                    self.wealth[i][0] *= retain;
                    self.wealth[i][1] *= retain;
                    self.wealth[i][2] *= retain;
                }
                if rebate_per_pop > 0.0 {
                    self.wealth[i][0] += self.pop[i][0] * rebate_per_pop;
                    self.wealth[i][1] += self.pop[i][1] * rebate_per_pop;
                    self.wealth[i][2] += self.pop[i][2] * rebate_per_pop;
                }
                if any_export {
                    let mut total_rev = 0.0;
                    for g in 0..NUM_GOODS {
                        total_rev += self.output[i][g] * unit_rev[g];
                    }
                    if total_rev > EPS {
                        let tax_rate = if mode == EngineMode::Vic3 { self.prov_tax_rate[i] } else { TAX_DEFAULT };
                        Self::credit_producer(
                            &self.pop, &mut self.wage, &mut self.rent, &mut self.profit,
                            &mut self.revenue, &mut self.wealth, &mut self.tax_paid,
                            i, total_rev, tax_rate,
                        );
                    }
                }
            }
        }
    }

    /// Takes the touched buffers as disjoint `&mut` slices so callers may keep
    /// an immutable borrow of `self.topology` (via `province_slice`) alive while
    /// crediting producers — without cloning the member list or allocating.
    #[inline]
    fn credit_producer(
        pop: &[[f64; 3]],
        wage: &mut [f64],
        rent: &mut [f64],
        profit: &mut [f64],
        revenue: &mut [f64],
        wealth: &mut [[f64; 3]],
        tax_paid: &mut [f64],
        i: usize,
        amount: f64,
        rate: f64,
    ) {
        let v0 = pop[i][0] * BASKET_PER_K[0];
        let v1 = pop[i][1] * BASKET_PER_K[1];
        let v2 = pop[i][2] * BASKET_PER_K[2];
        let total = v0 + v1 + v2;
        if total <= EPS {
            return;
        }
        let wage_v = amount * v0 / total;
        let rent_v = amount * v2 / total;
        let profit_v = amount - wage_v - rent_v;
        wage[i] += wage_v;
        rent[i] += rent_v;
        profit[i] += profit_v;
        revenue[i] += amount;
        wealth[i][0] += wage_v;
        wealth[i][1] += profit_v;
        wealth[i][2] += rent_v;
        let due = (wage_v + profit_v + rent_v).max(0.0) * rate;
        wealth[i][0] = (wealth[i][0] - wage_v * rate).max(0.0);
        wealth[i][1] = (wealth[i][1] - profit_v * rate).max(0.0);
        wealth[i][2] = (wealth[i][2] - rent_v * rate).max(0.0);
        tax_paid[i] += due;
        let pop_sum = pop[i].iter().sum::<f64>().max(EPS);
        for t in 0..NUM_TIERS {
            wealth[i][t] += due * pop[i][t] / pop_sum;
        }
    }

    // ------------------------------------------------------------------
    // Merchant three-stage cycle: buy from a cheaper neighbour, carry stock,
    // sell into the local market.  Merchants never create goods or money.
    // ------------------------------------------------------------------
    fn merchant_cycle(&mut self, mode: EngineMode) {
        for slot in &mut self.scratch.dom_export_rev {
            *slot = [0.0; 8];
        }
        for d in 0..self.num_domains {
            let neighbors = &self.topology.domains[d].neighbors;
            let mut middle_wealth = 0.0;
            let mut upper_wealth = 0.0;
            let mut middle_pop = 0.0;
            let mut upper_pop = 0.0;
            let mut total_w = 0.0;
            for &pid in province_slice(&self.topology, d) {
                let i = pid as usize;
                total_w += self.wealth[i][0] + self.wealth[i][1] + self.wealth[i][2];
                middle_wealth += self.wealth[i][1];
                upper_wealth += self.wealth[i][2];
                middle_pop += self.pop[i][1];
                upper_pop += self.pop[i][2];
            }
            let mu_w = middle_wealth + upper_wealth;
            self.mer_pop[d] = (middle_pop + upper_pop) * MER_POP_SHARE;
            self.mer_cap[d] = mu_w * MER_CAPITAL_SHARE;
            let mut mu_buy_debit = 0.0;
            let mut all_sell_debit = 0.0;
            let mut mu_sell_credit = 0.0;

            for g in 0..NUM_GOODS {
                let cap = self.dom_topdem[d][g] * MER_STOCK_YEARS;
                let local_cap = self.dom_topdem[d][g] * MER_LOCAL_CAP_YEARS;
                if self.mer_stock[d][g] < cap {
                    let mut best = usize::MAX;
                    let mut best_price = f64::INFINITY;
                    let dom_pg = self.dom_price[d][g];
                    for &n in neighbors {
                        let n = n as usize;
                        let freight = POLICY_FREIGHT[(self.dom_policy[n] as usize).min(2)];
                        let quote = self.dom_price[n][g] + freight + MER_MARGIN;
                        if quote < best_price
                            && quote < dom_pg
                            && self.dom_stock[n][g]
                                > self.dom_demand[n][g] * (STOCK_CAP_YEARS * TRADE_REF_SHARE) + EPS
                        {
                            best = n;
                            best_price = quote;
                        }
                    }
                    if best != usize::MAX {
                        let unit = PRICE[g] * self.dom_price[best][g];
                        let headroom = (local_cap - self.dom_stock[d][g]).max(0.0);
                        let capital = (self.mer_cap[d] - self.mer_borrow[d]).max(0.0);
                        let mut amount = (cap - self.mer_stock[d][g]).min(headroom).min(cap * (0.5 / MONTHS));
                        if unit > EPS {
                            amount = amount.min(capital / unit);
                        }
                        if amount > EPS {
                            let cost = amount * unit;
                            self.dom_stock[best][g] -= amount;
                            self.dom_export[best][g] += amount;
                            self.dom_import[d][g] += amount;
                            self.mer_stock[d][g] += amount;
                            self.mer_cost[d][g] += cost;
                            self.mer_buy[d][g] += amount;
                            self.mer_pay[d] += cost;
                            self.mer_borrow[d] += cost;
                            if mu_w > EPS {
                                mu_buy_debit += cost;
                                self.scratch.dom_export_rev[best][g] += cost;
                            } else {
                                self.mer_short[d] += cost;
                            }
                        } else {
                            self.mer_short[d] += (cap - self.mer_stock[d][g]) * 0.001;
                        }
                    }
                }
                if self.mer_stock[d][g] > EPS {
                    let avg_cost = self.mer_cost[d][g] / self.mer_stock[d][g];
                    if self.dom_price[d][g] * PRICE[g] >= avg_cost * (1.0 + MER_MARGIN) {
                        let gap = (self.dom_demand[d][g] * (STOCK_CAP_YEARS * TRADE_REF_SHARE)
                            - self.dom_stock[d][g]).max(0.0);
                        let amount = self.mer_stock[d][g].min(gap).min(cap / MONTHS);
                        if amount > EPS {
                            let revenue = amount * PRICE[g] * self.dom_price[d][g];
                            let basis = avg_cost * amount;
                            self.mer_stock[d][g] -= amount;
                            self.mer_cost[d][g] = (self.mer_cost[d][g] - basis).max(0.0);
                            self.dom_stock[d][g] += amount;
                            self.dom_paid[d][g] += amount;
                            self.mer_sell[d][g] += amount;
                            self.mer_rev[d] += revenue;
                            let gain = revenue - basis;
                            self.mer_profit[d] += gain;
                            self.mer_cum_profit[d] += gain;
                            if total_w > EPS {
                                all_sell_debit += revenue;
                            }
                            if mu_w > EPS {
                                mu_sell_credit += revenue;
                            }
                        }
                    }
                }
            }
            if mu_buy_debit > EPS || all_sell_debit > EPS || mu_sell_credit > EPS {
                let all_scale = if all_sell_debit > EPS && total_w > EPS {
                    (1.0 - all_sell_debit / total_w).max(0.0)
                } else { 1.0 };
                let mu_delta = if mu_w > EPS { (mu_sell_credit - mu_buy_debit) / mu_w } else { 0.0 };
                for &pid in province_slice(&self.topology, d) {
                    let i = pid as usize;
                    let w1_orig = self.wealth[i][1];
                    let w2_orig = self.wealth[i][2];
                    if all_scale < 1.0 {
                        self.wealth[i][0] *= all_scale;
                        self.wealth[i][1] *= all_scale;
                        self.wealth[i][2] *= all_scale;
                    }
                    if mu_delta != 0.0 {
                        self.wealth[i][1] = (self.wealth[i][1] + w1_orig * mu_delta).max(0.0);
                        self.wealth[i][2] = (self.wealth[i][2] + w2_orig * mu_delta).max(0.0);
                    }
                }
            }
        }
        for d in 0..self.num_domains {
            let mut unit_rev = [0.0; NUM_GOODS];
            let mut any_export = false;
            for g in 0..NUM_GOODS {
                let rev = self.scratch.dom_export_rev[d][g];
                let out = self.dom_out[d][g];
                if rev > EPS && out > EPS {
                    unit_rev[g] = rev / out;
                    any_export = true;
                }
            }
            if !any_export { continue; }
            for &pid in province_slice(&self.topology, d) {
                let i = pid as usize;
                let mut total_rev = 0.0;
                for g in 0..NUM_GOODS {
                    total_rev += self.output[i][g] * unit_rev[g];
                }
                if total_rev > EPS {
                    let tax_rate = if mode == EngineMode::Vic3 { self.prov_tax_rate[i] } else { TAX_DEFAULT };
                    Self::credit_producer(
                        &self.pop, &mut self.wage, &mut self.rent, &mut self.profit,
                        &mut self.revenue, &mut self.wealth, &mut self.tax_paid,
                        i, total_rev, tax_rate,
                    );
                }
            }
        }
    }

    // ------------------------------------------------------------------
    // Serial four-tier consumption + over-cap buying.
    // ------------------------------------------------------------------
    fn consume<const VIC3: bool>(&mut self) {
        const INV_12000: f64 = 1.0 / (1000.0 * MONTHS);
        const INV_NEEDS: [[f64; NUM_GOODS]; NUM_TIERS] = {
            let mut inverse = NEEDS;
            let mut t = 0;
            while t < NUM_TIERS {
                let mut g = 0;
                while g < NUM_GOODS {
                    inverse[t][g] = 1.0 / NEEDS[t][g];
                    g += 1;
                }
                t += 1;
            }
            inverse
        };
        for d in 0..self.num_domains {
            let tier_pop = self.scratch.dom_tier_pop[d];
            let mut reserve = [0.0; NUM_GOODS];
            let mut dom_unit_px = [0.0; NUM_GOODS];
            let mut quota = [[0.0; NUM_GOODS]; NUM_TIERS];
            let mut stock = self.dom_stock[d];
            let mut paid_pool = self.dom_paid[d];
            let mut sales = self.dom_sales[d];
            let mut consumed = self.dom_consumed[d];
            let mut unmet = self.dom_unmet[d];

            for g in 0..NUM_GOODS {
                reserve[g] = self.dom_demand[d][g] * (STOCK_CAP_YEARS * TRADE_REF_SHARE);
                dom_unit_px[g] = PRICE[g] * self.dom_price[d][g];
                let w0 = tier_pop[0] * INV_12000 * NEEDS[0][g] * TOP[0][g];
                let w1 = tier_pop[1] * INV_12000 * NEEDS[1][g] * TOP[1][g];
                let w2 = tier_pop[2] * INV_12000 * NEEDS[2][g] * TOP[2][g];
                let denom = w0 + w1 + w2;
                if denom > EPS {
                    let s = stock[g].max(0.0) / denom;
                    quota[0][g] = s * w0;
                    quota[1][g] = s * w1;
                    quota[2][g] = s * w2;
                }
            }

            let ma = self.topology.member_offsets[d] as usize;
            let mb = self.topology.member_offsets[d + 1] as usize;

            // Pass 1: Basic survival & comfort ladder for ALL provinces in domain d
            // before any rich class runs luxury over_buy.
            let dp = self.dom_price[d];
            for k in ma..mb {
                let i = self.topology.members_flat[k] as usize;
                let unit_px = if VIC3 {
                    let mapi = self.mapi[i];
                    let inv_mapi = 1.0 - mapi;
                    let devast = self.devastation[i];
                    let local_other = inv_mapi * (1.04 + 0.45 * devast);
                    let local_own = inv_mapi * (0.94 + 0.30 * devast);
                    let lg = self.local_good[i] as usize;
                    let mut upx = [0.0; NUM_GOODS];
                    for g in 0..NUM_GOODS {
                        upx[g] = PRICE[g] * clamp(mapi * dp[g] + local_other, PRICE_HARD_MIN, PRICE_HARD_MAX);
                    }
                    upx[lg] = PRICE[lg] * clamp(mapi * dp[lg] + local_own, PRICE_HARD_MIN, PRICE_HARD_MAX);
                    self.local_price[i] = upx;
                    upx
                } else {
                    dom_unit_px
                };
                let sol_adj = if VIC3 {
                    LITERACY_BONUS * self.literacy[i] - DEVASTATION_SOL_PENALTY * self.devastation[i]
                } else {
                    0.0
                };
                for t in 0..NUM_TIERS {
                    let pop_scale = self.pop[i][t] * INV_12000;
                    let needs = NEEDS[t];
                    let top = TOP[t];
                    let base = [
                        pop_scale * needs[0], pop_scale * needs[1], pop_scale * needs[2], pop_scale * needs[3],
                        pop_scale * needs[4], pop_scale * needs[5], pop_scale * needs[6], pop_scale * needs[7],
                    ];
                    let step_base = [
                        base[0] * top[0], base[1] * top[1], base[2] * top[2], base[3] * top[3],
                        base[4] * top[4], base[5] * top[5], base[6] * top[6], base[7] * top[7],
                    ];
                    let mut remaining = self.wealth[i][t];
                    let mut bought = [0.0; NUM_GOODS];
                    let mut spent = 0.0;
                    let mut reached = 0u8;
                    let max_g = if t == 0 { 6 } else { NUM_GOODS };
                    let mut full_cost = 0.0;
                    let mut can_fast = true;
                    for g in 0..max_g {
                        let sb = step_base[g];
                        if sb > EPS {
                            if sb > stock[g] || sb > quota[t][g] {
                                can_fast = false;
                                break;
                            }
                            full_cost += sb * unit_px[g];
                        }
                    }
                    if can_fast && remaining >= full_cost {
                        // Exact single-pass collapse of all 4 ladder levels (sum(dw) == 1.0).
                        for g in 0..max_g {
                            let take = step_base[g];
                            if take > EPS {
                                quota[t][g] = (quota[t][g] - take).max(0.0);
                                let paid = take.min(paid_pool[g].max(0.0));
                                let charge = (take - paid) * unit_px[g];
                                stock[g] -= take;
                                paid_pool[g] -= paid;
                                remaining = (remaining - charge).max(0.0);
                                spent += charge;
                                bought[g] = take;
                                sales[g] += charge;
                                consumed[g] += take;
                                unmet[g] = (unmet[g] - take).max(0.0);
                            }
                        }
                        reached = 4;
                    } else {
                        let mut prev = 0.0;
                        for (level, &w) in STEP_WEIGHTS.iter().enumerate() {
                            let dw = w - prev;
                            prev = w;
                            let mut inc = [0.0; NUM_GOODS];
                            let mut cost = 0.0;
                            for g in 0..max_g {
                                let q = step_base[g] * dw;
                                inc[g] = q;
                                if q > EPS {
                                    cost += q.min(stock[g].max(0.0)) * unit_px[g];
                                }
                            }
                            if cost <= EPS {
                                reached = (level + 1) as u8;
                                continue;
                            }
                            let ratio = (remaining / cost).min(1.0);
                            if ratio <= 1e-9 {
                                break;
                            }
                            for g in 0..max_g {
                                let q = inc[g];
                                if q <= EPS {
                                    continue;
                                }
                                let take = (q * ratio).min(quota[t][g]).min(stock[g]).max(0.0);
                                quota[t][g] = (quota[t][g] - take).max(0.0);
                                if take > EPS {
                                    let paid = take.min(paid_pool[g].max(0.0));
                                    let charge = (take - paid) * unit_px[g];
                                    stock[g] -= take;
                                    paid_pool[g] -= paid;
                                    remaining = (remaining - charge).max(0.0);
                                    spent += charge;
                                    bought[g] += take;
                                    sales[g] += charge;
                                    consumed[g] += take;
                                    unmet[g] = (unmet[g] - take).max(0.0);
                                }
                            }
                            let complete = ratio >= 1.0 - 1e-9;
                            reached = if complete { (level + 1) as u8 } else { level as u8 };
                            if !complete {
                                break;
                            }
                        }
                    }
                    self.wealth[i][t] = remaining;
                    self.spent[i][t] = spent;
                    self.bought[i][t] = bought;
                    self.step_reached[i][t] = reached;
                    let sat = &mut self.sat[i][t];
                    if reached == 4 && can_fast {
                        for g in 0..NUM_GOODS {
                            sat[g] = if base[g] > EPS { top[g] } else { 1.0 };
                        }
                    } else {
                        let inv_pop = if VIC3 { pop_scale.recip() } else { 0.0 };
                        for g in 0..NUM_GOODS {
                            let b = base[g];
                            sat[g] = if b <= EPS {
                                1.0
                            } else {
                                let satisfaction = if VIC3 {
                                    bought[g] * inv_pop * INV_NEEDS[t][g]
                                } else {
                                    bought[g] / b
                                };
                                satisfaction.min(OVER_CAP + 1e-6)
                            };
                        }
                    }
                    let food = sat[0];
                    let life = (sat[1] + sat[2]) * 0.5;
                    let comfort = (sat[3] + sat[4] + sat[5]) * (1.0 / 3.0);
                    let luxury = (sat[6] + sat[7]) * 0.5;
                    let sol = 10.0 * (0.45 * food + 0.30 * life + 0.17 * comfort + 0.08 * luxury);
                    self.sol[i][t] = sol;
                    self.sol_eff[i][t] = if VIC3 { clamp(sol + sol_adj, 0.0, 10.0) } else { sol };
                }
            }

            // Pass 2: Over-buy (ONLY runs when surplus above reserve exists; updates SoL only on buyers).
            let mut any_surplus = false;
            for g in 0..NUM_GOODS {
                if stock[g] > reserve[g] + EPS {
                    any_surplus = true;
                    break;
                }
            }
            if any_surplus {
                for k in ma..mb {
                    let i = self.topology.members_flat[k] as usize;
                    let need_over = (self.step_reached[i][0] >= 4 && self.wealth[i][0] > EPS)
                        || (self.step_reached[i][1] >= 4 && self.wealth[i][1] > EPS)
                        || (self.step_reached[i][2] >= 4 && self.wealth[i][2] > EPS);
                    if !need_over {
                        continue;
                    }
                    let unit_px = if VIC3 { self.local_price[i] } else { dom_unit_px };
                    for t in 0..NUM_TIERS {
                        if self.step_reached[i][t] < 4 || self.wealth[i][t] <= EPS {
                            continue;
                        }
                        let pop_scale = self.pop[i][t] * INV_12000;
                        let needs = NEEDS[t];
                        let top = TOP[t];
                        let bought = &mut self.bought[i][t];
                        let mut inc = [0.0; NUM_GOODS];
                        let mut cost = 0.0;
                        for g in 0..NUM_GOODS {
                            if top[g] <= 0.0 { continue; }
                            let avail = stock[g] - reserve[g];
                            if avail <= EPS { continue; }
                            let b = pop_scale * needs[g];
                            if b <= EPS { continue; }
                            let cap_g = if VIC3 && g == 0 { 1.40 } else { OVER_CAP };
                            let q = (b * cap_g - bought[g]).max(0.0).min(avail * 0.25);
                            if q <= EPS { continue; }
                            inc[g] = q;
                            cost += q * unit_px[g];
                        }
                        if cost > EPS {
                            // Each offer is already capped at one quarter of the stock above reserve.
                            let ratio = (self.wealth[i][t] / cost).min(1.0);
                            if ratio > 1e-9 {
                                let mut rem = self.wealth[i][t];
                                let mut sp = self.spent[i][t];
                                let sat = &mut self.sat[i][t];
                                let inv_pop = if VIC3 { pop_scale.recip() } else { 0.0 };
                                for g in 0..NUM_GOODS {
                                    if inc[g] > EPS {
                                        let take = (inc[g] * ratio).min(stock[g].max(0.0));
                                        if take > EPS {
                                            let paid = take.min(paid_pool[g].max(0.0));
                                            let charge = (take - paid) * unit_px[g];
                                            stock[g] -= take;
                                            paid_pool[g] -= paid;
                                            rem = (rem - charge).max(0.0);
                                            sp += charge;
                                            bought[g] += take;
                                            sales[g] += charge;
                                            consumed[g] += take;
                                            unmet[g] = (unmet[g] - take).max(0.0);
                                            let satisfaction = if VIC3 {
                                                bought[g] * inv_pop * INV_NEEDS[t][g]
                                            } else {
                                                bought[g] / (pop_scale * needs[g])
                                            };
                                            sat[g] = satisfaction.min(OVER_CAP + 1e-6);
                                        }
                                    }
                                }
                                self.wealth[i][t] = rem;
                                self.spent[i][t] = sp;
                                let food = sat[0];
                                let life = (sat[1] + sat[2]) * 0.5;
                                let comfort = (sat[3] + sat[4] + sat[5]) * (1.0 / 3.0);
                                let luxury = (sat[6] + sat[7]) * 0.5;
                                let sol = 10.0 * (0.45 * food + 0.30 * life + 0.17 * comfort + 0.08 * luxury);
                                self.sol[i][t] = sol;
                                self.sol_eff[i][t] = if VIC3 {
                                    clamp(
                                        sol + LITERACY_BONUS * self.literacy[i]
                                            - DEVASTATION_SOL_PENALTY * self.devastation[i],
                                        0.0,
                                        10.0,
                                    )
                                } else {
                                    sol
                                };
                            }
                        }
                    }
                }
            }

            self.dom_stock[d] = stock;
            self.dom_paid[d] = paid_pool;
            self.dom_sales[d] = sales;
            self.dom_consumed[d] = consumed;
            self.dom_unmet[d] = unmet;
        }
    }

    fn allocate_revenue(&mut self, mode: EngineMode) {
        for d in 0..self.num_domains {
            let mut unit_rev = [0.0; NUM_GOODS];
            let mut any_sales = false;
            for g in 0..NUM_GOODS {
                let out = self.dom_out[d][g];
                let sales = self.dom_sales[d][g];
                if out > EPS && sales > EPS {
                    unit_rev[g] = sales / out;
                    any_sales = true;
                }
            }
            if !any_sales {
                continue;
            }
            for &pid in province_slice(&self.topology, d) {
                let i = pid as usize;
                let mut total_rev = 0.0;
                for g in 0..NUM_GOODS {
                    total_rev += self.output[i][g] * unit_rev[g];
                }
                if total_rev <= EPS {
                    continue;
                }
                let tax_rate = if mode == EngineMode::Vic3 { self.prov_tax_rate[i] } else { TAX_DEFAULT };
                Self::credit_producer(
                    &self.pop,
                    &mut self.wage,
                    &mut self.rent,
                    &mut self.profit,
                    &mut self.revenue,
                    &mut self.wealth,
                    &mut self.tax_paid,
                    i,
                    total_rev,
                    tax_rate,
                );
            }
        }
    }

    fn update_prices(&mut self, mode: EngineMode) {
        for d in 0..self.num_domains {
            for g in 0..NUM_GOODS {
                let base_dem = if mode == EngineMode::Vic3 {
                    self.dom_topdem[d][g].max(self.dom_demand[d][g] * 0.25)
                } else {
                    self.dom_demand[d][g]
                };
                let ref_level = base_dem * STOCK_CAP_YEARS * TRADE_REF_SHARE;
                let avg = self.dom_stock[d][g] + self.mer_stock[d][g] * 0.5;
                let target = if avg > EPS {
                    clamp(1.0 + PRICE_TARGET_K * (ref_level / avg - 1.0), PRICE_HARD_MIN, PRICE_HARD_MAX)
                } else {
                    PRICE_HARD_MAX
                };
                let old = self.dom_price[d][g];
                self.dom_price[d][g] = clamp(
                    old * (1.0 - PRICE_SMOOTH) + target * PRICE_SMOOTH,
                    PRICE_HARD_MIN,
                    PRICE_HARD_MAX,
                );
            }
        }
    }

    fn settle_stock(&mut self, mode: EngineMode) {
        self.max_residual = 0.0;
        for d in 0..self.num_domains {
            for g in 0..NUM_GOODS {
                let loss = self.dom_stock[d][g].max(0.0) * LOSS_RATE_PER_YEAR[g] / MONTHS;
                self.dom_stock[d][g] = (self.dom_stock[d][g] - loss).max(0.0);
                self.dom_loss[d][g] = loss;
                let cap = self.dom_demand[d][g] * STOCK_CAP_YEARS;
                let spoil = (self.dom_stock[d][g] - cap).max(0.0);
                self.dom_stock[d][g] -= spoil;
                self.dom_spoil[d][g] = spoil;

                let open = self.scratch.open_local[d][g] + self.scratch.open_mer[d][g];
                let close = self.dom_stock[d][g] + self.mer_stock[d][g];
                let expected = open + self.dom_out[d][g] + self.dom_import[d][g]
                    - self.dom_export[d][g]
                    - self.dom_consumed[d][g]
                    - self.dom_loss[d][g]
                    - self.dom_spoil[d][g];
                let residual = (close - expected).abs();
                if residual > self.max_residual {
                    self.max_residual = residual;
                }

            }
            let _ = mode;
        }
    }

    fn population_feedback(&mut self, mode: EngineMode, year: i32) -> f64 {
        let lit_era = era_lit_mul(year);
        let is_vic3 = mode == EngineMode::Vic3;
        let mut pop_total = 0.0;
        for &pid in &self.active_provs {
            let i = pid as usize;
            let health_tier = if is_vic3 { self.health_tier(i) } else { 0 };
            let health_relief = if is_vic3 {
                0.00015 * f64::from(health_tier)
            } else {
                0.0
            };
            for t in 0..NUM_TIERS {
                let sol = self.sol_eff[i][t];
                let dev = clamp((sol - SOL_TARGET[t]) / POP_SOL_SPAN, -1.0, 1.0);
                let birth = POP_BIRTH_MONTH * (1.0 + POP_SOL_SENS * dev);
                let hunger = (TOP[t][0] - self.sat[i][t][0]).max(0.0);
                let hunger_excess = POP_DEATH_MONTH * POP_HUNGER_K * hunger * hunger * POP_HUNGER_W[t];
                let death = (POP_DEATH_MONTH_MAX.min(POP_DEATH_MONTH + hunger_excess) - health_relief)
                    .max(0.0);
                let rate = birth - death;
                let prev = self.pop[i][t];
                let next = (prev * (1.0 + rate)).max(POP_FLOOR);
                self.pop[i][t] = next;
                self.pop_nat_ytd[i][t] += next - prev;
            }
            pop_total += self.pop[i][0] + self.pop[i][1] + self.pop[i][2];
            if is_vic3 {
                let literate_gain = 3.0 * lit_era * (0.00035 * (1.0 - self.literacy[i])
                    + self.b_employed[i][6] * 1e-5
                    + self.dom_tax_rate[self.domain[i] as usize][0] * 1e-5)
                    + 0.0002 * f64::from(self.edu_tier(i));
                let literate_loss = 3.0 * 0.00012 * self.devastation[i];
                self.literacy[i] = clamp(
                    self.literacy[i] + literate_gain - literate_loss,
                    0.01,
                    0.99,
                );
            }
        }
        pop_total
    }

    fn migrate(&mut self, mode: EngineMode) {
        self.migration_residual = 0.0;
        let vic3 = mode == EngineMode::Vic3;
        let (rate, cap, pole_cap, min_delta) = if vic3 {
            (MIGRATE_RATE / MONTHS, MIGRATE_CAP / MONTHS, MIGRATE_POLE_CAP / MONTHS, 0.25)
        } else {
            (MIGRATE_RATE, MIGRATE_CAP, MIGRATE_POLE_CAP, MIGRATE_MIN_SOL_DELTA)
        };
        for d in 0..self.num_domains {
            let pole = self.topology.domains[d].anchor as usize;
            let pole_pop = self.pop[pole];
            let active_tier = [
                pole_pop[0] > MIGRATE_POLE_FLOOR,
                pole_pop[1] > MIGRATE_POLE_FLOOR,
                pole_pop[2] > MIGRATE_POLE_FLOOR,
            ];
            if !(active_tier[0] || active_tier[1] || active_tier[2]) {
                continue;
            }
            let pole_sol = self.sol_eff[pole];
            let headroom = if vic3 { self.migration_headroom(pole) } else { 1.0 };
            let mut nom_in = [0.0; NUM_TIERS];
            let members = province_slice(&self.topology, d);
            for &pid in members {
                let i = pid as usize;
                if i == pole { continue; }
                let s = self.sol_eff[i];
                let p = self.pop[i];
                for t in 0..NUM_TIERS {
                    if !active_tier[t] { continue; }
                    let delta = pole_sol[t] - s[t];
                    if delta > min_delta {
                        let rate = (delta * rate).min(cap);
                        nom_in[t] += p[t] * rate;
                    }
                }
            }
            let mut scale_in = [0.0; NUM_TIERS];
            let mut any_move = false;
            for t in 0..NUM_TIERS {
                if active_tier[t] && nom_in[t] > EPS {
                    scale_in[t] = (pole_cap * pole_pop[t] / nom_in[t]).min(1.0) * headroom;
                    any_move = true;
                }
            }
            if !any_move { continue; }
            let mut pole_gain = [0.0; NUM_TIERS];
            for &pid in members {
                let i = pid as usize;
                if i == pole { continue; }
                let s = self.sol_eff[i];
                for t in 0..NUM_TIERS {
                    if scale_in[t] <= 0.0 { continue; }
                    let delta = pole_sol[t] - s[t];
                    if delta > min_delta {
                        let rate = (delta * rate).min(cap);
                        let moved = self.pop[i][t] * rate * scale_in[t];
                        self.pop[i][t] -= moved;
                        self.pop_mig_ytd[i][t] -= moved;
                        pole_gain[t] += moved;
                    }
                }
            }
            for t in 0..NUM_TIERS {
                self.pop[pole][t] += pole_gain[t];
                self.pop_mig_ytd[pole][t] += pole_gain[t];
            }
        }
        // Semi-annual inter-domain refugee & commercial hub migration along trade links
        // (Vic3 only; strictly conservative transfer between neighboring hub anchors).
        if mode == EngineMode::Vic3 && self.month_index % 6 == 0 {
            let n_edges = self.topology.trade_edges.len();
            for e in 0..n_edges {
                let (da, db) = self.topology.trade_edges[e];
                let pa = self.topology.domains[da as usize].anchor as usize;
                let pb = self.topology.domains[db as usize].anchor as usize;
                if pa == pb {
                    continue;
                }
                let sol_a = self.sol_eff[pa][0];
                let sol_b = self.sol_eff[pb][0];
                let (src_p, dst_p, gap) = if sol_b > sol_a + 1.0 && sol_a < 4.5 {
                    (pa, pb, sol_b - sol_a)
                } else if sol_a > sol_b + 1.0 && sol_b < 4.5 {
                    (pb, pa, sol_a - sol_b)
                } else {
                    continue;
                };
                let rate = (gap * 0.0005).min(0.0025);
                let headroom = self.migration_headroom(dst_p);
                for t in 0..NUM_TIERS {
                    if self.pop[src_p][t] > MIGRATE_POLE_FLOOR * 2.0 && self.pop[dst_p][t] > MIGRATE_POLE_FLOOR {
                        let moved = (self.pop[src_p][t] * rate).min(self.pop[dst_p][t] * 0.01) * headroom;
                        self.pop[src_p][t] -= moved;
                        self.pop[dst_p][t] += moved;
                        self.pop_mig_ytd[src_p][t] -= moved;
                        self.pop_mig_ytd[dst_p][t] += moved;
                    }
                }
            }
        }
    }

    #[inline]
    fn migration_headroom(&self, pid: usize) -> f64 {
        (self.province_jobs(pid, EngineMode::Vic3) / self.pop[pid][0].max(EPS)).min(1.5) / 1.5
    }

    #[inline]
    pub fn total_pop(&self) -> f64 {
        let mut s = 0.0;
        for &pid in &self.active_provs {
            for v in self.pop[pid as usize] {
                s += v;
            }
        }
        s
    }

    fn vic3_post_step(&mut self) -> (f64, f64, f64) {
        self.scratch.clear_countries();
        let mut last_tag = u64::MAX;
        let mut last_idx = 0usize;
        let mut pop_sum = 0.0;
        let mut lower = 0.0;
        let mut lower_weight = 0.0;
        for d in 0..self.num_domains {
            let ma = self.topology.member_offsets[d] as usize;
            let mb = self.topology.member_offsets[d + 1] as usize;
            let tariff_per_prov = self.dom_tariff[d] / ((mb - ma).max(1) as f64);
            for k in ma..mb {
                let i = self.topology.members_flat[k] as usize;
                let p = self.pop[i];
                let p_raw = p[0] + p[1] + p[2];
                pop_sum += p_raw;
                let pop = p_raw.max(EPS);
                let se = self.sol_eff[i];
                lower += se[0] * p[0];
                lower_weight += p[0];

                let (mt, commercial) = self.mt_outputs(i, d);
                self.scratch.mt_channels[i] = mt_signature(&mt);
                let tag = self.owner[i];
                if tag == 0 {
                    continue;
                }
                let idx = if tag == last_tag {
                    last_idx
                } else {
                    let sidx = self.scratch.country_slot(tag);
                    last_tag = tag;
                    last_idx = sidx;
                    sidx
                };
                let c = &mut self.scratch.country[idx];
                let tp = self.tax_paid[i];
                c.net_tax += tp;
                c.tax_total += tp;
                c.tariff += tariff_per_prov;
                if self.any_subsidy {
                    let sub = self.subsidy[i];
                    c.subsidy += sub[0] + sub[1] + sub[2] + sub[3] + sub[4] + sub[5] + sub[6] + sub[7];
                }
                c.pop_total += pop;
                c.devast_pop += pop * self.devastation[i];
                c.sol_weighted += se[0] * p[0] + se[1] * p[1] + se[2] * p[2];
                c.gdp += commercial * MONTHS * DUCATS_PER_SHADOW_MONEY;
            }
        }
        (pop_sum, lower, lower_weight)
    }

    /// Recomputes the O(1) `prov_tax_rate` cache from `dom_tax_rate` + `country_tax_overrides`.
    pub(crate) fn sync_prov_tax_rates(&mut self) {
        for &pid in &self.active_provs {
            let i = pid as usize;
            let d = self.domain[i] as usize;
            let fallback = clamp(self.dom_tax_rate[d][0], 0.0, TAX_MAX);
            self.prov_tax_rate[i] = country_tax_for(&self.country_tax_overrides, self.owner[i], fallback);
        }
    }

    /// Computes exact MAPI-adjusted local price multiplier for province `pid`, good `g`.
    #[inline]
    pub(crate) fn effective_local_price(&self, pid: usize, d: usize, g: usize) -> f64 {
        let dp = self.dom_price[d][g];
        if pid >= self.active.len() || !self.active[pid] {
            return dp;
        }
        let mapi = self.mapi[pid];
        if mapi >= 1.0 - 1e-9 {
            return dp;
        }
        let inv_mapi = 1.0 - mapi;
        let devast = self.devastation[pid];
        let local_term = if g == self.local_good[pid] as usize {
            inv_mapi * (0.94 + 0.30 * devast)
        } else {
            inv_mapi * (1.04 + 0.45 * devast)
        };
        clamp(mapi * dp + local_term, PRICE_HARD_MIN, PRICE_HARD_MAX)
    }

    /// Returns the effective tax rate applied to province `pid` for UI projection.
    #[inline]
    pub(crate) fn effective_tax_rate(&self, pid: usize, d: usize, kind: usize) -> f64 {
        if kind == 0 && pid < self.prov_tax_rate.len() && self.active[pid] {
            self.prov_tax_rate[pid]
        } else {
            self.dom_tax_rate[d][kind.min(NUM_TAX_KINDS - 1)]
        }
    }

    /// Semi-annual Victoria 3 AI Economic Governor.
    /// Adjusts AI countries' fiscal tax rates from population-weighted SoL and
    /// devastation, and AI domains' trade policies while preserving manual overrides.
    fn vic3_ai_governor(&mut self) {
        let mut tax_changed = false;
        for c in &self.scratch.country {
            if !c.used || c.tag == 0 || c.pop_total <= EPS {
                continue;
            }
            if self.manual_tax_tags.contains(&c.tag) {
                continue;
            }
            let avg_devast = c.devast_pop / c.pop_total;
            let avg_sol = c.sol_weighted / c.pop_total;
            let target = if avg_devast > 0.15 {
                0.24 // Emergency war taxation
            } else if avg_sol < 4.5 {
                0.06 // Tax relief during low standard of living
            } else if avg_sol > 6.5 {
                0.14 // Prosperity dividend
            } else {
                TAX_DEFAULT
            };
            if let Some(entry) = self.country_tax_overrides.iter_mut().find(|(t, _)| *t == c.tag) {
                let next = clamp(entry.1 * 0.5 + target * 0.5, 0.05, TAX_MAX);
                if (next - entry.1).abs() > 1e-4 {
                    entry.1 = next;
                    tax_changed = true;
                }
            } else if (target - TAX_DEFAULT).abs() > 1e-4 && self.country_tax_overrides.len() < 512 {
                let next = clamp(TAX_DEFAULT * 0.5 + target * 0.5, 0.05, TAX_MAX);
                self.country_tax_overrides.push((c.tag, next));
                tax_changed = true;
            }
        }
        if tax_changed {
            self.sync_prov_tax_rates();
        }
        for d in 0..self.num_domains {
            if self.manual_policy_doms[d] {
                continue;
            }
            let food_px = self.dom_price[d][0];
            let cloth_px = self.dom_price[d][3];
            let utensil_px = self.dom_price[d][5];
            self.dom_policy[d] = if food_px > 1.38 {
                0 // Free Trade: lower freight & tariffs to import staple food
            } else if food_px < 1.15 && (cloth_px < 0.90 || utensil_px < 0.90) {
                2 // Protectionist: shield abundant domestic workshops
            } else {
                1 // Balanced
            };
        }
    }

    /// Rebuild transient feedback from restored state without running a month.
    pub(crate) fn refresh_feedback(
        &mut self,
        date: Eu4Date,
        mode: EngineMode,
        provinces: &mut Vec<ProvinceFeedback>,
        countries: &mut Vec<CountryFeedback>,
    ) {
        if mode == EngineMode::Vic3 {
            self.vic3_post_step();
        }
        self.emit_feedback(date, true, false, mode, provinces, countries);
    }

    fn calculate_mt(&self, i: usize) -> ProvinceFeedback {
        self.mt_outputs(i, usize::from(self.domain[i])).0
    }

    #[inline]
    fn mt_outputs(&self, i: usize, d: usize) -> (ProvinceFeedback, f64) {
        let dev = self.dev[i];
        let devast = self.devastation[i];
        let occupied = self.occupied(i);
        let road = self.road_tier(i);
        let port = self.port_tier(i);
        let water = self.water_tier(i);
        let trade_b = self.trade_tier(i);
        let tax_rate = self.prov_tax_rate[i];
        let assessed_dues = 0.50 * dev;
        let tax_mul = (1.0 + 0.04 * f64::from(road)) * (1.0 - devast)
            * if occupied { 0.5 } else { 1.0 };
        let tax_floor = if tax_rate > EPS && tax_mul > EPS { 1 } else { 0 };
        let tax = (self.tax_paid[i] * MONTHS * DUCATS_PER_SHADOW_MONEY
            + assessed_dues * (tax_rate / TAX_DEFAULT)) * tax_mul;
        let quantities = self.output[i];
        let prices = self.dom_price[d];
        let mut commercial = 0.0;
        for g in 0..NUM_GOODS {
            commercial += quantities[g] * PRICE[g] * prices[g];
        }
        let trade = commercial * MONTHS * TRADE_VALUE_SCALE * self.mapi[i]
            * (1.0 + 0.10 * f64::from(port) + 0.12 * f64::from(trade_b))
            * (1.0 - devast) * if occupied { 0.60 } else { 1.0 };
        (ProvinceFeedback {
            mt_tax_mask: mask(tax, 2.0, 127).max(tax_floor),
            mt_trd_mask: mask(trade, 2.0, 63),
            infra_road: road,
            infra_port: port,
            infra_granary: water,
            ..ProvinceFeedback::default()
        }, commercial)
    }

    pub(crate) fn province_feedback(&self, pid: u16, mode: EngineMode) -> ProvinceFeedback {
        let i = usize::from(pid);
        if !self.active.get(i).copied().unwrap_or(false) {
            return ProvinceFeedback::default();
        }
        let mut fb = if mode == EngineMode::Vic3 {
            decode_mt(self.scratch.mt_channels[i])
        } else {
            ProvinceFeedback::default()
        };
        fb.province_id = pid;
        fb.sol_tier = sol_tier(self.sol_eff[i][0]);
        [fb.pop_tax_fp, fb.pop_prod_fp, fb.pop_mp_fp] = self.pop[i].map(eu4_fp);
        fb
    }

    fn build_country_feedback(&self, c: &CountryAcc) -> CountryFeedback {
        let denom = c.pop_total.max(EPS);
        CountryFeedback {
            owner_tag: c.tag,
            net_tax_fp: eu4_fp(c.net_tax),
            tax_total_fp: eu4_fp(c.tax_total),
            tariff_fp: eu4_fp(c.tariff),
            subsidy_fp: eu4_fp(c.subsidy),
            pop_fp: eu4_fp(c.pop_total),
            sol_fp: eu4_fp(c.sol_weighted / denom),
            gdp_fp: eu4_fp(c.gdp),
        }
    }

    fn emit_feedback(
        &mut self,
        date: Eu4Date,
        full_sync: bool,
        initial: bool,
        mode: EngineMode,
        prov_feedback: &mut Vec<ProvinceFeedback>,
        country_feedback: &mut Vec<CountryFeedback>,
    ) {
        prov_feedback.clear();
        let emit_dev = !full_sync && date.month == 1 && self.month_index >= 12;
        let full_sync = full_sync || self.month_index <= 1 || date.month == 1;
        for &pid in &self.active_provs {
            let i = pid as usize;
            let pop_fp = self.pop[i].map(eu4_fp);
            let tier = sol_tier(self.sol_eff[i][0]);
            let sig = if mode == EngineMode::Vic3 { self.scratch.mt_channels[i] } else { 0 };
            let mt_dirty = mode == EngineMode::Vic3 && (initial || self.prev_mt_sig[i] != sig);
            let dev_deltas = if emit_dev {
                [
                    dev_delta(self.base_tax[i], self.pop[i][0], f_tax),
                    dev_delta(self.base_prod[i], self.pop[i][1], f_prod),
                    dev_delta(self.base_mp[i], self.pop[i][2], f_mp),
                ]
            } else {
                [0; 3]
            };
            let changed = full_sync
                || mt_dirty
                || dev_deltas != [0; 3]
                || self.scratch.last_fb_sol[i] != tier
                || (pop_fp[0] - self.scratch.last_fb_pop[i][0]).abs() >= 25
                || (pop_fp[1] - self.scratch.last_fb_pop[i][1]).abs() >= 25
                || (pop_fp[2] - self.scratch.last_fb_pop[i][2]).abs() >= 25;
            if !changed {
                continue;
            }
            self.scratch.last_fb_sol[i] = tier;
            self.scratch.last_fb_pop[i] = pop_fp;
            if mt_dirty {
                self.prev_mt_sig[i] = sig;
            }
            let mut fb = decode_mt(sig);
            fb.province_id = pid;
            fb.sol_tier = tier;
            fb.mt_dirty = mt_dirty;
            [fb.pop_tax_fp, fb.pop_prod_fp, fb.pop_mp_fp] = pop_fp;
            [fb.delta_tax, fb.delta_prod, fb.delta_mp] = dev_deltas;
            prov_feedback.push(fb);
        }
        country_feedback.clear();
        if mode != EngineMode::Vic3 {
            return;
        }
        for c in &self.scratch.country {
            if !c.used {
                continue;
            }
            country_feedback.push(self.build_country_feedback(c));
        }
    }
}

#[inline]
fn province_feedback_pop(fb: &ProvinceFeedback) -> [i32; 3] {
    [fb.pop_tax_fp, fb.pop_prod_fp, fb.pop_mp_fp]
}

#[inline]
fn sol_tier(sol: f64) -> u8 {
    1 + (sol.clamp(0.0, 8.0) / 2.0) as u8
}

#[inline]
fn mask(value: f64, units_per_value: f64, max: u8) -> u8 {
    ((value * units_per_value + 0.5) as u8).min(max)
}

#[inline]
fn mt_signature(fb: &ProvinceFeedback) -> u64 {
    u64::from(fb.mt_tax_mask)
        | (u64::from(fb.mt_trd_mask) << 7)
        | (u64::from(fb.infra_road & 7) << 13)
        | (u64::from(fb.infra_port & 7) << 16)
        | (u64::from(fb.infra_granary & 7) << 19)
}

#[inline]
fn decode_mt(sig: u64) -> ProvinceFeedback {
    ProvinceFeedback {
        mt_tax_mask: (sig & 127) as u8,
        mt_trd_mask: ((sig >> 7) & 63) as u8,
        infra_road: ((sig >> 13) & 7) as u8,
        infra_port: ((sig >> 16) & 7) as u8,
        infra_granary: ((sig >> 19) & 7) as u8,
        ..ProvinceFeedback::default()
    }
}

fn ownership_fingerprint(provinces: impl IntoIterator<Item = u16>, owners: &[u64]) -> u64 {
    provinces.into_iter().fold(0xcbf2_9ce4_8422_2325, |hash, pid| {
        // The upper dword is the country-table slot, which can change on reload.
        let tag = owners[usize::from(pid)] as u32;
        (hash ^ ((u64::from(tag) << 16) | u64::from(pid))).wrapping_mul(0x100_0000_01b3)
    })
}

#[inline]
fn eu4_fp(v: f64) -> i32 {
    tau_bridge_api::f64_to_eu4_fp(v)
}

/// Exact 32-entry trade good ID -> 8 commodity group mapping matching
/// `common/tradegoods/00_tradegoods.txt` & `tools/gen_registry.py::GOOD2GROUP`.
/// 0=food, 1=daily, 2=tool, 3=clothleather, 4=drink, 5=utensil, 6=treasure, 7=spice.
const EU4_GOOD_TO_GROUP: [Option<usize>; 32] = [
    Some(0), // 0: grain -> food
    Some(4), // 1: wine -> drink
    Some(1), // 2: wool -> daily
    Some(3), // 3: cloth -> clothleather
    Some(0), // 4: fish -> food
    Some(3), // 5: fur -> clothleather
    Some(1), // 6: salt -> daily
    Some(2), // 7: naval_supplies -> tool
    Some(2), // 8: copper -> tool
    Some(6), // 9: gold -> treasure
    Some(2), // 10: iron -> tool
    Some(2), // 11: slaves -> tool
    Some(6), // 12: ivory -> treasure
    Some(4), // 13: tea -> drink
    Some(5), // 14: chinaware -> utensil
    Some(7), // 15: spices -> spice
    Some(4), // 16: coffee -> drink
    Some(1), // 17: cotton -> daily
    Some(4), // 18: sugar -> drink
    Some(5), // 19: tobacco -> utensil
    Some(7), // 20: cocoa -> spice
    Some(6), // 21: silk -> treasure
    Some(6), // 22: dyes -> treasure
    Some(2), // 23: tropical_wood -> tool
    Some(0), // 24: livestock -> food
    Some(5), // 25: incense -> utensil
    Some(5), // 26: glass -> utensil
    Some(5), // 27: paper -> utensil
    Some(6), // 28: gems -> treasure
    Some(5), // 29: coal -> utensil
    Some(7), // 30: cloves -> spice
    None,    // 31: unknown -> keep registry fallback
];

#[inline]
pub(crate) fn good_index_from_id(id: i32) -> Option<usize> {
    if id < 0 {
        return None;
    }
    EU4_GOOD_TO_GROUP.get(id as usize).copied().flatten()
}

#[inline]
fn country_tax_for(overrides: &[(u64, f64)], owner: u64, fallback: f64) -> f64 {
    if owner == 0 || overrides.is_empty() {
        return fallback;
    }
    for &(tag, rate) in overrides {
        if tag == owner {
            return rate;
        }
    }
    fallback
}

#[inline]
fn f_tax(n: f64) -> f64 {
    n * n + 3.0 * n
}

#[inline]
fn f_prod(n: f64) -> f64 {
    n * (n + 1.0) * 0.5
}

#[inline]
fn f_mp(n: f64) -> f64 {
    n * n * 0.25
}

/// Exact analytical inverse of `NE_development.txt` (`F_tax`, `F_production`, `F_manpower`)
/// with an 8% downward hysteresis deadband so provinces never oscillate +/-1.
#[inline]
fn dev_delta(base_dev: f64, pop: f64, f: fn(f64) -> f64) -> i8 {
    if base_dev < 0.99 || !pop.is_finite() {
        return 0;
    }
    let n = base_dev.round().max(1.0);
    if pop >= f(n + 1.0) {
        1
    } else if n > 1.0 && pop < f(n) * 0.92 {
        -1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn world() -> World {
        let mut world = World::new(Topology::load(None));
        world.init(Eu4Date::default(), &[]);
        world
    }

    #[test]
    fn vic3_migration_uses_monthly_rates_and_tracks_both_sides() {
        let mut world = world();
        let source = 5299;
        let pole = usize::from(world.topology.domains[usize::from(world.domain[source])].anchor);
        world.sol_eff.fill([5.0; 3]);
        world.sol_eff[pole][0] += 0.24;
        world.migrate(EngineMode::Vic3);
        assert_eq!(world.pop_mig_ytd[source], [0.0; 3]);

        world.sol_eff[pole][0] += 1.0;
        let expected = world.pop[source][0] * 1.24 * (MIGRATE_RATE / MONTHS)
            * world.migration_headroom(pole);
        world.migrate(EngineMode::Vic3);
        assert!((world.pop_mig_ytd[source][0] + expected).abs() < 1e-12);
        let total: f64 = world.pop_mig_ytd.iter().map(|p| p[0]).sum();
        assert!(total.abs() < 1e-12);
        assert!(world.pop_mig_ytd[pole][0] > 0.0);

        // Uniform conditions inside each of two connected domains isolate the inter-domain leg.
        world.pop_mig_ytd.fill([0.0; 3]);
        world.sol_eff.fill([4.0; 3]);
        let (poor, rich) = world.topology.trade_edges[0];
        for &id in province_slice(&world.topology, usize::from(rich)) {
            world.sol_eff[usize::from(id)] = [6.0; 3];
        }
        world.month_index = 6;
        world.migrate(EngineMode::Vic3);
        let source = usize::from(world.topology.domains[usize::from(poor)].anchor);
        let destination = usize::from(world.topology.domains[usize::from(rich)].anchor);
        assert!(world.pop_mig_ytd[source][0] < 0.0 && world.pop_mig_ytd[destination][0] > 0.0);
        for t in 0..NUM_TIERS {
            assert!(world.pop_mig_ytd.iter().map(|p| p[t]).sum::<f64>().abs() < 1e-12);
        }
    }

    #[test]
    fn private_investment_upgrades_workshop_pm_and_january_resets_ytd() {
        let mut world = world();
        let pid = 684usize;
        let tag = 42;
        world.owner[pid] = tag;
        world.wealth[pid] = [100.0, 300.0, 600.0];
        let private_wealth = world.wealth[pid][1] + world.wealth[pid][2];
        let surplus = private_wealth - 0.30 * (world.pop[pid][1] + world.pop[pid][2]);
        assert_eq!(world.pm[pid][2], 0);
        world.private_investment();
        assert_eq!(world.pm[pid][2], 1);
        assert_eq!((world.road_tier(pid), world.water_tier(pid)), (0, 0));
        assert!((world.wealth[pid].iter().sum::<f64>() - (1000.0 - surplus)).abs() < 1e-9);

        world.pop_mig_ytd[pid] = [-1000.0; 3];
        world.pop_nat_ytd[pid] = [-1000.0; 3];
        let january = Eu4Date { year: 1445, month: 1, day: 1, ..Eu4Date::default() };
        world.step(january, &[], &mut Vec::new(), &mut Vec::new(), &EngineConfig::default());
        for t in 0..NUM_TIERS {
            let actual = world.pop[pid][t] - world.pop_year_start[pid][t];
            assert!((actual - world.pop_mig_ytd[pid][t] - world.pop_nat_ytd[pid][t]).abs() < 1e-12);
        }
    }

    #[test]
    fn real_building_bitmask_sync_updates_tiers_mapi_and_mt() {
        let mut world = world();
        let pid = 684usize; // coastal Hangzhou, dev >= 15
        let tag = 77;
        world.owner[pid] = tag;
        world.proximity[pid] = 0.45;
        world.refresh_mapi(pid);
        let mapi0 = world.mapi[pid];
        let mt0 = world.calculate_mt(pid);
        assert_eq!(world.road_tier(pid), 0);
        assert_eq!(world.port_tier(pid), 0);
        assert_eq!(world.water_tier(pid), 0);

        // Pack econ: road=3, dock=2, ship=1 (port=3), water_bits=5 (canal+dam -> tier=2), prod=2, trade=3
        let econ: u16 = 3 | (2 << 3) | (1 << 5) | (5 << 7) | (2 << 10) | (3 << 12);
        // Pack civic: admin=2, court=3, edu=2, health=3
        let civic: u16 = 2 | (3 << 2) | (2 << 4) | (3 << 6);
        let fb = world.sync_province_buildings(pid as u16, econ, civic).unwrap();
        assert!(fb.mt_dirty);
        assert_eq!(world.road_tier(pid), 3);
        assert_eq!(world.dock_tier(pid), 2);
        assert_eq!(world.ship_tier(pid), 1);
        assert_eq!(world.port_tier(pid), 3);
        assert_eq!(world.water_bits(pid), 5);
        assert_eq!(world.water_tier(pid), 2);
        assert_eq!(world.prod_tier(pid), 2);
        assert_eq!(world.trade_tier(pid), 3);
        assert_eq!(world.admin_tier(pid), 2);
        assert_eq!(world.court_tier(pid), 3);
        assert_eq!(world.edu_tier(pid), 2);
        assert_eq!(world.health_tier(pid), 3);
        assert_eq!((fb.infra_road, fb.infra_port, fb.infra_granary), (3, 3, 2));
        assert!(world.mapi[pid] > mapi0, "road + dock must raise MAPI");
        assert!(fb.mt_tax_mask >= mt0.mt_tax_mask);
        assert!(fb.mt_trd_mask >= mt0.mt_trd_mask);

        // Verify mt_signature round-trip preserves pure-economy channels.
        let decoded = decode_mt(mt_signature(&fb));
        assert_eq!(decoded.mt_tax_mask, fb.mt_tax_mask);
        assert_eq!(decoded.mt_trd_mask, fb.mt_trd_mask);
        assert_eq!(decoded.infra_road, fb.infra_road);
        assert_eq!(decoded.infra_port, fb.infra_port);
        assert_eq!(decoded.infra_granary, fb.infra_granary);
    }
}
