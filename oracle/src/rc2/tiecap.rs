//! R&C2 tie colours as the game sends them (the R&C2 pack, rac-rs/src/rac2, recolours its ties from these): `capture(Some)`
//! starts it. The tie chain builder REFs per packet `entry[10]` RGBA8 colours from the colour pool at `u16 cull record
//! +0x14` qwords, records 0x20 bytes, one per tie instance, reset every frame (rac2 notes_tiecol.md). Each VIF1 chain
//! maps its pool blocks to instances by the records as they are then. The bases sit in a level-data block {record base,
//! record end = base + 0x20 count, ?, count, pool base} [C: Aranos 0x1b2534 = 0x18a4140, 0x18b3b40, .., 2000, 0x750000;
//! it moves per level like the other overlay data], found by that signature with `count` = the level's tie instances.
//! Hooked into `Mem::vif1_kick` (kick_start / block / kick_end); off (one atomic load per VIF1 kick) unless started.
use crate::mem::{Mem, RAM};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

pub struct TieCap {
    pub count: u32,
    /// The block's address once found.
    pub at: Option<u32>,
    /// VIF1 chains to wait before searching again after a failed search (the search reads 1 MB).
    pub wait: u32,
    /// Instance -> the colour words of its last draw (its pool blocks in chain order, padding included).
    pub got: HashMap<u32, Vec<u32>>,
    /// [PC] b106 FPS1 (RV7-F1): what the chains reuse (kept here between chains, lent to the chain by `kick_start`).
    reuse: Reuse,
}

impl TieCap {
    /// A capture of `count` tie instances, nothing found yet.
    pub fn new(count: u32) -> Self {
        Self { count, at: None, wait: 0, got: HashMap::new(), reuse: Reuse::default() }
    }
}

/// [PC] b106 FPS1 (RV7-F1): the chains' scratch, so a chain does not build a new map, a new Vec per drawn instance and a new
/// sorted range list each time. `key`: the records' (offset, size) words the cached `ranges` were built from; the ranges are a
/// function of those words alone (`ranges_of`), so equal words give the same ranges. `spare`: emptied colour Vecs.
#[derive(Default)]
struct Reuse {
    key: Vec<u32>,
    key_new: Vec<u32>,
    ranges: Vec<(u32, u32, u32)>,
    cur: HashMap<u32, Vec<u32>>,
    spare: Vec<Vec<u32>>,
}

/// Emptied colour Vecs kept at most (a few per tie instance of a level is far more than a field draws).
const SPARE_MAX: usize = 8192;

pub static TIE_CAP: std::sync::Mutex<Option<TieCap>> = std::sync::Mutex::new(None);
static TIE_ON: AtomicBool = AtomicBool::new(false);

/// Start (Some) or stop (None) the tie colour capture.
pub fn capture(c: Option<TieCap>) {
    TIE_ON.store(c.is_some(), Ordering::Relaxed);
    if let Ok(mut t) = TIE_CAP.lock() {
        *t = c;
    }
}

/// The colours the game sent since the last call, by instance.
pub fn take() -> HashMap<u32, Vec<u32>> {
    TIE_CAP.lock().ok().and_then(|mut g| g.as_mut().map(|g| std::mem::take(&mut g.got))).unwrap_or_default()
}

/// [PC] b106 FPS1 (RV7-F1): a map `take` gave, read: its Vecs (emptied) go back to the chains, the map itself becomes `got` again
/// when nothing arrived meanwhile. Only storage is kept; no colour word of it is read again.
pub fn give_back(mut m: HashMap<u32, Vec<u32>>) {
    let Ok(mut g) = TIE_CAP.lock() else { return };
    let Some(g) = g.as_mut() else { return };
    for (_, mut v) in m.drain() {
        if g.reuse.spare.len() >= SPARE_MAX {
            break;
        }
        v.clear();
        g.reuse.spare.push(v);
    }
    m.clear();
    if g.got.is_empty() {
        g.got = m;
    }
}

/// One VIF1 chain's tie colour blocks.
pub(crate) struct TieKick {
    rec: u32,
    pool: u32,
    count: u32,
    /// Whether `reuse.ranges` holds this chain's (pool offset in qwords, size in qwords, instance), sorted: set at the first
    /// pool block.
    ranged: bool,
    /// `reuse.cur`: instance -> colour words of this chain.
    reuse: Reuse,
}

