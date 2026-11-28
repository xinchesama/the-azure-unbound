//! Monthly & annual hot-loop benchmark:
//!   `cargo run -p tau_core --release --example bench_world --offline -- --diag`
//!
//! Reports p50 / p95 / p99 / max milliseconds per simulated month for Parity,
//! Vic3, and the default MEIOU & Taxes v3.0 (`MtEcon`) engine:
//! - Legacy Parity / Vic3 target: `p99 < 5.0 ms / month`
//! - `MtEcon` hybrid cadence target: non-January monthly `p99 < 8.0 ms` and
//!   January annual structural tick `p95 < 30.0 ms` (`max < 30.0 ms` preferred).

use std::time::Instant;
use tau_bridge_api::{CountryFeedback, EngineConfig, EngineMode, Eu4Date, ProvinceFeedback};
use tau_core::ShadowEngine;

const WARMUP: usize = 24;
// 480 samples (40 years) keep p99 robust against OS scheduler jitter.
const MONTHS: usize = 480;
const LEGACY_TARGET_MS: f64 = 5.0;
const MT_MONTH_TARGET_MS: f64 = 8.0;
const MT_YEAR_TARGET_MS: f64 = 30.0;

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

#[inline]
fn month_date(k: usize) -> Eu4Date {
    Eu4Date {
        raw_hours: Eu4Date::EPOCH_1_1_1_HOURS + ((1443 * 365) + k as i32 * 30) * 24,
        year: 1444 + ((10 + k) / 12) as i32,
        month: ((10 + k % 12) % 12 + 1) as u8,
        day: 1,
    }
}

fn percentile_us(sorted: &[u64], q: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() - 1) as f64 * q).round() as usize;
    sorted[idx] as f64 / 1000.0
}

