//! [b105 AMR1] R&C1's `omni.spawn_like` (engine `omni::spawn`, ABI 1.8): a copy of a live placed enemy, made by the game's own
//! CreateMoby (binding function `create_moby`, Veldin 0x24e448) and filled from the original.
//!
//! Retail facts [C] (decomp `create_moby` Veldin 0x24e448; Veldin loader overlay C 52626..52651, twin Novalis 46262..46330; notes
//! omni_mobys.md, collision_and_gameplay.md):
//! - the moby array is contiguous, 0x100 bytes a record: the hero first, the placed mobys, then the dynamic pool [pool start, pool end).
//!   Pool cells (window reference 0x15FFD8): +0 first (hero), +4 pool start, +8 pool end, +0x10 pool pvar base.
//! - CreateMoby walks the pool from its start and takes the first slot whose state is 0xfe / 0xff (0xff = the tail: it then writes 0xff
//!   into the next slot) and whose u64 stamp +0x38 <= the frame counter (reference 0x15F5CC); its pvar is pool pvar base + slot * 0x80,
//!   zeroed for 0x80 bytes. So a pool moby has 0x80 pvar bytes; a placed enemy's pvar can be bigger.
//! - [b107 C5] the pvar LAYOUT gives the size of a placed moby's pvar: the loader walks the placed records from the first moby to the pool
//!   start in array order; a record with a pvar index >= 0 gets +0x78 = cursor and its table size is copied there, cursor += size (no
//!   alignment between mobys); index < 0 -> +0x78 = 0. So size = the next placed record's nonzero +0x78 minus its own (`layout_sizes`;
//!   Novalis 1_0016: 764 of 764 equal to the table). The last one has no successor (the group data follows, aligned). A level
//!   whose +0x78 sequence is not strictly rising gets no sizes at all. (Until b106 the sizes came from the gameplay header's +0x54 table,
//!   pointer at reference 0x173E04; that pointer names the load buffer, reused after the load: in play the table was never found.)
//! - [b108 C1] One size per class: retail code has no per-class pvar size (the loader copies the per-placement table size, CreateMoby a fixed
//!   0x80), but in the data every class has one layout size [C: 49 save states of all 19 PAL levels, 0 classes with two sizes; largest
//!   0xf20]. So a size counts only when its class AGREES (`Layout`): a class with two layout sizes (a +0x78 rewritten inside the
//!   layout could make one too small: the copy's code would write into other mobys' pvars) is refused, and a size ended by such a class's
//!   +0x78 is not trusted. The last placed pvar takes its class's size from the class's other records; a class seen only there stays
//!   unknown (no copy of it), and the "named by" check reads it for TAIL_SCAN bytes [C: 0 live enemies named in 64 KiB after it, 49 states].
//!
//! The copy: a run of k = ceil(size / 0x80) slots (free, or past the tail), the lowest one. The free slots below the run are fenced for the
//! call (stamp u64::MAX, restored after), so CreateMoby takes the run's first slot; the other k - 1 slots are held (state 0xfe, stamp
//! `held_stamp(copy slot)` = 0xffffffff_<slot>: never due, so CreateMoby never takes them, and it names its copy) so the pvar has k * 0x80
//! bytes. The record is the original's except the words the slot owns;
//! mission slot +0xb0 = `copy_slot` (0xff, or the original's slot: rule A below), persistence slot +0xb1 = 0xfe, uid +0xb2 = -1 (the copy's
//! death never marks the original's placement killed and drops no bolts), group +0x21 = 0xff. Words that point into the original's record
//! / pvar are moved to the copy's. `tick` frees the held slots once the copy is gone (dead, slot reused, level changed), only slots whose
//! stamp names that copy [b106: a quick load can bring back slots another copy held at the save, and a stale entry must not free them]; a
//! death rebuild / level load resets the pool by itself.
//! [b106 AMF2b] +0xb0 is the placement's MISSION SLOT s (nearly every placed enemy has one), +0xb1 the persistence slot (0xfe = no saved
//! state, no reward). Class code reads its mission byte as `0x14c050[level * 16 + (u8)+0xb0]` (the copy: byte 0xff of the level's row,
//! outside it) and skips the row when +0xb0 == 0xff (= behaves as "not 0xff"); Umbris also reads the level-entry snapshot of the row
//! `0x15fc08[(u8)+0xb0]` (PAL). So a copy behaves as the original only while row[s] == row[0xff] != 0xff (and on Umbris the same for the
//! snapshot). Facts: decomp note `rc1_moby_mission_slot.md` (b106 batch notes).
//! [b107 C5] Rule A (PAL): when the original's row byte row[s] is 0xff (mission done), the copy KEEPS +0xb0 = s, so every read by +0xb0
//! (row, snapshots, per-slot tables) is the original's by construction; the only row store (mission-done function, twins in all 19 PAL
//! overlays: `if (s != 0xff) row[s] = 0xff`) is then a no-op, the hero death counters by slot are what the original would add. USA (overlays
//! not decompiled) keeps 0xff and the comparison. Note `rc1_moby_mission_slot.md` section "Copies keep a done slot (b107 C5)".
//! Refused (nothing written): not a live placed enemy (class type 5, flags 0x1000 | 0x20, health in (0, 20]: more = a boss), a slot enemy
//! whose mission byte differs from the copy's (above; not under rule A; USA Umbris: snapshot address unknown, slot enemies refused), a
//! spawner / helper class, a pvar of unknown size (the last placed one when its class has no other record; every one on a level whose
//! layout is not rising), a class whose layout sizes disagree, a pvar over 8 slots,
//! a pvar that names another live moby (parts, wave members) or a pvar of another moby that names the original (a group / door that
//! counts it), no room (fewer than 50 free slots after the copy: retail's own low-pool line).
//! [b107 C2] Rilgar PAL: an enemy whose update function (+0x74) is 0x2fe680 / 0x3018d8 / 0x303cb0 is proven never to read its mission
//! byte (note `rc1_moby_mission_slot.md`, section Rilgar): its pairs are NotRead (`mission_unread`). Other Rilgar functions and USA: as above.
//! Known limit: the comparison holds at the spawn; a mission byte that changes later (mission done while a copy with slot 0xff lives; on
//! Rilgar row[0xff] lies in the uid kill bitmap) can make the copy act as the original no longer would. A copy under rule A cannot drift:
//! row bytes only move to 0xff [I, the one store].
//! Known limits: copies drop no bolts (uid -1); a quick load (F9) made while copies live restores held slots the table no longer knows
//! (they stay held until a death or level load); copies are not on the level's authored group lists.