/// A VIF1 chain starts (one that goes to the GS capture): the level's record and pool bases, when the capture is on.
pub(crate) fn kick_start(m: &Mem) -> Option<TieKick> {
    if !TIE_ON.load(Ordering::Relaxed) {
        return None;
    }
    let mut g = TIE_CAP.lock().ok();
    let t = g.as_mut().and_then(|g| g.as_mut())?;
    let ok = |a: u32| {
        let w = |o: u32| u32::from_le_bytes(m.ram[(a + o) as usize..(a + o) as usize + 4].try_into().unwrap());
        w(0xc) == t.count && w(0) != 0 && w(0) < RAM as u32 && w(4) == w(0).wrapping_add(t.count * 0x20)
    };
    if !t.at.is_some_and(ok) {
        if t.wait > 0 {
            t.wait -= 1;
            return None;
        }
        t.at = (0x10_0000..0x20_0000u32).step_by(4).find(|&a| ok(a));
        t.wait = if t.at.is_none() { 500 } else { 0 };
    }
    let a = t.at? as usize;
    let w = |o: usize| u32::from_le_bytes(m.ram[a + o..a + o + 4].try_into().unwrap()) & 0x01ff_ffff;
    Some(TieKick { rec: w(0), pool: w(0x10), count: t.count, ranged: false, reuse: std::mem::take(&mut t.reuse) })
}

/// A VIF1 block from the tie colour pool: append it to its instance (the record whose pool range holds it; a block at
/// the range start begins the instance anew).
pub(crate) fn block(m: &Mem, t: &mut TieKick, src: u32, q: u32) {
    if t.pool == 0 || src & 0x8000_0000 != 0 || src < t.pool || src >= t.pool + 0x80_0000 {
        return;
    }
    let o = (src - t.pool) / 16;
    let ram = &m.ram;
    let Reuse { key, key_new, ranges, cur, spare } = &mut t.reuse;
    if !t.ranged {
        t.ranged = true;
        // The records as they are now: (offset u16, size u16) at +0x14, one word per record.
        key_new.clear();
        for i in 0..t.count {
            let a = (t.rec + i * 0x20) as usize;
            if a + 0x18 > RAM {
                break;
            }
            key_new.push(u32::from_le_bytes([ram[a + 0x14], ram[a + 0x15], ram[a + 0x16], ram[a + 0x17]]));
        }
        if key_new != key {
            std::mem::swap(key, key_new);
            ranges_of(key, ranges);
        }
    }
    let k = ranges.partition_point(|r| r.0 <= o);
    let Some(&(off, size, inst)) = k.checked_sub(1).and_then(|k| ranges.get(k)) else { return };
    if o >= off + size {
        return;
    }
    // A reused Vec is empty, as a new one.
    let e = cur.entry(inst).or_insert_with(|| spare.pop().unwrap_or_default());
    if o == off {
        e.clear();
    }
    m.dma_words(src, q, e);
}

/// The chain ended: its instances' colours go to `TIE_CAP.got` (the same entries `got.extend(cur)` gave; a replaced Vec is emptied
/// for reuse), and the scratch goes back.
pub(crate) fn kick_end(t: TieKick) {
    let mut r = t.reuse;
    if let Ok(mut g) = TIE_CAP.lock() {
        if let Some(g) = g.as_mut() {
            for (k, v) in r.cur.drain() {
                if let Some(mut old) = g.got.insert(k, v) {
                    if r.spare.len() < SPARE_MAX {
                        old.clear();
                        r.spare.push(old);
                    }
                }
            }
            // Spares `give_back` added while this chain ran stay too.
            r.spare.append(&mut g.reuse.spare);
            r.spare.truncate(SPARE_MAX);
            g.reuse = r;
        }
    }
}

/// The sorted (pool offset, size, instance) ranges of the records' (offset | size << 16) words `key` (offset 0xffff or size 0:
/// no range), into `out`.
fn ranges_of(key: &[u32], out: &mut Vec<(u32, u32, u32)>) {
    out.clear();
    for (i, &w) in key.iter().enumerate() {
        let (off, size) = (w & 0xffff, w >> 16);
        if off != 0xffff && size != 0 {
            out.push((off, size, i as u32));
        }
    }
    out.sort_unstable();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RV7-F1: the ranges from the words are the ones the old per-record build made (u16 offset at +0x14, size at +0x16).
    #[test]
    fn ranges_of_the_words_match_the_record_reads() {
        let recs: [(u16, u16); 6] = [(40, 3), (0xffff, 2), (0, 5), (7, 0), (12, 1), (5, 2)];
        let mut bytes = Vec::new();
        for &(o, s) in &recs {
            bytes.extend_from_slice(&o.to_le_bytes());
            bytes.extend_from_slice(&s.to_le_bytes());
        }
        let key: Vec<u32> = bytes.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let mut got = vec![(9, 9, 9)];
        ranges_of(&key, &mut got);
        let mut want: Vec<(u32, u32, u32)> = recs.iter().enumerate().filter(|(_, r)| r.0 != 0xffff && r.1 != 0).map(|(i, r)| (r.0 as u32, r.1 as u32, i as u32)).collect();
        want.sort_unstable();
        assert_eq!(got, want);
        ranges_of(&[], &mut got);
        assert!(got.is_empty());
    }
}