fn bench(mode: EngineMode) -> bool {
    let mut engine = ShadowEngine::new(cfg(mode));
    let init = engine.init_world(month_date(0), &[]);
    let mut pf: Vec<ProvinceFeedback> = Vec::with_capacity(4096);
    let mut cf: Vec<CountryFeedback> = Vec::with_capacity(256);

    for k in 0..WARMUP {
        engine.step_month(month_date(k), &[], &mut pf, &mut cf);
    }

    let mut all_samples = Vec::with_capacity(MONTHS);
    let mut regular_samples = Vec::with_capacity(MONTHS);
    let mut jan_samples = Vec::with_capacity(MONTHS / 12 + 2);
    let wall_start = Instant::now();
    let diag = std::env::args().any(|a| a == "--diag");
    let mut by_mo = [0u64; 12];
    let mut by_mo_cnt = [0u64; 12];
    let mut phase_sum = [0u64; 8];
    let mut phase_reg_cnt = 0u64;
    for k in WARMUP..WARMUP + MONTHS {
        let d = month_date(k);
        let stats = engine.step_month(d, &[], &mut pf, &mut cf);
        all_samples.push(stats.compute_us);
        if d.month == 1 {
            jan_samples.push(stats.compute_us);
        } else {
            regular_samples.push(stats.compute_us);
            if mode == EngineMode::MtEcon {
                let ph = engine.mt_world().last_phase_us;
                for p in 0..8 {
                    phase_sum[p] += u64::from(ph[p]);
                }
                phase_reg_cnt += 1;
            }
        }
        by_mo[(d.month - 1) as usize] += stats.compute_us;
        by_mo_cnt[(d.month - 1) as usize] += 1;
    }
    if diag {
        if mode == EngineMode::MtEcon && phase_reg_cnt > 0 {
            let names = ["M2", "DB1a", "Ord1b", "Clr", "SetInt", "M67", "M8", "AudM9"];
            print!("  regular-month phase mean_ms:");
            for p in 0..8 {
                print!(
                    " {}={:.2}",
                    names[p],
                    phase_sum[p] as f64 / phase_reg_cnt as f64 / 1000.0
                );
            }
            println!();
        }
        print!("  mean_ms by calendar month:");
        for m in 0..12 {
            print!(
                " m{:02}={:.2}",
                m + 1,
                by_mo[m] as f64 / by_mo_cnt[m].max(1) as f64 / 1000.0
            );
        }
        println!();
        let q = MONTHS / 4;
        print!("  mean_ms by decade:");
        for qi in 0..4 {
            let avg =
                all_samples[qi * q..(qi + 1) * q].iter().sum::<u64>() as f64 / q as f64 / 1000.0;
            print!(" y{:02}-y{:02}={:.2}", qi * 10, (qi + 1) * 10, avg);
        }
        println!();
    }
    let wall_ms = wall_start.elapsed().as_secs_f64() * 1000.0;

    all_samples.sort_unstable();
    regular_samples.sort_unstable();
    jan_samples.sort_unstable();

    let p50 = percentile_us(&all_samples, 0.50);
    let p95 = percentile_us(&all_samples, 0.95);
    let p99 = percentile_us(&all_samples, 0.99);
    let max = percentile_us(&all_samples, 1.0);
    let mean = all_samples.iter().sum::<u64>() as f64 / all_samples.len() as f64 / 1000.0;
    let wall_avg = wall_ms / MONTHS as f64;

    println!(
        "{mode:?}  provs={} mkts={} n={MONTHS}  p50={p50:.3}ms  p95={p95:.3}ms  p99={p99:.3}ms  max={max:.3}ms  mean={mean:.3}ms  wall/mo={wall_avg:.3}ms",
        init.active_provinces, init.active_markets
    );

    if mode == EngineMode::MtEcon {
        let mo_p50 = percentile_us(&regular_samples, 0.50);
        let mo_p95 = percentile_us(&regular_samples, 0.95);
        let mo_p99 = percentile_us(&regular_samples, 0.99);
        let yr_p50 = percentile_us(&jan_samples, 0.50);
        let yr_p95 = percentile_us(&jan_samples, 0.95);
        let yr_max = percentile_us(&jan_samples, 1.0);
        let mo_ok = mo_p99 < MT_MONTH_TARGET_MS;
        let yr_ok = yr_p95 < MT_YEAR_TARGET_MS && yr_max < MT_YEAR_TARGET_MS;
        println!(
            "        monthly (m02..m12) p50={mo_p50:.3}ms p95={mo_p95:.3}ms p99={mo_p99:.3}ms (target < {MT_MONTH_TARGET_MS:.1}ms: {})",
            if mo_ok { "PASS" } else { "FAIL" }
        );
        println!(
            "        annual  (m01 tick) p50={yr_p50:.3}ms p95={yr_p95:.3}ms max={yr_max:.3}ms (target < {MT_YEAR_TARGET_MS:.1}ms: {})",
            if yr_ok { "PASS" } else { "FAIL" }
        );
        mo_ok && yr_ok
    } else {
        println!(
            "        target p99 < {LEGACY_TARGET_MS:.1}ms/month: {} (p99={p99:.3}ms)",
            if p99 < LEGACY_TARGET_MS { "PASS" } else { "FAIL" }
        );
        p99 < LEGACY_TARGET_MS
    }
}

fn main() {
    println!("tau_core hot-loop benchmark (24 warmup months discarded, 480 measured months)\n");
    let mt_ok = bench(EngineMode::MtEcon);
    let parity_ok = bench(EngineMode::Parity);
    let vic3_ok = bench(EngineMode::Vic3);
    println!(
        "\nRESULT: MtEcon={} / Parity={} / Vic3={}",
        if mt_ok { "PASS" } else { "FAIL" },
        if parity_ok { "PASS" } else { "FAIL" },
        if vic3_ok { "PASS" } else { "FAIL" },
    );
    if !mt_ok || !parity_ok || !vic3_ok {
        std::process::exit(1);
    }
}
