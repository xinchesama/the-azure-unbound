//! MEIOU & Taxes v3.0 42-industry specialization catalog, 16-slot province
//! production kernel, 1444 labor-balanced initialization, seasonal curves,
//! 50/50 input fill buffer, skill evolution, and mine depletion.
//!
//! All hot-path monthly production routines perform strictly zero heap allocations.

use super::geography::{
    BldgMods, ProvGeo, MONSOON_NONE, TEMP_ARCTIC, TEMP_ARID, TEMP_TROPICAL, TERRAIN_DRYLANDS,
    TERRAIN_HIGHLANDS, TERRAIN_HILLS, TERRAIN_STEPPE,
};
use super::goods::{
    SubGroup, GOOD_ARMAMENTS, GOOD_CHINAWARE, GOOD_CLOTH, GOOD_CLOVES, GOOD_COAL, GOOD_COCOA,
    GOOD_COFFEE, GOOD_COMMERCE, GOOD_CONSUMER_GOODS, GOOD_COPPER, GOOD_COTTON, GOOD_DYES,
    GOOD_FISH, GOOD_FUR, GOOD_GEMS, GOOD_GLASS, GOOD_GOLD, GOOD_GRAIN, GOOD_INCENSE,
    GOOD_INDUSTRIAL_GOODS, GOOD_IRON, GOOD_IVORY, GOOD_KNOWLEDGE, GOOD_LIVESTOCK,
    GOOD_NAVAL_SUPPLIES, GOOD_PAPER, GOOD_SALT, GOOD_SHIPS, GOOD_SILK, GOOD_SLAVES, GOOD_SPECS,
    GOOD_SPICES, GOOD_SUGAR, GOOD_TEA, GOOD_TIMBER, GOOD_TOBACCO, GOOD_TROPICAL_WOOD, GOOD_WINE,
    GOOD_WOOL, NUM_MT_GOODS, NUM_SUB_GROUPS,
};

pub const MAX_SLOTS: usize = 16;

// ------------------------------------------------ Property categories (7)
pub const NUM_PROP_CATS: usize = 7;
pub const PROP_AGR: u8 = 0;
pub const PROP_FOR: u8 = 1;
pub const PROP_EXT: u8 = 2;
pub const PROP_FISH: u8 = 3;
pub const PROP_IND: u8 = 4;
pub const PROP_COMM: u8 = 5;
pub const PROP_ACAD: u8 = 6;

// ------------------------------------------------------ Labor kinds (7)
pub const NUM_LABOR_KINDS: usize = 7;
pub const LAB_R: u8 = 0;
pub const LAB_NM: u8 = 1;
pub const LAB_UL: u8 = 2;
pub const LAB_BG: u8 = 3;
pub const LAB_NO: u8 = 4;
pub const LAB_CL: u8 = 5;
pub const LAB_LT: u8 = 6;

/// Base MT worker participation share (`0.666` before military drafting).
pub const BASE_LABOR_PARTICIPATION: f64 = 0.666;
/// Effective MT labor scaling per class (`[R, NM, UL, BG, NO, CL, LT]`).
pub const BASE_LABOR_VAL: [f64; NUM_LABOR_KINDS] = [0.135, 0.135, 0.135, 4.25, 3.60, 1.20, 0.60];

// ----------------------------------------------- 42 MT Industry Specializations
pub const NUM_INDUSTRY_KINDS: usize = 42;

// Rural / Primary (0..=29)
pub const IND_CROP: u8 = 0;
pub const IND_RICE: u8 = 1;
pub const IND_PASTORAL: u8 = 2;
pub const IND_NOMAD: u8 = 3;
pub const IND_FISHERY: u8 = 4;
pub const IND_SALT: u8 = 5;
pub const IND_TIMBER: u8 = 6;
pub const IND_TROPICAL_WOOD: u8 = 7;
pub const IND_FUR_GAME: u8 = 8;
pub const IND_IVORY: u8 = 9;
pub const IND_COAL: u8 = 10;
pub const IND_IRON: u8 = 11;
pub const IND_COPPER: u8 = 12;
pub const IND_GOLD: u8 = 13;
pub const IND_GEMS: u8 = 14;
pub const IND_WINE: u8 = 15;
pub const IND_TEA: u8 = 16;
pub const IND_COFFEE: u8 = 17;
pub const IND_SUGAR: u8 = 18;
pub const IND_TOBACCO: u8 = 19;
pub const IND_COCOA: u8 = 20;
pub const IND_SPICES: u8 = 21;
pub const IND_CLOVES: u8 = 22;
pub const IND_INCENSE: u8 = 23;
pub const IND_DYES: u8 = 24;
pub const IND_SERICULTURE: u8 = 25;
pub const IND_COTTON: u8 = 26;
pub const IND_NAVAL_SUPPLIES: u8 = 27;
pub const IND_SLAVES: u8 = 28;
pub const IND_COTTAGE: u8 = 29;

// Urban / Industrial / Commercial / Academic (30..=41)
pub const IND_HOUSEWARE: u8 = 30;
pub const IND_TEXTILE: u8 = 31;
pub const IND_METALWORK: u8 = 32;
pub const IND_ARMAMENTS: u8 = 33;
pub const IND_SHIPBUILDING: u8 = 34;
pub const IND_PAPER: u8 = 35;
pub const IND_GLASS: u8 = 36;
pub const IND_CHINAWARE: u8 = 37;
pub const IND_LUXURY_CLOTH: u8 = 38;
pub const IND_URBAN_COMMERCE: u8 = 39;
pub const IND_RELIGIOUS_LEARNING: u8 = 40;
pub const IND_HIGHER_LEARNING: u8 = 41;

/// Per-province production slot state (16 fixed slots per province).
#[derive(Debug, Clone, Copy, Default)]
pub struct IndustrySlot {
    pub kind: u8,
    pub prop_cat: u8,
    pub size: f64,
    pub size_cur: f64,
    pub soph: f64,
    pub skill_cap: f64,
    pub month_income: f64,
    pub month_spend: f64,
    pub year_income: f64,
    pub year_spend: f64,
}

/// Static immutable definition of one MT industry specialization.
#[derive(Debug, Clone, Copy)]
pub struct IndustryTemplate {
    pub kind: u8,
    pub code: &'static str,
    pub prop_cat: u8,
    pub labor_kind: u8,
    pub base_labor: f64,
    /// Substitution-group inputs `(SubGroup, annual_qty_per_size)`.
    pub inputs: &'static [(SubGroup, f64)],
    /// Exact direct-good inputs `(good_id, annual_qty_per_size)` used where
    /// an industry requires a specific good (e.g. `dyes` or `paper`) without
    /// pulling in unrelated group members or creating a `silk` self-loop.
    pub direct_inputs: &'static [(usize, f64)],
    /// Annual outputs `(good_id, annual_qty_per_size)` (up to 4 entries).
    pub outputs: &'static [(usize, f64)],
    pub is_seasonal: bool,
    pub is_mine: bool,
    pub is_rural_job: bool,
}

