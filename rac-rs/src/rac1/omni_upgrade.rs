//! [b83 PA] The "Upgrade" request word behind R&C1's modern pause Weapons page button (R&C2's `modern_grid_upgrade.rs`), shown ONLY
//! while a script mod asks for it. Served as the host-computed binding word `rac1.pc.upgrade_request` (u32, `omni_pc::read`):
//! a press counter << 8 | the R&C1 ITEM ID the press was for; 0 = never pressed. READING it is the mod's request for the button: the
//! page shows it while the word was read within the last `WANT_FIELDS` fields (field counter = the worker's
//! `retail::prompts::field_no`). A press = a click on the button or the U key while the page is up (package PB draws it).
//! Nothing is written to the game's RAM. Without a mod nothing reads the word: no button.
//! Worker thread: `read_request` (the mod's read); window thread: `press`, `wanted`.
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

/// Fields a read of `upgrade_request` keeps the button up (a mod polls it every tick; ~0.6 s of grace).
pub const WANT_FIELDS: u32 = 30;

static LAST_READ: AtomicU32 = AtomicU32::new(0);
static REQUEST: AtomicU32 = AtomicU32::new(0);

/// The worker's field number, never 0 (0 = "never read" in `LAST_READ`).
fn field() -> u32 {
	crate::retail::prompts::field_no().max(1)
}

/// The mod's read of `rac1.pc.upgrade_request`: stamps the field (the button's "wanted" rule) and answers the word.
pub fn read_request() -> u32 {
	LAST_READ.store(field(), Relaxed);
	REQUEST.load(Relaxed)
}

/// The rule: read at field `last` (0 = never), now `now`.
pub fn wanted_at(now: u32, last: u32) -> bool {
	last != 0 && now.wrapping_sub(last) <= WANT_FIELDS
}

/// A mod read the request word within the last `WANT_FIELDS` fields.
pub fn wanted() -> bool {
	wanted_at(field(), LAST_READ.load(Relaxed))
}

/// The word after a press for `item`: counter + 1 (24 bits, never 0) << 8 | item id.
pub fn next_request(prev: u32, item: u32) -> u32 {
	let n = (prev >> 8).wrapping_add(1) & 0xff_ffff;
	(n.max(1) << 8) | (item & 0xff)
}

/// Window thread: the player pressed Upgrade for R&C1 item id `item`.
pub fn press(item: u32) {
	// One writer (the window thread), so a load and a store are enough.
	REQUEST.store(next_request(REQUEST.load(Relaxed), item), Relaxed);
}

#[cfg(test)]
#[path = "omni_upgrade_tests.rs"]
mod tests;
