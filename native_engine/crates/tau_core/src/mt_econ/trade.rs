//! MEIOU & Taxes v3.0 inter-sector trade arbitrage, endogenous `TN_ScoreSector`
//! conductor ranking, CoT-tiered reach network, `DistMult = 1 + 0.02*d`,
//! hard food distance lock (`DistMult < 1.1` / `d < 5`) & famine export lock,
//! cross-border tariffs, high-score biased allocation, 50/50 spread split, and
//! 2% intermediary commission — with **ZERO 83% trade magic money** (ADR-0010).
//!
//! Strictly conserves both physical goods and double-entry money (`< 1e-12`).

use super::goods::{GOOD_SPECS, NUM_MT_GOODS, NUM_TRADED_GOODS};
use crate::topology::Topology;

/// Hard food transport distance multiplier ceiling (`DistMult < 1.10`, i.e., `d < 5.0`).
pub const FOOD_MAX_DIST_MULT: f64 = 1.10;
/// MT intermediary commission rate (`2%` of exporter price).
pub const INTERMEDIARY_COMM_RATE: f64 = 0.02;

const EPS: f64 = 1e-12;

/// Precomputed all-pairs shortest hop distance & next-hop matrix across all
/// `N` EU4 trade domains (93 domains => ~8.6 KB, zero runtime BFS allocation).
#[derive(Debug, Clone)]
pub struct DomainReachGraph {
    pub num_domains: usize,
    /// `dist[a * n + b]` in hops (`u8::MAX` if unreachable).
    pub dist: Vec<u8>,
    /// `next_hop[a * n + b]` = first intermediate domain on shortest path from `a` to `b`.
    pub next_hop: Vec<u16>,
}

impl DomainReachGraph {
    pub fn from_topology(topo: &Topology) -> Self {
        let n = topo.domains.len();
        let mut dist = vec![u8::MAX; n * n];
        let mut next_hop = vec![u16::MAX; n * n];
        let mut queue = Vec::with_capacity(n);

        for src in 0..n {
            dist[src * n + src] = 0;
            next_hop[src * n + src] = src as u16;
            queue.clear();
            queue.push(src);
            let mut head = 0;
            while head < queue.len() {
                let u = queue[head];
                head += 1;
                let du = dist[src * n + u];
                if du == u8::MAX - 1 {
                    continue;
                }
                for &nb_u16 in &topo.domains[u].neighbors {
                    let v = nb_u16 as usize;
                    if v < n && dist[src * n + v] == u8::MAX {
                        dist[src * n + v] = du + 1;
                        next_hop[src * n + v] = if u == src { nb_u16 } else { next_hop[src * n + u] };
                        queue.push(v);
                    }
                }
            }
        }

        Self {
            num_domains: n,
            dist,
            next_hop,
        }
    }

    #[inline]
    pub fn hops(&self, a: usize, b: usize) -> u8 {
        if a < self.num_domains && b < self.num_domains {
            self.dist[a * self.num_domains + b]
        } else {
            u8::MAX
        }
    }

    #[inline]
    pub fn first_hop(&self, a: usize, b: usize) -> Option<u16> {
        if a < self.num_domains && b < self.num_domains {
            let h = self.next_hop[a * self.num_domains + b];
            if h != u16::MAX {
                return Some(h);
            }
        }
        None
    }
}

/// Convert domain hop count to MT transport distance `d` and `DistMult = 1 + 0.02 * d`.
/// - Same domain (`hops == 0`, different countries): `d = 0.5 -> 1.01`
/// - Adjacent domain (`hops == 1`): `d = 2.0 -> 1.04`
/// - 2-hop domain (`hops == 2`): `d = 4.0 -> 1.08` (`< 1.10` food threshold!)
/// - 3-hop domain (`hops == 3`): `d = 6.0 -> 1.12` (`>= 1.10` blocks food!)
#[inline]
pub fn dist_mult_for_hops(hops: u8) -> f64 {
    let d = match hops {
        0 => 0.5,
        1 => 2.0,
        2 => 4.0,
        3 => 6.0,
        4 => 8.0,
        h => f64::from(h) * 2.5,
    };
    1.0 + 0.02 * d
}

