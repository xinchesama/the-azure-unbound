//! MEIOU & Taxes v3.0 provincial `farm_reserve` granary, `DirectBuy` local
//! self-consumption (with 5% mandatory market floor), 4-batch order-invariant
//! layered sector aggregation via `substitute_buy`, local 99%/101% merchant
//! clearing, annualized stockpile evolution (`0.8^(1/12)` monthly decay), and
//! asymmetric monthly damped pricing.
//!
//! Strictly zero heap allocations inside monthly clearing passes.

use super::geography::ProvGeo;
use super::goods::{
    attribute_unmet_to_goods, clamp_good_price, group_members, group_ref_util_price,
    substitute_buy, substitute_buy_direct_0_9, SubGroup, DEFAULT_BAND_DELTA, DEFAULT_BAND_GAMMA,
    GOOD_SPECS, NUM_MT_GOODS, NUM_SUB_GROUPS, NUM_TRADED_GOODS,
};
use super::population::{
    CLASS_CL, CLASS_NM, CLASS_NO, CLASS_PROPENSITY_ANNUAL, CLASS_SF, NUM_CLASSES,
};

/// Monthly stockpile target decay: `0.8^(1/12) ≈ 0.981575241484`, matching MT's
/// annual `0.8 * StockpileSize + StockpileOut_year` exactly over 12 months.
pub const STOCKPILE_DECAY_MONTH: f64 = 0.981_575_241_484;
/// Monthly damping factor for MT asymmetric price update (Spec §7.2 M7).
pub const MONTHLY_PRICE_FLUCT: f64 = 0.025;
/// Mandatory minimum fraction of provincial rural output that must reach the market.
pub const DIRECT_BUY_MARKET_FLOOR: f64 = 0.05;

const EPS: f64 = 1e-12;

/// Base annual per-thousand-pop utility demand for the 14 consumer substitution groups
/// (Spec §5.2 & MT Report 02 §2.1, balanced for 38-good urban craft demand).
pub const BASE_DEMAND_PER_K: [f64; NUM_SUB_GROUPS] = [
    0.110, // 0: Food
    0.018, // 1: Salt
    0.030, // 2: Fiber
    0.014, // 3: Fuel
    0.048, // 4: ComfortCloth
    0.028, // 5: Drink
    0.010, // 6: Timber (fixed into Comfort per Spec §5.2)
    0.008, // 7: Metal
    0.012, // 8: PaperGlass
    0.012, // 9: Naval (coastal/river scaled)
    0.024, // 10: LuxCraft
    0.024, // 11: LuxExotic
    0.024, // 12: Industrial
    0.022, // 13: Knowledge (independent budget)
    0.000, // 14: Armaments (Garrison only)
    0.000, // 15: Slaves (plantation/mine input only)
];

/// MT 8-step consumption multipliers `(Food, Life, Comfort, Luxury)` per class (Report 02 §5).
pub const STEP_LAYER_MULT: [[f64; 4]; NUM_CLASSES] = [
    [0.50, 0.50, 0.50, 0.333], // SF
    [0.50, 0.50, 0.25, 0.250], // NM
    [0.50, 0.50, 0.50, 0.333], // RE
    [1.00, 4.00, 8.00, 8.000], // BG (calibrated for 38-good utility scale)
    [1.00, 4.00, 8.00, 8.000], // NO
    [1.00, 3.00, 6.00, 6.000], // CL
];

/// Knowledge demand multiplier per class (Report 02 §2.1 #3).
pub const KNOWLEDGE_CLASS_MULT: [f64; NUM_CLASSES] = [0.25, 0.0, 0.70, 5.0, 3.0, 7.5];

/// Compute monthly rural `farm_reserve` granary smoothing (Spec §7.2 M2).
///
/// Harvest/surplus months deposit 55% of excess above `monthly_baseline_food` into
/// `farm_reserve` (capped at `4.0 * monthly_baseline_food`), while lean winter/spring
/// months release from `farm_reserve` to smooth `DirectBuy` food availability.
/// Strictly conserves goods: `delta(farm_reserve) + delta(avail_output) == 0.0`.
pub fn smooth_farm_reserve(
    farm_reserve: &mut [f64; 3],
    prov_output: &mut [f64; NUM_MT_GOODS],
    rural_food_out: &[f64; 3],
    monthly_food_baseline: &[f64; 3],
) {
    for f in 0..3 {
        let base = monthly_food_baseline[f].max(0.0);
        let fresh = rural_food_out[f].min(prov_output[f]).max(0.0);
        let cap = (base * 4.5).max(0.5);
        if fresh > base {
            let excess = fresh - base;
            let room = (cap - farm_reserve[f]).max(0.0);
            let deposit = (excess * 0.60).min(room).min(prov_output[f]);
            farm_reserve[f] += deposit;
            prov_output[f] -= deposit;
        } else if fresh < base && farm_reserve[f] > EPS {
            let gap = base - fresh;
            let release = gap.min(farm_reserve[f]);
            farm_reserve[f] -= release;
            prov_output[f] += release;
        }
    }
}

/// Monthly consumption budget per class (`Budget_c = Wealth_c * (mu_c / 12) * ultra_rich_mult`,
/// MT Report 02 §5.1).
#[inline]
pub fn calc_monthly_class_budgets(
    pop: &[f64; NUM_CLASSES],
    wealth: &[f64; NUM_CLASSES],
) -> [f64; NUM_CLASSES] {
    let mut budgets = [0.0f64; NUM_CLASSES];
    for c in 0..NUM_CLASSES {
        let w = wealth[c].max(0.0);
        let p = pop[c].max(0.0);
        if w <= EPS || p <= EPS {
            continue;
        }
        let wpc = w / p;
        let rich_mult = if wpc >= 4000.0 {
            (wpc / 4000.0).min(3.0)
        } else {
            1.0
        };
        budgets[c] = (w * (CLASS_PROPENSITY_ANNUAL[c] / 12.0) * rich_mult).min(w * 0.50);
    }
    budgets
}

/// Output of provincial Batch 0 (`DirectBuy` local self-consumption).
#[derive(Debug, Clone, Copy, Default)]
pub struct DirectBuyResult {
    /// DirectBuy utility fulfillment ratios for `[Food, Salt, Fiber, Fuel]` per class.
    pub direct_fill: [[f64; 4]; NUM_CLASSES],
    /// Cash paid by classes directly to provincial rural producers per good (`0..9`).
    pub rural_cash_by_good: [f64; 9],
    /// Total cash spent per class during DirectBuy.
    pub class_spent: [f64; NUM_CLASSES],
}

const WORKER_DB_PRICES: [f64; 9] = {
    let mut a = [0.5f64; 9];
    let mut g = 0;
    while g < 9 {
        let p = GOOD_SPECS[g].direct_buy_price;
        a[g] = if p > 0.5 { p } else { 0.5 };
        g += 1;
    }
    a
};

#[inline(always)]
fn db_fast_single(
    good_id: usize,
    util_per_unit: f64,
    req_util: f64,
    budget: f64,
    db_pool: &mut [f64; 9],
    prices: &[f64; 9],
    rural_cash: &mut [f64; 9],
) -> (f64, f64) {
    let stock = db_pool[good_id];
    if stock <= EPS {
        return (0.0, 0.0);
    }
    let p = prices[good_id];
    let u_stock = stock * util_per_unit;
    let u_bud = budget * util_per_unit / p;
    let u_got = req_util.min(u_stock).min(u_bud);
    if u_got <= EPS {
        return (0.0, 0.0);
    }
    let qty = (u_got / util_per_unit).min(stock);
    let cost = qty * p;
    db_pool[good_id] = (stock - qty).max(0.0);
    rural_cash[good_id] += cost;
    (qty * util_per_unit, cost)
}

