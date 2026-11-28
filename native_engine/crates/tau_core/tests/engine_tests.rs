//! Integration contracts for `ShadowEngine`: topology, 120-month dual-mode
//! stability, UI projection shape, binary snapshot round-trip and commands.

use std::collections::HashSet;
use tau_bridge_api::{EngineConfig, EngineMode, Eu4Date, ProvinceFeedback, CountryFeedback, RpcCommand, TickStats, VarWrite};
use tau_core::ShadowEngine;

fn cfg(mode: EngineMode) -> EngineConfig {
    EngineConfig {
        mode,
        log_perf: false,
        write_gameplay_feedback: true,
        lazy_ui_projection: true,
        data_dir: None,
        state_dir: None,
    }
}

fn date(year: i32, month: u8) -> Eu4Date {
    Eu4Date {
        raw_hours: Eu4Date::EPOCH_1_1_1_HOURS + ((year - 1) * 365 + (month as i32 - 1) * 30) * 24,
        year,
        month,
        day: 1,
    }
}

/// Advance the engine by `n` months from 1444-11, reusing the feedback buffers.
fn run_months(engine: &mut ShadowEngine, n: usize, pf: &mut Vec<ProvinceFeedback>, cf: &mut Vec<CountryFeedback>) -> Vec<TickStats> {
    let mut out = Vec::with_capacity(n);
    for k in 0..n {
        let d = date(1444 + (k / 12) as i32, ((10 + k % 12) % 12 + 1) as u8);
        out.push(engine.step_month(d, &[], pf, cf));
    }
    out
}

#[test]
fn topology_contract_via_public_api() {
    let e = ShadowEngine::new(cfg(EngineMode::Parity));
    assert_eq!(e.domain_count(), 93, "expected 93 trade domains");
    assert_eq!(e.trade_edges().len(), 98, "expected 98 undirected trade links");
    let ids = e.mapped_province_ids();
    assert_eq!(ids.len(), 3800, "expected 3,800 mapped city provinces");
    let unique: HashSet<u16> = ids.iter().copied().collect();
    assert_eq!(unique.len(), ids.len());
}

#[test]
fn ui_projection_shape_and_legacy_keys() {
    let mut e = ShadowEngine::new(cfg(EngineMode::Vic3));
    let ids = e.mapped_province_ids();
    let init_stats = e.init_world(date(1444, 11), &[]);
    assert_eq!(init_stats.active_provinces as usize, ids.len());

    // Step once so the UI reflects a fully simulated month.
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    e.step_month(date(1444, 12), &[], &mut pf, &mut cf);

    let mut vars: Vec<VarWrite> = Vec::new();
    e.project_province_ui(ids[0], &mut vars);
    assert!(
        vars.len() >= 300,
        "5-page UI must emit 300+ variables, got {}",
        vars.len()
    );

    let keys: HashSet<&str> = vars.iter().map(|v| v.key).collect();
    if keys.len() != vars.len() {
        let mut seen = HashSet::new();
        let mut dupes = Vec::new();
        for v in &vars {
            if !seen.insert(v.key) {
                dupes.push(v.key);
            }
        }
        panic!("duplicate UI keys: {dupes:?}");
    }

    for required in [
        "population",
        "mothly_tax_progress_show",
        "mothly_production_progress_show",
        "mothly_manpower_progress_show",
        "NE_ec_net_tax",
    ] {
        assert!(keys.contains(required), "missing legacy UI key `{required}`");
    }

    // `dsp_unit_*` are unit prices; they must never collapse to zero.
    let units: Vec<&VarWrite> = vars
        .iter()
        .filter(|v| v.key.starts_with("NE_ec_dsp_unit_"))
        .collect();
    assert_eq!(units.len(), 8, "expected 8 dsp_unit_* commodity prices");
    for v in units {
        assert!(v.value_fp > 0, "{} must be > 0, got {}", v.key, v.value_fp);
    }

    // Re-projecting must be stable and must not accumulate stale variables.
    e.project_province_ui(ids[1], &mut vars);
    assert!(vars.len() >= 300);
    let keys2: HashSet<&str> = vars.iter().map(|v| v.key).collect();
    assert_eq!(keys2.len(), vars.len());
}

#[test]
fn parity_120_months_remains_valid() {
    let mut e = ShadowEngine::new(cfg(EngineMode::Parity));
    e.init_world(date(1444, 11), &[]);
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    let stats = run_months(&mut e, 120, &mut pf, &mut cf);
    assert_eq!(stats.len(), 120);
    assert!(stats.last().unwrap().total_pop_k > 0.0);
    assert_eq!(
        e.validate_state(),
        None,
        "Parity world violated an invariant after 120 months"
    );
    assert!(
        stats.iter().all(|s| s.max_accounting_residual < 1e-6),
        "Parity accounting residual exceeded tolerance"
    );
}

#[test]
fn vic3_120_months_remains_valid() {
    let mut e = ShadowEngine::new(cfg(EngineMode::Vic3));
    e.init_world(date(1444, 11), &[]);
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    let stats = run_months(&mut e, 120, &mut pf, &mut cf);
    assert_eq!(stats.len(), 120);
    assert!(stats.last().unwrap().total_pop_k > 0.0);
    assert_eq!(
        e.validate_state(),
        None,
        "Vic3 world violated an invariant after 120 months"
    );
    assert!(
        stats.iter().all(|s| s.max_accounting_residual < 1e-6),
        "Vic3 accounting residual exceeded tolerance"
    );
}

