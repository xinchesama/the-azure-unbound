//! Complete 6-page unified Province Overview & MT v3.0 Economy UI projector.
//!
//! IMPORTANT EU4 `ck2text.cpp` INVARIANT:
//! Never prefix UI-displayed variables with `TAU_`! `TAU` is a vanilla EU4
//! country tag (`Taungu`), causing `ck2text.cpp:267` to misparse
//! `[This.TAU_*.GetValue]` as a tag scope hop and render blank text.
//! All UI-displayed variables therefore use the tag-safe `NE_mt_` / `NE_ec_` prefixes.

use super::geography::decode_bldg_mods;
use super::goods::{
    group_members, member_utility, SubGroup, ALL_SUB_GROUPS, DEFAULT_BAND_DELTA,
    DEFAULT_BAND_GAMMA, GOOD_FISH, GOOD_GRAIN, GOOD_LIVESTOCK, GOOD_SPECS, NUM_SUB_GROUPS,
    NUM_TRADED_GOODS,
};
use super::industry::{
    produce_month_slots, slot_labor_demand, template, LAB_BG, LAB_CL, LAB_LT, LAB_NM, LAB_NO,
    LAB_R, LAB_UL, NUM_PROP_CATS,
};
use super::population::{
    amenities_city_cap, CLASS_BG, CLASS_CL, CLASS_NM, CLASS_NO, CLASS_RE, CLASS_SF, NUM_CLASSES,
};
use super::property::{INFRA_AMENITIES, INFRA_GARRISON, NUM_INFRA, NUM_OWNERS};
use super::trade::{calc_sector_trade_score, max_reach_hops};
use super::world::MtWorld;
use tau_bridge_api::{f64_to_eu4_fp, VarWrite};

const EPS: f64 = 1e-12;
const MONTHS: f64 = 12.0;
const EU4_TAX_SCALE: f64 = 0.08;
const EU4_TRADE_SCALE: f64 = 0.04;

// ---------------------------------------------------------------------------
// Compile-time static UI key tables (tag-safe `NE_mt_` prefix)
// ---------------------------------------------------------------------------

const DEV_CUR_KEYS: [&str; 3] = ["NE_mt_dev_cur_0", "NE_mt_dev_cur_1", "NE_mt_dev_cur_2"];
const DEV_EXP_KEYS: [&str; 3] = ["NE_mt_dev_exp_0", "NE_mt_dev_exp_1", "NE_mt_dev_exp_2"];
const JOB_SZ_KEYS: [&str; 3] = ["NE_mt_job_sz_0", "NE_mt_job_sz_1", "NE_mt_job_sz_2"];
const JOB_FILL_KEYS: [&str; 3] = ["NE_mt_job_fill_0", "NE_mt_job_fill_1", "NE_mt_job_fill_2"];

macro_rules! cls_keys {
    ($prefix:literal) => {
        [
            concat!($prefix, "sf"),
            concat!($prefix, "nm"),
            concat!($prefix, "re"),
            concat!($prefix, "bg"),
            concat!($prefix, "no"),
            concat!($prefix, "cl"),
        ]
    };
}

const CLS_POP: [&str; NUM_CLASSES] = cls_keys!("NE_mt_pop_");
const CLS_LIFEC: [&str; NUM_CLASSES] = cls_keys!("NE_mt_lifec_");
const CLS_DPOP: [&str; NUM_CLASSES] = cls_keys!("NE_mt_dpop_");
const CLS_WEALTH: [&str; NUM_CLASSES] = cls_keys!("NE_mt_w_");
const CLS_FOOD: [&str; NUM_CLASSES] = cls_keys!("NE_mt_food_");
const CLS_COMF: [&str; NUM_CLASSES] = cls_keys!("NE_mt_comf_");
const CLS_LUX: [&str; NUM_CLASSES] = cls_keys!("NE_mt_lux_");
const CLS_KNOW: [&str; NUM_CLASSES] = cls_keys!("NE_mt_know_");
const CLS_WAGE: [&str; NUM_CLASSES] = cls_keys!("NE_mt_wage_");
const CLS_EMP: [&str; NUM_CLASSES] = cls_keys!("NE_mt_emp_");
const CLS_BR: [&str; NUM_CLASSES] = cls_keys!("NE_mt_br_");
const CLS_DR: [&str; NUM_CLASSES] = cls_keys!("NE_mt_dr_");
const CLS_MIG: [&str; NUM_CLASSES] = cls_keys!("NE_mt_mig_");
const CLS_INC: [&str; NUM_CLASSES] = cls_keys!("NE_mt_inc_");
const CLS_SPENT: [&str; NUM_CLASSES] = cls_keys!("NE_mt_spent_");

macro_rules! cat_keys {
    ($prefix:literal) => {
        [
            concat!($prefix, "agr"),
            concat!($prefix, "for"),
            concat!($prefix, "ext"),
            concat!($prefix, "fish"),
            concat!($prefix, "ind"),
            concat!($prefix, "comm"),
            concat!($prefix, "acad"),
        ]
    };
}