/// Ultra-fast 2-or-3-good damped cheapest-first DirectBuy cascade on stack scalars
/// (100% identical math to `substitute_buy_direct_0_9`, zero `[Candidate; 7]` setup!).
#[allow(clippy::too_many_arguments)]
fn db_fast_3(
    ids: [usize; 3],
    utils: [f64; 3],
    req_util: f64,
    budget: f64,
    db_pool: &mut [f64; 9],
    prices: &[f64; 9],
    rural_cash: &mut [f64; 9],
) -> (f64, f64) {
    // Pack active candidates (at most 3)
    let mut g = [0usize; 3];
    let mut u = [0.0f64; 3];
    let mut p = [0.0f64; 3];
    let mut up = [0.0f64; 3];
    let mut n = 0usize;
    for k in 0..3 {
        let id = ids[k];
        if db_pool[id] > EPS {
            let pk = prices[id];
            let uk = utils[k];
            g[n] = id;
            u[n] = uk;
            p[n] = pk;
            up[n] = pk / uk;
            n += 1;
        }
    }
    if n == 0 {
        return (0.0, 0.0);
    }
    if n == 1 {
        return db_fast_single(g[0], u[0], req_util, budget, db_pool, prices, rural_cash);
    }
    // Optimal 3-element sorting network by `(up, g)`
    macro_rules! cmp_swap {
        ($a:expr, $b:expr) => {
            if up[$b] < up[$a] || (up[$b] == up[$a] && g[$b] < g[$a]) {
                g.swap($a, $b);
                u.swap($a, $b);
                p.swap($a, $b);
                up.swap($a, $b);
            }
        };
    }
    cmp_swap!(0, 1);
    if n == 3 {
        cmp_swap!(1, 2);
        cmp_swap!(0, 1);
    }

    let mut rem_u = req_util;
    let mut rem_b = budget;
    let mut tot_u = 0.0;
    let mut tot_s = 0.0;

    for _pass in 0..3 {
        if rem_u <= EPS || rem_b <= EPS {
            break;
        }
        // Find cheapest still-stocked band
        let mut bi = [0usize; 3];
        let mut blen = 0usize;
        let mut p_min = 0.0;
        let mut p_cap = 0.0;
        for k in 0..n {
            if db_pool[g[k]] <= EPS {
                continue;
            }
            if blen == 0 {
                p_min = up[k];
                p_cap = p_min * (1.0 + DEFAULT_BAND_DELTA);
                bi[0] = k;
                blen = 1;
            } else if up[k] <= p_cap {
                bi[blen] = k;
                blen += 1;
            } else {
                break;
            }
        }
        if blen == 0 {
            break;
        }
        if blen == 1 {
            let k = bi[0];
            let id = g[k];
            let s = db_pool[id];
            let u_got = rem_u.min(s * u[k]).min(rem_b / up[k]);
            if u_got <= EPS {
                break;
            }
            let qty = (u_got / u[k]).min(s);
            let cost = qty * p[k];
            db_pool[id] = (s - qty).max(0.0);
            if db_pool[id] <= EPS * qty.max(1.0) {
                db_pool[id] = 0.0;
            }
            rural_cash[id] += cost;
            tot_u += qty * u[k];
            tot_s += cost;
            rem_u = (req_util - tot_u).max(0.0);
            rem_b = (budget - tot_s).max(0.0);
            continue;
        }
        let mut w = [0.0f64; 3];
        let mut w_sum = 0.0;
        for j in 0..blen {
            let r = p_min / up[bi[j]];
            let r2 = r * r;
            let r4 = r2 * r2;
            let wj = r4 * r4; // gamma == 8.0 exact!
            w[j] = wj;
            w_sum += wj;
        }
        let inv_w = 1.0 / w_sum;
        let mut bup = 0.0;
        let mut u_stk_min = f64::INFINITY;
        for j in 0..blen {
            w[j] *= inv_w;
            let k = bi[j];
            bup += w[j] * up[k];
            if w[j] > EPS {
                let us = (db_pool[g[k]] * u[k]) / w[j];
                if us < u_stk_min {
                    u_stk_min = us;
                }
            }
        }
        let u_bud = rem_b / bup;
        let u_pass = rem_u.min(u_bud).min(u_stk_min);
        if u_pass <= EPS {
            break;
        }
        let hit_bud = u_bud <= rem_u && u_bud <= u_stk_min;
        let hit_dem = !hit_bud && rem_u <= u_stk_min;
        let mut dq = [0.0f64; 3];
        let mut pc = 0.0;
        let mut pu = 0.0;
        for j in 0..blen {
            let k = bi[j];
            let s = db_pool[g[k]];
            let q = ((u_pass * w[j]) / u[k]).min(s);
            dq[j] = q;
            pc += q * p[k];
            pu += q * u[k];
        }
        let mut sc = 1.0f64;
        if pc > rem_b && pc > 0.0 {
            sc = sc.min(rem_b / pc);
        }
        if pu > rem_u && pu > 0.0 {
            sc = sc.min(rem_u / pu);
        }
        for j in 0..blen {
            let k = bi[j];
            let id = g[k];
            let q = (dq[j] * sc).min(db_pool[id]).max(0.0);
            db_pool[id] = (db_pool[id] - q).max(0.0);
            if !hit_bud && !hit_dem && sc == 1.0 && db_pool[id] <= EPS * q.max(1.0) {
                db_pool[id] = 0.0;
            }
            let cost = q * p[k];
            rural_cash[id] += cost;
            tot_s += cost;
            tot_u += q * u[k];
        }
        rem_u = (req_util - tot_u).max(0.0);
        rem_b = (budget - tot_s).max(0.0);
        if hit_bud || hit_dem {
            break;
        }
    }
    (tot_u, tot_s)
}

#[allow(clippy::too_many_arguments)]
#[inline(always)]
fn db_buy_group(
    gi: usize,
    grp: SubGroup,
    req: f64,
    budget: f64,
    db_pool: &mut [f64; 9],
    prices: &[f64; 9],
    lhma: f64,
    rural_cash: &mut [f64; 9],
) -> (f64, f64) {
    match gi {
        1 => db_fast_single(3, 1.0, req, budget, db_pool, prices, rural_cash),
        3 => {
            if db_pool[8] <= EPS {
                db_fast_single(7, 1.0, req, budget, db_pool, prices, rural_cash)
            } else if db_pool[7] <= EPS {
                db_fast_single(8, 1.8, req, budget, db_pool, prices, rural_cash)
            } else {
                substitute_buy_direct_0_9(
                    grp,
                    req,
                    budget,
                    db_pool,
                    prices,
                    lhma,
                    DEFAULT_BAND_DELTA,
                    DEFAULT_BAND_GAMMA,
                    rural_cash,
                )
            }
        }
        0 => db_fast_3([0, 1, 2], [1.0, 1.0, 1.0], req, budget, db_pool, prices, rural_cash),
        _ => {
            let fur_u = if lhma <= 1.0 {
                0.90
            } else if lhma >= 1.8 {
                1.50
            } else {
                0.90 + 0.60 * ((lhma - 1.0) / 0.8)
            };
            db_fast_3([4, 5, 6], [1.0, 1.0, fur_u], req, budget, db_pool, prices, rural_cash)
        }
    }
}

