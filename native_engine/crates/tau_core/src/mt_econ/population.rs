//! MEIOU & Taxes v3.0 six-class (+ scholars `LT`) labor market, asymmetric wages,
//! annual demographics (birth/death with 0.85 neutral point and Amenities crowding),
//! inverse-wage migration (`Growth_DoMove`), and 3-line class promotion/demotion.
//!
//! All hot-path routines use fixed-size arrays or caller-provided scratch slices
//! so steady-state simulation performs zero heap allocations.

use super::industry::{
    template, IndustrySlot, BASE_LABOR_PARTICIPATION, BASE_LABOR_VAL, LAB_BG, LAB_CL, LAB_LT,
    LAB_NM, LAB_NO, LAB_R, LAB_UL, MAX_SLOTS, NUM_LABOR_KINDS,
};

pub const NUM_CLASSES: usize = 6;

pub const CLASS_SF: usize = 0; // Peasant / Rural Farmers
pub const CLASS_NM: usize = 1; // Nomads / Tribesmen
pub const CLASS_RE: usize = 2; // Urban Residents / Artisans
pub const CLASS_BG: usize = 3; // Burghers / Merchants
pub const CLASS_NO: usize = 4; // Nobles
pub const CLASS_CL: usize = 5; // Clergy

/// MT base wage per labor kind `[R, NM, UL, BG, NO, CL, LT]` (Report 02 §4.1).
pub const CLASS_BASE_WAGE: [f64; NUM_LABOR_KINDS] = [4.0, 4.0, 6.0, 10.0, 12.0, 8.0, 10.0];
/// MT hard wage cap per labor kind `[R, NM, UL, BG, NO, CL, LT]`.
pub const CLASS_WAGE_MAX: [f64; NUM_LABOR_KINDS] = [20.0, 25.0, 30.0, 50.0, 60.0, 40.0, 50.0];
/// MT wage demand-ratio cap (`WageMaxMulti = 5`).
pub const WAGE_MAX_MULT: f64 = 5.0;

/// MT base annual birth rates (%) for `[SF, NM, RE, BG, NO, CL]`.
pub const BIRTH_BASE: [f64; NUM_CLASSES] = [1.00, 1.00, 0.80, 0.80, 0.80, 0.80];
/// MT base annual death rates (%) for `[SF, NM, RE, BG, NO, CL]`
/// (elite baseline death aligned at `1.08%` since MT NO/CL promotion is inactive).
pub const DEATH_BASE: [f64; NUM_CLASSES] = [1.05, 1.25, 1.25, 1.08, 1.08, 1.08];

/// MT verified neutral LifeC fulfillment point (`Growth_PointNeutralFill = 0.85`).
pub const NEUTRAL_FILL_LIFEC: f64 = 0.85;
/// MT verified maximum LifeC fulfillment cap (`Growth_PointMaxFulfill = 2.33`).
pub const MAX_FILL_LIFEC: f64 = 2.33;

/// MT annual consumption propensity `mu_c` for `[SF, NM, RE, BG, NO, CL]`.
pub const CLASS_PROPENSITY_ANNUAL: [f64; NUM_CLASSES] = [0.185, 0.175, 0.155, 0.075, 0.085, 0.085];

/// Map each labor kind (`0..7`) back to its owning social class (`0..6`).
/// Derived scholars (`LT = 0.01 * RE`) earn income into `CLASS_RE`.
pub const LABOR_TO_CLASS: [usize; NUM_LABOR_KINDS] = [
    CLASS_SF, CLASS_NM, CLASS_RE, CLASS_BG, CLASS_NO, CLASS_CL, CLASS_RE,
];

const EPS: f64 = 1e-12;

/// Compute effective annual labor supply `WK[7]` for `[R, NM, UL, BG, NO, CL, LT]`
/// from six-class populations (in thousands) plus optional `slaves_credit`
/// (each slave unit offsets 1 unit of rural labor demand in non-European/colonial provinces).
#[inline]
pub fn calc_labor_supply(pop: &[f64; NUM_CLASSES], slaves_credit: f64) -> [f64; NUM_LABOR_KINDS] {
    let sf = pop[CLASS_SF].max(0.0);
    let nm = pop[CLASS_NM].max(0.0);
    let re = pop[CLASS_RE].max(0.0);
    let bg = pop[CLASS_BG].max(0.0);
    let no = pop[CLASS_NO].max(0.0);
    let cl = pop[CLASS_CL].max(0.0);
    let lt = 0.01 * re;

    [
        sf * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_R as usize] + slaves_credit.max(0.0),
        nm * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_NM as usize],
        re * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_UL as usize],
        bg * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_BG as usize],
        no * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_NO as usize],
        cl * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_CL as usize],
        lt * BASE_LABOR_VAL[LAB_LT as usize],
    ]
}

