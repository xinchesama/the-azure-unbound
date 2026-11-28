//! Compile-time embedded / startup-parsed province<->trade-node topology.
//!
//! `p1a_registry.json` (3,800 city provinces, 93 domains) and
//! `trade_topology.json` (93 nodes, 98 undirected links) are embedded with
//! `include_str!`, then parsed once during `init_world` into dense SoA tables.
//! No external crate and no per-month parsing is involved.

use crate::json::{self, Json};
use crate::params::good_index;
use std::path::Path;
use tau_bridge_api::MAX_PROVINCE_ID;

const REGISTRY_JSON: &str = include_str!("../data/p1a_registry.json");
const TOPOLOGY_JSON: &str = include_str!("../data/trade_topology.json");
// Land IDs sharing a pixel edge with sea_starts in the mod's province map.
const COASTAL_PROVINCES: &str = include_str!("../data/coastal_provinces.txt");

#[derive(Debug, Clone)]
pub struct DomainMeta {
    pub name: String,
    pub anchor: u16,
    /// Raw `members` array from the registry (the anchor may or may not be present).
    pub members: Vec<u16>,
    /// Anchor followed by every distinct member; used by the simulation loops.
    pub all_members: Vec<u16>,
    pub neighbors: Vec<u16>,
}

#[allow(dead_code)]
#[derive(Debug, Clone)]
pub struct Topology {
    /// `u16::MAX` for non-city / unmapped province IDs.
    pub prov_to_domain: Vec<u16>,
    pub domains: Vec<DomainMeta>,
    /// 98 undirected domain-index pairs.
    pub trade_edges: Vec<(u16, u16)>,
    /// 196 directed domain-index pairs derived from `trade_edges`.
    pub directed_edges: Vec<(u16, u16)>,
    pub member_offsets: Vec<u32>,
    pub members_flat: Vec<u16>,
    /// CSR province adjacency built from domain rings and inter-domain anchor trade links.
    pub neighbor_offsets: Vec<u32>,
    pub neighbors_flat: Vec<u16>,
    pub reg_dev: Vec<f64>,
    pub reg_good: Vec<u8>,
    pub reg_pops: Vec<[f64; 3]>,
    pub coastal: Vec<bool>,
    pub declared_provinces: usize,
}

