//! MEIOU & Taxes v3.0 7-category x 7-owner property system, real-time monthly
//! cashflow & profit sharing, annual `PM * TP^4` expansion/contraction, 1% industry
//! decay, 2% share dilution, and 6 continuous infrastructure types (including
//! merged `Garrison / MilitaryPost`, strictly confined inside the economic loop).

use super::geography::{BldgMods, ProvGeo};
use super::goods::SubGroup;
use super::industry::{
    template, IndustrySlot, LAB_NM, LAB_R, LAB_UL, MAX_SLOTS, NUM_LABOR_KINDS, NUM_PROP_CATS,
    PROP_ACAD, PROP_AGR, PROP_COMM, PROP_EXT, PROP_FISH, PROP_FOR, PROP_IND,
};
use super::population::{
    amenities_size_for_cap, CLASS_BG, CLASS_CL, CLASS_NM, CLASS_NO, CLASS_RE, CLASS_SF,
    LABOR_TO_CLASS, NUM_CLASSES,
};

/// 7 property owners: 6 social classes (`0..6`) + `6 = BU` (State / Shadow Treasury).
pub const NUM_OWNERS: usize = 7;
pub const OWNER_SF: usize = CLASS_SF;
pub const OWNER_NM: usize = CLASS_NM;
pub const OWNER_RE: usize = CLASS_RE;
pub const OWNER_BG: usize = CLASS_BG;
pub const OWNER_NO: usize = CLASS_NO;
pub const OWNER_CL: usize = CLASS_CL;
pub const OWNER_BU: usize = 6;

/// 6 continuous MT infrastructure categories (`Garrison` = merged economic `MilitaryPost`).
pub const NUM_INFRA: usize = 6;
pub const INFRA_PATHING: usize = 0;
pub const INFRA_HARBOUR: usize = 1;
pub const INFRA_AMENITIES: usize = 2;
pub const INFRA_IRRIGATION: usize = 3;
pub const INFRA_CAPITOL: usize = 4;
pub const INFRA_GARRISON: usize = 5;

/// MT verified infrastructure decay balance factor (`decay_balance_factor = 3.0`, Report 02 §7.4).
pub const DECAY_BALANCE_FACTOR: f64 = 3.0;
/// MT annual ownership share dilution (`* 0.98`, Report 02 §7.3).
pub const SHARE_DILUTION_ANNUAL: f64 = 0.98;
/// MT natural industry decay threshold (`size >= 5.0`) and rate (`1%`).
pub const INDUSTRY_DECAY_MIN_SIZE: f64 = 5.0;
pub const INDUSTRY_DECAY_RATE: f64 = 0.01;

const EPS: f64 = 1e-12;

/// Initialize opening 1444 ownership shares (`[prop_cat][owner]`, each row sums to `100.0`).
pub fn init_property_shares(
    geo: &ProvGeo,
    pop: &[f64; NUM_CLASSES],
    bldg: &BldgMods,
) -> [[f64; NUM_OWNERS]; NUM_PROP_CATS] {
    let mut shares = [[0.0f64; NUM_OWNERS]; NUM_PROP_CATS];
    let nm_dom = pop[CLASS_NM] > pop[CLASS_SF];

    // 0: Agriculture
    shares[PROP_AGR as usize] = if nm_dom || geo.is_nomad_gov {
        [10.0, 50.0, 0.0, 0.0, 25.0, 5.0, 10.0]
    } else {
        [35.0, 0.0, 0.0, 5.0, 35.0, 15.0, 10.0]
    };
    // 1: Forestry
    shares[PROP_FOR as usize] = if nm_dom {
        [10.0, 40.0, 0.0, 0.0, 30.0, 5.0, 15.0]
    } else {
        [30.0, 0.0, 0.0, 5.0, 40.0, 10.0, 15.0]
    };
    // 2: Extraction
    shares[PROP_EXT as usize] = [15.0, 0.0, 5.0, 15.0, 30.0, 5.0, 30.0];
    // 3: Fishery
    shares[PROP_FISH as usize] = [50.0, 0.0, 15.0, 15.0, 10.0, 5.0, 5.0];
    // 4: Industrial
    shares[PROP_IND as usize] = [5.0, 0.0, 45.0, 35.0, 5.0, 0.0, 10.0];
    // 5: Commercial
    shares[PROP_COMM as usize] = [0.0, 0.0, 10.0, 68.0, 10.0, 2.0, 10.0];
    // 6: Academic
    shares[PROP_ACAD as usize] = [0.0, 0.0, 15.0, 10.0, 10.0, 55.0, 10.0];

    // Overlay Canglong estate holdings (`NE_manor`, `NE_shop`, `NE_estate_temple`)
    if bldg.has_manor {
        shares[PROP_AGR as usize][OWNER_NO] += 15.0;
    }
    if bldg.has_shop {
        shares[PROP_COMM as usize][OWNER_BG] += 15.0;
    }
    if bldg.has_estate_temple {
        shares[PROP_ACAD as usize][OWNER_CL] += 15.0;
    }

    for row in &mut shares {
        normalize_shares(row);
    }
    shares
}