/// Output of one province's annual labor-market & wage clearing pass.
#[derive(Debug, Clone, Copy)]
pub struct WageClearResult {
    /// Cleared annual wage rate per labor unit `[R, NM, UL, BG, NO, CL, LT]`.
    pub wages: [f64; NUM_LABOR_KINDS],
    /// Uniform employment fill ratio in `[0.0, 1.0]` per labor kind.
    pub prod_fill: [f64; NUM_LABOR_KINDS],
    /// Theoretical annual wage bill before wage-fund capping.
    pub labor_cost: [f64; NUM_LABOR_KINDS],
    /// Wage-fund coverage ratio in `[0.0, 1.0]` per labor kind.
    pub labor_fund_per: [f64; NUM_LABOR_KINDS],
}

impl Default for WageClearResult {
    fn default() -> Self {
        Self {
            wages: [1.0; NUM_LABOR_KINDS],
            prod_fill: [1.0; NUM_LABOR_KINDS],
            labor_cost: [0.0; NUM_LABOR_KINDS],
            labor_fund_per: [1.0; NUM_LABOR_KINDS],
        }
    }
}

/// MT asymmetric wage pricing (`1 + BaseWage * r_eff`, quadratic `r^2` drop on labor
/// surplus, capped at `5x` / `CLASS_WAGE_MAX`), employer wage-fund cap, and uniform
/// `Prod_Fill` clearing.
pub fn clear_wages_and_employment(
    wk: &[f64; NUM_LABOR_KINDS],
    labor_demand: &[f64; NUM_LABOR_KINDS],
    employer_wage_cap: f64,
) -> WageClearResult {
    let mut res = WageClearResult::default();
    let mut phys_fill = [1.0f64; NUM_LABOR_KINDS];
    let mut total_desired_cost = 0.0;

    for t in 0..NUM_LABOR_KINDS {
        let supply = wk[t].max(0.0);
        let demand = labor_demand[t].max(0.0);
        if demand <= EPS {
            res.wages[t] = 1.0;
            phys_fill[t] = 1.0;
            res.labor_cost[t] = 0.0;
            continue;
        }
        if supply <= EPS {
            res.wages[t] = CLASS_WAGE_MAX[t];
            phys_fill[t] = 0.0;
            res.labor_cost[t] = 0.0;
            continue;
        }

        let r = demand / supply;
        let r_eff = if r < 1.0 {
            r * r
        } else {
            r.min(WAGE_MAX_MULT)
        };
        let wage = (1.0 + CLASS_BASE_WAGE[t] * r_eff).clamp(1.0, CLASS_WAGE_MAX[t]);
        res.wages[t] = wage;
        phys_fill[t] = (supply / demand).min(1.0);
        let employed_units = demand * phys_fill[t];
        let cost = employed_units * wage;
        res.labor_cost[t] = cost;
        total_desired_cost += cost;
    }

    let cap_ratio = if total_desired_cost > EPS && employer_wage_cap.is_finite() {
        (employer_wage_cap.max(0.0) / total_desired_cost).clamp(0.0, 1.0)
    } else {
        1.0
    };

    for t in 0..NUM_LABOR_KINDS {
        res.labor_fund_per[t] = cap_ratio;
        res.prod_fill[t] = (phys_fill[t] * cap_ratio).clamp(0.0, 1.0);
    }

    res
}

/// Update each slot's active operating scale `size_cur` from uniform `Prod_Fill`.
#[inline]
pub fn apply_employment_to_slots(
    slots: &mut [IndustrySlot; MAX_SLOTS],
    num_slots: u8,
    prod_fill: &[f64; NUM_LABOR_KINDS],
) {
    let n = (num_slots as usize).min(MAX_SLOTS);
    for slot in &mut slots[..n] {
        let lk = template(slot.kind).labor_kind as usize;
        let fill = prod_fill[lk].clamp(0.0, 1.0);
        slot.size_cur = (slot.size * fill).max(0.0);
    }
}

