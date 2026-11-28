//! `MtWorld` — Hybrid-cadence MEIOU & Taxes v3.0 autonomous economy & population
//! orchestrator (`M1..M9` monthly + `Y1..Y6` annual in January).
//!
//! Features:
//! - 3,580 habitable provinces (2,890 active 1444 + 690 dormant uncolonized templates
//!   with dynamic colonization activation tracked in explicit `colonize_*_inflow`, RF3);
//! - 38 direct market goods cleared via 4-batch order-invariant sector aggregation +
//!   damped cheapest-first substitution cascade;
//! - 6 classes (+ scholars `LT`), 7-owner property, 6 continuous infra (merged `Garrison`);
//! - Bidirectional relative-anchored EU4 development sync (`base_size_per_dev`, RF4);
//! - Explicit physical goods & double-entry money conservation audit (`< 1e-8`).

use super::fiscal::{
    apply_explicit_monetary_sink, derive_endogenous_powers, run_country_do_invest,
    step_province_annual_taxes, update_country_tax_ai, EndogenousPowers, InvestCandidate,
};
use super::geography::{decode_bldg_mods, BldgMods, GeoData};
use super::goods::{
    ALL_SUB_GROUPS, GOOD_COMMERCE, GOOD_DYES, GOOD_NAVAL_SUPPLIES, GOOD_PAPER, GOOD_SPECS,
    NUM_MT_GOODS, NUM_SUB_GROUPS, NUM_TRADED_GOODS,
};
use super::industry::{
    evolve_skill, init_province_slots, produce_month_slots, produce_month_slots_into,
    province_resource_caps, slot_input_mult, slot_labor_demand, step_mine_depletion, template,
    IndustrySlot, LAB_BG, LAB_R, MAX_SLOTS, NUM_LABOR_KINDS, NUM_PROP_CATS, PROP_AGR, PROP_COMM,
    PROP_FISH,
};
use super::market::{
    build_consumer_orders_compact, calc_monthly_class_budgets, clear_sector_from_agg,
    precompute_sector_ref_prices, run_province_direct_buy, sell_price_101, smooth_farm_reserve,
    step_sector_stockpile_and_prices, ProvBudgetCompact, SectorBatchAgg, BASE_DEMAND_PER_K,
};
use super::population::{
    amenities_city_cap, apply_employment_to_slots, calc_labor_supply, clear_wages_and_employment,
    empty_land_bonus, step_annual_demographics, step_annual_promotion, step_migration_zone,
    CLASS_BG, CLASS_CL, CLASS_NM, CLASS_NO, CLASS_RE, CLASS_SF, NUM_CLASSES,
};
use super::property::{
    distribute_month_cashflow, infra_annual_labor_demand, init_infra_sizes, init_property_shares,
    property_maint_month_demands, step_annual_property_and_infra, INFRA_AMENITIES, INFRA_CAPITOL,
    INFRA_GARRISON, INFRA_HARBOUR, INFRA_IRRIGATION, NUM_INFRA, NUM_OWNERS,
};
use super::trade::{
    run_inter_sector_trade, DomainReachGraph, SectorTradeState, TradeScratch,
};
use crate::topology::Topology;
use std::collections::HashMap;
use std::time::Instant;
use tau_bridge_api::{
    f64_to_eu4_fp, CountryFeedback, EngineConfig, Eu4Date, ProvinceFeedback, ProvinceInput,
    TickStats, VarWrite,
};

const EPS: f64 = 1e-12;
const MONTHS: f64 = 12.0;

/// Scale factor converting internal MT ducats to EU4 annual provincial `tax_income` (`TAU_mt_tax_mask` 0.50 steps).
const EU4_TAX_SCALE: f64 = 0.08;
/// Scale factor converting internal MT physical trade turnover to EU4 `trade_value` (`TAU_mt_trd_mask` 0.50 steps).
const EU4_TRADE_SCALE: f64 = 0.04;

/// Complete MT v3.0 autonomous world state stored in compact SoA buffers indexed
/// by `0..num_provs` (`num_provs == 3,580`).
pub struct MtWorld {
    pub geo: GeoData,
    pub reach: DomainReachGraph,
    pub num_provs: usize,
    pub initialized: bool,
    pub month_index: u32,
    pub last_date: Eu4Date,
    pub campaign_fingerprint: u64,

    // Active / dormant lifecycle (RF3)
    pub active: Vec<bool>,
    pub active_indices: Vec<usize>,
    pub active_pids: Vec<u16>,

    // Live EU4 mirrored inputs
    pub owner: Vec<u64>,
    pub controller: Vec<u64>,
    pub autonomy: Vec<f64>,     // 0..1
    pub devastation: Vec<f64>,  // 0..1
    pub proximity: Vec<f64>,    // 0..1
    pub bldg_econ: Vec<u16>,
    pub bldg_civic: Vec<u16>,
    pub bldg_estate: Vec<u16>,

    // Development job-capacity relative anchoring (ADR-0009, RF4)
    pub base_size_per_dev: Vec<[f64; 3]>,
    pub cur_dev: Vec<[f64; 3]>,
    pub expected_dev: Vec<[f64; 3]>,
    pub dev_smooth: Vec<[f64; 3]>,
    pub pending_dev_delta: Vec<[i8; 3]>,

    // 6-class population & demographics
    pub pop: Vec<[f64; NUM_CLASSES]>,
    pub pop_year_start: Vec<[f64; NUM_CLASSES]>,
    pub pop_mig_ytd: Vec<[f64; 3]>,
    pub birth_rate_pct: Vec<[f64; NUM_CLASSES]>,
    pub death_rate_pct: Vec<[f64; NUM_CLASSES]>,
    pub class_wealth: Vec<[f64; NUM_CLASSES]>,
    pub class_year_income: Vec<[f64; NUM_CLASSES]>,
    pub last_class_annual_income: Vec<[f64; NUM_CLASSES]>,
    pub class_month_spent: Vec<[f64; NUM_CLASSES]>,
    pub fill_food: Vec<[f64; NUM_CLASSES]>,
    pub fill_life: Vec<[f64; NUM_CLASSES]>,
    pub fill_lifec: Vec<[f64; NUM_CLASSES]>,
    pub fill_lifec_yr_acc: Vec<[f64; NUM_CLASSES]>,
    pub fill_lifec_yr_months: u8,
    pub fill_comfort: Vec<[f64; NUM_CLASSES]>,
    pub fill_luxury: Vec<[f64; NUM_CLASSES]>,
    pub fill_knowledge: Vec<[f64; NUM_CLASSES]>,
    pub wages: Vec<[f64; NUM_LABOR_KINDS]>,
    pub prod_fill: Vec<[f64; NUM_LABOR_KINDS]>,
    pub slaves_credit: Vec<f64>,

    // 16-slot industries, 7-owner property, 6 continuous infra & granary
    pub slots: Vec<[IndustrySlot; MAX_SLOTS]>,
    pub num_slots: Vec<u8>,
    pub shares: Vec<[[f64; NUM_OWNERS]; NUM_PROP_CATS]>,
    pub owner_maint_paid_yr: Vec<[[f64; NUM_OWNERS]; NUM_PROP_CATS]>,
    pub cat_maint_paid_yr: Vec<[f64; NUM_PROP_CATS]>,
    pub bu_invested_cat_yr: Vec<[f64; NUM_PROP_CATS]>,
    pub cat_year_income: Vec<[f64; NUM_PROP_CATS]>,
    pub last_expansion_desire: Vec<[f64; NUM_PROP_CATS]>,
    pub infra_size: Vec<[f64; NUM_INFRA]>,
    pub infra_decay: Vec<[f64; NUM_INFRA]>,
    pub infra_goods_fill_acc: Vec<[f64; NUM_INFRA]>,
    pub infra_fund_fill_acc: Vec<[f64; NUM_INFRA]>,
    pub last_infra_goods_fill: Vec<[f64; NUM_INFRA]>,
    pub last_infra_fund_fill: Vec<[f64; NUM_INFRA]>,
    pub prov_infra_wealth: Vec<f64>,
    pub farm_reserve: Vec<[f64; 3]>,
    pub monthly_food_baseline: Vec<[f64; 3]>,
    pub mine_amount: Vec<f64>,
    pub mine_start: Vec<f64>,
    pub mined_year: Vec<f64>,
    pub last_group_fills: Vec<[f64; NUM_SUB_GROUPS]>,
    pub last_good_fills: Vec<[f64; NUM_MT_GOODS]>,
    pub last_month_outputs: Vec<[f64; NUM_MT_GOODS]>,
    pub last_month_sply51: Vec<f64>,
    pub last_annual_net_tax: Vec<f64>,
    pub last_month_trade_val: Vec<f64>,
    pub last_powers: Vec<EndogenousPowers>,
    pub prev_mt_sig: Vec<u64>,

    // Dynamic sector table (grouped by `(domain_id, owner_tag)` when owners exist, or `domain_id`)
    pub prov_to_sector: Vec<usize>,
    pub sectors: Vec<SectorTradeState>,
    pub sector_offsets: Vec<u32>,
    pub sector_provs_flat: Vec<usize>,
    pub sector_dirty: bool,

    // Country shadow treasury & TaxAI state
    pub country_tags: Vec<u64>,
    pub country_tag_to_idx: HashMap<u64, usize>,
    pub country_treasury: Vec<f64>,
    pub country_annual_tax: Vec<f64>,
    pub country_annual_tariff: Vec<f64>,
    pub country_tax_effort: Vec<f64>,
    pub country_overheat_cat: Vec<Option<usize>>,

    // Cached hot-path lookup tables (rebuilt in `init` / `from_bytes_v6`, kept in sync in M1/Y1/Y2)
    pub prov_country_idx: Vec<usize>,
    pub prov_bldg_mods: Vec<BldgMods>,
    pub cached_slot_labor: Vec<[f64; MAX_SLOTS]>,
    pub cached_prod_maint_u: Vec<[f64; NUM_SUB_GROUPS]>,
    pub cached_slot_b2_w: Vec<[f64; MAX_SLOTS]>,
    pub cached_iw_u: Vec<[f64; 5]>,
    pub cached_gar_u: Vec<[f64; 3]>,
    pub cached_infra_lab: Vec<[f64; 3]>, // [lab_r_iw, lab_ul_iw, lab_r_gar] monthly units
    pub cached_pop_fp: Vec<[i32; 9]>,
    pub prev_goods: [f64; NUM_MT_GOODS],
    pub prev_money: f64,

    // Explicit conservation audit ledgers (`Y6`) & phase timings
    pub max_goods_residual: f64,
    pub max_money_residual: f64,
    pub last_goods_residual: f64,
    pub last_money_residual: f64,
    pub last_gold_minted: f64,
    pub last_money_sink: f64,
    pub last_colonize_money_inflow: f64,
    pub last_colonize_goods_inflow: [f64; NUM_MT_GOODS],
    pub last_phase_us: [u32; 8],

    // Preallocated hot-path scratch buffers (ZERO heap allocations in steady-state `step_month`!)
    scratch_slot_cash_in: Vec<[f64; MAX_SLOTS]>,
    scratch_slot_gross_rev: Vec<[f64; MAX_SLOTS]>,
    scratch_slot_non_wage: Vec<[f64; MAX_SLOTS]>,
    scratch_slot_mkt_val: Vec<[f64; MAX_SLOTS]>,
    scratch_prov_mkt_scale: Vec<f64>,
    scratch_direct_fill: Vec<[[f64; 4]; NUM_CLASSES]>,
    scratch_budgets: Vec<ProvBudgetCompact>,
    scratch_budgets_rem: Vec<[f64; NUM_CLASSES]>,
    scratch_sector_fresh: Vec<[f64; NUM_MT_GOODS]>,
    scratch_sec_lhma_sum: Vec<f64>,
    scratch_sec_pop_sum: Vec<f64>,
    scratch_sec_sply51: Vec<f64>,
    scratch_sec_pay_ratio: Vec<f64>,
    scratch_sec_intake_paid: Vec<f64>,
    scratch_sec_dist: Vec<f64>,
    scratch_trade: TradeScratch,
    scratch_mig_p: Vec<f64>,
    scratch_mig_o: Vec<f64>,
    scratch_mig_i: Vec<f64>,
    scratch_mig_caps: Vec<f64>,
    scratch_mig_free: Vec<f64>,
    scratch_zone_buf: Vec<usize>,
    scratch_invest_cands: Vec<InvestCandidate>,
    scratch_c_pop: Vec<f64>,
    scratch_c_fl: Vec<f64>,
    scratch_c_gdp: Vec<f64>,
    region_offsets: Vec<u32>,
    region_provs_flat: Vec<usize>,
}

