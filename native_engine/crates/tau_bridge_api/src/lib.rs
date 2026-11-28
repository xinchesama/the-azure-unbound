//! Shared zero-dependency data contracts between `tau_winmm` (EU4 native bridge)
//! and `tau_core` (Shadow Rust Economy & Victoria 3 Simulation Engine).
//!
//! All numeric conventions match EU4 Clausewitz fixed-point (`i32` scaled by 1000)
//! on the bridge boundary while `tau_core` simulates internally in `f64`.

#![allow(dead_code)]

/// Maximum EU4 province ID supported by the static dense SoA tables.
/// `the_azure_unbound` has ~3,800 city provinces across IDs up to ~5,500.
pub const MAX_PROVINCE_ID: usize = 6144;

/// Number of commodity groups in the 5-page Economy UI contract.
pub const NUM_GOODS: usize = 8;

/// Number of social tiers exposed in the 5-page Economy UI contract.
pub const NUM_TIERS: usize = 3;

/// Fixed-point scale factor used by EU4 (`CFixedPoint` = `value * 1000`).
pub const EU4_FP_SCALE: f64 = 1000.0;

#[inline]
pub fn f64_to_eu4_fp(v: f64) -> i32 {
    if !v.is_finite() {
        return 0;
    }
    let scaled = (v * EU4_FP_SCALE).round();
    scaled.clamp(i32::MIN as f64 + 1.0, i32::MAX as f64 - 1.0) as i32
}

#[inline]
pub fn eu4_fp_to_f64(fp: i32) -> f64 {
    (fp as f64) / EU4_FP_SCALE
}

/// Simulation mode selectable via `tau_native.ini` or `TAU:CMD:MODE:...`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EngineMode {
    /// Disabled: transparent WinMM pass-through, no hooks installed.
    Disabled = 0,
    /// Dry-run: hooks active, reads EU4 state & benchmarks `tau_core`, does NOT write back.
    DryRun = 1,
    /// P1a/P2a exact parity mode (1:1 mathematical mirror of `economic_prototype.py` & `NE_ec_core.txt`).
    Parity = 2,
    /// Victoria 3 Historical Realism mode (16 professions, PMs, MAPI, 5-tax fiscal).
    Vic3 = 3,
    /// MEIOU & Taxes v3.0 autonomous economy & decoupled 6-class population engine (default).
    MtEcon = 4,
}

impl EngineMode {
    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "0" | "off" | "disabled" => Self::Disabled,
            "dryrun" | "dry_run" | "bench" => Self::DryRun,
            "parity" | "p1a" | "p2a" => Self::Parity,
            "vic3" | "v3" => Self::Vic3,
            "1" | "mt" | "mt_econ" | "mtecon" | "full" => Self::MtEcon,
            _ => Self::MtEcon,
        }
    }
}

/// Runtime configuration loaded from `tau_native.ini` alongside `eu4.exe`.
#[derive(Debug, Clone)]
pub struct EngineConfig {
    pub mode: EngineMode,
    /// Whether to write performance/diagnostic telemetry to `tau_native.log`.
    pub log_perf: bool,
    /// Whether to write Bucket C gameplay feedback (dev/unrest/treasury) back to EU4.
    pub write_gameplay_feedback: bool,
    /// Whether to lazily project the 5-page UI variables for the currently selected province.
    pub lazy_ui_projection: bool,
    /// Optional path to `p1a_registry.json` & `trade_topology.json` directory (overrides embedded defaults).
    pub data_dir: Option<String>,
    /// Optional path for sidecar binary save snapshots.
    pub state_dir: Option<String>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            mode: EngineMode::MtEcon,
            log_perf: true,
            write_gameplay_feedback: true,
            lazy_ui_projection: true,
            data_dir: None,
            state_dir: None,
        }
    }
}

/// Calendar date decoded from `CGameState + 0x1DD0` (`date_hours`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Eu4Date {
    pub raw_hours: i32,
    pub year: i32,
    pub month: u8, // 1..=12
    pub day: u8,   // 1..=31
}