/// Batch 0 — Provincial `DirectBuy` local self-consumption (`Food, Salt, Fiber, Fuel`).
///
/// - Enforces mandatory 5% market floor (`DIRECT_BUY_MARKET_FLOOR`): at most 95% of
///   provincial fresh (+ granary-released) supply of goods `0..=8` may be direct-bought.
/// - **Priority 1**: Elites (`NO`, `CL`) at `min(direct_buy_price, sector_price)` using
///   at most 65% of monthly budget.
/// - **Priority 2**: Rural producers (`SF`, `NM`) at fixed `direct_buy_price`.
/// - Uses `substitute_buy` within each of `[Food, Salt, Fiber, Fuel]` so even local
///   DirectBuy prefers the cheapest substitute!
/// - Strictly conserves both goods (deducted from `prov_supply`) and money (deducted
///   from `class_wealth` and recorded identically in `rural_cash_by_good`).
#[allow(clippy::too_many_arguments)]
pub fn run_province_direct_buy(
    geo: &ProvGeo,
    pop: &[f64; NUM_CLASSES],
    class_wealth: &mut [f64; NUM_CLASSES],
    class_budget_rem: &mut [f64; NUM_CLASSES],
    prov_supply: &mut [f64; NUM_MT_GOODS],
    sector_prices: &[f64; NUM_MT_GOODS],
    no_rural_scalar: f64,
    cl_pow_0_to_1: f64,
    tr_pow_0_to_1: f64,
) -> DirectBuyResult {
    let mut res = DirectBuyResult::default();
    const DB_GROUPS: [SubGroup; 4] = [
        SubGroup::Food,
        SubGroup::Salt,
        SubGroup::Fiber,
        SubGroup::Fuel,
    ];

    // Copy 95% of local rural supply (goods 0..=8) into direct-buy pool, leaving >= 5% for market.
    let mut db_pool = [0.0f64; 9];
    let mut initial_pool = [0.0f64; 9];
    let mut any_pool = false;
    for g in 0..9 {
        if prov_supply[g] > EPS && GOOD_SPECS[g].direct_buy_price > 0.0 {
            let cap = prov_supply[g] * (1.0 - DIRECT_BUY_MARKET_FLOOR);
            db_pool[g] = cap;
            initial_pool[g] = cap;
            any_pool = true;
        }
    }
    if !any_pool {
        return res;
    }
    let grp_has = [
        db_pool[0] + db_pool[1] + db_pool[2] > EPS,
        db_pool[3] > EPS,
        db_pool[4] + db_pool[5] + db_pool[6] > EPS,
        db_pool[7] + db_pool[8] > EPS,
    ];

    let mut elite_prices = [0.0f64; 9];
    for g in 0..9 {
        elite_prices[g] = WORKER_DB_PRICES[g].min(sector_prices[g].max(0.5));
    }

    let fiber_clim = (1.0 + 0.5 * (geo.lhma - 1.0)).clamp(0.5, 2.5);
    let fuel_clim = geo.lhma.clamp(0.4, 3.0);
    let group_clim = [1.0, 1.0, fiber_clim, fuel_clim];
    const INV12: f64 = 1.0 / 12.0;

    // Priority 1: Elites (NO, CL)
    let elite_specs = [
        (CLASS_NO, no_rural_scalar.clamp(0.05, 1.0), 1.5),
        (
            CLASS_CL,
            (0.666 * cl_pow_0_to_1 * cl_pow_0_to_1 + 0.333 * cl_pow_0_to_1).clamp(0.05, 1.0),
            1.2,
        ),
    ];
    for (c, power_share, food_mult) in elite_specs {
        let p = pop[c];
        if p <= EPS || class_budget_rem[c] <= EPS {
            continue;
        }
        let mut budget_left = (class_budget_rem[c] * 0.65).min(class_wealth[c].max(0.0));
        let pm = p * INV12;
        for (gi, &grp) in DB_GROUPS.iter().enumerate() {
            if !grp_has[gi] || budget_left <= EPS {
                continue;
            }
            let mult = if gi == 0 { food_mult } else { 1.0 };
            let full_need = pm * BASE_DEMAND_PER_K[gi] * group_clim[gi];
            let req = full_need * power_share * mult;
            if req <= EPS {
                continue;
            }
            let (fulfilled_util, spent) = db_buy_group(
                gi,
                grp,
                req,
                budget_left,
                &mut db_pool,
                &elite_prices,
                geo.lhma,
                &mut res.rural_cash_by_good,
            );
            if spent > 0.0 {
                budget_left = (budget_left - spent).max(0.0);
                class_wealth[c] -= spent;
                class_budget_rem[c] = (class_budget_rem[c] - spent).max(0.0);
                res.class_spent[c] += spent;
            }
            if full_need > EPS {
                res.direct_fill[c][gi] = (fulfilled_util / full_need).clamp(0.0, 2.0);
            }
        }
    }

    // Priority 2: Producers (SF, NM)
    let sf_ratios = [0.85, 0.20, 0.65, 0.65];
    let nm_ratios = [
        1.0 + 0.6 * tr_pow_0_to_1,
        1.0 + 0.3 * tr_pow_0_to_1,
        1.0 + 0.5 * tr_pow_0_to_1,
        1.0 + 0.5 * tr_pow_0_to_1,
    ];
    for (c, ratios) in [(CLASS_SF, sf_ratios), (CLASS_NM, nm_ratios)] {
        let p = pop[c];
        if p <= EPS || class_budget_rem[c] <= EPS {
            continue;
        }
        let pm = p * INV12;
        for (gi, &grp) in DB_GROUPS.iter().enumerate() {
            if !grp_has[gi] {
                continue;
            }
            let avail_b = class_budget_rem[c].min(class_wealth[c].max(0.0));
            if avail_b <= EPS {
                break;
            }
            let full_need = pm * BASE_DEMAND_PER_K[gi] * group_clim[gi];
            let req = full_need * ratios[gi];
            if req <= EPS {
                continue;
            }
            let (fulfilled_util, spent) = db_buy_group(
                gi,
                grp,
                req,
                avail_b,
                &mut db_pool,
                &WORKER_DB_PRICES,
                geo.lhma,
                &mut res.rural_cash_by_good,
            );
            if spent > 0.0 {
                class_wealth[c] -= spent;
                class_budget_rem[c] = (class_budget_rem[c] - spent).max(0.0);
                res.class_spent[c] += spent;
            }
            if full_need > EPS {
                res.direct_fill[c][gi] = (fulfilled_util / full_need).clamp(0.0, 2.0);
            }
        }
    }

    // Subtract exact total DirectBuy physical consumption from `prov_supply`.
    for g in 0..9 {
        let used = (initial_pool[g] - db_pool[g]).max(0.0);
        prov_supply[g] = (prov_supply[g] - used).max(0.0);
    }

    res
}

/// Per-province demand & budget packet submitted to the sector's 3 layered market batches.
/// Purely stack/SoA data; order-invariant when aggregated across a sector.
#[derive(Debug, Clone, Copy)]
pub struct ProvMarketOrder {
    pub prov_idx: usize,
    /// Batch 1 (Survival Step 1): requested utility for `[Food, Salt, Fiber, Fuel]` per class.
    pub b1_util: [[f64; 4]; NUM_CLASSES],
    /// Batch 1 allocated budget per class per group.
    pub b1_budget: [[f64; 4]; NUM_CLASSES],
    /// Batch 2a (Production inputs + property/infra/Garrison maintenance) across all 16 SubGroups.
    pub b2_prod_util: [f64; NUM_SUB_GROUPS],
    pub b2_prod_budget: [f64; NUM_SUB_GROUPS],
    /// Batch 2b (Consumer Step 2–5 Comfort/Food/Life) per class across `0..13` SubGroups.
    pub b2_cons_util: [[f64; 13]; NUM_CLASSES],
    pub b2_cons_budget: [[f64; 13]; NUM_CLASSES],
    /// Batch 3 (Consumer Step 6–8 Luxury + independent Knowledge budget) per class across `0..14`.
    pub b3_cons_util: [[f64; 14]; NUM_CLASSES],
    pub b3_cons_budget: [[f64; 14]; NUM_CLASSES],
}

impl Default for ProvMarketOrder {
    fn default() -> Self {
        Self {
            prov_idx: 0,
            b1_util: [[0.0; 4]; NUM_CLASSES],
            b1_budget: [[0.0; 4]; NUM_CLASSES],
            b2_prod_util: [0.0; NUM_SUB_GROUPS],
            b2_prod_budget: [0.0; NUM_SUB_GROUPS],
            b2_cons_util: [[0.0; 13]; NUM_CLASSES],
            b2_cons_budget: [[0.0; 13]; NUM_CLASSES],
            b3_cons_util: [[0.0; 14]; NUM_CLASSES],
            b3_cons_budget: [[0.0; 14]; NUM_CLASSES],
        }
    }
}

/// Precompute sector-level reference utility prices once per sector (eliminating
/// ~90,000 redundant per-province `group_ref_util_price` calls per month).
pub fn precompute_sector_ref_prices(
    sell_prices: &[f64; NUM_MT_GOODS],
    sector_avail_stock: &[f64; NUM_MT_GOODS],
    sector_lhma: f64,
) -> [f64; NUM_SUB_GROUPS] {
    let mut ref_p = [1.0f64; NUM_SUB_GROUPS];
    for g in 0..NUM_SUB_GROUPS {
        let grp = super::goods::ALL_SUB_GROUPS[g];
        ref_p[g] = group_ref_util_price(grp, sell_prices, sector_avail_stock, sector_lhma).max(0.5);
    }
    ref_p
}

