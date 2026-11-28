//! Single source of truth for every economic constant.
//!
//! Numeric values mirror `gameplay_ui/tools/econ_params.py` (ADR-0049 contract)
//! verbatim.  Vic3-only constants are additive and do not alter parity results.

#![allow(dead_code)]

pub const NUM_GOODS: usize = 8;
pub const NUM_TIERS: usize = 3;
pub const NUM_PROFESSIONS: usize = 16;
pub const NUM_BUILDINGS: usize = 8;
pub const NUM_TAX_KINDS: usize = 6;

pub const GOODS: [&str; NUM_GOODS] = [
    "food", "daily", "tool", "clothleather", "drink", "utensil", "treasure", "spice",
];

pub const TIERS: [&str; NUM_TIERS] = ["lower", "middle", "upper"];

pub const PROFESSIONS: [&str; NUM_PROFESSIONS] = [
    "Peasant", "Farmer", "Laborer", "Miner", "Artisan", "Shopkeeper", "Clerk", "Bureaucrat",
    "Officer", "ClergyLow", "ClergyHigh", "Aristocrat", "Capitalist", "Merchant", "Soldier",
    "Intellectual",
];

/// Profession -> UI tier.  The roll-up is strict: no profession contributes to two tiers.
pub const PROF_TIER: [usize; NUM_PROFESSIONS] = [
    0, 0, 0, 0, // Peasant, Farmer, Laborer, Miner -> lower
    1, 1, 1, 1, // Artisan, Shopkeeper, Clerk, Bureaucrat -> middle
    2, 1, 2, 2, // Officer->upper, ClergyLow->middle, ClergyHigh->upper, Aristocrat->upper
    2, 2, 0, 1, // Capitalist, Merchant upper; Soldier lower; Intellectual middle
];

pub const BUILDINGS: [&str; NUM_BUILDINGS] = [
    "subsistence_farm",
    "commercial_estate",
    "workshop",
    "mine",
    "market_town",
    "port_road",
    "bureau_temple",
    "barracks",
];

/// Primary output good of each building.  Infrastructure/administrative buildings
/// produce no commodity but raise MAPI / literacy / manpower respectively.
pub const BUILDING_GOOD: [Option<usize>; NUM_BUILDINGS] = [
    Some(0), // subsistence_farm -> food
    Some(0), // commercial_estate -> food
    Some(3), // workshop -> clothleather (or the local speciality)
    Some(2), // mine -> tool
    None,    // market_town
    None,    // port_road
    None,    // bureau_temple
    None,    // barracks
];

pub const PM_MULTIPLIER: [f64; 3] = [1.0, 1.35, 1.80];

pub const TAX_NAMES: [&str; NUM_TAX_KINDS] = [
    "income", "poll", "land", "consumption", "tariff", "corvee",
];

// --------------------------------------------------------------- [需求 / 生产]
pub const PRICE: [f64; NUM_GOODS] = [3.0, 3.5, 2.5, 4.0, 4.0, 8.0, 18.0, 12.0];

pub const NEEDS: [[f64; NUM_GOODS]; NUM_TIERS] = [
    [4.5, 1.2, 0.8, 0.8, 0.50, 0.6, 0.20, 0.06],
    [5.5, 1.8, 1.2, 1.4, 1.00, 1.2, 0.60, 0.16],
    [6.5, 2.4, 1.6, 2.4, 2.00, 2.0, 1.60, 0.40],
];

pub const STEP_WEIGHTS: [f64; 4] = [0.55, 0.75, 0.90, 1.00];
pub const TIER_TOP: [[f64; 4]; NUM_TIERS] = [
    [0.85, 0.40, 0.20, 0.00],
    [1.00, 0.65, 0.45, 0.20],
    [1.00, 0.95, 0.85, 0.70],
];

/// Good -> tier index (food, life, comfort, luxury).
pub const GOOD_TIER: [usize; NUM_GOODS] = [0, 1, 1, 2, 2, 2, 3, 3];

/// Per-good top-of-ladder satisfaction: `TIER_TOP[tier][good_tier]`.
pub const TOP: [[f64; NUM_GOODS]; NUM_TIERS] = [
    [0.85, 0.40, 0.40, 0.20, 0.20, 0.20, 0.00, 0.00],
    [1.00, 0.65, 0.65, 0.45, 0.45, 0.45, 0.20, 0.20],
    [1.00, 0.95, 0.95, 0.85, 0.85, 0.85, 0.70, 0.70],
];

pub const OVER_CAP: f64 = 2.0;
pub const K_JOB_PER_DEV: f64 = 3.5;
pub const K_LAND_ELASTICITY: f64 = 1.0;

