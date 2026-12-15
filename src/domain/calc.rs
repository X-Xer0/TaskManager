use super::types::CpuCore;
use std::collections::{HashMap, VecDeque};

pub fn busy_pct(prev: &CpuCore, cur: &CpuCore) -> f32 {
    let total_delta = cur.total.saturating_sub(prev.total);
    let idle_delta = cur.idle.saturating_sub(prev.idle);
    if total_delta == 0 {
        return 0.0;
    }
    let busy = total_delta.saturating_sub(idle_delta) as f32;
    (busy / total_delta as f32 * 100.0).clamp(0.0, 100.0)
}

pub fn process_cpu_pct(proc_delta_ticks: u64, system_total_delta: u64, cpu_count: usize) -> f32 {
    if system_total_delta == 0 || cpu_count == 0 {
        return 0.0;
    }
    let pct = proc_delta_ticks as f32 / system_total_delta as f32 * cpu_count as f32 * 100.0;
    pct.clamp(0.0, cpu_count as f32 * 100.0)
}

pub fn rate_per_sec(counter_delta: u64, elapsed_secs: f64) -> u64 {
    if elapsed_secs <= 0.0 {
        return 0;
    }
    (counter_delta as f64 / elapsed_secs) as u64
}

pub fn counter_rate(prev: u64, cur: u64, elapsed_secs: f64) -> u64 {
    rate_per_sec(cur.saturating_sub(prev), elapsed_secs)
}

pub fn descendants_first(root: i32, edges: &[(i32, i32)]) -> Vec<i32> {
    let mut children: HashMap<i32, Vec<i32>> = HashMap::new();
    for &(child, parent) in edges {
        children.entry(parent).or_default().push(child);
    }
    let mut order = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut queue = VecDeque::from([root]);
    seen.insert(root);
    while let Some(pid) = queue.pop_front() {
        for &kid in children.get(&pid).map(Vec::as_slice).unwrap_or(&[]) {
            if seen.insert(kid) {
                order.push(kid);
                queue.push_back(kid);
            }
        }
    }
    order.reverse();
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::types::CpuCore;

    #[test]
    fn busy_math() {
        let prev = CpuCore {
            total: 1000,
            idle: 800,
        };
        let cur = CpuCore {
            total: 2000,
            idle: 1300,
        };
        assert!((busy_pct(&prev, &cur) - 50.0).abs() < 0.01);
        assert_eq!(busy_pct(&cur, &prev), 0.0);
    }

    #[test]
    fn tree_order_children_first() {
        let edges = [(2, 1), (3, 1), (4, 2), (5, 2), (6, 5)];
        let order = descendants_first(1, &edges);
        assert_eq!(order.len(), 5);
        let pos = |p: i32| order.iter().position(|&x| x == p).expect("present");
        assert!(pos(6) < pos(5));
        assert!(pos(5) < pos(2));
        assert!(!order.contains(&1));
    }
}
