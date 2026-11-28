//! 38 direct market goods, 16 substitution groups, and zero-allocation damped
//! cheapest-first substitution cascade (Design Spec §5.1–§5.2, ADR-0006).

/// Total number of MT direct market goods (`0..37` traded + `37 = commerce`).
pub const NUM_MT_GOODS: usize = 38;
/// Number of physically traded goods (`0..37`, excluding service good `commerce`).
pub const NUM_TRADED_GOODS: usize = 37;

pub const GOOD_GRAIN: usize = 0;
pub const GOOD_LIVESTOCK: usize = 1;
pub const GOOD_FISH: usize = 2;
pub const GOOD_SALT: usize = 3;
pub const GOOD_WOOL: usize = 4;
pub const GOOD_COTTON: usize = 5;
pub const GOOD_FUR: usize = 6;
pub const GOOD_TIMBER: usize = 7;
pub const GOOD_COAL: usize = 8;
pub const GOOD_TROPICAL_WOOD: usize = 9;
pub const GOOD_IRON: usize = 10;
pub const GOOD_COPPER: usize = 11;
pub const GOOD_CLOTH: usize = 12;
pub const GOOD_CONSUMER_GOODS: usize = 13;
pub const GOOD_WINE: usize = 14;
pub const GOOD_TEA: usize = 15;
pub const GOOD_COFFEE: usize = 16;
pub const GOOD_SUGAR: usize = 17;
pub const GOOD_TOBACCO: usize = 18;
pub const GOOD_PAPER: usize = 19;
pub const GOOD_GLASS: usize = 20;
pub const GOOD_NAVAL_SUPPLIES: usize = 21;
pub const GOOD_SHIPS: usize = 22;
pub const GOOD_INDUSTRIAL_GOODS: usize = 23;
pub const GOOD_ARMAMENTS: usize = 24;
pub const GOOD_SILK: usize = 25;
pub const GOOD_CHINAWARE: usize = 26;
pub const GOOD_GEMS: usize = 27;
pub const GOOD_IVORY: usize = 28;
pub const GOOD_DYES: usize = 29;
pub const GOOD_SPICES: usize = 30;
pub const GOOD_CLOVES: usize = 31;
pub const GOOD_COCOA: usize = 32;
pub const GOOD_INCENSE: usize = 33;
pub const GOOD_GOLD: usize = 34;
pub const GOOD_SLAVES: usize = 35;
pub const GOOD_KNOWLEDGE: usize = 36;
pub const GOOD_COMMERCE: usize = 37;

/// Default narrow-band price tolerance (`delta = 8%`) for anti-ping-pong smoothing.
pub const DEFAULT_BAND_DELTA: f64 = 0.08;
/// Default power exponent (`gamma = 8.0`) inside the narrow price band.
pub const DEFAULT_BAND_GAMMA: f64 = 8.0;

/// Maximum number of member goods in any [`SubGroup`] (used for stack-only arrays).
const MAX_GROUP_MEMBERS: usize = 8;
/// Numerical floor for active stock, utility, budget, and unmet attribution.
const EPS: f64 = 1e-12;

/// Static specification of one direct market good.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GoodSpec {
    pub id: u8,
    pub code: &'static str,
    pub base_price: f64,
    pub min_stock_mult: f64,
    pub price_factor: f64,
    pub is_food: bool,
    pub direct_buy_price: f64,
}

/// Complete 38-good catalog matching Design Spec §5.1 verbatim.
pub const GOOD_SPECS: [GoodSpec; NUM_MT_GOODS] = [
    GoodSpec { id: 0,  code: "grain",            base_price: 2.5,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: true,  direct_buy_price: 2.5 },
    GoodSpec { id: 1,  code: "livestock",        base_price: 2.8,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: true,  direct_buy_price: 2.8 },
    GoodSpec { id: 2,  code: "fish",             base_price: 2.4,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: true,  direct_buy_price: 2.4 },
    GoodSpec { id: 3,  code: "salt",             base_price: 3.5,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: false, direct_buy_price: 3.5 },
    GoodSpec { id: 4,  code: "wool",             base_price: 2.5,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: false, direct_buy_price: 2.0 },
    GoodSpec { id: 5,  code: "cotton",           base_price: 3.0,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: false, direct_buy_price: 2.2 },
    GoodSpec { id: 6,  code: "fur",              base_price: 4.5,  min_stock_mult: 3.5,  price_factor: 0.2,  is_food: false, direct_buy_price: 3.5 },
    GoodSpec { id: 7,  code: "timber",           base_price: 3.2,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: false, direct_buy_price: 2.0 },
    GoodSpec { id: 8,  code: "coal",             base_price: 5.0,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: false, direct_buy_price: 3.0 },
    GoodSpec { id: 9,  code: "tropical_wood",    base_price: 5.5,  min_stock_mult: 3.25, price_factor: 0.2,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 10, code: "iron",             base_price: 7.5,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 11, code: "copper",           base_price: 8.0,  min_stock_mult: 3.0,  price_factor: 0.2,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 12, code: "cloth",            base_price: 11.0, min_stock_mult: 3.25, price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 13, code: "consumer_goods",   base_price: 13.5, min_stock_mult: 3.25, price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 14, code: "wine",             base_price: 6.0,  min_stock_mult: 3.25, price_factor: 0.15, is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 15, code: "tea",              base_price: 8.5,  min_stock_mult: 3.5,  price_factor: 0.15, is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 16, code: "coffee",           base_price: 9.0,  min_stock_mult: 3.5,  price_factor: 0.15, is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 17, code: "sugar",            base_price: 7.5,  min_stock_mult: 3.25, price_factor: 0.15, is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 18, code: "tobacco",          base_price: 8.0,  min_stock_mult: 3.5,  price_factor: 0.15, is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 19, code: "paper",            base_price: 9.5,  min_stock_mult: 3.25, price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 20, code: "glass",            base_price: 12.0, min_stock_mult: 3.5,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 21, code: "naval_supplies",   base_price: 6.5,  min_stock_mult: 3.0,  price_factor: 0.15, is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 22, code: "ships",            base_price: 18.0, min_stock_mult: 3.25, price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 23, code: "industrial_goods", base_price: 15.0, min_stock_mult: 3.25, price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 24, code: "armaments",        base_price: 15.0, min_stock_mult: 3.25, price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 25, code: "silk",             base_price: 22.0, min_stock_mult: 4.5,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 26, code: "chinaware",        base_price: 20.0, min_stock_mult: 4.5,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 27, code: "gems",             base_price: 28.0, min_stock_mult: 4.5,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 28, code: "ivory",            base_price: 24.0, min_stock_mult: 4.5,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 29, code: "dyes",             base_price: 14.0, min_stock_mult: 3.5,  price_factor: 0.15, is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 30, code: "spices",           base_price: 22.0, min_stock_mult: 4.5,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 31, code: "cloves",           base_price: 32.0, min_stock_mult: 4.5,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 32, code: "cocoa",            base_price: 20.0, min_stock_mult: 4.5,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 33, code: "incense",          base_price: 16.0, min_stock_mult: 4.0,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 34, code: "gold",             base_price: 30.0, min_stock_mult: 4.5,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 35, code: "slaves",           base_price: 12.0, min_stock_mult: 3.0,  price_factor: 0.2,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 36, code: "knowledge",        base_price: 10.0, min_stock_mult: 3.25, price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
    GoodSpec { id: 37, code: "commerce",         base_price: 1.0,  min_stock_mult: 1.0,  price_factor: 0.1,  is_food: false, direct_buy_price: 0.0 },
];

/// Demand and production-input substitution groups.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubGroup {
    Food = 0,
    Salt = 1,
    Fiber = 2,
    Fuel = 3,
    ComfortCloth = 4,
    Drink = 5,
    Timber = 6,
    Metal = 7,
    PaperGlass = 8,
    Naval = 9,
    LuxCraft = 10,
    LuxExotic = 11,
    Industrial = 12,
    Knowledge = 13,
    Armaments = 14,
    Slaves = 15,
}