/// Normalize an ownership share row to sum to `100.0` (safe against all-zero rows).
#[inline]
pub fn normalize_shares(row: &mut [f64; NUM_OWNERS]) {
    let mut s = 0.0;
    for v in row.iter_mut() {
        if !v.is_finite() || *v < 0.0 {
            *v = 0.0;
        }
        s += *v;
    }
    if s <= EPS {
        row[OWNER_BU] = 100.0;
        return;
    }
    let inv = 100.0 / s;
    for v in row.iter_mut() {
        *v *= inv;
    }
}

/// Initialize continuous MT infrastructure sizes (`[Pathing, Harbourage, Amenities,
/// Irrigation, Capitol, Garrison]`) so opening 1444 cities have adequate Amenities
/// headroom (`>= 1.25x RE`) and Garrison equals `mil_post_size_0`.
pub fn init_infra_sizes(
    geo: &ProvGeo,
    pop: &[f64; NUM_CLASSES],
    mil_post_size_0: f64,
) -> [f64; NUM_INFRA] {
    let pathing = ((geo.bt0 + geo.bp0) * 0.55 + f64::from(geo.cot_level) * 4.0).max(1.0);
    let harbour = if geo.coastal {
        (2.0 + f64::from(geo.cot_level) * 7.0 + geo.bp0 * 0.45).max(1.0)
    } else if geo.river_factor >= 0.35 {
        (1.0 + f64::from(geo.cot_level) * 3.0 + geo.bp0 * 0.20).max(0.5)
    } else {
        0.0
    };
    // Ensure opening city Amenities cap is at least 1.30x 1444 RE population (Spec §7.1 #1).
    let amenities = amenities_size_for_cap((pop[CLASS_RE] * 1.30).max(3.5));
    let irrigation = if geo.land_fertility >= 0.90 || geo.river_factor >= 0.30 {
        (geo.bt0 * 0.70).max(1.0)
    } else {
        (geo.bt0 * 0.25).max(0.25)
    };
    let capitol = (geo.bt0 * 0.25 + f64::from(geo.cot_level) * 2.5).max(0.5);
    let garrison = mil_post_size_0.max(0.5);
    [pathing, harbour, amenities, irrigation, capitol, garrison]
}

