//! Static province geography loader (3,580 habitable land provinces),
//! 1444 six-class historical population truth table, macro-region classifier,
//! and read-only Canglong 3-bitmask building modifier decoder.

use crate::json::{parse, Json};
use tau_bridge_api::MAX_PROVINCE_ID;

const PROVINCE_GEO_JSON: &str = include_str!("../../data/province_geography.json");
const POP_1444_JSON: &str = include_str!("../../data/pop_1444_six_class.json");

// ----------------------------------------------------------------- Terrains
pub const TERRAIN_FARMLANDS: u8 = 0;
pub const TERRAIN_GRASSLANDS: u8 = 1;
pub const TERRAIN_WOODS: u8 = 2;
pub const TERRAIN_COASTLINE: u8 = 3;
pub const TERRAIN_DRYLANDS: u8 = 4;
pub const TERRAIN_HILLS: u8 = 5;
pub const TERRAIN_SAVANNAH: u8 = 6;
pub const TERRAIN_FOREST: u8 = 7;
pub const TERRAIN_MARSH: u8 = 8;
pub const TERRAIN_JUNGLE: u8 = 9;
pub const TERRAIN_HIGHLANDS: u8 = 10;
pub const TERRAIN_STEPPE: u8 = 11;
pub const TERRAIN_COASTAL_DESERT: u8 = 12;
pub const TERRAIN_MOUNTAIN: u8 = 13;
pub const TERRAIN_TIBETAN_PLATEAU: u8 = 14;
pub const TERRAIN_DESERT: u8 = 15;
pub const TERRAIN_SIBERIA: u8 = 16;
pub const TERRAIN_HIMALAYA_MNT: u8 = 17;
pub const TERRAIN_GLACIER: u8 = 18;
pub const NUM_TERRAINS: usize = 19;

// ------------------------------------------------------------ Climate axes
pub const TEMP_TEMPERATE: u8 = 0;
pub const TEMP_ARID: u8 = 1;
pub const TEMP_TROPICAL: u8 = 2;
pub const TEMP_ARCTIC: u8 = 3;

pub const WINTER_NONE: u8 = 0;
pub const WINTER_MILD: u8 = 1;
pub const WINTER_NORMAL: u8 = 2;
pub const WINTER_SEVERE: u8 = 3;

pub const MONSOON_NONE: u8 = 0;
pub const MONSOON_MILD: u8 = 1;
pub const MONSOON_NORMAL: u8 = 2;
pub const MONSOON_SEVERE: u8 = 3;

// --------------------------------------- 3rd bitmask (`TAU_bldg_estate`) bits
pub const ESTATE_BIT_MANOR: u16 = 1 << 0;
pub const ESTATE_BIT_SHOP: u16 = 1 << 1;
pub const ESTATE_BIT_TEMPLE: u16 = 1 << 2;
pub const ESTATE_BIT_WHARF: u16 = 1 << 3;
pub const ESTATE_BIT_WEAPONS: u16 = 1 << 4;
pub const ESTATE_BIT_TEXTILE: u16 = 1 << 5;
pub const ESTATE_BIT_PLANTATIONS: u16 = 1 << 6;
pub const ESTATE_BIT_TRADECOMPANY: u16 = 1 << 7;
pub const ESTATE_BIT_FARM_ESTATE: u16 = 1 << 8;
pub const ESTATE_BIT_MILLS: u16 = 1 << 9;
pub const ESTATE_BIT_FURNACE: u16 = 1 << 10;

/// Parse an EU4/Canglong terrain string into a compact `TERRAIN_*` code.
pub fn parse_terrain(name: &str) -> u8 {
    match name {
        "farmlands" => TERRAIN_FARMLANDS,
        "grasslands" => TERRAIN_GRASSLANDS,
        "woods" => TERRAIN_WOODS,
        "coastline" => TERRAIN_COASTLINE,
        "drylands" => TERRAIN_DRYLANDS,
        "hills" => TERRAIN_HILLS,
        "savannah" => TERRAIN_SAVANNAH,
        "forest" => TERRAIN_FOREST,
        "marsh" => TERRAIN_MARSH,
        "jungle" => TERRAIN_JUNGLE,
        "highlands" => TERRAIN_HIGHLANDS,
        "steppe" => TERRAIN_STEPPE,
        "coastal_desert" => TERRAIN_COASTAL_DESERT,
        "mountain" => TERRAIN_MOUNTAIN,
        "tibetan_plateau" => TERRAIN_TIBETAN_PLATEAU,
        "desert" => TERRAIN_DESERT,
        "siberia" => TERRAIN_SIBERIA,
        "himalaya_mnt" => TERRAIN_HIMALAYA_MNT,
        "glacier" => TERRAIN_GLACIER,
        _ => TERRAIN_GRASSLANDS,
    }
}