pub const NUM_SUB_GROUPS: usize = 16;

pub const ALL_SUB_GROUPS: [SubGroup; NUM_SUB_GROUPS] = [
    SubGroup::Food,
    SubGroup::Salt,
    SubGroup::Fiber,
    SubGroup::Fuel,
    SubGroup::ComfortCloth,
    SubGroup::Drink,
    SubGroup::Timber,
    SubGroup::Metal,
    SubGroup::PaperGlass,
    SubGroup::Naval,
    SubGroup::LuxCraft,
    SubGroup::LuxExotic,
    SubGroup::Industrial,
    SubGroup::Knowledge,
    SubGroup::Armaments,
    SubGroup::Slaves,
];

const MEMBERS_FOOD: [usize; 3] = [GOOD_GRAIN, GOOD_LIVESTOCK, GOOD_FISH];
const MEMBERS_SALT: [usize; 1] = [GOOD_SALT];
const MEMBERS_FIBER: [usize; 3] = [GOOD_WOOL, GOOD_COTTON, GOOD_FUR];
const MEMBERS_FUEL: [usize; 2] = [GOOD_TIMBER, GOOD_COAL];
const MEMBERS_COMFORT_CLOTH: [usize; 3] = [GOOD_CLOTH, GOOD_CONSUMER_GOODS, GOOD_FUR];
const MEMBERS_DRINK: [usize; 5] = [GOOD_WINE, GOOD_TEA, GOOD_COFFEE, GOOD_SUGAR, GOOD_TOBACCO];
const MEMBERS_TIMBER: [usize; 2] = [GOOD_TIMBER, GOOD_TROPICAL_WOOD];
const MEMBERS_METAL: [usize; 2] = [GOOD_IRON, GOOD_COPPER];
const MEMBERS_PAPER_GLASS: [usize; 2] = [GOOD_PAPER, GOOD_GLASS];
const MEMBERS_NAVAL: [usize; 2] = [GOOD_NAVAL_SUPPLIES, GOOD_SHIPS];
const MEMBERS_LUX_CRAFT: [usize; 7] = [
    GOOD_SILK,
    GOOD_CHINAWARE,
    GOOD_GLASS,
    GOOD_GEMS,
    GOOD_IVORY,
    GOOD_GOLD,
    GOOD_DYES,
];
const MEMBERS_LUX_EXOTIC: [usize; 5] = [
    GOOD_SPICES,
    GOOD_CLOVES,
    GOOD_COCOA,
    GOOD_INCENSE,
    GOOD_TROPICAL_WOOD,
];
const MEMBERS_INDUSTRIAL: [usize; 1] = [GOOD_INDUSTRIAL_GOODS];
const MEMBERS_KNOWLEDGE: [usize; 1] = [GOOD_KNOWLEDGE];
const MEMBERS_ARMAMENTS: [usize; 1] = [GOOD_ARMAMENTS];
const MEMBERS_SLAVES: [usize; 1] = [GOOD_SLAVES];

/// Returns the static slice of member good IDs belonging to `group`.
#[inline]
pub const fn group_members(group: SubGroup) -> &'static [usize] {
    match group {
        SubGroup::Food => &MEMBERS_FOOD,
        SubGroup::Salt => &MEMBERS_SALT,
        SubGroup::Fiber => &MEMBERS_FIBER,
        SubGroup::Fuel => &MEMBERS_FUEL,
        SubGroup::ComfortCloth => &MEMBERS_COMFORT_CLOTH,
        SubGroup::Drink => &MEMBERS_DRINK,
        SubGroup::Timber => &MEMBERS_TIMBER,
        SubGroup::Metal => &MEMBERS_METAL,
        SubGroup::PaperGlass => &MEMBERS_PAPER_GLASS,
        SubGroup::Naval => &MEMBERS_NAVAL,
        SubGroup::LuxCraft => &MEMBERS_LUX_CRAFT,
        SubGroup::LuxExotic => &MEMBERS_LUX_EXOTIC,
        SubGroup::Industrial => &MEMBERS_INDUSTRIAL,
        SubGroup::Knowledge => &MEMBERS_KNOWLEDGE,
        SubGroup::Armaments => &MEMBERS_ARMAMENTS,
        SubGroup::Slaves => &MEMBERS_SLAVES,
    }
}

/// Smoothly scales `fur` utility from `0.90` (temperate/warm, `lhma <= 1.0`) up
/// to `1.50` in cold/winter climates (`lhma >= 1.8`).
#[inline]
fn fur_cold_utility(lhma: f64) -> f64 {
    if !lhma.is_finite() || lhma <= 1.0 {
        0.90
    } else if lhma >= 1.8 {
        1.50
    } else {
        0.90 + 0.60 * ((lhma - 1.0) / 0.8)
    }
}

/// Clamps a good's market price to `[(base * 0.25).max(0.5), base * 6.0]`.
#[inline]
pub fn clamp_good_price(good_id: usize, raw_price: f64) -> f64 {
    let base = if good_id < NUM_MT_GOODS {
        GOOD_SPECS[good_id].base_price
    } else {
        1.0
    };
    let lo = (base * 0.25).max(0.5);
    let hi = (base * 6.0).max(lo);
    if raw_price.is_nan() {
        base.clamp(lo, hi)
    } else if raw_price < lo {
        lo
    } else if raw_price > hi {
        hi
    } else {
        raw_price
    }
}