/// Build one province's 8-step consumer demand & budget allocations (after DirectBuy)
/// into `order` for Batches 1, 2b, and 3 using precomputed sector `ref_p`. Zero heap allocations.
#[allow(clippy::too_many_arguments)]
pub fn build_consumer_orders(
    geo: &ProvGeo,
    pop: &[f64; NUM_CLASSES],
    budget_rem: &[f64; NUM_CLASSES],
    direct_fill: &[[f64; 4]; NUM_CLASSES],
    tr_pow_0_to_1: f64,
    ref_p: &[f64; NUM_SUB_GROUPS],
    order: &mut ProvMarketOrder,
) {

    let fiber_clim = (1.0 + 0.5 * (geo.lhma - 1.0)).clamp(0.5, 2.5);
    let fuel_clim = geo.lhma.clamp(0.4, 3.0);
    let tr_damp = ((125.0 - tr_pow_0_to_1 * 100.0) / 125.0).clamp(0.2, 1.0);
    let naval_geo = if geo.coastal {
        1.0
    } else if geo.river_factor >= 0.30 {
        0.15
    } else {
        0.0
    };

    for c in 0..NUM_CLASSES {
        let p = pop[c].max(0.0);
        let mut b_left = budget_rem[c].max(0.0);
        if p <= EPS || b_left <= EPS {
            continue;
        }

        // Per-group monthly base utility need for this class
        let mut base = [0.0f64; 14];
        base[SubGroup::Food as usize] = (p * BASE_DEMAND_PER_K[0]) / 12.0;
        base[SubGroup::Salt as usize] = (p * BASE_DEMAND_PER_K[1]) / 12.0;
        base[SubGroup::Fiber as usize] = (p * BASE_DEMAND_PER_K[2] * fiber_clim) / 12.0;
        base[SubGroup::Fuel as usize] = (p * BASE_DEMAND_PER_K[3] * fuel_clim) / 12.0;

        let high_mod = if matches!(c, CLASS_SF | CLASS_NO | CLASS_CL) {
            tr_damp
        } else {
            1.0
        };
        let is_nm = c == CLASS_NM;

        base[SubGroup::ComfortCloth as usize] = (p * BASE_DEMAND_PER_K[4] * high_mod) / 12.0;
        base[SubGroup::Drink as usize] = (p * BASE_DEMAND_PER_K[5] * high_mod) / 12.0;
        base[SubGroup::Timber as usize] = (p * BASE_DEMAND_PER_K[6] * high_mod) / 12.0;
        base[SubGroup::Metal as usize] = (p * BASE_DEMAND_PER_K[7] * high_mod) / 12.0;
        base[SubGroup::PaperGlass as usize] = (p * BASE_DEMAND_PER_K[8] * high_mod) / 12.0;
        let naval_c = match c {
            CLASS_NM => 0.0,
            CLASS_SF => 0.40,
            CLASS_NO => 0.50,
            CLASS_CL => 0.10,
            _ => 1.0,
        };
        base[SubGroup::Naval as usize] = (p * BASE_DEMAND_PER_K[9] * naval_geo * naval_c) / 12.0;

        if !is_nm {
            base[SubGroup::LuxCraft as usize] = (p * BASE_DEMAND_PER_K[10] * high_mod) / 12.0;
            base[SubGroup::LuxExotic as usize] = (p * BASE_DEMAND_PER_K[11] * high_mod) / 12.0;
            let ind_c = if c == CLASS_SF { 0.10 } else { 1.0 };
            base[SubGroup::Industrial as usize] =
                (p * BASE_DEMAND_PER_K[12] * high_mod * ind_c) / 12.0;
        }
        base[SubGroup::Knowledge as usize] =
            (p * BASE_DEMAND_PER_K[13] * KNOWLEDGE_CLASS_MULT[c]) / 12.0;

        // Reserve small independent Knowledge budget (MT: 0.5%/yr of wealth -> ~4% of monthly budget)
        let know_need = base[SubGroup::Knowledge as usize];
        if know_need > EPS {
            let p_k = ref_p[SubGroup::Knowledge as usize];
            let p_scale = if p_k >= 10.0 { 10.0 / p_k } else { 1.0 };
            let know_b = (b_left * 0.05 * p_scale).min(know_need * 2.0 * p_k);
            if know_b > EPS {
                order.b3_cons_util[c][SubGroup::Knowledge as usize] += know_need.min(know_b / p_k);
                order.b3_cons_budget[c][SubGroup::Knowledge as usize] += know_b;
                b_left = (b_left - know_b).max(0.0);
            }
        }

        // Step 1 (Batch 1 — Survival: Food + Life only, subtracting DirectBuy already satisfied)
        let mut s1_cost = 0.0;
        let mut s1_u = [0.0f64; 4];
        for gi in 0..4 {
            let mult = if gi == 0 {
                STEP_LAYER_MULT[c][0]
            } else {
                STEP_LAYER_MULT[c][1]
            };
            let rem_factor = (1.0 - direct_fill[c][gi]).max(0.0);
            s1_u[gi] = base[gi] * mult * rem_factor;
            s1_cost += s1_u[gi] * ref_p[gi];
        }
        if s1_cost > EPS && b_left > EPS {
            let ratio = (b_left / s1_cost).min(1.0);
            for gi in 0..4 {
                let u = s1_u[gi] * ratio;
                let cost = u * ref_p[gi];
                order.b1_util[c][gi] += u;
                order.b1_budget[c][gi] += cost;
            }
            b_left = (b_left - s1_cost * ratio).max(0.0);
            if ratio < 1.0 - 1e-9 {
                continue; // Poor class exhausted budget at Step 1
            }
        }

        // Steps 2..=5 (Batch 2b — collapsed single pass, mathematically identical to 4 steps!)
        let mut st25_cost = 0.0;
        let mut st25_u = [0.0f64; 13];
        for gi in 0..13 {
            let layer = if gi == 0 {
                0
            } else if gi <= 3 {
                1
            } else if gi <= 9 {
                2
            } else {
                3
            };
            st25_u[gi] = base[gi] * STEP_LAYER_MULT[c][layer] * 0.25;
            st25_cost += st25_u[gi] * ref_p[gi];
        }
        if st25_cost > EPS && b_left > EPS {
            let steps_aff = (b_left / st25_cost).min(4.0);
            for gi in 0..13 {
                let u = st25_u[gi] * steps_aff;
                order.b2_cons_util[c][gi] += u;
                order.b2_cons_budget[c][gi] += u * ref_p[gi];
            }
            b_left = (b_left - st25_cost * steps_aff).max(0.0);
            if steps_aff < 4.0 - 1e-9 || b_left <= EPS {
                continue;
            }
        } else {
            continue;
        }

        // Steps 6..=8 (Batch 3 — collapsed single pass, mathematically identical to 3 steps!)
        let mut st68_cost = 0.0;
        let mut st68_u = [0.0f64; 13];
        for gi in 4..13 {
            let layer = if gi <= 9 { 2 } else { 3 };
            st68_u[gi] = base[gi] * STEP_LAYER_MULT[c][layer] * 0.25;
            st68_cost += st68_u[gi] * ref_p[gi];
        }
        if st68_cost > EPS && b_left > EPS {
            let steps_aff = (b_left / st68_cost).min(3.0);
            for gi in 4..13 {
                let u = st68_u[gi] * steps_aff;
                order.b3_cons_util[c][gi] += u;
                order.b3_cons_budget[c][gi] += u * ref_p[gi];
            }
        }
    }
}

#[inline]
pub fn sell_price_101(sector_prices: &[f64; NUM_MT_GOODS]) -> [f64; NUM_MT_GOODS] {
    let mut out = [0.0f64; NUM_MT_GOODS];
    for g in 0..NUM_MT_GOODS {
        out[g] = sector_prices[g].max(0.5) * 1.01;
    }
    out
}

/// Result of one sector's 3-batch layered local market clearing (`M5`).
#[derive(Debug, Clone, Copy)]
pub struct SectorClearResult {
    /// Batch 1 fill ratio per survival group `[Food, Salt, Fiber, Fuel]`.
    pub b1_fill: [f64; 4],
    /// Batch 2 fill ratio per substitution group (`0..16`, shared by prod/maint & comfort).
    pub b2_fill: [f64; NUM_SUB_GROUPS],
    /// Batch 3 fill ratio per substitution group (`0..14`).
    pub b3_fill: [f64; 14],
    /// Total cash received by sector merchants from Batch 1–3 sales (at 101% sector price).
    pub merchant_sales_cash: f64,
    /// Total physical goods sold out of sector stockpile this month.
    pub stock_out: [f64; NUM_MT_GOODS],
    /// True unmet utility attributed to individual goods for inter-sector trade & pricing.
    pub unmet_bid: [f64; NUM_MT_GOODS],
    /// Total cash spent per participant batch ratio `(b1_cost_ratio, b2_cost_ratio, b3_cost_ratio)`.
    pub b1_spend_ratio: [f64; 4],
    pub b2_spend_ratio: [f64; NUM_SUB_GROUPS],
    pub b3_spend_ratio: [f64; 14],
}

