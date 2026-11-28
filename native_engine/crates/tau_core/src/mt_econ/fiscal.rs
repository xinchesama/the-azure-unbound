//! MEIOU & Taxes v3.0 pure-economy endogenous institutional powers, local elite
//! & state taxation (with 5-ducat wealth floor, tax farming & corruption leakback),
//! Rust shadow treasury, autonomous `TaxAI`, autonomous `Do_Invest` (12-month
//! reserve floor + overheat damper), and explicit monetary sink (ADR-0010).
//!
//! Strictly double-entry money-conserving (`< 1e-12`) with zero political-script
//! coupling and zero EU4 real-treasury deduction.

use super::geography::BldgMods;
use super::industry::{
    IndustrySlot, MAX_SLOTS, NUM_PROP_CATS, PROP_AGR, PROP_COMM,
};
use super::population::{CLASS_BG, CLASS_CL, CLASS_NM, CLASS_NO, CLASS_RE, CLASS_SF, NUM_CLASSES};
use super::property::{
    calc_class_property_valuations, INFRA_AMENITIES, INFRA_GARRISON, INFRA_IRRIGATION,
    INFRA_PATHING, NUM_INFRA, NUM_OWNERS, OWNER_BG, OWNER_BU, OWNER_CL, OWNER_NO,
};

/// MT `Tax_AvailableWealthAdjust` wealth floor: never tax any class below 5 ducats.
pub const TAX_WEALTH_FLOOR: f64 = 5.0;
/// `Do_Invest` minimum treasury safety reserve in months of state income.
pub const DO_INVEST_RESERVE_MONTHS: f64 = 12.0;
/// `Do_Invest` fraction of excess treasury spent annually (MT `0.35`).
pub const DO_INVEST_EXCESS_FRAC: f64 = 0.35;

const EPS: f64 = 1e-12;

/// Pure-economy endogenous provincial power proxies (Spec §7.1 #2).
#[derive(Debug, Clone, Copy, Default)]
pub struct EndogenousPowers {
    /// State administrative reach `Prov_BUPow` in `[5, 100]`.
    pub bu_pow: f64,
    /// Bureaucratic corruption % `Prov_BULoy` in `[4, 45]` (MT naming convention!).
    pub bu_loy_corruption: f64,
    /// Elite powers in `[0, 100]` derived from ownership shares & wealth.
    pub no_pow: f64,
    pub bg_pow: f64,
    pub cl_pow: f64,
    /// Tribal power in `[0, 100]` derived from nomad population share.
    pub tr_pow: f64,
}

/// Derive pure-economy endogenous powers from EU4 autonomy/proximity, continuous
/// Capitol infra, Canglong read-only buildings, ownership shares, wealth, and pop.
pub fn derive_endogenous_powers(
    autonomy_0_to_1: f64,
    proximity_0_to_1: f64,
    capitol_size: f64,
    bldg: &BldgMods,
    shares: &[[f64; NUM_OWNERS]; NUM_PROP_CATS],
    pop: &[f64; NUM_CLASSES],
    wealth: &[f64; NUM_CLASSES],
) -> EndogenousPowers {
    let aut = autonomy_0_to_1.clamp(0.0, 1.0);
    let prox = proximity_0_to_1.clamp(0.05, 1.0);
    let cap_term = (capitol_size.max(0.0) * 1.1).min(25.0) + bldg.capitol_bonus * 8.0;

    let bu_pow = ((1.0 - aut) * (40.0 + 50.0 * prox) + cap_term).clamp(5.0, 100.0);
    let bu_loy_corruption = (aut * 28.0 + (1.0 - prox) * 18.0 + 6.0
        - (capitol_size.max(0.0) * 0.25).min(8.0)
        - bldg.capitol_bonus * 2.5)
        .clamp(4.0, 45.0);

    let mut sh_no = 0.0;
    let mut sh_bg = 0.0;
    let mut sh_cl = 0.0;
    for row in shares {
        sh_no += row[OWNER_NO];
        sh_bg += row[OWNER_BG];
        sh_cl += row[OWNER_CL];
    }
    sh_no /= NUM_PROP_CATS as f64;
    sh_bg /= NUM_PROP_CATS as f64;
    sh_cl /= NUM_PROP_CATS as f64;

    let w_tot = wealth.iter().copied().map(|v| v.max(0.0)).sum::<f64>().max(1.0);
    let no_pow = (sh_no * 1.4 + (wealth[CLASS_NO].max(0.0) / w_tot) * 40.0).clamp(5.0, 90.0);
    let bg_pow = (sh_bg * 1.4 + (wealth[CLASS_BG].max(0.0) / w_tot) * 40.0).clamp(5.0, 90.0);
    let cl_pow = (sh_cl * 1.4 + (wealth[CLASS_CL].max(0.0) / w_tot) * 40.0).clamp(5.0, 90.0);

    let p_tot = pop.iter().copied().map(|v| v.max(0.0)).sum::<f64>();
    let tr_pow = if p_tot > EPS {
        (pop[CLASS_NM].max(0.0) / p_tot * 100.0).clamp(0.0, 100.0)
    } else {
        0.0
    };

    EndogenousPowers {
        bu_pow,
        bu_loy_corruption,
        no_pow,
        bg_pow,
        cl_pow,
        tr_pow,
    }
}