/// Relative utility weight `u_g` of `good_id` inside `group` at climate factor `lhma`.
///
/// Returns `0.0` if `good_id` is not a member of `group`.
#[inline]
pub fn member_utility(group: SubGroup, good_id: usize, lhma: f64) -> f64 {
    match group {
        SubGroup::Food => match good_id {
            GOOD_GRAIN => 1.00,
            GOOD_LIVESTOCK => 1.15,
            GOOD_FISH => 0.95,
            _ => 0.0,
        },
        SubGroup::Salt => match good_id {
            GOOD_SALT => 1.00,
            _ => 0.0,
        },
        SubGroup::Fiber => match good_id {
            GOOD_WOOL => 1.00,
            GOOD_COTTON => 1.15,
            GOOD_FUR => fur_cold_utility(lhma),
            _ => 0.0,
        },
        SubGroup::Fuel => match good_id {
            GOOD_TIMBER => 1.00,
            GOOD_COAL => 1.80,
            _ => 0.0,
        },
        SubGroup::ComfortCloth => match good_id {
            GOOD_CLOTH => 1.00,
            GOOD_CONSUMER_GOODS => 1.20,
            GOOD_FUR => fur_cold_utility(lhma),
            _ => 0.0,
        },
        SubGroup::Drink => match good_id {
            GOOD_WINE => 1.00,
            GOOD_TEA => 1.15,
            GOOD_COFFEE => 1.15,
            GOOD_SUGAR => 1.05,
            GOOD_TOBACCO => 0.95,
            _ => 0.0,
        },
        SubGroup::Timber => match good_id {
            GOOD_TIMBER => 1.00,
            GOOD_TROPICAL_WOOD => 1.35,
            _ => 0.0,
        },
        SubGroup::Metal => match good_id {
            GOOD_IRON => 1.00,
            GOOD_COPPER => 0.95,
            _ => 0.0,
        },
        SubGroup::PaperGlass => match good_id {
            GOOD_PAPER => 1.00,
            GOOD_GLASS => 1.15,
            _ => 0.0,
        },
        SubGroup::Naval => match good_id {
            GOOD_NAVAL_SUPPLIES => 1.00,
            GOOD_SHIPS => 2.40,
            _ => 0.0,
        },
        SubGroup::LuxCraft => match good_id {
            GOOD_SILK => 1.05,
            GOOD_CHINAWARE => 1.00,
            GOOD_GLASS => 1.15,
            GOOD_GEMS => 1.25,
            GOOD_IVORY => 1.10,
            GOOD_GOLD => 1.30,
            GOOD_DYES => 0.70,
            _ => 0.0,
        },
        SubGroup::LuxExotic => match good_id {
            GOOD_SPICES => 1.00,
            GOOD_CLOVES => 1.35,
            GOOD_COCOA => 0.95,
            GOOD_INCENSE => 0.80,
            GOOD_TROPICAL_WOOD => 1.35,
            _ => 0.0,
        },
        SubGroup::Industrial => match good_id {
            GOOD_INDUSTRIAL_GOODS => 1.00,
            _ => 0.0,
        },
        SubGroup::Knowledge => match good_id {
            GOOD_KNOWLEDGE => 1.00,
            _ => 0.0,
        },
        SubGroup::Armaments => match good_id {
            GOOD_ARMAMENTS => 1.00,
            _ => 0.0,
        },
        SubGroup::Slaves => match good_id {
            GOOD_SLAVES => 1.00,
            _ => 0.0,
        },
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    good_id: usize,
    util_price: f64,
    price: f64,
    util: f64,
}

impl Candidate {
    const EMPTY: Self = Self {
        good_id: 0,
        util_price: 0.0,
        price: 0.0,
        util: 0.0,
    };
}

/// Deterministic zero-allocation insertion sort by ascending `util_price`, breaking ties by `good_id`.
#[inline]
fn sort_candidates(slice: &mut [Candidate]) {
    let mut i = 1;
    while i < slice.len() {
        let key = slice[i];
        let mut j = i;
        while j > 0 {
            let prev = slice[j - 1];
            let swap = prev.util_price > key.util_price
                || (prev.util_price == key.util_price && prev.good_id > key.good_id);
            if !swap {
                break;
            }
            slice[j] = prev;
            j -= 1;
        }
        slice[j] = key;
        i += 1;
    }
}

/// Effective reference unit-utility price of `group` given current `prices` and `avail_stock`.
///
/// Uses the narrow-band damped utility price over stocked members (matching the marginal
/// clearing price of [`substitute_buy`]). If no member currently has positive stock, falls
/// back to the cheapest member's utility price so empty/stocked-out sectors stay finite and positive.
pub fn group_ref_util_price(
    group: SubGroup,
    prices: &[f64; NUM_MT_GOODS],
    avail_stock: &[f64; NUM_MT_GOODS],
    lhma: f64,
) -> f64 {
    let members = group_members(group);
    let mut stocked = [Candidate::EMPTY; MAX_GROUP_MEMBERS];
    let mut n_stocked = 0usize;
    let mut fallback_min = f64::INFINITY;

    for &g in members {
        let u = member_utility(group, g, lhma);
        if !u.is_finite() || u <= EPS {
            continue;
        }
        let raw_p = prices[g];
        let p = if raw_p.is_finite() && raw_p > EPS {
            raw_p
        } else {
            GOOD_SPECS[g].base_price
        };
        let up = p / u;
        if up < fallback_min {
            fallback_min = up;
        }
        let s = avail_stock[g];
        if s.is_finite() && s > EPS && raw_p.is_finite() && raw_p > EPS {
            stocked[n_stocked] = Candidate {
                good_id: g,
                util_price: up,
                price: raw_p,
                util: u,
            };
            n_stocked += 1;
        }
    }

    if n_stocked == 0 {
        return if fallback_min.is_finite() && fallback_min > EPS {
            fallback_min
        } else {
            1.0
        };
    }

    sort_candidates(&mut stocked[..n_stocked]);
    let p_min = stocked[0].util_price;
    let p_cap = p_min * (1.0 + DEFAULT_BAND_DELTA);

    let mut w_sum = 0.0;
    let mut wp_sum = 0.0;
    for c in &stocked[..n_stocked] {
        if c.util_price > p_cap {
            break;
        }
        let w = fast_pow(p_min / c.util_price, DEFAULT_BAND_GAMMA);
        w_sum += w;
        wp_sum += w * c.util_price;
    }

    if w_sum > EPS {
        wp_sum / w_sum
    } else {
        p_min
    }
}

#[inline]
fn fast_pow(base: f64, gamma: f64) -> f64 {
    if (gamma - 8.0).abs() < 1e-12 {
        let b2 = base * base;
        let b4 = b2 * b2;
        b4 * b4
    } else if gamma == 0.0 {
        1.0
    } else {
        base.powf(gamma)
    }
}

/// Maps a 38-good index (`0..38`) to the legacy 8-category UI bucket (`0..8`):
/// `0=food, 1=daily, 2=tool, 3=clothleather, 4=drink, 5=utensil, 6=treasure, 7=spice`.
#[inline]
pub const fn good_to_ui8(good_id: usize) -> usize {
    match good_id {
        GOOD_GRAIN | GOOD_LIVESTOCK | GOOD_FISH => 0,
        GOOD_SALT | GOOD_WOOL | GOOD_COTTON | GOOD_TIMBER | GOOD_COAL => 1,
        GOOD_TROPICAL_WOOD
        | GOOD_IRON
        | GOOD_COPPER
        | GOOD_NAVAL_SUPPLIES
        | GOOD_SHIPS
        | GOOD_INDUSTRIAL_GOODS
        | GOOD_ARMAMENTS
        | GOOD_SLAVES => 2,
        GOOD_FUR | GOOD_CLOTH => 3,
        GOOD_WINE | GOOD_TEA | GOOD_COFFEE | GOOD_SUGAR | GOOD_TOBACCO => 4,
        GOOD_CONSUMER_GOODS | GOOD_PAPER | GOOD_GLASS | GOOD_KNOWLEDGE | GOOD_COMMERCE => 5,
        GOOD_SILK | GOOD_CHINAWARE | GOOD_GEMS | GOOD_IVORY | GOOD_DYES | GOOD_GOLD => 6,
        GOOD_SPICES | GOOD_CLOVES | GOOD_COCOA | GOOD_INCENSE => 7,
        _ => 1,
    }
}

/// Exact clearing output of a single [`substitute_buy`] cascade call.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CascadeResult {
    pub fulfilled_util: f64,
    pub unmet_util: f64,
    pub spent: f64,
    pub bought_qty: [f64; NUM_MT_GOODS],
}