#[test]
fn snapshot_round_trip_is_byte_identical() {
    let mut e = ShadowEngine::new(cfg(EngineMode::Vic3));
    e.init_world(date(1444, 11), &[]);
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    run_months(&mut e, 36, &mut pf, &mut cf);

    let bytes = e.snapshot_bytes();
    assert_eq!(&bytes[0..4], b"TAUS", "snapshot magic");
    assert!(bytes.len() > 1_000_000, "snapshot must contain the full world arrays");

    let mut restored = ShadowEngine::new(cfg(EngineMode::Parity));
    restored.init_world(date(1444, 11), &[]);
    restored
        .restore_snapshot_bytes(&bytes)
        .expect("snapshot must restore");

    let bytes2 = restored.snapshot_bytes();
    assert_eq!(bytes2, bytes, "round-tripped snapshot must be byte-identical");
    assert_eq!(restored.domain_count(), e.domain_count());
    assert_eq!(restored.validate_state(), None);

    // Corrupt input is rejected gracefully.
    let mut bad = bytes.clone();
    bad[0] = b'X';
    assert!(restored.restore_snapshot_bytes(&bad).is_err());
}

#[test]
fn commands_drive_mode_tax_and_policy() {
    let mut e = ShadowEngine::new(cfg(EngineMode::Parity));
    e.init_world(date(1444, 11), &[]);
    assert!(e.handle_command(&RpcCommand::SetMode(EngineMode::Vic3)));
    assert!(e.handle_command(&RpcCommand::SetTax {
        country_tag: 0,
        kind: 0,
        rate_milli: 200,
    }));
    assert!(e.handle_command(&RpcCommand::SetTariffPolicy {
        market_id: 0,
        policy: 2,
    }));
    let id = e.mapped_province_ids()[0];
    assert!(e.handle_command(&RpcCommand::SwitchPm {
        province_id: id,
        building_slot: 0,
        pm_level: 2,
    }));
    assert!(e.handle_command(&RpcCommand::SetSubsidy {
        province_id: id,
        building_slot: 0,
        amount_milli: 1500,
    }));
    assert!(!e.handle_command(&RpcCommand::SetTax {
        country_tag: 0,
        kind: 99,
        rate_milli: 100,
    }));
    assert!(!e.handle_command(&RpcCommand::Unknown));
}

#[test]
fn vic3_historical_realism_invariants() {
    use tau_bridge_api::ProvinceInput;

    let mut base = ShadowEngine::new(cfg(EngineMode::Vic3));
    let mut shocked = ShadowEngine::new(cfg(EngineMode::Vic3));
    let ids = base.mapped_province_ids();
    let target = ids[0];

    let mk_inputs = |devastation_fp: i32, autonomy_fp: i32| -> Vec<ProvinceInput> {
        ids.iter()
            .map(|&pid| tau_bridge_api::ProvinceInput {
                province_id: pid,
                is_city: true,
                base_tax_fp: 5000,
                base_production_fp: 5000,
                base_manpower_fp: 5000,
                local_autonomy_fp: if pid == target { autonomy_fp } else { 10_000 },
                devastation_fp: if pid == target { devastation_fp } else { 0 },
                proximity_fp: -1,
                trade_good_id: 0,
                owner_tag: 0x004D_4E47, // "MNG"
                controller_tag: 0x004D_4E47,
                bldg_econ: None,
                bldg_civic: None,
            })
            .collect()
    };

    let clean_in = mk_inputs(0, 10_000);
    let war_in = mk_inputs(85_000, 80_000); // 85% devastation, 80% autonomy

    base.init_world(date(1444, 11), &clean_in);
    shocked.init_world(date(1444, 11), &war_in);

    let mut pf_b = Vec::new();
    let mut cf_b = Vec::new();
    let mut pf_s = Vec::new();
    let mut cf_s = Vec::new();

    for k in 0..12 {
        let d = date(1444 + ((11 + k) / 12) as i32, ((11 + k) % 12 + 1) as u8);
        base.step_month(d, &clean_in, &mut pf_b, &mut cf_b);
        shocked.step_month(d, &war_in, &mut pf_s, &mut cf_s);
    }

    // 1. War devastation + high autonomy lowers SoL and raises local non-produced prices via MAPI.
    let mut ui_b = Vec::new();
    let mut ui_s = Vec::new();
    base.project_province_ui(target, &mut ui_b);
    shocked.project_province_ui(target, &mut ui_s);
    let find = |v: &[VarWrite], k: &str| v.iter().find(|x| x.key == k).map(|x| x.value_fp).unwrap();

    let sol_b = find(&ui_b, "NE_ec_sol_lower");
    let sol_s = find(&ui_s, "NE_ec_sol_lower");
    assert!(
        sol_s < sol_b,
        "war devastation + high autonomy must lower SoL (clean={sol_b}, war={sol_s})"
    );

    // 2. sol_tier polarity matches NE_pg_sol.txt (1=worst/+3 unrest .. 5=best/-2 unrest).
    // Step into January to force a full feedback sync for `target`.
    base.step_month(date(1446, 1), &clean_in, &mut pf_b, &mut cf_b);
    shocked.step_month(date(1446, 1), &war_in, &mut pf_s, &mut cf_s);
    let tier_b = pf_b.iter().find(|p| p.province_id == target).unwrap().sol_tier;
    let tier_s = pf_s.iter().find(|p| p.province_id == target).unwrap().sol_tier;
    assert!(
        tier_s <= tier_b && (1..=5).contains(&tier_b) && (1..=5).contains(&tier_s),
        "higher SoL must yield equal-or-higher sol_tier (clean={tier_b}, war={tier_s})"
    );

    // 3. Sparse delta feedback cuts non-January province writes dramatically.
    let jan_count = pf_b.len();
    base.step_month(date(1446, 2), &clean_in, &mut pf_b, &mut cf_b);
    let feb_count = pf_b.len();
    assert_eq!(jan_count, ids.len(), "January must full-sync all active provinces");
    assert!(
        feb_count < jan_count,
        "non-January sparse feedback must emit fewer provinces (jan={jan_count}, feb={feb_count})"
    );

    // 4. Higher tax rate increases country tax revenue.
    let tax_before = cf_b[0].tax_total_fp;
    assert!(base.handle_command(&RpcCommand::SetTax {
        country_tag: 0,
        kind: 0,
        rate_milli: 350,
    }));
    base.step_month(date(1446, 3), &clean_in, &mut pf_b, &mut cf_b);
    let tax_after = cf_b[0].tax_total_fp;
    assert!(
        tax_after > tax_before,
        "raising tax rate to 35% must increase country tax revenue (before={tax_before}, after={tax_after})"
    );
}