#[allow(unused_imports)]
use crate::retail::disc::va;
use ee_oracle::cpu::Cpu;
use rac_engine::omni::host::HostState;
use std::collections::{BTreeMap, HashMap};
use std::sync::Mutex;

const REF_POOL: u32 = 0x15ffd8;
const REF_FRAME: u32 = 0x15f5cc;
const WINDOW: u32 = 0x4000_0000;
/// Binding function numbers (rac1_funcs.txt).
const FN_CREATE: u32 = 0x24e448;
const FN_DELETE: u32 = 0x24e778;
const SLOT: u32 = 0x100;
const PVAR_SLOT: u32 = 0x80;
const K_MAX: u32 = 8;
/// [b106 AMF2b] Retail's low-pool line [C, Novalis destroy helper FUN_0026bde8 OV:63814..63826: free count < 0x32 adds reward flag 2;
/// debris FUN_002eb248 OV:145698..145702: < 0x33 = fewest pieces]: a copy never takes the pool below it.
const MIN_FREE_AFTER: usize = 50;
/// [b106 AMF2b] Mission rows: 16 bytes per level (executable data, same address on both discs).
const MISSION_ROWS: u32 = 0x14c050;
/// [b106 AMF2b] Umbris (level 7) PAL: the level-entry snapshot of the mission row (overlay data; USA address unknown).
const UMBRIS: i32 = 7;
const UMBRIS_SNAPSHOT_PAL: u32 = 0x15fc08;
const LEVEL_MAX: i32 = 18;
/// [b107 C2] Rilgar (level 5) PAL: update functions (moby +0x74) of the enemy classes 572/865/866, 623 and 625 whose whole call closure
/// never reads a mission byte (only the destroy helper 0x2812d0, which returns at +0xb1 == 0xfe first). Proof: decomp note
/// `rc1_moby_mission_slot.md` section "Rilgar (level 5, PAL)". Every other update function and USA keep the row rules.
const RILGAR: i32 = 5;
const RILGAR_ROWLESS_PAL: [u32; 3] = [0x2fe680, 0x3018d8, 0x303cb0];
const HP_MAX: f32 = 20.0;
/// Spawner classes 455 / 815 and the revive helper 545.
const DENY: [u16; 3] = [455, 815, 545];
const SIZE_MAX: u32 = 0x10000;
/// [b108 C1] Bytes the "named by another moby" check reads of a placed pvar without a size (above any size the layout gives).
const TAIL_SCAN: u32 = SIZE_MAX;
/// The fence stamp (restored after the call).
const STAMP_HELD: u64 = u64::MAX;
/// The stamp of a slot held for the copy in slot `owner`: above any frame count (never due) and names its owner, so `tick` frees only its
/// own copy's slots [b106, review RV105 S1 M1 / m1 / m2].
pub(crate) fn held_stamp(owner: u32) -> u64 {
	0xffff_ffff_0000_0000 | owner as u64
}
/// Byte ranges of the record the slot owns (kept from CreateMoby): update link, free stamp, pvar pointer, grid-cell rect + hit slot, index.
const KEEP: [(usize, usize); 5] = [(0x28, 0x2c), (0x38, 0x40), (0x78, 0x7c), (0xa0, 0xa5), (0xa8, 0xb0)];
const LOG_FIRST: u32 = 8;