/// Continuous Amenities urban population capacity (in thousands `k`), interpolating
/// MT's 0..7 tier schedule (`3k, 10k, 30k, 80k, 200k, 500k, 1000k, 2000k`) from
/// continuous `amenities_size` plus read-only Canglong clinic/hospital bonus.
#[inline]
pub fn amenities_city_cap(amenities_size: f64, bldg_amenities_bonus: f64) -> f64 {
    const THRESHOLDS: [f64; 8] = [0.0, 4.0, 12.0, 32.0, 80.0, 200.0, 400.0, 800.0];
    const CAPS: [f64; 8] = [3.0, 10.0, 30.0, 80.0, 200.0, 500.0, 1000.0, 2000.0];

    let s = (amenities_size.max(0.0) + bldg_amenities_bonus.max(0.0) * 6.0).max(0.0);
    for i in 0..7 {
        if s <= THRESHOLDS[i + 1] {
            let frac = (s - THRESHOLDS[i]) / (THRESHOLDS[i + 1] - THRESHOLDS[i]);
            return CAPS[i] + frac * (CAPS[i + 1] - CAPS[i]);
        }
    }
    CAPS[7] + (s - THRESHOLDS[7]) * 2.5
}

/// Inverse helper: minimal continuous `amenities_size` needed so city capacity is at
/// least `target_cap_k` (used at 1444 initialization so metropolises don't immediately
/// suffer 3x overcrowding mortality on Day 1).
#[inline]
pub fn amenities_size_for_cap(target_cap_k: f64) -> f64 {
    const THRESHOLDS: [f64; 8] = [0.0, 4.0, 12.0, 32.0, 80.0, 200.0, 400.0, 800.0];
    const CAPS: [f64; 8] = [3.0, 10.0, 30.0, 80.0, 200.0, 500.0, 1000.0, 2000.0];

    let c = target_cap_k.max(CAPS[0]);
    for i in 0..7 {
        if c <= CAPS[i + 1] {
            let frac = (c - CAPS[i]) / (CAPS[i + 1] - CAPS[i]);
            return THRESHOLDS[i] + frac * (THRESHOLDS[i + 1] - THRESHOLDS[i]);
        }
    }
    THRESHOLDS[7] + (c - CAPS[7]) / 2.5
}

/// MT empty-land birth bonus for SF/NM (`SYS-Growth.txt`, clamped to `[0.95, 1.50]`).
/// `agr_used / agr_max` (80%) + `fish_used / fish_max` (20%) form cultivation fill `u ∈ [0, 1]`:
/// `(u + 0.30) / (1.30 * u + 0.10)`. At full cultivation (`u = 1`), returns `0.95`.
#[inline]
pub fn empty_land_bonus(agr_size: f64, agr_max: f64, fish_size: f64, fish_max: f64) -> f64 {
    let agr_u = if agr_max > EPS {
        (agr_size / agr_max).clamp(0.0, 1.0)
    } else {
        1.0
    };
    let fish_u = if fish_max > EPS {
        (fish_size / fish_max).clamp(0.0, 1.0)
    } else {
        agr_u
    };
    let u = 0.80 * agr_u + 0.20 * fish_u;
    ((u + 0.30) / (1.30 * u + 0.10)).clamp(0.95, 1.50)
}