impl MtWorld {
    pub fn new(topology: &Topology) -> Self {
        let geo = GeoData::load_embedded();
        let reach = DomainReachGraph::from_topology(topology);
        let n = geo.provs.len();

        let mut region_buckets: Vec<Vec<usize>> = vec![Vec::new(); geo.region_names.len().max(1)];
        for (idx, p) in geo.provs.iter().enumerate() {
            let r = (p.region_id as usize).min(region_buckets.len() - 1);
            region_buckets[r].push(idx);
        }
        let mut region_offsets = Vec::with_capacity(region_buckets.len() + 1);
        let mut region_provs_flat = Vec::with_capacity(n);
        region_offsets.push(0);
        for b in &region_buckets {
            region_provs_flat.extend_from_slice(b);
            region_offsets.push(region_provs_flat.len() as u32);
        }

        let mut w = Self {
            geo,
            reach,
            num_provs: n,
            initialized: false,
            month_index: 0,
            last_date: Eu4Date::default(),
            campaign_fingerprint: 1,

            active: vec![false; n],
            active_indices: Vec::with_capacity(n),
            active_pids: Vec::with_capacity(n),

            owner: vec![0; n],
            controller: vec![0; n],
            autonomy: vec![0.15; n],
            devastation: vec![0.0; n],
            proximity: vec![0.65; n],
            bldg_econ: vec![0; n],
            bldg_civic: vec![0; n],
            bldg_estate: vec![0; n],

            base_size_per_dev: vec![[1.0; 3]; n],
            cur_dev: vec![[1.0; 3]; n],
            expected_dev: vec![[1.0; 3]; n],
            dev_smooth: vec![[1.0; 3]; n],
            pending_dev_delta: vec![[0; 3]; n],

            pop: vec![[0.0; NUM_CLASSES]; n],
            pop_year_start: vec![[0.0; NUM_CLASSES]; n],
            pop_mig_ytd: vec![[0.0; 3]; n],
            birth_rate_pct: vec![[1.0; NUM_CLASSES]; n],
            death_rate_pct: vec![[1.0; NUM_CLASSES]; n],
            class_wealth: vec![[0.0; NUM_CLASSES]; n],
            class_year_income: vec![[0.0; NUM_CLASSES]; n],
            last_class_annual_income: vec![[0.0; NUM_CLASSES]; n],
            class_month_spent: vec![[0.0; NUM_CLASSES]; n],
            fill_food: vec![[1.0; NUM_CLASSES]; n],
            fill_life: vec![[1.0; NUM_CLASSES]; n],
            fill_lifec: vec![[1.0; NUM_CLASSES]; n],
            fill_lifec_yr_acc: vec![[0.0; NUM_CLASSES]; n],
            fill_lifec_yr_months: 0,
            fill_comfort: vec![[0.75; NUM_CLASSES]; n],
            fill_luxury: vec![[0.50; NUM_CLASSES]; n],
            fill_knowledge: vec![[0.50; NUM_CLASSES]; n],
            wages: vec![[4.0, 4.0, 6.0, 10.0, 12.0, 8.0, 10.0]; n],
            prod_fill: vec![[1.0; NUM_LABOR_KINDS]; n],
            slaves_credit: vec![0.0; n],

            slots: vec![[IndustrySlot::default(); MAX_SLOTS]; n],
            num_slots: vec![0; n],
            shares: vec![[[0.0; NUM_OWNERS]; NUM_PROP_CATS]; n],
            owner_maint_paid_yr: vec![[[0.0; NUM_OWNERS]; NUM_PROP_CATS]; n],
            cat_maint_paid_yr: vec![[0.0; NUM_PROP_CATS]; n],
            bu_invested_cat_yr: vec![[0.0; NUM_PROP_CATS]; n],
            cat_year_income: vec![[0.0; NUM_PROP_CATS]; n],
            last_expansion_desire: vec![[0.0; NUM_PROP_CATS]; n],
            infra_size: vec![[0.0; NUM_INFRA]; n],
            infra_decay: vec![[0.0; NUM_INFRA]; n],
            infra_goods_fill_acc: vec![[0.0; NUM_INFRA]; n],
            infra_fund_fill_acc: vec![[0.0; NUM_INFRA]; n],
            last_infra_goods_fill: vec![[1.0; NUM_INFRA]; n],
            last_infra_fund_fill: vec![[1.0; NUM_INFRA]; n],
            prov_infra_wealth: vec![0.0; n],
            farm_reserve: vec![[0.0; 3]; n],
            monthly_food_baseline: vec![[0.0; 3]; n],
            mine_amount: vec![0.0; n],
            mine_start: vec![0.0; n],
            mined_year: vec![0.0; n],
            last_group_fills: vec![[1.0; NUM_SUB_GROUPS]; n],
            last_good_fills: vec![[1.0; NUM_MT_GOODS]; n],
            last_month_outputs: vec![[0.0; NUM_MT_GOODS]; n],
            last_month_sply51: vec![0.0; n],
            last_annual_net_tax: vec![0.0; n],
            last_month_trade_val: vec![0.0; n],
            last_powers: vec![EndogenousPowers::default(); n],
            prev_mt_sig: vec![u64::MAX; n],

            prov_to_sector: vec![0; n],
            sectors: Vec::with_capacity(512),
            sector_offsets: Vec::with_capacity(513),
            sector_provs_flat: Vec::with_capacity(n),
            sector_dirty: true,

            country_tags: Vec::with_capacity(512),
            country_tag_to_idx: HashMap::with_capacity(512),
            country_treasury: Vec::with_capacity(512),
            country_annual_tax: Vec::with_capacity(512),
            country_annual_tariff: Vec::with_capacity(512),
            country_tax_effort: Vec::with_capacity(512),
            country_overheat_cat: Vec::with_capacity(512),

            prov_country_idx: vec![0; n],
            prov_bldg_mods: vec![BldgMods::default(); n],
            cached_slot_labor: vec![[0.0; MAX_SLOTS]; n],
            cached_prod_maint_u: vec![[0.0; NUM_SUB_GROUPS]; n],
            cached_slot_b2_w: vec![[0.0; MAX_SLOTS]; n],
            cached_iw_u: vec![[0.0; 5]; n],
            cached_gar_u: vec![[0.0; 3]; n],
            cached_infra_lab: vec![[0.0; 3]; n],
            cached_pop_fp: vec![[0; 9]; n],
            prev_goods: [0.0; NUM_MT_GOODS],
            prev_money: 0.0,

            max_goods_residual: 0.0,
            max_money_residual: 0.0,
            last_goods_residual: 0.0,
            last_money_residual: 0.0,
            last_gold_minted: 0.0,
            last_money_sink: 0.0,
            last_colonize_money_inflow: 0.0,
            last_colonize_goods_inflow: [0.0; NUM_MT_GOODS],
            last_phase_us: [0; 8],

            scratch_slot_cash_in: vec![[0.0; MAX_SLOTS]; n],
            scratch_slot_gross_rev: vec![[0.0; MAX_SLOTS]; n],
            scratch_slot_non_wage: vec![[0.0; MAX_SLOTS]; n],
            scratch_slot_mkt_val: vec![[0.0; MAX_SLOTS]; n],
            scratch_prov_mkt_scale: vec![0.0; n],
            scratch_direct_fill: vec![[[0.0; 4]; NUM_CLASSES]; n],
            scratch_budgets: Vec::with_capacity(256),
            scratch_budgets_rem: vec![[0.0; NUM_CLASSES]; n],
            scratch_sector_fresh: Vec::with_capacity(512),
            scratch_sec_lhma_sum: Vec::with_capacity(512),
            scratch_sec_pop_sum: Vec::with_capacity(512),
            scratch_sec_sply51: Vec::with_capacity(512),
            scratch_sec_pay_ratio: Vec::with_capacity(512),
            scratch_sec_intake_paid: Vec::with_capacity(512),
            scratch_sec_dist: Vec::with_capacity(512),
            scratch_trade: TradeScratch::default(),
            scratch_mig_p: vec![0.0; n],
            scratch_mig_o: vec![0.0; n],
            scratch_mig_i: vec![0.0; n],
            scratch_mig_caps: vec![0.0; n],
            scratch_mig_free: vec![0.0; n],
            scratch_zone_buf: Vec::with_capacity(n),
            scratch_invest_cands: Vec::with_capacity(512),
            scratch_c_pop: Vec::with_capacity(512),
            scratch_c_fl: Vec::with_capacity(512),
            scratch_c_gdp: Vec::with_capacity(512),
            region_offsets,
            region_provs_flat,
        };
        w.ensure_country(0);
        w
    }

    #[inline]
    fn refresh_slot_labor_prov(&mut self, idx: usize) {
        let mut row = [0.0f64; MAX_SLOTS];
        let mut prod_u = [0.0f64; NUM_SUB_GROUPS];
        let mut slot_w = [0.0f64; MAX_SLOTS];
        let mut cat_size = [0.0f64; NUM_PROP_CATS];
        let n_s = self.num_slots[idx] as usize;
        let g = &self.geo.provs[idx];
        // Baseline reference group price weights for annual slot cost-share normalization
        const GRP_W: [f64; NUM_SUB_GROUPS] = [
            2.5, 3.0, 6.0, 5.5, 10.0, 8.0, 6.0, 9.0, 10.0, 12.0, 14.0, 16.0, 11.0, 10.0, 14.0, 12.0,
        ];
        for s in 0..n_s {
            let slot = &self.slots[idx][s];
            row[s] = slot_labor_demand(slot, g) * (slot.size_cur / slot.size.max(EPS)).clamp(0.0, 1.0);
            cat_size[(slot.prop_cat as usize).min(NUM_PROP_CATS - 1)] += slot.size;
            if slot.size_cur <= EPS {
                continue;
            }
            let tpl = template(slot.kind);
            let mult = (slot.size_cur / MONTHS) * slot_input_mult(slot.soph);
            let mut sw = 0.0;
            for &(grp, qty) in tpl.inputs {
                let u = qty * mult;
                let gi = grp as usize;
                prod_u[gi] += u;
                sw += u * GRP_W[gi];
            }
            for &(gid, qty) in tpl.direct_inputs {
                let gi = match gid {
                    GOOD_PAPER => super::goods::SubGroup::PaperGlass as usize,
                    GOOD_DYES => super::goods::SubGroup::LuxCraft as usize,
                    GOOD_NAVAL_SUPPLIES => super::goods::SubGroup::Naval as usize,
                    _ => super::goods::SubGroup::Industrial as usize,
                };
                let u = qty * mult;
                prod_u[gi] += u;
                sw += u * GRP_W[gi];
            }
            slot_w[s] = sw;
        }
        // Static non-commerce property maintenance (0..7 except PROP_COMM=4 which varies with comm income)
        let mut req_buf = [(ALL_SUB_GROUPS[0], 0.0); 4];
        let mut cat_mw = [0.0f64; NUM_PROP_CATS];
        for cat in 0..NUM_PROP_CATS {
            if cat as u8 == PROP_COMM {
                continue;
            }
            let nr = property_maint_month_demands(cat as u8, cat_size[cat], 0.0, g.coastal, &mut req_buf);
            for &(grp, u) in &req_buf[..nr] {
                let gi = grp as usize;
                prod_u[gi] += u;
                cat_mw[cat] += u * GRP_W[gi];
            }
        }
        for s in 0..n_s {
            let cat = (self.slots[idx][s].prop_cat as usize).min(NUM_PROP_CATS - 1);
            if cat_size[cat] > EPS && cat_mw[cat] > EPS {
                slot_w[s] += cat_mw[cat] * (self.slots[idx][s].size / cat_size[cat]);
            }
        }

        // Precompute monthly 6-infra physical units (`iw_u` and `gar_u`, constant all year!)
        const INV12: f64 = 1.0 / 12.0;
        let inf = self.infra_size[idx];
        let m_path = inf[0].max(0.0) * INV12;
        let m_harb = inf[1].max(0.0) * INV12;
        let m_amen = inf[2].max(0.0) * INV12;
        let m_irri = inf[3].max(0.0) * INV12;
        let m_capi = inf[4].max(0.0) * INV12;
        let m_garr = inf[5].max(0.0) * INV12;
        self.cached_iw_u[idx] = [
            m_path * 0.013 + m_irri * 0.015,                                  // Timber (6)
            m_path * 0.013 + m_irri * 0.008,                                  // Metal (7)
            m_harb * 0.025,                                                   // Naval (9)
            m_path * 0.006 + m_harb * 0.025 + m_amen * 0.035 + m_capi * 0.050, // Industrial (12)
            m_amen * 0.025 + m_capi * 0.100,                                  // Knowledge (13)
        ];
        self.cached_gar_u[idx] = [m_garr * 0.040, m_garr * 0.015, m_garr * 0.015];
        self.cached_infra_lab[idx] = [
            m_path * 0.008 + m_irri * 0.010, // LAB_R paid by prov_infra_wealth
            m_capi * 0.100,                  // LAB_UL paid by prov_infra_wealth
            m_garr * 0.045,                  // LAB_R paid by country_treasury (Garrison)
        ];

        self.cached_slot_labor[idx] = row;
        self.cached_prod_maint_u[idx] = prod_u;
        self.cached_slot_b2_w[idx] = slot_w;
    }

    #[inline]
    fn refresh_pop_fp_prov(&mut self, idx: usize) {
        let p = self.pop[idx];
        self.cached_pop_fp[idx] = [
            f64_to_eu4_fp(p[CLASS_SF] + p[CLASS_NM]),
            f64_to_eu4_fp(p[CLASS_RE] + p[CLASS_CL]),
            f64_to_eu4_fp(p[CLASS_BG] + p[CLASS_NO]),
            f64_to_eu4_fp(p[0]),
            f64_to_eu4_fp(p[1]),
            f64_to_eu4_fp(p[2]),
            f64_to_eu4_fp(p[3]),
            f64_to_eu4_fp(p[4]),
            f64_to_eu4_fp(p[5]),
        ];
    }

    /// Rebuild cached `prov_country_idx`, `prov_bldg_mods`, `cached_slot_labor`,
    /// `cached_pop_fp`, `prev_goods`, and `prev_money` after `init()` or `persist::from_bytes_v6()`.
    pub fn refresh_caches(&mut self) {
        for idx in 0..self.num_provs {
            self.prov_country_idx[idx] = self
                .country_tag_to_idx
                .get(&self.owner[idx])
                .copied()
                .unwrap_or(0);
            self.prov_bldg_mods[idx] = decode_bldg_mods(
                self.bldg_econ[idx],
                self.bldg_civic[idx],
                self.bldg_estate[idx],
            );
            if self.active[idx] {
                self.refresh_slot_labor_prov(idx);
                self.refresh_pop_fp_prov(idx);
            }
        }
        self.prev_goods = self.total_physical_goods();
        self.prev_money = self.total_money();
    }

    fn ensure_country(&mut self, tag: u64) -> usize {
        self.ensure_country_seeded(tag, 250.0)
    }

    fn ensure_country_seeded(&mut self, tag: u64, initial_treasury: f64) -> usize {
        if let Some(&idx) = self.country_tag_to_idx.get(&tag) {
            return idx;
        }
        let idx = self.country_tags.len();
        self.country_tags.push(tag);
        self.country_tag_to_idx.insert(tag, idx);
        self.country_treasury.push(initial_treasury);
        self.country_annual_tax.push(0.0);
        self.country_annual_tariff.push(0.0);
        self.country_tax_effort.push(0.75);
        self.country_overheat_cat.push(None);
        idx
    }

    /// Initialize 1444 world state from embedded geography & 6-class population datasets
    /// overlaid with live EU4 `ProvinceInput` snapshots.
    pub fn init(&mut self, date: Eu4Date, inputs: &[ProvinceInput]) {
        self.last_date = if date.year > 0 {
            date
        } else {
            Eu4Date {
                year: 1444,
                month: 11,
                day: 11,
                ..Eu4Date::default()
            }
        };
        self.month_index = 0;
        self.fill_lifec_yr_months = 0;
        self.fill_lifec_yr_acc.fill([0.0; NUM_CLASSES]);
        self.active.fill(false);
        self.active_indices.clear();
        self.active_pids.clear();
        self.owner.fill(0);
        self.controller.fill(0);
        self.autonomy.fill(0.15);
        self.devastation.fill(0.0);
        self.proximity.fill(0.65);
        self.bldg_econ.fill(0);
        self.bldg_civic.fill(0);
        self.bldg_estate.fill(0);
        self.prev_mt_sig.fill(u64::MAX);
        self.pending_dev_delta.fill([0; 3]);

        self.country_tags.clear();
        self.country_tag_to_idx.clear();
        self.country_treasury.clear();
        self.country_annual_tax.clear();
        self.country_annual_tariff.clear();
        self.country_tax_effort.clear();
        self.country_overheat_cat.clear();
        self.ensure_country(0);

        // Apply live EU4 inputs first (if present) so opening owners/dev/buildings are exact
        let mut live_city = vec![false; self.num_provs];
        let mut live_dev = vec![None; self.num_provs];
        for inp in inputs {
            let Some(idx) = self.geo.index_of(inp.province_id) else {
                continue;
            };
            live_city[idx] = inp.is_city;
            self.owner[idx] = inp.owner_tag;
            self.controller[idx] = inp.controller_tag;
            if inp.owner_tag != 0 {
                self.ensure_country(inp.owner_tag);
            }
            if inp.local_autonomy_fp >= 0 {
                self.autonomy[idx] = (f64::from(inp.local_autonomy_fp) / 100_000.0).clamp(0.0, 1.0);
            }
            if inp.devastation_fp >= 0 {
                self.devastation[idx] = (f64::from(inp.devastation_fp) / 100_000.0).clamp(0.0, 1.0);
            }
            if inp.proximity_fp >= 0 {
                self.proximity[idx] = (f64::from(inp.proximity_fp) / 100_000.0).clamp(0.05, 1.0);
            }
            if let Some(e) = inp.bldg_econ {
                self.bldg_econ[idx] = e;
            }
            if let Some(c) = inp.bldg_civic {
                self.bldg_civic[idx] = c;
            }
            if inp.base_tax_fp > 0 && inp.base_production_fp > 0 && inp.base_manpower_fp > 0 {
                live_dev[idx] = Some([
                    (f64::from(inp.base_tax_fp) / 1000.0).max(1.0),
                    (f64::from(inp.base_production_fp) / 1000.0).max(1.0),
                    (f64::from(inp.base_manpower_fp) / 1000.0).max(1.0),
                ]);
            }
        }

        let year = self.last_date.year;
        let has_inputs = !inputs.is_empty();
        for idx in 0..self.num_provs {
            let geo_is_active = self.geo.provs[idx].is_active_1444;
            let should_activate = if has_inputs {
                geo_is_active || (live_city[idx] && self.owner[idx] != 0)
            } else {
                geo_is_active
            };
            if should_activate {
                let dev_override = live_dev[idx];
                let _ = self.activate_province_inner(idx, year, dev_override);
            }
        }

        self.rebuild_sectors_preserving_stock(true);
        self.refresh_caches();
        self.campaign_fingerprint = self.compute_ownership_fingerprint();
        self.max_goods_residual = 0.0;
        self.max_money_residual = 0.0;
        self.last_goods_residual = 0.0;
        self.last_money_residual = 0.0;
        self.initialized = true;
    }