impl Eu4Date {
    /// EU4 epoch anchor verified at `eu4.exe` `0x74CED6` (`0x029C77F8` = 1.1.1, 24h/day, 365d/year).
    pub const EPOCH_1_1_1_HOURS: i32 = 0x029C_77F8;
    const MONTH_DAYS: [i32; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

    pub fn from_raw_hours(raw_hours: i32) -> Self {
        let days_total = (raw_hours - Self::EPOCH_1_1_1_HOURS).div_euclid(24);
        let year = 1 + days_total.div_euclid(365);
        let mut doy = days_total.rem_euclid(365);
        let mut month = 1u8;
        for (i, &md) in Self::MONTH_DAYS.iter().enumerate() {
            if doy < md {
                month = (i + 1) as u8;
                break;
            }
            doy -= md;
        }
        Self {
            raw_hours,
            year,
            month,
            day: (doy + 1) as u8,
        }
    }

    #[inline]
    pub fn year_month_key(self) -> i32 {
        self.year * 12 + (self.month as i32 - 1)
    }
}

/// Bucket-A fixed-offset snapshot of one EU4 province read directly from `CProvince*` memory.
/// Zero heap allocations, zero linked-list walking!
#[derive(Debug, Clone, Copy, Default)]
pub struct ProvinceInput {
    pub province_id: u16,
    pub is_city: bool,
    pub base_tax_fp: i32,         // CProvince + 0x3E4 (i32 * 1000)
    pub base_production_fp: i32,  // CProvince + 0x3E8 (i32 * 1000)
    pub base_manpower_fp: i32,    // CProvince + 0x3E0 (i32 * 1000)
    pub local_autonomy_fp: i32,   // CProvince + 0x428 (i32 * 1000, 0..100000)
    pub devastation_fp: i32,      // CProvince + 0x42C (i32 * 1000, 0..100000)
    pub trade_good_id: i32,       // *(CProvince + 0x458) + 0x10
    pub owner_tag: u64,           // CProvince + 0x468 (packed country tag)
    pub controller_tag: u64,      // CProvince + 0x470 (packed country tag)
    /// Optional proximity value (0..100000 fp) if available; negative means unknown/use fallback.
    pub proximity_fp: i32,
    /// Optional packed Canglong economic building bitmask (`TAU_bldg_econ`).
    pub bldg_econ: Option<u16>,
    /// Optional packed Canglong civic building bitmask (`TAU_bldg_civic`).
    pub bldg_civic: Option<u16>,
}

/// A single province-level variable write to apply via EU4's native `SetVariable` (`RVA 0xD7C450`).
#[derive(Debug, Clone, Copy)]
pub struct VarWrite {
    pub key: &'static str,
    pub value_fp: i32,
}

/// Sparse gameplay feedback delta for a single province (Bucket C).
#[derive(Debug, Clone, Copy, Default)]
pub struct ProvinceFeedback {
    pub province_id: u16,
    /// Target Sol unrest tier (0 = none, 1..=5 = `NE_pgn_sol_1..5`).
    pub sol_tier: u8,
    /// Delta development ticks accumulated (optional; 0 means no change).
    pub delta_tax: i8,
    pub delta_prod: i8,
    pub delta_mp: i8,
    /// Updated authoritative `pop_tax`, `pop_production`, `pop_manpower` (fp x1000).
    pub pop_tax_fp: i32,
    pub pop_prod_fp: i32,
    pub pop_mp_fp: i32,
    /// Authoritative MT 6-class populations `[SF, NM, RE, BG, NO, CL]` (fp x1000).
    pub pop_classes_fp: [i32; 6],
    /// 8-bit provincial tax yield mask (`0..=255` -> `0.0..=127.5` EU4 tax_income/yr).
    pub mt_tax_mask: u8,
    pub mt_trd_mask: u8,
    pub infra_road: u8,
    pub infra_port: u8,
    pub infra_granary: u8,
    pub mt_dirty: bool,
}

/// Country-level pure-economy summary in EU4 fixed point.
#[derive(Debug, Clone, Copy, Default)]
pub struct CountryFeedback {
    pub owner_tag: u64,
    pub net_tax_fp: i32,
    pub tax_total_fp: i32,
    pub tariff_fp: i32,
    pub subsidy_fp: i32,
    pub pop_fp: i32,
    pub sol_fp: i32,
    pub gdp_fp: i32,
}

/// Telemetry returned by every `tau_core` tick for `tau_native.log` & benchmark gate validation.
#[derive(Debug, Clone, Copy, Default)]
pub struct TickStats {
    pub date: Eu4Date,
    pub active_provinces: u32,
    pub active_markets: u32,
    pub compute_us: u64,
    pub ui_vars_emitted: u32,
    pub feedback_provinces: u32,
    pub total_pop_k: f64,
    pub avg_sol_lower: f64,
    pub max_accounting_residual: f64,
}

/// Parsed RPC command received from Clausewitz `log = "TAU:..."`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RpcCommand {
    Init,
    Tick,
    Ui { province_id: Option<u16> },
    SetMode(EngineMode),
    SetTax { country_tag: u64, kind: u8, rate_milli: i32 },
    SetTariffPolicy { market_id: u16, policy: u8 },
    SwitchPm { province_id: u16, building_slot: u8, pm_level: u8 },
    SetSubsidy { province_id: u16, building_slot: u8, amount_milli: i32 },
    /// Province ID 0 delegates province resolution to the bridge scope.
    SyncBuildings { province_id: u16 },
    SaveSnapshot,
    Status,
    Unknown,
}

pub type BridgeCommand = RpcCommand;