const CAT_SZ: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_sz_");
const CAT_OPEN: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_open_");
const CAT_REV: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_rev_");
const CAT_SOPH: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_soph_");
const CAT_PROF: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_prof_");
const CAT_MGN: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_mgn_");
const CAT_INFILL: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_infill_");
const CAT_S1K: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_s1k_");
const CAT_S1SZ: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_s1sz_");
const CAT_S2K: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_s2k_");
const CAT_S2SZ: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_cat_s2sz_");
const PRP_MAINT: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_pmaint_");
const PRP_DES: [&str; NUM_PROP_CATS] = cat_keys!("NE_mt_pdes_");

macro_rules! share_row {
    ($cat:literal) => {
        [
            concat!("NE_mt_sh_", $cat, "_sf"),
            concat!("NE_mt_sh_", $cat, "_nm"),
            concat!("NE_mt_sh_", $cat, "_re"),
            concat!("NE_mt_sh_", $cat, "_bg"),
            concat!("NE_mt_sh_", $cat, "_no"),
            concat!("NE_mt_sh_", $cat, "_cl"),
            concat!("NE_mt_sh_", $cat, "_bu"),
        ]
    };
}

const PRP_SHARES: [[&str; NUM_OWNERS]; NUM_PROP_CATS] = [
    share_row!("agr"),
    share_row!("for"),
    share_row!("ext"),
    share_row!("fish"),
    share_row!("ind"),
    share_row!("comm"),
    share_row!("acad"),
];

macro_rules! infra_keys {
    ($prefix:literal) => {
        [
            concat!($prefix, "path"),
            concat!($prefix, "harb"),
            concat!($prefix, "amen"),
            concat!($prefix, "irri"),
            concat!($prefix, "capi"),
            concat!($prefix, "garr"),
        ]
    };
}

const INF_SZ: [&str; NUM_INFRA] = infra_keys!("NE_mt_inf_sz_");
const INF_DEC: [&str; NUM_INFRA] = infra_keys!("NE_mt_inf_dec_");
const INF_GF: [&str; NUM_INFRA] = infra_keys!("NE_mt_inf_gf_");
const INF_FF: [&str; NUM_INFRA] = infra_keys!("NE_mt_inf_ff_");

macro_rules! sg16_keys {
    ($prefix:literal) => {
        [
            concat!($prefix, "0"),
            concat!($prefix, "1"),
            concat!($prefix, "2"),
            concat!($prefix, "3"),
            concat!($prefix, "4"),
            concat!($prefix, "5"),
            concat!($prefix, "6"),
            concat!($prefix, "7"),
            concat!($prefix, "8"),
            concat!($prefix, "9"),
            concat!($prefix, "10"),
            concat!($prefix, "11"),
            concat!($prefix, "12"),
            concat!($prefix, "13"),
            concat!($prefix, "14"),
            concat!($prefix, "15"),
        ]
    };
}

const SG_STK: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_stk_");
const SG_PX: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_px_");
const SG_FILL: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_fill_");
const SG_NET: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_net_");

const SG_M1U: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_m1u_");
const SG_M1S: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_m1s_");
const SG_M2U: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_m2u_");
const SG_M2S: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_m2s_");
const SG_M3U: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_m3u_");
const SG_M3S: [&str; NUM_SUB_GROUPS] = sg16_keys!("NE_mt_sg_m3s_");

macro_rules! good37_keys {
    ($prefix:literal) => {
        [
            concat!($prefix, "0"),  concat!($prefix, "1"),  concat!($prefix, "2"),
            concat!($prefix, "3"),  concat!($prefix, "4"),  concat!($prefix, "5"),
            concat!($prefix, "6"),  concat!($prefix, "7"),  concat!($prefix, "8"),
            concat!($prefix, "9"),  concat!($prefix, "10"), concat!($prefix, "11"),
            concat!($prefix, "12"), concat!($prefix, "13"), concat!($prefix, "14"),
            concat!($prefix, "15"), concat!($prefix, "16"), concat!($prefix, "17"),
            concat!($prefix, "18"), concat!($prefix, "19"), concat!($prefix, "20"),
            concat!($prefix, "21"), concat!($prefix, "22"), concat!($prefix, "23"),
            concat!($prefix, "24"), concat!($prefix, "25"), concat!($prefix, "26"),
            concat!($prefix, "27"), concat!($prefix, "28"), concat!($prefix, "29"),
            concat!($prefix, "30"), concat!($prefix, "31"), concat!($prefix, "32"),
            concat!($prefix, "33"), concat!($prefix, "34"), concat!($prefix, "35"),
            concat!($prefix, "36"),
        ]
    };
}

