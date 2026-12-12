//! What the disc tests share: AW.20's one way of timing a decode, and the
//! 1-minute load a run's log prints beside it. [`examples/bink_perf.rs`]
//! takes this file too, so the perf lane's tool and the speed tests time the
//! same way.
//!
//! [`examples/bink_perf.rs`]: ../../examples/bink_perf.rs

use std::time::Instant;

/// Passes a timing takes, the best one kept: five since AW.170's perf lane
/// (the same build spreads 0.2 to 3% over passes on video, so three left too
/// little to pick from).
pub const PASSES: usize = 5;

/// The 1-minute load average (`sysctl -n vm.loadavg`'s second field), or `?`
/// where there is no `sysctl`.
pub fn load() -> String {
    std::process::Command::new("sysctl")
        .args(["-n", "vm.loadavg"])
        .output()
        .ok()
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| s.split_whitespace().nth(1).map(str::to_string))
        .unwrap_or_else(|| "?".into())
}

/// One file's speed (openspec AW.20): milliseconds a frame on one thread over
/// the whole file, the best of [`PASSES`] passes by mean, with the load before
/// and after.
pub struct Speed {
    pub frames: usize,
    pub mean: f64,
    pub p95: f64,
    pub largest: f64,
    pub load_before: String,
    pub load_after: String,
}

impl std::fmt::Display for Speed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} frames: mean {:.3} ms, 95th percentile {:.3} ms, largest {:.3} ms a frame (best \
             of {PASSES} passes by mean); 1-minute load before {}, after {}",
            self.frames, self.mean, self.p95, self.largest, self.load_before, self.load_after
        )
    }
}

/// AW.20's method for every family: every packet read before the clock
/// starts, [`PASSES`] passes over the whole file each on a fresh decoder from
/// `open`, each frame timed alone around `decode` (which black-boxes its
/// answer), and the pass with the lowest mean kept with its 95th percentile
/// and largest frame.
pub fn milliseconds_a_frame<D>(
    packets: &[(Vec<u8>, bool)],
    open: impl FnMut() -> D,
    mut decode: impl FnMut(&mut D, &[u8], bool),
) -> Speed {
    milliseconds_an_item(packets, open, |d, (p, k)| decode(d, p, *k))
}

/// [`milliseconds_a_frame`]'s method over any list: `each` timed alone on
/// every item, a fresh state from `open` a pass.
pub fn milliseconds_an_item<T, D>(
    items: &[T],
    mut open: impl FnMut() -> D,
    mut each: impl FnMut(&mut D, &T),
) -> Speed {
    let load_before = load();
    let mut best: Option<(f64, f64, f64)> = None;
    for _ in 0..PASSES {
        let mut d = open();
        let mut ms = Vec::with_capacity(items.len());
        for item in items {
            let t = Instant::now();
            each(&mut d, item);
            ms.push(t.elapsed().as_secs_f64() * 1e3);
        }
        let mean = ms.iter().sum::<f64>() / ms.len() as f64;
        ms.sort_by(f64::total_cmp);
        let p95 = ms[(ms.len() * 95).div_ceil(100) - 1];
        if best.is_none_or(|b| mean < b.0) {
            best = Some((mean, p95, ms[ms.len() - 1]));
        }
    }
    let (mean, p95, largest) = best.expect("at least one pass");
    Speed {
        frames: items.len(),
        mean,
        p95,
        largest,
        load_before,
        load_after: load(),
    }
}