#[test]
fn sidecar_snapshot_auto_restore_matches_campaign_date() {
    let dir = std::env::temp_dir().join("tau_sidecar_restore_test");
    let _ = std::fs::create_dir_all(&dir);
    let mut c = cfg(EngineMode::Vic3);
    c.state_dir = Some(dir.to_string_lossy().into_owned());

    let mut e = ShadowEngine::new(c.clone());
    e.init_world(date(1444, 11), &[]);
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    run_months(&mut e, 14, &mut pf, &mut cf); // lands on 1446-01
    let saved_date = e.last_stats().date;
    assert!(e.save_default_snapshot(), "save_default_snapshot must succeed");

    // Wrong date (new 1444-11 game) must NOT restore the 1446 snapshot.
    let mut fresh = ShadowEngine::new(c.clone());
    assert!(!fresh.try_restore_matching_snapshot(date(1444, 11)));

    // Matching date MUST restore cleanly with identical state.
    let mut loaded = ShadowEngine::new(c);
    assert!(loaded.try_restore_matching_snapshot(saved_date));
    assert_eq!(loaded.snapshot_bytes(), e.snapshot_bytes());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn per_country_tax_isolation_and_organic_dev_growth() {
    use tau_bridge_api::ProvinceInput;

    let mut e = ShadowEngine::new(cfg(EngineMode::Vic3));
    let ids = e.mapped_province_ids();
    let tag_a: u64 = 0x004D_4E47; // MNG
    let tag_b: u64 = 0x0046_5241; // FRA

    // Split provinces 50/50 between two countries; assign small base_tax=1 to ids[0]
    // so its population easily exceeds F_tax(2) = 10 and triggers organic +1 dev growth.
    let inputs: Vec<ProvinceInput> = ids
        .iter()
        .enumerate()
        .map(|(idx, &pid)| tau_bridge_api::ProvinceInput {
            province_id: pid,
            is_city: true,
            base_tax_fp: if idx == 0 { 1000 } else { 5000 },
            base_production_fp: 5000,
            base_manpower_fp: 5000,
            local_autonomy_fp: 10_000,
            devastation_fp: 0,
            proximity_fp: -1,
            trade_good_id: if idx % 2 == 0 { 10 } else { 14 }, // iron (tool) & chinaware (utensil)
            owner_tag: if idx % 2 == 0 { tag_a } else { tag_b },
            controller_tag: if idx % 2 == 0 { tag_a } else { tag_b },
            bldg_econ: None,
            bldg_civic: None,
        })
        .collect();

    e.init_world(date(1444, 11), &inputs);
    let mut pf = Vec::new();
    let mut cf = Vec::new();

    // Baseline 12 months
    for k in 0..12 {
        let d = date(1444 + ((11 + k) / 12) as i32, ((11 + k) % 12 + 1) as u8);
        e.step_month(d, &inputs, &mut pf, &mut cf);
    }
    let tax_a_base = cf.iter().find(|c| c.owner_tag == tag_a).unwrap().tax_total_fp;
    let tax_b_base = cf.iter().find(|c| c.owner_tag == tag_b).unwrap().tax_total_fp;

    // Raise ONLY Country A tax rate to 32%; Country B stays default (12%).
    assert!(e.handle_command(&RpcCommand::SetTax {
        country_tag: tag_a,
        kind: 0,
        rate_milli: 320,
    }));
    // Subsidize Country A workshops + raise PM to trigger input-output production.
    assert!(e.set_country_subsidy(tag_a, 2, 500));
    assert!(e.handle_command(&RpcCommand::SwitchPm {
        province_id: ids[0],
        building_slot: 2,
        pm_level: 2,
    }));

    // Step to January 1446 to verify organic dev delta + isolated tax change + conservation.
    e.step_month(date(1445, 12), &inputs, &mut pf, &mut cf);
    let stats = e.step_month(date(1446, 1), &inputs, &mut pf, &mut cf);

    let tax_a_after = cf.iter().find(|c| c.owner_tag == tag_a).unwrap().tax_total_fp;
    let tax_b_after = cf.iter().find(|c| c.owner_tag == tag_b).unwrap().tax_total_fp;
    assert!(
        tax_a_after > (tax_a_base as f64 * 1.5) as i32,
        "Country A tax must jump sharply (before={tax_a_base}, after={tax_a_after})"
    );
    let b_ratio = (tax_b_after as f64) / (tax_b_base.max(1) as f64);
    assert!(
        (0.80..=1.25).contains(&b_ratio),
        "Country B tax must remain isolated from Country A policy (before={tax_b_base}, after={tax_b_after})"
    );
    let fb0 = pf.iter().find(|p| p.province_id == ids[0]).unwrap();
    assert!(
        fb0.delta_tax >= 0,
        "Organic dev delta on base_tax=1 province must be non-negative (got {})",
        fb0.delta_tax
    );
    assert!(
        stats.max_accounting_residual < 1e-6,
        "Proto-industrial input-output must conserve mass (residual={:.2e})",
        stats.max_accounting_residual
    );
    assert_eq!(e.validate_state(), None);
}

#[test]
fn vic3_ai_governor_adapts_and_respects_player_override() {
    let mut cfg = EngineConfig::default();
    cfg.mode = EngineMode::Vic3;
    let mut eng = ShadowEngine::new(cfg);

    let ai_war_tag = 0x0001_0000_0000_1111u64;
    let player_tag = 0x0002_0000_0000_2222u64;
    let inputs = vec![
        tau_bridge_api::ProvinceInput {
            province_id: 1816,
            is_city: true,
            base_tax_fp: 12_000,
            base_production_fp: 12_000,
            base_manpower_fp: 10_000,
            local_autonomy_fp: 0,
            devastation_fp: 50_000, // 50% war devastation -> AI should raise war taxes
            owner_tag: ai_war_tag,
            controller_tag: ai_war_tag,
            trade_good_id: 0,
            proximity_fp: 90_000,
            bldg_econ: None,
            bldg_civic: None,
        },
        tau_bridge_api::ProvinceInput {
            province_id: 1821,
            is_city: true,
            base_tax_fp: 12_000,
            base_production_fp: 12_000,
            base_manpower_fp: 10_000,
            local_autonomy_fp: 0,
            devastation_fp: 50_000, // Same devastation, but player pinned tax to 5%
            owner_tag: player_tag,
            controller_tag: player_tag,
            trade_good_id: 21,
            proximity_fp: 90_000,
            bldg_econ: None,
            bldg_civic: None,
        },
    ];
    eng.init_world(Eu4Date { raw_hours: 0, year: 1444, month: 11, day: 11 }, &inputs);

    // Player explicitly sets 5% tax and Protectionist policy on their domain.
    assert!(eng.handle_command(&RpcCommand::SetTax {
        country_tag: player_tag,
        kind: 0,
        rate_milli: 50,
    }));
    assert!(eng.set_country_tariff_policy(player_tag, 2));

    let mut pf = Vec::new();
    let mut cf = Vec::new();
    for m in 0..18u8 {
        let date = Eu4Date {
            raw_hours: (m as i32 + 1) * 720,
            year: 1445 + (m / 12) as i32,
            month: (m % 12) + 1,
            day: 1,
        };
        eng.step_month(date, &inputs, &mut pf, &mut cf);
    }

    let mut ui_ai = Vec::new();
    let mut ui_pl = Vec::new();
    eng.project_province_ui(1816, &mut ui_ai);
    eng.project_province_ui(1821, &mut ui_pl);
    let ai_tax = ui_ai.iter().find(|v| v.key == "NE_ec_tax_rate_lower").unwrap().value_fp;
    let pl_tax = ui_pl.iter().find(|v| v.key == "NE_ec_tax_rate_lower").unwrap().value_fp;
    let pl_pol = ui_pl.iter().find(|v| v.key == "NE_ec_policy").unwrap().value_fp;

    assert!(ai_tax >= 180, "devastated AI should raise war tax >= 18%, got {ai_tax}");
    assert_eq!(pl_tax, 50, "player manual tax override (5%) must never be overwritten by AI");
    assert_eq!(pl_pol, 2000, "player manual tariff policy (2) must never be overwritten by AI");
}

#[test]
fn vic3_occupation_seasonality_and_inter_domain_conservation() {
    let mut cfg = EngineConfig::default();
    cfg.mode = EngineMode::Vic3;
    let mut eng = ShadowEngine::new(cfg);

    let owner = 0x0001_0000_0000_AAAAu64;
    let enemy = 0x0002_0000_0000_BBBBu64;
    let peace_inputs = vec![tau_bridge_api::ProvinceInput {
        province_id: 1816,
        is_city: true,
        base_tax_fp: 12_000,
        base_production_fp: 12_000,
        base_manpower_fp: 10_000,
        local_autonomy_fp: 0,
        devastation_fp: 0,
        owner_tag: owner,
        controller_tag: owner,
        trade_good_id: 0, // grain -> food
        proximity_fp: 95_000,
        bldg_econ: None,
        bldg_civic: None,
    }];
    let occ_inputs = vec![tau_bridge_api::ProvinceInput {
        controller_tag: enemy,
        ..peace_inputs[0]
    }];

    eng.init_world(Eu4Date { raw_hours: 0, year: 1444, month: 1, day: 1 }, &peace_inputs);
    let mut pf = Vec::new();
    let mut cf = Vec::new();

    // February (winter trough) vs September (autumn harvest peak) food output
    let mut ui = Vec::new();
    eng.step_month(Eu4Date { raw_hours: 720, year: 1444, month: 2, day: 1 }, &peace_inputs, &mut pf, &mut cf);
    eng.project_province_ui(1816, &mut ui);
    let winter_food = ui.iter().find(|v| v.key == "NE_ec_dsp_prod_food").unwrap().value_fp;

    for m in 3..=9u8 {
        eng.step_month(
            Eu4Date { raw_hours: (m as i32) * 720, year: 1444, month: m, day: 1 },
            &peace_inputs,
            &mut pf,
            &mut cf,
        );
    }
    eng.project_province_ui(1816, &mut ui);
    let autumn_food = ui.iter().find(|v| v.key == "NE_ec_dsp_prod_food").unwrap().value_fp;
    assert!(
        autumn_food > winter_food,
        "autumn harvest ({autumn_food}) should exceed winter output ({winter_food})"
    );

    // Enemy occupation in month 10 should sharply cut output vs peace
    let st_occ = eng.step_month(
        Eu4Date { raw_hours: 10 * 720, year: 1444, month: 10, day: 1 },
        &occ_inputs,
        &mut pf,
        &mut cf,
    );
    eng.project_province_ui(1816, &mut ui);
    let occ_food = ui.iter().find(|v| v.key == "NE_ec_dsp_prod_food").unwrap().value_fp;
    assert!(
        occ_food < autumn_food * 85 / 100,
        "enemy occupation ({occ_food}) should sharply disrupt output vs peace ({autumn_food})"
    );
    assert!(st_occ.max_accounting_residual < 1e-6);
    assert!(eng.migration_residual() < 1e-6);
}

#[test]
fn vic3_four_era_progression_and_regional_climate_conservation() {
    let mut cfg = EngineConfig::default();
    cfg.mode = EngineMode::Vic3;
    let mut early = ShadowEngine::new(cfg.clone());
    let mut late = ShadowEngine::new(cfg);

    early.init_world(date(1450, 1), &[]);
    late.init_world(date(1780, 1), &[]);
    for pid in [1816u16, 236u16] {
        early.handle_command(&RpcCommand::SwitchPm { province_id: pid, building_slot: 2, pm_level: 2 });
        late.handle_command(&RpcCommand::SwitchPm { province_id: pid, building_slot: 2, pm_level: 2 });
    }

    let mut pf = Vec::new();
    let mut cf = Vec::new();
    let mut max_res_early = 0.0f64;
    let mut max_res_late = 0.0f64;
    for m in 1..=12u8 {
        let s1 = early.step_month(date(1450, m), &[], &mut pf, &mut cf);
        let s2 = late.step_month(date(1780, m), &[], &mut pf, &mut cf);
        max_res_early = max_res_early.max(s1.max_accounting_residual);
        max_res_late = max_res_late.max(s2.max_accounting_residual);
    }

    assert!(max_res_early < 1e-6, "1450 residual too high: {max_res_early}");
    assert!(max_res_late < 1e-6, "1780 residual too high: {max_res_late}");
    assert_eq!(early.validate_state(), None);
    assert_eq!(late.validate_state(), None);

    let early_sol = early.last_stats().avg_sol_lower;
    let late_sol = late.last_stats().avg_sol_lower;
    assert!(
        late_sol >= early_sol - 0.15,
        "1780 industrial era must remain prosperous (1450={early_sol:.3}, 1780={late_sol:.3})"
    );
}

#[test]
fn milestone7_ui_annual_delta_rsum_pct_and_day1_snapshot() {
    let mut e = ShadowEngine::new(cfg(EngineMode::Vic3));
    let ids = e.mapped_province_ids();
    let d0 = date(1444, 11);
    e.init_world(d0, &[]);
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    let snap = e.compute_initial_snapshot(d0, &[], &mut pf, &mut cf);
    assert!(snap.avg_sol_lower > 4.0, "Day-1 snapshot must populate live SoL, got {}", snap.avg_sol_lower);
    assert_eq!(pf.len(), ids.len(), "Day-1 snapshot must emit full province feedback");

    let mut ui0 = Vec::new();
    e.project_province_ui(684, &mut ui0);
    let get = |v: &[VarWrite], k: &str| v.iter().find(|x| x.key == k).map(|x| x.value_fp as f64 / 1000.0).unwrap();
    let pop0 = get(&ui0, "population");
    let dpop0 = get(&ui0, "NE_ec_dpop_total");
    assert!(dpop0.abs() < 1e-3, "Day-1 annual net pop delta must be ~0, got {dpop0}");
    assert!(get(&ui0, "NE_ec_dsp_rsum_lower") > 50.0, "Day-1 rsum must be percentage > 50%, got {}", get(&ui0, "NE_ec_dsp_rsum_lower"));
    assert!(get(&ui0, "NE_ec_dsp_emp") > 50.0 && get(&ui0, "NE_ec_dsp_emp") <= 100.01, "emp must be percent 50..100, got {}", get(&ui0, "NE_ec_dsp_emp"));
    let share_sum = get(&ui0, "NE_ec_dsp_share_lower") + get(&ui0, "NE_ec_dsp_share_middle") + get(&ui0, "NE_ec_dsp_share_upper");
    assert!((share_sum - 100.0).abs() < 0.2, "factor shares must sum to ~100%, got {share_sum}");

    // Advance 6 months and verify DPOP is true YTD delta (far smaller than total pop)
    run_months(&mut e, 6, &mut pf, &mut cf);
    let mut ui6 = Vec::new();
    e.project_province_ui(684, &mut ui6);
    let pop6 = get(&ui6, "population");
    let dpop_tot = get(&ui6, "NE_ec_dpop_total");
    let dpop_sum = get(&ui6, "NE_ec_dpop_lower") + get(&ui6, "NE_ec_dpop_middle") + get(&ui6, "NE_ec_dpop_upper");
    assert!((dpop_tot - dpop_sum).abs() < 0.02, "dpop_total ({dpop_tot}) must equal sum of tier deltas ({dpop_sum})");
    assert!(dpop_tot.abs() < pop6 * 0.10, "dpop_total ({dpop_tot}) must be a delta, not total pop ({pop6})");
    assert!(pop6 > pop0 * 0.98, "Hangzhou pop must not collapse in 6 months ({pop0} -> {pop6})");
}

#[test]
fn milestone7_hangzhou_684_metropolis_stability() {
    use tau_bridge_api::ProvinceInput;

    let mut e = ShadowEngine::new(cfg(EngineMode::Vic3));
    let mng: u64 = 0x004D_4E47;
    // Simulate Hangzhou (#684) as a non-capital Ming metropolis with 45% EU5 proximity
    let inputs = vec![ProvinceInput {
        province_id: 684,
        is_city: true,
        base_tax_fp: 13_000,
        base_production_fp: 12_000,
        base_manpower_fp: 5_000,
        local_autonomy_fp: 0,
        devastation_fp: 0,
        proximity_fp: 45_000,
        trade_good_id: 21, // silk -> treasure
        owner_tag: mng,
        controller_tag: mng,
        bldg_econ: None,
        bldg_civic: None,
    }];
    e.init_world(date(1444, 11), &inputs);
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    let mut ui = Vec::new();
    e.compute_initial_snapshot(date(1444, 11), &inputs, &mut pf, &mut cf);
    e.project_province_ui(684, &mut ui);
    let get = |v: &[VarWrite], k: &str| v.iter().find(|x| x.key == k).map(|x| x.value_fp as f64 / 1000.0).unwrap();
    let pop_start = get(&ui, "population");

    let mut max_resid = 0.0f64;
    for k in 0..60 {
        let d = date(1444 + ((11 + k) / 12) as i32, ((11 + k) % 12 + 1) as u8);
        let st = e.step_month(d, &inputs, &mut pf, &mut cf);
        max_resid = max_resid.max(st.max_accounting_residual);
    }
    e.project_province_ui(684, &mut ui);
    let pop_end = get(&ui, "population");
    let sol_l = get(&ui, "NE_ec_sol_lower");
    let food_sat = get(&ui, "NE_ec_sat_food_lower");
    assert!(sol_l >= 5.0, "Hangzhou lower SoL must stay healthy >= 5.0 after 5 years, got {sol_l}");
    assert!(food_sat >= 0.85, "Hangzhou lower food sat must stay >= 0.85, got {food_sat}");
    assert!(pop_end >= pop_start * 0.99, "Hangzhou pop must not decline in peacetime ({pop_start} -> {pop_end})");
    assert!(max_resid < 1e-6, "accounting residual must stay < 1e-6, got {max_resid:.2e}");
}

const MING: u64 = 0x004d_4e47;

fn projected(ui: &[VarWrite], key: &str) -> f64 {
    f64::from(ui.iter().find(|v| v.key == key).unwrap_or_else(|| panic!("missing {key}")).value_fp) / 1000.0
}

#[test]
fn huzhou_peaceful_growth_and_migration_balance() {
    let mut engine = ShadowEngine::new(cfg(EngineMode::Vic3));
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    let mut ui = Vec::new();
    let start = date(1444, 11);
    engine.init_world(start, &[]);
    engine.compute_initial_snapshot(start, &[], &mut pf, &mut cf);
    let hubs = [684, 5299];
    let start_population = hubs.map(|pid| {
        engine.project_province_ui(pid, &mut ui);
        assert_eq!(projected(&ui, "ne_ec_ready"), 1.0);
        projected(&ui, "population")
    });
    for k in 11..71 {
        engine.step_month(date(1444 + k / 12, (k % 12 + 1) as u8), &[], &mut pf, &mut cf);
    }
    for (pid, baseline) in hubs.into_iter().zip(start_population) {
        engine.project_province_ui(pid, &mut ui);
        assert!(projected(&ui, "population") > baseline * 1.02, "pid {pid}");
        assert!(projected(&ui, "NE_ec_sol_lower") >= 5.5, "pid {pid}");
        assert!(projected(&ui, "NE_ec_dsp_br_lower") > projected(&ui, "NE_ec_dsp_dr_lower"));
        let delta = projected(&ui, "NE_ec_dpop_total");
        let natural = projected(&ui, "NE_ec_nat_total");
        let migration = projected(&ui, "NE_ec_mig_total");
        assert!((delta - natural - migration).abs() <= 0.002);
        assert!(natural > migration.abs(), "pid {pid}");
    }
    let mut global_migration = 0.0;
    for &pid in engine.active_province_ids() {
        engine.project_province_ui(pid, &mut ui);
        global_migration += projected(&ui, "NE_ec_mig_total");
    }
    assert!(global_migration.abs() < 0.04, "rounded floating-point residual {global_migration}");
}

#[test]
fn day_one_mt_calibration_covers_ming_and_the_global_map() {
    use tau_bridge_api::ProvinceInput;
    let inputs: Vec<_> = include_str!("../data/ming_1444.txt").split_whitespace().map(|id| ProvinceInput {
        province_id: id.parse().unwrap(),
        is_city: true,
        owner_tag: MING,
        controller_tag: MING,
        proximity_fp: -1,
        trade_good_id: -1,
        ..ProvinceInput::default()
    }).collect();
    let mut engine = ShadowEngine::new(cfg(EngineMode::Vic3));
    let mut provinces = Vec::new();
    let mut countries = Vec::new();
    let day = date(1444, 11);
    engine.init_world(day, &inputs);
    engine.compute_initial_snapshot(day, &inputs, &mut provinces, &mut countries);
    assert_eq!(provinces.len(), 3800);
    let mut global = [0u32; 2];
    let mut ming = [0u32; 2];
    for fb in &provinces {
        assert!(fb.mt_dirty && (1..=127).contains(&fb.mt_tax_mask));
        assert!(fb.mt_trd_mask <= 63);
        let masks = [fb.mt_tax_mask, fb.mt_trd_mask];
        for g in 0..2 {
            global[g] += u32::from(masks[g]);
            if engine.province_owner(fb.province_id) == MING {
                ming[g] += u32::from(masks[g]);
            }
        }
    }
    let hz = provinces.iter().find(|p| p.province_id == 684).unwrap();
    assert!((24..=40).contains(&hz.mt_tax_mask), "{hz:?}");
    assert!((45..=63).contains(&hz.mt_trd_mask), "{hz:?}");
    let rural = provinces.iter().find(|p| p.province_id == 925).unwrap();
    assert!((3..=8).contains(&rural.mt_tax_mask), "{rural:?}");
    let country = countries.iter().find(|c| c.owner_tag == MING).unwrap();
    let tax_monthly = f64::from(ming[0]) * (0.50 / 12.0);
    assert!((80.0..=150.0).contains(&tax_monthly), "ming={ming:?} tax_mo={tax_monthly}");
    assert!(country.pop_fp > 0 && country.sol_fp > 0 && country.gdp_fp > 0 && country.tax_total_fp > 0);
    assert!(global[0] > ming[0] * 4 && global[0] < 40_000, "{global:?}");
    assert!(global.into_iter().zip(ming).all(|(g, m)| m > 0 && g > m * 2));
    engine.refresh_feedback(&mut provinces, &mut countries);
    assert!(provinces.iter().all(|p| !p.mt_dirty), "unchanged signatures must not be marked");
}

#[test]
fn production_and_impact_ui_keys_use_matching_units() {
    let mut engine = ShadowEngine::new(cfg(EngineMode::Vic3));
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    let mut ui = Vec::new();
    let day = date(1444, 11);
    engine.init_world(day, &[]);
    engine.compute_initial_snapshot(day, &[], &mut pf, &mut cf);
    engine.project_province_ui(684, &mut ui);
    let hz = pf.iter().find(|fb| fb.province_id == 684).unwrap();
    for good in ["food", "daily", "tool", "clothleather", "drink", "utensil", "treasure", "spice"] {
        let prod = projected(&ui, &format!("NE_ec_dsp_prod_{good}"));
        let share = projected(&ui, &format!("NE_ec_dsp_prod_share_{good}"));
        let revenue = projected(&ui, &format!("NE_ec_dsp_dom_m_rev_{good}"));
        let unit = projected(&ui, &format!("NE_ec_dsp_unit_{good}"));
        assert!((0.0..=100.0).contains(&share) && revenue >= 0.0);
        assert!((prod * unit - share * revenue / 100_000.0).abs() < 0.06, "{good}");
    }
    assert_eq!(projected(&ui, "NE_ec_imp_tax"), f64::from(hz.mt_tax_mask) * 0.50);
    assert_eq!(projected(&ui, "NE_ec_imp_trade"), f64::from(hz.mt_trd_mask) * 0.50);
    assert!(ui.iter().all(|v| v.key != "NE_ec_imp_mp" && v.key != "NE_ec_imp_sailors"));
    // No fake 1444 starting infra seeding: all building tiers default to 0 until synced from EU4.
    assert_eq!(projected(&ui, "NE_ec_infra_road"), 0.0);
    assert_eq!(projected(&ui, "NE_ec_infra_port"), 0.0);
    assert_eq!(projected(&ui, "NE_ec_infra_granary"), 0.0);
    assert_eq!(projected(&ui, "NE_ec_infra_lvl"), 0.0);
    assert_eq!(projected(&ui, "NE_ec_mig_total"), 0.0);
    engine.project_province_ui(u16::MAX, &mut ui);
    assert_eq!(projected(&ui, "ne_ec_ready"), 0.0);
    assert_eq!(projected(&ui, "NE_ec_infra_lvl"), 0.0);
    assert_eq!(projected(&ui, "NE_ec_imp_tax"), 0.0);
}

#[test]
fn switch_pm_updates_workshop_projection() {
    let mut engine = ShadowEngine::new(cfg(EngineMode::Vic3));
    let mut ui = Vec::new();
    let day = date(1444, 11);
    engine.init_world(day, &[]);
    engine.compute_initial_snapshot(day, &[], &mut Vec::new(), &mut Vec::new());
    let pid = 684;
    for pm_level in 0..=2 {
        assert!(engine.handle_command(&RpcCommand::SwitchPm { province_id: pid, building_slot: 2, pm_level }));
        engine.project_province_ui(pid, &mut ui);
        assert_eq!(projected(&ui, "NE_ec_pm_ws"), f64::from(pm_level));
    }
}

#[test]
fn real_building_bitmask_sync_updates_ui_mapi_mt_and_save_restore() {
    use tau_bridge_api::ProvinceInput;
    let dir = std::env::temp_dir().join(format!("tau_bldg_sync_restore_{}", std::process::id()));
    let config = EngineConfig { state_dir: Some(dir.to_str().unwrap().to_owned()), ..cfg(EngineMode::Vic3) };
    let pid = 684u16; // Hangzhou (coastal)
    let econ: u16 = 3 | (2 << 3) | (1 << 5) | (0b101 << 7) | (2 << 10) | (3 << 12); // road=3, dock=2, ship=1(port=3), water=2, prod=2, trade=3
    let civic: u16 = (2 << 4) | (1 << 6); // edu=2, health=1
    let day = date(1444, 11);
    let base_inputs = [ProvinceInput {
        province_id: pid,
        is_city: true,
        owner_tag: MING,
        controller_tag: MING,
        proximity_fp: 40_000,
        trade_good_id: -1,
        ..ProvinceInput::default()
    }];
    let mut engine = ShadowEngine::new(config.clone());
    let mut pf = Vec::new();
    let mut cf = Vec::new();
    let mut ui = Vec::new();
    engine.init_world(day, &base_inputs);
    engine.compute_initial_snapshot(day, &base_inputs, &mut pf, &mut cf);
    let base_fb = *pf.iter().find(|p| p.province_id == pid).unwrap();
    engine.project_province_ui(pid, &mut ui);
    assert_eq!(projected(&ui, "NE_ec_infra_lvl"), 0.0);

    let synced = engine.sync_province_buildings(pid, econ, civic).unwrap();
    assert_eq!(synced.infra_road, 3);
    assert_eq!(synced.infra_port, 3);
    assert_eq!(synced.infra_granary, 2);
    assert!(synced.mt_dirty);
    assert!(synced.mt_tax_mask >= base_fb.mt_tax_mask);
    assert!(synced.mt_trd_mask > base_fb.mt_trd_mask);
    engine.project_province_ui(pid, &mut ui);
    assert_eq!(projected(&ui, "NE_ec_infra_road"), 3.0);
    assert_eq!(projected(&ui, "NE_ec_infra_port"), 3.0);
    assert_eq!(projected(&ui, "NE_ec_infra_granary"), 2.0);
    assert_eq!(projected(&ui, "NE_ec_infra_lvl"), 8.0);

    // Save v4 snapshot and verify fresh EU4 building masks override on restore.
    engine.bind_campaign(None);
    let cid = engine.campaign_fingerprint();
    assert!(engine.save_default_snapshot());
    let fresh_econ: u16 = 2 | (1 << 3) | (0b111 << 7); // road=2, dock=1(port=1), water=3
    let restore_inputs = [ProvinceInput {
        bldg_econ: Some(fresh_econ),
        bldg_civic: Some(civic),
        ..base_inputs[0]
    }];
    let mut loaded = ShadowEngine::new(config);
    assert!(loaded.try_restore_campaign_snapshot(day, &restore_inputs, Some(cid)));
    loaded.project_province_ui(pid, &mut ui);
    assert_eq!(projected(&ui, "NE_ec_infra_road"), 2.0);
    assert_eq!(projected(&ui, "NE_ec_infra_port"), 1.0);
    assert_eq!(projected(&ui, "NE_ec_infra_granary"), 3.0);
    assert_eq!(projected(&ui, "NE_ec_infra_lvl"), 6.0);

    let _ = std::fs::remove_file(engine.default_snapshot_path());
    let _ = std::fs::remove_dir(dir);
}

#[test]
fn campaign_fingerprint_distinguishes_start_maps_and_live_instances() {
    use tau_bridge_api::ProvinceInput;
    let dir = std::env::temp_dir().join(format!("tau_campaign_fingerprint_{}", std::process::id()));
    let config = EngineConfig { state_dir: Some(dir.to_str().unwrap().to_owned()), ..cfg(EngineMode::Vic3) };
    let same_date = date(1444, 11);
    let inputs = [ProvinceInput {
        province_id: 684,
        is_city: true,
        owner_tag: MING,
        controller_tag: MING,
        proximity_fp: -1,
        trade_good_id: -1,
        ..ProvinceInput::default()
    }];
    let other_inputs = [ProvinceInput { owner_tag: 42, controller_tag: 42, ..inputs[0] }];
    let mut first = ShadowEngine::new(config.clone());
    first.init_world(same_date, &inputs);
    let owner_hash = first.campaign_fingerprint();
    first.bind_campaign(None);
    let first_id = first.campaign_fingerprint();
    assert!(first.save_default_snapshot());

    let mut second = ShadowEngine::new(config.clone());
    second.init_world(same_date, &other_inputs);
    assert_ne!(owner_hash, second.campaign_fingerprint());
    second.init_world(same_date, &inputs);
    assert_eq!(owner_hash, second.campaign_fingerprint());
    second.bind_campaign(None);
    assert_ne!(first_id, second.campaign_fingerprint());
    assert_ne!(first.default_snapshot_path(), second.default_snapshot_path());
    assert!(second.save_default_snapshot());

    let mut opened = ShadowEngine::new(config.clone());
    assert!(!opened.try_restore_campaign_snapshot(same_date, &other_inputs, Some(first_id)));
    assert!(!opened.try_restore_campaign_snapshot(same_date, &inputs, None));
    assert!(opened.try_restore_campaign_snapshot(same_date, &inputs, Some(first_id)));
    assert_eq!(opened.campaign_fingerprint(), first_id);
    assert!(opened.try_restore_campaign_snapshot(same_date, &inputs, Some(second.campaign_fingerprint())));

    let mut pf = Vec::new();
    let mut cf = Vec::new();
    let later = date(1445, 1);
    first.step_month(later, &other_inputs, &mut pf, &mut cf);
    assert!(first.save_default_snapshot());
    assert!(!opened.try_restore_campaign_snapshot(later, &inputs, Some(first_id)));
    assert!(opened.try_restore_campaign_snapshot(later, &other_inputs, Some(first_id)));
    assert_eq!(opened.campaign_fingerprint(), first_id);

    std::fs::remove_file(first.default_snapshot_path()).unwrap();
    std::fs::remove_file(second.default_snapshot_path()).unwrap();
    std::fs::remove_dir(dir).unwrap();
}

#[test]
fn mt_econ_end_to_end_default_mode_estate_mask_and_v6_snapshot() {
    use tau_core::mt_econ::geography::ESTATE_BIT_MANOR;

    // Default mode is now `EngineMode::MtEcon`
    let cfg_def = EngineConfig::default();
    assert_eq!(cfg_def.mode, EngineMode::MtEcon);
    assert_eq!(
        RpcCommand::parse("TAU:CMD:MODE:mt"),
        Some(RpcCommand::SetMode(EngineMode::MtEcon))
    );

    let mut engine = ShadowEngine::new(EngineConfig {
        log_perf: false,
        ..cfg_def
    });
    let init = engine.init_world(date(1444, 11), &[]);
    assert_eq!(init.active_provinces, 2_890);
    assert!(init.total_pop_k > 380_000.0 && init.total_pop_k < 390_000.0);

    let mut pf = Vec::new();
    let mut cf = Vec::new();
    engine.compute_initial_snapshot(date(1444, 11), &[], &mut pf, &mut cf);
    let hz = pf.iter().find(|p| p.province_id == 684).expect("Hangzhou must be active");
    let six_sum: i64 = hz.pop_classes_fp.iter().map(|&v| i64::from(v)).sum();
    let three_sum: i64 =
        i64::from(hz.pop_tax_fp) + i64::from(hz.pop_prod_fp) + i64::from(hz.pop_mp_fp);
    assert!(six_sum > 500_000, "Hangzhou 1444 pop should exceed 500k");
    assert!((six_sum - three_sum).abs() <= 10, "6-class and 3-track rollups must match");

    // Verify 3rd bitmask `TAU_bldg_estate` (`NE_manor`) updates MT estate mask cleanly
    let fb_est = engine
        .sync_province_buildings_all(684, 0, 0, ESTATE_BIT_MANOR)
        .expect("MtEcon must accept 3rd building bitmask");
    assert!(fb_est.mt_dirty);
    let hz_idx = engine.mt_world().geo.index_of(684).unwrap();
    assert_eq!(engine.mt_world().bldg_estate[hz_idx], ESTATE_BIT_MANOR);

    // Step across a year boundary (1444-12 -> 1445-01 -> 1445-02)
    for (y, m) in [(1444, 12), (1445, 1), (1445, 2)] {
        engine.step_month(date(y, m), &[], &mut pf, &mut cf);
    }
    assert_eq!(engine.validate_state(), None);

    // Verify UI projection emits 6-class variables and 5-page read-only metrics
    let mut ui = Vec::new();
    engine.project_province_ui(684, &mut ui);
    for key in [
        "TAU_pop_sf",
        "TAU_pop_nm",
        "TAU_pop_re",
        "TAU_pop_bg",
        "TAU_pop_no",
        "TAU_pop_cl",
        "population",
        "NE_ec_imp_tax",
        "NE_ec_imp_trade",
        "NE_ec_sol_tier",
    ] {
        assert!(ui.iter().any(|w| w.key == key), "missing UI key {key}");
    }

    // Verify TAUS v6 snapshot round-trip via `ShadowEngine`
    let bytes = engine.snapshot_bytes();
    assert_eq!(&bytes[..8], b"TAUS\x06\0\0\0");
    let mut restored = ShadowEngine::new(EngineConfig::default());
    restored.restore_snapshot_bytes(&bytes).expect("TAUS v6 restore via ShadowEngine must work");
    assert_eq!(restored.config.mode, EngineMode::MtEcon);
    assert_eq!(restored.snapshot_bytes(), bytes);
}