const GOOD_PX: [&str; NUM_TRADED_GOODS] = good37_keys!("NE_mt_gp_");
const GOOD_STK: [&str; NUM_TRADED_GOODS] = good37_keys!("NE_mt_gs_");

/// Exact static list of the top-3 display goods per substitution group (matches
/// `build_economy_ui.py` `SUB_GROUPS_*` 1:1).
pub const SUB_GROUP_TOP3: [[Option<usize>; 3]; NUM_SUB_GROUPS] = [
    [Some(0), Some(1), Some(2)],     // 0 Food: grain, livestock, fish
    [Some(3), None, None],           // 1 Salt: salt
    [Some(4), Some(5), Some(6)],     // 2 Fiber: wool, cotton, fur
    [Some(7), Some(8), None],        // 3 Fuel: timber, coal
    [Some(12), Some(13), Some(6)],   // 4 ComfortCloth: cloth, consumer_goods, fur
    [Some(14), Some(15), Some(17)],  // 5 Drink: wine, tea, sugar
    [Some(7), Some(9), None],        // 6 Timber: timber, tropical_wood
    [Some(10), Some(11), None],      // 7 Metal: iron, copper
    [Some(19), Some(20), None],      // 8 PaperGlass: paper, glass
    [Some(21), Some(22), None],      // 9 Naval: naval_supplies, ships
    [Some(25), Some(26), Some(27)],  // 10 LuxCraft: silk, chinaware, gems
    [Some(30), Some(31), Some(33)],  // 11 LuxExotic: spices, cloves, incense
    [Some(23), None, None],          // 12 Industrial: industrial_goods
    [Some(36), None, None],          // 13 Knowledge: knowledge
    [Some(24), None, None],          // 14 Armaments: armaments
    [Some(35), None, None],          // 15 Slaves: slaves
];

#[inline]
fn emit(out: &mut Vec<VarWrite>, key: &'static str, v: f64) {
    out.push(VarWrite {
        key,
        value_fp: f64_to_eu4_fp(v),
    });
}

/// Compute instantaneous damped cheapest-first share (%) for each member of `group`
/// using the exact same `DEFAULT_BAND_DELTA (8%)` and `DEFAULT_BAND_GAMMA (8.0)`
/// narrow-band rule used in `goods::substitute_buy`.
fn compute_group_member_shares(
    group: SubGroup,
    lhma: f64,
    prices: &[f64],
    stocks: &[f64],
) -> ([f64; 8], [f64; 8]) {
    let members = group_members(group);
    let n = members.len().min(8);
    let mut util_px = [0.0f64; 8];
    let mut shares = [0.0f64; 8];
    if n == 0 {
        return (util_px, shares);
    }

    let mut min_up = f64::INFINITY;
    let mut active_cnt = 0usize;
    for (i, &gid) in members.iter().take(n).enumerate() {
        let u = member_utility(group, gid, lhma).max(0.01);
        let p = prices[gid].max(0.01);
        let up = p / u;
        util_px[i] = up;
        if stocks[gid] > EPS {
            if up < min_up {
                min_up = up;
            }
            active_cnt += 1;
        }
    }
    if active_cnt == 0 {
        for &up in util_px.iter().take(n) {
            if up > 0.0 && up < min_up {
                min_up = up;
            }
        }
        if !min_up.is_finite() {
            return (util_px, shares);
        }
    }

    let cap = min_up * (1.0 + DEFAULT_BAND_DELTA);
    let mut w_sum = 0.0;
    let mut weights = [0.0f64; 8];
    for (i, &gid) in members.iter().take(n).enumerate() {
        let has_stock = active_cnt == 0 || stocks[gid] > EPS;
        if !has_stock {
            continue;
        }
        let up = util_px[i];
        if up <= cap {
            let ratio = (min_up / up).clamp(0.0, 1.0);
            let w = ratio.powf(DEFAULT_BAND_GAMMA)
                * if active_cnt > 0 { stocks[gid].max(0.01) } else { 1.0 };
            weights[i] = w;
            w_sum += w;
        }
    }

    if w_sum > EPS {
        for i in 0..n {
            shares[i] = (weights[i] / w_sum) * 100.0;
        }
    }
    (util_px, shares)
}