impl Default for SectorClearResult {
    fn default() -> Self {
        Self {
            b1_fill: [1.0; 4],
            b2_fill: [1.0; NUM_SUB_GROUPS],
            b3_fill: [1.0; 14],
            merchant_sales_cash: 0.0,
            stock_out: [0.0; NUM_MT_GOODS],
            unmet_bid: [0.0; NUM_MT_GOODS],
            b1_spend_ratio: [0.0; 4],
            b2_spend_ratio: [0.0; NUM_SUB_GROUPS],
            b3_spend_ratio: [0.0; 14],
        }
    }
}

/// Sector-level pre-aggregated batch totals for ultra-fast zero-copy clearing.
#[derive(Debug, Clone, Copy, Default)]
pub struct SectorBatchAgg {
    pub b1_req: [f64; 4],
    pub b1_bud: [f64; 4],
    pub b2_req: [f64; NUM_SUB_GROUPS],
    pub b2_bud: [f64; NUM_SUB_GROUPS],
    pub b3_req: [f64; 14],
    pub b3_bud: [f64; 14],
    // Factored sector-wide scalars expanded once per sector via `finalize_consumer_agg`
    pub sec_comf2: f64,
    pub sec_lux2: f64,
    pub sec_comf3: f64,
    pub sec_lux3: f64,
}

impl SectorBatchAgg {
    /// Expand factored `sec_comf2/3` (`gi=4..9`) and `sec_lux2/3` (`gi=10..12`) into `b2/b3`
    /// once per sector (mathematically identical to per-province accumulation, 5x faster!).
    #[inline]
    pub fn finalize_consumer_agg(&mut self, ref_p: &[f64; NUM_SUB_GROUPS]) {
        if self.sec_comf2 > 0.0 {
            for gi in 4..9 {
                let u = self.sec_comf2 * BASE_DEMAND_PER_K[gi];
                self.b2_req[gi] += u;
                self.b2_bud[gi] += u * ref_p[gi];
            }
        }
        if self.sec_lux2 > 0.0 {
            for gi in 10..12 {
                let u = self.sec_lux2 * BASE_DEMAND_PER_K[gi];
                self.b2_req[gi] += u;
                self.b2_bud[gi] += u * ref_p[gi];
            }
        }
        if self.sec_comf3 > 0.0 {
            for gi in 4..9 {
                let u = self.sec_comf3 * BASE_DEMAND_PER_K[gi];
                self.b3_req[gi] += u;
                self.b3_bud[gi] += u * ref_p[gi];
            }
        }
        if self.sec_lux3 > 0.0 {
            for gi in 10..12 {
                let u = self.sec_lux3 * BASE_DEMAND_PER_K[gi];
                self.b3_req[gi] += u;
                self.b3_bud[gi] += u * ref_p[gi];
            }
        }
    }
}

/// Ultra-compact per-province settlement packet (~800B vs 2,100B) using exact algebraic
/// factoring of Comfort (`4..9`) & Luxury (`10..12`) across Batches 2 & 3.
#[derive(Debug, Clone, Copy)]
pub struct ProvBudgetCompact {
    pub prov_idx: usize,
    pub b1_mask: u8,
    pub b2_mask: u8,
    pub b3_mask: u8,
    pub b3k_mask: u8,
    pub b1_budget: [[f64; 4]; NUM_CLASSES],
    pub b2_s03: [[f64; 4]; NUM_CLASSES],
    pub b2_k_comf: [f64; NUM_CLASSES],
    pub b2_b_nav: [f64; NUM_CLASSES],
    pub b2_k_lux: [f64; NUM_CLASSES],
    pub b2_b_ind: [f64; NUM_CLASSES],
    pub b3_scale: [f64; NUM_CLASSES],
    pub b3_know: [f64; NUM_CLASSES],
    pub b2_prod_budget: [f64; NUM_SUB_GROUPS],
}

impl Default for ProvBudgetCompact {
    fn default() -> Self {
        Self {
            prov_idx: 0,
            b1_mask: 0,
            b2_mask: 0,
            b3_mask: 0,
            b3k_mask: 0,
            b1_budget: [[0.0; 4]; NUM_CLASSES],
            b2_s03: [[0.0; 4]; NUM_CLASSES],
            b2_k_comf: [0.0; NUM_CLASSES],
            b2_b_nav: [0.0; NUM_CLASSES],
            b2_k_lux: [0.0; NUM_CLASSES],
            b2_b_ind: [0.0; NUM_CLASSES],
            b3_scale: [0.0; NUM_CLASSES],
            b3_know: [0.0; NUM_CLASSES],
            b2_prod_budget: [0.0; NUM_SUB_GROUPS],
        }
    }
}