/// Monthly goods demand `(SubGroup, qty)` for maintaining property category `prop_cat`
/// of total size `cat_size` (or rolling `comm_income_avg` for `PROP_COMM`).
/// Writes up to 4 entries into `out` and returns the count (zero heap allocations).
pub fn property_maint_month_demands(
    prop_cat: u8,
    cat_size: f64,
    comm_income_avg: f64,
    coastal: bool,
    out: &mut [(SubGroup, f64); 4],
) -> usize {
    if prop_cat == PROP_COMM {
        let base = (0.02 * comm_income_avg.max(0.0)) / 12.0;
        if base <= EPS {
            return 0;
        }
        if coastal {
            out[0] = (SubGroup::Industrial, base / 30.0);
            out[1] = (SubGroup::Naval, base / 36.0);
            return 2;
        }
        out[0] = (SubGroup::Industrial, base / 18.0);
        return 1;
    }

    let s = cat_size.max(0.0);
    if s <= EPS {
        return 0;
    }
    let m = s / 12.0;
    match prop_cat {
        PROP_AGR => {
            let b = m * 0.010;
            out[0] = (SubGroup::Food, b * 0.025);
            out[1] = (SubGroup::Metal, b * 0.040);
            out[2] = (SubGroup::Timber, b * 0.120);
            3
        }
        PROP_FOR => {
            let b = m * 0.010;
            out[0] = (SubGroup::Food, b * 0.025);
            out[1] = (SubGroup::Metal, b * 0.100);
            out[2] = (SubGroup::Timber, b * 0.025);
            3
        }
        PROP_EXT => {
            let b = m * 0.010;
            out[0] = (SubGroup::Food, b * 0.025);
            out[1] = (SubGroup::Metal, b * 0.090);
            out[2] = (SubGroup::Timber, b * 0.100);
            out[3] = (SubGroup::Industrial, b * 0.040);
            4
        }
        PROP_FISH => {
            let b = m * 0.010;
            out[0] = (SubGroup::Food, b * 0.025);
            out[1] = (SubGroup::Metal, b * 0.050);
            out[2] = (SubGroup::Timber, b * 0.100);
            3
        }
        PROP_IND => {
            let b = m * 0.010;
            out[0] = (SubGroup::Food, b * 0.012);
            out[1] = (SubGroup::Metal, b * 0.020);
            out[2] = (SubGroup::Timber, b * 0.017);
            out[3] = (SubGroup::Industrial, b * 0.150);
            4
        }
        PROP_ACAD => {
            let b = m * 0.020;
            out[0] = (SubGroup::Food, b * 0.012);
            out[1] = (SubGroup::Metal, b * 0.012);
            out[2] = (SubGroup::Timber, b * 0.012);
            out[3] = (SubGroup::Industrial, b * 0.200);
            4
        }
        _ => 0,
    }
}

/// Monthly goods demand `(SubGroup, qty)` for maintaining one infrastructure category
/// (`Pathing, Harbourage, Amenities, Irrigation, Capitol, Garrison`).
/// `Garrison` (= merged economic `MilitaryPost`) consumes `[Food]`, `[Armaments]`,
/// and `[Industrial]` (Report 02 §7.4 + Spec §6.3).
pub fn infra_maint_month_demands(
    infra_idx: usize,
    size: f64,
    out: &mut [(SubGroup, f64); 4],
) -> usize {
    let s = size.max(0.0);
    if s <= EPS {
        return 0;
    }
    let m = s / 12.0;
    match infra_idx {
        INFRA_PATHING => {
            out[0] = (SubGroup::Metal, m * 0.013);
            out[1] = (SubGroup::Timber, m * 0.013);
            out[2] = (SubGroup::Industrial, m * 0.006);
            3
        }
        INFRA_HARBOUR => {
            out[0] = (SubGroup::Naval, m * 0.025);
            out[1] = (SubGroup::Industrial, m * 0.025);
            2
        }
        INFRA_AMENITIES => {
            out[0] = (SubGroup::Industrial, m * 0.035);
            out[1] = (SubGroup::Knowledge, m * 0.025);
            2
        }
        INFRA_IRRIGATION => {
            out[0] = (SubGroup::Metal, m * 0.008);
            out[1] = (SubGroup::Timber, m * 0.015);
            2
        }
        INFRA_CAPITOL => {
            out[0] = (SubGroup::Industrial, m * 0.050);
            out[1] = (SubGroup::Knowledge, m * 0.100);
            2
        }
        INFRA_GARRISON => {
            // Economic Garrison / MilitaryPost: food + armaments + industrial goods
            out[0] = (SubGroup::Food, m * 0.040);
            out[1] = (SubGroup::Armaments, m * 0.015);
            out[2] = (SubGroup::Industrial, m * 0.015);
            3
        }
        _ => 0,
    }
}

/// Annual labor demand `(labor_kind, labor_units)` for infrastructure maintenance.
#[inline]
pub fn infra_annual_labor_demand(infra_idx: usize, size: f64) -> Option<(u8, f64)> {
    let s = size.max(0.0);
    if s <= EPS {
        return None;
    }
    match infra_idx {
        INFRA_PATHING => Some((LAB_R, s * 0.008)),
        INFRA_IRRIGATION => Some((LAB_R, s * 0.010)),
        INFRA_CAPITOL => Some((LAB_UL, s * 0.100)),
        INFRA_GARRISON => Some((LAB_R, s * 0.045)),
        _ => None,
    }
}

