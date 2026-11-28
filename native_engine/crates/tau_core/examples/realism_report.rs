//! MEIOU & Taxes v3.0 50/100-Year Autonomous Economy Realism & Conservation Audit Report.
//!
//! Run with:
//!   cargo run -p tau_core --release --example realism_report --offline

use std::collections::BTreeMap;
use tau_bridge_api::{EngineConfig, EngineMode, Eu4Date, VarWrite};
use tau_core::mt_econ::goods::{
    GOOD_COAL, GOOD_FISH, GOOD_GRAIN, GOOD_LIVESTOCK, GOOD_TIMBER,
};
use tau_core::mt_econ::population::{
    CLASS_BG, CLASS_CL, CLASS_NM, CLASS_NO, CLASS_RE, CLASS_SF, NUM_CLASSES,
};
use tau_core::ShadowEngine;

fn date(year: i32, month: u8) -> Eu4Date {
    Eu4Date {
        raw_hours: Eu4Date::EPOCH_1_1_1_HOURS + ((year - 1) * 365 + (month as i32 - 1) * 30) * 24,
        year,
        month,
        day: 1,
    }
}

fn macro_region_pops(e: &ShadowEngine) -> BTreeMap<&'static str, f64> {
    let w = e.mt_world();
    let mut map: BTreeMap<&'static str, f64> = BTreeMap::new();
    for &idx in &w.active_indices {
        let g = &w.geo.provs[idx];
        let mr = w.geo.macro_region_of(g.superregion_id, g.region_id);
        let p: f64 = w.pop[idx].iter().sum();
        *map.entry(mr).or_insert(0.0) += p;
    }
    map
}

fn six_class_totals(e: &ShadowEngine) -> [f64; NUM_CLASSES] {
    let w = e.mt_world();
    let mut tot = [0.0f64; NUM_CLASSES];
    for &idx in &w.active_indices {
        for c in 0..NUM_CLASSES {
            tot[c] += w.pop[idx][c];
        }
    }
    tot
}

fn print_mt_cities(e: &ShadowEngine, prefix: &str) {
    let w = e.mt_world();
    let cities = [
        ("Nanjing", 1821u16),
        ("Hangzhou", 684u16),
        ("Beijing", 1816u16),
        ("Delhi", 522u16),
        ("Paris", 183u16),
        ("Cairo", 361u16),
        ("Constantinople", 151u16),
        ("Venice", 112u16),
        ("Kyoto", 1020u16),
        ("London", 236u16),
    ];
    for (name, pid) in cities {
        let Some(idx) = w.geo.index_of(pid) else {
            continue;
        };
        if !w.active[idx] {
            continue;
        }
        let p = w.pop[idx];
        let tot: f64 = p.iter().sum();
        let urb_pct = (p[CLASS_RE] + p[CLASS_BG]) / tot.max(1e-9) * 100.0;
        let sec = w.prov_to_sector[idx];
        let st = &w.sectors[sec];
        let food_out = st.monthly_out[GOOD_GRAIN]
            + st.monthly_out[GOOD_LIVESTOCK]
            + st.monthly_out[GOOD_FISH];
        let gr_sh = if food_out > 1e-9 {
            st.monthly_out[GOOD_GRAIN] / food_out * 100.0
        } else {
            0.0
        };
        let lv_sh = if food_out > 1e-9 {
            st.monthly_out[GOOD_LIVESTOCK] / food_out * 100.0
        } else {
            0.0
        };
        let fi_sh = if food_out > 1e-9 {
            st.monthly_out[GOOD_FISH] / food_out * 100.0
        } else {
            0.0
        };
        println!(
            "{prefix}{:14} (#{:4}): pop={:7.1}k urb={:4.1}% LifeC(SF/RE)={:.2}/{:.2} dev={:.0}/{:.0}/{:.0} px(G/L/F)={:.2}/{:.2}/{:.2} share(G/L/F)={:4.1}/{:4.1}/{:4.1}%",
            name,
            pid,
            tot,
            urb_pct,
            w.fill_lifec[idx][CLASS_SF],
            w.fill_lifec[idx][CLASS_RE],
            w.cur_dev[idx][0],
            w.cur_dev[idx][1],
            w.cur_dev[idx][2],
            st.prices[GOOD_GRAIN],
            st.prices[GOOD_LIVESTOCK],
            st.prices[GOOD_FISH],
            gr_sh,
            lv_sh,
            fi_sh,
        );
    }
}

fn print_snapshot(label: &str, e: &ShadowEngine, init_pop: f64, init_mr: &BTreeMap<&'static str, f64>) {
    let tot = e.mt_world().total_pop_k();
    let cls = six_class_totals(e);
    let mr = macro_region_pops(e);
    let (g_res, m_res) = e.mt_world().audit_conservation();
    println!("\n--- {label} ---");
    println!(
        "  Global Pop: {:.1}k ({:+.2}%) | Avg FillLifeC: {:.3} | Conservation max(goods={:.2e}, money={:.2e}) | Valid: {}",
        tot,
        (tot / init_pop - 1.0) * 100.0,
        e.mt_world().avg_fill_lifec(),
        g_res,
        m_res,
        e.validate_state().is_none(),
    );
    println!(
        "  6-Class Shares: SF={:.2}% NM={:.2}% RE={:.2}% BG={:.2}% NO={:.2}% CL={:.2}%",
        cls[CLASS_SF] / tot * 100.0,
        cls[CLASS_NM] / tot * 100.0,
        cls[CLASS_RE] / tot * 100.0,
        cls[CLASS_BG] / tot * 100.0,
        cls[CLASS_NO] / tot * 100.0,
        cls[CLASS_CL] / tot * 100.0,
    );
    print!("  Macro-Regions (k):");
    for (k, v) in &mr {
        let base = init_mr.get(k).copied().unwrap_or(*v);
        let pct = (v / base.max(1e-9) - 1.0) * 100.0;
        print!(" {k}={v:.0}({pct:+.1}%)");
    }
    println!();
    print_mt_cities(e, "    ");
}