/// Ultra-fast algebraically-factored consumer order builder accumulating directly into
/// `agg: &mut SectorBatchAgg` with precomputed sector constants `p_comf_4_9` & `p_lux_10_11`.
#[allow(clippy::too_many_arguments)]
pub fn build_consumer_orders_compact(
    geo: &ProvGeo,
    pop: &[f64; NUM_CLASSES],
    budget_rem: &[f64; NUM_CLASSES],
    direct_fill: &[[f64; 4]; NUM_CLASSES],
    tr_pow_0_to_1: f64,
    ref_p: &[f64; NUM_SUB_GROUPS],
    p_comf_4_9: f64,
    p_lux_10_11: f64,
    agg: &mut SectorBatchAgg,
    out: &mut ProvBudgetCompact,
) {
    let fiber_clim = (1.0 + 0.5 * (geo.lhma - 1.0)).clamp(0.5, 2.5);
    let fuel_clim = geo.lhma.clamp(0.4, 3.0);
    let tr_damp = ((125.0 - tr_pow_0_to_1 * 100.0) / 125.0).clamp(0.2, 1.0);
    let naval_geo = if geo.coastal {
        1.0
    } else if geo.river_factor >= 0.30 {
        0.15
    } else {
        0.0
    };
    const INV12: f64 = 1.0 / 12.0;

    let mut b1_m = 0u8;
    let mut b2_m = 0u8;
    let mut b3_m = 0u8;
    let mut b3k_m = 0u8;

    let pk = ref_p[13];
    let pk_scale = if pk >= 10.0 { 10.0 / pk } else { 1.0 };

    for c in 0..NUM_CLASSES {
        let p = pop[c];
        let mut b_left = budget_rem[c];
        if p <= EPS || b_left <= EPS {
            continue;
        }
        let bit = 1u8 << c;
        let pm = p * INV12;
        let b0 = pm * BASE_DEMAND_PER_K[0];
        let b1 = pm * BASE_DEMAND_PER_K[1];
        let b2 = pm * BASE_DEMAND_PER_K[2] * fiber_clim;
        let b3 = pm * BASE_DEMAND_PER_K[3] * fuel_clim;

        // Independent Knowledge budget
        let know_u = pm * BASE_DEMAND_PER_K[13] * KNOWLEDGE_CLASS_MULT[c];
        if know_u > EPS {
            let kb = (b_left * 0.05 * pk_scale).min(know_u * 2.0 * pk);
            if kb > EPS {
                agg.b3_req[13] += know_u.min(kb / pk);
                agg.b3_bud[13] += kb;
                out.b3_know[c] = kb;
                b3k_m |= bit;
                b_left = (b_left - kb).max(0.0);
            }
        }

        // Batch 1: Step 1 Survival
        let m0 = STEP_LAYER_MULT[c][0];
        let m1 = STEP_LAYER_MULT[c][1];
        let s1_u0 = b0 * m0 * (1.0 - direct_fill[c][0]).max(0.0);
        let s1_u1 = b1 * m1 * (1.0 - direct_fill[c][1]).max(0.0);
        let s1_u2 = b2 * m1 * (1.0 - direct_fill[c][2]).max(0.0);
        let s1_u3 = b3 * m1 * (1.0 - direct_fill[c][3]).max(0.0);
        let s1_cost = s1_u0 * ref_p[0] + s1_u1 * ref_p[1] + s1_u2 * ref_p[2] + s1_u3 * ref_p[3];
        if s1_cost > EPS && b_left > EPS {
            let ratio = (b_left / s1_cost).min(1.0);
            let u0 = s1_u0 * ratio;
            let u1 = s1_u1 * ratio;
            let u2 = s1_u2 * ratio;
            let u3 = s1_u3 * ratio;
            let c0 = u0 * ref_p[0];
            let c1 = u1 * ref_p[1];
            let c2 = u2 * ref_p[2];
            let c3 = u3 * ref_p[3];
            agg.b1_req[0] += u0;
            agg.b1_req[1] += u1;
            agg.b1_req[2] += u2;
            agg.b1_req[3] += u3;
            agg.b1_bud[0] += c0;
            agg.b1_bud[1] += c1;
            agg.b1_bud[2] += c2;
            agg.b1_bud[3] += c3;
            out.b1_budget[c] = [c0, c1, c2, c3];
            b1_m |= bit;
            b_left = (b_left - s1_cost * ratio).max(0.0);
            if ratio < 1.0 - 1e-9 || b_left <= EPS {
                continue;
            }
        }

        // Batch 2b: Steps 2..=5 algebraically factored
        let high_mod = if matches!(c, CLASS_SF | CLASS_NO | CLASS_CL) {
            tr_damp
        } else {
            1.0
        };
        let pm_h = pm * high_mod;
        let m2 = STEP_LAYER_MULT[c][2];
        let m3 = STEP_LAYER_MULT[c][3];

        let u0 = b0 * m0 * 0.25;
        let u1 = b1 * m1 * 0.25;
        let u2 = b2 * m1 * 0.25;
        let u3 = b3 * m1 * 0.25;
        let k_comf = pm_h * m2 * 0.25;
        let naval_c = match c {
            CLASS_NM => 0.0,
            CLASS_SF => 0.40,
            CLASS_NO => 0.50,
            CLASS_CL => 0.10,
            _ => 1.0,
        };
        let u_nav = pm * BASE_DEMAND_PER_K[9] * naval_geo * naval_c * m2 * 0.25;
        let (k_lux, u_ind) = if c != CLASS_NM {
            let kl = pm_h * m3 * 0.25;
            let ui = kl * BASE_DEMAND_PER_K[12] * if c == CLASS_SF { 0.10 } else { 1.0 };
            (kl, ui)
        } else {
            (0.0, 0.0)
        };

        let cost_03 = u0 * ref_p[0] + u1 * ref_p[1] + u2 * ref_p[2] + u3 * ref_p[3];
        let cost_hi = k_comf * p_comf_4_9 + u_nav * ref_p[9] + k_lux * p_lux_10_11 + u_ind * ref_p[12];
        let st25_cost = cost_03 + cost_hi;

        if st25_cost > EPS && b_left > EPS {
            let sa = (b_left / st25_cost).min(4.0);
            let a0 = u0 * sa;
            let a1 = u1 * sa;
            let a2 = u2 * sa;
            let a3 = u3 * sa;
            agg.b2_req[0] += a0;
            agg.b2_req[1] += a1;
            agg.b2_req[2] += a2;
            agg.b2_req[3] += a3;
            let bc0 = a0 * ref_p[0];
            let bc1 = a1 * ref_p[1];
            let bc2 = a2 * ref_p[2];
            let bc3 = a3 * ref_p[3];
            agg.b2_bud[0] += bc0;
            agg.b2_bud[1] += bc1;
            agg.b2_bud[2] += bc2;
            agg.b2_bud[3] += bc3;
            out.b2_s03[c] = [bc0, bc1, bc2, bc3];

            let kc2 = k_comf * sa;
            let kl2 = k_lux * sa;
            let un2 = u_nav * sa;
            let ui2 = u_ind * sa;
            let bn2 = un2 * ref_p[9];
            let bi2 = ui2 * ref_p[12];
            agg.sec_comf2 += kc2;
            agg.sec_lux2 += kl2;
            agg.b2_req[9] += un2;
            agg.b2_bud[9] += bn2;
            agg.b2_req[12] += ui2;
            agg.b2_bud[12] += bi2;

            out.b2_k_comf[c] = kc2;
            out.b2_b_nav[c] = bn2;
            out.b2_k_lux[c] = kl2;
            out.b2_b_ind[c] = bi2;
            b2_m |= bit;

            b_left = (b_left - st25_cost * sa).max(0.0);
            if sa < 4.0 - 1e-9 || b_left <= EPS {
                continue;
            }
        } else {
            continue;
        }

        // Batch 3: Steps 6..=8 (Comfort + Luxury only; uses exact ratio against Batch 2!)
        if cost_hi > EPS && b_left > EPS {
            let sa3 = (b_left / cost_hi).min(3.0);
            agg.sec_comf3 += k_comf * sa3;
            agg.sec_lux3 += k_lux * sa3;
            let un3 = u_nav * sa3;
            let ui3 = u_ind * sa3;
            agg.b3_req[9] += un3;
            agg.b3_bud[9] += un3 * ref_p[9];
            agg.b3_req[12] += ui3;
            agg.b3_bud[12] += ui3 * ref_p[12];
            out.b3_scale[c] = sa3 * 0.25; // since sa == 4.0 when reaching Batch 3!
            b3_m |= bit;
        }
    }
    out.b1_mask = b1_m;
    out.b2_mask = b2_m;
    out.b3_mask = b3_m;
    out.b3k_mask = b3k_m;
}

/// Clear Batches 1, 2, 3 directly from a pre-aggregated [`SectorBatchAgg`].
pub fn clear_sector_from_agg(
    agg: &SectorBatchAgg,
    sector_stock: &mut [f64; NUM_MT_GOODS],
    sector_prices: &[f64; NUM_MT_GOODS],
    sector_lhma: f64,
) -> SectorClearResult {
    let mut res = SectorClearResult::default();
    let sell_p = sell_price_101(sector_prices);

    for gi in 0..4 {
        let grp = super::goods::ALL_SUB_GROUPS[gi];
        if agg.b1_req[gi] > EPS && agg.b1_bud[gi] > EPS {
            let cr = substitute_buy(
                grp,
                agg.b1_req[gi],
                agg.b1_bud[gi],
                sector_stock,
                &sell_p,
                sector_lhma,
                DEFAULT_BAND_DELTA,
                DEFAULT_BAND_GAMMA,
            );
            res.b1_fill[gi] = (cr.fulfilled_util / agg.b1_req[gi]).clamp(0.0, 1.0);
            res.b1_spend_ratio[gi] = (cr.spent / agg.b1_bud[gi]).clamp(0.0, 1.0);
            res.merchant_sales_cash += cr.spent;
            for &g in group_members(grp) {
                res.stock_out[g] += cr.bought_qty[g];
            }
            if cr.unmet_util > EPS {
                attribute_unmet_to_goods(grp, cr.unmet_util, sector_prices, sector_lhma, &mut res.unmet_bid);
            }
        }
    }
    for gi in 0..NUM_SUB_GROUPS {
        let grp = super::goods::ALL_SUB_GROUPS[gi];
        if agg.b2_req[gi] > EPS && agg.b2_bud[gi] > EPS {
            let cr = substitute_buy(
                grp,
                agg.b2_req[gi],
                agg.b2_bud[gi],
                sector_stock,
                &sell_p,
                sector_lhma,
                DEFAULT_BAND_DELTA,
                DEFAULT_BAND_GAMMA,
            );
            res.b2_fill[gi] = (cr.fulfilled_util / agg.b2_req[gi]).clamp(0.0, 1.0);
            res.b2_spend_ratio[gi] = (cr.spent / agg.b2_bud[gi]).clamp(0.0, 1.0);
            res.merchant_sales_cash += cr.spent;
            for &g in group_members(grp) {
                res.stock_out[g] += cr.bought_qty[g];
            }
            if cr.unmet_util > EPS {
                attribute_unmet_to_goods(grp, cr.unmet_util, sector_prices, sector_lhma, &mut res.unmet_bid);
            }
        }
    }
    for gi in 0..14 {
        let grp = super::goods::ALL_SUB_GROUPS[gi];
        if agg.b3_req[gi] > EPS && agg.b3_bud[gi] > EPS {
            let cr = substitute_buy(
                grp,
                agg.b3_req[gi],
                agg.b3_bud[gi],
                sector_stock,
                &sell_p,
                sector_lhma,
                DEFAULT_BAND_DELTA,
                DEFAULT_BAND_GAMMA,
            );
            res.b3_fill[gi] = (cr.fulfilled_util / agg.b3_req[gi]).clamp(0.0, 1.0);
            res.b3_spend_ratio[gi] = (cr.spent / agg.b3_bud[gi]).clamp(0.0, 1.0);
            res.merchant_sales_cash += cr.spent;
            for &g in group_members(grp) {
                res.stock_out[g] += cr.bought_qty[g];
            }
            if cr.unmet_util > EPS {
                attribute_unmet_to_goods(grp, cr.unmet_util, sector_prices, sector_lhma, &mut res.unmet_bid);
            }
        }
    }
    res
}