/// Take up to `amount` from `*wealth` while strictly enforcing MT's 5-ducat wealth floor.
#[inline]
pub fn take_with_floor(wealth: &mut f64, amount: f64) -> f64 {
    if !amount.is_finite() || amount <= EPS || !wealth.is_finite() || *wealth <= TAX_WEALTH_FLOOR {
        return 0.0;
    }
    let avail = (*wealth - TAX_WEALTH_FLOOR).max(0.0);
    let taken = amount.min(avail);
    *wealth -= taken;
    taken
}

/// Summary of one province's annual taxation settlement (`Y3`).
#[derive(Debug, Clone, Copy, Default)]
pub struct ProvTaxSummary {
    pub gross_state_tax: f64,
    pub tax_farming_leak: f64,
    pub corruption_leak: f64,
    pub net_state_tax: f64,
    pub elite_local_tax: f64,
    pub infra_contrib: f64,
}

/// Execute MT annual local elite taxes, clergy charity, state direct & indirect taxes,
/// tax farming + corruption leakback, and local `infra_wealth` contribution (`Y3`).
///
/// Strictly double-entry conserving:
/// `sum(class_wealth_deltas) + state_treasury_delta + prov_infra_wealth_delta == 0.0`.
#[allow(clippy::too_many_arguments)]
pub fn step_province_annual_taxes(
    pop: &[f64; NUM_CLASSES],
    class_wealth: &mut [f64; NUM_CLASSES],
    class_annual_income: &[f64; NUM_CLASSES],
    cat_annual_income: &[f64; NUM_PROP_CATS],
    shares: &[[f64; NUM_OWNERS]; NUM_PROP_CATS],
    powers: &EndogenousPowers,
    bldg: &BldgMods,
    tax_effort_0_to_1: f64,
    prov_infra_wealth: &mut f64,
    state_treasury: &mut f64,
) -> ProvTaxSummary {
    let mut out = ProvTaxSummary::default();
    let effort = tax_effort_0_to_1.clamp(0.15, 1.0);
    let bu01 = powers.bu_pow * 0.01;
    let no01 = powers.no_pow * 0.01;
    let bg01 = powers.bg_pow * 0.01;
    let cl01 = powers.cl_pow * 0.01;
    let tr01 = powers.tr_pow * 0.01;

    // --------------------------------------------------------- 1. Local Elite Internal Taxes
    let mut elite_tax_income = [0.0f64; 3]; // [NO, BG, CL]

    // Noble rural dues from SF/NM
    let no_scalar = (no01 * (1.0 - 0.35 * bu01)).clamp(0.05, 0.70);
    let no_due_sf = take_with_floor(
        &mut class_wealth[CLASS_SF],
        class_annual_income[CLASS_SF].max(0.0) * no_scalar * 0.14,
    );
    class_wealth[CLASS_NO] += no_due_sf;
    elite_tax_income[0] += no_due_sf;

    // Burgher guild / urban dues from RE
    let bg_due_re = take_with_floor(
        &mut class_wealth[CLASS_RE],
        class_annual_income[CLASS_RE].max(0.0) * bg01 * 0.08,
    );
    class_wealth[CLASS_BG] += bg_due_re;
    elite_tax_income[1] += bg_due_re;

    // Clergy tithe (semi-quadratic MT curve `0.666*p^2 + 0.333*p`) + reverse charity
    let cl_curve = 0.666 * cl01 * cl01 + 0.333 * cl01;
    let cl_tithe = take_with_floor(
        &mut class_wealth[CLASS_SF],
        class_annual_income[CLASS_SF].max(0.0) * cl_curve * 0.12,
    );
    class_wealth[CLASS_CL] += cl_tithe;
    elite_tax_income[2] += cl_tithe;

    // Clergy reverse charity to SF & RE (`0.4%` of clergy cash above floor)
    let charity_amt = class_wealth[CLASS_CL] * 0.004;
    let charity = take_with_floor(&mut class_wealth[CLASS_CL], charity_amt);
    if charity > EPS {
        let sf_re = (pop[CLASS_SF] + pop[CLASS_RE]).max(EPS);
        let to_sf = charity * (pop[CLASS_SF] / sf_re);
        class_wealth[CLASS_SF] += to_sf;
        class_wealth[CLASS_RE] += charity - to_sf;
    }

    // Tribal levy when tr_pow > 5%
    if tr01 > 0.05 {
        let tr_curve = 1.0 - (1.0 - tr01) * (1.0 - tr01);
        let sf_amt = class_wealth[CLASS_SF] * 0.008 * tr_curve;
        let re_amt = class_wealth[CLASS_RE] * 0.008 * tr_curve;
        let from_sf = take_with_floor(&mut class_wealth[CLASS_SF], sf_amt);
        let from_re = take_with_floor(&mut class_wealth[CLASS_RE], re_amt);
        class_wealth[CLASS_NM] += from_sf + from_re;
        out.elite_local_tax += from_sf + from_re;
    }
    out.elite_local_tax += no_due_sf + bg_due_re + cl_tithe;

    // --------------------------------------------------------- 2. State Direct & Indirect Taxes
    let (wealth_res, wealth_bldg) = calc_class_property_valuations(shares, cat_annual_income);
    let mut gross_state = 0.0;

    // Crown feudal rent on BU's agricultural share
    let bu_agr = shares[PROP_AGR as usize][OWNER_BU] * 0.01;
    gross_state += take_with_floor(
        &mut class_wealth[CLASS_SF],
        class_annual_income[CLASS_SF].max(0.0) * bu_agr * 0.18 * effort,
    );

    // Direct property, poll, chattels, inheritance + indirect admin fees per class
    let exempt = [
        0.0,
        0.0,
        0.0,
        bldg.estate_tax_exempt_bg,
        bldg.estate_tax_exempt_no,
        bldg.estate_tax_exempt_cl,
    ];
    let fee_rate = [0.0005, 0.0002, 0.0010, 0.0005, 0.0002, 0.0002];

    for c in 0..NUM_CLASSES {
        let ex_mult = (1.0 - exempt[c]).clamp(0.25, 1.0);
        let land_t = wealth_res[c] * 0.065 * effort * ex_mult;
        let prop_t = wealth_bldg[c] * 0.050 * effort * ex_mult;
        let poll_t = pop[c].max(0.0) * 0.10 * effort * ex_mult;
        let chat_t = class_wealth[c].max(0.0) * 0.0035 * effort * ex_mult;
        let inher_t = if matches!(c, CLASS_NO | CLASS_BG | CLASS_CL) {
            (0.04 * (wealth_res[c] + wealth_bldg[c]) + 0.005 * class_wealth[c].max(0.0))
                * 0.20
                * effort
                * ex_mult
        } else {
            0.0
        };
        let admin_fee = class_wealth[c].max(0.0) * fee_rate[c];
        gross_state += take_with_floor(
            &mut class_wealth[c],
            land_t + prop_t + poll_t + chat_t + inher_t + admin_fee,
        );
    }

    // Commercial toll & indirect excise on commerce income
    let comm_inc = cat_annual_income[PROP_COMM as usize].max(0.0);
    gross_state += take_with_floor(
        &mut class_wealth[CLASS_BG],
        comm_inc * 0.18 * effort * (1.0 - bldg.estate_tax_exempt_bg),
    );

    // Estate obligations (`NO 12%`, `BG 22%`, `CL 8%`)
    gross_state += take_with_floor(
        &mut class_wealth[CLASS_NO],
        elite_tax_income[0] * 0.12 * effort * (1.0 - bldg.estate_tax_exempt_no),
    );
    gross_state += take_with_floor(
        &mut class_wealth[CLASS_BG],
        elite_tax_income[1] * 0.22 * effort * (1.0 - bldg.estate_tax_exempt_bg),
    );
    gross_state += take_with_floor(
        &mut class_wealth[CLASS_CL],
        elite_tax_income[2] * 0.08 * effort * (1.0 - bldg.estate_tax_exempt_cl),
    );

    // --------------------------------------------------------- 3. Tax Farming & Corruption Leakback
    let w_sum = (powers.no_pow + powers.bg_pow + powers.cl_pow).max(EPS);
    let w_no = powers.no_pow / w_sum;
    let w_bg = powers.bg_pow / w_sum;
    let w_cl = powers.cl_pow / w_sum;

    let farm_share = (0.14 * (1.0 - bu01 * 0.65)).clamp(0.02, 0.18);
    let farming = gross_state * farm_share;
    let corruption = (gross_state - farming) * (powers.bu_loy_corruption * 0.01);
    let net_state = (gross_state - farming - corruption).max(0.0);

    // Leakback to elites (and 15% of corruption to urban clerks RE)
    class_wealth[CLASS_NO] += farming * w_no + corruption * 0.85 * w_no;
    class_wealth[CLASS_BG] += farming * w_bg + corruption * 0.85 * w_bg;
    class_wealth[CLASS_CL] += farming * w_cl + corruption * 0.85 * w_cl;
    class_wealth[CLASS_RE] += corruption * 0.15;

    *state_treasury += net_state;

    // --------------------------------------------------------- 4. Local `infra_wealth` Pool Funding
    let mut infra_in = 0.0;
    for c in 0..NUM_CLASSES {
        let amt = class_wealth[c] * 0.004;
        infra_in += take_with_floor(&mut class_wealth[c], amt);
    }
    *prov_infra_wealth += infra_in;

    out.gross_state_tax = gross_state;
    out.tax_farming_leak = farming;
    out.corruption_leak = corruption;
    out.net_state_tax = net_state;
    out.infra_contrib = infra_in;
    out
}