/// Parse climate temperature band string (`temperate | arid | tropical | arctic`).
pub fn parse_climate_temp(name: &str) -> u8 {
    match name {
        "temperate" => TEMP_TEMPERATE,
        "arid" => TEMP_ARID,
        "tropical" => TEMP_TROPICAL,
        "arctic" => TEMP_ARCTIC,
        _ => TEMP_TEMPERATE,
    }
}

/// Parse winter severity string (`none | mild | normal | severe`).
pub fn parse_climate_winter(name: &str) -> u8 {
    match name {
        "none" => WINTER_NONE,
        "mild" => WINTER_MILD,
        "normal" => WINTER_NORMAL,
        "severe" => WINTER_SEVERE,
        _ => WINTER_NONE,
    }
}

/// Parse monsoon severity string (`none | mild | normal | severe`).
pub fn parse_climate_monsoon(name: &str) -> u8 {
    match name {
        "none" => MONSOON_NONE,
        "mild" => MONSOON_MILD,
        "normal" => MONSOON_NORMAL,
        "severe" => MONSOON_SEVERE,
        _ => MONSOON_NONE,
    }
}

/// Static geography endowment and 1444 opening six-class population for one habitable province.
#[derive(Debug, Clone)]
pub struct ProvGeo {
    pub pid: u16,
    pub domain_id: u16,
    pub region_id: u16,
    pub superregion_id: u8,
    pub is_active_1444: bool,
    pub is_nomad_gov: bool,
    pub is_europe: bool,
    pub is_americas: bool,
    pub terrain: u8,
    pub land_fertility: f64,
    pub forest_potential: f64,
    pub climate_temp: u8,
    pub climate_winter: u8,
    pub climate_monsoon: u8,
    pub lhma: f64,
    pub river_factor: f64,
    pub coastal: bool,
    pub lakeside: bool,
    pub cot_level: u8,
    pub elevation: f64,
    pub trade_good_id: u8,
    pub has_latent_coal: bool,
    pub bt0: f64,
    pub bp0: f64,
    pub bm0: f64,
    /// Opening 1444 six-class population `[sf, nm, re, bg, no, cl]` in thousands.
    pub pop_1444: [f64; 6],
}

/// Dense SoA-friendly lookup table for all habitable land provinces.
#[derive(Debug, Clone)]
pub struct GeoData {
    pub provs: Vec<ProvGeo>,
    /// Maps EU4 province ID (`0..MAX_PROVINCE_ID`) -> index in `provs`, or `u16::MAX` if non-habitable.
    pub pid_to_idx: Vec<u16>,
    pub habitable_pids: Vec<u16>,
    pub active_1444_pids: Vec<u16>,
    pub region_names: Vec<String>,
    pub superregion_names: Vec<String>,
}