    /// Activate one province (at 1444 init or mid-campaign colonization, RF3).
    /// Returns `(injected_money, injected_goods)` for explicit conservation inflow tracking.
    fn activate_province_inner(
        &mut self,
        idx: usize,
        year: i32,
        dev_override: Option<[f64; 3]>,
    ) -> (f64, [f64; NUM_MT_GOODS]) {
        let mut g_in = [0.0f64; NUM_MT_GOODS];
        if self.active[idx] {
            return (0.0, g_in);
        }
        let g = self.geo.provs[idx].clone();
        let pop = g.pop_1444;
        let bldg = decode_bldg_mods(
            self.bldg_econ[idx],
            self.bldg_civic[idx],
            self.bldg_estate[idx],
        );

        let (slots, n_slots, mut base_per_dev, mil_post_0) = init_province_slots(&g, &pop, year);
        let dev0 = dev_override.unwrap_or([g.bt0.max(1.0), g.bp0.max(1.0), g.bm0.max(1.0)]);
        if dev_override.is_some() {
            // Re-anchor baseline kappas against live EU4 opening dev so Day-1 delta == 0
            let mut rural_sz = 0.0;
            let mut urban_sz = 0.0;
            for s in &slots[..n_slots as usize] {
                if template(s.kind).is_rural_job {
                    rural_sz += s.size;
                } else {
                    urban_sz += s.size;
                }
            }
            base_per_dev = [
                rural_sz.max(0.10) / dev0[0].max(1.0),
                urban_sz.max(0.10) / dev0[1].max(1.0),
                mil_post_0.max(0.50) / dev0[2].max(1.0),
            ];
        }

        let shares = init_property_shares(&g, &pop, &bldg);
        let infra = init_infra_sizes(&g, &pop, mil_post_0);

        // Seed opening 6-class wealth (~1.5 years of baseline spending; prevents both cash crunch and money-supply inflation)
        let wealth_per_k = [2.4, 2.0, 5.5, 45.0, 48.0, 28.0];
        let mut wealth = [0.0f64; NUM_CLASSES];
        for c in 0..NUM_CLASSES {
            if pop[c] > EPS {
                wealth[c] = (pop[c] * wealth_per_k[c]).max(6.0);
            }
        }
        let infra_w = (infra.iter().sum::<f64>() * 1.5).max(5.0);

        // Seed opening provincial granary (`farm_reserve`) with ~2.5 months of staple food
        let base_prices = Self::default_prices();
        let prod_probe = produce_month_slots(
            &slots,
            n_slots,
            &g,
            &bldg,
            5, // neutral spring/summer month
            year,
            1.0,
            0.0,
            &[1.0; NUM_SUB_GROUPS],
            &[1.0; NUM_MT_GOODS],
            &base_prices,
        );
        let mut baseline_food = [0.0f64; 3];
        let mut granary = [0.0f64; 3];
        for f in 0..3 {
            baseline_food[f] = prod_probe.rural_food_output[f].max(0.0);
            granary[f] = baseline_food[f] * 3.0;
            g_in[f] += granary[f];
        }

        let has_mine = slots[..n_slots as usize].iter().any(|s| template(s.kind).is_mine);
        let mine_s = if has_mine { 1200.0 } else { 0.0 };

        self.active[idx] = true;
        self.active_indices.push(idx);
        self.active_pids.push(g.pid);
        self.pop[idx] = pop;
        self.pop_year_start[idx] = pop;
        self.pop_mig_ytd[idx] = [0.0; 3];
        self.class_wealth[idx] = wealth;
        self.class_year_income[idx] = [0.0; NUM_CLASSES];
        self.last_class_annual_income[idx] = [0.0; NUM_CLASSES];
        self.class_month_spent[idx] = [0.0; NUM_CLASSES];
        self.fill_food[idx] = [1.0; NUM_CLASSES];
        self.fill_life[idx] = [1.0; NUM_CLASSES];
        self.fill_lifec[idx] = [1.0; NUM_CLASSES];
        self.fill_lifec_yr_acc[idx] = [0.0; NUM_CLASSES];
        self.fill_comfort[idx] = [0.75; NUM_CLASSES];
        self.fill_luxury[idx] = [0.50; NUM_CLASSES];
        self.fill_knowledge[idx] = [0.50; NUM_CLASSES];
        self.slots[idx] = slots;
        self.num_slots[idx] = n_slots;
        self.shares[idx] = shares;
        self.owner_maint_paid_yr[idx] = [[0.0; NUM_OWNERS]; NUM_PROP_CATS];
        self.cat_maint_paid_yr[idx] = [0.0; NUM_PROP_CATS];
        self.bu_invested_cat_yr[idx] = [0.0; NUM_PROP_CATS];
        self.cat_year_income[idx] = [0.0; NUM_PROP_CATS];
        self.last_expansion_desire[idx] = [0.0; NUM_PROP_CATS];
        self.infra_size[idx] = infra;
        self.infra_decay[idx] = [0.0; NUM_INFRA];
        self.infra_goods_fill_acc[idx] = [0.0; NUM_INFRA];
        self.infra_fund_fill_acc[idx] = [0.0; NUM_INFRA];
        self.last_infra_goods_fill[idx] = [1.0; NUM_INFRA];
        self.last_infra_fund_fill[idx] = [1.0; NUM_INFRA];
        self.prov_infra_wealth[idx] = infra_w;
        self.farm_reserve[idx] = granary;
        self.monthly_food_baseline[idx] = baseline_food;
        self.mine_start[idx] = mine_s;
        self.mine_amount[idx] = mine_s;
        self.mined_year[idx] = 0.0;
        self.base_size_per_dev[idx] = base_per_dev;
        self.cur_dev[idx] = dev0;
        self.expected_dev[idx] = dev0;
        self.dev_smooth[idx] = dev0;
        self.pending_dev_delta[idx] = [0; 3];
        self.last_powers[idx] = derive_endogenous_powers(
            self.autonomy[idx],
            self.proximity[idx],
            infra[INFRA_CAPITOL],
            &bldg,
            &shares,
            &pop,
            &wealth,
        );
        self.sector_dirty = true;

        let money_in = wealth.iter().sum::<f64>() + infra_w;
        (money_in, g_in)
    }

    fn default_prices() -> [f64; NUM_MT_GOODS] {
        let mut p = [1.0; NUM_MT_GOODS];
        for g in 0..NUM_MT_GOODS {
            p[g] = GOOD_SPECS[g].base_price;
        }
        p
    }

    /// Rebuild compact `(domain_id, owner_tag)` sector map while strictly preserving
    /// every unit of existing sector stockpiles & merchant cash (exact conservation!).
    fn rebuild_sectors_preserving_stock(&mut self, seed_initial_stock: bool) {
        // Snapshot old domain-level stockpiles & cash so remapping never loses a single unit/ducat.
        let n_dom = self.reach.num_domains.max(1);
        let mut old_dom_stock = vec![[0.0f64; NUM_MT_GOODS]; n_dom];
        let mut old_dom_cash = vec![0.0f64; n_dom];
        let mut old_dom_prices = vec![Self::default_prices(); n_dom];
        let mut old_dom_count = vec![0usize; n_dom];

        if !seed_initial_stock {
            for s in &self.sectors {
                let d = (s.domain_id as usize).min(n_dom - 1);
                for g in 0..NUM_TRADED_GOODS {
                    old_dom_stock[d][g] += s.stock[g];
                    if old_dom_count[d] == 0 {
                        old_dom_prices[d][g] = s.prices[g];
                    } else {
                        old_dom_prices[d][g] = 0.5 * (old_dom_prices[d][g] + s.prices[g]);
                    }
                }
                old_dom_cash[d] += s.mer_cash;
                old_dom_count[d] += 1;
            }
        }

        // Group active provinces by `(domain_id, owner_tag)` deterministically.
        let mut key_to_sec: HashMap<(u16, u64), usize> = HashMap::with_capacity(256);
        let mut sec_keys: Vec<(u16, u64)> = Vec::with_capacity(256);
        let mut sec_buckets: Vec<Vec<usize>> = Vec::with_capacity(256);

        self.active_indices.sort_unstable();
        self.active_pids.clear();
        for &idx in &self.active_indices {
            self.active_pids.push(self.geo.provs[idx].pid);
            let key = (self.geo.provs[idx].domain_id, self.owner[idx]);
            let sid = if let Some(&s) = key_to_sec.get(&key) {
                s
            } else {
                let s = sec_keys.len();
                key_to_sec.insert(key, s);
                sec_keys.push(key);
                sec_buckets.push(Vec::new());
                s
            };
            sec_buckets[sid].push(idx);
        }

        // Sort sectors deterministically by `(domain_id, owner_tag)`
        let mut perm: Vec<usize> = (0..sec_keys.len()).collect();
        perm.sort_unstable_by_key(|&s| sec_keys[s]);

        let mut new_sectors = Vec::with_capacity(perm.len());
        self.sector_offsets.clear();
        self.sector_provs_flat.clear();
        self.sector_offsets.push(0);

        let mut dom_sec_counts = vec![0usize; n_dom];
        for &old_s in &perm {
            let (dom, owner_tag) = sec_keys[old_s];
            let new_s = new_sectors.len();
            let d_idx = (dom as usize).min(n_dom - 1);
            dom_sec_counts[d_idx] += 1;

            let mut st = SectorTradeState::default();
            st.domain_id = dom;
            st.owner_tag = owner_tag;
            if !seed_initial_stock && old_dom_count[d_idx] > 0 {
                st.prices = old_dom_prices[d_idx];
            }

            let mut pop_sum = 0.0;
            for &p_idx in &sec_buckets[old_s] {
                self.prov_to_sector[p_idx] = new_s;
                self.sector_provs_flat.push(p_idx);
                let g = &self.geo.provs[p_idx];
                st.cot_level = st.cot_level.max(g.cot_level);
                st.coastal |= g.coastal;
                st.harbour_sum += self.infra_size[p_idx][INFRA_HARBOUR];
                pop_sum += self.pop[p_idx].iter().sum::<f64>();
            }
            if seed_initial_stock {
                // Seed realistic initial merchant stockpile (~4 months of baseline demand)
                // and merchant working capital (~6 months of turnover)
                for g in 0..NUM_TRADED_GOODS {
                    let base_q = (pop_sum * 0.025).max(5.0);
                    let mult = if GOOD_SPECS[g].is_food { 2.5 } else { 0.6 };
                    st.stock[g] = base_q * mult;
                    st.stockpile_size[g] = (st.stock[g] * 3.0).max(20.0);
                }
                st.mer_cash = (pop_sum * 3.5).max(150.0);
            }
            self.sector_offsets.push(self.sector_provs_flat.len() as u32);
            new_sectors.push(st);
        }

        // Redistribute preserved domain stocks & merchant cash identically across new sectors in each domain
        if !seed_initial_stock {
            let mut seen_in_dom = vec![0usize; n_dom];
            let mut rem_stock = old_dom_stock;
            let mut rem_cash = old_dom_cash;
            for st in &mut new_sectors {
                let d_idx = (st.domain_id as usize).min(n_dom - 1);
                let total_in_d = dom_sec_counts[d_idx].max(1);
                seen_in_dom[d_idx] += 1;
                if seen_in_dom[d_idx] == total_in_d {
                    // Last sector in domain receives exact remainder -> ZERO rounding leak!
                    for g in 0..NUM_TRADED_GOODS {
                        st.stock[g] = rem_stock[d_idx][g];
                        rem_stock[d_idx][g] = 0.0;
                    }
                    st.mer_cash = rem_cash[d_idx];
                    rem_cash[d_idx] = 0.0;
                } else {
                    let frac = 1.0 / (total_in_d as f64);
                    for g in 0..NUM_TRADED_GOODS {
                        let share = rem_stock[d_idx][g] * frac;
                        st.stock[g] = share;
                        rem_stock[d_idx][g] -= share;
                    }
                    let c_share = rem_cash[d_idx] * frac;
                    st.mer_cash = c_share;
                    rem_cash[d_idx] -= c_share;
                }
            }
        }

        // Mark `is_top_in_domain` for the largest sector in each domain
        let mut best_in_dom = vec![(usize::MAX, 0usize); n_dom];
        for s in 0..new_sectors.len() {
            let d = (new_sectors[s].domain_id as usize).min(n_dom - 1);
            let cnt = (self.sector_offsets[s + 1] - self.sector_offsets[s]) as usize;
            if best_in_dom[d].0 == usize::MAX || cnt > best_in_dom[d].1 {
                best_in_dom[d] = (s, cnt);
            }
        }
        for &(best_s, _) in &best_in_dom {
            if best_s != usize::MAX {
                new_sectors[best_s].is_top_in_domain = true;
            }
        }

        self.sectors = new_sectors;
        self.scratch_sector_fresh
            .resize(self.sectors.len(), [0.0; NUM_MT_GOODS]);
        self.sector_dirty = false;
    }

    /// Total physical stock across all sectors + active provincial granaries (`0..37`),
    /// using Kahan compensated summation to eliminate IEEE-754 drift over 3,000+ provinces.
    pub fn total_physical_goods(&self) -> [f64; NUM_MT_GOODS] {
        let mut tot = [0.0f64; NUM_MT_GOODS];
        let mut comp = [0.0f64; NUM_MT_GOODS];
        let kahan = |sum: &mut f64, c: &mut f64, x: f64| {
            let y = x - *c;
            let t = *sum + y;
            *c = (t - *sum) - y;
            *sum = t;
        };
        for s in &self.sectors {
            for g in 0..NUM_TRADED_GOODS {
                kahan(&mut tot[g], &mut comp[g], s.stock[g]);
            }
        }
        for &idx in &self.active_indices {
            for f in 0..3 {
                kahan(&mut tot[f], &mut comp[f], self.farm_reserve[idx][f]);
            }
        }
        tot
    }

    /// Total double-entry money across all accounts:
    /// `class_wealth + prov_infra_wealth + sectors.mer_cash + country_treasury`,
    /// using Kahan compensated summation so absolute residual stays `< 1e-9` even at `3e6+` ducats.
    pub fn total_money(&self) -> f64 {
        // 4-way unrolled Kahan summation breaks CPU FP latency dependency chains (~3x faster, <1e-11 err)
        let mut s = [0.0f64; 4];
        let mut c = [0.0f64; 4];
        #[inline(always)]
        fn ka(sum: &mut f64, comp: &mut f64, x: f64) {
            let y = x - *comp;
            let t = *sum + y;
            *comp = (t - *sum) - y;
            *sum = t;
        }
        for &idx in &self.active_indices {
            let w = self.class_wealth[idx];
            ka(&mut s[0], &mut c[0], w[0] + w[1]);
            ka(&mut s[1], &mut c[1], w[2] + w[3]);
            ka(&mut s[2], &mut c[2], w[4] + w[5]);
            ka(&mut s[3], &mut c[3], self.prov_infra_wealth[idx]);
        }
        for (i, sec) in self.sectors.iter().enumerate() {
            let lane = i & 3;
            ka(&mut s[lane], &mut c[lane], sec.mer_cash);
        }
        for (i, &tr) in self.country_treasury.iter().enumerate() {
            let lane = i & 3;
            ka(&mut s[lane], &mut c[lane], tr);
        }
        let mut tot = 0.0;
        let mut comp = 0.0;
        for lane in 0..4 {
            ka(&mut tot, &mut comp, s[lane]);
        }
        tot
    }

    pub fn total_pop_k(&self) -> f64 {
        let mut p = 0.0;
        for &idx in &self.active_indices {
            p += self.pop[idx].iter().sum::<f64>();
        }
        p
    }

    pub fn avg_fill_lifec(&self) -> f64 {
        let mut w_sum = 0.0;
        let mut f_sum = 0.0;
        for &idx in &self.active_indices {
            for c in 0..NUM_CLASSES {
                let pc = self.pop[idx][c];
                w_sum += pc;
                f_sum += pc * self.fill_lifec[idx][c];
            }
        }
        if w_sum > EPS {
            f_sum / w_sum
        } else {
            1.0
        }
    }

    /// Return latest `(max_goods_residual, max_money_residual)` from the explicit audit ledger.
    pub fn audit_conservation(&self) -> (f64, f64) {
        (self.max_goods_residual, self.max_money_residual)
    }

    /// Day-1 initial snapshot emission (runs 1 lightweight feedback build after `init`).
    pub fn compute_initial_snapshot(
        &mut self,
        date: Eu4Date,
        inputs: &[ProvinceInput],
        prov_feedback: &mut Vec<ProvinceFeedback>,
        country_feedback: &mut Vec<CountryFeedback>,
        config: &EngineConfig,
    ) -> TickStats {
        if !self.initialized {
            self.init(date, inputs);
        }
        self.emit_feedback(prov_feedback, country_feedback, config, true);
        TickStats {
            date: self.last_date,
            active_provinces: self.active_indices.len() as u32,
            active_markets: self.sectors.len() as u32,
            compute_us: 0,
            ui_vars_emitted: 0,
            feedback_provinces: prov_feedback.len() as u32,
            total_pop_k: self.total_pop_k(),
            avg_sol_lower: self.avg_fill_lifec() * 10.0,
            max_accounting_residual: self.max_goods_residual.max(self.max_money_residual),
        }
    }