/// One pool slot for the run search.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
	/// Deleted (0xfe / 0xfd... read as >= 0xfe) and its stamp is due: CreateMoby could take it.
	Free,
	Busy,
	/// At or past the tail (the first 0xff slot).
	Beyond,
}

/// The lowest run of `k` usable slots: Some((first index, the run reaches the tail)). A run that reaches the tail needs one more slot
/// after it for the new tail mark.
pub fn find_run(slots: &[Slot], k: usize) -> Option<(usize, bool)> {
	let n = slots.len();
	if k == 0 {
		return None;
	}
	let mut i = 0;
	while i + k <= n {
		match slots[i..i + k].iter().position(|s| *s == Slot::Busy) {
			Some(b) => i += b + 1,
			None => {
				let tail = slots[i..i + k].contains(&Slot::Beyond);
				if !tail || i + k < n {
					return Some((i, tail));
				}
				return None;
			}
		}
	}
	None
}

/// Usable slots left after a run of `k`.
pub fn free_after(slots: &[Slot], k: usize) -> usize {
	slots.iter().filter(|s| **s != Slot::Busy).count().saturating_sub(k)
}

/// Moves a word that points into the original's pvar / record to the copy's.
pub fn rebase(w: u32, src_pvar: u32, size: u32, copy_pvar: u32, src: u32, copy: u32) -> u32 {
	if w >= src_pvar && w - src_pvar < size {
		copy_pvar + (w - src_pvar)
	} else if w >= src && w - src < SLOT {
		copy + (w - src)
	} else {
		w
	}
}

/// What the admit rules read of the original.
#[derive(Clone, Copy, Debug)]
pub struct SrcInfo {
	pub state: u8,
	pub kind: i16,
	pub flags: u16,
	pub health: Option<f32>,
	/// Mission slot +0xb0.
	pub mission: u8,
	/// The mission row byte (rule 1) and Umbris' snapshot byte (rule 3): the original's and the copy's.
	pub row: Pair,
	pub snapshot: Pair,
	pub class: u16,
	/// [b107 C5] The USA disc (rule A is PAL only); also set on the JAPAN disc (`plan`).
	pub usa: bool,
}

/// [b106 AMF2b] A mission byte the original reads (at its slot) next to the one its copy reads (at 0xff).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pair {
	/// Nobody reads a byte by this slot (slot 0xff, or not this level's code).
	NotRead,
	/// (original, copy).
	Bytes(u8, u8),
	/// Read, but the address is not known here: refused.
	Unknown,
}

/// The pairs for an enemy of mission slot `s` on `level`. Pure over RAM.
pub fn mission_pairs(ram: &[u8], level: i32, usa: bool, s: u8) -> (Pair, Pair) {
	if s == 0xff {
		return (Pair::NotRead, Pair::NotRead);
	}
	let bytes = |base: u32| match (r8(ram, base + s as u32), r8(ram, base + 0xff)) {
		(Some(a), Some(b)) => Pair::Bytes(a, b),
		_ => Pair::Unknown,
	};
	let row = if (0..=LEVEL_MAX).contains(&level) { bytes(va(MISSION_ROWS) + level as u32 * 16) } else { Pair::Unknown };
	let snapshot = match (level == UMBRIS, usa) {
		(false, _) => Pair::NotRead,
		(true, false) => bytes(UMBRIS_SNAPSHOT_PAL),
		(true, true) => Pair::Unknown,
	};
	(row, snapshot)
}

/// [b107 C2] True when an enemy of `update_fn` on `level` never reads its mission byte (proven: Rilgar PAL, see RILGAR_ROWLESS_PAL).
pub fn mission_unread(level: i32, usa: bool, update_fn: u32) -> bool {
	level == RILGAR && !usa && RILGAR_ROWLESS_PAL.contains(&update_fn)
}

/// Some(reason) when the copy would read another mission state than the original: the bytes differ, or the original's is 0xff (code that
/// skips the row for slot 0xff then takes the "not 0xff" way for the copy).
fn pair_refusal(what: &str, p: Pair) -> Option<String> {
	match p {
		Pair::NotRead => None,
		Pair::Unknown => Some(format!("{what} unknown")),
		Pair::Bytes(a, b) if a != b || a == 0xff => Some(format!("{what} differs (enemy 0x{a:02x}, copy 0x{b:02x})")),
		Pair::Bytes(..) => None,
	}
}