/// Execute MT annual birth & death step (`POP_Growth.001`) for one province.
///
/// Returns `(birth_rates_pct, death_rates_pct)` for UI display.
/// - Neutral LifeC fulfillment = `0.85`, capped at `2.33`.
/// - Urban `RE` suffers `+2.0 * (RE - Cap) / RE` overcrowding mortality when `RE > Cap`.
/// - Famine (`FillLifeC < 0.85`): `b = 0.689 * FillLifeC + 0.414`, `birth *= b`, `death /= b`.
pub fn step_annual_demographics(
    pop: &mut [f64; NUM_CLASSES],
    fill_lifec: &[f64; NUM_CLASSES],
    empty_bonus: f64,
    amenities_cap: f64,
    devastation_0_to_1: f64,
    health_tier: u8,
) -> ([f64; NUM_CLASSES], [f64; NUM_CLASSES]) {
    let mut births = [0.0f64; NUM_CLASSES];
    let mut deaths = [0.0f64; NUM_CLASSES];

    let cap = amenities_cap.max(0.5);
    let health_death_mult = (1.0 - 0.05 * f64::from(health_tier.min(2))).clamp(0.85, 1.0);
    let devast_death_mult = 1.0 + 0.60 * devastation_0_to_1.clamp(0.0, 1.0);
    let eb = empty_bonus.clamp(0.95, 1.50);

    for c in 0..NUM_CLASSES {
        let p = pop[c];
        if !p.is_finite() || p <= EPS {
            pop[c] = 0.0;
            continue;
        }
        let fl = if fill_lifec[c].is_finite() {
            fill_lifec[c].max(0.02)
        } else {
            NEUTRAL_FILL_LIFEC
        };

        let mut death_norm = DEATH_BASE[c];
        if c == CLASS_RE && p > cap {
            death_norm *= 1.0 + 2.0 * (p - cap) / p;
        }

        let (birth, death) = if fl >= NEUTRAL_FILL_LIFEC {
            let f = fl.min(MAX_FILL_LIFEC);
            let mut b_rate = (1.0 + (f - NEUTRAL_FILL_LIFEC).powi(2) / f) * BIRTH_BASE[c];
            if c == CLASS_SF || c == CLASS_NM {
                b_rate *= eb;
            }
            (b_rate, death_norm)
        } else {
            let b = (0.689 * fl + 0.414).clamp(0.15, 1.0);
            let b_rate = b * BIRTH_BASE[c];
            let d_rate = (death_norm / b).min(20.0);
            (b_rate, d_rate)
        };

        let eff_death = (death * health_death_mult * devast_death_mult).min(25.0);
        births[c] = birth;
        deaths[c] = eff_death;

        let delta = (birth - eff_death) * p * 0.01;
        let floor = if p >= 0.01 { 0.01 } else { 0.001 };
        pop[c] = (p + delta).max(floor);
    }

    (births, deaths)
}

/// Out-migration pressure for class `c ∈ {SF, NM, RE}` (`Growth_SetPressure`, Report 02 §4.4).
#[inline]
pub fn migration_pressure(
    class_idx: usize,
    wage: f64,
    re_pop: f64,
    amenities_cap: f64,
) -> f64 {
    if class_idx >= 3 {
        return 0.0; // Elites (BG/NO/CL) have zero pressure in MT
    }
    let w = wage.max(0.5);
    let mut p = ((40.0 / w) / 400.0).clamp(0.002, 0.10);
    if class_idx == CLASS_RE {
        let ratio = re_pop / amenities_cap.max(0.5);
        let crowd = if ratio <= 1.0 {
            0.80 + 0.20 * ratio.max(0.0)
        } else if ratio <= 2.0 {
            1.0 + 0.25 * (ratio - 1.0)
        } else {
            1.25
        };
        let scale = (2.0 * re_pop + 60.0) / (1.25 * re_pop + 120.0);
        p *= crowd * scale;
    }
    p
}