impl Default for CascadeResult {
    fn default() -> Self {
        Self {
            fulfilled_util: 0.0,
            unmet_util: 0.0,
            spent: 0.0,
            bought_qty: [0.0; NUM_MT_GOODS],
        }
    }
}

/// Zero-allocation damped cheapest-first substitution cascade.
///
/// Clears up to `req_util` units of utility from `group` within `budget` against
/// `avail_stock` at buyer effective prices `eff_prices`:
/// - Candidates are sorted on the stack by unit-utility price `p_g / u_g`.
/// - When the cheapest available good beats the runner-up by more than `delta`,
///   100% of demand drains the cheapest good first before cascading.
/// - When multiple goods lie within `(1 + delta) * p_min`, demand splits smoothly
///   with power weights `w_g = (p_min / p_g)^gamma` to prevent price ping-pong.
/// - Strictly preserves stock, utility (`fulfilled_util + unmet_util == req_util`),
///   and spending (`spent == sum(bought_qty[g] * eff_prices[g]) <= budget`).
#[allow(clippy::too_many_arguments)]
pub fn substitute_buy(
    group: SubGroup,
    req_util: f64,
    budget: f64,
    avail_stock: &mut [f64; NUM_MT_GOODS],
    eff_prices: &[f64; NUM_MT_GOODS],
    lhma: f64,
    delta: f64,
    gamma: f64,
) -> CascadeResult {
    let mut res = CascadeResult::default();
    if !req_util.is_finite() || req_util <= 0.0 {
        return res;
    }

    let unlimited_budget = budget.is_infinite() && budget.is_sign_positive();
    if !unlimited_budget && (!budget.is_finite() || budget <= 0.0) {
        res.unmet_util = req_util;
        return res;
    }

    let delta = if delta.is_finite() && delta > 0.0 { delta } else { 0.0 };
    let gamma = if gamma.is_finite() && gamma >= 0.0 { gamma } else { 0.0 };

    let members = group_members(group);
    let mut cands = [Candidate::EMPTY; MAX_GROUP_MEMBERS];
    let mut n_cands = 0usize;

    for &g in members {
        let s = avail_stock[g];
        let p = eff_prices[g];
        let u = member_utility(group, g, lhma);
        if s.is_finite() && s > EPS && p.is_finite() && p > EPS && u.is_finite() && u > EPS {
            cands[n_cands] = Candidate {
                good_id: g,
                util_price: p / u,
                price: p,
                util: u,
            };
            n_cands += 1;
        }
    }

    if n_cands == 0 {
        res.unmet_util = req_util;
        return res;
    }

    // Fast-path for single stocked candidate (e.g. Salt, Industrial, Knowledge, Armaments, Slaves).
    if n_cands == 1 {
        let c = cands[0];
        let u_stock = avail_stock[c.good_id] * c.util;
        let u_bud = if unlimited_budget {
            f64::INFINITY
        } else {
            budget / c.util_price
        };
        let u_got = req_util.min(u_stock).min(u_bud);
        if u_got > EPS {
            let qty = (u_got / c.util).min(avail_stock[c.good_id]);
            let cost = qty * c.price;
            avail_stock[c.good_id] = (avail_stock[c.good_id] - qty).max(0.0);
            res.bought_qty[c.good_id] = qty;
            res.fulfilled_util = qty * c.util;
            res.spent = cost;
            res.unmet_util = (req_util - res.fulfilled_util).max(0.0);
        } else {
            res.unmet_util = req_util;
        }
        return res;
    }

    sort_candidates(&mut cands[..n_cands]);

    let mut rem_util = req_util;
    let mut rem_budget = budget;

    // Each pass either fulfills demand, exhausts budget, or drains at least one candidate.
    for _pass in 0..=MAX_GROUP_MEMBERS {
        if rem_util <= EPS || (!unlimited_budget && rem_budget <= EPS) {
            break;
        }

        // Collect the narrow price band around the cheapest still-stocked candidate.
        let mut band = [Candidate::EMPTY; MAX_GROUP_MEMBERS];
        let mut band_len = 0usize;
        let mut p_min = 0.0f64;
        let mut p_cap = 0.0f64;

        for c in &cands[..n_cands] {
            if avail_stock[c.good_id] <= EPS {
                continue;
            }
            if band_len == 0 {
                p_min = c.util_price;
                p_cap = p_min * (1.0 + delta);
                band[0] = *c;
                band_len = 1;
            } else if c.util_price <= p_cap {
                band[band_len] = *c;
                band_len += 1;
            } else {
                break;
            }
        }

        if band_len == 0 {
            break;
        }

        // Normalized power weights inside the narrow band.
        let mut weights = [0.0f64; MAX_GROUP_MEMBERS];
        let mut w_sum = 0.0f64;
        for k in 0..band_len {
            let w = if band_len == 1 || gamma == 0.0 {
                1.0
            } else {
                fast_pow(p_min / band[k].util_price, gamma)
            };
            weights[k] = w;
            w_sum += w;
        }
        if w_sum <= EPS {
            break;
        }
        let mut band_util_price = 0.0f64;
        for k in 0..band_len {
            weights[k] /= w_sum;
            band_util_price += weights[k] * band[k].util_price;
        }
        if band_util_price <= EPS {
            break;
        }

        // Water-filling step size: largest utility absorbed at these weights before
        // hitting remaining demand, remaining budget, or any band member's stock.
        let u_dem = rem_util;
        let u_bud = if unlimited_budget {
            f64::INFINITY
        } else {
            rem_budget / band_util_price
        };
        let mut u_stock_min = f64::INFINITY;
        for k in 0..band_len {
            if weights[k] > EPS {
                let u_s = (avail_stock[band[k].good_id] * band[k].util) / weights[k];
                if u_s < u_stock_min {
                    u_stock_min = u_s;
                }
            }
        }

        let u_pass = u_dem.min(u_bud).min(u_stock_min);
        if !u_pass.is_finite() || u_pass <= EPS {
            break;
        }

        let hit_budget = !unlimited_budget && u_bud <= u_dem && u_bud <= u_stock_min;
        let hit_demand = !hit_budget && u_dem <= u_stock_min;
        let hit_stock = !hit_budget && !hit_demand;

        // Compute proposed physical quantities for this pass.
        let mut dq = [0.0f64; MAX_GROUP_MEMBERS];
        let mut pass_cost = 0.0f64;
        let mut pass_util = 0.0f64;
        for k in 0..band_len {
            let c = band[k];
            let s = avail_stock[c.good_id];
            let q = if hit_stock
                && weights[k] > EPS
                && (s * c.util) / weights[k] <= u_pass * (1.0 + EPS)
            {
                s
            } else {
                ((u_pass * weights[k]) / c.util).min(s)
            };
            dq[k] = q;
            pass_cost += q * c.price;
            pass_util += q * c.util;
        }

        // Guard against floating-point overshoot on budget or demand.
        let mut scale = 1.0f64;
        if !unlimited_budget && pass_cost > rem_budget && pass_cost > 0.0 {
            scale = scale.min(rem_budget / pass_cost);
        }
        if pass_util > rem_util && pass_util > 0.0 {
            scale = scale.min(rem_util / pass_util);
        }

        for k in 0..band_len {
            let c = band[k];
            let g = c.good_id;
            let actual_q = (dq[k] * scale).min(avail_stock[g]).max(0.0);
            avail_stock[g] = (avail_stock[g] - actual_q).max(0.0);
            if hit_stock && scale == 1.0 && avail_stock[g] <= EPS * actual_q.max(1.0) {
                avail_stock[g] = 0.0;
            }
            res.bought_qty[g] += actual_q;
            res.spent += actual_q * c.price;
            res.fulfilled_util += actual_q * c.util;
        }

        rem_util = (req_util - res.fulfilled_util).max(0.0);
        if !unlimited_budget {
            rem_budget = (budget - res.spent).max(0.0);
        }

        if hit_budget || hit_demand {
            break;
        }
    }

    res.unmet_util = (req_util - res.fulfilled_util).max(0.0);
    res
}