/// [b107 C5] Rule A: the copy's mission slot +0xb0. The original's slot when its row byte is 0xff (mission done) on PAL: then the copy reads
/// every byte by its slot exactly as the original does, and the only row store by slot (`row[s] = 0xff`) changes nothing. Else 0xff.
pub fn copy_slot(s: &SrcInfo) -> u8 {
	match s.row {
		Pair::Bytes(0xff, _) if !s.usa && s.mission != 0xff => s.mission,
		_ => 0xff,
	}
}

/// The refusal reason of the record rules, or None.
pub fn refuse_reason(s: &SrcInfo) -> Option<String> {
	if s.state >= 0x80 {
		return Some("not a live moby".into());
	}
	if s.kind != 5 {
		return Some(format!("class {} is not an enemy", s.class));
	}
	if s.flags & 0x1000 == 0 || s.flags & 0x20 == 0 {
		return Some(format!("class {} is not an active enemy", s.class));
	}
	if DENY.contains(&s.class) {
		return Some(format!("class {} is a spawner / helper", s.class));
	}
	match s.health {
		Some(h) if h > 0.0 && h <= HP_MAX => {}
		Some(h) if h > HP_MAX => return Some(format!("health {h:.1}: boss")),
		_ => return Some("no health".into()),
	}
	if s.mission != 0xff && copy_slot(s) == 0xff {
		if let Some(why) = pair_refusal("mission state", s.row).or_else(|| pair_refusal("Umbris mission snapshot", s.snapshot)) {
			return Some(why);
		}
	}
	None
}

/// pvar slots for `size` bytes.
pub fn slots_for(size: u32) -> u32 {
	size.div_ceil(PVAR_SLOT).max(1)
}