/// Execute MT inverse-wage migration (`Growth_DoMove`) within a single migration zone
/// (either a sovereign country or a cross-border geographic region).
///
/// Updates `pop[idx][class_idx]` and accumulates net migration into `mig_out[idx][class_idx]`.
/// Strictly conserves total population across `zone_indices` (`|sum(delta)| < 1e-12`).
/// Zero heap allocations (uses caller scratch buffers `scratch_out`, `scratch_in`).
#[allow(clippy::too_many_arguments)]
pub fn step_migration_zone(
    zone_indices: &[usize],
    class_idx: usize,
    scale: f64,
    pop: &mut [[f64; NUM_CLASSES]],
    wages: &[[f64; NUM_LABOR_KINDS]],
    amenities_caps: &[f64],
    sf_freedom: &[f64],
    mig_accum: &mut [[f64; 3]],
    scratch_pressure: &mut [f64],
    scratch_out: &mut [f64],
    scratch_in: &mut [f64],
) -> f64 {
    if class_idx >= 3 || zone_indices.len() < 2 || scale <= 0.0 {
        return 0.0;
    }
    let labor_kind = match class_idx {
        CLASS_SF => LAB_R as usize,
        CLASS_NM => LAB_NM as usize,
        CLASS_RE => LAB_UL as usize,
        _ => return 0.0,
    };

    let mut total_pop = 0.0;
    let mut weighted_p = 0.0;
    for (k, &idx) in zone_indices.iter().enumerate() {
        let p_c = pop[idx][class_idx].max(0.0);
        let pres = migration_pressure(
            class_idx,
            wages[idx][labor_kind],
            pop[idx][CLASS_RE],
            amenities_caps[idx],
        );
        scratch_pressure[k] = pres;
        total_pop += p_c;
        weighted_p += p_c * pres;
    }

    if total_pop <= EPS || weighted_p <= EPS {
        return 0.0;
    }
    let p_bar = weighted_p / total_pop;

    let mut sum_out = 0.0;
    let mut sum_in = 0.0;
    for (k, &idx) in zone_indices.iter().enumerate() {
        let p_c = pop[idx][class_idx].max(0.0);
        let pres = scratch_pressure[k];
        let delta = (pres / p_bar).min(3.0) - 1.0;
        if pres >= p_bar {
            let freedom_mod = if class_idx == CLASS_SF {
                (0.10 + 0.90 * sf_freedom[idx].clamp(0.0, 1.0)).clamp(0.10, 1.0)
            } else {
                1.0
            };
            let movable = p_c * freedom_mod;
            let raw_out = (movable * delta / 80.0 * scale).min((p_c - 0.01).max(0.0) * 0.25);
            scratch_out[k] = raw_out.max(0.0);
            scratch_in[k] = 0.0;
            sum_out += scratch_out[k];
        } else {
            let raw_in = ((p_c + 10.0) * (-delta) / 40.0 * scale).max(0.0);
            scratch_out[k] = 0.0;
            scratch_in[k] = raw_in;
            sum_in += raw_in;
        }
    }

    let flow = sum_out.min(sum_in);
    if flow <= EPS {
        return 0.0;
    }

    let out_ratio = flow / sum_out;
    let in_ratio = flow / sum_in;
    for (k, &idx) in zone_indices.iter().enumerate() {
        if scratch_out[k] > 0.0 {
            let d = scratch_out[k] * out_ratio;
            pop[idx][class_idx] -= d;
            mig_accum[idx][class_idx] -= d;
        } else if scratch_in[k] > 0.0 {
            let d = scratch_in[k] * in_ratio;
            pop[idx][class_idx] += d;
            mig_accum[idx][class_idx] += d;
        }
    }

    flow
}