/// Zero-copy fast variant of [`substitute_buy`] specialized for provincial DirectBuy
/// (`Food, Salt, Fiber, Fuel`, goods `0..9`), avoiding initializing/returning a 304-byte
/// `[f64; 38]` array 40,000+ times per month. Returns `(fulfilled_util, spent)`.
#[allow(clippy::too_many_arguments)]
pub fn substitute_buy_direct_0_9(
    group: SubGroup,
    req_util: f64,
    budget: f64,
    avail_stock: &mut [f64; 9],
    eff_prices: &[f64; 9],
    lhma: f64,
    delta: f64,
    gamma: f64,
    cash_by_good: &mut [f64; 9],
) -> (f64, f64) {
    if !req_util.is_finite() || req_util <= EPS || !budget.is_finite() || budget <= EPS {
        return (0.0, 0.0);
    }
    let members = group_members(group);
    let mut cands = [Candidate::EMPTY; 4];
    let mut n_cands = 0usize;
    for &g in members {
        if g >= 9 {
            continue;
        }
        let s = avail_stock[g];
        let p = eff_prices[g];
        let u = member_utility(group, g, lhma);
        if s > EPS && p > EPS && u > EPS {
            cands[n_cands] = Candidate {
                good_id: g,
                util_price: p / u,
                price: p,
                util: u,
            };
            n_cands += 1;
        }
    }
    if n_cands == 0 {
        return (0.0, 0.0);
    }
    if n_cands == 1 {
        let c = cands[0];
        let u_got = req_util
            .min(avail_stock[c.good_id] * c.util)
            .min(budget / c.util_price);
        if u_got <= EPS {
            return (0.0, 0.0);
        }
        let qty = (u_got / c.util).min(avail_stock[c.good_id]);
        let cost = qty * c.price;
        avail_stock[c.good_id] = (avail_stock[c.good_id] - qty).max(0.0);
        cash_by_good[c.good_id] += cost;
        return (qty * c.util, cost);
    }

    sort_candidates(&mut cands[..n_cands]);
    let mut rem_util = req_util;
    let mut rem_budget = budget;
    let mut fulfilled = 0.0;
    let mut spent = 0.0;

    for _pass in 0..=4 {
        if rem_util <= EPS || rem_budget <= EPS {
            break;
        }
        let mut band = [Candidate::EMPTY; 4];
        let mut band_len = 0usize;
        let mut p_min = 0.0;
        let mut p_cap = 0.0;
        for c in &cands[..n_cands] {
            if avail_stock[c.good_id] <= EPS {
                continue;
            }
            if band_len == 0 {
                p_min = c.util_price;
                p_cap = p_min * (1.0 + delta);
                band[0] = *c;
                band_len = 1;
            } else if c.util_price <= p_cap {
                band[band_len] = *c;
                band_len += 1;
            } else {
                break;
            }
        }
        if band_len == 0 {
            break;
        }
        let mut w = [0.0f64; 4];
        let mut w_sum = 0.0;
        for k in 0..band_len {
            let wk = if band_len == 1 {
                1.0
            } else {
                fast_pow(p_min / band[k].util_price, gamma)
            };
            w[k] = wk;
            w_sum += wk;
        }
        if w_sum <= EPS {
            break;
        }
        let mut band_up = 0.0;
        for k in 0..band_len {
            w[k] /= w_sum;
            band_up += w[k] * band[k].util_price;
        }
        if band_up <= EPS {
            break;
        }
        let u_bud = rem_budget / band_up;
        let mut u_stk = f64::INFINITY;
        for k in 0..band_len {
            if w[k] > EPS {
                let us = (avail_stock[band[k].good_id] * band[k].util) / w[k];
                if us < u_stk {
                    u_stk = us;
                }
            }
        }
        let u_pass = rem_util.min(u_bud).min(u_stk);
        if u_pass <= EPS {
            break;
        }
        let hit_budget = u_bud <= rem_util && u_bud <= u_stk;
        let hit_demand = !hit_budget && rem_util <= u_stk;

        let mut pass_u = 0.0;
        let mut pass_cost = 0.0;
        for k in 0..band_len {
            let c = band[k];
            let qty = ((u_pass * w[k]) / c.util).min(avail_stock[c.good_id]);
            if qty <= 0.0 {
                continue;
            }
            let cost = qty * c.price;
            avail_stock[c.good_id] = (avail_stock[c.good_id] - qty).max(0.0);
            cash_by_good[c.good_id] += cost;
            pass_u += qty * c.util;
            pass_cost += cost;
        }
        fulfilled += pass_u;
        spent += pass_cost;
        rem_util = (rem_util - pass_u).max(0.0);
        rem_budget = (rem_budget - pass_cost).max(0.0);
        if hit_budget || hit_demand {
            break;
        }
    }
    (fulfilled, spent)
}