/// Clear Batches 1, 2, and 3 for one sector using **sector-level layered aggregation**
/// followed by `substitute_buy` (completely invariant to province iteration order!).
///
/// - `sector_stock` holds opening stockpile + fresh non-DirectBuy sector supply.
/// - Safe for 0-population / 0-supply sectors (RF1: zero NaN/Inf).
pub fn clear_sector_layered_batches(
    orders: &[ProvMarketOrder],
    sector_stock: &mut [f64; NUM_MT_GOODS],
    sector_prices: &[f64; NUM_MT_GOODS],
    sector_lhma: f64,
) -> SectorClearResult {
    let mut res = SectorClearResult::default();
    if orders.is_empty() {
        return res;
    }
    let sell_p = sell_price_101(sector_prices);

    // ----- Batch 1: Sector-wide Survival (Food, Salt, Fiber, Fuel) -----
    let mut b1_req = [0.0f64; 4];
    let mut b1_bud = [0.0f64; 4];
    for o in orders {
        for c in 0..NUM_CLASSES {
            for gi in 0..4 {
                b1_req[gi] += o.b1_util[c][gi].max(0.0);
                b1_bud[gi] += o.b1_budget[c][gi].max(0.0);
            }
        }
    }
    for gi in 0..4 {
        let grp = super::goods::ALL_SUB_GROUPS[gi];
        if b1_req[gi] > EPS && b1_bud[gi] > EPS {
            let cr = substitute_buy(
                grp,
                b1_req[gi],
                b1_bud[gi],
                sector_stock,
                &sell_p,
                sector_lhma,
                DEFAULT_BAND_DELTA,
                DEFAULT_BAND_GAMMA,
            );
            res.b1_fill[gi] = (cr.fulfilled_util / b1_req[gi]).clamp(0.0, 1.0);
            res.b1_spend_ratio[gi] = (cr.spent / b1_bud[gi]).clamp(0.0, 1.0);
            res.merchant_sales_cash += cr.spent;
            for &g in group_members(grp) {
                res.stock_out[g] += cr.bought_qty[g];
            }
            if cr.unmet_util > EPS {
                attribute_unmet_to_goods(
                    grp,
                    cr.unmet_util,
                    sector_prices,
                    sector_lhma,
                    &mut res.unmet_bid,
                );
            }
        }
    }

    // ----- Batch 2: Production Inputs, Maintenance, Garrison & Consumer Step 2–5 -----
    let mut b2_req = [0.0f64; NUM_SUB_GROUPS];
    let mut b2_bud = [0.0f64; NUM_SUB_GROUPS];
    for o in orders {
        for gi in 0..NUM_SUB_GROUPS {
            b2_req[gi] += o.b2_prod_util[gi].max(0.0);
            b2_bud[gi] += o.b2_prod_budget[gi].max(0.0);
        }
        for c in 0..NUM_CLASSES {
            for gi in 0..13 {
                b2_req[gi] += o.b2_cons_util[c][gi].max(0.0);
                b2_bud[gi] += o.b2_cons_budget[c][gi].max(0.0);
            }
        }
    }
    for gi in 0..NUM_SUB_GROUPS {
        let grp = super::goods::ALL_SUB_GROUPS[gi];
        if b2_req[gi] > EPS && b2_bud[gi] > EPS {
            let cr = substitute_buy(
                grp,
                b2_req[gi],
                b2_bud[gi],
                sector_stock,
                &sell_p,
                sector_lhma,
                DEFAULT_BAND_DELTA,
                DEFAULT_BAND_GAMMA,
            );
            res.b2_fill[gi] = (cr.fulfilled_util / b2_req[gi]).clamp(0.0, 1.0);
            res.b2_spend_ratio[gi] = (cr.spent / b2_bud[gi]).clamp(0.0, 1.0);
            res.merchant_sales_cash += cr.spent;
            for &g in group_members(grp) {
                res.stock_out[g] += cr.bought_qty[g];
            }
            if cr.unmet_util > EPS {
                attribute_unmet_to_goods(
                    grp,
                    cr.unmet_util,
                    sector_prices,
                    sector_lhma,
                    &mut res.unmet_bid,
                );
            }
        }
    }

    // ----- Batch 3: Rich Over-buy Step 6–8 & Independent Knowledge -----
    let mut b3_req = [0.0f64; 14];
    let mut b3_bud = [0.0f64; 14];
    for o in orders {
        for c in 0..NUM_CLASSES {
            for gi in 0..14 {
                b3_req[gi] += o.b3_cons_util[c][gi].max(0.0);
                b3_bud[gi] += o.b3_cons_budget[c][gi].max(0.0);
            }
        }
    }
    for gi in 0..14 {
        let grp = super::goods::ALL_SUB_GROUPS[gi];
        if b3_req[gi] > EPS && b3_bud[gi] > EPS {
            let cr = substitute_buy(
                grp,
                b3_req[gi],
                b3_bud[gi],
                sector_stock,
                &sell_p,
                sector_lhma,
                DEFAULT_BAND_DELTA,
                DEFAULT_BAND_GAMMA,
            );
            res.b3_fill[gi] = (cr.fulfilled_util / b3_req[gi]).clamp(0.0, 1.0);
            res.b3_spend_ratio[gi] = (cr.spent / b3_bud[gi]).clamp(0.0, 1.0);
            res.merchant_sales_cash += cr.spent;
            for &g in group_members(grp) {
                res.stock_out[g] += cr.bought_qty[g];
            }
            if cr.unmet_util > EPS {
                attribute_unmet_to_goods(
                    grp,
                    cr.unmet_util,
                    sector_prices,
                    sector_lhma,
                    &mut res.unmet_bid,
                );
            }
        }
    }

    res
}