/// Summary of one province's exact double-entry monthly cashflow settlement (`M8`).
#[derive(Debug, Clone, Copy, Default)]
pub struct MonthCashflowSummary {
    pub total_wages_paid: f64,
    pub total_worker_bonus: f64,
    pub total_owner_dividends: f64,
    pub total_owner_losses_covered: f64,
    pub class_income: [f64; NUM_CLASSES],
    pub state_net_property: f64,
}

/// Exact double-entry monthly cashflow clearing (`M8`, Spec §7.2):
///
/// For each active slot:
/// - `net_cash = slot_cash_in[s]` (cash already transferred into the slot clearing
///   register from DirectBuy + merchant 99% purchase + gold minting + commerce profits
///   minus cash already paid out for inputs & maintenance in Batch 2).
/// - Pays monthly wages (`employed_labor / 12 * wage`) to the slot's worker class.
/// - If `net_cash >= wage_due`:
///   - Pays MT worker profit share first (`10%–15%` rural sliding with noble land share,
///     `10%` commercial, `20%` urban industrial/academic);
///   - Distributes remaining profit across all 7 owners (`wealth[0..6]` + `state_treasury`)
///     by normalized `shares[prop_cat]`.
/// - If `net_cash < wage_due`:
///   - Covers the shortfall from the 7 owners proportionally to their shares (capped at
///     25% of each owner's available cash so no balance ever goes negative);
///   - Any remaining uncovered gap trims the wage paid so **every single ducat balances
///     identically (`sum(wealth deltas) + state_treasury_delta == sum(slot_cash_in)`)**.
#[allow(clippy::too_many_arguments)]
pub fn distribute_month_cashflow(
    slots: &mut [IndustrySlot; MAX_SLOTS],
    num_slots: u8,
    slot_cash_in: &[f64; MAX_SLOTS],
    slot_gross_rev: &[f64; MAX_SLOTS],
    slot_non_wage_spend: &[f64; MAX_SLOTS],
    slot_labor_employed: &[f64; MAX_SLOTS],
    wages: &[f64; NUM_LABOR_KINDS],
    shares: &[[f64; NUM_OWNERS]; NUM_PROP_CATS],
    class_wealth: &mut [f64; NUM_CLASSES],
    state_treasury: &mut f64,
) -> MonthCashflowSummary {
    let mut sum = MonthCashflowSummary::default();
    let n = (num_slots as usize).min(MAX_SLOTS);

    // Noble share of rural resource categories (drives MT 10%..15% rural worker bonus slide).
    let no_res_share = ((shares[PROP_AGR as usize][OWNER_NO]
        + shares[PROP_FOR as usize][OWNER_NO]
        + shares[PROP_EXT as usize][OWNER_NO]
        + shares[PROP_FISH as usize][OWNER_NO])
        / 400.0)
        .clamp(0.0, 1.0);

    for s in 0..n {
        let slot = &mut slots[s];
        let tpl = template(slot.kind);
        let lk = tpl.labor_kind as usize;
        let worker_class = LABOR_TO_CLASS[lk];
        let prop_cat = (slot.prop_cat as usize).min(NUM_PROP_CATS - 1);

        let net_cash = slot_cash_in[s];
        let wage_due = (slot_labor_employed[s].max(0.0) / 12.0) * wages[lk].max(0.0);

        let mut share_sum = 0.0;
        for &sh in &shares[prop_cat] {
            share_sum += sh.max(0.0);
        }

        let wage_paid;
        if net_cash >= wage_due {
            wage_paid = wage_due;
            class_wealth[worker_class] += wage_paid;
            sum.total_wages_paid += wage_paid;
            sum.class_income[worker_class] += wage_paid;

            let profit = net_cash - wage_paid;
            if profit > EPS {
                let worker_share_rate = if tpl.labor_kind == LAB_R || tpl.labor_kind == LAB_NM {
                    0.15 * (1.0 - no_res_share) + 0.10 * no_res_share
                } else if slot.prop_cat == PROP_COMM {
                    0.10
                } else {
                    0.20
                };
                let worker_bonus = profit * worker_share_rate;
                class_wealth[worker_class] += worker_bonus;
                sum.total_worker_bonus += worker_bonus;
                sum.class_income[worker_class] += worker_bonus;

                let owner_pool = profit - worker_bonus;
                if share_sum > EPS {
                    let inv = 1.0 / share_sum;
                    for o in 0..NUM_CLASSES {
                        let div = owner_pool * (shares[prop_cat][o].max(0.0) * inv);
                        class_wealth[o] += div;
                        sum.class_income[o] += div;
                    }
                    let bu_div = owner_pool * (shares[prop_cat][OWNER_BU].max(0.0) * inv);
                    *state_treasury += bu_div;
                    sum.state_net_property += bu_div;
                } else {
                    *state_treasury += owner_pool;
                    sum.state_net_property += owner_pool;
                }
                sum.total_owner_dividends += owner_pool;
            }
        } else {
            // Shortfall: net_cash < wage_due. Owners contribute up to 25% of cash to cover loss.
            let shortfall = wage_due - net_cash;
            let mut covered = 0.0;
            if share_sum > EPS && shortfall > EPS {
                let inv = 1.0 / share_sum;
                for o in 0..NUM_CLASSES {
                    let target = shortfall * (shares[prop_cat][o].max(0.0) * inv);
                    let avail = (class_wealth[o].max(0.0)) * 0.25;
                    let pay = target.min(avail);
                    class_wealth[o] -= pay;
                    covered += pay;
                }
                let bu_target = shortfall * (shares[prop_cat][OWNER_BU].max(0.0) * inv);
                let bu_avail = (*state_treasury).max(0.0) * 0.25;
                let bu_pay = bu_target.min(bu_avail);
                *state_treasury -= bu_pay;
                sum.state_net_property -= bu_pay;
                covered += bu_pay;
            }
            sum.total_owner_losses_covered += covered;

            // Total cash available for worker wage after owner loss coverage:
            // Note: if net_cash < 0 and owners couldn't cover even `-net_cash`, keep balance exact
            // by charging residual deficit to state_treasury only if needed, otherwise pay positive cash.
            let cash_after_cover = net_cash + covered;
            if cash_after_cover >= 0.0 {
                wage_paid = cash_after_cover;
                class_wealth[worker_class] += wage_paid;
                sum.total_wages_paid += wage_paid;
                sum.class_income[worker_class] += wage_paid;
            } else {
                // Rare extreme loss exceeding 25% owner cap: settle residual against BU shadow treasury
                // so double-entry ledger remains exact to < 1e-12.
                wage_paid = 0.0;
                *state_treasury += cash_after_cover;
                sum.state_net_property += cash_after_cover;
            }
        }

        slot.month_income = slot_gross_rev[s];
        slot.month_spend = slot_non_wage_spend[s] + wage_paid;
        slot.year_income += slot.month_income;
        slot.year_spend += slot.month_spend;
    }

    sum
}