impl GeoData {
    /// Parse the compile-time embedded `province_geography.json` and `pop_1444_six_class.json`.
    pub fn load_embedded() -> Self {
        let pop_root =
            parse(POP_1444_JSON).expect("embedded pop_1444_six_class.json must be valid JSON");
        let pop_rows = pop_root
            .as_arr()
            .expect("embedded pop_1444_six_class.json must be a JSON array");

        let mut pop_by_pid = vec![[0.0f64; 6]; MAX_PROVINCE_ID];
        for row in pop_rows {
            let pid = row.get("pid").and_then(Json::as_u64).unwrap_or(0) as usize;
            if pid >= MAX_PROVINCE_ID {
                continue;
            }
            pop_by_pid[pid] = [
                row.get("sf").and_then(Json::as_f64).unwrap_or(0.0).max(0.0),
                row.get("nm").and_then(Json::as_f64).unwrap_or(0.0).max(0.0),
                row.get("re").and_then(Json::as_f64).unwrap_or(0.0).max(0.0),
                row.get("bg").and_then(Json::as_f64).unwrap_or(0.0).max(0.0),
                row.get("no").and_then(Json::as_f64).unwrap_or(0.0).max(0.0),
                row.get("cl").and_then(Json::as_f64).unwrap_or(0.0).max(0.0),
            ];
        }

        let geo_root =
            parse(PROVINCE_GEO_JSON).expect("embedded province_geography.json must be valid JSON");
        let geo_rows = geo_root
            .as_arr()
            .expect("embedded province_geography.json must be a JSON array");

        let mut provs = Vec::with_capacity(geo_rows.len());
        let mut pid_to_idx = vec![u16::MAX; MAX_PROVINCE_ID];
        let mut habitable_pids = Vec::with_capacity(geo_rows.len());
        let mut active_1444_pids = Vec::with_capacity(3000);
        let mut region_names: Vec<String> = Vec::with_capacity(96);
        let mut superregion_names: Vec<String> = Vec::with_capacity(24);

        for row in geo_rows {
            let pid_u64 = row.get("pid").and_then(Json::as_u64).unwrap_or(0);
            let pid_usize = pid_u64 as usize;
            if pid_usize == 0 || pid_usize >= MAX_PROVINCE_ID {
                continue;
            }
            let pid = pid_u64 as u16;
            let domain_id = row.get("domain_id").and_then(Json::as_u64).unwrap_or(0) as u16;

            let region_str = row.get("region").and_then(Json::as_str).unwrap_or("");
            let region_id = intern_name(&mut region_names, region_str) as u16;

            let sr_str = row.get("superregion").and_then(Json::as_str).unwrap_or("");
            let superregion_id = intern_name(&mut superregion_names, sr_str) as u8;

            let is_active_1444 = row
                .get("is_active_1444")
                .and_then(Json::as_bool)
                .unwrap_or(false);
            let is_nomad_gov = row
                .get("is_nomad_gov")
                .and_then(Json::as_bool)
                .unwrap_or(false);
            let is_europe = matches!(
                sr_str,
                "europe_superregion" | "eastern_europe_superregion"
            );
            let is_americas = matches!(
                sr_str,
                "north_america_superregion"
                    | "central_america_superregion"
                    | "south_america_superregion"
                    | "andes_superregion"
            );

            let terrain = parse_terrain(row.get("terrain").and_then(Json::as_str).unwrap_or(""));
            let land_fertility = row
                .get("land_fertility")
                .and_then(Json::as_f64)
                .unwrap_or(0.5);
            let forest_potential = row
                .get("forest_potential")
                .and_then(Json::as_f64)
                .unwrap_or(0.1);
            let climate_temp =
                parse_climate_temp(row.get("climate_temp").and_then(Json::as_str).unwrap_or(""));
            let climate_winter = parse_climate_winter(
                row.get("climate_winter")
                    .and_then(Json::as_str)
                    .unwrap_or(""),
            );
            let climate_monsoon = parse_climate_monsoon(
                row.get("climate_monsoon")
                    .and_then(Json::as_str)
                    .unwrap_or(""),
            );
            let lhma = row.get("lhma").and_then(Json::as_f64).unwrap_or(1.0);
            let river_factor = row
                .get("river_factor")
                .and_then(Json::as_f64)
                .unwrap_or(0.0);
            let coastal = row.get("coastal").and_then(Json::as_bool).unwrap_or(false);
            let lakeside = row.get("lakeside").and_then(Json::as_bool).unwrap_or(false);
            let cot_level = row.get("cot_level").and_then(Json::as_u64).unwrap_or(0) as u8;
            let elevation = row.get("elevation").and_then(Json::as_f64).unwrap_or(0.0);
            let trade_good_id = row
                .get("trade_good_id")
                .and_then(Json::as_u64)
                .unwrap_or(0) as u8;
            let has_latent_coal = row
                .get("has_latent_coal")
                .and_then(Json::as_bool)
                .unwrap_or(false);
            let bt0 = row.get("bt0").and_then(Json::as_f64).unwrap_or(1.0).max(1.0);
            let bp0 = row.get("bp0").and_then(Json::as_f64).unwrap_or(1.0).max(1.0);
            let bm0 = row.get("bm0").and_then(Json::as_f64).unwrap_or(1.0).max(1.0);
            let pop_1444 = pop_by_pid[pid_usize];

            let idx = provs.len() as u16;
            pid_to_idx[pid_usize] = idx;
            habitable_pids.push(pid);
            if is_active_1444 {
                active_1444_pids.push(pid);
            }

            provs.push(ProvGeo {
                pid,
                domain_id,
                region_id,
                superregion_id,
                is_active_1444,
                is_nomad_gov,
                is_europe,
                is_americas,
                terrain,
                land_fertility,
                forest_potential,
                climate_temp,
                climate_winter,
                climate_monsoon,
                lhma,
                river_factor,
                coastal,
                lakeside,
                cot_level,
                elevation,
                trade_good_id,
                has_latent_coal,
                bt0,
                bp0,
                bm0,
                pop_1444,
            });
        }

        Self {
            provs,
            pid_to_idx,
            habitable_pids,
            active_1444_pids,
            region_names,
            superregion_names,
        }
    }

