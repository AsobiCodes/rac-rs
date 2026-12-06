//! [PC] Crater collision, the per-field driver both packs share (build 88 D4e): new craters wait here until the pack's res finder
//! has an address (and are forgotten on a level change or with the switch off), `coll_ram::step` runs with the worker, the list the
//! picture must show (`coll_ram::dents`: what the hero stands on) is handed back whenever it changed (also after an F9 load, and an
//! empty list when the table went away), and the log lines: every step but `Idle` / `Kept` (a full region once per level), the
//! game-thread cost (mean / max ms per field every `STATS_EVERY` fields while a table lives) and, every `PROBE_EVERY` fields
//! while the hero is inside a built crater's reach square, hero z against the crater's ground, floor, bottom and rim z.

use crate::coll_dent as cd;
use crate::coll_job::{Profile, Worker};
use crate::coll_ram::{self as cr, Dent, Field, Step, Table};
use std::time::Instant;

pub const STATS_EVERY: u32 = 500;
pub const PROBE_EVERY: u32 = 25;

/// What the pack knows this field (the driver adds the queue and the delay).
#[derive(Clone, Copy, Debug)]
pub struct Facts {
	/// `ground_tune::crater_coll_active()`.
	pub active: bool,
	pub key: u32,
	/// The res address (None: the finder has nothing yet; new craters wait).
	pub res: Option<u32>,
	pub hero: Option<[f32; 3]>,
	pub fields_per_s: f32,
	pub settle_s: f32,
}

/// The driver's answer for this field.
#[derive(Debug, Default)]
pub struct Out {
	pub step: Option<Step>,
	/// The collided craters when they changed (Some(empty) = none any more).
	pub live: Option<Vec<Dent>>,
	pub lines: Vec<String>,
	/// Game-thread time of this field (ms).
	pub ms: f32,
}

#[derive(Default)]
pub struct Driver {
	w: Worker,
	pend: Vec<Dent>,
	key: Option<u32>,
	live: Vec<Dent>,
	had: bool,
	said_full: bool,
	stats: (u32, f32, f32),
	probe: u32,
}

impl Driver {
	/// One game field: `new` = the craters the sources made since the last field.
	pub fn field(&mut self, ram: &mut [u8], k: &Facts, new: Vec<Dent>, profile: Profile) -> Out {
		let t0 = Instant::now();
		let mut out = Out::default();
		if self.key != Some(k.key) {
			(self.key, self.said_full) = (Some(k.key), false);
			self.pend.clear();
		}
		if k.active {
			self.pend.extend(new);
			let n = self.pend.len();
			self.pend.drain(..n.saturating_sub(cr::MAX));
		} else {
			self.pend.clear();
		}
		let on = k.active && k.res.is_some();
		let f = Field { active: on, key: k.key, res: k.res.unwrap_or(0), hero: k.hero, fields_per_s: k.fields_per_s, settle_s: k.settle_s, delay: cr::DELAY };
		let mut q = if on { std::mem::take(&mut self.pend) } else { Vec::new() };
		let s = cr::step(ram, &f, &mut q, profile, &mut self.w);
		let has = Table::read(ram).is_some();
		let live = if has { cr::dents(ram) } else { Vec::new() };
		if live != self.live || (self.had && !has) {
			out.live = Some(live.clone());
			self.live = live;
		}
		self.had = has;
		out.ms = t0.elapsed().as_secs_f32() * 1e3;
		self.log(&s, k, &f, &mut out);
		self.count(has, k, &mut out, profile);
		out.step = Some(s);
		out
	}

	fn log(&mut self, s: &Step, k: &Facts, f: &Field, out: &mut Out) {
		let w = &self.w;
		let line = match s {
			Step::Idle | Step::Kept => return,
			Step::Failed(e) if e.starts_with("Full") => {
				if std::mem::replace(&mut self.said_full, true) {
					return;
				}
				format!("{s:?} (once per level: these craters stay pictures only)")
			}
			Step::Queued(_) => format!("{s:?}: tree {} B copied in {:.2} ms", w.copied, w.copy_ms),
			Step::Rebuilt { .. } => format!("{s:?}: worker built in {:.1} ms, game thread waited {:.2} ms", w.built_ms, w.waited_ms),
			_ => format!("{s:?}"),
		};
		out.lines.push(format!("{line} (key {:#x} res {:#x}, field {:.2} ms)", k.key, f.res, out.ms));
	}

	fn count(&mut self, has: bool, k: &Facts, out: &mut Out, profile: Profile) {
		if !has {
			return;
		}
		let st = &mut self.stats;
		(st.0, st.1, st.2) = (st.0 + 1, st.1 + out.ms, st.2.max(out.ms));
		if st.0 >= STATS_EVERY {
			out.lines.push(format!("game thread: mean {:.3} ms, max {:.2} ms per field over {} fields", st.1 / st.0 as f32, st.2, st.0));
			*st = (0, 0.0, 0.0);
		}
		let Some(h) = k.hero else { return };
		let inside = self.live.iter().find(|d| (h[0] - d.at[0]).abs() <= d.r * cd::RIM_OUT && (h[1] - d.at[1]).abs() <= d.r * cd::RIM_OUT);
		let Some(d) = inside else { return };
		self.probe += 1;
		if self.probe % PROBE_EVERY != 1 {
			return;
		}
		let g = d.at[2];
		let rim = (0..=12).map(|i| profile(&self.live, d.at[0] + d.r * (1.0 + 0.025 * i as f32), d.at[1])).fold(0.0f32, f32::max);
		out.lines.push(format!(
			"hero z {:.3} | crater ({:.2}, {:.2}) ground z {g:.3}, floor under the hero {:.3}, bottom {:.3}, rim {:.3}",
			h[2],
			d.at[0],
			d.at[1],
			g + profile(&self.live, h[0], h[1]),
			g - d.d,
			g + rim
		));
	}
}

/// What the picture shows this field (the packs map it to `ground_src::set_live` / `clear_live`).
#[derive(Clone, Debug, PartialEq)]
pub enum Show {
	/// No change.
	Same,
	/// The sources' own settling list again (`clear_live`).
	Clear,
	/// Exactly these craters (`set_live`): what the hero stands on.
	Set(Vec<Dent>),
}

/// Picks the picture: the collided list while the collision took every crater; the sources' own settling list when the table went
/// away, on a level change, and for the rest of the level once a crater was not taken (refused, failed, dropped, a full region), so
/// a visible crater never vanishes and a picture-only crater still settles.
#[derive(Default)]
pub struct Picture {
	key: Option<u32>,
	own: bool,
}

impl Picture {
	/// After `Driver::field` (its `out`; a line is added when the picture leaves the collided list).
	pub fn show(&mut self, key: u32, out: &mut Out) -> Show {
		let mut clear = false;
		if self.key != Some(key) {
			(self.key, self.own, clear) = (Some(key), false, true);
		}
		let gave_up = match &out.step {
			Some(Step::Refused(_) | Step::Failed(_) | Step::Dropped(_)) => true,
			Some(Step::Rebuilt { dropped, .. }) => *dropped > 0,
			_ => false,
		};
		if gave_up && !self.own {
			self.own = true;
			out.lines.push("a crater was not taken: the picture shows the sources' own craters until the next level".into());
			return Show::Clear;
		}
		match &out.live {
			_ if self.own => {}
			Some(l) if l.is_empty() => return Show::Clear,
			Some(l) => return Show::Set(l.clone()),
			None => {}
		}
		if clear {
			Show::Clear
		} else {
			Show::Same
		}
	}
}

#[cfg(test)]
#[path = "coll_drive_tests.rs"]
mod tests;