/// Annual MT property expansion/contraction (`PM * TP^4`), 1% natural industry decay
/// (for `size >= 5.0`), ownership share update from maintenance/state investment, and
/// 2% annual share dilution (`* 0.98`), plus 6-infra decay (`decay_balance_factor = 3.0`)
/// and local `infra_wealth` funding settlement (`Y2`, Spec §7.2).
///
/// Returns `[up_minus_down_per_prop_cat]` for `Do_Invest` expansion-desire scoring.
#[allow(clippy::too_many_arguments)]
pub fn step_annual_property_and_infra(
    slots: &mut [IndustrySlot; MAX_SLOTS],
    num_slots: u8,
    resource_caps: &[f64; 4],
    shares: &mut [[f64; NUM_OWNERS]; NUM_PROP_CATS],
    owner_maint_paid: &[[f64; NUM_OWNERS]; NUM_PROP_CATS],
    bu_invested_cat: &[f64; NUM_PROP_CATS],
    infra_size: &mut [f64; NUM_INFRA],
    infra_decay: &mut [f64; NUM_INFRA],
    infra_goods_fill_avg: &[f64; NUM_INFRA],
    infra_funding_fill: &[f64; NUM_INFRA],
    garrison_funding_ratio: f64,
) -> [f64; NUM_PROP_CATS] {
    let n = (num_slots as usize).min(MAX_SLOTS);
    let mut cat_net_growth = [0.0f64; NUM_PROP_CATS];
    let mut cat_total_size = [0.0f64; NUM_PROP_CATS];

    // 1. Per-slot PM * TP^4 expansion/contraction + 1% natural decay (`size >= 5`)
    for slot in &mut slots[..n] {
        let size = slot.size.max(0.0);
        if size <= EPS {
            slot.year_income = 0.0;
            slot.year_spend = 0.0;
            continue;
        }
        let inc = slot.year_income.max(0.0);
        let spd = slot.year_spend.max(0.0);
        let tp = (slot.size_cur / size).clamp(0.0, 1.0);

        let pm = if inc > EPS {
            (inc - spd) / inc
        } else if spd > EPS {
            -1.0
        } else {
            0.0
        };
        let pm_eff = if pm > 0.0 { pm * tp.powi(4) } else { pm };

        let raw_rate = if pm_eff >= 0.04 {
            (((33.0 / size.max(1.0)) * pm_eff + 0.20 * pm_eff) * 0.15).clamp(0.0, 1.00)
        } else if inc < spd {
            (((33.0 / size.max(1.0)) * pm_eff + 0.20 * pm_eff) * 0.15 * 0.5).clamp(-0.25, 0.0)
        } else {
            0.0
        };

        let decay = if size >= INDUSTRY_DECAY_MIN_SIZE {
            size * INDUSTRY_DECAY_RATE
        } else {
            0.0
        };
        let delta = size * raw_rate;
        let new_size = (size - decay + delta).max(0.05);
        slot.size = new_size;
        let cat = (slot.prop_cat as usize).min(NUM_PROP_CATS - 1);
        cat_net_growth[cat] += delta;
        cat_total_size[cat] += new_size;

        slot.year_income = 0.0;
        slot.year_spend = 0.0;
    }

    // Enforce natural resource category caps (`Agr, For, Ext, Fish`) proportionally across slots
    for cat in 0..4 {
        let cap = resource_caps[cat].max(0.25);
        if cat_total_size[cat] > cap && cat_total_size[cat] > EPS {
            let scale = cap / cat_total_size[cat];
            for slot in &mut slots[..n] {
                if slot.prop_cat as usize == cat {
                    slot.size *= scale;
                }
            }
        }
    }

    // 2. Ownership maintenance accretion + 2% annual share dilution (`* 0.98`)
    for cat in 0..NUM_PROP_CATS {
        for o in 0..NUM_OWNERS {
            let extra = if o == OWNER_BU {
                bu_invested_cat[cat].max(0.0)
            } else {
                0.0
            };
            shares[cat][o] = (shares[cat][o] + 0.10 * (owner_maint_paid[cat][o].max(0.0) + extra))
                * SHARE_DILUTION_ANNUAL;
        }
        normalize_shares(&mut shares[cat]);
    }

    // 3. 6-Infrastructure decay (`decay_balance_factor = 3.0`, MT Report 02 §7.4)
    // Combined fill * funding < 75% causes decay to accumulate; >= 1.0 shrinks size smoothly.
    for i in 0..NUM_INFRA {
        if infra_size[i] <= EPS {
            infra_decay[i] = 0.0;
            continue;
        }
        let goods_sum_400 = (infra_goods_fill_avg[i].clamp(0.0, 1.0)) * 400.0;
        let fund_100 = (infra_funding_fill[i].clamp(0.0, 1.0)) * 100.0;
        let d = (0.95 * infra_decay[i] + 0.10
            - (goods_sum_400 * fund_100) / (DECAY_BALANCE_FACTOR * 100_000.0))
            .max(0.0);
        if d >= 1.0 {
            infra_size[i] = (infra_size[i] - 1.0).max(if i == INFRA_GARRISON { 0.5 } else { 0.0 });
            infra_decay[i] = d - 1.0;
        } else {
            infra_decay[i] = d;
        }
    }

    // Garrison (= merged MilitaryPost) also responds smoothly to shadow-treasury fiscal capacity
    let gf = garrison_funding_ratio.clamp(0.0, 1.5);
    if gf > 1.05 {
        infra_size[INFRA_GARRISON] *= 1.0 + 0.03 * (gf - 1.0).min(0.5);
    } else if gf < 0.70 {
        infra_size[INFRA_GARRISON] = (infra_size[INFRA_GARRISON] * (1.0 - 0.05 * (0.70 - gf))).max(0.5);
    }

    cat_net_growth
}