fn r8(ram: &[u8], a: u32) -> Option<u8> {
	ram.get(a as usize).copied()
}
fn r16(ram: &[u8], a: u32) -> Option<u16> {
	let a = a as usize;
	ram.get(a..a + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
}
fn r32(ram: &[u8], a: u32) -> Option<u32> {
	let a = a as usize;
	ram.get(a..a + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}
fn r64(ram: &[u8], a: u32) -> Option<u64> {
	let a = a as usize;
	ram.get(a..a + 8).map(|b| u64::from_le_bytes(b.try_into().unwrap_or([0; 8])))
}
fn w(ram: &mut [u8], a: u32, b: &[u8]) {
	let a = a as usize;
	if let Some(d) = ram.get_mut(a..a + b.len()) {
		d.copy_from_slice(b);
	}
}

fn level_word(ram: &[u8]) -> i32 {
	r32(ram, rac_engine::omni::game::get().level_word).map_or(-1, |v| v as i32)
}

fn usa() -> bool {
	(rac_engine::omni::game::get().usa)()
}

/// The real address of window reference `r` (`len` bytes) in the level running now.
fn real(ram: &[u8], r: u32, len: u32) -> Option<u32> {
	rac_engine::omni::window::translate_ram(usa(), level_word(ram), ram, WINDOW + r, len)
}

#[derive(Clone, Copy, Debug)]
struct Pool {
	first: u32,
	start: u32,
	end: u32,
	pvar_base: u32,
	frame: u64,
}

fn pool(ram: &[u8]) -> Option<Pool> {
	let cells = real(ram, REF_POOL, 0x14)?;
	let frame = r32(ram, real(ram, REF_FRAME, 4)?)? as u64;
	let p = Pool { first: r32(ram, cells)?, start: r32(ram, cells + 4)?, end: r32(ram, cells + 8)?, pvar_base: r32(ram, cells + 0x10)?, frame };
	let ok = p.first != 0
		&& p.first <= p.start
		&& p.start < p.end
		&& (p.start - p.first) % SLOT == 0
		&& (p.end - p.start) % SLOT == 0
		&& (p.end as usize) <= ram.len()
		&& p.pvar_base != 0;
	ok.then_some(p)
}

/// The pool slots as the run search sees them.
fn slots(ram: &[u8], p: &Pool) -> Vec<Slot> {
	let n = ((p.end - p.start) / SLOT) as usize;
	let mut out = Vec::with_capacity(n);
	let mut beyond = false;
	for i in 0..n as u32 {
		let a = p.start + i * SLOT;
		let st = r8(ram, a + 0x20).unwrap_or(0);
		if st == 0xff {
			beyond = true;
		}
		out.push(if beyond {
			Slot::Beyond
		} else if st >= 0xfe && r64(ram, a + 0x38).unwrap_or(u64::MAX) <= p.frame {
			Slot::Free
		} else {
			Slot::Busy
		});
	}
	out
}

/// The live mobys of the array below the tail (state < 0x80), as addresses.
fn live_mobys(ram: &[u8], p: &Pool) -> Vec<u32> {
	let mut out = Vec::new();
	let mut a = p.first;
	while a < p.end {
		match r8(ram, a + 0x20) {
			Some(0xff) | None if a >= p.start => break,
			Some(s) if s < 0x80 => out.push(a),
			_ => {}
		}
		a += SLOT;
	}
	out
}

/// [b108 C1] The placed pvar sizes of a level (`layout_sizes`).
#[derive(Debug, Default)]
pub struct Layout {
	/// pvar address -> size: every placed pvar (the last one too) whose class has one trusted layout size.
	pub sizes: HashMap<u32, u32>,
	/// Classes whose layout sizes disagree, with the sizes seen (rising): every copy of them is refused.
	pub split: Vec<(u16, Vec<u32>)>,
}

/// [b107 C5, b108 C1] The loader's layout: `placed` = (+0x78, class +0xa6) of every placed record in array order (dead ones too, +0x78 0 =
/// no pvar). A record's layout size is the next nonzero +0x78 minus its own. A class whose layout sizes differ is `split` (retail data: one
/// size per class, so a second size means a +0x78 was rewritten); a layout size is trusted only when the record whose +0x78 ends it is not
/// of a split class; a class's size is its one trusted layout size (over SIZE_MAX: none) and every record of the class gets it, the last
/// placed one too (it has no successor). Err(reason) when the nonzero sequence is not strictly rising (no sizes for the level). Pure.
pub fn layout_sizes(placed: &[(u32, u16)]) -> Result<Layout, String> {
	let nz: Vec<(u32, u16)> = placed.iter().copied().filter(|p| p.0 != 0).collect();
	if let Some(p) = nz.windows(2).find(|p| p[0].0 >= p[1].0) {
		return Err(format!("placed pvars not rising (0x{:x} then 0x{:x})", p[0].0, p[1].0));
	}
	// (class, layout size, class of the record whose +0x78 ends it)
	let raw: Vec<(u16, u32, u16)> = nz.windows(2).map(|p| (p[0].1, p[1].0 - p[0].0, p[1].1)).collect();
	let mut seen: BTreeMap<u16, Vec<u32>> = BTreeMap::new();
	for &(c, d, _) in &raw {
		let v = seen.entry(c).or_default();
		if !v.contains(&d) {
			v.push(d);
		}
	}
	let split: Vec<(u16, Vec<u32>)> = seen
		.into_iter()
		.filter(|(_, v)| v.len() > 1)
		.map(|(c, mut v)| {
			v.sort_unstable();
			(c, v)
		})
		.collect();
	let is_split = |c: u16| split.iter().any(|s| s.0 == c);
	let mut class_size: HashMap<u16, u32> = HashMap::new();
	for &(c, d, next) in &raw {
		if !is_split(c) && !is_split(next) && d <= SIZE_MAX {
			class_size.insert(c, d);
		}
	}
	let sizes = nz.iter().filter_map(|&(q, c)| class_size.get(&c).map(|&s| (q, s))).collect();
	Ok(Layout { sizes, split })
}

/// [b108 C1] The size a copy of the placed pvar `pvar` of class `class` takes, or why it is refused.
pub fn pvar_size(l: &Layout, pvar: u32, class: u16) -> Result<u32, String> {
	if let Some((_, v)) = l.split.iter().find(|s| s.0 == class) {
		return Err(format!("class {class}: placed pvar sizes disagree ({})", hex_list(v)));
	}
	l.sizes.get(&pvar).copied().ok_or_else(|| "pvar size unknown".into())
}

fn hex_list(v: &[u32]) -> String {
	v.iter().map(|x| format!("0x{x:x}")).collect::<Vec<_>>().join(", ")
}

/// [b108 C1] The first live moby of `live` other than `src` whose pvar holds the word `src` (a group / door / manager that counts it). A
/// placed pvar (below `pool_start`) is read for its layout size, one without a size (the last placed one of a class seen once, a split
/// class) for TAIL_SCAN bytes up to the end of RAM (an over-read only refuses more); a pool pvar for `held(m)` bytes. Pure.
pub fn named_by(ram: &[u8], src: u32, live: &[u32], pool_start: u32, sizes: &HashMap<u32, u32>, held: impl Fn(u32) -> u32) -> Option<u32> {
	live.iter().copied().filter(|&m| m != src).find(|&m| {
		let Some(q) = r32(ram, m + 0x78).filter(|&q| q != 0) else { return false };
		let n = if m < pool_start { sizes.get(&q).copied().unwrap_or(TAIL_SCAN) } else { held(m) };
		let n = n.min(ram.len().saturating_sub(q as usize).min(u32::MAX as usize) as u32);
		(0..n & !3).step_by(4).any(|o| r32(ram, q + o) == Some(src))
	})
}

/// The level whose "not rising" reason was logged last (one line per level).
static ORDER_LOGGED: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(i32::MIN);
/// [b108 C1] The level and the split classes logged on it (one line per level and class).
static SPLIT_LOGGED: Mutex<(i32, Vec<u16>)> = Mutex::new((i32::MIN, Vec::new()));

/// `layout_sizes` over the placed records [first, pool start) of `p`; logs a refusal of the layout once per level and a split class once
/// per level and class.
fn placed_sizes(ram: &[u8], p: &Pool, level: i32) -> Layout {
	let placed: Vec<(u32, u16)> =
		(p.first..p.start).step_by(SLOT as usize).map(|m| (r32(ram, m + 0x78).unwrap_or(0), r16(ram, m + 0xa6).unwrap_or(0))).collect();
	match layout_sizes(&placed) {
		Ok(l) => {
			let mut g = SPLIT_LOGGED.lock().unwrap_or_else(|e| e.into_inner());
			if g.0 != level {
				*g = (level, Vec::new());
			}
			for (c, v) in &l.split {
				if !g.1.contains(c) {
					g.1.push(*c);
					rac_engine::omni::spawn::note(&format!(
						"omni spawn: level {level}: class {c}: placed pvar sizes disagree ({}): copies of this class refused",
						hex_list(v)
					));
				}
			}
			l
		}
		Err(why) => {
			if ORDER_LOGGED.swap(level, std::sync::atomic::Ordering::Relaxed) != level {
				rac_engine::omni::spawn::note(&format!("omni spawn: level {level}: {why}: no pvar sizes, every copy refused"));
			}
			Layout::default()
		}
	}
}

/// One copy the host made.
#[derive(Clone, Copy, Debug)]
struct Copy {
	slot: u32,
	class: u16,
	k: u32,
	level: i32,
	start: u32,
}

static COPIES: Mutex<Vec<Copy>> = Mutex::new(Vec::new());
static MADE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn info(ram: &[u8], m: u32, level: i32, usa: bool) -> Option<SrcInfo> {
	let pvar = r32(ram, m + 0x78)?;
	let comp = if pvar != 0 { r32(ram, pvar)? } else { 0 };
	let health = (comp != 0).then(|| r32(ram, comp).map(f32::from_bits)).flatten();
	let cls_rec = r32(ram, m + 0x24)?;
	let mission = r8(ram, m + 0xb0)?;
	let (row, snapshot) = if mission_unread(level, usa, r32(ram, m + 0x74)?) {
		(Pair::NotRead, Pair::NotRead)
	} else {
		mission_pairs(ram, level, usa, mission)
	};
	Some(SrcInfo {
		state: r8(ram, m + 0x20)?,
		kind: r16(ram, cls_rec + 0x46).map_or(-1, |v| v as i16),
		flags: r16(ram, m + 0x34)?,
		health,
		mission,
		row,
		snapshot,
		class: r16(ram, m + 0xa6)?,
		usa,
	})
}

/// Everything decided before anything is written.
struct Plan {
	pool: Pool,
	/// First slot index of the run, and whether the run reaches the tail.
	run: usize,
	tail: bool,
	k: u32,
	/// pvar bytes of the original.
	size: u32,
	/// The copy's mission slot +0xb0 (`copy_slot`).
	mission: u8,
}

// Skid's mission decrements exact-zero counters. The owner here is a placement index,
// so the pointer scan in plan() cannot detect it. Only copy explicitly unowned wildlife.
fn aridia_quest_member(ram: &[u8], level: i32, class: u16, pvar: u32, size: u32) -> bool {
	let off = match (level, class) {
		(2, 580) => 0x288,
		(2, 668) => 0xe0,
		_ => return false,
	};
	size < off + 4 || pvar.checked_add(off).and_then(|a| r32(ram, a)) != Some(u32::MAX)
}

#[test]
fn mastery149_aridia_owner_index() {
	let mut ram = [0u8; 0x300];
	for (class, off) in [(580, 0x288usize), (668, 0xe0)] {
		ram[off..off + 4].copy_from_slice(&665u32.to_le_bytes());
		assert!(aridia_quest_member(&ram, 2, class, 0, 0x300));
		assert!(!aridia_quest_member(&ram, 3, class, 0, 0x300));
		ram[off..off + 4].fill(0xff);
		assert!(!aridia_quest_member(&ram, 2, class, 0, 0x300));
		assert!(aridia_quest_member(&ram, 2, class, 0, off as u32));
	}
	assert!(!aridia_quest_member(&ram, 2, 123, 0, 0));
}

fn plan(ram: &[u8], src: u32) -> Result<Plan, String> {
	let p = pool(ram).ok_or("the moby pool is not readable")?;
	if src <= p.first || src >= p.start || (src - p.first) % SLOT != 0 {
		return Err("not a placed moby".into());
	}
	let level = level_word(ram);
	// JAPAN takes the USA (not proven) side of the PAL-only rules: Umbris snapshot unknown, no Rilgar rowless list, no rule A.
	let s = info(ram, src, level, usa() || crate::retail::disc::jp()).ok_or("not readable")?;
	if let Some(why) = refuse_reason(&s) {
		return Err(why);
	}
	let pvar = r32(ram, src + 0x78).unwrap_or(0);
	if pvar == 0 {
		return Err("no pvar".into());
	}
	let live = live_mobys(ram, &p);
	let layout = placed_sizes(ram, &p, level);
	let size = pvar_size(&layout, pvar, s.class)?;
	if aridia_quest_member(ram, level, s.class, pvar, size) {
		return Err("Aridia sandshark mission member".into());
	}
	let k = slots_for(size);
	if k > K_MAX {
		return Err(format!("pvar 0x{size:x} bytes is over {K_MAX} slots"));
	}
	let hero = p.first;
	let live_set: std::collections::HashSet<u32> = live.iter().copied().collect();
	for o in (0..size & !3).step_by(4) {
		let v = r32(ram, pvar + o).unwrap_or(0);
		if v != src && v != hero && live_set.contains(&v) {
			return Err(format!("linked to another moby (0x{v:x})"));
		}
	}
	if let Some(m) = named_by(ram, src, &live, p.start, &layout.sizes, held_pvar_bytes) {
		return Err(format!("named by another moby (0x{m:x})"));
	}
	let sl = slots(ram, &p);
	let (i, tail) = find_run(&sl, k as usize).ok_or("no room in the moby pool")?;
	if free_after(&sl, k as usize) < MIN_FREE_AFTER {
		return Err("no room in the moby pool".into());
	}
	Ok(Plan { pool: p, run: i, tail, k, size, mission: copy_slot(&s) })
}

/// pvar bytes of a pool moby: a copy's k slots, else one slot.
fn held_pvar_bytes(m: u32) -> u32 {
	let t = COPIES.lock().unwrap_or_else(|e| e.into_inner());
	t.iter().find(|c| c.slot == m).map_or(PVAR_SLOT, |c| c.k * PVAR_SLOT)
}

fn call(c: &mut Cpu, number: u32, a0: u32) -> Result<u32, String> {
	let lw = level_word(&c.mem.ram);
	let (entry, _) = rac_engine::omni::funcs::resolve(c, number, true, lw)?;
	rac_engine::omni::native_host::run_at(c, entry, |c| c.s(4, a0 as u64), |c| c.g(2) as u32).map_err(|e| format!("game call {e}"))
}

/// `SpawnPack::spawn_like`.
pub fn spawn_like(c: &mut Cpu, _st: &HostState, src: u32, pos: Option<[f32; 3]>) -> Result<u32, String> {
	let Plan { pool: p, run: i, tail, k, size, mission } = plan(&c.mem.ram, src)?;
	let class = r16(&c.mem.ram, src + 0xa6).unwrap_or(0);
	let slot = p.start + i as u32 * SLOT;
	// Fence: the free slots below the run are not due for this call.
	let fenced: Vec<(u32, u64)> = (0..i as u32)
		.map(|j| p.start + j * SLOT)
		.filter(|&a| r8(&c.mem.ram, a + 0x20).is_some_and(|s| s >= 0xfe))
		.filter_map(|a| r64(&c.mem.ram, a + 0x38).map(|v| (a, v)))
		.collect();
	for &(a, _) in &fenced {
		w(&mut c.mem.ram, a + 0x38, &STAMP_HELD.to_le_bytes());
	}
	let made = call(c, FN_CREATE, class as u32);
	for &(a, v) in &fenced {
		w(&mut c.mem.ram, a + 0x38, &v.to_le_bytes());
	}
	let made = made?;
	if made == 0 {
		return Err("the game's moby pool is full".into());
	}
	if made != slot {
		let _ = call(c, FN_DELETE, made);
		return Err(format!("pool moved (got 0x{made:x}, wanted 0x{slot:x})"));
	}
	let ram = &mut c.mem.ram;
	let copy_pvar = r32(ram, slot + 0x78).unwrap_or(0);
	let src_pvar = r32(ram, src + 0x78).unwrap_or(0);
	// Hold the rest of the run.
	for j in 1..k {
		let a = slot + j * SLOT;
		w(ram, a + 0x20, &[0xfe]);
		w(ram, a + 0x38, &held_stamp(slot).to_le_bytes());
	}
	if tail {
		w(ram, slot + k * SLOT + 0x20, &[0xff]);
	}
	// The record.
	let mut rec = [0u8; SLOT as usize];
	rec.copy_from_slice(&ram[src as usize..(src + SLOT) as usize]);
	for o in (0..SLOT as usize).step_by(4) {
		let v = u32::from_le_bytes(rec[o..o + 4].try_into().unwrap_or([0; 4]));
		rec[o..o + 4].copy_from_slice(&rebase(v, src_pvar, size, copy_pvar, src, slot).to_le_bytes());
	}
	for (o, b) in rec.iter().enumerate() {
		if !KEEP.iter().any(|&(lo, hi)| (lo..hi).contains(&o)) {
			ram[slot as usize + o] = *b;
		}
	}
	mark_copy(ram, slot, mission);
	if let Some(pos) = pos {
		for (n, v) in pos.iter().enumerate() {
			w(ram, slot + 0x10 + n as u32 * 4, &v.to_le_bytes());
		}
	}
	// The pvar.
	let mut pv = vec![0u8; (k * PVAR_SLOT) as usize];
	pv[..size as usize].copy_from_slice(&ram[src_pvar as usize..(src_pvar + size) as usize]);
	for o in (0..(size & !3) as usize).step_by(4) {
		let v = u32::from_le_bytes(pv[o..o + 4].try_into().unwrap_or([0; 4]));
		pv[o..o + 4].copy_from_slice(&rebase(v, src_pvar, size, copy_pvar, src, slot).to_le_bytes());
	}
	w(ram, copy_pvar, &pv);
	let level = level_word(ram);
	COPIES.lock().unwrap_or_else(|e| e.into_inner()).push(Copy { slot, class, k, level, start: p.start });
	let n = MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
	if n <= LOG_FIRST {
		rac_engine::omni::spawn::note(&format!("omni spawn: copy {n} of 0x{src:x} class {class} -> 0x{slot:x} (pvar 0x{size:x} bytes, {k} slot(s){})", if tail { ", at the tail" } else { "" }));
	}
	Ok(slot)
}

/// The words of the copy's record that are not the original's: mission slot `mission` (`copy_slot`: 0xff or the original's done slot),
/// persistence slot 0xfe [b106 AMF2b: the destroy helper returns at once, the bolt pickup never reads a non-owner's], uid -1, group 0xff.
fn mark_copy(ram: &mut [u8], slot: u32, mission: u8) {
	w(ram, slot + 0xb0, &[mission, 0xfe]);
	w(ram, slot + 0xb2, &0xffffu16.to_le_bytes());
	w(ram, slot + 0x21, &[0xff]);
}

/// The copy still lives in its slot.
fn still_there(ram: &[u8], e: &Copy) -> bool {
	r8(ram, e.slot + 0x20).is_some_and(|s| s < 0x80) && r16(ram, e.slot + 0xa6) == Some(e.class) && r16(ram, e.slot + 0xb2) == Some(0xffff)
}

/// `SpawnPack::tick`: frees the held slots of gone copies. Reads and writes nothing while no copy exists.
pub fn tick(c: &mut Cpu) {
	let mut t = COPIES.lock().unwrap_or_else(|e| e.into_inner());
	if t.is_empty() {
		return;
	}
	let ram = &mut c.mem.ram;
	let level = level_word(ram);
	let start = pool(ram).map(|p| p.start);
	t.retain(|e| {
		let same = level == e.level && start == Some(e.start);
		if same && still_there(ram, e) {
			return true;
		}
		if same {
			free_held(ram, e);
		}
		false
	});
}

/// Frees (stamp 0 = due) the held slots of the gone copy `e` whose stamp still names it; any other slot is left alone.
fn free_held(ram: &mut [u8], e: &Copy) {
	for j in 1..e.k {
		let a = e.slot + j * SLOT;
		if r8(ram, a + 0x20) == Some(0xfe) && r64(ram, a + 0x38) == Some(held_stamp(e.slot)) {
			w(ram, a + 0x38, &0u64.to_le_bytes());
		}
	}
}

/// Hands R&C1's spawn to the engine (`retail/worker.rs Retail::load`).
pub fn register() {
	rac_engine::omni::spawn::set(rac_engine::omni::spawn::SpawnPack { spawn_like, tick });
}

#[cfg(test)]
#[path = "omni_spawn_tests.rs"]
mod tests;