/// Maximum domain-hop reach allowed for a sector given its CoT tier, coastal status, and era year.
#[inline]
pub fn max_reach_hops(cot_level: u8, coastal: bool, year: i32) -> u8 {
    match cot_level {
        0 => 1,
        1 => 1,
        2 => 2,
        _ => {
            if coastal && year >= 1600 {
                4
            } else {
                3
            }
        }
    }
}

/// Mutable per-sector trade state participating in monthly inter-sector arbitrage (`M6`).
#[derive(Debug, Clone)]
pub struct SectorTradeState {
    pub domain_id: u16,
    pub owner_tag: u64,
    pub cot_level: u8,
    pub coastal: bool,
    pub avg_bu_pow: f64,
    pub monthly_sply51: f64,
    pub harbour_sum: f64,
    pub is_top_in_domain: bool,
    pub food_fill_avg: f64,
    pub stock: [f64; NUM_MT_GOODS],
    pub stockpile_size: [f64; NUM_MT_GOODS],
    pub prices: [f64; NUM_MT_GOODS],
    pub monthly_out: [f64; NUM_MT_GOODS],
    pub unmet_bid: [f64; NUM_MT_GOODS],
    /// Merchant operating working capital (part of global money supply!).
    pub mer_cash: f64,
    /// Trade profit realized this month (informational + commerce slot distribution).
    pub trade_profit: f64,
    /// Real physical trade turnover value (drives EU4 `TAU_mt_trd_mask`, zero magic money).
    pub trade_value: f64,
    pub imported: [f64; NUM_MT_GOODS],
    pub exported: [f64; NUM_MT_GOODS],
    pub unresolved_bid: [f64; NUM_MT_GOODS],
    pub remaining_offer: [f64; NUM_MT_GOODS],
    /// State shadow treasury delta from cross-border tariffs collected this month.
    pub tariff_collected: f64,
    /// Intermediary commission cash credited to this sector's merchant pool.
    pub intermediary_income: f64,
}

impl Default for SectorTradeState {
    fn default() -> Self {
        let mut prices = [1.0; NUM_MT_GOODS];
        for g in 0..NUM_MT_GOODS {
            prices[g] = GOOD_SPECS[g].base_price;
        }
        Self {
            domain_id: 0,
            owner_tag: 0,
            cot_level: 0,
            coastal: false,
            avg_bu_pow: 50.0,
            monthly_sply51: 0.0,
            harbour_sum: 0.0,
            is_top_in_domain: false,
            food_fill_avg: 1.0,
            stock: [0.0; NUM_MT_GOODS],
            stockpile_size: [10.0; NUM_MT_GOODS],
            prices,
            monthly_out: [0.0; NUM_MT_GOODS],
            unmet_bid: [0.0; NUM_MT_GOODS],
            mer_cash: 0.0,
            trade_profit: 0.0,
            trade_value: 0.0,
            imported: [0.0; NUM_MT_GOODS],
            exported: [0.0; NUM_MT_GOODS],
            unresolved_bid: [0.0; NUM_MT_GOODS],
            remaining_offer: [0.0; NUM_MT_GOODS],
            tariff_collected: 0.0,
            intermediary_income: 0.0,
        }
    }
}

/// Endogenous `TN_ScoreSector` ranking (Spec §7.2 M6, zero political/ship coupling).
#[inline]
pub fn calc_sector_trade_score(s: &SectorTradeState) -> f64 {
    let ann51 = (s.monthly_sply51.max(0.0)) * 12.0;
    if s.cot_level == 0 && ann51 < 0.25 {
        return 0.0;
    }
    let base = 1.0
        + 0.12 * ann51.sqrt()
        + 0.80 * f64::from(s.cot_level)
        + 0.15 * s.harbour_sum.max(0.0).sqrt();
    if s.is_top_in_domain {
        base * 1.15 + 1.5
    } else {
        base
    }
}