pub const SOL_GROUP_W: [f64; 4] = [4.5, 1.5, 0.566667, 0.4];

pub const fn sol_target(tier: usize) -> f64 {
    let t = TIER_TOP[tier];
    SOL_GROUP_W[0] * t[0]
        + SOL_GROUP_W[1] * (t[1] + t[1])
        + SOL_GROUP_W[2] * (t[2] + t[2] + t[2])
        + SOL_GROUP_W[3] * (t[3] + t[3])
}

pub const SOL_TARGET: [f64; NUM_TIERS] = [sol_target(0), sol_target(1), sol_target(2)];

pub const fn basket_per_k(tier: usize) -> f64 {
    let mut i = 0;
    let mut sum = 0.0;
    while i < NUM_GOODS {
        sum += NEEDS[tier][i] * TOP[tier][i] * PRICE[i];
        i += 1;
    }
    sum / 1000.0
}

pub const BASKET_PER_K: [f64; NUM_TIERS] = [
    basket_per_k(0),
    basket_per_k(1),
    basket_per_k(2),
];

// --------------------------------------------------------------- [存量 / 价格]
pub const STOCK_CAP_YEARS: f64 = 1.0;
pub const INIT_STOCK_SHARE: f64 = 0.5;
pub const LOSS_RATE_PER_YEAR: [f64; NUM_GOODS] = [
    0.12, 0.05, 0.02, 0.02, 0.02, 0.05, 0.02, 0.02,
];
pub const TRADE_REF_SHARE: f64 = 0.5;
pub const PRICE_REF_AVG_SHARE: f64 = 1.0;
pub const PRICE_TARGET_K: f64 = 0.8;
pub const PRICE_SMOOTH: f64 = 0.25;
pub const PRICE_HARD_MIN: f64 = 0.25;
pub const PRICE_HARD_MAX: f64 = 4.0;

// --------------------------------------------------------------- [贸易 / 商人]
pub const TRADE_COST_PER_HOP: f64 = 0.05;
pub const POLICY_FREIGHT: [f64; 3] = [0.03, 0.05, 0.08];
pub const POLICY_TARIFF: [f64; 3] = [0.02, 0.05, 0.12];
pub const POLICY_DEFAULT: u8 = 1;

pub const MER_POP_SHARE: f64 = 0.05;
pub const MER_CAPITAL_SHARE: f64 = 0.30;
pub const MER_MARGIN: f64 = 0.02;
pub const MER_STOCK_YEARS: f64 = 0.5;
pub const MER_LOCAL_CAP_YEARS: f64 = 2.0;
pub const MER_PROD_SHARE: f64 = 1.0 - MER_POP_SHARE;

// --------------------------------------------------------------- [人口 / 迁移]
pub const POP_BIRTH_MONTH: f64 = 0.003;
pub const POP_DEATH_MONTH: f64 = 0.0025;
pub const POP_HUNGER_K: f64 = 3.0;
pub const POP_DEATH_MONTH_MAX: f64 = 0.020833;
pub const POP_SOL_SENS: f64 = 0.10;
pub const POP_SOL_SPAN: f64 = 4.0;
pub const POP_FLOOR: f64 = 0.1;
pub const POP_HUNGER_W: [f64; NUM_TIERS] = [1.0, 0.5, 0.2];
// Legacy Parity threshold. Vic3 applies its historical annual rates in monthly steps.
pub const MIGRATE_MIN_SOL_DELTA: f64 = 0.001;
pub const MIGRATE_RATE: f64 = 0.002;
pub const MIGRATE_CAP: f64 = 0.01;
pub const MIGRATE_POLE_CAP: f64 = 0.05;
pub const MIGRATE_POLE_FLOOR: f64 = 1.0;

// --------------------------------------------------------------- [税 / Vic3]
pub const TAX_DEFAULT: f64 = 0.10;
pub const TAX_MAX: f64 = 0.40;
pub const NU_HIRE: f64 = 0.05;
pub const NU_FIRE: f64 = 0.10;
pub const LITERACY_BONUS: f64 = 1.5;
pub const DEVASTATION_SOL_PENALTY: f64 = 2.0;
pub const DEVASTATION_MAPI_PENALTY: f64 = 0.80;
pub const MAPI_MIN: f64 = 0.05;
pub const MAPI_MAX: f64 = 1.0;

#[inline]
pub fn clamp(v: f64, lo: f64, hi: f64) -> f64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else if v.is_nan() {
        lo
    } else {
        v
    }
}

#[inline]
pub fn good_index(name: &str) -> Option<usize> {
    GOODS.iter().position(|g| *g == name)
}