/// Autonomous `TaxAI` (`SYS-TaxAI.txt`, Report 02 §8.2):
/// computes country tax effort in `[0.20, 1.00]`, automatically easing taxes when
/// the shadow treasury exceeds `5,000` ducats so rich states don't drain private wealth.
#[inline]
pub fn update_country_tax_ai(shadow_treasury: f64, avg_autonomy_0_to_1: f64) -> f64 {
    let base_mana = (28.0 * (1.0 + 0.5 * avg_autonomy_0_to_1.clamp(0.0, 1.0))).clamp(20.0, 40.0);
    let rich_damp = if shadow_treasury > 5_000.0 {
        (5_000.0 / shadow_treasury).clamp(0.25, 1.0)
    } else {
        1.0
    };
    ((base_mana / 32.0) * rich_damp).clamp(0.20, 1.0)
}

/// Per-province descriptor passed to `run_country_do_invest`.
#[derive(Debug, Clone, Copy)]
pub struct InvestCandidate {
    pub prov_idx: usize,
    pub bu_pow: f64,
    pub is_capital: bool,
    pub re_pop: f64,
    pub amenities_cap: f64,
    pub total_size: f64,
    pub net_expansion_desire: [f64; NUM_PROP_CATS],
}

/// Autonomous MT `Do_Invest` (`SYS-AI_Invest.txt`, Report 02 §7.5):
///
/// - Strictly preserves a **12-month treasury reserve floor** (`reserve = 12 * monthly_income`).
/// - Allocates `35%` of excess treasury (`>= 3.0` ducats) across eligible provinces
///   (`bu_pow >= 2.5`), weighted by expansion desire (`up - down`) + lagging Amenities
///   bottleneck relief, with era cap and overheat damping (`> 60%` single-category share).
/// - **Exact double-entry**: every ducat deducted from `shadow_treasury` is deposited
///   into `prov_infra_wealth` (for Amenities/Pathing/Irrigation/Garrison) or paid as
///   construction wages to provincial `RE/SF` wealth while increasing slot `size` and
///   recording `bu_invested_cat` share accretion!
#[allow(clippy::too_many_arguments)]
pub fn run_country_do_invest(
    shadow_treasury: &mut f64,
    monthly_state_income: f64,
    year: i32,
    overheat_cat: &mut Option<usize>,
    candidates: &[InvestCandidate],
    slots: &mut [[IndustrySlot; MAX_SLOTS]],
    num_slots: &[u8],
    infra_size: &mut [[f64; NUM_INFRA]],
    prov_infra_wealth: &mut [f64],
    class_wealth: &mut [[f64; NUM_CLASSES]],
    bu_invested_cat: &mut [[f64; NUM_PROP_CATS]],
) -> f64 {
    let reserve = (DO_INVEST_RESERVE_MONTHS * monthly_state_income.max(0.0)).max(20.0);
    let excess = (*shadow_treasury - reserve).max(0.0);
    let budget = excess * DO_INVEST_EXCESS_FRAC;
    if budget < 3.0 || candidates.is_empty() {
        return 0.0;
    }

    let era_cap = if year < 1550 {
        75.0
    } else if year < 1650 {
        100.0
    } else if year < 1750 {
        150.0
    } else {
        200.0
    };

    let mut total_score = 0.0;
    let mut best_scores = [0.0f64; 64]; // top-score pass; handles any country size cleanly in 2 passes
    let _ = &mut best_scores;

    // Pass 1: compute total investment score across eligible provinces (zero heap allocation!)
    for cand in candidates {
        if cand.bu_pow < 2.5 {
            continue;
        }
        let loc_mult = if cand.is_capital { 2.5 } else { 1.0 };
        let size_damp = if cand.total_size > 1600.0 {
            0.05
        } else if cand.total_size > 800.0 {
            0.20
        } else if cand.total_size > 350.0 {
            0.50
        } else {
            1.0
        };
        let mut p_score = 0.0;
        for (cat, &desire) in cand.net_expansion_desire.iter().enumerate() {
            if desire > 0.01 {
                let oh = if *overheat_cat == Some(cat) { 0.05 } else { 1.0 };
                p_score += desire * (0.1 * cand.bu_pow) * loc_mult * size_damp * oh;
            }
        }
        // Also prioritize Amenities when city approaches capacity (`RE > 0.80 * cap`)
        if cand.re_pop > cand.amenities_cap * 0.80 {
            p_score += (cand.re_pop / cand.amenities_cap.max(1.0)) * 4.0 * loc_mult;
        }
        total_score += p_score;
    }

    if total_score <= EPS {
        return 0.0;
    }

    // Pass 2: allocate budget proportionally and apply exact double-entry transfers
    let mut total_spent = 0.0;
    let mut cat_spend = [0.0f64; NUM_PROP_CATS];
    for cand in candidates {
        if cand.bu_pow < 2.5 {
            continue;
        }
        let loc_mult = if cand.is_capital { 2.5 } else { 1.0 };
        let size_damp = if cand.total_size > 1600.0 {
            0.05
        } else if cand.total_size > 800.0 {
            0.20
        } else if cand.total_size > 350.0 {
            0.50
        } else {
            1.0
        };

        let mut best_cat = 0usize;
        let mut best_cat_score = 0.0;
        let mut p_score = 0.0;
        for (cat, &desire) in cand.net_expansion_desire.iter().enumerate() {
            if desire > 0.01 {
                let oh = if *overheat_cat == Some(cat) { 0.05 } else { 1.0 };
                let s = desire * (0.1 * cand.bu_pow) * loc_mult * size_damp * oh;
                p_score += s;
                if s > best_cat_score {
                    best_cat_score = s;
                    best_cat = cat;
                }
            }
        }
        let need_amenities = cand.re_pop > cand.amenities_cap * 0.80;
        if need_amenities {
            p_score += (cand.re_pop / cand.amenities_cap.max(1.0)) * 4.0 * loc_mult;
        }
        if p_score <= EPS {
            continue;
        }

        let max_prov = (cand.total_size * 0.25 * 8.0).clamp(5.0, era_cap);
        let alloc = (budget * (p_score / total_score))
            .min(max_prov)
            .min((*shadow_treasury - reserve).max(0.0));
        if alloc < 0.5 {
            continue;
        }

        let idx = cand.prov_idx;
        *shadow_treasury -= alloc;
        total_spent += alloc;

        if need_amenities {
            // Fund urban Amenities & Pathing directly, transferring cash into local `infra_wealth`
            let add_am = alloc * 0.12;
            infra_size[idx][INFRA_AMENITIES] += add_am;
            infra_size[idx][INFRA_PATHING] += alloc * 0.02;
            prov_infra_wealth[idx] += alloc;
        } else {
            // Invest into the highest-desire category slot + small Irrigation/Garrison upkeep
            let ind_part = alloc * 0.80;
            let inf_part = alloc - ind_part;
            prov_infra_wealth[idx] += inf_part;
            infra_size[idx][INFRA_IRRIGATION] += inf_part * 0.02;
            infra_size[idx][INFRA_GARRISON] += inf_part * 0.01;

            // Construction wages go directly to local SF & RE (exact double-entry!)
            class_wealth[idx][CLASS_SF] += ind_part * 0.50;
            class_wealth[idx][CLASS_RE] += ind_part * 0.50;
            bu_invested_cat[idx][best_cat] += ind_part;
            cat_spend[best_cat] += ind_part;

            let n = (num_slots[idx] as usize).min(MAX_SLOTS);
            for slot in &mut slots[idx][..n] {
                if slot.prop_cat as usize == best_cat {
                    slot.size += ind_part * 0.03;
                    break;
                }
            }
        }
    }

    // Overheat damper for next year if any single category absorbed > 60% of investment
    *overheat_cat = None;
    if total_spent > EPS {
        for (cat, &sp) in cat_spend.iter().enumerate() {
            if sp / total_spent > 0.60 {
                *overheat_cat = Some(cat);
                break;
            }
        }
    }

    total_spent
}