impl RpcCommand {
    /// Parse a raw `TAU:...` log payload with zero panics.
    pub fn parse(raw: &str) -> Option<Self> {
        let rest = raw.strip_prefix("TAU:")?;
        let mut parts = rest.split(':');
        let verb = parts.next()?.trim();
        match verb {
            "INIT" => Some(Self::Init),
            "TICK" | "SYNC" => Some(Self::Tick),
            "UI" => {
                let pid = parts.next().and_then(|s| s.trim().parse::<u16>().ok());
                Some(Self::Ui { province_id: pid })
            }
            "SAVE" => Some(Self::SaveSnapshot),
            "STATUS" => Some(Self::Status),
            "CMD" => {
                let sub = parts.next()?.trim();
                match sub {
                    "MODE" => {
                        let m = EngineMode::from_str(parts.next().unwrap_or("vic3"));
                        Some(Self::SetMode(m))
                    }
                    "TAX" => {
                        let a = parts.next()?.trim();
                        let b = parts.next()?.trim();
                        if let Some(c) = parts.next() {
                            let tag = a.parse::<u64>().ok()?;
                            let kind = b.parse::<u8>().ok()?;
                            let rate = c.trim().parse::<i32>().ok()?;
                            Some(Self::SetTax {
                                country_tag: tag,
                                kind,
                                rate_milli: rate,
                            })
                        } else {
                            let kind = a.parse::<u8>().ok()?;
                            let rate = b.parse::<i32>().ok()?;
                            Some(Self::SetTax {
                                country_tag: 0,
                                kind,
                                rate_milli: rate,
                            })
                        }
                    }
                    "TARIFF_POLICY" => {
                        let m = parts.next()?.trim().parse::<u16>().ok()?;
                        let p = parts.next()?.trim().parse::<u8>().ok()?;
                        Some(Self::SetTariffPolicy {
                            market_id: m,
                            policy: p.min(2),
                        })
                    }
                    "BLDG" => {
                        let province_id = parts.next().map(|pid| pid.trim().parse()).transpose().ok()?.unwrap_or(0);
                        parts.next().is_none().then_some(Self::SyncBuildings { province_id })
                    }
                    "PM_SWITCH" => {
                        let pid = parts.next()?.trim().parse::<u16>().ok()?;
                        let slot = parts.next()?.trim().parse::<u8>().ok()?;
                        let pm = parts.next()?.trim().parse::<u8>().ok()?;
                        Some(Self::SwitchPm {
                            province_id: pid,
                            building_slot: slot,
                            pm_level: pm,
                        })
                    }
                    "SUBSIDY" => {
                        let pid = parts.next()?.trim().parse::<u16>().ok()?;
                        let slot = parts.next()?.trim().parse::<u8>().ok()?;
                        let amt = parts.next()?.trim().parse::<i32>().ok()?;
                        Some(Self::SetSubsidy {
                            province_id: pid,
                            building_slot: slot,
                            amount_milli: amt,
                        })
                    }
                    _ => Some(Self::Unknown),
                }
            }
            _ => Some(Self::Unknown),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn province_commands_parse_scope_and_validate_values() {
        assert_eq!(RpcCommand::parse("TAU:CMD:BLDG"), Some(RpcCommand::SyncBuildings { province_id: 0 }));
        assert_eq!(RpcCommand::parse("TAU:CMD:BLDG:684"), Some(RpcCommand::SyncBuildings { province_id: 684 }));
        for invalid in ["BLDG:bad", "BLDG:684:1"] {
            assert_eq!(RpcCommand::parse(&format!("TAU:CMD:{invalid}")), None, "{invalid}");
        }
        for removed in [
            "TAU:CMD:SIEGE",
            "TAU:CMD:SIEGE:684",
            "TAU:CMD:BATTLE:0",
            "TAU:CMD:BATTLE:1:684",
            "TAU:CMD:AUTOINV:2",
            "TAU:CMD:RELIEF:1",
            "TAU:CMD:INVEST:0",
            "TAU:CMD:PM:2",
        ] {
            assert_eq!(RpcCommand::parse(removed), Some(RpcCommand::Unknown), "{removed}");
        }
    }

    #[test]
    fn rpc_parse_covers_tax_tariff_subsidy_and_pm() {
        assert_eq!(
            RpcCommand::parse("TAU:CMD:TAX:0:220"),
            Some(RpcCommand::SetTax {
                country_tag: 0,
                kind: 0,
                rate_milli: 220
            })
        );
        assert_eq!(
            RpcCommand::parse("TAU:CMD:TAX:42:1:150"),
            Some(RpcCommand::SetTax {
                country_tag: 42,
                kind: 1,
                rate_milli: 150
            })
        );
        assert_eq!(
            RpcCommand::parse("TAU:CMD:TARIFF_POLICY:65535:2"),
            Some(RpcCommand::SetTariffPolicy {
                market_id: u16::MAX,
                policy: 2
            })
        );
        assert_eq!(
            RpcCommand::parse("TAU:CMD:PM_SWITCH:684:2:1"),
            Some(RpcCommand::SwitchPm {
                province_id: 684,
                building_slot: 2,
                pm_level: 1
            })
        );
        assert_eq!(
            RpcCommand::parse("TAU:CMD:SUBSIDY:0:2:500"),
            Some(RpcCommand::SetSubsidy {
                province_id: 0,
                building_slot: 2,
                amount_milli: 500
            })
        );
        assert_eq!(RpcCommand::parse("OTHER:INIT"), None);
    }
}
