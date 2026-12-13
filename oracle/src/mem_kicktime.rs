//! [PC] (b130 V, find-out) `ORACLE_KICKTIME=1`: wall time of the phases of `Mem::vif1_kick` summed over the run and printed to
//! stderr every 3000 kicks (ns per kick, words per kick). Reads nothing of the game; off = one cached bool per kick.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::time::Instant;

const N: usize = 6;
static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
static NS: [AtomicU64; N] = [const { AtomicU64::new(0) }; N];
static KICKS: AtomicU64 = AtomicU64::new(0);
static WORDS: AtomicU64 = AtomicU64::new(0);
static SEGS: AtomicU64 = AtomicU64::new(0);

/// Lap timer of one kick; `None` when the find-out is off.
pub struct Lap(Option<Instant>);

pub fn start() -> Lap {
    if *ON.get_or_init(|| std::env::var_os("ORACLE_KICKTIME").is_some_and(|v| v != "0")) {
        Lap(Some(Instant::now()))
    } else {
        Lap(None)
    }
}

impl Lap {
    /// Adds the time since the last lap to phase `i` (0 setup, 1 walk, 2 fill, 3 send, 4 end).
    #[inline]
    pub fn lap(&mut self, i: usize) {
        if let Some(t) = self.0.as_mut() {
            let now = Instant::now();
            NS[i].fetch_add((now - *t).as_nanos() as u64, Relaxed);
            *t = now;
        }
    }

    pub fn done(&mut self, words: usize, segs: usize) {
        if self.0.is_none() {
            return;
        }
        self.lap(4);
        WORDS.fetch_add(words as u64, Relaxed);
        SEGS.fetch_add(segs as u64, Relaxed);
        let k = KICKS.fetch_add(1, Relaxed) + 1;
        if k % 3000 == 0 {
            let per = |a: &AtomicU64| a.load(Relaxed) / k;
            eprintln!(
                "KICKTIME kicks {k} ns/kick setup {} walk {} fill {} send {} end {} | words/kick {} segs/kick {}",
                per(&NS[0]),
                per(&NS[1]),
                per(&NS[2]),
                per(&NS[3]),
                per(&NS[4]),
                per(&WORDS),
                per(&SEGS)
            );
        }
    }
}