/// Explicit monetary sink (coinage wear / bullion leakage) applied annually (`Y3`)
/// to offset exogenous 85% gold minting and prevent century-long hyperinflation.
///
/// Returns the exact total ducats removed so `Y6` double-entry audit balances to `< 1e-12`!
pub fn apply_explicit_monetary_sink(
    active_indices: &[usize],
    class_wealth: &mut [[f64; NUM_CLASSES]],
    prov_infra_wealth: &mut [f64],
    shadow_treasuries: &mut [f64],
    sink_rate: f64,
) -> f64 {
    let r = sink_rate.clamp(0.0, 0.05);
    if r <= EPS {
        return 0.0;
    }
    let mut total_sunk = 0.0;
    for &idx in active_indices {
        for c in 0..NUM_CLASSES {
            let amt = class_wealth[idx][c] * r;
            total_sunk += take_with_floor(&mut class_wealth[idx][c], amt);
        }
        let iw = prov_infra_wealth[idx];
        if iw > 1.0 {
            let d = (iw - 1.0) * (r * 0.5);
            prov_infra_wealth[idx] -= d;
            total_sunk += d;
        }
    }
    for tr in shadow_treasuries.iter_mut() {
        if *tr > 10.0 {
            let d = (*tr - 10.0) * r;
            *tr -= d;
            total_sunk += d;
        }
    }
    total_sunk
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mt_econ::geography::decode_bldg_mods;
    use crate::mt_econ::industry::IND_CROP;
    use crate::mt_econ::property::OWNER_SF;

    #[test]
    fn tax_respects_5_ducat_floor_and_taxai_do_invest_keep_12m_reserve() {
        // 1. 5-ducat wealth floor & exact double-entry conservation
        let pop = [100.0, 0.0, 20.0, 2.0, 2.0, 2.0];
        let mut wealth = [4.0, 0.0, 50.0, 200.0, 300.0, 150.0]; // SF below 5-ducat floor!
        let income = [40.0, 0.0, 30.0, 40.0, 30.0, 20.0];
        let cat_inc = [50.0, 10.0, 10.0, 5.0, 30.0, 25.0, 10.0];
        let mut shares = [[0.0; NUM_OWNERS]; NUM_PROP_CATS];
        for row in &mut shares {
            row[OWNER_SF] = 40.0;
            row[OWNER_NO] = 30.0;
            row[OWNER_BG] = 15.0;
            row[OWNER_CL] = 5.0;
            row[OWNER_BU] = 10.0;
        }
        let bldg = decode_bldg_mods(0, 0, 0);
        let powers = derive_endogenous_powers(0.20, 0.75, 5.0, &bldg, &shares, &pop, &wealth);
        let mut infra_w = 10.0;
        let mut treasury = 100.0;
        let money_before = wealth.iter().sum::<f64>() + infra_w + treasury;

        let summary = step_province_annual_taxes(
            &pop,
            &mut wealth,
            &income,
            &cat_inc,
            &shares,
            &powers,
            &bldg,
            0.80,
            &mut infra_w,
            &mut treasury,
        );
        let money_after = wealth.iter().sum::<f64>() + infra_w + treasury;

        assert!(wealth[CLASS_SF] >= 4.0, "SF below 5 ducats must never be taxed downward");
        assert!(summary.net_state_tax > 0.0);
        assert!(summary.tax_farming_leak > 0.0 && summary.corruption_leak > 0.0);
        assert!(
            (money_after - money_before).abs() < 1e-12,
            "taxation must strictly conserve money: diff={}",
            (money_after - money_before).abs()
        );

        // 2. TaxAI eases tax effort when treasury > 5000
        let eff_normal = update_country_tax_ai(500.0, 0.10);
        let eff_rich = update_country_tax_ai(20_000.0, 0.10);
        assert!(eff_rich < eff_normal);

        // 3. Do_Invest strictly protects 12-month reserve floor and conserves money
        let mut tr = 200.0;
        let monthly_inc = 10.0; // 12-month reserve = 120.0
        let cand = [InvestCandidate {
            prov_idx: 0,
            bu_pow: 60.0,
            is_capital: true,
            re_pop: 20.0,
            amenities_cap: 40.0,
            total_size: 20.0,
            net_expansion_desire: [5.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0],
        }];
        let mut slots = [[IndustrySlot::default(); MAX_SLOTS]];
        slots[0][0] = IndustrySlot {
            kind: IND_CROP,
            prop_cat: PROP_AGR,
            size: 10.0,
            size_cur: 10.0,
            ..IndustrySlot::default()
        };
        let n_slots = [1u8];
        let mut infra = [[5.0; NUM_INFRA]];
        let mut piw = [10.0];
        let mut cw = [[50.0; NUM_CLASSES]];
        let mut bu_inv = [[0.0; NUM_PROP_CATS]];
        let mut oh = None;

        let m_before = tr + piw[0] + cw[0].iter().sum::<f64>();
        let spent = run_country_do_invest(
            &mut tr,
            monthly_inc,
            1450,
            &mut oh,
            &cand,
            &mut slots,
            &n_slots,
            &mut infra,
            &mut piw,
            &mut cw,
            &mut bu_inv,
        );
        let m_after = tr + piw[0] + cw[0].iter().sum::<f64>();
        assert!(spent > 0.0);
        assert!(tr >= 120.0 - 1e-9, "Do_Invest must respect 12-month reserve");
        assert!((m_after - m_before).abs() < 1e-12);
    }

    #[test]
    fn empty_domain_fiscal_stays_finite() {
        let pop = [0.0; NUM_CLASSES];
        let mut wealth = [0.0; NUM_CLASSES];
        let shares = [[0.0; NUM_OWNERS]; NUM_PROP_CATS];
        let bldg = decode_bldg_mods(0, 0, 0);
        let powers = derive_endogenous_powers(1.0, 0.0, 0.0, &bldg, &shares, &pop, &wealth);
        assert!(powers.bu_pow.is_finite() && powers.tr_pow == 0.0);
        let mut infra_w = 0.0;
        let mut tr = 0.0;
        let s = step_province_annual_taxes(
            &pop,
            &mut wealth,
            &[0.0; NUM_CLASSES],
            &[0.0; NUM_PROP_CATS],
            &shares,
            &powers,
            &bldg,
            0.5,
            &mut infra_w,
            &mut tr,
        );
        assert!(s.net_state_tax == 0.0 && infra_w == 0.0 && tr == 0.0);
    }
}