fn audit_mt_econ_100y() -> bool {
    println!("================================================================================");
    println!("MEIOU & Taxes v3.0 (`EngineMode::MtEcon`) 50y / 100y Unassisted Realism Audit");
    println!("================================================================================");

    let mut cfg = EngineConfig::default();
    cfg.mode = EngineMode::MtEcon;
    cfg.log_perf = false;
    let mut e = ShadowEngine::new(cfg);
    let init = e.init_world(date(1444, 11), &[]);
    let init_mr = macro_region_pops(&e);
    println!(
        "Init 1444-11: active_provs={} active_sectors={} total_pop={:.1}k",
        init.active_provinces, init.active_markets, init.total_pop_k
    );
    print_snapshot("Year 0 (1444-11 Opening)", &e, init.total_pop_k, &init_mr);

    let mut pf = Vec::with_capacity(4096);
    let mut cf = Vec::with_capacity(256);
    let mut mo_us = Vec::with_capacity(1200);
    let mut yr_us = Vec::with_capacity(110);

    for k in 0..1200 {
        let d = date(1444 + ((10 + k) / 12) as i32, ((10 + k) % 12 + 1) as u8);
        let st = e.step_month(d, &[], &mut pf, &mut cf);
        if d.month == 1 {
            yr_us.push(st.compute_us);
        } else {
            mo_us.push(st.compute_us);
        }
        if k == 599 {
            print_snapshot("Year 50 (1494-10)", &e, init.total_pop_k, &init_mr);
        }
    }
    print_snapshot("Year 100 (1544-10)", &e, init.total_pop_k, &init_mr);

    mo_us.sort_unstable();
    yr_us.sort_unstable();
    let mo_p99 = mo_us[(mo_us.len() * 99) / 100] as f64 / 1000.0;
    let yr_p95 = yr_us[(yr_us.len() * 95) / 100] as f64 / 1000.0;
    let (g_res, m_res) = e.mt_world().audit_conservation();

    // Verify coal vs timber substitution in the industrial era (1650..1670)
    let mut cfg_coal = EngineConfig::default();
    cfg_coal.mode = EngineMode::MtEcon;
    cfg_coal.log_perf = false;
    let mut e_coal = ShadowEngine::new(cfg_coal);
    e_coal.init_world(date(1650, 1), &[]);
    for k in 0..240 {
        let d = date(1650 + (k / 12) as i32, (k % 12 + 1) as u8);
        e_coal.step_month(d, &[], &mut pf, &mut cf);
    }
    let lon_idx = e_coal.mt_world().geo.index_of(236).unwrap();
    let lon_sec = e_coal.mt_world().prov_to_sector[lon_idx];
    let st_lon = &e_coal.mt_world().sectors[lon_sec];
    let coal_used = st_lon.monthly_out[GOOD_COAL];
    let timber_used = st_lon.monthly_out[GOOD_TIMBER];
    let coal_share = if coal_used + timber_used > 1e-9 {
        coal_used / (coal_used + timber_used) * 100.0
    } else {
        0.0
    };
    println!(
        "\n--- Industrial-Era Fuel Substitution Check (London Sector, Year 1670) ---\n  px(timber)={:.2} px(coal)={:.2} (util_px: timber={:.2} vs coal={:.2}) | monthly_used: timber={:.1} coal={:.1} (coal_share={:.1}%)",
        st_lon.prices[GOOD_TIMBER],
        st_lon.prices[GOOD_COAL],
        st_lon.prices[GOOD_TIMBER],
        st_lon.prices[GOOD_COAL] / 1.80,
        timber_used,
        coal_used,
        coal_share,
    );

    let mut ui = Vec::<VarWrite>::with_capacity(400);
    e.project_province_ui(684, &mut ui);
    println!(
        "\n--- Gate Summary ---\n  100y Latency: monthly_p99={mo_p99:.3}ms, annual_p95={yr_p95:.3}ms | UI vars={}\n  Conservation: goods={g_res:.3e} (<1e-8: {}), money={m_res:.3e} (<1e-8: {})\n  State Valid (0 NaN/Inf/neg): {} | Coal Active in 1670: {}",
        ui.len(),
        g_res < 1e-8,
        m_res < 1e-8,
        e.validate_state().is_none() && e_coal.validate_state().is_none(),
        coal_used > 0.0,
    );

    let ok = g_res < 1e-8
        && m_res < 1e-8
        && e.validate_state().is_none()
        && e_coal.validate_state().is_none()
        && coal_used > 0.0
        && e.mt_world().total_pop_k() > init.total_pop_k * 0.80
        && e.mt_world().total_pop_k() < init.total_pop_k * 2.50;
    ok
}

fn main() {
    let ok = audit_mt_econ_100y();
    println!("\nOVERALL MT_ECON REALISM GATE: {}", if ok { "PASS" } else { "FAIL" });
    if !ok {
        std::process::exit(1);
    }
}