/// Compute cross-border tariff unit charge (`0.0` for intra-country trade).
#[inline]
pub fn calc_tariff_unit(
    owner_imp: u64,
    owner_exp: u64,
    p_imp: f64,
    p_exp: f64,
    imp_bu_pow: f64,
) -> f64 {
    if owner_imp == owner_exp && owner_imp != 0 {
        return 0.0;
    }
    let owner_tariff = 0.25;
    let bu01 = (imp_bu_pow.clamp(0.0, 100.0)) * 0.01;
    let eff_rate = (owner_tariff * (1.0 - (owner_tariff - bu01).max(0.0)) * 0.20).clamp(0.005, 0.08);
    0.5 * (p_imp + p_exp) * eff_rate
}

/// Preallocated scratch buffers for zero-alloc monthly inter-sector trade clearing.
#[derive(Debug, Default)]
pub struct TradeScratch {
    pub order: Vec<(usize, f64)>,
    pub offer: Vec<[f64; NUM_TRADED_GOODS]>,
    pub bid: Vec<[f64; NUM_TRADED_GOODS]>,
    pub domain_hub_sector: Vec<usize>,
    pub exporters_by_good: Vec<Vec<usize>>,
    pub partners: Vec<(usize, f64, f64, f64, f64, f64)>, // (exp_idx, score, avail, settle_p, tariff_u, comm_u)
}

impl TradeScratch {
    pub fn ensure_capacity(&mut self, num_sectors: usize, num_domains: usize) {
        if self.order.capacity() < num_sectors {
            self.order.reserve(num_sectors - self.order.capacity());
        }
        if self.offer.len() < num_sectors {
            self.offer.resize(num_sectors, [0.0; NUM_TRADED_GOODS]);
            self.bid.resize(num_sectors, [0.0; NUM_TRADED_GOODS]);
        }
        if self.domain_hub_sector.len() < num_domains {
            self.domain_hub_sector.resize(num_domains, usize::MAX);
        }
        if self.exporters_by_good.len() < NUM_TRADED_GOODS {
            self.exporters_by_good
                .resize_with(NUM_TRADED_GOODS, || Vec::with_capacity(64));
        }
        if self.partners.capacity() < 64 {
            self.partners.reserve(64);
        }
    }
}