/// Attributes genuine group-level shortage (`unmet_util > 1e-12`) to individual
/// goods in `group`, weighted by inverse effective utility price `u_g / p_g`
/// and converted back to physical units (`/ u_g`).
///
/// Emits zero bid when `unmet_util <= 1e-12` so fully substituted groups never
/// generate pseudo-unmet demand for sold-out expensive members.
pub fn attribute_unmet_to_goods(
    group: SubGroup,
    unmet_util: f64,
    prices: &[f64; NUM_MT_GOODS],
    lhma: f64,
    unmet_bid: &mut [f64; NUM_MT_GOODS],
) {
    if !unmet_util.is_finite() || unmet_util <= EPS {
        return;
    }

    let members = group_members(group);
    let mut inv_weights = [0.0f64; MAX_GROUP_MEMBERS];
    let mut utils = [0.0f64; MAX_GROUP_MEMBERS];
    let mut w_sum = 0.0f64;

    for (k, &g) in members.iter().enumerate() {
        let u = member_utility(group, g, lhma);
        if !u.is_finite() || u <= EPS {
            continue;
        }
        let p = if prices[g].is_finite() && prices[g] > EPS {
            prices[g]
        } else {
            GOOD_SPECS[g].base_price
        };
        if p <= EPS {
            continue;
        }
        let inv_up = u / p;
        inv_weights[k] = inv_up;
        utils[k] = u;
        w_sum += inv_up;
    }

    if w_sum <= EPS {
        return;
    }

    for (k, &g) in members.iter().enumerate() {
        if inv_weights[k] > 0.0 && utils[k] > EPS {
            let util_share = unmet_util * (inv_weights[k] / w_sum);
            unmet_bid[g] += util_share / utils[k];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_prices() -> [f64; NUM_MT_GOODS] {
        let mut p = [0.0; NUM_MT_GOODS];
        for i in 0..NUM_MT_GOODS {
            p[i] = GOOD_SPECS[i].base_price;
        }
        p
    }

    #[test]
    fn cheapest_good_drains_first_when_spread_exceeds_band() {
        let mut prices = base_prices();
        prices[GOOD_GRAIN] = 2.0; // util_price = 2.0 / 1.00 = 2.00
        prices[GOOD_FISH] = 2.5; // util_price = 2.5 / 0.95 = 2.6316 (> 8% spread)
        prices[GOOD_LIVESTOCK] = 4.0; // util_price = 4.0 / 1.15 = 3.4783

        // Case 1: grain alone covers all demand -> 100% grain, 0% fish/livestock.
        let mut stock = [0.0; NUM_MT_GOODS];
        stock[GOOD_GRAIN] = 50.0;
        stock[GOOD_FISH] = 50.0;
        stock[GOOD_LIVESTOCK] = 50.0;

        let r1 = substitute_buy(
            SubGroup::Food,
            40.0,
            1_000.0,
            &mut stock,
            &prices,
            1.0,
            DEFAULT_BAND_DELTA,
            DEFAULT_BAND_GAMMA,
        );
        assert!((r1.bought_qty[GOOD_GRAIN] - 40.0).abs() < 1e-12);
        assert_eq!(r1.bought_qty[GOOD_FISH], 0.0);
        assert_eq!(r1.bought_qty[GOOD_LIVESTOCK], 0.0);
        assert!((stock[GOOD_GRAIN] - 10.0).abs() < 1e-12);
        assert!((r1.fulfilled_util - 40.0).abs() < 1e-12);
        assert!(r1.unmet_util < 1e-12);
        assert!((r1.spent - 80.0).abs() < 1e-12);

        // Case 2: demand exceeds grain stock -> grain drains 100% first, then cascades to fish.
        let mut stock2 = [0.0; NUM_MT_GOODS];
        stock2[GOOD_GRAIN] = 50.0;
        stock2[GOOD_FISH] = 100.0;
        stock2[GOOD_LIVESTOCK] = 100.0;

        let r2 = substitute_buy(
            SubGroup::Food,
            80.0,
            1_000.0,
            &mut stock2,
            &prices,
            1.0,
            DEFAULT_BAND_DELTA,
            DEFAULT_BAND_GAMMA,
        );
        assert!((r2.bought_qty[GOOD_GRAIN] - 50.0).abs() < 1e-12);
        assert!(stock2[GOOD_GRAIN] == 0.0);
        let expected_fish_qty = 30.0 / 0.95;
        assert!((r2.bought_qty[GOOD_FISH] - expected_fish_qty).abs() < 1e-12);
        assert_eq!(r2.bought_qty[GOOD_LIVESTOCK], 0.0);
        assert!((r2.fulfilled_util - 80.0).abs() < 1e-12);
        assert!(r2.unmet_util < 1e-12);
        let expected_spend = 50.0 * 2.0 + expected_fish_qty * 2.5;
        assert!((r2.spent - expected_spend).abs() < 1e-12);
    }

    #[test]
    fn narrow_band_smoothly_splits_without_pingpong() {
        let mut prices = base_prices();
        // Set 3% utility-price spread: grain util_price = 2.50, fish util_price = 2.575.
        prices[GOOD_GRAIN] = 2.50;
        prices[GOOD_FISH] = 2.575 * 0.95;
        prices[GOOD_LIVESTOCK] = 10.0; // far outside band

        let mut stock = [0.0; NUM_MT_GOODS];
        stock[GOOD_GRAIN] = 100.0;
        stock[GOOD_FISH] = 100.0;
        stock[GOOD_LIVESTOCK] = 100.0;

        let r = substitute_buy(
            SubGroup::Food,
            50.0,
            1_000.0,
            &mut stock,
            &prices,
            1.0,
            DEFAULT_BAND_DELTA,
            DEFAULT_BAND_GAMMA,
        );
        let u_grain = r.bought_qty[GOOD_GRAIN] * 1.00;
        let u_fish = r.bought_qty[GOOD_FISH] * 0.95;

        assert!(u_grain > 0.0 && u_fish > 0.0, "both goods within 3% band must share demand");
        assert!(u_grain > u_fish, "cheaper good must receive larger utility share");
        assert_eq!(r.bought_qty[GOOD_LIVESTOCK], 0.0);

        // Verify exact power-weight ratio (p_min / p_fish)^gamma.
        let expected_ratio = (2.50_f64 / 2.575_f64).powf(DEFAULT_BAND_GAMMA);
        assert!(((u_fish / u_grain) - expected_ratio).abs() < 1e-12);
        assert!((r.fulfilled_util - 50.0).abs() < 1e-12);
        assert!(r.unmet_util < 1e-12);
        let exact_spent = r.bought_qty[GOOD_GRAIN] * prices[GOOD_GRAIN]
            + r.bought_qty[GOOD_FISH] * prices[GOOD_FISH];
        assert!((r.spent - exact_spent).abs() < 1e-12);

        // Anti-ping-pong check: crossing grain=2.50 from fish=2.49 to fish=2.51 changes share smoothly.
        let mut shares = [0.0f64; 2];
        for (idx, fish_up) in [2.49_f64, 2.51_f64].iter().enumerate() {
            let mut p = base_prices();
            p[GOOD_GRAIN] = 2.50;
            p[GOOD_FISH] = fish_up * 0.95;
            let mut s = [0.0; NUM_MT_GOODS];
            s[GOOD_GRAIN] = 100.0;
            s[GOOD_FISH] = 100.0;
            let res = substitute_buy(
                SubGroup::Food,
                20.0,
                1_000.0,
                &mut s,
                &p,
                1.0,
                DEFAULT_BAND_DELTA,
                DEFAULT_BAND_GAMMA,
            );
            shares[idx] = (res.bought_qty[GOOD_GRAIN] * 1.0) / res.fulfilled_util;
        }
        assert!(
            (shares[1] - shares[0]).abs() < 0.10,
            "tiny price crossing must not trigger discontinuous 0%/100% jump: {:?}",
            shares
        );
        assert!(shares[0] > 0.45 && shares[0] < 0.50);
        assert!(shares[1] > 0.50 && shares[1] < 0.55);
    }

    #[test]
    fn coal_displaces_timber_by_utility_price() {
        let prices = base_prices(); // timber = 3.2 (u=1.0 -> 3.20), coal = 5.0 (u=1.8 -> 2.7778)
        assert!(prices[GOOD_COAL] > prices[GOOD_TIMBER]);
        assert!(
            prices[GOOD_COAL] / member_utility(SubGroup::Fuel, GOOD_COAL, 1.0)
                < prices[GOOD_TIMBER] / member_utility(SubGroup::Fuel, GOOD_TIMBER, 1.0)
        );

        // Pre-coal era: only timber is stocked.
        let mut stock_pre = [0.0; NUM_MT_GOODS];
        stock_pre[GOOD_TIMBER] = 100.0;
        let ref_pre = group_ref_util_price(SubGroup::Fuel, &prices, &stock_pre, 1.0);
        assert!((ref_pre - 3.2).abs() < 1e-12);
        let r_pre = substitute_buy(
            SubGroup::Fuel,
            30.0,
            1_000.0,
            &mut stock_pre,
            &prices,
            1.0,
            DEFAULT_BAND_DELTA,
            DEFAULT_BAND_GAMMA,
        );
        assert!((r_pre.bought_qty[GOOD_TIMBER] - 30.0).abs() < 1e-12);
        assert_eq!(r_pre.bought_qty[GOOD_COAL], 0.0);

        // Coal unlocked: coal utility price (2.778) beats timber (3.20) by > 8%, taking 100%.
        let mut stock_coal = [0.0; NUM_MT_GOODS];
        stock_coal[GOOD_TIMBER] = 100.0;
        stock_coal[GOOD_COAL] = 50.0;
        let ref_coal = group_ref_util_price(SubGroup::Fuel, &prices, &stock_coal, 1.0);
        assert!((ref_coal - (5.0 / 1.8)).abs() < 1e-12);

        let r_coal = substitute_buy(
            SubGroup::Fuel,
            54.0,
            1_000.0,
            &mut stock_coal,
            &prices,
            1.0,
            DEFAULT_BAND_DELTA,
            DEFAULT_BAND_GAMMA,
        );
        assert!((r_coal.bought_qty[GOOD_COAL] - 30.0).abs() < 1e-12);
        assert_eq!(r_coal.bought_qty[GOOD_TIMBER], 0.0);
        assert!((r_coal.fulfilled_util - 54.0).abs() < 1e-12);
        assert!((r_coal.spent - 150.0).abs() < 1e-12);
    }

    #[test]
    fn fulfilled_group_emits_zero_unmet_and_shortage_attributes_by_inverse_price() {
        let mut prices = base_prices();
        prices[GOOD_GRAIN] = 2.0; // u=1.00 -> util_p = 2.0, inv = 0.500
        prices[GOOD_LIVESTOCK] = 4.6; // u=1.15 -> util_p = 4.0, inv = 0.250
        prices[GOOD_FISH] = 7.6; // u=0.95 -> util_p = 8.0, inv = 0.125

        // Part A: grain is sold out (stock = 0), but fish fully meets demand -> zero pseudo-unmet.
        let mut stock = [0.0; NUM_MT_GOODS];
        stock[GOOD_FISH] = 100.0;
        let r = substitute_buy(
            SubGroup::Food,
            47.5,
            1_000.0,
            &mut stock,
            &prices,
            1.0,
            DEFAULT_BAND_DELTA,
            DEFAULT_BAND_GAMMA,
        );
        assert!(r.unmet_util <= 1e-12);

        let mut unmet_bid = [0.0; NUM_MT_GOODS];
        attribute_unmet_to_goods(SubGroup::Food, r.unmet_util, &prices, 1.0, &mut unmet_bid);
        assert!(unmet_bid.iter().all(|&v| v == 0.0));

        // Sub-epsilon dust also emits zero unmet bid.
        attribute_unmet_to_goods(SubGroup::Food, 5e-13, &prices, 1.0, &mut unmet_bid);
        assert!(unmet_bid.iter().all(|&v| v == 0.0));

        // Part B: genuine shortage of 35.0 utility -> weights 4/7 : 2/7 : 1/7.
        attribute_unmet_to_goods(SubGroup::Food, 35.0, &prices, 1.0, &mut unmet_bid);
        let u_grain = unmet_bid[GOOD_GRAIN] * 1.00;
        let u_livestock = unmet_bid[GOOD_LIVESTOCK] * 1.15;
        let u_fish = unmet_bid[GOOD_FISH] * 0.95;

        assert!((u_grain - 20.0).abs() < 1e-12);
        assert!((u_livestock - 10.0).abs() < 1e-12);
        assert!((u_fish - 5.0).abs() < 1e-12);
        assert!(((u_grain + u_livestock + u_fish) - 35.0).abs() < 1e-12);
        assert!((unmet_bid[GOOD_GRAIN] - 20.0).abs() < 1e-12);
        assert!((unmet_bid[GOOD_LIVESTOCK] - (10.0 / 1.15)).abs() < 1e-12);
        assert!((unmet_bid[GOOD_FISH] - (5.0 / 0.95)).abs() < 1e-12);
    }

    #[test]
    fn budget_constraint_and_cold_fur_utility_and_exact_conservation() {
        // 1. Fur utility scaling with LHMA in both Fiber and ComfortCloth.
        for grp in [SubGroup::Fiber, SubGroup::ComfortCloth] {
            assert!((member_utility(grp, GOOD_FUR, 0.75) - 0.90).abs() < 1e-12);
            assert!((member_utility(grp, GOOD_FUR, 1.00) - 0.90).abs() < 1e-12);
            let mid = member_utility(grp, GOOD_FUR, 1.40);
            assert!((mid - 1.20).abs() < 1e-12);
            assert!((member_utility(grp, GOOD_FUR, 1.80) - 1.50).abs() < 1e-12);
            assert!((member_utility(grp, GOOD_FUR, 2.60) - 1.50).abs() < 1e-12);
        }

        // In warm climate (lhma=1.0), wool (2.5/1.0=2.5) beats fur (3.0/0.9=3.333).
        // In cold climate (lhma=2.2), fur (3.0/1.5=2.0) beats wool (2.5/1.0=2.5).
        let mut p_fiber = base_prices();
        p_fiber[GOOD_WOOL] = 2.5;
        p_fiber[GOOD_COTTON] = 4.0;
        p_fiber[GOOD_FUR] = 3.0;

        let mut s_warm = [0.0; NUM_MT_GOODS];
        s_warm[GOOD_WOOL] = 50.0;
        s_warm[GOOD_FUR] = 50.0;
        let r_warm = substitute_buy(
            SubGroup::Fiber,
            20.0,
            500.0,
            &mut s_warm,
            &p_fiber,
            1.0,
            DEFAULT_BAND_DELTA,
            DEFAULT_BAND_GAMMA,
        );
        assert!((r_warm.bought_qty[GOOD_WOOL] - 20.0).abs() < 1e-12);
        assert_eq!(r_warm.bought_qty[GOOD_FUR], 0.0);

        let mut s_cold = [0.0; NUM_MT_GOODS];
        s_cold[GOOD_WOOL] = 50.0;
        s_cold[GOOD_FUR] = 50.0;
        let r_cold = substitute_buy(
            SubGroup::Fiber,
            30.0,
            500.0,
            &mut s_cold,
            &p_fiber,
            2.2,
            DEFAULT_BAND_DELTA,
            DEFAULT_BAND_GAMMA,
        );
        assert!((r_cold.bought_qty[GOOD_FUR] - 20.0).abs() < 1e-12);
        assert_eq!(r_cold.bought_qty[GOOD_WOOL], 0.0);

        // 2. Tight budget + partial narrow-band stock exhaustion + exact conservation.
        let mut prices = base_prices();
        prices[GOOD_GRAIN] = 2.00; // util_p = 2.00
        prices[GOOD_FISH] = 2.04 * 0.95; // util_p = 2.04 (2% spread, inside narrow band)
        prices[GOOD_LIVESTOCK] = 2.60 * 1.15; // util_p = 2.60 (outside initial band)

        let init_stock = {
            let mut s = [0.0; NUM_MT_GOODS];
            s[GOOD_GRAIN] = 10.0; // drains mid-way inside narrow band
            s[GOOD_FISH] = 200.0;
            s[GOOD_LIVESTOCK] = 200.0;
            s
        };
        let mut stock = init_stock;
        let req_util = 100.0;
        let budget = 50.0;

        let r = substitute_buy(
            SubGroup::Food,
            req_util,
            budget,
            &mut stock,
            &prices,
            1.0,
            DEFAULT_BAND_DELTA,
            DEFAULT_BAND_GAMMA,
        );

        // Cheaper good drains completely before fish takes the rest of the tight budget.
        assert!(stock[GOOD_GRAIN] == 0.0);
        assert!((r.bought_qty[GOOD_GRAIN] - 10.0).abs() < 1e-12);
        assert!(r.bought_qty[GOOD_FISH] > 0.0);
        assert_eq!(r.bought_qty[GOOD_LIVESTOCK], 0.0);

        // Exact budget cap and exact conservation identities.
        assert!((r.spent - budget).abs() < 1e-12);
        let recomputed_spent: f64 = (0..NUM_MT_GOODS)
            .map(|g| r.bought_qty[g] * prices[g])
            .sum();
        let recomputed_util: f64 = (0..NUM_MT_GOODS)
            .map(|g| r.bought_qty[g] * member_utility(SubGroup::Food, g, 1.0))
            .sum();
        assert!((r.spent - recomputed_spent).abs() < 1e-12);
        assert!((r.fulfilled_util - recomputed_util).abs() < 1e-12);
        assert!(((r.fulfilled_util + r.unmet_util) - req_util).abs() < 1e-12);
        for g in 0..NUM_MT_GOODS {
            assert!((stock[g] + r.bought_qty[g] - init_stock[g]).abs() < 1e-12);
        }

        // 3. Catalog, clamping, UI-8 mapping, and empty-stock RF1 reference price safety.
        assert_eq!(GOOD_SPECS.len(), NUM_MT_GOODS);
        assert_eq!(ALL_SUB_GROUPS.len(), NUM_SUB_GROUPS);
        for g in 0..NUM_MT_GOODS {
            assert_eq!(GOOD_SPECS[g].id as usize, g);
            assert!(good_to_ui8(g) < crate::params::NUM_GOODS);
            let lo = (GOOD_SPECS[g].base_price * 0.25).max(0.5);
            let hi = GOOD_SPECS[g].base_price * 6.0;
            assert!((clamp_good_price(g, 0.01) - lo).abs() < 1e-12);
            assert!((clamp_good_price(g, 10_000.0) - hi).abs() < 1e-12);
            assert!(clamp_good_price(g, f64::NAN).is_finite());
        }
        let zero_stock = [0.0; NUM_MT_GOODS];
        for grp in ALL_SUB_GROUPS {
            let ref_p = group_ref_util_price(grp, &prices, &zero_stock, 1.0);
            assert!(ref_p.is_finite() && ref_p > 0.0);
        }
    }
}