    #[inline]
    pub fn index_of(&self, pid: u16) -> Option<usize> {
        let idx = self.pid_to_idx.get(pid as usize).copied().unwrap_or(u16::MAX);
        if idx == u16::MAX {
            None
        } else {
            Some(idx as usize)
        }
    }

    #[inline]
    pub fn get(&self, pid: u16) -> Option<&ProvGeo> {
        let idx = self.index_of(pid)?;
        self.provs.get(idx)
    }

    /// Maps `(superregion_id, region_id)` to one of the 10 canonical reporting/migration
    /// macro-regions: `China`, `India`, `WestEurope`, `EastEurope`, `SEA`, `NEAsia`,
    /// `MENA`, `Africa`, `Americas`, `SteppeOceania`.
    pub fn macro_region_of(&self, superregion_id: u8, region_id: u16) -> &'static str {
        let sr = self
            .superregion_names
            .get(superregion_id as usize)
            .map(String::as_str)
            .unwrap_or("");
        let reg = self
            .region_names
            .get(region_id as usize)
            .map(String::as_str)
            .unwrap_or("");
        match sr {
            "china_superregion" => "China",
            "india_superregion" => "India",
            "europe_superregion" => "WestEurope",
            "eastern_europe_superregion" => "EastEurope",
            "east_indies_superregion" => "SEA",
            "far_east_superregion" => "NEAsia",
            "near_east_superregion" | "persia_superregion" => "MENA",
            "africa_superregion" => {
                if reg == "maghreb_region" {
                    "MENA"
                } else {
                    "Africa"
                }
            }
            "southern_africa_superregion" => "Africa",
            "north_america_superregion"
            | "central_america_superregion"
            | "south_america_superregion"
            | "andes_superregion" => "Americas",
            "damo_superregion"
            | "tartary_superregion"
            | "xinan_superregion"
            | "oceania_superregion" => "SteppeOceania",
            _ => "SteppeOceania",
        }
    }
}

fn intern_name(table: &mut Vec<String>, name: &str) -> usize {
    if let Some(pos) = table.iter().position(|s| s == name) {
        pos
    } else {
        let pos = table.len();
        table.push(name.to_owned());
        pos
    }
}

/// Decoded Canglong real EU4 building bitmasks (`econ`, `civic`, `estate`) and
/// derived read-only overlay multipliers for MT production, capacities, infra,
/// and estate tax exemptions.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BldgMods {
    // Decoded `econ` bitmask (`TAU_bldg_econ`)
    pub road: u8,
    pub dock: u8,
    pub shipyard: u8,
    pub has_canal: bool,
    pub has_shaft: bool,
    pub has_dam: bool,
    pub prod: u8,
    pub comm: u8,

    // Decoded `civic` bitmask (`TAU_bldg_civic`)
    pub admin: u8,
    pub court: u8,
    pub edu: u8,
    pub health: u8,
    pub barracks: u8,
    pub camp: u8,

    // Decoded `estate` 3rd bitmask (`TAU_bldg_estate`, 11 bits)
    pub has_manor: bool,
    pub has_shop: bool,
    pub has_estate_temple: bool,
    pub has_wharf: bool,
    pub has_weapons: bool,
    pub has_textile: bool,
    pub has_plantations: bool,
    pub has_tradecompany: bool,
    pub has_farm_estate: bool,
    pub has_mills: bool,
    pub has_furnace: bool,

    // Derived read-only multipliers and bonuses
    pub agr_cap_mult: f64,
    pub ext_cap_mult: f64,
    pub ind_eff_mult: f64,
    pub comm_eff_mult: f64,
    pub acad_eff_mult: f64,
    pub naval_eff_mult: f64,
    pub estate_tax_exempt_no: f64,
    pub estate_tax_exempt_bg: f64,
    pub estate_tax_exempt_cl: f64,
    pub pathing_bonus: f64,
    pub harbour_bonus: f64,
    pub amenities_bonus: f64,
    pub capitol_bonus: f64,
    pub garrison_bonus: f64,
}