#[allow(dead_code)]
impl Topology {
    pub fn load(data_dir: Option<&str>) -> Self {
        let registry_text = match data_dir {
            Some(dir) => std::fs::read_to_string(Path::new(dir).join("p1a_registry.json"))
                .unwrap_or_else(|_| REGISTRY_JSON.to_string()),
            None => REGISTRY_JSON.to_string(),
        };
        let topology_text = match data_dir {
            Some(dir) => std::fs::read_to_string(Path::new(dir).join("trade_topology.json"))
                .unwrap_or_else(|_| TOPOLOGY_JSON.to_string()),
            None => TOPOLOGY_JSON.to_string(),
        };
        let registry = json::parse(&registry_text).expect("embedded p1a_registry.json is valid JSON");
        let trade = json::parse(&topology_text).expect("embedded trade_topology.json is valid JSON");

        let declared_provinces = registry
            .get("provinces")
            .and_then(Json::as_u64)
            .unwrap_or(MAX_PROVINCE_ID as u64) as usize;

        let mut prov_to_domain = vec![u16::MAX; MAX_PROVINCE_ID];
        let mut reg_dev = vec![0.0f64; MAX_PROVINCE_ID];
        let mut reg_good = vec![u8::MAX; MAX_PROVINCE_ID];
        let mut reg_pops = vec![[0.0f64; 3]; MAX_PROVINCE_ID];
        let mut domains: Vec<DomainMeta> = Vec::new();

        if let Some(list) = registry.get("domains").and_then(Json::as_arr) {
            for d in list {
                let idx = domains.len() as u16;
                let name = d.get("name").and_then(Json::as_str).unwrap_or("").to_string();
                let anchor = d.get("anchor").and_then(Json::as_u64).unwrap_or(0) as u16;
                let members: Vec<u16> = d
                    .get("members")
                    .and_then(Json::as_arr)
                    .map(|a| a.iter().filter_map(|v| v.as_u64().map(|x| x as u16)).collect())
                    .unwrap_or_default();

                let mut all_members = Vec::with_capacity(members.len() + 1);
                if (anchor as usize) < MAX_PROVINCE_ID {
                    all_members.push(anchor);
                }
                for m in &members {
                    if *m != anchor && (*m as usize) < MAX_PROVINCE_ID {
                        all_members.push(*m);
                    }
                }

                for p in &all_members {
                    prov_to_domain[*p as usize] = idx;
                }

                if let Some(fields) = d.get("dev").and_then(Json::as_obj) {
                    for (k, v) in fields {
                        if let (Ok(pid), Some(value)) = (k.parse::<usize>(), v.as_f64()) {
                            if pid < MAX_PROVINCE_ID {
                                reg_dev[pid] = value;
                            }
                        }
                    }
                }
                if let Some(fields) = d.get("goods").and_then(Json::as_obj) {
                    for (k, v) in fields {
                        if let (Ok(pid), Some(name)) = (k.parse::<usize>(), v.as_str()) {
                            if pid < MAX_PROVINCE_ID {
                                reg_good[pid] = good_index(name).unwrap_or(usize::MAX) as u8;
                            }
                        }
                    }
                }
                if let Some(fields) = d.get("pops").and_then(Json::as_obj) {
                    for (k, v) in fields {
                        if let Ok(pid) = k.parse::<usize>() {
                            if pid >= MAX_PROVINCE_ID {
                                continue;
                            }
                            let mut pops = [0.0f64; 3];
                            for (t, tier) in crate::params::TIERS.iter().enumerate() {
                                pops[t] = v.get(tier).and_then(Json::as_f64).unwrap_or(0.0);
                            }
                            reg_pops[pid] = pops;
                        }
                    }
                }

                domains.push(DomainMeta {
                    name,
                    anchor,
                    members,
                    all_members,
                    neighbors: Vec::new(),
                });
            }
        }

        let mut name_to_domain = std::collections::HashMap::with_capacity(domains.len());
        for (i, d) in domains.iter().enumerate() {
            name_to_domain.insert(d.name.as_str(), i as u16);
        }

        let mut trade_edges: Vec<(u16, u16)> = Vec::new();
        let links = trade
            .get("pairs_undirected")
            .and_then(Json::as_arr)
            .or_else(|| trade.get("links").and_then(Json::as_arr));
        if let Some(links) = links {
            for link in links {
                let pair: Vec<u16> = link
                    .as_arr()
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str())
                            .filter_map(|name| name_to_domain.get(name).copied())
                            .collect()
                    })
                    .unwrap_or_default();
                if pair.len() == 2 && pair[0] != pair[1] {
                    let e = (pair[0], pair[1]);
                    if !trade_edges.contains(&e) && !trade_edges.contains(&(e.1, e.0)) {
                        trade_edges.push(e);
                    }
                }
            }
        }
        // `name_to_domain` holds `&str` keys borrowed from `domains`; drop it
        // before taking a mutable borrow to fill each domain's neighbor list.
        drop(name_to_domain);
        for &(a, b) in &trade_edges {
            domains[a as usize].neighbors.push(b);
            domains[b as usize].neighbors.push(a);
        }

        let mut directed_edges = Vec::with_capacity(trade_edges.len() * 2);
        for &(a, b) in &trade_edges {
            directed_edges.push((a, b));
            directed_edges.push((b, a));
        }

        let mut member_offsets = Vec::with_capacity(domains.len() + 1);
        let mut members_flat = Vec::new();
        member_offsets.push(0u32);
        for d in &domains {
            members_flat.extend_from_slice(&d.all_members);
            member_offsets.push(members_flat.len() as u32);
        }

        // Build deterministic undirected province adjacency from domain local rings
        // plus inter-domain anchor trade links.
        let mut adj: Vec<Vec<u16>> = vec![Vec::new(); MAX_PROVINCE_ID];
        let add_edge = |adj: &mut [Vec<u16>], u: u16, v: u16| {
            let (ui, vi) = (u as usize, v as usize);
            if u == v || ui >= MAX_PROVINCE_ID || vi >= MAX_PROVINCE_ID {
                return;
            }
            if !adj[ui].contains(&v) {
                adj[ui].push(v);
            }
            if !adj[vi].contains(&u) {
                adj[vi].push(u);
            }
        };
        for d in &domains {
            let m = &d.all_members;
            let n = m.len();
            if n >= 2 {
                for k in 0..n {
                    add_edge(&mut adj, m[k], m[(k + 1) % n]);
                    if n >= 4 {
                        add_edge(&mut adj, m[k], m[(k + 2) % n]);
                    }
                }
            }
        }
        for &(da, db) in &trade_edges {
            add_edge(&mut adj, domains[da as usize].anchor, domains[db as usize].anchor);
        }
        let mut neighbor_offsets = Vec::with_capacity(MAX_PROVINCE_ID + 1);
        let mut neighbors_flat = Vec::with_capacity(MAX_PROVINCE_ID * 4);
        neighbor_offsets.push(0u32);
        for list in &mut adj {
            list.sort_unstable();
            neighbors_flat.extend_from_slice(list);
            neighbor_offsets.push(neighbors_flat.len() as u32);
        }

        let coastal_text = data_dir
            .and_then(|dir| std::fs::read_to_string(Path::new(dir).join("coastal_provinces.txt")).ok());
        let mut coastal = vec![false; MAX_PROVINCE_ID];
        for id in coastal_text.as_deref().unwrap_or(COASTAL_PROVINCES).split_whitespace() {
            if let Ok(pid) = id.parse::<usize>() {
                if let Some(slot) = coastal.get_mut(pid) {
                    *slot = true;
                }
            }
        }
        Self {
            prov_to_domain,
            domains,
            trade_edges,
            directed_edges,
            member_offsets,
            members_flat,
            neighbor_offsets,
            neighbors_flat,
            reg_dev,
            reg_good,
            reg_pops,
            coastal,
            declared_provinces,
        }
    }

    #[inline]
    pub fn neighbors(&self, pid: usize) -> &[u16] {
        if pid + 1 >= self.neighbor_offsets.len() {
            return &[];
        }
        let a = self.neighbor_offsets[pid] as usize;
        let b = self.neighbor_offsets[pid + 1] as usize;
        &self.neighbors_flat[a..b]
    }

    #[inline]
    pub fn domain_of(&self, province_id: u16) -> Option<u16> {
        let d = self.prov_to_domain.get(province_id as usize).copied().unwrap_or(u16::MAX);
        if d == u16::MAX {
            None
        } else {
            Some(d)
        }
    }

    #[inline]
    pub fn members(&self, domain: u16) -> &[u16] {
        let a = self.member_offsets[domain as usize] as usize;
        let b = self.member_offsets[domain as usize + 1] as usize;
        &self.members_flat[a..b]
    }

    /// Stable list of all mapped city provinces (handy for tests / benchmarks).
    pub fn mapped_province_ids(&self) -> Vec<u16> {
        self.prov_to_domain
            .iter()
            .enumerate()
            .filter_map(|(id, d)| if *d != u16::MAX { Some(id as u16) } else { None })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_tables_have_expected_shape() {
        let t = Topology::load(None);
        assert_eq!(t.domains.len(), 93, "registry must contain exactly 93 domains");
        assert_eq!(t.trade_edges.len(), 98, "topology must contain 98 undirected links");
        assert_eq!(t.directed_edges.len(), 196);
        assert_eq!(t.declared_provinces, 3800);
        assert_eq!(t.mapped_province_ids().len(), 3800);
        for d in &t.domains {
            assert!(!d.all_members.is_empty());
            assert_eq!(d.all_members[0], d.anchor);
        }
    }
}