/// Compute taxable property asset valuations (`WealthResources`, `WealthBuilding`)
/// per class matching MT `SYS-CensusNew.txt` (Report 02 §7.1).
pub fn calc_class_property_valuations(
    shares: &[[f64; NUM_OWNERS]; NUM_PROP_CATS],
    cat_annual_income: &[f64; NUM_PROP_CATS],
) -> ([f64; NUM_CLASSES], [f64; NUM_CLASSES]) {
    let mut wealth_res = [0.0f64; NUM_CLASSES];
    let mut wealth_bldg = [0.0f64; NUM_CLASSES];

    for cat in 0..4 {
        let inc = cat_annual_income[cat].max(0.0);
        for c in 0..NUM_CLASSES {
            wealth_res[c] += inc * (shares[cat][c] * 0.01);
        }
    }
    for cat in 4..NUM_PROP_CATS {
        let inc = cat_annual_income[cat].max(0.0);
        for c in 0..NUM_CLASSES {
            wealth_bldg[c] += inc * (shares[cat][c] * 0.01);
        }
    }
    (wealth_res, wealth_bldg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mt_econ::industry::IND_CROP;

    #[test]
    fn property_dilution_2pct_and_pm_tp4_expansion_match_mt_formulas() {
        let mut slots = [IndustrySlot::default(); MAX_SLOTS];
        // Slot 0: profitable with TP = 1.0 -> expands
        slots[0] = IndustrySlot {
            kind: IND_CROP,
            prop_cat: PROP_AGR,
            size: 10.0,
            size_cur: 10.0,
            soph: 100.0,
            skill_cap: 100.0,
            month_income: 0.0,
            month_spend: 0.0,
            year_income: 100.0,
            year_spend: 60.0, // PM = 0.40, TP = 1.0 => PM_eff = 0.40
        };
        // Slot 1: same PM = 0.40 but TP = 0.5 => PM_eff = 0.40 * 0.0625 = 0.025 < 0.04 => NO expansion!
        slots[1] = IndustrySlot {
            kind: IND_CROP,
            prop_cat: PROP_AGR,
            size: 10.0,
            size_cur: 5.0,
            soph: 100.0,
            skill_cap: 100.0,
            month_income: 0.0,
            month_spend: 0.0,
            year_income: 100.0,
            year_spend: 60.0,
        };

        let mut shares = [[0.0; NUM_OWNERS]; NUM_PROP_CATS];
        shares[PROP_AGR as usize] = [50.0, 0.0, 0.0, 0.0, 50.0, 0.0, 0.0];
        for c in 1..NUM_PROP_CATS {
            shares[c][OWNER_BU] = 100.0;
        }
        // Only SF pays maintenance; NO pays 0 -> SF share rises while NO share dilutes!
        let mut paid = [[0.0; NUM_OWNERS]; NUM_PROP_CATS];
        paid[PROP_AGR as usize][OWNER_SF] = 20.0;

        let mut infra_size = [10.0; NUM_INFRA];
        let mut infra_decay = [0.0; NUM_INFRA];
        let _ = step_annual_property_and_infra(
            &mut slots,
            2,
            &[1000.0; 4],
            &mut shares,
            &paid,
            &[0.0; NUM_PROP_CATS],
            &mut infra_size,
            &mut infra_decay,
            &[1.0; NUM_INFRA],
            &[1.0; NUM_INFRA],
            1.0,
        );

        // Slot 0 expanded: expected rate = ((33/10)*0.4 + 0.2*0.4)*0.15 = 0.21 -> 10 - 0.1 + 2.1 = 12.0
        assert!((slots[0].size - 12.0).abs() < 1e-9, "got {}", slots[0].size);
        // Slot 1 had PM_eff = 0.025 < 0.04, so only 1% natural decay: 10.0 - 0.1 = 9.9
        assert!((slots[1].size - 9.9).abs() < 1e-9, "got {}", slots[1].size);
        // SF gained share, NO diluted
        assert!(shares[PROP_AGR as usize][OWNER_SF] > 50.0);
        assert!(shares[PROP_AGR as usize][OWNER_NO] < 50.0);
        let row_sum: f64 = shares[PROP_AGR as usize].iter().sum();
        assert!((row_sum - 100.0).abs() < 1e-12);
    }

    #[test]
    fn garrison_consumes_food_and_armaments_and_decays_below_75pct_fill() {
        let mut req = [(SubGroup::Food, 0.0); 4];
        let n = infra_maint_month_demands(INFRA_GARRISON, 24.0, &mut req);
        assert_eq!(n, 3);
        assert_eq!(req[0].0, SubGroup::Food);
        assert_eq!(req[1].0, SubGroup::Armaments);
        assert_eq!(req[2].0, SubGroup::Industrial);
        assert!(req[0].1 > 0.0 && req[1].1 > 0.0 && req[2].1 > 0.0);

        // At 75% combined fill * funding (1.0 * 0.75), decay stays strictly 0
        let mut slots = [IndustrySlot::default(); MAX_SLOTS];
        let mut shares = [[0.0; NUM_OWNERS]; NUM_PROP_CATS];
        for r in &mut shares {
            r[OWNER_BU] = 100.0;
        }
        let mut infra_size = [10.0; NUM_INFRA];
        let mut infra_decay = [0.0; NUM_INFRA];
        step_annual_property_and_infra(
            &mut slots,
            0,
            &[100.0; 4],
            &mut shares,
            &[[0.0; NUM_OWNERS]; NUM_PROP_CATS],
            &[0.0; NUM_PROP_CATS],
            &mut infra_size,
            &mut infra_decay,
            &[1.0; NUM_INFRA],
            &[0.75; NUM_INFRA],
            1.0,
        );
        assert!(infra_decay[INFRA_GARRISON] < 1e-12);

        // At 40% funding fill (0.8 * 0.4 = 32% < 75%), decay accumulates and crosses 1.0 by year ~41
        for _ in 0..45 {
            step_annual_property_and_infra(
                &mut slots,
                0,
                &[100.0; 4],
                &mut shares,
                &[[0.0; NUM_OWNERS]; NUM_PROP_CATS],
                &[0.0; NUM_PROP_CATS],
                &mut infra_size,
                &mut infra_decay,
                &[0.8; NUM_INFRA],
                &[0.40; NUM_INFRA],
                1.0,
            );
        }
        assert!(infra_size[INFRA_GARRISON] < 10.0);
    }

    #[test]
    fn monthly_cashflow_conserves_every_ducat_in_profit_and_loss() {
        let mut slots = [IndustrySlot::default(); MAX_SLOTS];
        slots[0] = IndustrySlot {
            kind: IND_CROP,
            prop_cat: PROP_AGR,
            size: 10.0,
            size_cur: 10.0,
            soph: 100.0,
            skill_cap: 100.0,
            ..IndustrySlot::default()
        };
        let mut shares = [[0.0; NUM_OWNERS]; NUM_PROP_CATS];
        shares[PROP_AGR as usize] = [40.0, 0.0, 0.0, 10.0, 30.0, 10.0, 10.0];

        // Profitable month
        let mut wealth = [100.0; NUM_CLASSES];
        let mut treasury = 100.0;
        let before = wealth.iter().sum::<f64>() + treasury;
        let mut cash_in = [0.0; MAX_SLOTS];
        let mut gross = [0.0; MAX_SLOTS];
        let mut non_wage = [0.0; MAX_SLOTS];
        let mut lab = [0.0; MAX_SLOTS];
        cash_in[0] = 50.0;
        gross[0] = 60.0;
        non_wage[0] = 10.0;
        lab[0] = 12.0; // 1.0/mo * wage 5.0 = 5.0 wages
        let wages = [5.0; NUM_LABOR_KINDS];
        let s = distribute_month_cashflow(
            &mut slots,
            1,
            &cash_in,
            &gross,
            &non_wage,
            &lab,
            &wages,
            &shares,
            &mut wealth,
            &mut treasury,
        );
        let after = wealth.iter().sum::<f64>() + treasury;
        assert!((after - before - 50.0).abs() < 1e-12);
        assert!(s.total_worker_bonus > 0.0 && s.total_owner_dividends > 0.0);

        // Loss month
        let before2 = wealth.iter().sum::<f64>() + treasury;
        cash_in[0] = -2.0;
        let _ = distribute_month_cashflow(
            &mut slots,
            1,
            &cash_in,
            &gross,
            &non_wage,
            &lab,
            &wages,
            &shares,
            &mut wealth,
            &mut treasury,
        );
        let after2 = wealth.iter().sum::<f64>() + treasury;
        assert!((after2 - before2 - (-2.0)).abs() < 1e-12);
    }
}