/// Execute monthly inter-sector trade arbitrage (`M6`) across all active sectors.
///
/// Guarantees:
/// - **RF1**: Empty/0-commerce sectors stay finite (zero NaN/Inf).
/// - **RF5**: Food (`is_food`) enforces hard `DistMult < 1.10` (`d < 5`) and famine
///   export lock (exporter `offer = 0` when local food is unmet or below buffer).
/// - **ADR-0010**: **ZERO 83% trade magic money**. Every ducat paid by an importer
///   merchant equals `exporter_receipt + tariff_collected + intermediary_income` to `< 1e-12`,
///   and every unit exported equals the unit imported (`sum(stock)` invariant to `< 1e-12`).
pub fn run_inter_sector_trade(
    sectors: &mut [SectorTradeState],
    graph: &DomainReachGraph,
    year: i32,
    scratch: &mut TradeScratch,
) {
    let ns = sectors.len();
    if ns < 2 {
        for s in sectors.iter_mut() {
            s.trade_profit = 0.0;
            s.trade_value = 0.0;
            s.tariff_collected = 0.0;
            s.intermediary_income = 0.0;
            s.imported.fill(0.0);
            s.exported.fill(0.0);
            s.unresolved_bid.fill(0.0);
            s.remaining_offer.fill(0.0);
        }
        return;
    }

    scratch.ensure_capacity(ns, graph.num_domains);
    scratch.order.clear();
    scratch.domain_hub_sector[..graph.num_domains].fill(usize::MAX);
    for g in 0..NUM_TRADED_GOODS {
        scratch.exporters_by_good[g].clear();
    }

    // 1. Reset monthly trade accumulators, compute offers/bids & rank sectors by TN_ScoreSector.
    for (idx, s) in sectors.iter_mut().enumerate() {
        s.trade_profit = 0.0;
        s.trade_value = 0.0;
        s.tariff_collected = 0.0;
        s.intermediary_income = 0.0;
        s.imported.fill(0.0);
        s.exported.fill(0.0);
        s.unresolved_bid.fill(0.0);
        s.remaining_offer.fill(0.0);

        let score = calc_sector_trade_score(s);
        scratch.order.push((idx, score));

        // Track highest-scoring hub sector per domain for intermediary commission routing
        let d = s.domain_id as usize;
        if d < graph.num_domains {
            let cur = scratch.domain_hub_sector[d];
            if cur == usize::MAX || score > scratch.order[cur].1 {
                scratch.domain_hub_sector[d] = idx;
            }
        }

        let off = &mut scratch.offer[idx];
        let bd = &mut scratch.bid[idx];
        for g in 0..NUM_TRADED_GOODS {
            let stk = s.stock[g].max(0.0);
            let out_m = s.monthly_out[g].max(0.0);
            let unmet = s.unmet_bid[g].max(0.0);
            let sz = s.stockpile_size[g].max(1.0);

            // Famine export lock (RF5): never export food if local food unmet or stock < buffer
            if GOOD_SPECS[g].is_food {
                let safe_food_buf = (out_m * 6.0).max(sz * 0.25);
                if unmet > EPS || s.food_fill_avg < 0.90 || stk <= safe_food_buf {
                    off[g] = 0.0;
                } else {
                    off[g] = ((stk - safe_food_buf) * 0.45).max(0.0);
                }
            } else {
                // Keep 2 months of local buffer; offer surplus above buffer
                let safe_buf = (out_m * 2.0).max(sz * 0.15);
                if stk > safe_buf {
                    off[g] = ((stk - safe_buf) * 0.50).max(0.0);
                } else {
                    off[g] = 0.0;
                }
            }
            if off[g] > EPS {
                scratch.exporters_by_good[g].push(idx);
            }

            // Bid = unmet local demand + gentle stockpile replenishment ONLY for actively consumed goods
            let replenish = if out_m > EPS || unmet > EPS {
                let target_m = if GOOD_SPECS[g].is_food { 4.5 } else { 3.0 };
                ((out_m * target_m) - stk).max(0.0) * 0.14
            } else {
                0.0
            };
            bd[g] = (unmet + replenish).max(0.0);
        }
    }

    // Sort conductors descending by TN_ScoreSector (tie-break by sector index for determinism).
    scratch
        .order
        .sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    // 2. Each conductor executes profitable imports across reachable active exporters.
    for ord_pos in 0..scratch.order.len() {
        let (imp_idx, imp_score) = scratch.order[ord_pos];
        if imp_score <= 0.0 {
            continue;
        }
        let imp_dom = sectors[imp_idx].domain_id as usize;
        let imp_owner = sectors[imp_idx].owner_tag;
        let imp_bu = sectors[imp_idx].avg_bu_pow;
        let reach = max_reach_hops(sectors[imp_idx].cot_level, sectors[imp_idx].coastal, year);

        for g in 0..NUM_TRADED_GOODS {
            let want = scratch.bid[imp_idx][g];
            if want <= EPS || scratch.exporters_by_good[g].is_empty() {
                continue;
            }
            let p_imp = sectors[imp_idx].prices[g];
            let is_food = GOOD_SPECS[g].is_food;

            scratch.partners.clear();
            let mut min_partner_score = f64::INFINITY;
            let mut total_avail = 0.0;

            for &exp_idx in &scratch.exporters_by_good[g] {
                if exp_idx == imp_idx {
                    continue;
                }
                let avail = scratch.offer[exp_idx][g];
                if avail <= EPS {
                    continue;
                }
                let exp_dom = sectors[exp_idx].domain_id as usize;
                let hops = graph.hops(imp_dom, exp_dom);
                if hops == u8::MAX || hops > reach {
                    continue;
                }
                let dist_mult = dist_mult_for_hops(hops);
                // RF5 hard food distance lock: DistMult < 1.10 (d < 5)
                if is_food && dist_mult >= FOOD_MAX_DIST_MULT {
                    continue;
                }

                let p_exp = sectors[exp_idx].prices[g];
                let tariff_u = calc_tariff_unit(
                    imp_owner,
                    sectors[exp_idx].owner_tag,
                    p_imp,
                    p_exp,
                    imp_bu,
                );
                let comm_u = INTERMEDIARY_COMM_RATE * p_exp;
                let freight_u = (dist_mult - 1.0) * p_exp;
                let net_spread = p_imp - (p_exp + freight_u + tariff_u + comm_u);
                if net_spread <= 0.001 {
                    continue;
                }

                // Settlement price paid to exporter = p_exp + 0.5*net_spread + 0.5*freight_u
                // Importer total cash outlay per unit = settle_p + tariff_u + comm_u < p_imp
                let settle_p = p_exp + 0.5 * net_spread + 0.5 * freight_u;
                let p_score = net_spread + 0.10;
                if p_score < min_partner_score {
                    min_partner_score = p_score;
                }
                total_avail += avail;
                scratch
                    .partners
                    .push((exp_idx, p_score, avail, settle_p, tariff_u, comm_u));
            }

            if scratch.partners.is_empty() || total_avail <= EPS {
                continue;
            }

            // High-score biased allocation when supply exceeds conductor's bid (`TN_DoTradeDistrib`)
            let mut weights_sum = 0.0;
            let base_ratio = (want / total_avail).min(1.0);
            for p in scratch.partners.iter_mut() {
                let adj = if base_ratio < 1.0 {
                    p.2 * (1.0 - (1.0 - base_ratio) * (min_partner_score / p.1).clamp(0.0, 1.0))
                } else {
                    p.2
                };
                p.2 = adj.max(0.0);
                weights_sum += p.2;
            }
            let target_qty = want.min(total_avail);
            if weights_sum <= EPS || target_qty <= EPS {
                continue;
            }

            for k in 0..scratch.partners.len() {
                let (exp_idx, _, w_avail, settle_p, tariff_u, comm_u) = scratch.partners[k];
                let alloc_qty = (target_qty * (w_avail / weights_sum))
                    .min(scratch.offer[exp_idx][g])
                    .min(sectors[exp_idx].stock[g]);
                let unit_outlay = settle_p + tariff_u + comm_u;
                if alloc_qty <= EPS || unit_outlay <= EPS {
                    continue;
                }

                // Importer merchant working capital cap (no negative cash, exact double-entry!)
                let max_affordable = (sectors[imp_idx].mer_cash.max(0.0) * 0.85) / unit_outlay;
                let qty = alloc_qty.min(max_affordable);
                if qty <= EPS {
                    continue;
                }

                // Physical goods transfer (strictly conserved)
                sectors[exp_idx].stock[g] -= qty;
                sectors[imp_idx].stock[g] += qty;
                sectors[exp_idx].exported[g] += qty;
                sectors[imp_idx].imported[g] += qty;
                scratch.offer[exp_idx][g] = (scratch.offer[exp_idx][g] - qty).max(0.0);
                scratch.bid[imp_idx][g] = (scratch.bid[imp_idx][g] - qty).max(0.0);

                // Exact double-entry money transfer (ZERO magic money!)
                let exp_pay = qty * settle_p;
                let tariff_pay = qty * tariff_u;
                let comm_pay = qty * comm_u;
                let imp_total_pay = exp_pay + tariff_pay + comm_pay;

                sectors[imp_idx].mer_cash -= imp_total_pay;
                sectors[exp_idx].mer_cash += exp_pay;
                sectors[imp_idx].tariff_collected += tariff_pay;

                // Route 2% intermediary commission to first intermediate domain hub if hops >= 2,
                // otherwise split 50/50 between exporter & importer merchants.
                let exp_dom = sectors[exp_idx].domain_id as usize;
                let hops = graph.hops(imp_dom, exp_dom);
                let mid_idx = if hops >= 2 {
                    graph
                        .first_hop(imp_dom, exp_dom)
                        .and_then(|d| scratch.domain_hub_sector.get(d as usize).copied())
                        .filter(|&m| m != usize::MAX && m != imp_idx && m != exp_idx)
                } else {
                    None
                };
                if let Some(m) = mid_idx {
                    sectors[m].mer_cash += comm_pay;
                    sectors[m].intermediary_income += comm_pay;
                    sectors[m].trade_profit += comm_pay;
                    sectors[m].trade_value += comm_pay;
                } else {
                    sectors[exp_idx].mer_cash += 0.5 * comm_pay;
                    sectors[imp_idx].mer_cash += 0.5 * comm_pay;
                    sectors[exp_idx].intermediary_income += 0.5 * comm_pay;
                    sectors[imp_idx].intermediary_income += 0.5 * comm_pay;
                }

                // Real spread profit bookkeeping (both sides earn genuine spread, no new money)
                let p_exp = sectors[exp_idx].prices[g];
                let exp_gain = (exp_pay - qty * p_exp).max(0.0);
                let imp_gain = (qty * p_imp - imp_total_pay).max(0.0);
                sectors[exp_idx].trade_profit += exp_gain;
                sectors[imp_idx].trade_profit += imp_gain;
                let tv = qty * 0.5 * (p_imp + p_exp);
                sectors[exp_idx].trade_value += tv * 0.5;
                sectors[imp_idx].trade_value += tv * 0.5;
            }
        }
    }

    // 3. Record unresolved bids & remaining offers for M7 pricing feedback
    for idx in 0..ns {
        for g in 0..NUM_TRADED_GOODS {
            sectors[idx].unresolved_bid[g] = scratch.bid[idx][g];
            sectors[idx].remaining_offer[g] = scratch.offer[idx][g];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mt_econ::goods::{GOOD_GRAIN, GOOD_SILK};

    fn make_chain_graph(n: usize) -> DomainReachGraph {
        let mut dist = vec![u8::MAX; n * n];
        let mut next_hop = vec![u16::MAX; n * n];
        for i in 0..n {
            for j in 0..n {
                dist[i * n + j] = i.abs_diff(j) as u8;
                next_hop[i * n + j] = if i == j {
                    i as u16
                } else if j > i {
                    (i + 1) as u16
                } else {
                    (i - 1) as u16
                };
            }
        }
        DomainReachGraph {
            num_domains: n,
            dist,
            next_hop,
        }
    }

    #[test]
    fn food_trade_respects_distance_under_5_and_famine_export_lock() {
        let graph = make_chain_graph(5); // domains 0-1-2-3-4
        let mut scratch = TradeScratch::default();

        // Case A: Distance 3 hops -> d = 6.0 -> DistMult = 1.12 >= 1.10 => FOOD BLOCKED, SILK ALLOWED!
        let mut s_far = vec![SectorTradeState::default(), SectorTradeState::default()];
        s_far[0].domain_id = 0;
        s_far[0].owner_tag = 1;
        s_far[0].cot_level = 3;
        s_far[0].monthly_sply51 = 50.0;
        s_far[0].mer_cash = 50_000.0;
        s_far[0].prices[GOOD_GRAIN] = 10.0;
        s_far[0].prices[GOOD_SILK] = 60.0;
        s_far[0].unmet_bid[GOOD_GRAIN] = 100.0;
        s_far[0].unmet_bid[GOOD_SILK] = 20.0;

        s_far[1].domain_id = 3; // 3 hops away!
        s_far[1].owner_tag = 2;
        s_far[1].cot_level = 3;
        s_far[1].monthly_sply51 = 50.0;
        s_far[1].mer_cash = 50_000.0;
        s_far[1].prices[GOOD_GRAIN] = 2.0;
        s_far[1].prices[GOOD_SILK] = 20.0;
        s_far[1].stock[GOOD_GRAIN] = 500.0;
        s_far[1].stock[GOOD_SILK] = 100.0;
        s_far[1].stockpile_size[GOOD_GRAIN] = 500.0;
        s_far[1].stockpile_size[GOOD_SILK] = 100.0;

        run_inter_sector_trade(&mut s_far, &graph, 1500, &mut scratch);
        assert_eq!(s_far[0].imported[GOOD_GRAIN], 0.0, "food must be blocked when DistMult >= 1.10");
        assert!(s_far[0].imported[GOOD_SILK] > 5.0, "silk must still trade across 3 hops");

        // Case B: Adjacent (1 hop, DistMult = 1.04 < 1.10), but exporter has famine (`food_fill_avg < 0.90`)
        let mut s_famine = s_far.clone();
        s_famine[1].domain_id = 1; // 1 hop away
        s_famine[1].food_fill_avg = 0.70; // famine!
        run_inter_sector_trade(&mut s_famine, &graph, 1500, &mut scratch);
        assert_eq!(s_famine[0].imported[GOOD_GRAIN], 0.0, "famine lock must block food export");

        // Case C: Adjacent & healthy exporter -> food trades cleanly
        s_famine[1].food_fill_avg = 1.00;
        run_inter_sector_trade(&mut s_famine, &graph, 1500, &mut scratch);
        assert!(s_famine[0].imported[GOOD_GRAIN] > 10.0);
    }

    #[test]
    fn inter_sector_trade_conserves_goods_and_money_without_magic_money() {
        let graph = make_chain_graph(3); // 0 - 1 (intermediary) - 2
        let mut scratch = TradeScratch::default();
        let mut sectors = vec![
            SectorTradeState::default(),
            SectorTradeState::default(),
            SectorTradeState::default(),
        ];
        for (i, s) in sectors.iter_mut().enumerate() {
            s.domain_id = i as u16;
            s.owner_tag = (i + 1) as u64;
            s.cot_level = 3;
            s.monthly_sply51 = 40.0;
            s.mer_cash = 20_000.0;
        }
        sectors[0].prices[GOOD_SILK] = 50.0;
        sectors[0].unmet_bid[GOOD_SILK] = 40.0;
        sectors[2].prices[GOOD_SILK] = 18.0;
        sectors[2].stock[GOOD_SILK] = 200.0;
        sectors[2].stockpile_size[GOOD_SILK] = 200.0;

        let goods_before: f64 = sectors.iter().map(|s| s.stock[GOOD_SILK]).sum();
        let money_before: f64 = sectors.iter().map(|s| s.mer_cash).sum();

        run_inter_sector_trade(&mut sectors, &graph, 1500, &mut scratch);

        assert!(sectors[0].imported[GOOD_SILK] > 10.0);
        assert!(sectors[1].intermediary_income > 0.0, "middle hub must collect 2% commission");
        assert!(sectors[0].tariff_collected > 0.0, "cross-border tariff must be collected");

        let goods_after: f64 = sectors.iter().map(|s| s.stock[GOOD_SILK]).sum();
        let money_after: f64 = sectors
            .iter()
            .map(|s| s.mer_cash + s.tariff_collected)
            .sum();

        assert!((goods_after - goods_before).abs() < 1e-12);
        assert!(
            (money_after - money_before).abs() < 1e-10,
            "zero magic money conservation violated: diff={}",
            (money_after - money_before).abs()
        );
    }

    #[test]
    fn empty_domain_trade_stays_finite() {
        let graph = make_chain_graph(2);
        let mut scratch = TradeScratch::default();
        let mut sectors = vec![SectorTradeState::default(), SectorTradeState::default()];
        sectors[0].domain_id = 0;
        sectors[1].domain_id = 1;
        run_inter_sector_trade(&mut sectors, &graph, 1444, &mut scratch);
        for s in &sectors {
            assert!(s.mer_cash.is_finite() && s.trade_profit.is_finite());
            for g in 0..NUM_TRADED_GOODS {
                assert!(s.stock[g].is_finite() && s.prices[g].is_finite());
            }
        }
    }
}