impl Default for BldgMods {
    #[inline]
    fn default() -> Self {
        decode_bldg_mods(0, 0, 0)
    }
}

/// Decode Canglong's 3 building bitmasks (`TAU_bldg_econ`, `TAU_bldg_civic`, `TAU_bldg_estate`)
/// into tiers, flags, and read-only MT overlay multipliers. Zero allocations.
#[inline]
pub fn decode_bldg_mods(econ: u16, civic: u16, estate: u16) -> BldgMods {
    // `econ` matches `TAU_mt_apply.txt` verbatim.
    let road = ((econ & 0b111) as u8).min(4);
    let dock = (((econ >> 3) & 0b11) as u8).min(2);
    let shipyard = (((econ >> 5) & 0b11) as u8).min(2);
    let has_canal = (econ & (1 << 7)) != 0;
    let has_shaft = (econ & (1 << 8)) != 0;
    let has_dam = (econ & (1 << 9)) != 0;
    let prod = (((econ >> 10) & 0b11) as u8).min(2);
    let comm = (((econ >> 12) & 0b11) as u8).min(3);

    // `civic` matches `TAU_mt_apply.txt` verbatim.
    let admin = ((civic & 0b11) as u8).min(3);
    let court = (((civic >> 2) & 0b11) as u8).min(3);
    let edu = (((civic >> 4) & 0b11) as u8).min(3);
    let health = (((civic >> 6) & 0b11) as u8).min(2);
    let barracks = (((civic >> 8) & 0b11) as u8).min(2);
    let camp = (((civic >> 10) & 0b11) as u8).min(2);

    // `estate` 3rd bitmask (11 bits): 3 tax-exempt estate buildings + 8 manufactories.
    let has_manor = (estate & ESTATE_BIT_MANOR) != 0;
    let has_shop = (estate & ESTATE_BIT_SHOP) != 0;
    let has_estate_temple = (estate & ESTATE_BIT_TEMPLE) != 0;
    let has_wharf = (estate & ESTATE_BIT_WHARF) != 0;
    let has_weapons = (estate & ESTATE_BIT_WEAPONS) != 0;
    let has_textile = (estate & ESTATE_BIT_TEXTILE) != 0;
    let has_plantations = (estate & ESTATE_BIT_PLANTATIONS) != 0;
    let has_tradecompany = (estate & ESTATE_BIT_TRADECOMPANY) != 0;
    let has_farm_estate = (estate & ESTATE_BIT_FARM_ESTATE) != 0;
    let has_mills = (estate & ESTATE_BIT_MILLS) != 0;
    let has_furnace = (estate & ESTATE_BIT_FURNACE) != 0;

    let agr_cap_mult = 1.0
        + if has_canal { 0.15 } else { 0.0 }
        + if has_dam { 0.20 } else { 0.0 }
        + if has_farm_estate { 0.15 } else { 0.0 }
        + if has_plantations { 0.15 } else { 0.0 };

    let ext_cap_mult = 1.0
        + if has_shaft { 0.25 } else { 0.0 }
        + if has_furnace { 0.20 } else { 0.0 };

    let ind_eff_mult = 1.0
        + 0.10 * f64::from(prod)
        + if has_weapons { 0.12 } else { 0.0 }
        + if has_textile { 0.12 } else { 0.0 }
        + if has_mills { 0.12 } else { 0.0 }
        + if has_furnace { 0.20 } else { 0.0 };

    let comm_eff_mult = 1.0
        + 0.10 * f64::from(comm)
        + 0.05 * f64::from(dock)
        + if has_tradecompany { 0.15 } else { 0.0 };

    let acad_eff_mult = 1.0 + 0.12 * f64::from(edu);

    let naval_eff_mult = 1.0
        + 0.12 * f64::from(shipyard)
        + 0.06 * f64::from(dock)
        + if has_wharf { 0.18 } else { 0.0 };

    // Negative-modifier estate holdings (`NE_manor`, `NE_shop`, `NE_estate_temple`)
    // grant tax-exempt shares to the corresponding elite estate rather than state production.
    let estate_tax_exempt_no = if has_manor { 0.25 } else { 0.0 };
    let estate_tax_exempt_bg = if has_shop { 0.25 } else { 0.0 };
    let estate_tax_exempt_cl = if has_estate_temple { 0.25 } else { 0.0 };

    let pathing_bonus = 0.50 * f64::from(road);
    let harbour_bonus = 0.60 * f64::from(dock)
        + 0.30 * f64::from(shipyard)
        + if has_wharf { 0.40 } else { 0.0 };
    let amenities_bonus = 0.50 * f64::from(health);
    let capitol_bonus = 0.40 * f64::from(admin) + 0.30 * f64::from(court);
    let garrison_bonus = 0.40 * f64::from(barracks) + 0.40 * f64::from(camp);

    BldgMods {
        road,
        dock,
        shipyard,
        has_canal,
        has_shaft,
        has_dam,
        prod,
        comm,
        admin,
        court,
        edu,
        health,
        barracks,
        camp,
        has_manor,
        has_shop,
        has_estate_temple,
        has_wharf,
        has_weapons,
        has_textile,
        has_plantations,
        has_tradecompany,
        has_farm_estate,
        has_mills,
        has_furnace,
        agr_cap_mult,
        ext_cap_mult,
        ind_eff_mult,
        comm_eff_mult,
        acad_eff_mult,
        naval_eff_mult,
        estate_tax_exempt_no,
        estate_tax_exempt_bg,
        estate_tax_exempt_cl,
        pathing_bonus,
        harbour_bonus,
        amenities_bonus,
        capitol_bonus,
        garrison_bonus,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_geo_and_pop_load_with_exact_2890_active_provinces() {
        let geo = GeoData::load_embedded();
        assert_eq!(geo.provs.len(), 3_580, "expected 3,580 habitable land provinces");
        assert_eq!(geo.habitable_pids.len(), 3_580);
        assert_eq!(geo.active_1444_pids.len(), 2_890, "expected 2,890 active 1444 provinces");
        assert_eq!(geo.pid_to_idx.len(), MAX_PROVINCE_ID);

        let latent_coal = geo.provs.iter().filter(|p| p.has_latent_coal).count();
        assert_eq!(latent_coal, 72, "expected 72 latent coal provinces");

        let mut active_pop = 0.0;
        let mut dormant_pop = 0.0;
        for p in &geo.provs {
            assert_eq!(geo.get(p.pid).unwrap().pid, p.pid);
            let sum: f64 = p.pop_1444.iter().sum();
            assert!(sum > 0.0 && sum.is_finite(), "province {} must have positive pop", p.pid);
            if p.is_active_1444 {
                active_pop += sum;
            } else {
                dormant_pop += sum;
            }
        }
        assert!(
            (active_pop - 385_000.0).abs() < 100.0,
            "active 1444 pop should be ~385,000k, got {active_pop:.2}"
        );
        assert!(
            (dormant_pop - 25_000.0).abs() < 100.0,
            "dormant 1444 pop should be ~25,000k, got {dormant_pop:.2}"
        );

        // Spot-check anchor cities and macro-region mapping.
        let hz = geo.get(684).expect("Hangzhou #684");
        assert_eq!(geo.macro_region_of(hz.superregion_id, hz.region_id), "China");
        assert!(!hz.is_europe && !hz.is_americas);

        let delhi = geo.get(522).expect("Delhi #522");
        assert_eq!(geo.macro_region_of(delhi.superregion_id, delhi.region_id), "India");

        let paris = geo.get(183).expect("Paris #183");
        assert!(paris.is_europe && !paris.is_americas);
        assert_eq!(geo.macro_region_of(paris.superregion_id, paris.region_id), "WestEurope");

        let tenoch = geo.get(852).expect("Mexico #852");
        assert!(tenoch.is_americas && !tenoch.is_europe);
        assert_eq!(geo.macro_region_of(tenoch.superregion_id, tenoch.region_id), "Americas");

        // Verify all 10 macro regions appear across embedded provinces.
        let mut seen = std::collections::BTreeSet::new();
        for p in &geo.provs {
            seen.insert(geo.macro_region_of(p.superregion_id, p.region_id));
        }
        for expected in [
            "China",
            "India",
            "WestEurope",
            "EastEurope",
            "SEA",
            "NEAsia",
            "MENA",
            "Africa",
            "Americas",
            "SteppeOceania",
        ] {
            assert!(seen.contains(expected), "missing macro region {expected}");
        }

        // Verify 3-bitmask decoder: zero mask is neutral identity.
        let zero = decode_bldg_mods(0, 0, 0);
        assert_eq!(zero, BldgMods::default());
        assert_eq!(zero.agr_cap_mult, 1.0);
        assert_eq!(zero.ext_cap_mult, 1.0);
        assert_eq!(zero.ind_eff_mult, 1.0);
        assert_eq!(zero.comm_eff_mult, 1.0);
        assert_eq!(zero.acad_eff_mult, 1.0);
        assert_eq!(zero.naval_eff_mult, 1.0);
        assert_eq!(zero.estate_tax_exempt_no, 0.0);
        assert_eq!(zero.estate_tax_exempt_bg, 0.0);
        assert_eq!(zero.estate_tax_exempt_cl, 0.0);
        assert_eq!(zero.pathing_bonus, 0.0);
        assert_eq!(zero.harbour_bonus, 0.0);
        assert_eq!(zero.amenities_bonus, 0.0);
        assert_eq!(zero.capitol_bonus, 0.0);
        assert_eq!(zero.garrison_bonus, 0.0);

        // Verify exact bit packing matching `TAU_mt_apply.txt` + 3rd estate/manufactory mask.
        let econ = 4 + 16 + 64 + 128 + 256 + 512 + 2048 + 12288;
        let civic = 3 + 12 + 48 + 128 + 512 + 2048;
        let estate = ESTATE_BIT_MANOR
            | ESTATE_BIT_SHOP
            | ESTATE_BIT_TEMPLE
            | ESTATE_BIT_WHARF
            | ESTATE_BIT_WEAPONS
            | ESTATE_BIT_TEXTILE
            | ESTATE_BIT_PLANTATIONS
            | ESTATE_BIT_TRADECOMPANY
            | ESTATE_BIT_FARM_ESTATE
            | ESTATE_BIT_MILLS
            | ESTATE_BIT_FURNACE;
        let full = decode_bldg_mods(econ, civic, estate);
        assert_eq!(full.road, 4);
        assert_eq!(full.dock, 2);
        assert_eq!(full.shipyard, 2);
        assert!(full.has_canal && full.has_shaft && full.has_dam);
        assert_eq!(full.prod, 2);
        assert_eq!(full.comm, 3);
        assert_eq!(full.admin, 3);
        assert_eq!(full.court, 3);
        assert_eq!(full.edu, 3);
        assert_eq!(full.health, 2);
        assert_eq!(full.barracks, 2);
        assert_eq!(full.camp, 2);
        assert!(full.has_manor && full.has_shop && full.has_estate_temple);
        assert!(
            full.has_wharf
                && full.has_weapons
                && full.has_textile
                && full.has_plantations
                && full.has_tradecompany
                && full.has_farm_estate
                && full.has_mills
                && full.has_furnace
        );
        assert!(full.agr_cap_mult > 1.60);
        assert!(full.ext_cap_mult > 1.40);
        assert!(full.ind_eff_mult > 1.70);
        assert!(full.comm_eff_mult > 1.50);
        assert!(full.acad_eff_mult > 1.30);
        assert!(full.naval_eff_mult > 1.50);
        assert!(full.estate_tax_exempt_no > 0.0);
        assert!(full.estate_tax_exempt_bg > 0.0);
        assert!(full.estate_tax_exempt_cl > 0.0);
        assert!(full.pathing_bonus > 0.0);
        assert!(full.harbour_bonus > 0.0);
        assert!(full.amenities_bonus > 0.0);
        assert!(full.capitol_bonus > 0.0);
        assert!(full.garrison_bonus > 0.0);
    }
}