    /// Execute one monthly tick (`M1..M9`), automatically running the annual MT structural
    /// tick (`Y1..Y6`) every January (`date.month == 1 && month_index > 0`).
    pub fn step_month(
        &mut self,
        date: Eu4Date,
        inputs: &[ProvinceInput],
        prov_feedback: &mut Vec<ProvinceFeedback>,
        country_feedback: &mut Vec<CountryFeedback>,
        config: &EngineConfig,
    ) -> TickStats {
        let t0 = Instant::now();
        if !self.initialized {
            self.init(date, inputs);
        }
        self.last_date = date;
        self.month_index = self.month_index.wrapping_add(1);

        let open_goods = self.prev_goods;
        let open_money = self.prev_money;
        let mut produced_goods = [0.0f64; NUM_MT_GOODS];
        let mut consumed_direct = [0.0f64; NUM_MT_GOODS];
        let mut consumed_market = [0.0f64; NUM_MT_GOODS];
        let mut spoilage_goods = [0.0f64; NUM_MT_GOODS];
        let mut gold_mint_inflow = 0.0;
        let mut colonize_money_inflow = 0.0;
        let mut colonize_goods_inflow = [0.0f64; NUM_MT_GOODS];
        let mut money_sink_outflow = 0.0;

        // ============================================================ M1: Incremental EU4 Sync
        let tp0 = Instant::now();
        self.step_m1_sync_inputs(
            date.year,
            inputs,
            &mut colonize_money_inflow,
            &mut colonize_goods_inflow,
        );
        if self.sector_dirty {
            self.rebuild_sectors_preserving_stock(false);
        }
        let tp1 = Instant::now();

        // ============================================================ M2 + M4 FUSED SEQUENTIAL PASS (L1 Stack-Local!)
        let n_sec = self.sectors.len();
        self.scratch_sector_fresh.resize(n_sec, [0.0; NUM_MT_GOODS]);
        self.scratch_sec_lhma_sum.resize(n_sec, 0.0);
        self.scratch_sec_pop_sum.resize(n_sec, 0.0);
        self.scratch_sec_sply51.resize(n_sec, 0.0);
        for s in 0..n_sec {
            self.scratch_sector_fresh[s] = [0.0; NUM_MT_GOODS];
            self.scratch_sec_lhma_sum[s] = 0.0;
            self.scratch_sec_pop_sum[s] = 0.0;
            self.scratch_sec_sply51[s] = 0.0;
        }

        let mut prov_out = [0.0f64; NUM_MT_GOODS];
        let mut slot_out = [[0.0f64; 4]; MAX_SLOTS];

        for i in 0..self.active_indices.len() {
            let idx = self.active_indices[i];
            let sec = self.prov_to_sector[idx];
            let bldg = self.prov_bldg_mods[idx];
            let mine_prod = if self.mine_start[idx] > 0.0 {
                (self.mine_amount[idx] / self.mine_start[idx]).clamp(0.25, 2.0)
            } else {
                1.0
            };
            let sec_prices = &self.sectors[sec].prices;
            let (gold_minted, rural_food_output, mined_size) = produce_month_slots_into(
                &self.slots[idx],
                self.num_slots[idx],
                &self.geo.provs[idx],
                &bldg,
                date.month,
                date.year,
                mine_prod,
                self.devastation[idx],
                &self.last_group_fills[idx],
                &self.last_good_fills[idx],
                sec_prices,
                &mut prov_out,
                &mut slot_out,
            );
            self.mined_year[idx] += mined_size;
            gold_mint_inflow += gold_minted;
            let sply51 = prov_out[GOOD_COMMERCE];
            self.last_month_sply51[idx] = sply51;
            self.scratch_sec_sply51[sec] += sply51;

            for g in 0..9 {
                produced_goods[g] += prov_out[g];
            }
            for g in 9..NUM_TRADED_GOODS {
                let q = prov_out[g];
                if q > 0.0 {
                    produced_goods[g] += q;
                    self.sectors[sec].stock[g] += q;
                    self.scratch_sector_fresh[sec][g] += q;
                }
            }

            // Reset slot monthly registers; credit exogenous 85% gold minting directly to gold slot
            self.scratch_slot_cash_in[idx] = [0.0; MAX_SLOTS];
            self.scratch_slot_gross_rev[idx] = [0.0; MAX_SLOTS];
            self.scratch_slot_non_wage[idx] = [0.0; MAX_SLOTS];
            let n_s = self.num_slots[idx] as usize;
            if gold_minted > 0.0 {
                for s in 0..n_s {
                    if self.slots[idx][s].kind == super::industry::IND_GOLD {
                        self.scratch_slot_cash_in[idx][s] += gold_minted;
                        self.scratch_slot_gross_rev[idx][s] += gold_minted;
                        break;
                    }
                }
            }

            // Granary smoothing (`farm_reserve` <-> stack-local `prov_out`, net goods delta = 0)
            smooth_farm_reserve(
                &mut self.farm_reserve[idx],
                &mut prov_out,
                &rural_food_output,
                &self.monthly_food_baseline[idx],
            );

            // Fused Batch 0 DirectBuy while `prov_out`, `slot_out`, `slots[idx]`, `geo[idx]` are L1-hot!
            let pop = self.pop[idx];
            let p_tot: f64 = pop.iter().sum();
            self.scratch_sec_lhma_sum[sec] += self.geo.provs[idx].lhma * p_tot.max(1.0);
            self.scratch_sec_pop_sum[sec] += p_tot.max(1.0);

            let mut budget_rem = calc_monthly_class_budgets(&pop, &self.class_wealth[idx]);
            let before_db = [
                prov_out[0], prov_out[1], prov_out[2], prov_out[3], prov_out[4],
                prov_out[5], prov_out[6], prov_out[7], prov_out[8],
            ];
            let powers = self.last_powers[idx];
            let no_scalar = (powers.no_pow * 0.01 * (1.0 - 0.35 * powers.bu_pow * 0.01)).clamp(0.05, 0.70);

            let db = run_province_direct_buy(
                &self.geo.provs[idx],
                &pop,
                &mut self.class_wealth[idx],
                &mut budget_rem,
                &mut prov_out,
                &self.sectors[sec].prices,
                no_scalar,
                powers.cl_pow * 0.01,
                powers.tr_pow * 0.01,
            );
            self.scratch_direct_fill[idx] = db.direct_fill;
            self.class_month_spent[idx] = db.class_spent;
            self.scratch_budgets_rem[idx] = budget_rem;

            let mut any_db_cash = false;
            let mut mkt_frac = [0.0f64; 9];
            for g in 0..9 {
                let after_db = prov_out[g].max(0.0);
                let used = (before_db[g] - after_db).max(0.0);
                consumed_direct[g] += used;
                if after_db > 0.0 {
                    self.sectors[sec].stock[g] += after_db;
                    self.scratch_sector_fresh[sec][g] += after_db;
                }
                mkt_frac[g] = if before_db[g] > EPS {
                    (after_db / before_db[g]).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                if db.rural_cash_by_good[g] > EPS {
                    any_db_cash = true;
                }
            }

            // Single fused slot loop: market-delivered values + DirectBuy cash attribution (1 pass instead of 2!)
            let sp = &self.sectors[sec].prices;
            let tot_g = [
                rural_food_output[0],
                rural_food_output[1],
                rural_food_output[2],
                before_db[3],
                before_db[4],
                before_db[5],
                before_db[6],
                before_db[7],
                before_db[8],
            ];
            let mut inv_tot_g = [0.0f64; 9];
            if any_db_cash {
                for g in 0..9 {
                    if db.rural_cash_by_good[g] > EPS && tot_g[g] > EPS {
                        inv_tot_g[g] = db.rural_cash_by_good[g] / tot_g[g];
                    }
                }
            }
            let mut credited_g = [false; 9];
            let mut slot_vals = [0.0f64; MAX_SLOTS];
            let mut sum_sv = 0.0;
            let mut food_slot_val = 0.0;
            for sl in 0..n_s {
                let tpl = template(self.slots[idx][sl].kind);
                let mut v = 0.0;
                let mut db_c = 0.0;
                for (k, &(og, _)) in tpl.outputs.iter().enumerate() {
                    let q = slot_out[sl][k];
                    if og < 9 {
                        let sv = q * mkt_frac[og] * sp[og];
                        v += sv;
                        if og < 3 {
                            food_slot_val += sv;
                        }
                        if any_db_cash && inv_tot_g[og] > 0.0 && q > 0.0 {
                            db_c += q * inv_tot_g[og];
                            credited_g[og] = true;
                        }
                    } else if og < NUM_TRADED_GOODS {
                        v += q * sp[og];
                    }
                }
                slot_vals[sl] = v;
                sum_sv += v;
                if db_c > 0.0 {
                    self.scratch_slot_cash_in[idx][sl] += db_c;
                    self.scratch_slot_gross_rev[idx][sl] += db_c;
                }
            }
            if any_db_cash && n_s > 0 {
                for g in 0..9 {
                    if !credited_g[g] && db.rural_cash_by_good[g] > EPS {
                        self.scratch_slot_cash_in[idx][0] += db.rural_cash_by_good[g];
                        self.scratch_slot_gross_rev[idx][0] += db.rural_cash_by_good[g];
                    }
                }
            }
            let food_mkt_val = prov_out[0] * sp[0] + prov_out[1] * sp[1] + prov_out[2] * sp[2];
            let prov_val = (sum_sv - food_slot_val + food_mkt_val).max(0.0) * 0.99;
            self.scratch_slot_mkt_val[idx] = slot_vals;
            self.scratch_prov_mkt_scale[idx] = if sum_sv > EPS {
                prov_val / sum_sv
            } else {
                -prov_val
            };
        }

        // ============================================================ M5: Layered Sector Market Clearing
        let tp2 = Instant::now();
        let us_db = 0u64;
        let mut us_ord = 0u64;
        let mut us_clr = 0u64;
        let mut us_set = 0u64;
        self.scratch_sec_pay_ratio.resize(n_sec, 0.0);
        self.scratch_sec_intake_paid.resize(n_sec, 0.0);
        self.scratch_sec_dist.resize(n_sec, 0.0);
        self.scratch_sec_pay_ratio.fill(0.0);
        self.scratch_sec_intake_paid.fill(0.0);
        self.scratch_sec_dist.fill(0.0);

        for s in 0..n_sec {
            let ts1 = Instant::now();
            let p_start = self.sector_offsets[s] as usize;
            let p_end = self.sector_offsets[s + 1] as usize;
            if p_start >= p_end {
                continue;
            }
            let n_p = p_end - p_start;
            let sec_prices = self.sectors[s].prices;
            let sell_p = sell_price_101(&sec_prices);

            if self.scratch_budgets.len() < n_p {
                self.scratch_budgets.resize(n_p, ProvBudgetCompact::default());
            }

            let sec_lhma =
                (self.scratch_sec_lhma_sum[s] / self.scratch_sec_pop_sum[s].max(1.0)).clamp(0.4, 3.0);
            self.sectors[s].monthly_sply51 = self.scratch_sec_sply51[s];
            let sec_ref_p = precompute_sector_ref_prices(&sell_p, &self.sectors[s].stock, sec_lhma);
            let p_comf_4_9 = BASE_DEMAND_PER_K[4] * sec_ref_p[4]
                + BASE_DEMAND_PER_K[5] * sec_ref_p[5]
                + BASE_DEMAND_PER_K[6] * sec_ref_p[6]
                + BASE_DEMAND_PER_K[7] * sec_ref_p[7]
                + BASE_DEMAND_PER_K[8] * sec_ref_p[8];
            let p_lux_10_11 = BASE_DEMAND_PER_K[10] * sec_ref_p[10]
                + BASE_DEMAND_PER_K[11] * sec_ref_p[11];

            // Pass 1b: Single merged loop building consumer + precomputed prod/maint orders in L1 cache!
            let mut agg = SectorBatchAgg::default();
            for (oi, pos) in (p_start..p_end).enumerate() {
                let idx = self.sector_provs_flat[pos];
                let pop = self.pop[idx];
                let budget_rem = self.scratch_budgets_rem[idx];
                let direct_fill = self.scratch_direct_fill[idx];
                let tr_pow01 = self.last_powers[idx].tr_pow * 0.01;
                let pb = &mut self.scratch_budgets[oi];
                pb.prov_idx = idx;
                build_consumer_orders_compact(
                    &self.geo.provs[idx],
                    &pop,
                    &budget_rem,
                    &direct_fill,
                    tr_pow01,
                    &sec_ref_p,
                    p_comf_4_9,
                    p_lux_10_11,
                    &mut agg,
                    pb,
                );
                let mut prod_b = [0.0f64; NUM_SUB_GROUPS];
                self.compute_prod_and_maint_orders_fast(idx, &sec_ref_p, &mut agg, &mut prod_b);
                self.scratch_budgets[oi].b2_prod_budget = prod_b;
            }
            agg.finalize_consumer_agg(&sec_ref_p);
            let ts2 = Instant::now();
            us_ord += ts2.duration_since(ts1).as_micros() as u64;

            // Clear Batches 1, 2, 3 directly from pre-aggregated `SectorBatchAgg` (order-invariant!)
            let clear = clear_sector_from_agg(
                &agg,
                &mut self.sectors[s].stock,
                &sec_prices,
                sec_lhma,
            );
            for g in 0..NUM_TRADED_GOODS {
                consumed_market[g] += clear.stock_out[g];
            }
            self.sectors[s].monthly_out = clear.stock_out;
            self.sectors[s].unmet_bid = clear.unmet_bid;
            let ts3 = Instant::now();
            us_clr += ts3.duration_since(ts2).as_micros() as u64;

            // Precompute exact sector-wide spend dot products ONCE per sector (6 MACs/class vs 31!)
            let s2_comf = BASE_DEMAND_PER_K[4] * sec_ref_p[4] * clear.b2_spend_ratio[4]
                + BASE_DEMAND_PER_K[5] * sec_ref_p[5] * clear.b2_spend_ratio[5]
                + BASE_DEMAND_PER_K[6] * sec_ref_p[6] * clear.b2_spend_ratio[6]
                + BASE_DEMAND_PER_K[7] * sec_ref_p[7] * clear.b2_spend_ratio[7]
                + BASE_DEMAND_PER_K[8] * sec_ref_p[8] * clear.b2_spend_ratio[8];
            let s2_lux = BASE_DEMAND_PER_K[10] * sec_ref_p[10] * clear.b2_spend_ratio[10]
                + BASE_DEMAND_PER_K[11] * sec_ref_p[11] * clear.b2_spend_ratio[11];
            let s3_comf = BASE_DEMAND_PER_K[4] * sec_ref_p[4] * clear.b3_spend_ratio[4]
                + BASE_DEMAND_PER_K[5] * sec_ref_p[5] * clear.b3_spend_ratio[5]
                + BASE_DEMAND_PER_K[6] * sec_ref_p[6] * clear.b3_spend_ratio[6]
                + BASE_DEMAND_PER_K[7] * sec_ref_p[7] * clear.b3_spend_ratio[7]
                + BASE_DEMAND_PER_K[8] * sec_ref_p[8] * clear.b3_spend_ratio[8];
            let s3_lux = BASE_DEMAND_PER_K[10] * sec_ref_p[10] * clear.b3_spend_ratio[10]
                + BASE_DEMAND_PER_K[11] * sec_ref_p[11] * clear.b3_spend_ratio[11];
            let b2_sr_nav = clear.b2_spend_ratio[9];
            let b2_sr_ind = clear.b2_spend_ratio[12];
            let b3_sr_nav = clear.b3_spend_ratio[9];
            let b3_sr_ind = clear.b3_spend_ratio[12];
            let b3_sr_know = clear.b3_spend_ratio[13];

            // Settle exact double-entry buyer payments into `sectors[s].mer_cash` using factored dots
            let mut collected_cash = 0.0;
            let mut sec_food_fill_sum = 0.0;
            let mut sec_food_w = 0.0;
            let m_food = clear.b1_fill[0];
            let b2_food_bonus = 0.35 * clear.b2_fill[0];
            let m_life = (clear.b1_fill[1] + clear.b1_fill[2] + clear.b1_fill[3]) * (1.0 / 3.0);
            let b2_life_bonus = 0.25 * (clear.b2_fill[1] + clear.b2_fill[2] + clear.b2_fill[3]) * (1.0 / 3.0);
            let f_comf_sec = ((clear.b2_fill[4]
                + clear.b2_fill[5]
                + clear.b2_fill[6]
                + clear.b2_fill[7]
                + clear.b2_fill[8])
                * 0.20
                + 0.25 * clear.b3_fill[4])
                .clamp(0.0, 2.0);
            let f_lux_sec = ((clear.b2_fill[10] + clear.b2_fill[11] + clear.b2_fill[12]) * (1.0 / 3.0)
                + 0.35 * (clear.b3_fill[10] + clear.b3_fill[11]) * 0.5)
                .clamp(0.0, 2.0);
            let f_know_sec = clear.b3_fill[13].clamp(0.0, 2.0);

            for oi in 0..n_p {
                let pb = &self.scratch_budgets[oi];
                let idx = pb.prov_idx;
                let b1_m = pb.b1_mask;
                let b2_m = pb.b2_mask;
                let b3_m = pb.b3_mask;
                let b3k_m = pb.b3k_mask;
                let b2_prod_budget = pb.b2_prod_budget;
                let db_fill = self.scratch_direct_fill[idx];

                for c in 0..NUM_CLASSES {
                    let bit = 1u8 << c;
                    let mut due = 0.0;
                    if (b1_m & bit) != 0 {
                        let b1 = self.scratch_budgets[oi].b1_budget[c];
                        due += b1[0] * clear.b1_spend_ratio[0]
                            + b1[1] * clear.b1_spend_ratio[1]
                            + b1[2] * clear.b1_spend_ratio[2]
                            + b1[3] * clear.b1_spend_ratio[3];
                    }
                    if (b2_m & bit) != 0 {
                        let s03 = self.scratch_budgets[oi].b2_s03[c];
                        let kc = self.scratch_budgets[oi].b2_k_comf[c];
                        let bn = self.scratch_budgets[oi].b2_b_nav[c];
                        let kl = self.scratch_budgets[oi].b2_k_lux[c];
                        let bi = self.scratch_budgets[oi].b2_b_ind[c];
                        due += s03[0] * clear.b2_spend_ratio[0]
                            + s03[1] * clear.b2_spend_ratio[1]
                            + s03[2] * clear.b2_spend_ratio[2]
                            + s03[3] * clear.b2_spend_ratio[3]
                            + kc * s2_comf
                            + bn * b2_sr_nav
                            + kl * s2_lux
                            + bi * b2_sr_ind;
                        if (b3_m & bit) != 0 {
                            let sc = self.scratch_budgets[oi].b3_scale[c];
                            due += sc * (kc * s3_comf + bn * b3_sr_nav + kl * s3_lux + bi * b3_sr_ind);
                        }
                    }
                    if (b3k_m & bit) != 0 {
                        due += self.scratch_budgets[oi].b3_know[c] * b3_sr_know;
                    }
                    if due > 0.0 {
                        let paid = due.min(self.class_wealth[idx][c].max(0.0));
                        self.class_wealth[idx][c] -= paid;
                        self.class_month_spent[idx][c] += paid;
                        collected_cash += paid;
                    }

                    let f_food = (db_fill[c][0] + (1.0 - db_fill[c][0]).max(0.0) * m_food
                        + b2_food_bonus)
                        .clamp(0.05, 2.33);
                    let db_life = (db_fill[c][1] + db_fill[c][2] + db_fill[c][3]) * (1.0 / 3.0);
                    let f_life = (db_life + (1.0 - db_life).max(0.0) * m_life + b2_life_bonus)
                        .clamp(0.05, 2.33);
                    let f_lifec = 0.75 * f_food + 0.25 * f_life;

                    self.fill_food[idx][c] = f_food;
                    self.fill_life[idx][c] = f_life;
                    self.fill_lifec[idx][c] = f_lifec;
                    self.fill_lifec_yr_acc[idx][c] += f_lifec;

                    let pc = self.pop[idx][c];
                    sec_food_fill_sum += pc * f_food;
                    sec_food_w += pc;
                }
                self.fill_comfort[idx] = [f_comf_sec; NUM_CLASSES];
                self.fill_luxury[idx] = [f_lux_sec; NUM_CLASSES];
                self.fill_knowledge[idx] = [f_know_sec; NUM_CLASSES];

                self.last_group_fills[idx] = clear.b2_fill;
                self.last_good_fills[idx][GOOD_PAPER] = clear.b2_fill[super::goods::SubGroup::PaperGlass as usize];
                self.last_good_fills[idx][GOOD_DYES] = clear.b2_fill[super::goods::SubGroup::LuxCraft as usize];
                self.last_good_fills[idx][GOOD_NAVAL_SUPPLIES] = clear.b2_fill[super::goods::SubGroup::Naval as usize];

                collected_cash += self.settle_prod_and_maint_payments(
                    idx,
                    &b2_prod_budget,
                    &clear.b2_spend_ratio,
                    &clear.b2_fill,
                );
            }
            self.sectors[s].mer_cash += collected_cash;
            self.sectors[s].trade_profit += collected_cash * 0.02;
            self.sectors[s].food_fill_avg = if sec_food_w > EPS {
                sec_food_fill_sum / sec_food_w
            } else {
                1.0
            };

            // Compute local merchant 99% purchase payout ratio (credited sequentially in M8 while L1-hot!)
            let mut total_intake_due = 0.0;
            for g in 0..NUM_TRADED_GOODS {
                total_intake_due += self.scratch_sector_fresh[s][g] * sec_prices[g] * 0.99;
            }
            let intake_paid = total_intake_due.min(self.sectors[s].mer_cash.max(0.0) * 0.88);
            if intake_paid > EPS && total_intake_due > EPS {
                self.sectors[s].mer_cash -= intake_paid;
                self.scratch_sec_intake_paid[s] = intake_paid;
                self.scratch_sec_pay_ratio[s] = intake_paid / total_intake_due;
            }
            us_set += Instant::now().duration_since(ts3).as_micros() as u64;
        }
        self.fill_lifec_yr_months = self.fill_lifec_yr_months.saturating_add(1);
        let _ = tp2;

        // ============================================================ M6: Inter-Sector Trade Arbitrage
        let tp3 = Instant::now();
        run_inter_sector_trade(
            &mut self.sectors,
            &self.reach,
            date.year,
            &mut self.scratch_trade,
        );
        // Transfer cross-border tariffs into importing countries' shadow treasuries (exact zero-sum!)
        for s in 0..n_sec {
            let tar = self.sectors[s].tariff_collected;
            if tar > EPS {
                let c_idx = self.ensure_country(self.sectors[s].owner_tag);
                self.country_treasury[c_idx] += tar;
                self.country_annual_tariff[c_idx] += tar;
            }
            // Distribute genuine realized commercial spread + arbitrage profit + excess capital
            // to `IND_URBAN_COMMERCE` slots (strictly out of `mer_cash`, ZERO magic money!)
            let p_start = self.sector_offsets[s] as usize;
            let p_end = self.sector_offsets[s + 1] as usize;
            let mut sec_pop = 0.0;
            for pos in p_start..p_end {
                let idx = self.sector_provs_flat[pos];
                sec_pop += self.pop[idx].iter().sum::<f64>();
            }
            let target_cap = (sec_pop * 2.5).max(120.0);
            let local_turnover_spread = self.sectors[s]
                .monthly_out
                .iter()
                .take(NUM_TRADED_GOODS)
                .enumerate()
                .map(|(g, &q)| q * self.sectors[s].prices[g])
                .sum::<f64>()
                * 0.035;
            let raw_payout = local_turnover_spread
                + self.sectors[s].trade_profit
                + self.sectors[s].intermediary_income
                + (self.sectors[s].mer_cash - target_cap).max(0.0) * 0.25;
            let excess = raw_payout.min(self.sectors[s].mer_cash.max(0.0) * 0.35);
            let sply51 = self.sectors[s].monthly_sply51;
            if excess > EPS && p_start < p_end {
                self.sectors[s].mer_cash -= excess;
                let mut distributed = 0.0;
                if sply51 > EPS {
                    for pos in p_start..p_end {
                        let idx = self.sector_provs_flat[pos];
                        let share_p = excess * (self.last_month_sply51[idx] / sply51);
                        if share_p <= EPS {
                            continue;
                        }
                        let mut found_comm = false;
                        let n_s = self.num_slots[idx] as usize;
                        for sl in 0..n_s {
                            if self.slots[idx][sl].prop_cat == PROP_COMM {
                                self.scratch_slot_cash_in[idx][sl] += share_p;
                                self.scratch_slot_gross_rev[idx][sl] += share_p;
                                distributed += share_p;
                                found_comm = true;
                                break;
                            }
                        }
                        if !found_comm {
                            self.class_wealth[idx][CLASS_BG] += share_p;
                            distributed += share_p;
                        }
                    }
                } else {
                    let first_idx = self.sector_provs_flat[p_start];
                    self.class_wealth[first_idx][CLASS_BG] += excess;
                    distributed = excess;
                }
                self.sectors[s].mer_cash += excess - distributed;
            }

            // Allocate sector real trade_value to provinces for EU4 `TAU_mt_trd_mask`
            let tv_total = self.sectors[s].trade_value
                + self.sectors[s].monthly_out.iter().take(NUM_TRADED_GOODS).enumerate().map(|(g, &q)| q * self.sectors[s].prices[g]).sum::<f64>() * 0.05;
            for pos in p_start..p_end {
                let idx = self.sector_provs_flat[pos];
                let w = if sply51 > EPS {
                    self.last_month_sply51[idx] / sply51
                } else {
                    1.0 / ((p_end - p_start) as f64)
                };
                self.last_month_trade_val[idx] = tv_total * w;
            }
        }

        // ============================================================ M7: Annualized Stockpile & Damped Pricing
        let tp4 = Instant::now();
        for s in 0..n_sec {
            let sec = &mut self.sectors[s];
            let spoil = step_sector_stockpile_and_prices(
                &mut sec.stock,
                &mut sec.stockpile_size,
                &mut sec.prices,
                &self.scratch_sector_fresh[s],
                &sec.monthly_out,
                &sec.unmet_bid,
                &sec.unresolved_bid,
                &sec.remaining_offer,
                sec.monthly_sply51,
            );
            for g in 0..NUM_TRADED_GOODS {
                spoilage_goods[g] += spoil[g];
            }
        }

        // ============================================================ M8: Sequential Intake Credit + Cashflow Clearing
        let tp5 = Instant::now();
        for i in 0..self.active_indices.len() {
            let idx = self.active_indices[i];
            let sec = self.prov_to_sector[idx];
            let pay_ratio = self.scratch_sec_pay_ratio[sec];
            let n_s = self.num_slots[idx] as usize;
            if pay_ratio > 0.0 && n_s > 0 {
                let scale = self.scratch_prov_mkt_scale[idx];
                if scale > 0.0 {
                    let k_pay = scale * pay_ratio;
                    let sv = self.scratch_slot_mkt_val[idx];
                    let mut p_dist = 0.0;
                    for sl in 0..n_s {
                        let sc = sv[sl] * k_pay;
                        self.scratch_slot_cash_in[idx][sl] += sc;
                        self.scratch_slot_gross_rev[idx][sl] += sc;
                        p_dist += sc;
                    }
                    self.scratch_sec_dist[sec] += p_dist;
                } else if scale < 0.0 {
                    let sc = (-scale) * pay_ratio;
                    self.scratch_slot_cash_in[idx][0] += sc;
                    self.scratch_slot_gross_rev[idx][0] += sc;
                    self.scratch_sec_dist[sec] += sc;
                }
            }

            let c_idx = self.prov_country_idx[idx];
            let mut tr = self.country_treasury[c_idx];

            let cf = distribute_month_cashflow(
                &mut self.slots[idx],
                self.num_slots[idx],
                &self.scratch_slot_cash_in[idx],
                &self.scratch_slot_gross_rev[idx],
                &self.scratch_slot_non_wage[idx],
                &self.cached_slot_labor[idx],
                &self.wages[idx],
                &self.shares[idx],
                &mut self.class_wealth[idx],
                &mut tr,
            );
            for c in 0..NUM_CLASSES {
                self.class_year_income[idx][c] += cf.class_income[c];
            }
            for sl in 0..n_s {
                let cat = (self.slots[idx][sl].prop_cat as usize).min(NUM_PROP_CATS - 1);
                self.cat_year_income[idx][cat] += self.slots[idx][sl].month_income;
            }

            // Monthly Garrison / Infra labor wages using precomputed `cached_infra_lab` (zero match calls!)
            let ilab = self.cached_infra_lab[idx];
            if ilab[0] > 0.0 {
                let pay = (ilab[0] * self.wages[idx][LAB_R as usize])
                    .min(self.prov_infra_wealth[idx].max(0.0) * 0.25);
                self.prov_infra_wealth[idx] -= pay;
                self.class_wealth[idx][CLASS_SF] += pay;
                self.class_year_income[idx][CLASS_SF] += pay;
            }
            if ilab[1] > 0.0 {
                let pay = (ilab[1] * self.wages[idx][super::industry::LAB_UL as usize])
                    .min(self.prov_infra_wealth[idx].max(0.0) * 0.25);
                self.prov_infra_wealth[idx] -= pay;
                self.class_wealth[idx][CLASS_RE] += pay;
                self.class_year_income[idx][CLASS_RE] += pay;
            }
            if ilab[2] > 0.0 {
                let pay = (ilab[2] * self.wages[idx][LAB_R as usize]).min(tr.max(0.0) * 0.15);
                tr -= pay;
                self.class_wealth[idx][CLASS_SF] += pay;
                self.class_year_income[idx][CLASS_SF] += pay;
            }

            self.country_treasury[c_idx] = tr;
        }
        // Return any sub-1e-12 intake payout dust to `mer_cash` for exact zero-sum conservation
        for s in 0..n_sec {
            let paid = self.scratch_sec_intake_paid[s];
            if paid > 0.0 {
                self.sectors[s].mer_cash += paid - self.scratch_sec_dist[s];
            }
        }

        // ============================================================ Annual Tick (`Y1..Y5`, January)
        let tp6 = Instant::now();
        if date.month == 1 && self.month_index > 1 {
            money_sink_outflow += self.step_year_structural(date.year);
        }

        // ============================================================ Y6 / Monthly Double-Entry Audit
        let tp7 = Instant::now();
        let close_goods = self.total_physical_goods();
        let mut g_resid = 0.0f64;
        for g in 0..NUM_TRADED_GOODS {
            let expected = open_goods[g]
                + produced_goods[g]
                + colonize_goods_inflow[g]
                - consumed_direct[g]
                - consumed_market[g]
                - spoilage_goods[g];
            g_resid = g_resid.max((close_goods[g] - expected).abs());
        }
        let close_money = self.total_money();
        let expected_money =
            open_money + gold_mint_inflow + colonize_money_inflow - money_sink_outflow;
        let m_resid = (close_money - expected_money).abs();
        self.prev_goods = close_goods;
        self.prev_money = close_money;

        self.last_goods_residual = g_resid;
        self.last_money_residual = m_resid;
        self.max_goods_residual = self.max_goods_residual.max(g_resid);
        self.max_money_residual = self.max_money_residual.max(m_resid);
        self.last_gold_minted = gold_mint_inflow;
        self.last_money_sink = money_sink_outflow;
        self.last_colonize_money_inflow = colonize_money_inflow;
        self.last_colonize_goods_inflow = colonize_goods_inflow;

        // ============================================================ M9: Pure-Economy Feedback Emission
        self.emit_feedback(prov_feedback, country_feedback, config, false);
        let tp8 = Instant::now();
        self.last_phase_us = [
            tp2.duration_since(tp1).as_micros() as u32, // M2
            us_db as u32,                               // DB_1a
            us_ord as u32,                              // Ord_1b
            us_clr as u32,                              // Clear
            us_set as u32,                              // Settle+Intake
            tp5.duration_since(tp3).as_micros() as u32, // M6+M7
            tp6.duration_since(tp5).as_micros() as u32, // M8
            tp8.duration_since(tp7).as_micros() as u32, // Aud+M9
        ];
        let _ = (tp0, tp4);

        let compute_us = t0.elapsed().as_micros() as u64;
        TickStats {
            date,
            active_provinces: self.active_indices.len() as u32,
            active_markets: self.sectors.len() as u32,
            compute_us,
            ui_vars_emitted: 0,
            feedback_provinces: prov_feedback.len() as u32,
            total_pop_k: self.total_pop_k(),
            avg_sol_lower: self.avg_fill_lifec() * 10.0,
            max_accounting_residual: self.max_goods_residual.max(self.max_money_residual),
        }
    }

    /// `M1`: Incremental EU4 sync, mid-campaign dormant colonization activation (RF3),
    /// and external development edit detection (RF4: shifts job capacity ONLY, never pop!).
    fn step_m1_sync_inputs(
        &mut self,
        year: i32,
        inputs: &[ProvinceInput],
        colonize_money_inflow: &mut f64,
        colonize_goods_inflow: &mut [f64; NUM_MT_GOODS],
    ) {
        for inp in inputs {
            let Some(idx) = self.geo.index_of(inp.province_id) else {
                continue;
            };
            if !self.active[idx] {
                if inp.is_city && inp.owner_tag != 0 {
                    self.owner[idx] = inp.owner_tag;
                    self.controller[idx] = inp.controller_tag;
                    let is_new_country = !self.country_tag_to_idx.contains_key(&inp.owner_tag);
                    let c_idx = self.ensure_country_seeded(inp.owner_tag, 250.0);
                    self.prov_country_idx[idx] = c_idx;
                    if is_new_country {
                        *colonize_money_inflow += 250.0;
                    }
                    let dev_ov = if inp.base_tax_fp > 0
                        && inp.base_production_fp > 0
                        && inp.base_manpower_fp > 0
                    {
                        Some([
                            (f64::from(inp.base_tax_fp) / 1000.0).max(1.0),
                            (f64::from(inp.base_production_fp) / 1000.0).max(1.0),
                            (f64::from(inp.base_manpower_fp) / 1000.0).max(1.0),
                        ])
                    } else {
                        None
                    };
                    let (m_in, g_in) = self.activate_province_inner(idx, year, dev_ov);
                    self.prov_bldg_mods[idx] = decode_bldg_mods(
                        self.bldg_econ[idx],
                        self.bldg_civic[idx],
                        self.bldg_estate[idx],
                    );
                    self.refresh_slot_labor_prov(idx);
                    self.refresh_pop_fp_prov(idx);
                    *colonize_money_inflow += m_in;
                    for g in 0..NUM_TRADED_GOODS {
                        colonize_goods_inflow[g] += g_in[g];
                    }
                }
                continue;
            }

            if self.owner[idx] != inp.owner_tag {
                self.owner[idx] = inp.owner_tag;
                self.prov_country_idx[idx] = if inp.owner_tag != 0 {
                    self.ensure_country_seeded(inp.owner_tag, 0.0)
                } else {
                    0
                };
                self.sector_dirty = true;
            }
            self.controller[idx] = inp.controller_tag;
            if inp.local_autonomy_fp >= 0 {
                self.autonomy[idx] = (f64::from(inp.local_autonomy_fp) / 100_000.0).clamp(0.0, 1.0);
            }
            if inp.devastation_fp >= 0 {
                self.devastation[idx] = (f64::from(inp.devastation_fp) / 100_000.0).clamp(0.0, 1.0);
            }
            if inp.proximity_fp >= 0 {
                self.proximity[idx] = (f64::from(inp.proximity_fp) / 100_000.0).clamp(0.05, 1.0);
            }
            let mut bldg_dirty = false;
            if let Some(e) = inp.bldg_econ {
                if self.bldg_econ[idx] != e {
                    self.bldg_econ[idx] = e;
                    bldg_dirty = true;
                }
            }
            if let Some(c) = inp.bldg_civic {
                if self.bldg_civic[idx] != c {
                    self.bldg_civic[idx] = c;
                    bldg_dirty = true;
                }
            }
            if bldg_dirty {
                self.prov_bldg_mods[idx] = decode_bldg_mods(
                    self.bldg_econ[idx],
                    self.bldg_civic[idx],
                    self.bldg_estate[idx],
                );
            }

            // RF4: External EU4 development mutation -> shift job capacity ONLY, NEVER touch `pop`!
            if inp.base_tax_fp > 0 && inp.base_production_fp > 0 && inp.base_manpower_fp > 0 {
                let live = [
                    (f64::from(inp.base_tax_fp) / 1000.0).max(1.0),
                    (f64::from(inp.base_production_fp) / 1000.0).max(1.0),
                    (f64::from(inp.base_manpower_fp) / 1000.0).max(1.0),
                ];
                let d_bt = live[0] - self.expected_dev[idx][0];
                let d_bp = live[1] - self.expected_dev[idx][1];
                let d_bm = live[2] - self.expected_dev[idx][2];

                if d_bt.abs() >= 0.5 {
                    self.shift_slot_capacity(idx, true, d_bt * self.base_size_per_dev[idx][0]);
                    self.refresh_slot_labor_prov(idx);
                    self.refresh_pop_fp_prov(idx);
                    self.expected_dev[idx][0] = live[0];
                    self.dev_smooth[idx][0] = live[0];
                }
                if d_bp.abs() >= 0.5 {
                    self.shift_slot_capacity(idx, false, d_bp * self.base_size_per_dev[idx][1]);
                    self.refresh_slot_labor_prov(idx);
                    self.refresh_pop_fp_prov(idx);
                    self.expected_dev[idx][1] = live[1];
                    self.dev_smooth[idx][1] = live[1];
                }
                if d_bm.abs() >= 0.5 {
                    let delta_g = d_bm * self.base_size_per_dev[idx][2];
                    self.infra_size[idx][INFRA_GARRISON] =
                        (self.infra_size[idx][INFRA_GARRISON] + delta_g).max(0.5);
                    self.refresh_slot_labor_prov(idx);
                    self.refresh_pop_fp_prov(idx);
                    self.expected_dev[idx][2] = live[2];
                    self.dev_smooth[idx][2] = live[2];
                }
                self.cur_dev[idx] = live;
            }
        }
    }

    fn shift_slot_capacity(&mut self, idx: usize, rural: bool, delta_size: f64) {
        let n_s = self.num_slots[idx] as usize;
        let mut cur_sum = 0.0;
        let mut cnt = 0usize;
        for sl in 0..n_s {
            if template(self.slots[idx][sl].kind).is_rural_job == rural {
                cur_sum += self.slots[idx][sl].size;
                cnt += 1;
            }
        }
        if cnt == 0 {
            return;
        }
        let target_sum = (cur_sum + delta_size).max(0.10 * cnt as f64);
        if cur_sum > EPS {
            let ratio = (target_sum / cur_sum).clamp(0.10, 5.0);
            for sl in 0..n_s {
                if template(self.slots[idx][sl].kind).is_rural_job == rural {
                    self.slots[idx][sl].size = (self.slots[idx][sl].size * ratio).max(0.05);
                }
            }
        }
    }

    /// Ultra-fast Batch 2a order emission using precomputed annual physical demand vectors
    /// (`cached_prod_maint_u`, `cached_iw_u`, `cached_gar_u`): 15x faster than re-scanning slots!
    #[inline]
    fn compute_prod_and_maint_orders_fast(
        &self,
        idx: usize,
        ref_p: &[f64; NUM_SUB_GROUPS],
        agg: &mut SectorBatchAgg,
        b2_prod_budget: &mut [f64; NUM_SUB_GROUPS],
    ) {
        // 1. Precomputed slot raw inputs + non-commerce property maintenance (exact 16-entry loop)
        let pu = self.cached_prod_maint_u[idx];
        for gi in 0..NUM_SUB_GROUPS {
            let u = pu[gi];
            if u > 0.0 {
                let cost = u * ref_p[gi];
                agg.b2_req[gi] += u;
                agg.b2_bud[gi] += cost;
                b2_prod_budget[gi] += cost;
            }
        }

        // 2. Dynamic commerce property maintenance (depends on YTD commercial income)
        let comm_inc = self.cat_year_income[idx][PROP_COMM as usize];
        if comm_inc > EPS {
            let b = (comm_inc * 0.002) / MONTHS;
            let u_f = b * 0.025;
            let u_i = b * 0.025;
            let cf = u_f * ref_p[0];
            let ci = u_i * ref_p[12];
            agg.b2_req[0] += u_f;
            agg.b2_bud[0] += cf;
            b2_prod_budget[0] += cf;
            agg.b2_req[12] += u_i;
            agg.b2_bud[12] += ci;
            b2_prod_budget[12] += ci;
            if self.geo.provs[idx].coastal {
                let u_n = b * 0.050;
                let cn = u_n * ref_p[9];
                agg.b2_req[9] += u_n;
                agg.b2_bud[9] += cn;
                b2_prod_budget[9] += cn;
            }
        }

        // 3. Precomputed 6-Infra & Garrison maintenance scaled by local liquidity
        let c_idx = self.prov_country_idx[idx];
        let iw = self.cached_iw_u[idx];
        let iw_need = iw[0] * ref_p[6]
            + iw[1] * ref_p[7]
            + iw[2] * ref_p[9]
            + iw[3] * ref_p[12]
            + iw[4] * ref_p[13];
        if iw_need > EPS {
            let iw_avail = self.prov_infra_wealth[idx].max(0.0) * 0.25;
            let s = (iw_avail / iw_need).min(1.0);
            const IW_GI: [usize; 5] = [6, 7, 9, 12, 13];
            for k in 0..5 {
                if iw[k] > 0.0 {
                    let gi = IW_GI[k];
                    let su = iw[k] * s;
                    let cost = su * ref_p[gi];
                    agg.b2_req[gi] += su;
                    agg.b2_bud[gi] += cost;
                    b2_prod_budget[gi] += cost;
                }
            }
        }
        let gu = self.cached_gar_u[idx];
        if gu[0] > EPS {
            let gar_need = gu[0] * ref_p[0] + gu[1] * ref_p[14] + gu[2] * ref_p[12];
            let tr_avail = self.country_treasury[c_idx].max(0.0) * 0.05;
            let s = if gar_need > EPS {
                (tr_avail / gar_need).min(1.0)
            } else {
                1.0
            };
            const GAR_GI: [usize; 3] = [0, 14, 12];
            for k in 0..3 {
                let gi = GAR_GI[k];
                let su = gu[k] * s;
                let cost = su * ref_p[gi];
                agg.b2_req[gi] += su;
                agg.b2_bud[gi] += cost;
                b2_prod_budget[gi] += cost;
            }
        }
    }

    /// Settle exact Batch 2a payments from slot clearing registers (weighted by each slot's
    /// precomputed input + maintenance share!), `prov_infra_wealth`, and shadow treasury.
    fn settle_prod_and_maint_payments(
        &mut self,
        idx: usize,
        b2_prod_budget: &[f64; NUM_SUB_GROUPS],
        b2_spend_ratio: &[f64; NUM_SUB_GROUPS],
        b2_fill: &[f64; NUM_SUB_GROUPS],
    ) -> f64 {
        let mut total_paid = 0.0;
        let mut total_due = 0.0;
        for gi in 0..NUM_SUB_GROUPS {
            total_due += b2_prod_budget[gi] * b2_spend_ratio[gi];
        }

        // Fast inline monthly infra goods & funding fill accumulation (zero match overhead!)
        let c_idx = self.prov_country_idx[idx];
        let inf_sz = self.infra_size[idx];
        let iw_ok = if self.prov_infra_wealth[idx] > 2.0 { 1.0 } else { 0.4 };
        let gar_ok = if self.country_treasury[c_idx] > 10.0 { 1.0 } else { 0.4 };
        let gf = [
            (b2_fill[7] + b2_fill[6] + b2_fill[12]) * (1.0 / 3.0),
            (b2_fill[9] + b2_fill[12]) * 0.5,
            (b2_fill[12] + b2_fill[13]) * 0.5,
            (b2_fill[7] + b2_fill[6]) * 0.5,
            (b2_fill[12] + b2_fill[13]) * 0.5,
            (b2_fill[0] + b2_fill[14] + b2_fill[12]) * (1.0 / 3.0),
        ];
        for inf in 0..NUM_INFRA {
            if inf_sz[inf] <= EPS {
                self.infra_goods_fill_acc[idx][inf] += 1.0;
                self.infra_fund_fill_acc[idx][inf] += 1.0;
            } else {
                self.infra_goods_fill_acc[idx][inf] += gf[inf];
                self.infra_fund_fill_acc[idx][inf] += if inf == INFRA_GARRISON { gar_ok } else { iw_ok };
            }
        }

        if total_due <= EPS {
            return 0.0;
        }

        let iw_part = (total_due * 0.10).min(self.prov_infra_wealth[idx].max(0.0) * 0.25);
        self.prov_infra_wealth[idx] -= iw_part;
        total_paid += iw_part;

        let gar_part = (total_due * 0.05).min(self.country_treasury[c_idx].max(0.0) * 0.05);
        self.country_treasury[c_idx] -= gar_part;
        total_paid += gar_part;

        let slot_part = (total_due - iw_part - gar_part).max(0.0);
        let n_s = self.num_slots[idx] as usize;
        if slot_part > EPS && n_s > 0 {
            let sw = self.cached_slot_b2_w[idx];
            let mut c_sum = 0.0;
            for sl in 0..n_s {
                c_sum += sw[sl];
            }
            if c_sum > EPS {
                let inv_c = slot_part / c_sum;
                for sl in 0..n_s {
                    let s_pay = sw[sl] * inv_c;
                    if s_pay <= 0.0 {
                        continue;
                    }
                    self.scratch_slot_cash_in[idx][sl] -= s_pay;
                    self.scratch_slot_non_wage[idx][sl] += s_pay;
                    total_paid += s_pay;
                    let cat = (self.slots[idx][sl].prop_cat as usize).min(NUM_PROP_CATS - 1);
                    self.cat_maint_paid_yr[idx][cat] += s_pay * 0.15;
                }
            } else {
                self.scratch_slot_cash_in[idx][0] -= slot_part;
                self.scratch_slot_non_wage[idx][0] += slot_part;
                total_paid += slot_part;
            }
        }

        total_paid
    }

    /// Annual structural tick (`Y1..Y5`, executed every January after M1..M8).
    /// Returns explicit monetary sink removed (for `Y6` double-entry audit).
    fn step_year_structural(&mut self, year: i32) -> f64 {
        let n_act = self.active_indices.len();

        // -------------------------------------------------------- Y1: Labor Market, Wages, Skill, Mines
        for i in 0..n_act {
            let idx = self.active_indices[i];
            let g = &self.geo.provs[idx];
            let bldg = self.prov_bldg_mods[idx];

            // Non-European/colonial plantations/mines labor credit from local `slaves` market
            let slave_cred = if !g.is_europe && year < 1800 {
                self.slaves_credit[idx]
            } else {
                0.0
            };
            let wk = calc_labor_supply(&self.pop[idx], slave_cred);
            let mut dem = [0.0f64; NUM_LABOR_KINDS];
            let n_s = self.num_slots[idx] as usize;
            for sl in 0..n_s {
                let lk = template(self.slots[idx][sl].kind).labor_kind as usize;
                dem[lk] += slot_labor_demand(&self.slots[idx][sl], g);
            }
            for inf in 0..NUM_INFRA {
                if let Some((lk, l_qty)) = infra_annual_labor_demand(inf, self.infra_size[idx][inf]) {
                    dem[lk as usize] += l_qty;
                }
            }

            // Employer wage fund cap (MT: max(20% wealth, 90% income) across employers)
            let w_tot: f64 = self.class_wealth[idx].iter().sum();
            let inc_tot: f64 = self.class_year_income[idx].iter().sum();
            let c_idx = self.prov_country_idx[idx];
            let wage_cap = (0.35 * w_tot).max(0.95 * inc_tot) + 0.25 * self.country_treasury[c_idx].max(0.0);

            let wc = clear_wages_and_employment(&wk, &dem, wage_cap);
            self.wages[idx] = wc.wages;
            self.prod_fill[idx] = wc.prod_fill;
            apply_employment_to_slots(&mut self.slots[idx], self.num_slots[idx], &wc.prod_fill);

            // Evolve Skill (`Soph`) toward building/era SkillCap + mine vein depletion
            let base_cap = 100.0 + f64::from(bldg.prod) * 15.0 + f64::from(bldg.edu) * 10.0;
            for sl in 0..n_s {
                evolve_skill(&mut self.slots[idx][sl], base_cap);
            }
            let _ = step_mine_depletion(
                &mut self.mine_amount[idx],
                self.mine_start[idx],
                self.mined_year[idx],
            );
            self.mined_year[idx] = 0.0;
        }

        // -------------------------------------------------------- Y2: Property Expansion, Dilution & Infra Decay
        for i in 0..n_act {
            let idx = self.active_indices[i];
            let g = &self.geo.provs[idx];
            let bldg = self.prov_bldg_mods[idx];
            let mine_prod = if self.mine_start[idx] > 0.0 {
                (self.mine_amount[idx] / self.mine_start[idx]).clamp(0.25, 2.0)
            } else {
                1.0
            };
            let caps = province_resource_caps(g, &bldg, self.infra_size[idx][INFRA_IRRIGATION], mine_prod);

            let mut avg_gf = [1.0; NUM_INFRA];
            let mut avg_ff = [1.0; NUM_INFRA];
            for inf in 0..NUM_INFRA {
                avg_gf[inf] = (self.infra_goods_fill_acc[idx][inf] / MONTHS).clamp(0.0, 1.0);
                avg_ff[inf] = (self.infra_fund_fill_acc[idx][inf] / MONTHS).clamp(0.0, 1.0);
                self.last_infra_goods_fill[idx][inf] = avg_gf[inf];
                self.last_infra_fund_fill[idx][inf] = avg_ff[inf];
                self.infra_goods_fill_acc[idx][inf] = 0.0;
                self.infra_fund_fill_acc[idx][inf] = 0.0;
            }
            let c_idx = self.prov_country_idx[idx];
            let gar_fund = if self.country_treasury[c_idx] > 80.0 {
                1.05
            } else if self.country_treasury[c_idx] > 20.0 {
                0.90
            } else {
                0.60
            };

            // Expand accumulated annual category maintenance across owners once/year (saves 203k ops/mo!)
            for cat in 0..NUM_PROP_CATS {
                let cm = self.cat_maint_paid_yr[idx][cat];
                if cm > EPS {
                    for o in 0..NUM_OWNERS {
                        self.owner_maint_paid_yr[idx][cat][o] += cm * (self.shares[idx][cat][o] * 0.01);
                    }
                    self.cat_maint_paid_yr[idx][cat] = 0.0;
                }
            }

            let desire = step_annual_property_and_infra(
                &mut self.slots[idx],
                self.num_slots[idx],
                &caps,
                &mut self.shares[idx],
                &self.owner_maint_paid_yr[idx],
                &self.bu_invested_cat_yr[idx],
                &mut self.infra_size[idx],
                &mut self.infra_decay[idx],
                &avg_gf,
                &avg_ff,
                gar_fund,
            );
            self.last_expansion_desire[idx] = desire;
            self.owner_maint_paid_yr[idx] = [[0.0; NUM_OWNERS]; NUM_PROP_CATS];
            self.bu_invested_cat_yr[idx] = [0.0; NUM_PROP_CATS];
            self.refresh_slot_labor_prov(idx);
        }

        // -------------------------------------------------------- Y3: Endogenous Powers, Taxes, TaxAI, Do_Invest, Sink
        self.country_annual_tax.fill(0.0);
        let n_countries = self.country_tags.len();
        let mut country_buckets: Vec<Vec<usize>> = vec![Vec::new(); n_countries];
        for i in 0..n_act {
            let idx = self.active_indices[i];
            let bldg = self.prov_bldg_mods[idx];
            let powers = derive_endogenous_powers(
                self.autonomy[idx],
                self.proximity[idx],
                self.infra_size[idx][INFRA_CAPITOL],
                &bldg,
                &self.shares[idx],
                &self.pop[idx],
                &self.class_wealth[idx],
            );
            self.last_powers[idx] = powers;

            let c_idx = self.prov_country_idx[idx];
            country_buckets[c_idx].push(idx);
            let effort = self.country_tax_effort[c_idx];
            let mut tr = self.country_treasury[c_idx];

            let tax_sum = step_province_annual_taxes(
                &self.pop[idx],
                &mut self.class_wealth[idx],
                &self.class_year_income[idx],
                &self.cat_year_income[idx],
                &self.shares[idx],
                &powers,
                &bldg,
                effort,
                &mut self.prov_infra_wealth[idx],
                &mut tr,
            );
            self.country_treasury[c_idx] = tr;
            self.country_annual_tax[c_idx] += tax_sum.net_state_tax;
            self.last_annual_net_tax[idx] = tax_sum.net_state_tax;
            self.last_class_annual_income[idx] = self.class_year_income[idx];
            self.class_year_income[idx] = [0.0; NUM_CLASSES];
            self.cat_year_income[idx] = [0.0; NUM_PROP_CATS];
        }

        // Country-level TaxAI & Do_Invest (O(P) bucketed, zero O(C*P) rescan!)
        for c_idx in 0..n_countries {
            if country_buckets[c_idx].is_empty() {
                continue;
            }
            self.scratch_invest_cands.clear();
            let mut aut_sum = 0.0;
            let p_cnt = country_buckets[c_idx].len();
            let mut cap_idx = usize::MAX;
            let mut best_dev = -1.0;

            for &idx in &country_buckets[c_idx] {
                aut_sum += self.autonomy[idx];
                let d_tot: f64 = self.cur_dev[idx].iter().sum();
                if d_tot > best_dev {
                    best_dev = d_tot;
                    cap_idx = idx;
                }
                let bldg = self.prov_bldg_mods[idx];
                let am_cap = amenities_city_cap(self.infra_size[idx][INFRA_AMENITIES], bldg.amenities_bonus);
                let n_s = self.num_slots[idx] as usize;
                let sz_tot: f64 = self.slots[idx][..n_s].iter().map(|s| s.size).sum();
                self.scratch_invest_cands.push(InvestCandidate {
                    prov_idx: idx,
                    bu_pow: self.last_powers[idx].bu_pow,
                    is_capital: false,
                    re_pop: self.pop[idx][CLASS_RE],
                    amenities_cap: am_cap,
                    total_size: sz_tot,
                    net_expansion_desire: self.last_expansion_desire[idx],
                });
            }
            for cand in &mut self.scratch_invest_cands {
                if cand.prov_idx == cap_idx {
                    cand.is_capital = true;
                }
            }
            let avg_aut = aut_sum / (p_cnt as f64);
            self.country_tax_effort[c_idx] = update_country_tax_ai(self.country_treasury[c_idx], avg_aut);

            let monthly_inc = (self.country_annual_tax[c_idx] + self.country_annual_tariff[c_idx]) / MONTHS;
            self.country_annual_tariff[c_idx] = 0.0;

            let mut tr = self.country_treasury[c_idx];
            let mut oh = self.country_overheat_cat[c_idx];
            let _ = run_country_do_invest(
                &mut tr,
                monthly_inc,
                year,
                &mut oh,
                &self.scratch_invest_cands,
                &mut self.slots,
                &self.num_slots,
                &mut self.infra_size,
                &mut self.prov_infra_wealth,
                &mut self.class_wealth,
                &mut self.bu_invested_cat_yr,
            );
            self.country_treasury[c_idx] = tr;
            self.country_overheat_cat[c_idx] = oh;
        }

        // Explicit monetary sink to offset exogenous gold minting (maintains century-long price stability)
        let sink = apply_explicit_monetary_sink(
            &self.active_indices,
            &mut self.class_wealth,
            &mut self.prov_infra_wealth,
            &mut self.country_treasury,
            0.0025,
        );

        // -------------------------------------------------------- Y4: Demographics, Migration & Promotion
        // Use 12-month annual average `FillLifeC` (not just January dead-of-winter!) matching MT annual cadence.
        let yr_m = f64::from(self.fill_lifec_yr_months);
        for i in 0..n_act {
            let idx = self.active_indices[i];
            self.pop_year_start[idx] = self.pop[idx];
            self.pop_mig_ytd[idx] = [0.0; 3];

            let mut avg_fl = self.fill_lifec[idx];
            if yr_m >= 1.0 {
                let inv_m = 1.0 / yr_m;
                for c in 0..NUM_CLASSES {
                    let v = self.fill_lifec_yr_acc[idx][c] * inv_m;
                    if v > EPS {
                        avg_fl[c] = v.clamp(0.05, 2.33);
                    }
                    self.fill_lifec_yr_acc[idx][c] = 0.0;
                }
            }

            let g = &self.geo.provs[idx];
            let bldg = self.prov_bldg_mods[idx];
            let caps = province_resource_caps(g, &bldg, self.infra_size[idx][INFRA_IRRIGATION], 1.0);
            let mut agr_sz = 0.0;
            let mut fish_sz = 0.0;
            let n_s = self.num_slots[idx] as usize;
            for sl in 0..n_s {
                if self.slots[idx][sl].prop_cat == PROP_AGR {
                    agr_sz += self.slots[idx][sl].size;
                } else if self.slots[idx][sl].prop_cat == PROP_FISH {
                    fish_sz += self.slots[idx][sl].size;
                }
            }
            let eb = empty_land_bonus(agr_sz, caps[0], fish_sz, caps[3]);
            let am_cap = amenities_city_cap(self.infra_size[idx][INFRA_AMENITIES], bldg.amenities_bonus);
            self.scratch_mig_caps[idx] = am_cap;
            self.scratch_mig_free[idx] = (1.0 - self.last_powers[idx].no_pow * 0.006).clamp(0.2, 1.0);

            let (br, dr) = step_annual_demographics(
                &mut self.pop[idx],
                &avg_fl,
                eb,
                am_cap,
                self.devastation[idx],
                bldg.health,
            );
            self.birth_rate_pct[idx] = br;
            self.death_rate_pct[idx] = dr;
        }
        self.fill_lifec_yr_months = 0;

        // Cross-province inverse-wage migration: Pass 1 sovereign countries (1.0), Pass 2 geo regions (0.5)
        for c_idx in 0..n_countries {
            if country_buckets[c_idx].len() >= 2 {
                for cls in 0..3 {
                    step_migration_zone(
                        &country_buckets[c_idx],
                        cls,
                        1.0,
                        &mut self.pop,
                        &self.wages,
                        &self.scratch_mig_caps,
                        &self.scratch_mig_free,
                        &mut self.pop_mig_ytd,
                        &mut self.scratch_mig_p,
                        &mut self.scratch_mig_o,
                        &mut self.scratch_mig_i,
                    );
                }
            }
        }
        let n_reg = self.region_offsets.len().saturating_sub(1);
        for r in 0..n_reg {
            let a = self.region_offsets[r] as usize;
            let b = self.region_offsets[r + 1] as usize;
            self.scratch_zone_buf.clear();
            for &idx in &self.region_provs_flat[a..b] {
                if self.active[idx] {
                    self.scratch_zone_buf.push(idx);
                }
            }
            if self.scratch_zone_buf.len() >= 2 {
                for cls in 0..3 {
                    step_migration_zone(
                        &self.scratch_zone_buf,
                        cls,
                        0.5,
                        &mut self.pop,
                        &self.wages,
                        &self.scratch_mig_caps,
                        &self.scratch_mig_free,
                        &mut self.pop_mig_ytd,
                        &mut self.scratch_mig_p,
                        &mut self.scratch_mig_o,
                        &mut self.scratch_mig_i,
                    );
                }
            }
        }

        // 3-line Class Promotion / Demotion (`SF->RE`, `NM->SF`, `RE<->BG`)
        for i in 0..n_act {
            let idx = self.active_indices[i];
            let g = &self.geo.provs[idx];
            let wk = calc_labor_supply(&self.pop[idx], 0.0);
            let mut bg_dem = 0.0;
            let mut comm_tp = 1.0;
            let n_s = self.num_slots[idx] as usize;
            for sl in 0..n_s {
                if self.slots[idx][sl].prop_cat == PROP_COMM {
                    bg_dem += slot_labor_demand(&self.slots[idx][sl], g);
                    comm_tp = (self.slots[idx][sl].size_cur / self.slots[idx][sl].size.max(EPS))
                        .clamp(0.0, 1.0);
                }
            }
            let is_am_col = g.is_americas && self.owner[idx] != 0;
            step_annual_promotion(
                &mut self.pop[idx],
                &self.fill_lifec[idx],
                &self.fill_comfort[idx],
                self.scratch_mig_caps[idx],
                self.last_powers[idx].bu_pow,
                is_am_col,
                bg_dem,
                wk[LAB_BG as usize],
                comm_tp,
            );
            self.refresh_pop_fp_prov(idx);
        }

        // -------------------------------------------------------- Y5: Relative-Anchored Dev Sync (9:1 Smoothing)
        for i in 0..n_act {
            let idx = self.active_indices[i];
            let n_s = self.num_slots[idx] as usize;
            let mut rural_sz = 0.0;
            let mut urban_sz = 0.0;
            for sl in 0..n_s {
                if template(self.slots[idx][sl].kind).is_rural_job {
                    rural_sz += self.slots[idx][sl].size;
                } else {
                    urban_sz += self.slots[idx][sl].size;
                }
            }
            let gar_sz = self.infra_size[idx][INFRA_GARRISON];
            let k = self.base_size_per_dev[idx];
            let targets = [
                mt_dev_scale_soft(rural_sz / k[0].max(1e-6)),
                mt_dev_scale_soft(urban_sz / k[1].max(1e-6)),
                mt_dev_scale_soft(gar_sz / k[2].max(1e-6)),
            ];
            let mut deltas = [0i8; 3];
            for d in 0..3 {
                self.dev_smooth[idx][d] =
                    (0.90 * self.dev_smooth[idx][d] + 0.10 * targets[d]).clamp(1.0, 120.0);
                if self.dev_smooth[idx][d] >= self.cur_dev[idx][d] + 1.0 {
                    deltas[d] = 1;
                    self.cur_dev[idx][d] += 1.0;
                    self.expected_dev[idx][d] = self.cur_dev[idx][d];
                } else if self.dev_smooth[idx][d] <= self.cur_dev[idx][d] - 1.0
                    && self.cur_dev[idx][d] >= 2.0
                {
                    deltas[d] = -1;
                    self.cur_dev[idx][d] -= 1.0;
                    self.expected_dev[idx][d] = self.cur_dev[idx][d];
                }
            }
            self.pending_dev_delta[idx] = deltas;
        }

        sink
    }

    /// Build 5 pure-economy feedback channels for every active province (zero military/political/country-UI vars).
    pub fn emit_feedback(
        &mut self,
        prov_feedback: &mut Vec<ProvinceFeedback>,
        country_feedback: &mut Vec<CountryFeedback>,
        config: &EngineConfig,
        force_all: bool,
    ) {
        prov_feedback.clear();
        country_feedback.clear();
        if !config.write_gameplay_feedback {
            return;
        }

        for i in 0..self.active_indices.len() {
            let idx = self.active_indices[i];
            let fb = self.build_province_feedback(idx, force_all);
            prov_feedback.push(fb);
            // Clear one-shot dev deltas after emitting
            self.pending_dev_delta[idx] = [0; 3];
        }

        // Country pure-economy summary in O(P) single pass (zero O(C*P) scan!)
        let n_c = self.country_tags.len();
        self.scratch_c_pop.resize(n_c, 0.0);
        self.scratch_c_fl.resize(n_c, 0.0);
        self.scratch_c_gdp.resize(n_c, 0.0);
        self.scratch_c_pop.fill(0.0);
        self.scratch_c_fl.fill(0.0);
        self.scratch_c_gdp.fill(0.0);

        for &idx in &self.active_indices {
            let c_idx = self.prov_country_idx[idx];
            if c_idx == 0 {
                continue;
            }
            let p: f64 = self.pop[idx].iter().sum();
            self.scratch_c_pop[c_idx] += p;
            self.scratch_c_fl[c_idx] += p * self.fill_lifec[idx][CLASS_SF];
            self.scratch_c_gdp[c_idx] +=
                self.last_annual_net_tax[idx] * 8.0 + self.last_month_trade_val[idx] * 12.0;
        }
        for (c_idx, &tag) in self.country_tags.iter().enumerate() {
            if tag == 0 {
                continue;
            }
            let c_pop = self.scratch_c_pop[c_idx];
            if c_pop <= EPS {
                continue;
            }
            let tax = self.country_annual_tax[c_idx];
            let tar = self.country_annual_tariff[c_idx];
            country_feedback.push(CountryFeedback {
                owner_tag: tag,
                net_tax_fp: f64_to_eu4_fp(tax * EU4_TAX_SCALE),
                tax_total_fp: f64_to_eu4_fp((tax + tar) * EU4_TAX_SCALE),
                tariff_fp: f64_to_eu4_fp(tar * EU4_TAX_SCALE),
                subsidy_fp: 0,
                pop_fp: f64_to_eu4_fp(c_pop),
                sol_fp: f64_to_eu4_fp((self.scratch_c_fl[c_idx] / c_pop) * 10.0),
                gdp_fp: f64_to_eu4_fp(self.scratch_c_gdp[c_idx]),
            });
        }
    }

    pub fn build_province_feedback(&mut self, idx: usize, force_dirty: bool) -> ProvinceFeedback {
        let g = &self.geo.provs[idx];
        let pop = self.pop[idx];
        let tax_ann_eu4 = (self.last_annual_net_tax[idx] * EU4_TAX_SCALE).clamp(0.0, 127.5);
        let trd_eu4 = (self.last_month_trade_val[idx] * MONTHS * EU4_TRADE_SCALE).clamp(0.0, 31.5);
        // 8-bit `mt_tax_mask` (0..=255 -> 0..=127.5/yr) and 6-bit `mt_trd_mask` (0..=63 -> 0..=31.5)
        let mt_tax_mask = (tax_ann_eu4 / 0.50).round().clamp(0.0, 255.0) as u8;
        let mt_trd_mask = (trd_eu4 / 0.50).round().clamp(0.0, 63.0) as u8;

        // `NE_pgn_sol_1..5` unrest tier driven strictly by population-weighted `FillLifeC`
        let p_tot = pop.iter().sum::<f64>().max(EPS);
        let avg_fl = pop
            .iter()
            .enumerate()
            .map(|(c, &pc)| pc * self.fill_lifec[idx][c])
            .sum::<f64>()
            / p_tot;
        let sol_tier: u8 = if avg_fl < 0.65 {
            1
        } else if avg_fl < 0.82 {
            2
        } else if avg_fl < 1.00 {
            3
        } else if avg_fl < 1.25 {
            4
        } else {
            5
        };

        let sig = (u64::from(mt_tax_mask) << 8) | u64::from(mt_trd_mask);
        let mt_dirty = force_dirty || self.prev_mt_sig[idx] != sig;
        self.prev_mt_sig[idx] = sig;

        let pfp = self.cached_pop_fp[idx];
        let bldg = self.prov_bldg_mods[idx];

        ProvinceFeedback {
            province_id: g.pid,
            sol_tier,
            delta_tax: self.pending_dev_delta[idx][0],
            delta_prod: self.pending_dev_delta[idx][1],
            delta_mp: self.pending_dev_delta[idx][2],
            pop_tax_fp: pfp[0],
            pop_prod_fp: pfp[1],
            pop_mp_fp: pfp[2],
            pop_classes_fp: [pfp[3], pfp[4], pfp[5], pfp[6], pfp[7], pfp[8]],
            mt_tax_mask,
            mt_trd_mask,
            infra_road: bldg.road,
            infra_port: bldg.dock,
            infra_granary: u8::from(bldg.has_canal) + u8::from(bldg.has_dam),
            mt_dirty,
        }
    }

    /// 6-class population fixed-point values `[SF, NM, RE, BG, NO, CL]` for EU4 variable export.
    #[inline]
    pub fn pop_classes_fp(&self, pid: u16) -> [i32; NUM_CLASSES] {
        let Some(idx) = self.geo.index_of(pid) else {
            return [0; NUM_CLASSES];
        };
        if !self.active[idx] {
            return [0; NUM_CLASSES];
        }
        let p = self.pop[idx];
        [
            f64_to_eu4_fp(p[0]),
            f64_to_eu4_fp(p[1]),
            f64_to_eu4_fp(p[2]),
            f64_to_eu4_fp(p[3]),
            f64_to_eu4_fp(p[4]),
            f64_to_eu4_fp(p[5]),
        ]
    }

    /// Project complete 6-page unified Province Overview & MT v3.0 Economy UI state
    /// (`总览 / 人口 / 产业 / 产权 / 市场 / 贸财`) plus compatible base variables.
    pub fn project_province_ui(&self, province_id: u16, out: &mut Vec<VarWrite>) {
        super::ui_project::project_mt_province_ui(self, province_id, out);
    }

    pub fn set_province_estate_mask(&mut self, province_id: u16, estate: u16) {
        if let Some(idx) = self.geo.index_of(province_id) {
            if self.bldg_estate[idx] != estate {
                self.bldg_estate[idx] = estate;
                self.prov_bldg_mods[idx] = decode_bldg_mods(
                    self.bldg_econ[idx],
                    self.bldg_civic[idx],
                    self.bldg_estate[idx],
                );
            }
        }
    }

    pub fn sync_province_buildings(
        &mut self,
        province_id: u16,
        econ: u16,
        civic: u16,
        estate: u16,
    ) -> Option<ProvinceFeedback> {
        let idx = self.geo.index_of(province_id)?;
        if !self.active[idx] {
            return None;
        }
        self.bldg_econ[idx] = econ;
        self.bldg_civic[idx] = civic;
        self.bldg_estate[idx] = estate;
        self.prov_bldg_mods[idx] = decode_bldg_mods(econ, civic, estate);
        Some(self.build_province_feedback(idx, true))
    }

    pub fn compute_ownership_fingerprint(&self) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &idx in &self.active_indices {
            h ^= u64::from(self.geo.provs[idx].pid);
            h = h.wrapping_mul(0x0100_0000_01b3);
            h ^= self.owner[idx];
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h.max(1)
    }

    pub fn input_ownership_fingerprint(&self, inputs: &[ProvinceInput]) -> u64 {
        let mut owners = self.owner.clone();
        for inp in inputs {
            if let Some(idx) = self.geo.index_of(inp.province_id) {
                owners[idx] = inp.owner_tag;
            }
        }
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for &idx in &self.active_indices {
            h ^= u64::from(self.geo.provs[idx].pid);
            h = h.wrapping_mul(0x0100_0000_01b3);
            h ^= owners[idx];
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
        h.max(1)
    }

    /// Quick invariant audit verifying zero NaN, zero Inf, zero negative stocks/pops,
    /// and strict `< 1e-8` goods & money conservation.
    pub fn validate_state(&self) -> Option<&'static str> {
        for &idx in &self.active_indices {
            for c in 0..NUM_CLASSES {
                if !self.pop[idx][c].is_finite() || self.pop[idx][c] < 0.0 {
                    return Some("mt_population");
                }
                if !self.class_wealth[idx][c].is_finite() || self.class_wealth[idx][c] < -1e-6 {
                    return Some("mt_wealth");
                }
            }
            if !self.prov_infra_wealth[idx].is_finite() || self.prov_infra_wealth[idx] < -1e-6 {
                return Some("mt_infra_wealth");
            }
            for f in 0..3 {
                if !self.farm_reserve[idx][f].is_finite() || self.farm_reserve[idx][f] < -1e-6 {
                    return Some("mt_farm_reserve");
                }
            }
        }
        for s in &self.sectors {
            if !s.mer_cash.is_finite() || s.mer_cash < -1e-6 {
                return Some("mt_mer_cash");
            }
            for g in 0..NUM_TRADED_GOODS {
                if !s.stock[g].is_finite() || s.stock[g] < -1e-6 {
                    return Some("mt_stock");
                }
                if !s.prices[g].is_finite() || s.prices[g] < 0.49 {
                    return Some("mt_price");
                }
            }
        }
        if !self.max_goods_residual.is_finite() || self.max_goods_residual >= 1e-8 {
            return Some("mt_goods_conservation");
        }
        if !self.max_money_residual.is_finite() || self.max_money_residual >= 1e-8 {
            return Some("mt_money_conservation");
        }
        None
    }
}

/// Gentle MT-inspired diminishing cap on very high development targets (`Dev_ScaleDown`)
/// while remaining 1:1 linear across normal 1..30 EU4 province ranges.
#[inline]
fn mt_dev_scale_soft(raw: f64) -> f64 {
    let mut x = raw.max(1.0);
    for t in [60.0f64, 120.0, 240.0] {
        if x > t * 0.5 {
            let r = (x / t).min(1.0);
            x *= 0.5 + 0.5 * (1.0 - r * r);
        }
    }
    x.clamp(1.0, 120.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mt_econ::persist::{from_bytes_v6, to_bytes_v6};
    use tau_bridge_api::EngineMode;

    fn mk_date(year: i32, month: u8) -> Eu4Date {
        Eu4Date {
            raw_hours: Eu4Date::EPOCH_1_1_1_HOURS + ((year - 1) * 365 + (month as i32 - 1) * 30) * 24,
            year,
            month,
            day: 1,
        }
    }

    #[test]
    fn month_and_year_steps_keep_goods_and_double_entry_money_residual_below_1e8() {
        let topo = Topology::load(None);
        let mut world = MtWorld::new(&topo);
        let cfg = EngineConfig {
            mode: EngineMode::Vic3,
            ..EngineConfig::default()
        };
        world.init(mk_date(1444, 11), &[]);
        assert_eq!(world.active_indices.len(), 2_890);

        let mut pf = Vec::new();
        let mut cf = Vec::new();
        for k in 0..24 {
            let d = mk_date(1444 + ((10 + k) / 12) as i32, ((10 + k) % 12 + 1) as u8);
            let st = world.step_month(d, &[], &mut pf, &mut cf, &cfg);
            assert!(st.total_pop_k > 350_000.0 && st.total_pop_k < 450_000.0);
            assert_eq!(
                world.validate_state(),
                None,
                "month k={k} g_res={:.3e} m_res={:.3e} gold={:.3} sink={:.3} money={:.3}",
                world.last_goods_residual,
                world.last_money_residual,
                world.last_gold_minted,
                world.last_money_sink,
                world.total_money()
            );
        }
        let (g_res, m_res) = world.audit_conservation();
        assert!(g_res < 1e-8, "goods conservation residual too large: {g_res:.3e}");
        assert!(m_res < 1e-8, "money conservation residual too large: {m_res:.3e}");
    }

    #[test]
    fn dormant_province_colonization_activates_cleanly_within_conservation_bound() {
        // RF3: find a dormant uncolonized province and activate it mid-campaign
        let topo = Topology::load(None);
        let mut world = MtWorld::new(&topo);
        let cfg = EngineConfig::default();
        world.init(mk_date(1444, 11), &[]);

        let dormant_pid = world
            .geo
            .provs
            .iter()
            .find(|p| !p.is_active_1444)
            .expect("must have dormant uncolonized provinces")
            .pid;
        let d_idx = world.geo.index_of(dormant_pid).unwrap();
        assert!(!world.active[d_idx]);

        let mut pf = Vec::new();
        let mut cf = Vec::new();
        let _ = world.step_month(mk_date(1444, 12), &[], &mut pf, &mut cf, &cfg);

        // Mid-campaign colonization completes on `dormant_pid`
        let col_inp = [ProvinceInput {
            province_id: dormant_pid,
            is_city: true,
            base_tax_fp: 2_000,
            base_production_fp: 2_000,
            base_manpower_fp: 1_000,
            local_autonomy_fp: 50_000,
            devastation_fp: 0,
            trade_good_id: -1,
            owner_tag: 0x0050_4F52, // POR
            controller_tag: 0x0050_4F52,
            proximity_fp: 40_000,
            bldg_econ: None,
            bldg_civic: None,
        }];
        let _ = world.step_month(mk_date(1445, 1), &col_inp, &mut pf, &mut cf, &cfg);

        assert!(world.active[d_idx], "dormant province must activate on colonization");
        assert!(world.last_colonize_money_inflow > 0.0);
        assert!(world.base_size_per_dev[d_idx][0] > 0.0);
        assert_eq!(world.validate_state(), None);
        let (g_res, m_res) = world.audit_conservation();
        assert!(g_res < 1e-8 && m_res < 1e-8, "RF3 residual: g={g_res:.3e} m={m_res:.3e}");
    }

    #[test]
    fn external_dev_change_shifts_job_capacity_without_mutating_population() {
        // RF4: external +5 BT and dropping to 1 never directly mutates population or divides by zero
        let topo = Topology::load(None);
        let mut world = MtWorld::new(&topo);
        let cfg = EngineConfig::default();
        world.init(mk_date(1444, 11), &[]);

        let pid = 183u16; // Paris
        let idx = world.geo.index_of(pid).unwrap();
        let pop_before = world.pop[idx];
        let rural_before: f64 = world.slots[idx][..world.num_slots[idx] as usize]
            .iter()
            .filter(|s| template(s.kind).is_rural_job)
            .map(|s| s.size)
            .sum();

        let mut pf = Vec::new();
        let mut cf = Vec::new();
        let bt_cur = world.cur_dev[idx][0];
        let bp_cur = world.cur_dev[idx][1];
        let bm_cur = world.cur_dev[idx][2];

        // External +5 base_tax edit in a non-January month (no annual demographics)
        let boost = [ProvinceInput {
            province_id: pid,
            is_city: true,
            base_tax_fp: ((bt_cur + 5.0) * 1000.0) as i32,
            base_production_fp: (bp_cur * 1000.0) as i32,
            base_manpower_fp: (bm_cur * 1000.0) as i32,
            local_autonomy_fp: 0,
            devastation_fp: 0,
            trade_good_id: -1,
            owner_tag: 0,
            controller_tag: 0,
            proximity_fp: 80_000,
            bldg_econ: None,
            bldg_civic: None,
        }];
        world.step_month(mk_date(1444, 12), &boost, &mut pf, &mut cf, &cfg);
        let rural_after_boost: f64 = world.slots[idx][..world.num_slots[idx] as usize]
            .iter()
            .filter(|s| template(s.kind).is_rural_job)
            .map(|s| s.size)
            .sum();
        assert!(rural_after_boost > rural_before * 1.10, "external +5 BT must expand rural jobs");
        assert_eq!(world.pop[idx], pop_before, "external dev edit must NEVER directly mutate pop");

        // Drop all 3 dev values to hard floor 1 -> no NaN / div-by-zero, pop still untouched
        let floor_inp = [ProvinceInput {
            province_id: pid,
            is_city: true,
            base_tax_fp: 1_000,
            base_production_fp: 1_000,
            base_manpower_fp: 1_000,
            local_autonomy_fp: 0,
            devastation_fp: 0,
            trade_good_id: -1,
            owner_tag: 0,
            controller_tag: 0,
            proximity_fp: 80_000,
            bldg_econ: None,
            bldg_civic: None,
        }];
        world.step_month(mk_date(1445, 2), &floor_inp, &mut pf, &mut cf, &cfg);
        assert_eq!(world.validate_state(), None);
        assert_eq!(world.pop[idx], pop_before, "dev floor drop must not mutate pop");
    }

    #[test]
    fn taus_v6_round_trip_preserves_state_and_base_size_per_dev_anchors() {
        let topo = Topology::load(None);
        let mut world = MtWorld::new(&topo);
        let cfg = EngineConfig::default();
        world.init(mk_date(1444, 11), &[]);
        let mut pf = Vec::new();
        let mut cf = Vec::new();
        world.step_month(mk_date(1444, 12), &[], &mut pf, &mut cf, &cfg);
        world.step_month(mk_date(1445, 1), &[], &mut pf, &mut cf, &cfg);

        let bytes = to_bytes_v6(&world);
        assert_eq!(&bytes[..8], b"TAUS\x06\0\0\0");

        let mut restored = MtWorld::new(&topo);
        let date = from_bytes_v6(&mut restored, &bytes).expect("TAUS v6 restore must succeed");
        assert_eq!(date, world.last_date);
        assert_eq!(restored.active_indices.len(), world.active_indices.len());
        let h_idx = world.geo.index_of(684).unwrap();
        assert_eq!(restored.base_size_per_dev[h_idx], world.base_size_per_dev[h_idx]);
        assert_eq!(restored.pop[h_idx], world.pop[h_idx]);
        assert_eq!(restored.infra_size[h_idx], world.infra_size[h_idx]);
        assert_eq!(to_bytes_v6(&restored), bytes, "TAUS v6 round-trip must be byte-identical");
    }
}