static TEMPLATES: [IndustryTemplate; NUM_INDUSTRY_KINDS] = [
    // 0: Crop (exact MT base ~1.35 grain/size, dynamic grain/wool price-spread adjustment)
    IndustryTemplate {
        kind: IND_CROP,
        code: "crop",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 1.0,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_GRAIN, 1.35), (GOOD_WOOL, 0.35), (GOOD_TIMBER, 0.06)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 1: Rice (wet/monsoon high-yield cereal)
    IndustryTemplate {
        kind: IND_RICE,
        code: "rice",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 1.6,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_GRAIN, 2.60), (GOOD_TIMBER, 0.06)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 2: Settled pastoral
    IndustryTemplate {
        kind: IND_PASTORAL,
        code: "pastoral",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 1.0,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[
            (GOOD_LIVESTOCK, 1.15),
            (GOOD_WOOL, 0.70),
            (GOOD_SALT, 0.08),
            (GOOD_TIMBER, 0.05),
        ],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 3: Nomad pastoral
    IndustryTemplate {
        kind: IND_NOMAD,
        code: "nomad",
        prop_cat: PROP_AGR,
        labor_kind: LAB_NM,
        base_labor: 0.5,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[
            (GOOD_LIVESTOCK, 0.85),
            (GOOD_WOOL, 0.35),
            (GOOD_SALT, 0.08),
            (GOOD_TIMBER, 0.05),
        ],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 4: Fishery
    IndustryTemplate {
        kind: IND_FISHERY,
        code: "fishery",
        prop_cat: PROP_FISH,
        labor_kind: LAB_R,
        base_labor: 0.7,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_FISH, 1.35), (GOOD_SALT, 0.08)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 5: Salt works (sea & rock salt)
    IndustryTemplate {
        kind: IND_SALT,
        code: "salt",
        prop_cat: PROP_EXT,
        labor_kind: LAB_R,
        base_labor: 0.65,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_SALT, 1.75)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 6: Timber & fuelwood (dynamic fuel/timber spread adjustment)
    IndustryTemplate {
        kind: IND_TIMBER,
        code: "timber",
        prop_cat: PROP_FOR,
        labor_kind: LAB_R,
        base_labor: 1.0,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_TIMBER, 2.40)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 7: Tropical hardwood
    IndustryTemplate {
        kind: IND_TROPICAL_WOOD,
        code: "tropical_wood",
        prop_cat: PROP_FOR,
        labor_kind: LAB_R,
        base_labor: 1.0,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_TROPICAL_WOOD, 1.15), (GOOD_TIMBER, 0.60)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 8: Fur & hunting game
    IndustryTemplate {
        kind: IND_FUR_GAME,
        code: "fur_game",
        prop_cat: PROP_FOR,
        labor_kind: LAB_R,
        base_labor: 1.0,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_FUR, 1.10), (GOOD_LIVESTOCK, 0.65), (GOOD_TIMBER, 0.12)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 9: Ivory hunting
    IndustryTemplate {
        kind: IND_IVORY,
        code: "ivory",
        prop_cat: PROP_FOR,
        labor_kind: LAB_R,
        base_labor: 0.8,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_IVORY, 0.28), (GOOD_LIVESTOCK, 0.40)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 10: Coal mine (exact MT 4.0+ output/size, era-gated via `coal_era_factor`)
    IndustryTemplate {
        kind: IND_COAL,
        code: "coal",
        prop_cat: PROP_EXT,
        labor_kind: LAB_R,
        base_labor: 0.8,
        inputs: &[(SubGroup::Timber, 0.20)],
        direct_inputs: &[],
        outputs: &[(GOOD_COAL, 5.40)],
        is_seasonal: false,
        is_mine: true,
        is_rural_job: true,
    },
    // 11: Iron mine
    IndustryTemplate {
        kind: IND_IRON,
        code: "iron",
        prop_cat: PROP_EXT,
        labor_kind: LAB_R,
        base_labor: 0.8,
        inputs: &[(SubGroup::Timber, 0.30)],
        direct_inputs: &[],
        outputs: &[(GOOD_IRON, 1.25)],
        is_seasonal: false,
        is_mine: true,
        is_rural_job: true,
    },
    // 12: Copper mine
    IndustryTemplate {
        kind: IND_COPPER,
        code: "copper",
        prop_cat: PROP_EXT,
        labor_kind: LAB_R,
        base_labor: 0.8,
        inputs: &[(SubGroup::Timber, 0.30)],
        direct_inputs: &[],
        outputs: &[(GOOD_COPPER, 1.20)],
        is_seasonal: false,
        is_mine: true,
        is_rural_job: true,
    },
    // 13: Gold & silver bullion mine (85% minted @ 10 ducats/unit, 15% market `GOOD_GOLD`)
    IndustryTemplate {
        kind: IND_GOLD,
        code: "gold",
        prop_cat: PROP_EXT,
        labor_kind: LAB_R,
        base_labor: 0.5,
        inputs: &[(SubGroup::Timber, 0.60)],
        direct_inputs: &[],
        outputs: &[(GOOD_GOLD, 1.20)],
        is_seasonal: false,
        is_mine: true,
        is_rural_job: true,
    },
    // 14: Gems mine
    IndustryTemplate {
        kind: IND_GEMS,
        code: "gems",
        prop_cat: PROP_EXT,
        labor_kind: LAB_R,
        base_labor: 0.6,
        inputs: &[(SubGroup::Timber, 0.30)],
        direct_inputs: &[],
        outputs: &[(GOOD_GEMS, 0.32)],
        is_seasonal: false,
        is_mine: true,
        is_rural_job: true,
    },
    // 15: Viticulture (wine)
    IndustryTemplate {
        kind: IND_WINE,
        code: "wine",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.7,
        inputs: &[(SubGroup::Timber, 0.15)],
        direct_inputs: &[],
        outputs: &[(GOOD_WINE, 1.15), (GOOD_GRAIN, 0.35)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 16: Tea plantation
    IndustryTemplate {
        kind: IND_TEA,
        code: "tea",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.7,
        inputs: &[(SubGroup::Timber, 0.12)],
        direct_inputs: &[],
        outputs: &[(GOOD_TEA, 0.85), (GOOD_GRAIN, 0.20)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 17: Coffee plantation
    IndustryTemplate {
        kind: IND_COFFEE,
        code: "coffee",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.7,
        inputs: &[(SubGroup::Timber, 0.12)],
        direct_inputs: &[],
        outputs: &[(GOOD_COFFEE, 0.80), (GOOD_GRAIN, 0.15)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 18: Sugar plantation
    IndustryTemplate {
        kind: IND_SUGAR,
        code: "sugar",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.7,
        inputs: &[(SubGroup::Timber, 0.20), (SubGroup::Metal, 0.08)],
        direct_inputs: &[],
        outputs: &[(GOOD_SUGAR, 1.10)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 19: Tobacco cashcrop
    IndustryTemplate {
        kind: IND_TOBACCO,
        code: "tobacco",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.7,
        inputs: &[(SubGroup::Timber, 0.12)],
        direct_inputs: &[],
        outputs: &[(GOOD_TOBACCO, 0.90)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 20: Cocoa plantation
    IndustryTemplate {
        kind: IND_COCOA,
        code: "cocoa",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.65,
        inputs: &[(SubGroup::Timber, 0.12)],
        direct_inputs: &[],
        outputs: &[(GOOD_COCOA, 0.42)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 21: Spices cultivation
    IndustryTemplate {
        kind: IND_SPICES,
        code: "spices",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.6,
        inputs: &[(SubGroup::Timber, 0.15), (SubGroup::Metal, 0.05)],
        direct_inputs: &[],
        outputs: &[(GOOD_SPICES, 0.45)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 22: Cloves cultivation
    IndustryTemplate {
        kind: IND_CLOVES,
        code: "cloves",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.6,
        inputs: &[(SubGroup::Timber, 0.15), (SubGroup::Metal, 0.05)],
        direct_inputs: &[],
        outputs: &[(GOOD_CLOVES, 0.36)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 23: Incense harvesting
    IndustryTemplate {
        kind: IND_INCENSE,
        code: "incense",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.6,
        inputs: &[(SubGroup::Timber, 0.10)],
        direct_inputs: &[],
        outputs: &[(GOOD_INCENSE, 0.50)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 24: Dyes cultivation
    IndustryTemplate {
        kind: IND_DYES,
        code: "dyes",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 0.85,
        inputs: &[(SubGroup::Industrial, 0.08)],
        direct_inputs: &[],
        outputs: &[(GOOD_DYES, 0.65)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 25: Sericulture (direct `silk`, strictly ZERO silk input!)
    IndustryTemplate {
        kind: IND_SERICULTURE,
        code: "sericulture",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 1.0,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_SILK, 0.45)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 26: Cotton farming
    IndustryTemplate {
        kind: IND_COTTON,
        code: "cotton",
        prop_cat: PROP_AGR,
        labor_kind: LAB_R,
        base_labor: 1.0,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_COTTON, 2.40), (GOOD_GRAIN, 0.25)],
        is_seasonal: true,
        is_mine: false,
        is_rural_job: true,
    },
    // 27: Naval supplies (tar, pitch, hemp, masts)
    IndustryTemplate {
        kind: IND_NAVAL_SUPPLIES,
        code: "naval_supplies",
        prop_cat: PROP_FOR,
        labor_kind: LAB_R,
        base_labor: 0.85,
        inputs: &[(SubGroup::Timber, 0.25)],
        direct_inputs: &[],
        outputs: &[(GOOD_NAVAL_SUPPLIES, 1.35)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 28: Slaves (51 active slave-producing provinces only; non-European/colonial labor credit)
    IndustryTemplate {
        kind: IND_SLAVES,
        code: "slaves",
        prop_cat: PROP_EXT,
        labor_kind: LAB_R,
        base_labor: 0.6,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_SLAVES, 0.55)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 29: Rural cottage industry (`LAB_R`, outputs cloth/consumer/industrial weighted by price^2)
    IndustryTemplate {
        kind: IND_COTTAGE,
        code: "cottage",
        prop_cat: PROP_IND,
        labor_kind: LAB_R,
        base_labor: 1.0,
        inputs: &[
            (SubGroup::Fiber, 0.35),
            (SubGroup::Fuel, 0.25),
            (SubGroup::Metal, 0.12),
            (SubGroup::Timber, 0.30),
        ],
        direct_inputs: &[],
        outputs: &[
            (GOOD_CLOTH, 1.35),
            (GOOD_CONSUMER_GOODS, 1.15),
            (GOOD_INDUSTRIAL_GOODS, 1.00),
        ],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: true,
    },
    // 30: Urban houseware (`consumer_goods`)
    IndustryTemplate {
        kind: IND_HOUSEWARE,
        code: "houseware",
        prop_cat: PROP_IND,
        labor_kind: LAB_UL,
        base_labor: 1.0,
        inputs: &[
            (SubGroup::Fuel, 0.25),
            (SubGroup::Metal, 0.12),
            (SubGroup::Timber, 0.28),
        ],
        direct_inputs: &[],
        outputs: &[(GOOD_CONSUMER_GOODS, 1.85)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 31: Urban textile (`cloth`)
    IndustryTemplate {
        kind: IND_TEXTILE,
        code: "textile",
        prop_cat: PROP_IND,
        labor_kind: LAB_UL,
        base_labor: 1.0,
        inputs: &[(SubGroup::Fiber, 1.35)],
        direct_inputs: &[],
        outputs: &[(GOOD_CLOTH, 2.35)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 32: Metalwork (`industrial_goods` + `armaments`)
    IndustryTemplate {
        kind: IND_METALWORK,
        code: "metalwork",
        prop_cat: PROP_IND,
        labor_kind: LAB_UL,
        base_labor: 1.0,
        inputs: &[
            (SubGroup::Fuel, 0.45),
            (SubGroup::Metal, 0.40),
            (SubGroup::Timber, 0.15),
        ],
        direct_inputs: &[],
        outputs: &[(GOOD_INDUSTRIAL_GOODS, 1.75), (GOOD_ARMAMENTS, 0.25)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 33: Armaments foundry (`armaments`)
    IndustryTemplate {
        kind: IND_ARMAMENTS,
        code: "armaments",
        prop_cat: PROP_IND,
        labor_kind: LAB_UL,
        base_labor: 1.0,
        inputs: &[
            (SubGroup::Fuel, 0.45),
            (SubGroup::Metal, 0.35),
            (SubGroup::Industrial, 0.20),
        ],
        direct_inputs: &[],
        outputs: &[(GOOD_ARMAMENTS, 1.85)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 34: Shipbuilding (`ships`)
    IndustryTemplate {
        kind: IND_SHIPBUILDING,
        code: "shipbuilding",
        prop_cat: PROP_IND,
        labor_kind: LAB_UL,
        base_labor: 1.0,
        inputs: &[
            (SubGroup::Fiber, 0.55),
            (SubGroup::Timber, 0.55),
            (SubGroup::Metal, 0.12),
        ],
        direct_inputs: &[(GOOD_NAVAL_SUPPLIES, 0.40)],
        outputs: &[(GOOD_SHIPS, 1.45)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 35: Paper mill (`paper`)
    IndustryTemplate {
        kind: IND_PAPER,
        code: "paper",
        prop_cat: PROP_IND,
        labor_kind: LAB_UL,
        base_labor: 1.0,
        inputs: &[
            (SubGroup::Fiber, 0.55),
            (SubGroup::Fuel, 0.22),
            (SubGroup::Timber, 0.22),
        ],
        direct_inputs: &[],
        outputs: &[(GOOD_PAPER, 2.15)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 36: Glassworks (`glass`)
    IndustryTemplate {
        kind: IND_GLASS,
        code: "glass",
        prop_cat: PROP_IND,
        labor_kind: LAB_UL,
        base_labor: 1.0,
        inputs: &[(SubGroup::Fuel, 0.65), (SubGroup::Metal, 0.08)],
        direct_inputs: &[],
        outputs: &[(GOOD_GLASS, 1.85)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 37: Chinaware kilns (`chinaware`)
    IndustryTemplate {
        kind: IND_CHINAWARE,
        code: "chinaware",
        prop_cat: PROP_IND,
        labor_kind: LAB_UL,
        base_labor: 1.0,
        inputs: &[(SubGroup::Fuel, 0.55), (SubGroup::Timber, 0.15)],
        direct_inputs: &[(GOOD_DYES, 0.12)],
        outputs: &[(GOOD_CHINAWARE, 1.45)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 38: Luxury cloth (`cloth` + `consumer_goods` using `[Fiber]` + `dyes` + `[Industrial]`, ZERO silk loop!)
    IndustryTemplate {
        kind: IND_LUXURY_CLOTH,
        code: "luxury_cloth",
        prop_cat: PROP_IND,
        labor_kind: LAB_UL,
        base_labor: 1.0,
        inputs: &[(SubGroup::Fiber, 1.25), (SubGroup::Industrial, 0.18)],
        direct_inputs: &[(GOOD_DYES, 0.18)],
        outputs: &[(GOOD_CLOTH, 1.50), (GOOD_CONSUMER_GOODS, 1.20)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 39: Urban commerce (`commerce` = good 37)
    IndustryTemplate {
        kind: IND_URBAN_COMMERCE,
        code: "urban_commerce",
        prop_cat: PROP_COMM,
        labor_kind: LAB_BG,
        base_labor: 1.0,
        inputs: &[(SubGroup::Industrial, 0.10)],
        direct_inputs: &[],
        outputs: &[(GOOD_COMMERCE, 1.80)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 40: Religious learning (`knowledge` using `LAB_CL`, strictly ZERO inputs!)
    IndustryTemplate {
        kind: IND_RELIGIOUS_LEARNING,
        code: "religious_learning",
        prop_cat: PROP_ACAD,
        labor_kind: LAB_CL,
        base_labor: 1.0,
        inputs: &[],
        direct_inputs: &[],
        outputs: &[(GOOD_KNOWLEDGE, 2.20)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
    // 41: Higher learning (`knowledge` using `LAB_LT`, inputs `paper` + `[ComfortCloth]` + `[Industrial]`)
    IndustryTemplate {
        kind: IND_HIGHER_LEARNING,
        code: "higher_learning",
        prop_cat: PROP_ACAD,
        labor_kind: LAB_LT,
        base_labor: 1.0,
        inputs: &[(SubGroup::ComfortCloth, 0.15), (SubGroup::Industrial, 0.12)],
        direct_inputs: &[(GOOD_PAPER, 0.25)],
        outputs: &[(GOOD_KNOWLEDGE, 3.00)],
        is_seasonal: false,
        is_mine: false,
        is_rural_job: false,
    },
];

/// Static lookup for one of the 42 MT industry specializations.
#[inline]
pub fn template(kind: u8) -> &'static IndustryTemplate {
    let idx = (kind as usize).min(NUM_INDUSTRY_KINDS - 1);
    &TEMPLATES[idx]
}

// Each 12-month curve sums to EXACTLY 12.000000 (unit annual mean).
const SEASON_TEMPERATE: [f64; 12] = [
    0.55, 0.55, 0.65, 0.85, 1.00, 1.20, 1.45, 1.60, 1.55, 1.25, 0.75, 0.60,
];
const SEASON_MONSOON: [f64; 12] = [
    0.60, 0.60, 0.70, 0.80, 0.90, 1.05, 1.30, 1.45, 1.50, 1.45, 1.00, 0.65,
];
const SEASON_TROPICAL: [f64; 12] = [
    0.92, 0.92, 0.96, 1.00, 1.05, 1.08, 1.08, 1.06, 1.04, 1.03, 0.94, 0.92,
];
const SEASON_ARID: [f64; 12] = [
    0.75, 0.80, 0.95, 1.15, 1.30, 1.15, 0.85, 0.85, 1.15, 1.25, 1.00, 0.80,
];
const SEASON_ARCTIC: [f64; 12] = [
    0.40, 0.40, 0.50, 0.70, 1.00, 1.50, 1.90, 1.90, 1.50, 1.10, 0.65, 0.45,
];

/// Seasonal harvest multiplier for calendar `month` (`1..=12`), climate temperature,
/// and monsoon band. Exact 12-month average is `1.000000` for every climate.
#[inline]
pub fn seasonal_factor(month: u8, climate_temp: u8, climate_monsoon: u8) -> f64 {
    let idx = if month == 0 {
        0
    } else {
        ((month - 1) % 12) as usize
    };
    if climate_monsoon != MONSOON_NONE {
        SEASON_MONSOON[idx]
    } else {
        match climate_temp {
            TEMP_TROPICAL => SEASON_TROPICAL[idx],
            TEMP_ARID => SEASON_ARID[idx],
            TEMP_ARCTIC => SEASON_ARCTIC[idx],
            _ => SEASON_TEMPERATE[idx],
        }
    }
}

/// Coal mining era availability factor: `0.05` pre-1600, smooth ramp `1600..1750` to `1.0`.
#[inline]
pub fn coal_era_factor(year: i32) -> f64 {
    if year <= 1600 {
        0.05
    } else if year >= 1750 {
        1.0
    } else {
        let t = (year - 1600) as f64 / 150.0;
        let smooth = t * t * (3.0 - 2.0 * t);
        0.05 + 0.95 * smooth
    }
}

/// Slave trade era factor: `1.0` pre-1750, smooth exponential decay after 1750 (floor `0.05`).
#[inline]
pub fn slave_era_factor(year: i32) -> f64 {
    if year <= 1750 {
        1.0
    } else {
        let dt = (year - 1750) as f64;
        (-0.025 * dt).exp().clamp(0.05, 1.0)
    }
}

/// Exact MT 50/50 input shortage buffer: `(50 + sum(fill_i * 100)) / (50 + 100 * N)`.
/// Returns `1.0` when `N == 0` (zero-input industries).
#[inline]
pub fn fill_factor_50_50(input_fills_0_to_1: &[f64]) -> f64 {
    let n = input_fills_0_to_1.len();
    if n == 0 {
        return 1.0;
    }
    let mut sum = 0.0;
    for &f in input_fills_0_to_1 {
        let clamped = if f.is_finite() { f.clamp(0.0, 1.0) } else { 0.0 };
        sum += clamped * 100.0;
    }
    (50.0 + sum) / (50.0 + 100.0 * n as f64)
}

#[inline]
fn effective_base_labor(kind: u8, geo: &ProvGeo) -> f64 {
    let mut base = template(kind).base_labor;
    if kind == IND_SALT && !geo.coastal {
        base *= 0.85;
    }
    base
}

/// Annual labor demand of one slot using exact MT skill reduction `min(3.0, 100 / max(10, soph))`.
#[inline]
pub fn slot_labor_demand(slot: &IndustrySlot, geo: &ProvGeo) -> f64 {
    if !slot.size.is_finite() || slot.size <= 0.0 {
        return 0.0;
    }
    let soph = if slot.soph.is_finite() {
        slot.soph.max(10.0)
    } else {
        100.0
    };
    let skill_mult = (100.0 / soph).min(3.0);
    skill_mult * effective_base_labor(slot.kind, geo) * slot.size
}

/// Exact MT input consumption multiplier for sophistication `soph`:
/// `if soph >= 100 { 0.25 * soph / 100 + 0.75 } else { 1.0 }`.
#[inline]
pub fn slot_input_mult(soph: f64) -> f64 {
    if !soph.is_finite() || soph < 100.0 {
        1.0
    } else {
        0.25 * (soph / 100.0) + 0.75
    }
}

/// Annual skill (`soph`) evolution toward `target_cap` matching MT `Prod_DoSophChange`:
/// `< cap => +0.02 * (cap - soph) + 0.2`, `> cap => * 0.99`.
#[inline]
pub fn evolve_skill(slot: &mut IndustrySlot, target_cap: f64) {
    let cap = if target_cap.is_finite() {
        target_cap.max(10.0)
    } else {
        100.0
    };
    slot.skill_cap = cap;
    let cur = if slot.soph.is_finite() {
        slot.soph.max(10.0)
    } else {
        100.0
    };
    if cur < cap {
        slot.soph = (cur + 0.02 * (cap - cur) + 0.2).min(cap);
    } else if cur > cap {
        slot.soph = (cur * 0.99).max(cap);
    } else {
        slot.soph = cap;
    }
}

/// Baseline un-drafted MT effective labor supply `[R, NM, UL, BG, NO, CL, LT]`
/// from six-class population `[sf, nm, re, bg, no, cl]` (in thousands).
#[inline]
pub fn base_labor_supply(pop: &[f64; 6]) -> [f64; NUM_LABOR_KINDS] {
    let sf = pop[0].max(0.0);
    let nm = pop[1].max(0.0);
    let re = pop[2].max(0.0);
    let bg = pop[3].max(0.0);
    let no = pop[4].max(0.0);
    let cl = pop[5].max(0.0);
    let lt = 0.01 * re;
    [
        sf * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_R as usize],
        nm * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_NM as usize],
        re * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_UL as usize],
        bg * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_BG as usize],
        no * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_NO as usize],
        cl * BASE_LABOR_PARTICIPATION * BASE_LABOR_VAL[LAB_CL as usize],
        lt * BASE_LABOR_VAL[LAB_LT as usize],
    ]
}

/// Natural resource capacity limits `[Agr, For, Ext, Fish]` combining static geography,
/// read-only Canglong building overlays, irrigation level, and active mine productivity.
pub fn province_resource_caps(
    geo: &ProvGeo,
    bldg: &BldgMods,
    irrigation_lvl: f64,
    mine_prod: f64,
) -> [f64; 4] {
    let pop_rural_wk = (geo.pop_1444[0] + geo.pop_1444[1]).max(0.0)
        * BASE_LABOR_PARTICIPATION
        * BASE_LABOR_VAL[LAB_R as usize];

    let irr_mult = 1.0 + 0.08 * irrigation_lvl.max(0.0);
    let base_agr = (geo.bt0.max(1.0)
        * 5.0
        * geo.land_fertility.max(0.15)
        * (1.0 + 0.25 * geo.river_factor.max(0.0)))
    .max(pop_rural_wk * 1.45)
    .max(2.0);
    let agr_cap = base_agr * irr_mult * bldg.agr_cap_mult;

    let base_for = (geo.bt0.max(1.0) * 4.0 * geo.forest_potential.max(0.05))
        .max(pop_rural_wk * 0.40 * geo.forest_potential.max(0.10))
        .max(0.5);
    let for_cap = base_for * if bldg.has_mills { 1.15 } else { 1.0 };

    let has_mineral = matches!(
        geo.trade_good_id as usize,
        GOOD_IRON | GOOD_COPPER | GOOD_GOLD | GOOD_GEMS | GOOD_SALT | GOOD_COAL | GOOD_SLAVES
    ) || geo.has_latent_coal;
    let mineral_mult = if has_mineral { 2.5 } else { 0.45 };
    let elev_bonus = 1.0 + 0.8 * geo.elevation.clamp(0.0, 1.0);
    let base_ext = (geo.bt0.max(1.0) * 3.0 * mineral_mult * elev_bonus)
        .max(if has_mineral { pop_rural_wk * 0.60 } else { 1.5 })
        .max(1.0);
    let ext_cap = base_ext * mine_prod.clamp(0.1, 10.0) * bldg.ext_cap_mult;

    let water_score = if geo.coastal { 1.5 } else { 0.0 }
        + if geo.lakeside { 0.6 } else { 0.0 }
        + 0.45 * geo.river_factor.max(0.0)
        + if geo.trade_good_id as usize == GOOD_FISH {
            1.2
        } else {
            0.0
        };
    let fish_cap = if water_score > 0.05 {
        let base_fish = (geo.bt0.max(1.0) * 2.5 * water_score)
            .max(pop_rural_wk * 0.35 * water_score.min(2.0));
        base_fish * bldg.naval_eff_mult
    } else {
        0.0
    };

    [agr_cap, for_cap, ext_cap, fish_cap]
}

#[inline]
fn is_rice_climate(geo: &ProvGeo) -> bool {
    geo.climate_monsoon != MONSOON_NONE
        || (geo.climate_temp == TEMP_TROPICAL && geo.land_fertility >= 0.80)
}

/// Maps a province's EU4 `trade_good_id` (`0..36`) to its canonical MT industry specialization.
#[inline]
pub fn specialty_industry_for_good(good_id: u8, geo: &ProvGeo) -> u8 {
    match good_id as usize {
        GOOD_GRAIN => {
            if is_rice_climate(geo) {
                IND_RICE
            } else {
                IND_CROP
            }
        }
        GOOD_LIVESTOCK | GOOD_WOOL => IND_PASTORAL,
        GOOD_FISH => IND_FISHERY,
        GOOD_SALT => IND_SALT,
        GOOD_COTTON => IND_COTTON,
        GOOD_FUR => IND_FUR_GAME,
        GOOD_TIMBER => IND_TIMBER,
        GOOD_COAL => IND_COAL,
        GOOD_TROPICAL_WOOD => IND_TROPICAL_WOOD,
        GOOD_IRON => IND_IRON,
        GOOD_COPPER => IND_COPPER,
        GOOD_CLOTH => IND_TEXTILE,
        GOOD_CONSUMER_GOODS => IND_HOUSEWARE,
        GOOD_WINE => IND_WINE,
        GOOD_TEA => IND_TEA,
        GOOD_COFFEE => IND_COFFEE,
        GOOD_SUGAR => IND_SUGAR,
        GOOD_TOBACCO => IND_TOBACCO,
        GOOD_PAPER => IND_PAPER,
        GOOD_GLASS => IND_GLASS,
        GOOD_NAVAL_SUPPLIES => IND_NAVAL_SUPPLIES,
        GOOD_SHIPS => IND_SHIPBUILDING,
        GOOD_INDUSTRIAL_GOODS => IND_METALWORK,
        GOOD_ARMAMENTS => IND_ARMAMENTS,
        GOOD_SILK => IND_SERICULTURE,
        GOOD_CHINAWARE => IND_CHINAWARE,
        GOOD_GEMS => IND_GEMS,
        GOOD_IVORY => IND_IVORY,
        GOOD_DYES => IND_DYES,
        GOOD_SPICES => IND_SPICES,
        GOOD_CLOVES => IND_CLOVES,
        GOOD_COCOA => IND_COCOA,
        GOOD_INCENSE => IND_INCENSE,
        GOOD_GOLD => IND_GOLD,
        GOOD_SLAVES => IND_SLAVES,
        _ => IND_CROP,
    }
}

/// Assemble up to 16 opening industry slots balanced to ~95–96% of 1444 labor supply.
///
/// Returns `(slots, num_slots, base_size_per_dev, mil_post_size_0)` where
/// `base_size_per_dev = [kappa_tax, kappa_prod, kappa_mp]`.
pub fn init_province_slots(
    geo: &ProvGeo,
    pop: &[f64; 6],
    year: i32,
) -> ([IndustrySlot; MAX_SLOTS], u8, [f64; 3], f64) {
    let wk = base_labor_supply(pop);
    let spec_kind = specialty_industry_for_good(geo.trade_good_id, geo);
    let spec_tpl = template(spec_kind);

    // Reserve guaranteed slots for Nomad, Commerce, Religious Learning, and Higher Learning
    // so optional rural/urban specializations can never crowd them out.
    let need_nm = wk[LAB_NM as usize] > 1e-9;
    let need_bg = wk[LAB_BG as usize] > 1e-9;
    let need_cl = wk[LAB_CL as usize] > 1e-9;
    let need_lt = wk[LAB_LT as usize] > 1e-9;
    let reserved = usize::from(need_nm)
        + usize::from(need_bg)
        + usize::from(need_cl)
        + usize::from(need_lt);
    let flex_budget = MAX_SLOTS.saturating_sub(reserved);

    // Collect rural (`LAB_R`) candidates as `(kind, weight)`.
    let mut r_cands = [(0u8, 0.0f64); MAX_SLOTS];
    let mut r_len = 0usize;
    let push_cand = |arr: &mut [(u8, f64); MAX_SLOTS], len: &mut usize, kind: u8, w: f64| {
        if *len >= MAX_SLOTS || w <= 0.0 {
            return;
        }
        for entry in arr.iter().take(*len) {
            if entry.0 == kind {
                return;
            }
        }
        arr[*len] = (kind, w);
        *len += 1;
    };

    if wk[LAB_R as usize] > 1e-9 {
        // 1. Province specialty rural slot (guaranteed first).
        if spec_tpl.labor_kind == LAB_R {
            let spec_w = if matches!(spec_kind, IND_CROP | IND_RICE | IND_PASTORAL) {
                0.44
            } else if spec_kind == IND_SLAVES {
                0.14
            } else {
                0.28
            };
            push_cand(&mut r_cands, &mut r_len, spec_kind, spec_w);
        }
        // 2. Staple food crop.
        let staple_crop = if is_rice_climate(geo) {
            IND_RICE
        } else {
            IND_CROP
        };
        push_cand(&mut r_cands, &mut r_len, staple_crop, 0.42);
        // 3. Pastoral livestock & wool.
        if geo.land_fertility >= 0.22
            || matches!(
                geo.terrain,
                TERRAIN_STEPPE | TERRAIN_HILLS | TERRAIN_HIGHLANDS | TERRAIN_DRYLANDS
            )
        {
            push_cand(&mut r_cands, &mut r_len, IND_PASTORAL, 0.13);
        }
        // 4. Local timber/fuelwood (ensure regional fuel availability).
        if geo.forest_potential >= 0.08 {
            push_cand(&mut r_cands, &mut r_len, IND_TIMBER, 0.11);
        }
        // 5. Fishery along coasts, lakes, and major rivers.
        if geo.coastal || geo.lakeside || geo.river_factor >= 0.35 {
            push_cand(&mut r_cands, &mut r_len, IND_FISHERY, 0.08);
        }
        // 6. Rural cottage industry.
        push_cand(&mut r_cands, &mut r_len, IND_COTTAGE, 0.10);
        // 7. Latent coal seam (small pre-1600 footprint, scales strongly in industrial era).
        if geo.has_latent_coal {
            let coal_w = 0.04 + 0.28 * coal_era_factor(year);
            push_cand(&mut r_cands, &mut r_len, IND_COAL, coal_w);
        }
        // 8. Secondary sea salt for sizable coastal provinces.
        if geo.coastal && geo.bt0 >= 5.0 {
            push_cand(&mut r_cands, &mut r_len, IND_SALT, 0.05);
        }
    }

    // Collect urban (`LAB_UL`) candidates as `(kind, weight)`.
    let mut u_cands = [(0u8, 0.0f64); MAX_SLOTS];
    let mut u_len = 0usize;
    if wk[LAB_UL as usize] > 1e-9 {
        // 1. Province specialty urban slot (guaranteed first).
        if spec_tpl.labor_kind == LAB_UL {
            push_cand(&mut u_cands, &mut u_len, spec_kind, 0.34);
        }
        // 2. Core urban triad: textile, houseware, metalwork.
        push_cand(&mut u_cands, &mut u_len, IND_TEXTILE, 0.30);
        push_cand(&mut u_cands, &mut u_len, IND_HOUSEWARE, 0.25);
        push_cand(&mut u_cands, &mut u_len, IND_METALWORK, 0.20);
        // 3. Optional high-tier urban specializations for larger cities/ports.
        if geo.coastal && (geo.cot_level >= 1 || geo.bp0 >= 6.0) {
            push_cand(&mut u_cands, &mut u_len, IND_SHIPBUILDING, 0.12);
        }
        if geo.cot_level >= 2 || geo.bp0 >= 10.0 {
            push_cand(&mut u_cands, &mut u_len, IND_LUXURY_CLOTH, 0.12);
        }
        if geo.bm0 >= 5.0 || geo.bp0 >= 10.0 {
            push_cand(&mut u_cands, &mut u_len, IND_ARMAMENTS, 0.10);
        }
    }

    // Trim lowest-priority optional candidates if `r_len + u_len > flex_budget`,
    // always keeping at least the top-priority specialty + core slots of each side.
    while r_len + u_len > flex_budget {
        if r_len > u_len && r_len > 3 {
            r_len -= 1;
        } else if u_len > 3 {
            u_len -= 1;
        } else if r_len > 1 {
            r_len -= 1;
        } else if u_len > 1 {
            u_len -= 1;
        } else {
            break;
        }
    }

    let mut slots = [IndustrySlot::default(); MAX_SLOTS];
    let mut n = 0usize;

    let make_slot = |kind: u8, size: f64| -> IndustrySlot {
        let tpl = template(kind);
        IndustrySlot {
            kind,
            prop_cat: tpl.prop_cat,
            size,
            size_cur: size,
            soph: 100.0,
            skill_cap: 100.0,
            month_income: 0.0,
            month_spend: 0.0,
            year_income: 0.0,
            year_spend: 0.0,
        }
    };

    // Emit `LAB_R` slots balanced to 96% of `wk[LAB_R]`.
    if r_len > 0 {
        let target_r = 0.96 * wk[LAB_R as usize];
        let w_sum: f64 = r_cands[..r_len].iter().map(|c| c.1).sum();
        if w_sum > 0.0 {
            for &(kind, w) in &r_cands[..r_len] {
                if n >= MAX_SLOTS {
                    break;
                }
                let labor_share = target_r * (w / w_sum);
                let size = labor_share / effective_base_labor(kind, geo);
                slots[n] = make_slot(kind, size);
                n += 1;
            }
        }
    }

    // Emit `LAB_NM` slot balanced to 96% of `wk[LAB_NM]`.
    if need_nm && n < MAX_SLOTS {
        let size = (0.96 * wk[LAB_NM as usize]) / effective_base_labor(IND_NOMAD, geo);
        slots[n] = make_slot(IND_NOMAD, size);
        n += 1;
    }

    // Emit `LAB_UL` slots balanced to 96% of `wk[LAB_UL]`.
    if u_len > 0 {
        let target_ul = 0.96 * wk[LAB_UL as usize];
        let w_sum: f64 = u_cands[..u_len].iter().map(|c| c.1).sum();
        if w_sum > 0.0 {
            for &(kind, w) in &u_cands[..u_len] {
                if n >= MAX_SLOTS {
                    break;
                }
                let labor_share = target_ul * (w / w_sum);
                let size = labor_share / effective_base_labor(kind, geo);
                slots[n] = make_slot(kind, size);
                n += 1;
            }
        }
    }

    // Emit `LAB_BG` commerce slot balanced to 96% of `wk[LAB_BG]`.
    if need_bg && n < MAX_SLOTS {
        let size = (0.96 * wk[LAB_BG as usize]) / effective_base_labor(IND_URBAN_COMMERCE, geo);
        slots[n] = make_slot(IND_URBAN_COMMERCE, size);
        n += 1;
    }

    // Emit `LAB_CL` religious learning slot balanced to 95% of `wk[LAB_CL]`.
    if need_cl && n < MAX_SLOTS {
        let size =
            (0.95 * wk[LAB_CL as usize]) / effective_base_labor(IND_RELIGIOUS_LEARNING, geo);
        slots[n] = make_slot(IND_RELIGIOUS_LEARNING, size);
        n += 1;
    }

    // Emit `LAB_LT` higher learning slot balanced to 95% of `wk[LAB_LT]`.
    if need_lt && n < MAX_SLOTS {
        let size = (0.95 * wk[LAB_LT as usize]) / effective_base_labor(IND_HIGHER_LEARNING, geo);
        slots[n] = make_slot(IND_HIGHER_LEARNING, size);
        n += 1;
    }

    // Compute relative dev-anchoring baselines (`base_size_per_dev = [kappa_tax, kappa_prod, kappa_mp]`).
    let mut rural_size_0 = 0.0;
    let mut urban_size_0 = 0.0;
    for slot in &slots[..n] {
        if template(slot.kind).is_rural_job {
            rural_size_0 += slot.size;
        } else {
            urban_size_0 += slot.size;
        }
    }

    let total_pop: f64 = pop.iter().copied().map(|x| x.max(0.0)).sum();
    let mil_post_size_0 = (geo.bm0.max(1.0) * 0.50 + total_pop * 0.015).max(0.50);

    let kappa_tax = rural_size_0.max(0.10) / geo.bt0.max(1.0);
    let kappa_prod = urban_size_0.max(0.10) / geo.bp0.max(1.0);
    let kappa_mp = mil_post_size_0 / geo.bm0.max(1.0);

    (slots, n as u8, [kappa_tax, kappa_prod, kappa_mp], mil_post_size_0)
}

/// Output of one province's monthly slot production pass (strictly stack-allocated).
#[derive(Debug, Clone, Copy)]
pub struct MonthProdResult {
    /// Market-bound physical quantities across all 38 goods this month.
    pub outputs: [f64; NUM_MT_GOODS],
    /// Per-slot market-bound output quantities aligned with `template(slot.kind).outputs`.
    pub slot_outputs: [[f64; 4]; MAX_SLOTS],
    /// Bullion minted directly into the money supply (`qty * 0.85 * 10.0` ducats).
    pub gold_minted_ducats: f64,
    /// Rural monthly food output `[grain, livestock, fish]` for farm reserve / DirectBuy.
    pub rural_food_output: [f64; 3],
    /// Monthly active mining volume (`size_cur / 12.0`) summed across `is_mine` slots.
    pub mined_size: f64,
}

impl Default for MonthProdResult {
    fn default() -> Self {
        Self {
            outputs: [0.0; NUM_MT_GOODS],
            slot_outputs: [[0.0; 4]; MAX_SLOTS],
            gold_minted_ducats: 0.0,
            rural_food_output: [0.0; 3],
            mined_size: 0.0,
        }
    }
}

#[inline]
fn valid_price(prices: &[f64; NUM_MT_GOODS], gid: usize) -> f64 {
    let p = prices[gid];
    if p.is_finite() && p > 1e-9 {
        p
    } else {
        GOOD_SPECS[gid].base_price.max(1.0)
    }
}

/// Zero-heap-allocation monthly production across all active slots of one province.
///
/// Applies `1/12` monthly cadence, climate seasonality, MT 50/50 `FillFactor`,
/// read-only `BldgMods`, `mine_prod`, devastation drag, `IND_GOLD` 85% minting
/// (`qty * 0.85 * 10.0`) / 15% market `GOOD_GOLD`, `IND_COTTAGE` price² weighting,
/// and dynamic crop/timber price-spread balancing.
#[allow(clippy::too_many_arguments)]
pub fn produce_month_slots(
    slots: &[IndustrySlot; MAX_SLOTS],
    num_slots: u8,
    geo: &ProvGeo,
    bldg: &BldgMods,
    month: u8,
    year: i32,
    mine_prod: f64,
    devastation_0_to_1: f64,
    group_fills: &[f64; NUM_SUB_GROUPS],
    good_fills: &[f64; NUM_MT_GOODS],
    prices: &[f64; NUM_MT_GOODS],
) -> MonthProdResult {
    let mut res = MonthProdResult::default();
    let n = (num_slots as usize).min(MAX_SLOTS);
    let dev_mult = 1.0 - 0.50 * devastation_0_to_1.clamp(0.0, 1.0);
    let season = seasonal_factor(month, geo.climate_temp, geo.climate_monsoon);
    let coal_era = coal_era_factor(year);
    let slave_era = slave_era_factor(year);
    let mine_mult = if mine_prod.is_finite() {
        mine_prod.clamp(0.0, 10.0)
    } else {
        1.0
    };
    let crop_fert_mult = 0.70 + 0.30 * geo.land_fertility.clamp(0.15, 2.0);

    for s in 0..n {
        let slot = &slots[s];
        if !slot.size_cur.is_finite() || slot.size_cur <= 0.0 {
            continue;
        }
        let tpl = template(slot.kind);

        // Stack-only input fill slice for MT 50/50 shortage buffer.
        let mut fills = [0.0f64; 8];
        let mut nf = 0usize;
        for &(grp, _) in tpl.inputs {
            if nf < fills.len() {
                fills[nf] = group_fills[grp as usize];
                nf += 1;
            }
        }
        for &(gid, _) in tpl.direct_inputs {
            if nf < fills.len() && gid < NUM_MT_GOODS {
                fills[nf] = good_fills[gid];
                nf += 1;
            }
        }
        let ff = fill_factor_50_50(&fills[..nf]);

        let mut eff = (slot.size_cur / 12.0) * ff * dev_mult;
        if tpl.is_seasonal {
            eff *= season;
        }
        if tpl.is_mine {
            eff *= mine_mult;
            res.mined_size += slot.size_cur / 12.0;
        }

        // Industry-specific geography, era, and read-only Canglong building overlays.
        match slot.kind {
            IND_COAL => eff *= coal_era,
            IND_SLAVES => eff *= slave_era,
            IND_SALT if !geo.coastal => eff *= 0.75,
            IND_CROP | IND_RICE => eff *= crop_fert_mult,
            _ => {}
        }
        match tpl.prop_cat {
            PROP_IND => {
                eff *= if slot.kind == IND_SHIPBUILDING {
                    bldg.naval_eff_mult
                } else {
                    bldg.ind_eff_mult
                };
            }
            PROP_COMM => eff *= bldg.comm_eff_mult,
            PROP_ACAD => eff *= bldg.acad_eff_mult,
            PROP_FISH => eff *= bldg.naval_eff_mult,
            PROP_EXT if bldg.has_shaft => eff *= 1.15,
            _ => {}
        }

        match slot.kind {
            IND_GOLD => {
                let raw_qty = eff * tpl.outputs[0].1;
                let minted_qty = raw_qty * 0.85;
                let market_qty = raw_qty * 0.15;
                res.gold_minted_ducats += minted_qty * 10.0;
                res.outputs[GOOD_GOLD] += market_qty;
                res.slot_outputs[s][0] = market_qty;
            }
            IND_COTTAGE => {
                let p0 = valid_price(prices, GOOD_CLOTH);
                let p1 = valid_price(prices, GOOD_CONSUMER_GOODS);
                let p2 = valid_price(prices, GOOD_INDUSTRIAL_GOODS);
                let s2 = p0 * p0 + p1 * p1 + p2 * p2;
                let weights = if s2 > 1e-12 {
                    [(p0 * p0) / s2, (p1 * p1) / s2, (p2 * p2) / s2]
                } else {
                    [1.0 / 3.0; 3]
                };
                for (k, &(gid, base_q)) in tpl.outputs.iter().enumerate() {
                    let qty = eff * base_q * weights[k];
                    res.outputs[gid] += qty;
                    res.slot_outputs[s][k] = qty;
                }
            }
            IND_CROP => {
                let p_grain = valid_price(prices, GOOD_GRAIN);
                let p_wool = valid_price(prices, GOOD_WOOL);
                let adj = ((p_grain / GOOD_SPECS[GOOD_GRAIN].base_price
                    - p_wool / GOOD_SPECS[GOOD_WOOL].base_price)
                    * 0.33)
                    .clamp(-0.33, 0.33);
                let q_grain = eff * tpl.outputs[0].1 * (1.0 + adj);
                let q_wool = eff * tpl.outputs[1].1 * (1.0 - adj);
                let q_timber = eff * tpl.outputs[2].1;
                res.outputs[GOOD_GRAIN] += q_grain;
                res.outputs[GOOD_WOOL] += q_wool;
                res.outputs[GOOD_TIMBER] += q_timber;
                res.slot_outputs[s][0] = q_grain;
                res.slot_outputs[s][1] = q_wool;
                res.slot_outputs[s][2] = q_timber;
                res.rural_food_output[GOOD_GRAIN] += q_grain;
            }
            IND_TROPICAL_WOOD => {
                let p_tw = valid_price(prices, GOOD_TROPICAL_WOOD);
                let p_tm = valid_price(prices, GOOD_TIMBER);
                let adj = ((p_tw / GOOD_SPECS[GOOD_TROPICAL_WOOD].base_price
                    - p_tm / GOOD_SPECS[GOOD_TIMBER].base_price)
                    * 0.33)
                    .clamp(-0.33, 0.33);
                let q_tw = eff * tpl.outputs[0].1 * (1.0 + adj);
                let q_tm = eff * tpl.outputs[1].1 * (1.0 - adj);
                res.outputs[GOOD_TROPICAL_WOOD] += q_tw;
                res.outputs[GOOD_TIMBER] += q_tm;
                res.slot_outputs[s][0] = q_tw;
                res.slot_outputs[s][1] = q_tm;
            }
            IND_TIMBER => {
                let p_tm = valid_price(prices, GOOD_TIMBER);
                let p_coal = valid_price(prices, GOOD_COAL);
                let adj = ((p_tm / GOOD_SPECS[GOOD_TIMBER].base_price
                    - p_coal / GOOD_SPECS[GOOD_COAL].base_price)
                    * 0.25)
                    .clamp(-0.20, 0.20);
                let q_tm = eff * tpl.outputs[0].1 * (1.0 + adj);
                res.outputs[GOOD_TIMBER] += q_tm;
                res.slot_outputs[s][0] = q_tm;
            }
            _ => {
                for (k, &(gid, base_q)) in tpl.outputs.iter().enumerate() {
                    let qty = eff * base_q;
                    res.outputs[gid] += qty;
                    res.slot_outputs[s][k] = qty;
                    if tpl.is_rural_job && gid < 3 {
                        res.rural_food_output[gid] += qty;
                    }
                }
            }
        }
    }

    res
}

/// Zero-copy hot-path variant of [`produce_month_slots`] that writes physical outputs
/// directly into caller buffers, avoiding 860-byte struct return/copies 2,890x/month.
/// Returns `(gold_minted_ducats, rural_food_output, mined_size)`.
#[allow(clippy::too_many_arguments)]
pub fn produce_month_slots_into(
    slots: &[IndustrySlot; MAX_SLOTS],
    num_slots: u8,
    geo: &ProvGeo,
    bldg: &BldgMods,
    month: u8,
    year: i32,
    mine_prod: f64,
    devastation_0_to_1: f64,
    group_fills: &[f64; NUM_SUB_GROUPS],
    good_fills: &[f64; NUM_MT_GOODS],
    prices: &[f64; NUM_MT_GOODS],
    outputs: &mut [f64; NUM_MT_GOODS],
    slot_outputs: &mut [[f64; 4]; MAX_SLOTS],
) -> (f64, [f64; 3], f64) {
    outputs.fill(0.0);
    let mut gold_minted_ducats = 0.0;
    let mut rural_food_output = [0.0f64; 3];
    let mut mined_size = 0.0;
    let n = (num_slots as usize).min(MAX_SLOTS);
    let dev_mult = 1.0 - 0.50 * devastation_0_to_1.clamp(0.0, 1.0);
    let season = seasonal_factor(month, geo.climate_temp, geo.climate_monsoon);
    let coal_era = coal_era_factor(year);
    let slave_era = slave_era_factor(year);
    let mine_mult = if mine_prod.is_finite() {
        mine_prod.clamp(0.0, 10.0)
    } else {
        1.0
    };
    let crop_fert_mult = 0.70 + 0.30 * geo.land_fertility.clamp(0.15, 2.0);

    for s in 0..n {
        slot_outputs[s] = [0.0; 4];
        let slot = &slots[s];
        if !slot.size_cur.is_finite() || slot.size_cur <= 0.0 {
            continue;
        }
        let tpl = template(slot.kind);

        let ff = if tpl.inputs.is_empty() && tpl.direct_inputs.is_empty() {
            1.0
        } else {
            let mut fills = [0.0f64; 8];
            let mut nf = 0usize;
            for &(grp, _) in tpl.inputs {
                if nf < fills.len() {
                    fills[nf] = group_fills[grp as usize];
                    nf += 1;
                }
            }
            for &(gid, _) in tpl.direct_inputs {
                if nf < fills.len() && gid < NUM_MT_GOODS {
                    fills[nf] = good_fills[gid];
                    nf += 1;
                }
            }
            fill_factor_50_50(&fills[..nf])
        };

        let mut eff = (slot.size_cur / 12.0) * ff * dev_mult;
        if tpl.is_seasonal {
            eff *= season;
        }
        if tpl.is_mine {
            eff *= mine_mult;
            mined_size += slot.size_cur / 12.0;
        }

        match slot.kind {
            IND_COAL => eff *= coal_era,
            IND_SLAVES => eff *= slave_era,
            IND_SALT if !geo.coastal => eff *= 0.75,
            IND_CROP | IND_RICE => eff *= crop_fert_mult,
            _ => {}
        }
        match tpl.prop_cat {
            PROP_IND => {
                eff *= if slot.kind == IND_SHIPBUILDING {
                    bldg.naval_eff_mult
                } else {
                    bldg.ind_eff_mult
                };
            }
            PROP_COMM => eff *= bldg.comm_eff_mult,
            PROP_ACAD => eff *= bldg.acad_eff_mult,
            PROP_FISH => eff *= bldg.naval_eff_mult,
            PROP_EXT if bldg.has_shaft => eff *= 1.15,
            _ => {}
        }

        match slot.kind {
            IND_GOLD => {
                let raw_qty = eff * tpl.outputs[0].1;
                let minted_qty = raw_qty * 0.85;
                let market_qty = raw_qty * 0.15;
                gold_minted_ducats += minted_qty * 10.0;
                outputs[GOOD_GOLD] += market_qty;
                slot_outputs[s][0] = market_qty;
            }
            IND_COTTAGE => {
                let p0 = valid_price(prices, GOOD_CLOTH);
                let p1 = valid_price(prices, GOOD_CONSUMER_GOODS);
                let p2 = valid_price(prices, GOOD_INDUSTRIAL_GOODS);
                let s2 = p0 * p0 + p1 * p1 + p2 * p2;
                let weights = if s2 > 1e-12 {
                    [(p0 * p0) / s2, (p1 * p1) / s2, (p2 * p2) / s2]
                } else {
                    [1.0 / 3.0; 3]
                };
                for (k, &(gid, base_q)) in tpl.outputs.iter().enumerate() {
                    let qty = eff * base_q * weights[k];
                    outputs[gid] += qty;
                    slot_outputs[s][k] = qty;
                }
            }
            IND_CROP => {
                let p_grain = valid_price(prices, GOOD_GRAIN);
                let p_wool = valid_price(prices, GOOD_WOOL);
                let adj = ((p_grain / GOOD_SPECS[GOOD_GRAIN].base_price
                    - p_wool / GOOD_SPECS[GOOD_WOOL].base_price)
                    * 0.33)
                    .clamp(-0.33, 0.33);
                let q_grain = eff * tpl.outputs[0].1 * (1.0 + adj);
                let q_wool = eff * tpl.outputs[1].1 * (1.0 - adj);
                let q_timber = eff * tpl.outputs[2].1;
                outputs[GOOD_GRAIN] += q_grain;
                outputs[GOOD_WOOL] += q_wool;
                outputs[GOOD_TIMBER] += q_timber;
                slot_outputs[s][0] = q_grain;
                slot_outputs[s][1] = q_wool;
                slot_outputs[s][2] = q_timber;
                rural_food_output[GOOD_GRAIN] += q_grain;
            }
            IND_TROPICAL_WOOD => {
                let p_tw = valid_price(prices, GOOD_TROPICAL_WOOD);
                let p_tm = valid_price(prices, GOOD_TIMBER);
                let adj = ((p_tw / GOOD_SPECS[GOOD_TROPICAL_WOOD].base_price
                    - p_tm / GOOD_SPECS[GOOD_TIMBER].base_price)
                    * 0.33)
                    .clamp(-0.33, 0.33);
                let q_tw = eff * tpl.outputs[0].1 * (1.0 + adj);
                let q_tm = eff * tpl.outputs[1].1 * (1.0 - adj);
                outputs[GOOD_TROPICAL_WOOD] += q_tw;
                outputs[GOOD_TIMBER] += q_tm;
                slot_outputs[s][0] = q_tw;
                slot_outputs[s][1] = q_tm;
            }
            IND_TIMBER => {
                let p_tm = valid_price(prices, GOOD_TIMBER);
                let p_coal = valid_price(prices, GOOD_COAL);
                let adj = ((p_tm / GOOD_SPECS[GOOD_TIMBER].base_price
                    - p_coal / GOOD_SPECS[GOOD_COAL].base_price)
                    * 0.25)
                    .clamp(-0.20, 0.20);
                let q_tm = eff * tpl.outputs[0].1 * (1.0 + adj);
                outputs[GOOD_TIMBER] += q_tm;
                slot_outputs[s][0] = q_tm;
            }
            _ => {
                for (k, &(gid, base_q)) in tpl.outputs.iter().enumerate() {
                    let qty = eff * base_q;
                    outputs[gid] += qty;
                    slot_outputs[s][k] = qty;
                    if tpl.is_rural_job && gid < 3 {
                        rural_food_output[gid] += qty;
                    }
                }
            }
        }
    }

    (gold_minted_ducats, rural_food_output, mined_size)
}

/// Annual mine vein depletion matching MT `SYS-Mine.txt`:
/// `mine_amount = (mine_amount - mined_size_year + 0.005 * mine_start).clamp(0.0, 1.5 * mine_start)`.
/// Returns `mine_prod = (mine_amount / 150.0).clamp(0.1, 10.0)` when `mine_start > 0.0`, else `1.0`.
#[inline]
pub fn step_mine_depletion(
    mine_amount: &mut f64,
    mine_start: f64,
    mined_size_year: f64,
) -> f64 {
    if !mine_start.is_finite() || mine_start <= 0.0 {
        return 1.0;
    }
    let cur = if mine_amount.is_finite() {
        *mine_amount
    } else {
        0.0
    };
    let mined = if mined_size_year.is_finite() && mined_size_year > 0.0 {
        mined_size_year
    } else {
        0.0
    };
    *mine_amount = (cur - mined + 0.005 * mine_start).clamp(0.0, mine_start * 1.5);
    (*mine_amount / 150.0).clamp(0.1, 10.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mt_econ::geography::{decode_bldg_mods, GeoData, TEMP_TEMPERATE};

    fn base_prices() -> [f64; NUM_MT_GOODS] {
        let mut p = [0.0; NUM_MT_GOODS];
        for i in 0..NUM_MT_GOODS {
            p[i] = GOOD_SPECS[i].base_price;
        }
        p
    }

    #[test]
    fn init_slots_matches_1444_labor_supply_without_mass_unemployment() {
        let geo_data = GeoData::load_embedded();

        // 1. Verify all 38 goods are produced by the 42-industry catalog, with zero silk loop
        //    and strictly zero inputs for Religious Learning.
        let mut covered = [false; NUM_MT_GOODS];
        for k in 0..NUM_INDUSTRY_KINDS {
            let tpl = template(k as u8);
            assert_eq!(tpl.kind as usize, k);
            assert!(!tpl.outputs.is_empty() && tpl.outputs.len() <= 4);
            for &(gid, q) in tpl.outputs {
                assert!(gid < NUM_MT_GOODS && q > 0.0);
                covered[gid] = true;
            }
            // No silk self-loop anywhere: no industry consumes silk/LuxCraft while producing silk/cloth.
            for &(gid, _) in tpl.direct_inputs {
                assert_ne!(gid, GOOD_SILK, "industry {} must not consume silk", tpl.code);
            }
            for &(grp, _) in tpl.inputs {
                assert_ne!(
                    grp,
                    SubGroup::LuxCraft,
                    "industry {} must not consume LuxCraft (silk loop guard)",
                    tpl.code
                );
            }
        }
        for (gid, &ok) in covered.iter().enumerate() {
            assert!(ok, "good {} ({}) has no producing industry", gid, GOOD_SPECS[gid].code);
        }

        let seri = template(IND_SERICULTURE);
        assert!(seri.inputs.is_empty() && seri.direct_inputs.is_empty());
        assert_eq!(seri.outputs[0].0, GOOD_SILK);

        let lux = template(IND_LUXURY_CLOTH);
        assert!(lux.direct_inputs.iter().any(|&(g, _)| g == GOOD_DYES));
        assert!(lux.outputs.iter().all(|&(g, _)| g != GOOD_SILK));

        let rel = template(IND_RELIGIOUS_LEARNING);
        assert_eq!(rel.labor_kind, LAB_CL);
        assert!(rel.inputs.is_empty() && rel.direct_inputs.is_empty());

        // 2. Anchor city tests: Hangzhou (#684), Delhi (#522), Paris (#183).
        for pid in [684u16, 522u16, 183u16] {
            let geo = geo_data.get(pid).expect("anchor province must exist");
            let (slots, n, base_per_dev, mil_post) = init_province_slots(geo, &geo.pop_1444, 1444);
            assert!(n > 0 && (n as usize) <= MAX_SLOTS);
            assert!(base_per_dev[0] > 0.0 && base_per_dev[1] > 0.0 && base_per_dev[2] > 0.0);
            assert!(mil_post > 0.0);

            let wk = base_labor_supply(&geo.pop_1444);
            let mut dem = [0.0f64; NUM_LABOR_KINDS];
            let mut produces_specialty = false;
            for s in &slots[..n as usize] {
                let tpl = template(s.kind);
                dem[tpl.labor_kind as usize] += slot_labor_demand(s, geo);
                if tpl.outputs.iter().any(|&(g, _)| g == geo.trade_good_id as usize) {
                    produces_specialty = true;
                }
                assert!((s.size_cur - s.size).abs() < 1e-12);
                assert_eq!(s.soph, 100.0);
                assert_eq!(s.skill_cap, 100.0);
            }
            assert!(
                produces_specialty,
                "province #{pid} specialty good {} must be produced",
                geo.trade_good_id
            );

            let rural_ratio = dem[LAB_R as usize] / wk[LAB_R as usize];
            let urban_ratio = dem[LAB_UL as usize] / wk[LAB_UL as usize];
            let bg_ratio = dem[LAB_BG as usize] / wk[LAB_BG as usize];
            let cl_ratio = dem[LAB_CL as usize] / wk[LAB_CL as usize];
            let lt_ratio = dem[LAB_LT as usize] / wk[LAB_LT as usize];

            assert!(
                (0.90..=1.02).contains(&rural_ratio),
                "pid #{pid} rural ratio {rural_ratio:.4} out of [0.90, 1.02]"
            );
            assert!(
                (0.90..=1.02).contains(&urban_ratio),
                "pid #{pid} urban ratio {urban_ratio:.4} out of [0.90, 1.02]"
            );
            assert!((0.90..=1.02).contains(&bg_ratio), "pid #{pid} bg ratio {bg_ratio:.4}");
            assert!((0.90..=1.02).contains(&cl_ratio), "pid #{pid} cl ratio {cl_ratio:.4}");
            assert!((0.90..=1.02).contains(&lt_ratio), "pid #{pid} lt ratio {lt_ratio:.4}");
        }

        // 3. Global sanity across all 2,890 active 1444 provinces: specialty produced, caps valid.
        let zero_bldg = decode_bldg_mods(0, 0, 0);
        let mut slave_slot_provs = 0usize;
        for &pid in &geo_data.active_1444_pids {
            let geo = geo_data.get(pid).unwrap();
            let (slots, n, kappas, mil) = init_province_slots(geo, &geo.pop_1444, 1444);
            assert!((1..=MAX_SLOTS).contains(&(n as usize)));
            assert!(kappas.iter().all(|&k| k.is_finite() && k > 0.0));
            assert!(mil.is_finite() && mil > 0.0);
            let caps = province_resource_caps(geo, &zero_bldg, 0.0, 1.0);
            assert!(caps.iter().all(|&c| c.is_finite() && c >= 0.0));
            if slots[..n as usize].iter().any(|s| s.kind == IND_SLAVES) {
                assert_eq!(geo.trade_good_id as usize, GOOD_SLAVES);
                slave_slot_provs += 1;
            }
        }
        assert_eq!(slave_slot_provs, 51, "only the 51 active slave provinces get IND_SLAVES");
    }

    #[test]
    fn fill_factor_50_50_buffer_prevents_zero_output_collapse() {
        assert_eq!(fill_factor_50_50(&[]), 1.0);
        assert!((fill_factor_50_50(&[0.0]) - (50.0 / 150.0)).abs() < 1e-12);
        assert!((fill_factor_50_50(&[0.0, 0.0]) - (50.0 / 250.0)).abs() < 1e-12);
        assert!((fill_factor_50_50(&[1.0, 1.0, 1.0]) - 1.0).abs() < 1e-12);
        assert!((fill_factor_50_50(&[0.5, 1.0]) - (200.0 / 250.0)).abs() < 1e-12);

        // Verify an input-dependent industry (IND_METALWORK) still outputs > 0 even at 0% fill.
        let geo_data = GeoData::load_embedded();
        let paris = geo_data.get(183).unwrap();
        let mut slots = [IndustrySlot::default(); MAX_SLOTS];
        slots[0] = IndustrySlot {
            kind: IND_METALWORK,
            prop_cat: PROP_IND,
            size: 12.0,
            size_cur: 12.0,
            soph: 100.0,
            skill_cap: 100.0,
            ..IndustrySlot::default()
        };
        let bldg = BldgMods::default();
        let zero_grp = [0.0; NUM_SUB_GROUPS];
        let full_grp = [1.0; NUM_SUB_GROUPS];
        let zero_good = [0.0; NUM_MT_GOODS];
        let prices = base_prices();

        let starved = produce_month_slots(
            &slots, 1, paris, &bldg, 6, 1444, 1.0, 0.0, &zero_grp, &zero_good, &prices,
        );
        let fed = produce_month_slots(
            &slots, 1, paris, &bldg, 6, 1444, 1.0, 0.0, &full_grp, &zero_good, &prices,
        );
        let expected_ratio = 50.0 / 350.0; // 3 group inputs -> 50 / (50 + 300)
        assert!(starved.outputs[GOOD_INDUSTRIAL_GOODS] > 0.0);
        assert!(
            (starved.outputs[GOOD_INDUSTRIAL_GOODS] / fed.outputs[GOOD_INDUSTRIAL_GOODS]
                - expected_ratio)
                .abs()
                < 1e-12
        );
    }

    #[test]
    fn skill_reduces_labor_and_evolves_toward_cap() {
        let geo_data = GeoData::load_embedded();
        let paris = geo_data.get(183).unwrap();
        let mut slot = IndustrySlot {
            kind: IND_TEXTILE,
            prop_cat: PROP_IND,
            size: 10.0,
            size_cur: 10.0,
            soph: 100.0,
            skill_cap: 100.0,
            ..IndustrySlot::default()
        };
        let lab_100 = slot_labor_demand(&slot, paris);
        assert!((lab_100 - 10.0).abs() < 1e-12);

        slot.soph = 200.0;
        let lab_200 = slot_labor_demand(&slot, paris);
        assert!((lab_200 - 5.0).abs() < 1e-12, "soph=200 must halve labor demand");

        slot.soph = 10.0;
        let lab_low = slot_labor_demand(&slot, paris);
        assert!((lab_low - 30.0).abs() < 1e-12, "low skill labor multiplier caps at 3.0x");

        assert_eq!(slot_input_mult(75.0), 1.0);
        assert_eq!(slot_input_mult(100.0), 1.0);
        assert!((slot_input_mult(200.0) - 1.25).abs() < 1e-12);

        // Upward convergence toward target_cap = 180.0.
        slot.soph = 100.0;
        evolve_skill(&mut slot, 180.0);
        assert!((slot.soph - 101.8).abs() < 1e-12);
        for _ in 0..300 {
            evolve_skill(&mut slot, 180.0);
        }
        assert!((slot.soph - 180.0).abs() < 1e-6);

        // Downward decay (*0.99) when above target_cap = 100.0.
        slot.soph = 150.0;
        evolve_skill(&mut slot, 100.0);
        assert!((slot.soph - 148.5).abs() < 1e-12);
        for _ in 0..200 {
            evolve_skill(&mut slot, 100.0);
        }
        assert!((slot.soph - 100.0).abs() < 1e-6);
    }

    #[test]
    fn seasonal_curve_has_unit_annual_mean_and_gold_mints_85pct() {
        for temp in 0..4u8 {
            for monsoon in 0..4u8 {
                let mut sum = 0.0;
                for m in 1..=12u8 {
                    let f = seasonal_factor(m, temp, monsoon);
                    assert!(f > 0.0 && f.is_finite());
                    sum += f;
                }
                let mean = sum / 12.0;
                assert!(
                    (mean - 1.0).abs() < 1e-12,
                    "climate ({temp}, {monsoon}) annual mean {mean} != 1.0"
                );
            }
        }
        assert!(seasonal_factor(8, TEMP_TEMPERATE, MONSOON_NONE) > seasonal_factor(1, TEMP_TEMPERATE, MONSOON_NONE));

        // Verify IND_GOLD 85% minting (`qty * 0.85 * 10.0`) and 15% market `GOOD_GOLD`.
        let geo_data = GeoData::load_embedded();
        let tenoch = geo_data.get(852).expect("Mexico #852 gold province");
        let mut slots = [IndustrySlot::default(); MAX_SLOTS];
        slots[0] = IndustrySlot {
            kind: IND_GOLD,
            prop_cat: PROP_EXT,
            size: 12.0,
            size_cur: 12.0,
            soph: 100.0,
            skill_cap: 100.0,
            ..IndustrySlot::default()
        };
        let bldg = BldgMods::default();
        let full_grp = [1.0; NUM_SUB_GROUPS];
        let full_good = [1.0; NUM_MT_GOODS];
        let prices = base_prices();

        let out = produce_month_slots(
            &slots, 1, tenoch, &bldg, 1, 1444, 1.0, 0.0, &full_grp, &full_good, &prices,
        );
        let expected_raw_qty = (12.0 / 12.0) * template(IND_GOLD).outputs[0].1; // 1.20
        assert!((out.gold_minted_ducats - expected_raw_qty * 0.85 * 10.0).abs() < 1e-12);
        assert!((out.outputs[GOOD_GOLD] - expected_raw_qty * 0.15).abs() < 1e-12);
        assert!((out.slot_outputs[0][0] - expected_raw_qty * 0.15).abs() < 1e-12);
        assert!((out.mined_size - 1.0).abs() < 1e-12);

        // Verify era ramps & mine depletion.
        assert_eq!(coal_era_factor(1444), 0.05);
        assert_eq!(coal_era_factor(1600), 0.05);
        assert!(coal_era_factor(1675) > 0.45 && coal_era_factor(1675) < 0.60);
        assert_eq!(coal_era_factor(1750), 1.0);
        assert_eq!(slave_era_factor(1750), 1.0);
        assert!(slave_era_factor(1800) < 0.50);

        let mut mine_amt = 300.0;
        let prod1 = step_mine_depletion(&mut mine_amt, 300.0, 30.0);
        assert!((mine_amt - (300.0 - 30.0 + 1.5)).abs() < 1e-12);
        assert!((prod1 - (271.5 / 150.0)).abs() < 1e-12);
        let mut non_mine = 0.0;
        assert_eq!(step_mine_depletion(&mut non_mine, 0.0, 0.0), 1.0);
    }
}