/// Update sector annualized target stockpile (`0.8^(1/12)` monthly decay + monthly outflow,
/// capped by annualized `Sply51 * 200`), truncate overflow spoilage explicitly, and apply
/// MT asymmetric monthly damped pricing (`M7`, Spec §7.2).
///
/// Returns `[spoilage_qty; NUM_MT_GOODS]` for exact physical goods conservation accounting.
/// Safe on empty / 0-commerce / 0-pop sectors (RF1).
#[allow(clippy::too_many_arguments)]
pub fn step_sector_stockpile_and_prices(
    sector_stock: &mut [f64; NUM_MT_GOODS],
    stockpile_size: &mut [f64; NUM_MT_GOODS],
    sector_prices: &mut [f64; NUM_MT_GOODS],
    monthly_supply: &[f64; NUM_MT_GOODS],
    monthly_out: &[f64; NUM_MT_GOODS],
    unmet_bid: &[f64; NUM_MT_GOODS],
    unresolved_trade_bid: &[f64; NUM_MT_GOODS],
    remaining_trade_offer: &[f64; NUM_MT_GOODS],
    monthly_sply51: f64,
) -> [f64; NUM_MT_GOODS] {
    let mut spoilage = [0.0f64; NUM_MT_GOODS];
    let annual_sply51 = (monthly_sply51.max(0.0)) * 12.0;

    for g in 0..NUM_TRADED_GOODS {
        let p = if sector_prices[g].is_finite() && sector_prices[g] > 0.0 {
            sector_prices[g]
        } else {
            GOOD_SPECS[g].base_price
        };

        let ann_flow = (monthly_supply[g].max(0.0)).max(monthly_out[g].max(0.0) + unmet_bid[g].max(0.0)) * 12.0;
        let min_size = (ann_flow * GOOD_SPECS[g].min_stock_mult).max(1.0);
        let denom = ((p + 4.0) * GOOD_SPECS[g].price_factor).max(1.0);
        let cap = (((annual_sply51 + 1.0) * 200.0) / denom).max(min_size);

        let cur_sz = if stockpile_size[g].is_finite() && stockpile_size[g] > 0.0 {
            stockpile_size[g]
        } else {
            min_size
        };
        let next_sz = (cur_sz * STOCKPILE_DECAY_MONTH + monthly_out[g].max(0.0))
            .max(min_size)
            .min(cap)
            .max(1.0);
        stockpile_size[g] = next_sz;

        // Explicit overflow spoilage truncation (tracked in conservation ledger)
        if !sector_stock[g].is_finite() || sector_stock[g] < 0.0 {
            sector_stock[g] = 0.0;
        }
        if sector_stock[g] > next_sz {
            spoilage[g] = sector_stock[g] - next_sz;
            sector_stock[g] = next_sz;
        }

        // Net monthly imbalance + non-food stockpile overhang pressure -> damped pricing
        let overhang = if !GOOD_SPECS[g].is_food && unmet_bid[g] <= EPS && sector_stock[g] > next_sz * 0.72 {
            (sector_stock[g] - next_sz * 0.72) * 0.045
        } else {
            0.0
        };
        let imbalance_m = unresolved_trade_bid[g].max(0.0)
            + unmet_bid[g].max(0.0)
            + monthly_out[g].max(0.0)
            - remaining_trade_offer[g].max(0.0)
            - monthly_supply[g].max(0.0)
            - overhang;
        let x = ((12.0 * imbalance_m) / next_sz.max(1.0)).clamp(-5.0, 5.0);

        let raw_p = if x >= 0.0 {
            p * (1.0 + (0.11 * x) / (1.0 + 0.02 * p) * MONTHLY_PRICE_FLUCT)
        } else {
            let d = (2.4 - 0.015 * p).max(0.5);
            p / (1.0 - (0.11 * x) / d * MONTHLY_PRICE_FLUCT)
        };
        sector_prices[g] = clamp_good_price(g, raw_p);
    }

    spoilage
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mt_econ::geography::GeoData;
    use crate::mt_econ::goods::{GOOD_FISH, GOOD_GRAIN, GOOD_LIVESTOCK};
    use crate::mt_econ::population::CLASS_RE;

    fn base_prices() -> [f64; NUM_MT_GOODS] {
        let mut p = [1.0; NUM_MT_GOODS];
        for g in 0..NUM_MT_GOODS {
            p[g] = GOOD_SPECS[g].base_price;
        }
        p
    }

    #[test]
    fn zero_pop_sector_produces_no_nan_or_inf() {
        // RF1: completely empty sector (0 pop, 0 commerce, 0 stock)
        let mut stock = [0.0; NUM_MT_GOODS];
        let mut size = [0.0; NUM_MT_GOODS];
        let mut prices = base_prices();
        let res = clear_sector_layered_batches(&[], &mut stock, &prices, 1.0);
        assert!(res.merchant_sales_cash.is_finite());

        let spoil = step_sector_stockpile_and_prices(
            &mut stock,
            &mut size,
            &mut prices,
            &[0.0; NUM_MT_GOODS],
            &res.stock_out,
            &res.unmet_bid,
            &[0.0; NUM_MT_GOODS],
            &[0.0; NUM_MT_GOODS],
            0.0,
        );
        for g in 0..NUM_TRADED_GOODS {
            assert!(prices[g].is_finite() && prices[g] >= 0.5);
            assert!(size[g].is_finite() && size[g] >= 1.0);
            assert!(spoil[g].is_finite() && spoil[g] >= 0.0);
        }
    }

    #[test]
    fn farm_reserve_prevents_winter_directbuy_famine() {
        let geo_data = GeoData::load_embedded();
        let geo = geo_data.get(183).unwrap(); // Paris
        let mut farm_reserve = [0.0f64; 3];
        let baseline = [10.0, 2.0, 1.0];

        // Autumn harvest: 22.0 grain (excess 12.0 -> deposits into farm_reserve)
        let mut out_autumn = [0.0; NUM_MT_GOODS];
        out_autumn[GOOD_GRAIN] = 22.0;
        let total_before = out_autumn[GOOD_GRAIN] + farm_reserve[GOOD_GRAIN];
        smooth_farm_reserve(&mut farm_reserve, &mut out_autumn, &[22.0, 0.0, 0.0], &baseline);
        assert!(((out_autumn[GOOD_GRAIN] + farm_reserve[GOOD_GRAIN]) - total_before).abs() < 1e-12);
        assert!(farm_reserve[GOOD_GRAIN] > 5.0);

        // Winter lean month: only 3.0 fresh grain -> granary releases up to baseline 10.0!
        let mut out_winter = [0.0; NUM_MT_GOODS];
        out_winter[GOOD_GRAIN] = 3.0;
        let total_w_before = out_winter[GOOD_GRAIN] + farm_reserve[GOOD_GRAIN];
        smooth_farm_reserve(&mut farm_reserve, &mut out_winter, &[3.0, 0.0, 0.0], &baseline);
        assert!(((out_winter[GOOD_GRAIN] + farm_reserve[GOOD_GRAIN]) - total_w_before).abs() < 1e-12);
        assert!(out_winter[GOOD_GRAIN] >= 9.5, "winter grain should be smoothed by granary");

        // DirectBuy consumes from smoothed supply while leaving >= 5% for the market
        let mut wealth = [500.0; NUM_CLASSES];
        let mut budget = calc_monthly_class_budgets(&geo.pop_1444, &wealth);
        let prices = base_prices();
        let supply_before = out_winter[GOOD_GRAIN];
        let db = run_province_direct_buy(
            geo,
            &geo.pop_1444,
            &mut wealth,
            &mut budget,
            &mut out_winter,
            &prices,
            0.5,
            0.3,
            0.0,
        );
        assert!(out_winter[GOOD_GRAIN] >= supply_before * DIRECT_BUY_MARKET_FLOOR - 1e-12);
        assert!(db.direct_fill[CLASS_SF][0] > 0.5);
        // Exact money conservation: total spent by classes == total rural cash received
        let spent_sum: f64 = db.class_spent.iter().sum();
        let recv_sum: f64 = db.rural_cash_by_good.iter().sum();
        assert!((spent_sum - recv_sum).abs() < 1e-12);
    }

    #[test]
    fn layered_sector_clearing_is_invariant_to_province_iteration_order() {
        let mut o1 = ProvMarketOrder::default();
        o1.prov_idx = 1;
        o1.b1_util[CLASS_SF][0] = 30.0;
        o1.b1_budget[CLASS_SF][0] = 100.0;
        o1.b2_cons_util[CLASS_RE][SubGroup::ComfortCloth as usize] = 10.0;
        o1.b2_cons_budget[CLASS_RE][SubGroup::ComfortCloth as usize] = 150.0;

        let mut o2 = ProvMarketOrder::default();
        o2.prov_idx = 2;
        o2.b1_util[CLASS_SF][0] = 50.0;
        o2.b1_budget[CLASS_SF][0] = 160.0;
        o2.b2_cons_util[CLASS_RE][SubGroup::ComfortCloth as usize] = 25.0;
        o2.b2_cons_budget[CLASS_RE][SubGroup::ComfortCloth as usize] = 350.0;

        let prices = base_prices();
        let mut stock_fwd = [0.0; NUM_MT_GOODS];
        stock_fwd[GOOD_GRAIN] = 40.0;
        stock_fwd[GOOD_FISH] = 20.0;
        stock_fwd[GOOD_LIVESTOCK] = 5.0;
        let mut stock_rev = stock_fwd;

        let r_fwd = clear_sector_layered_batches(&[o1, o2], &mut stock_fwd, &prices, 1.0);
        let r_rev = clear_sector_layered_batches(&[o2, o1], &mut stock_rev, &prices, 1.0);

        assert!((r_fwd.b1_fill[0] - r_rev.b1_fill[0]).abs() < 1e-13);
        assert!((r_fwd.merchant_sales_cash - r_rev.merchant_sales_cash).abs() < 1e-12);
        for g in 0..NUM_TRADED_GOODS {
            assert!((stock_fwd[g] - stock_rev[g]).abs() < 1e-12);
            assert!((r_fwd.unmet_bid[g] - r_rev.unmet_bid[g]).abs() < 1e-12);
        }
    }
}
