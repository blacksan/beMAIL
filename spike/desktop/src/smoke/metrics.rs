//! Percentiles and process memory.

use serde::Serialize;

#[derive(Serialize, Default)]
pub struct Summary {
    pub count: usize,
    pub p50_ms: f64,
    pub p95_ms: f64,
    pub max_ms: f64,
}

/// Nearest-rank percentiles.
pub fn summarise(mut samples: Vec<f64>) -> Summary {
    if samples.is_empty() {
        return Summary::default();
    }
    samples.sort_by(f64::total_cmp);
    let rank = |p: f64| {
        let index = (p * samples.len() as f64).ceil() as usize;
        round(samples[index.clamp(1, samples.len()) - 1])
    };
    Summary {
        count: samples.len(),
        p50_ms: rank(0.50),
        p95_ms: rank(0.95),
        max_ms: rank(1.0),
    }
}

pub fn round(ms: f64) -> f64 {
    (ms * 100.).round() / 100.
}

pub fn resident_mb() -> Option<f64> {
    memory_stats::memory_stats().map(|m| round(m.physical_mem as f64 / 1_048_576.))
}

/// Resident memory of the web engine's helper processes. Shared pages are
/// counted once per process, so this overstates what they cost.
#[cfg(target_os = "linux")]
pub fn children_resident_mb() -> Option<f64> {
    let mut processes = Vec::new();
    for entry in std::fs::read_dir("/proc").ok()?.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
            continue;
        };
        let Ok(status) = std::fs::read_to_string(entry.path().join("status")) else {
            continue;
        };
        let field = |name: &str| -> Option<u64> {
            let line = status.lines().find(|l| l.starts_with(name))?;
            line.split_whitespace().nth(1)?.parse().ok()
        };
        processes.push((pid, field("PPid:"), field("VmRSS:").unwrap_or(0)));
    }
    let mut family = vec![std::process::id()];
    let mut total = 0;
    let mut next = 0;
    while let Some(parent) = family.get(next).copied() {
        for (pid, ppid, rss) in &processes {
            if *ppid == Some(u64::from(parent)) {
                family.push(*pid);
                total += rss;
            }
        }
        next += 1;
    }
    Some(round(total as f64 / 1024.))
}

#[cfg(not(target_os = "linux"))]
pub fn children_resident_mb() -> Option<f64> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nearest_rank() {
        let s = summarise((1..=100).map(f64::from).collect());
        assert_eq!(
            (s.count, s.p50_ms, s.p95_ms, s.max_ms),
            (100, 50., 95., 100.)
        );
    }
}