/// Execute MT annual class promotion/demotion (`Promotion_Calc`, Report 02 §4.5):
/// 1. `SF -> RE` (urbanization toward `amenities_cap`)
/// 2. `NM -> SF` (sedentarization under state `bu_pow` or colonial Americas)
/// 3. `RE <-> BG` (commercial burgher promotion/demotion driven by commercial labor demand & throughput)
///
/// Strictly conserves province total population (`sum(pop)` unchanged to `< 1e-12`).
#[allow(clippy::too_many_arguments)]
pub fn step_annual_promotion(
    pop: &mut [f64; NUM_CLASSES],
    fill_lifec: &[f64; NUM_CLASSES],
    fill_comfort: &[f64; NUM_CLASSES],
    amenities_cap: f64,
    bu_pow: f64,
    is_americas_colonial: bool,
    bg_labor_demand: f64,
    bg_wk: f64,
    comm_tp: f64,
) {
    // 1. SF -> RE (urbanization when RE < amenities_cap)
    let ideal_re = amenities_cap.max(0.5);
    if pop[CLASS_RE] < ideal_re && pop[CLASS_SF] > 0.05 {
        let re_fl = fill_lifec[CLASS_RE].max(0.10);
        let fl_mod = ((re_fl - 0.90) / re_fl * 0.025).clamp(-0.01, 0.01);
        let rate = (0.02 + fl_mod).clamp(0.005, 0.035);
        let delta = (rate * (ideal_re - pop[CLASS_RE])).clamp(0.0, (pop[CLASS_SF] - 0.05) * 0.10);
        pop[CLASS_SF] -= delta;
        pop[CLASS_RE] += delta;
    }

    // 2. NM -> SF (sedentarization)
    if pop[CLASS_NM] > EPS {
        let ideal_nm = if is_americas_colonial {
            0.0
        } else {
            pop[CLASS_NM] * ((100.0 - bu_pow.clamp(0.0, 100.0)) / 100.0)
        };
        if pop[CLASS_NM] > ideal_nm {
            let delta = (0.02 * (pop[CLASS_NM] - ideal_nm)).clamp(0.0, pop[CLASS_NM]);
            pop[CLASS_NM] -= delta;
            pop[CLASS_SF] += delta;
        }
    }

    // 3. RE <-> BG (burgher promotion/demotion)
    let bg_cur = pop[CLASS_BG].max(0.0);
    let re_cur = pop[CLASS_RE].max(0.0);
    let demand_ratio = if bg_wk > EPS {
        (bg_labor_demand / bg_wk).clamp(0.0, 3.0)
    } else if bg_labor_demand > EPS {
        1.5
    } else {
        0.0
    };
    let ideal_bg = (demand_ratio * bg_cur.max(0.01)).clamp(0.0, re_cur * 0.25);
    let tp_pct = (comm_tp.clamp(0.0, 1.0)) * 100.0;
    let cap_move = (0.10 * bg_cur).max(0.005);

    if ideal_bg > bg_cur && re_cur > 0.05 {
        let re_fl_mod = ((fill_lifec[CLASS_RE] - 0.85) * 0.02).clamp(-0.01, 0.01);
        let re_cm_mod = ((fill_comfort[CLASS_RE] - 0.50) * 0.01).clamp(-0.005, 0.01);
        let tp_mod = (0.035 - 0.0005 * tp_pct).clamp(-0.015, 0.035);
        let rate = (0.02 + re_fl_mod + re_cm_mod + tp_mod).clamp(0.005, 0.06);
        let delta = (rate * (ideal_bg - bg_cur))
            .min(cap_move)
            .min((re_cur - 0.05).max(0.0));
        pop[CLASS_RE] -= delta;
        pop[CLASS_BG] += delta;
    } else if bg_cur > ideal_bg && bg_cur > 0.005 {
        let bg_fl_mod = ((0.85 - fill_lifec[CLASS_BG]) * 0.02).clamp(-0.01, 0.02);
        let tp_mod = (0.0005 * tp_pct - 0.04).clamp(-0.02, 0.02);
        let rate = (0.02 + bg_fl_mod + tp_mod).clamp(0.005, 0.06);
        let delta = (rate * (bg_cur - ideal_bg))
            .min(cap_move)
            .min((bg_cur - 0.005).max(0.0));
        pop[CLASS_BG] -= delta;
        pop[CLASS_RE] += delta;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wage_drops_quadratically_on_labor_surplus_and_caps_at_5x() {
        let pop = [100.0, 0.0, 20.0, 2.0, 2.0, 2.0];
        let wk = calc_labor_supply(&pop, 0.0);
        assert!(wk[LAB_R as usize] > 0.0);
        assert!((wk[LAB_LT as usize] - 0.01 * 20.0 * 0.60).abs() < 1e-12);

        // Surplus case: r = 0.5 => r^2 = 0.25 => wage_R = 1 + 4 * 0.25 = 2.0 (NOT linear 3.0)
        let mut dem_surplus = [0.0; NUM_LABOR_KINDS];
        dem_surplus[LAB_R as usize] = 0.5 * wk[LAB_R as usize];
        let res_s = clear_wages_and_employment(&wk, &dem_surplus, f64::INFINITY);
        assert!((res_s.wages[LAB_R as usize] - 2.0).abs() < 1e-12);
        assert!((res_s.prod_fill[LAB_R as usize] - 1.0).abs() < 1e-12);

        // Extreme shortage: r = 10.0 => capped at 5x => wage_R = min(1 + 4*5, 20) = 20.0, fill = 0.1
        let mut dem_short = [0.0; NUM_LABOR_KINDS];
        dem_short[LAB_R as usize] = 10.0 * wk[LAB_R as usize];
        let res_h = clear_wages_and_employment(&wk, &dem_short, f64::INFINITY);
        assert!((res_h.wages[LAB_R as usize] - CLASS_WAGE_MAX[LAB_R as usize]).abs() < 1e-12);
        assert!((res_h.prod_fill[LAB_R as usize] - 0.10).abs() < 1e-12);

        // Wage-fund cap cuts employment uniformly by 50%
        let full_cost = res_s.labor_cost[LAB_R as usize];
        let res_cap = clear_wages_and_employment(&wk, &dem_surplus, 0.5 * full_cost);
        assert!((res_cap.prod_fill[LAB_R as usize] - 0.5).abs() < 1e-12);
    }

    #[test]
    fn birth_death_neutral_point_at_85_percent_and_amenities_overcrowding_penalizes_re() {
        // At exactly 0.85 fulfillment & empty_bonus=1.0, SF birth == 1.00%, death == 1.05%
        let mut pop_n = [100.0, 0.0, 20.0, 2.0, 2.0, 2.0];
        let (br, dr) = step_annual_demographics(
            &mut pop_n,
            &[0.85; NUM_CLASSES],
            1.0,
            50.0,
            0.0,
            0,
        );
        assert!((br[CLASS_SF] - 1.00).abs() < 1e-12);
        assert!((dr[CLASS_SF] - 1.05).abs() < 1e-12);

        // Famine (< 0.85): birth drops, death spikes sharply
        let mut pop_f = [100.0, 0.0, 20.0, 2.0, 2.0, 2.0];
        let (br_f, dr_f) = step_annual_demographics(
            &mut pop_f,
            &[0.40; NUM_CLASSES],
            1.0,
            50.0,
            0.0,
            0,
        );
        assert!(br_f[CLASS_SF] < br[CLASS_SF]);
        assert!(dr_f[CLASS_SF] > dr[CLASS_SF] * 1.4);
        assert!(pop_f[CLASS_SF] < 100.0);

        // Urban RE overcrowding: RE = 100k > Cap = 50k => death = 1.25 * (1 + 2*(50/100)) = 2.50%
        let mut pop_c = [100.0, 0.0, 100.0, 2.0, 2.0, 2.0];
        let (_, dr_c) = step_annual_demographics(
            &mut pop_c,
            &[1.00; NUM_CLASSES],
            1.0,
            50.0,
            0.0,
            0,
        );
        assert!((dr_c[CLASS_RE] - 2.50).abs() < 1e-12);

        // Empty-land bonus boundaries: full cultivation -> 0.95, empty -> 1.50
        assert!((empty_land_bonus(100.0, 100.0, 100.0, 100.0) - 0.95).abs() < 1e-12);
        assert!((empty_land_bonus(0.0, 100.0, 0.0, 100.0) - 1.50).abs() < 1e-12);
    }

    #[test]
    fn migration_and_promotion_strictly_conserve_total_population() {
        let mut pops = [
            [120.0, 10.0, 30.0, 2.0, 2.0, 2.0],
            [80.0, 5.0, 10.0, 1.0, 1.5, 1.0],
            [60.0, 20.0, 5.0, 0.5, 1.0, 0.8],
        ];
        let init_total: f64 = pops.iter().flat_map(|p| p.iter()).sum();

        // Province 0 has low rural wage (2.0), province 2 has high rural wage (12.0)
        let wages = [
            [2.0, 2.0, 3.0, 10.0, 12.0, 8.0, 10.0],
            [6.0, 5.0, 8.0, 10.0, 12.0, 8.0, 10.0],
            [12.0, 10.0, 15.0, 10.0, 12.0, 8.0, 10.0],
        ];
        let caps = [25.0, 40.0, 20.0];
        let freedom = [0.8, 0.8, 0.8];
        let mut mig_accum = [[0.0; 3]; 3];
        let mut sp = [0.0; 3];
        let mut so = [0.0; 3];
        let mut si = [0.0; 3];

        for c in 0..3 {
            let moved = step_migration_zone(
                &[0, 1, 2],
                c,
                1.0,
                &mut pops,
                &wages,
                &caps,
                &freedom,
                &mut mig_accum,
                &mut sp,
                &mut so,
                &mut si,
            );
            assert!(moved > 0.0, "expected positive migration flow for class {c}");
        }
        // Province 0 (low wage) loses SF, Province 2 (high wage) gains SF
        assert!(mig_accum[0][CLASS_SF] < 0.0);
        assert!(mig_accum[2][CLASS_SF] > 0.0);

        let after_mig: f64 = pops.iter().flat_map(|p| p.iter()).sum();
        assert!(
            (after_mig - init_total).abs() < 1e-12,
            "migration residual too large: {}",
            (after_mig - init_total).abs()
        );

        // Promotion across all 3 provinces conserves each province's exact population
        for p in &mut pops {
            let before: f64 = p.iter().sum();
            step_annual_promotion(
                p,
                &[1.05; NUM_CLASSES],
                &[0.80; NUM_CLASSES],
                60.0,
                40.0,
                false,
                5.0,
                2.0,
                0.95,
            );
            let after: f64 = p.iter().sum();
            assert!((after - before).abs() < 1e-12);
        }
    }
}