/// Project full 6-page unified Province Overview & MT v3.0 Economy state for `province_id`.
pub fn project_mt_province_ui(world: &MtWorld, province_id: u16, out: &mut Vec<VarWrite>) {
    out.clear();
    out.reserve(576);

    let Some(idx) = world.geo.index_of(province_id) else {
        emit(out, "ne_ec_ready", 0.0);
        return;
    };
    let active = world.active[idx];
    emit(out, "ne_ec_ready", f64::from(u8::from(active)));
    if !active {
        return;
    }

    let g = &world.geo.provs[idx];
    let pop = world.pop[idx];
    let total_pop: f64 = pop.iter().sum();
    let tier_pop = [
        pop[CLASS_SF] + pop[CLASS_NM],
        pop[CLASS_RE] + pop[CLASS_CL],
        pop[CLASS_BG] + pop[CLASS_NO],
    ];

    // ====================================================== Compatible Base Keys
    // Keep `TAU_pop_*` for script/save compatibility, and emit tag-safe `NE_mt_pop_*` for UI text!
    emit(out, "TAU_pop_sf", pop[CLASS_SF]);
    emit(out, "TAU_pop_nm", pop[CLASS_NM]);
    emit(out, "TAU_pop_re", pop[CLASS_RE]);
    emit(out, "TAU_pop_bg", pop[CLASS_BG]);
    emit(out, "TAU_pop_no", pop[CLASS_NO]);
    emit(out, "TAU_pop_cl", pop[CLASS_CL]);
    for c in 0..NUM_CLASSES {
        emit(out, CLS_POP[c], pop[c]);
    }

    emit(out, "population", total_pop);
    emit(out, "population_show", total_pop);
    emit(out, "pop_tax", tier_pop[0]);
    emit(out, "pop_production", tier_pop[1]);
    emit(out, "pop_manpower", tier_pop[2]);
    emit(out, "pop_tax_show", tier_pop[0]);
    emit(out, "pop_production_show", tier_pop[1]);
    emit(out, "pop_manpower_show", tier_pop[2]);
    emit(out, "NE_ec_pop_total", total_pop);

    let tax_eu4 = (world.last_annual_net_tax[idx] * EU4_TAX_SCALE).clamp(0.0, 127.5);
    let trd_eu4 = (world.last_month_trade_val[idx] * MONTHS * EU4_TRADE_SCALE).clamp(0.0, 31.5);
    emit(out, "NE_ec_imp_tax", tax_eu4);
    emit(out, "NE_ec_imp_trade", trd_eu4);

    let avg_fl = pop
        .iter()
        .enumerate()
        .map(|(c, &pc)| pc * world.fill_lifec[idx][c])
        .sum::<f64>()
        / total_pop.max(EPS);
    let sol_tier: usize = if avg_fl < 0.65 {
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
    emit(out, "NE_ec_sol_tier", sol_tier as f64);
    emit(out, "NE_ec_imp_unrest", [0.0, 3.0, 1.5, 0.0, -1.0, -2.0][sol_tier]);
    emit(out, "NE_mt_avg_lifec", avg_fl * 100.0);

    let bldg = decode_bldg_mods(
        world.bldg_econ[idx],
        world.bldg_civic[idx],
        world.bldg_estate[idx],
    );
    emit(out, "NE_ec_infra_road", f64::from(bldg.road));
    emit(out, "NE_ec_infra_port", f64::from(bldg.dock));
    emit(out, "NE_ec_infra_granary", f64::from(u8::from(bldg.has_canal) + u8::from(bldg.has_dam)));
    emit(out, "NE_ec_infra_lvl", world.infra_size[idx].iter().sum::<f64>());
    emit(out, "NE_ec_pm_ws", f64::from(bldg.prod));

    // ====================================================== Page 1: Overview (总览)
    let n_s = world.num_slots[idx] as usize;
    let mut rural_sz = 0.0;
    let mut rural_cur = 0.0;
    let mut urban_sz = 0.0;
    let mut urban_cur = 0.0;
    for sl in 0..n_s {
        let s = &world.slots[idx][sl];
        if template(s.kind).is_rural_job {
            rural_sz += s.size;
            rural_cur += s.size_cur;
        } else {
            urban_sz += s.size;
            urban_cur += s.size_cur;
        }
    }
    let garr_sz = world.infra_size[idx][INFRA_GARRISON];
    let total_jobs = rural_sz + urban_sz + garr_sz;
    let active_jobs = rural_cur + urban_cur + garr_sz * world.prod_fill[idx][LAB_R as usize];
    emit(out, "NE_ec_jobs", total_jobs);
    emit(out, "NE_ec_dsp_emp", (active_jobs / total_jobs.max(EPS)).clamp(0.0, 1.0) * 100.0);
    emit(out, "mothly_tax_progress_show", (rural_cur / rural_sz.max(EPS)).clamp(0.0, 1.0));
    emit(out, "mothly_production_progress_show", (urban_cur / urban_sz.max(EPS)).clamp(0.0, 1.0));
    emit(out, "mothly_manpower_progress_show", (garr_sz / 20.0).clamp(0.0, 1.0));

    let job_sz = [rural_sz, urban_sz, garr_sz];
    let job_fill = [
        (rural_cur / rural_sz.max(EPS)).clamp(0.0, 1.0) * 100.0,
        (urban_cur / urban_sz.max(EPS)).clamp(0.0, 1.0) * 100.0,
        world.prod_fill[idx][LAB_R as usize].clamp(0.0, 1.0) * 100.0,
    ];
    for d in 0..3 {
        emit(out, DEV_CUR_KEYS[d], world.cur_dev[idx][d]);
        emit(out, DEV_EXP_KEYS[d], world.dev_smooth[idx][d]);
        emit(out, JOB_SZ_KEYS[d], job_sz[d]);
        emit(out, JOB_FILL_KEYS[d], job_fill[d]);
    }

    let food_base_sum: f64 = world.monthly_food_baseline[idx].iter().sum();
    let granary_sum: f64 = world.farm_reserve[idx].iter().sum();
    let granary_months = if food_base_sum > EPS {
        (granary_sum / food_base_sum).clamp(0.0, 24.0)
    } else {
        0.0
    };
    emit(out, "NE_mt_granary_m", granary_months);
    emit(out, "NE_mt_geo_terr", f64::from(g.terrain));
    emit(out, "NE_mt_geo_clim", f64::from(g.climate_temp));
    let port_code: u8 = if g.cot_level >= 3 {
        5
    } else if g.cot_level == 2 {
        4
    } else if g.cot_level == 1 {
        3
    } else if g.coastal {
        2
    } else if g.river_factor >= 0.30 {
        1
    } else {
        0
    };
    emit(out, "NE_mt_geo_port", f64::from(port_code));
    emit(out, "NE_mt_geo_coal", f64::from(u8::from(g.has_latent_coal)));

    // ====================================================== Page 2: Population (人口)
    let am_cap = amenities_city_cap(
        world.infra_size[idx][INFRA_AMENITIES],
        f64::from(bldg.health),
    );
    emit(out, "NE_mt_amen_re", pop[CLASS_RE]);
    emit(out, "NE_mt_amen_cap", am_cap);
    emit(out, "NE_mt_pop_lt", pop[CLASS_RE] * 0.01);
    emit(out, "NE_mt_wage_lt", world.wages[idx][LAB_LT as usize]);

    let ystart = world.pop_year_start[idx];
    let mut dpop_tot = 0.0;
    let mut mig_tot = 0.0;
    let mut net_gr = 0.0;
    let labor_idx_for_class: [usize; NUM_CLASSES] = [
        LAB_R as usize,
        LAB_NM as usize,
        LAB_UL as usize,
        LAB_BG as usize,
        LAB_NO as usize,
        LAB_CL as usize,
    ];
    let yr_m = world.fill_lifec_yr_months;
    for c in 0..NUM_CLASSES {
        let dp = pop[c] - ystart[c];
        let mg = if c < 3 { world.pop_mig_ytd[idx][c] } else { 0.0 };
        dpop_tot += dp;
        mig_tot += mg;
        let br = world.birth_rate_pct[idx][c];
        let dr = world.death_rate_pct[idx][c];
        net_gr += (br - dr) * pop[c] / total_pop.max(EPS);
        let lk = labor_idx_for_class[c];
        let ann_inc = if yr_m >= 2 {
            world.class_year_income[idx][c] * (MONTHS / f64::from(yr_m))
        } else if world.last_class_annual_income[idx][c] > EPS {
            world.last_class_annual_income[idx][c]
        } else {
            world.class_year_income[idx][c] * MONTHS
        };
        emit(out, CLS_LIFEC[c], world.fill_lifec[idx][c] * 100.0);
        emit(out, CLS_DPOP[c], dp);
        emit(out, CLS_WEALTH[c], world.class_wealth[idx][c]);
        emit(out, CLS_FOOD[c], world.fill_food[idx][c] * 100.0);
        emit(out, CLS_COMF[c], world.fill_comfort[idx][c] * 100.0);
        emit(out, CLS_LUX[c], world.fill_luxury[idx][c] * 100.0);
        emit(out, CLS_KNOW[c], world.fill_knowledge[idx][c] * 100.0);
        emit(out, CLS_WAGE[c], world.wages[idx][lk]);
        emit(out, CLS_EMP[c], world.prod_fill[idx][lk] * 100.0);
        emit(out, CLS_BR[c], br);
        emit(out, CLS_DR[c], dr);
        emit(out, CLS_MIG[c], mg);
        emit(out, CLS_INC[c], ann_inc);
        emit(out, CLS_SPENT[c], world.class_month_spent[idx][c] * MONTHS);
    }
    emit(out, "NE_ec_dpop_total", dpop_tot);
    emit(out, "NE_ec_mig_total", mig_tot);
    emit(out, "NE_ec_nat_total", dpop_tot - mig_tot);
    emit(out, "population_growth_show", net_gr);

    // ====================================================== Page 3: Industry (产业)
    let sec = world.prov_to_sector[idx];
    let st = &world.sectors[sec];
    let mine_prod = if world.mine_start[idx] > EPS {
        (world.mine_amount[idx] / world.mine_start[idx]).clamp(0.25, 2.0)
    } else {
        1.0
    };
    let mine_pct = if world.mine_start[idx] > EPS {
        (world.mine_amount[idx] / world.mine_start[idx] * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };
    emit(out, "NE_mt_mine_pct", mine_pct);

    let ui_prod = produce_month_slots(
        &world.slots[idx],
        world.num_slots[idx],
        g,
        &bldg,
        world.last_date.month.max(1),
        world.last_date.year.max(1444),
        mine_prod,
        world.devastation[idx],
        &world.last_group_fills[idx],
        &world.last_good_fills[idx],
        &st.prices,
    );

    let mut cat_sz = [0.0f64; NUM_PROP_CATS];
    let mut cat_cur = [0.0f64; NUM_PROP_CATS];
    let mut cat_rev = [0.0f64; NUM_PROP_CATS];
    let mut cat_spend = [0.0f64; NUM_PROP_CATS];
    let mut cat_soph_num = [0.0f64; NUM_PROP_CATS];
    let mut cat_infill_num = [0.0f64; NUM_PROP_CATS];
    let mut cat_s1: [(i32, f64); NUM_PROP_CATS] = [(-1, 0.0); NUM_PROP_CATS];
    let mut cat_s2: [(i32, f64); NUM_PROP_CATS] = [(-1, 0.0); NUM_PROP_CATS];

    let mut total_wage_bill = 0.0;
    let mut total_rev_ann = 0.0;
    let mut total_spend_ann = 0.0;

    for sl in 0..n_s {
        let s = &world.slots[idx][sl];
        let cat = (s.prop_cat as usize).min(NUM_PROP_CATS - 1);
        let tpl = template(s.kind);
        cat_sz[cat] += s.size;
        cat_cur[cat] += s.size_cur;
        cat_soph_num[cat] += s.soph * s.size;

        let mut ifill_sum = 0.0;
        let mut ifill_cnt = 0usize;
        for &(grp, _) in tpl.inputs {
            ifill_sum += world.last_group_fills[idx][grp as usize];
            ifill_cnt += 1;
        }
        for &(gid, _) in tpl.direct_inputs {
            ifill_sum += world.last_good_fills[idx][gid];
            ifill_cnt += 1;
        }
        let slot_infill = if ifill_cnt > 0 {
            (ifill_sum / ifill_cnt as f64).clamp(0.0, 1.0)
        } else {
            1.0
        };
        cat_infill_num[cat] += slot_infill * s.size;

        let rev_m = if s.month_income > EPS {
            s.month_income
        } else {
            let mut probe_val = 0.0;
            for (oi, &(gid, _)) in tpl.outputs.iter().take(4).enumerate() {
                if gid < NUM_TRADED_GOODS {
                    probe_val += ui_prod.slot_outputs[sl][oi] * st.prices[gid];
                }
            }
            probe_val
        };
        let lab_m = slot_labor_demand(s, g) * (s.size_cur / s.size.max(EPS)).clamp(0.0, 1.0) / MONTHS;
        let wage_m = lab_m * world.wages[idx][tpl.labor_kind as usize];
        let spend_m = if s.month_spend > EPS {
            s.month_spend
        } else {
            wage_m
        };

        cat_rev[cat] += rev_m * MONTHS;
        cat_spend[cat] += spend_m * MONTHS;
        total_rev_ann += rev_m * MONTHS;
        total_spend_ann += spend_m * MONTHS;
        total_wage_bill += wage_m * MONTHS;

        let kind_i = i32::from(s.kind);
        if s.size > cat_s1[cat].1 {
            cat_s2[cat] = cat_s1[cat];
            cat_s1[cat] = (kind_i, s.size);
        } else if s.size > cat_s2[cat].1 {
            cat_s2[cat] = (kind_i, s.size);
        }
    }

    emit(out, "NE_mt_ind_rev", total_rev_ann);
    let mut prp_total = 0.0;
    for cat in 0..NUM_PROP_CATS {
        let sz = cat_sz[cat];
        prp_total += sz;
        let open_pct = if sz > EPS { (cat_cur[cat] / sz).clamp(0.0, 1.0) * 100.0 } else { 0.0 };
        let soph = if sz > EPS { cat_soph_num[cat] / sz } else { 1.0 };
        let infill_pct = if sz > EPS { (cat_infill_num[cat] / sz).clamp(0.0, 1.0) * 100.0 } else { 100.0 };
        let prof = cat_rev[cat] - cat_spend[cat];
        let mgn = if cat_rev[cat] > EPS { (prof / cat_rev[cat] * 100.0).clamp(-99.0, 99.0) } else { 0.0 };
        emit(out, CAT_SZ[cat], sz);
        emit(out, CAT_OPEN[cat], open_pct);
        emit(out, CAT_REV[cat], cat_rev[cat]);
        emit(out, CAT_SOPH[cat], soph);
        emit(out, CAT_PROF[cat], prof);
        emit(out, CAT_MGN[cat], mgn);
        emit(out, CAT_INFILL[cat], infill_pct);
        emit(out, CAT_S1K[cat], f64::from(cat_s1[cat].0));
        emit(out, CAT_S1SZ[cat], cat_s1[cat].1);
        emit(out, CAT_S2K[cat], f64::from(cat_s2[cat].0));
        emit(out, CAT_S2SZ[cat], cat_s2[cat].1);
    }

    let fac_tax = world.last_annual_net_tax[idx].max(0.0);
    let fac_wage = total_wage_bill.min(total_rev_ann);
    let fac_maint = (total_spend_ann - fac_wage).max(0.0);
    let fac_div = (total_rev_ann - fac_wage - fac_maint - fac_tax).max(0.0);
    let fac_sum = (fac_wage + fac_div + fac_maint + fac_tax).max(EPS);
    emit(out, "NE_mt_fac_wage", fac_wage);
    emit(out, "NE_mt_fac_wage_p", fac_wage / fac_sum * 100.0);
    emit(out, "NE_mt_fac_div", fac_div);
    emit(out, "NE_mt_fac_div_p", fac_div / fac_sum * 100.0);
    emit(out, "NE_mt_fac_maint", fac_maint);
    emit(out, "NE_mt_fac_maint_p", fac_maint / fac_sum * 100.0);
    emit(out, "NE_mt_fac_tax", fac_tax);
    emit(out, "NE_mt_fac_tax_p", fac_tax / fac_sum * 100.0);

    // ====================================================== Page 4: Property & Infra (产权)
    emit(out, "NE_mt_prp_tot", prp_total);
    emit(out, "NE_mt_infra_fund", world.prov_infra_wealth[idx]);

    for cat in 0..NUM_PROP_CATS {
        for o in 0..NUM_OWNERS {
            emit(out, PRP_SHARES[cat][o], world.shares[idx][cat][o]);
        }
        let maint_pct = if cat_sz[cat] > EPS {
            (cat_infill_num[cat] / cat_sz[cat]).clamp(0.0, 1.0) * 100.0
        } else {
            100.0
        };
        emit(out, PRP_MAINT[cat], maint_pct);
        emit(out, PRP_DES[cat], world.last_expansion_desire[idx][cat] * 100.0);
    }

    for inf in 0..NUM_INFRA {
        let gf = if yr_m >= 1 {
            (world.infra_goods_fill_acc[idx][inf] / f64::from(yr_m)).clamp(0.0, 1.0)
        } else {
            world.last_infra_goods_fill[idx][inf]
        };
        let ff = if yr_m >= 1 {
            (world.infra_fund_fill_acc[idx][inf] / f64::from(yr_m)).clamp(0.0, 1.0)
        } else {
            world.last_infra_fund_fill[idx][inf]
        };
        emit(out, INF_SZ[inf], world.infra_size[idx][inf]);
        emit(out, INF_DEC[inf], world.infra_decay[idx][inf]);
        emit(out, INF_GF[inf], gf * 100.0);
        emit(out, INF_FF[inf], ff * 100.0);
    }

    // ====================================================== Page 5: Market (市场 · 38 商品 × 16 替代组)
    let mut stock_val_tot = 0.0;
    for gid in 0..NUM_TRADED_GOODS {
        let px = st.prices[gid];
        let sk = st.stock[gid];
        stock_val_tot += sk * px;
        emit(out, GOOD_PX[gid], px);
        emit(out, GOOD_STK[gid], sk);
    }
    emit(out, "NE_mt_mkt_val", stock_val_tot);
    emit(out, "NE_mt_mkt_food_fill", world.last_group_fills[idx][SubGroup::Food as usize] * 100.0);

    for (gi, &sg) in ALL_SUB_GROUPS.iter().enumerate() {
        let members = group_members(sg);
        let mut stk_sum = 0.0;
        let mut px_num = 0.0;
        let mut px_den = 0.0;
        let mut net_trade = 0.0;
        for &gid in members {
            let sk = st.stock[gid];
            let px = st.prices[gid];
            stk_sum += sk;
            let w = sk.max(0.5);
            px_num += px * w;
            px_den += w;
            net_trade += (st.exported[gid] - st.imported[gid]) * MONTHS;
        }
        let avg_px = if px_den > EPS { px_num / px_den } else { GOOD_SPECS[members[0]].base_price };
        emit(out, SG_STK[gi], stk_sum);
        emit(out, SG_PX[gi], avg_px);
        emit(out, SG_FILL[gi], world.last_group_fills[idx][gi] * 100.0);
        emit(out, SG_NET[gi], net_trade);

        let (u_arr, s_arr) = compute_group_member_shares(sg, g.lhma, &st.prices, &st.stock);
        let top3 = SUB_GROUP_TOP3[gi];
        let mut m_u = [0.0f64; 3];
        let mut m_s = [0.0f64; 3];
        for slot_i in 0..3 {
            if let Some(target_gid) = top3[slot_i] {
                if let Some(pos) = members.iter().position(|&m| m == target_gid) {
                    m_u[slot_i] = u_arr[pos];
                    m_s[slot_i] = s_arr[pos];
                } else {
                    m_u[slot_i] = st.prices[target_gid];
                    m_s[slot_i] = 0.0;
                }
            }
        }
        emit(out, SG_M1U[gi], m_u[0]);
        emit(out, SG_M1S[gi], m_s[0]);
        emit(out, SG_M2U[gi], m_u[1]);
        emit(out, SG_M2S[gi], m_s[1]);
        emit(out, SG_M3U[gi], m_u[2]);
        emit(out, SG_M3S[gi], m_s[2]);
    }

    // ====================================================== Page 6: Trade & Fiscal (贸财)
    let c_idx = world.prov_country_idx[idx];
    let score = calc_sector_trade_score(st);
    let hops = max_reach_hops(st.cot_level, st.coastal, world.last_date.year.max(1444));
    let food_lock = if st.food_fill_avg < 0.85 { 1.0 } else { 0.0 };
    let audit_ok = if world.max_goods_residual < 1e-8 && world.max_money_residual < 1e-8 {
        1.0
    } else {
        0.0
    };
    let powers = world.last_powers[idx];

    emit(out, "NE_mt_mer_cash", st.mer_cash);
    emit(out, "NE_mt_mer_prof", st.trade_profit * MONTHS);
    emit(out, "NE_mt_net_tax", world.last_annual_net_tax[idx]);
    emit(out, "NE_mt_trd_score", score);
    emit(out, "NE_mt_trd_cot", f64::from(st.cot_level));
    emit(out, "NE_mt_trd_hops", f64::from(hops));
    emit(out, "NE_mt_trd_val", st.trade_value * MONTHS);
    emit(out, "NE_mt_trd_comm", st.intermediary_income * MONTHS);
    emit(out, "NE_mt_trd_tar", st.tariff_collected * MONTHS);
    emit(out, "NE_mt_food_lock", food_lock);
    emit(out, "NE_mt_c_treasury", world.country_treasury[c_idx]);
    emit(out, "NE_mt_c_tax_eff", world.country_tax_effort[c_idx] * 100.0);
    emit(out, "NE_mt_pow_bu", powers.bu_pow);
    emit(out, "NE_mt_pow_no", powers.no_pow);
    emit(out, "NE_mt_pow_bg", powers.bg_pow);
    emit(out, "NE_mt_pow_cl", powers.cl_pow);
    emit(out, "NE_mt_audit_ok", audit_ok);

    let _ = (GOOD_GRAIN, GOOD_LIVESTOCK, GOOD_FISH);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::topology::Topology;
    use std::collections::HashSet;
    use tau_bridge_api::{EngineConfig, Eu4Date};

    fn mk_date(year: i32, month: u8) -> Eu4Date {
        Eu4Date {
            raw_hours: Eu4Date::EPOCH_1_1_1_HOURS + ((year - 1) * 365 + (month as i32 - 1) * 30) * 24,
            year,
            month,
            day: 1,
        }
    }

    #[test]
    fn unified_six_page_ui_emits_complete_unique_nonzero_mt_state() {
        let topo = Topology::load(None);
        let mut world = MtWorld::new(&topo);
        let cfg = EngineConfig::default();
        world.init(mk_date(1444, 11), &[]);

        let mut pf = Vec::new();
        let mut cf = Vec::new();
        world.step_month(mk_date(1444, 12), &[], &mut pf, &mut cf, &cfg);
        world.step_month(mk_date(1445, 1), &[], &mut pf, &mut cf, &cfg);

        let mut out = Vec::new();
        for pid in [684u16, 236u16] {
            world.project_province_ui(pid, &mut out);
            assert!(out.len() >= 480, "expected full 6-page projection, got {}", out.len());
            let mut seen = HashSet::with_capacity(out.len());
            for vw in &out {
                assert!(seen.insert(vw.key), "duplicate UI key emitted: {}", vw.key);
            }
            let get = |k: &str| -> f64 {
                out.iter()
                    .find(|v| v.key == k)
                    .map(|v| f64::from(v.value_fp) / 1000.0)
                    .unwrap_or_else(|| panic!("missing UI key: {k}"))
            };
            assert_eq!(get("ne_ec_ready"), 1.0);
            assert!(get("population") > 50.0);
            assert!(get("NE_mt_pop_sf") > 10.0);
            assert!(get("NE_mt_avg_lifec") > 50.0);
            assert!(get("NE_mt_ind_rev") > 10.0);
            assert!(get("NE_mt_prp_tot") > 1.0);
            assert!(get("NE_mt_mkt_val") > 10.0);
            assert!(get("NE_mt_mer_cash") > 10.0);
            assert!(get("NE_mt_sg_m1s_0") + get("NE_mt_sg_m2s_0") + get("NE_mt_sg_m3s_0") > 95.0);
            assert_eq!(get("NE_mt_audit_ok"), 1.0);
        }
    }
}
