//! Which disc the mods are told they run on, and the data layout behind it.
//!
//! Our PAL v1.00 disc has the DATA layout of the binding's "ntsc" tables (pad 0x13C940, hero 0x13F350, items 0x13D4C0), not of its "pal" tables
//! (those are PAL v2.00, data +0x100): measured by the stage 2c-3 probe, see HANDOFF_2c3.md. So:
//! - native mods pick their address tables by the host's `disc` string: on this disc they are told "ntsc" (`RAC_OMNI_DISC=pal|ntsc|ntsc2` overrides);
//!   [b84 I] the names are the game's (`Game::discs`): R&C2 tells "pal" on PAL (also to native mods) and "ntsc2" on its USA v2.00 disc;
//! - script mods keep "pal" when no native mod is present (so `games: [pal]` mods load), and then the binding the loader gets has its "pal"
//!   column replaced by the "ntsc" one (`pal_as_ntsc`), so `hero.*` and `bolts` read the right words either way;
//! - the host's own base_address / supports_field answers (host.rs) always use the ntsc column.

use super::game::DiscNames;
use super::json::Json;

/// (the disc string for the loader, the line to say in the run log if any). `names`: the game's OpenRAC disc names (`Game::discs`); `usa`:
/// the USA disc runs; `env`: RAC_OMNI_DISC (pal / ntsc / ntsc2, any case; anything else is ignored); `any_native`: a switched-on mod has a
/// native library.
pub fn disc_string(names: &DiscNames, usa: bool, env: Option<&str>, any_native: bool) -> (&'static str, Option<&'static str>) {
	match env.map(|e| e.trim().to_ascii_lowercase()).as_deref() {
		Some("pal") => return ("pal", Some("RAC_OMNI_DISC=pal: mods are told the pal disc (a debug switch)")),
		Some("ntsc") => return ("ntsc", Some("RAC_OMNI_DISC=ntsc: mods are told the ntsc disc (a debug switch)")),
		Some("ntsc2") => return ("ntsc2", Some("RAC_OMNI_DISC=ntsc2: mods are told the ntsc2 disc (a debug switch)")),
		_ => {}
	}
	if usa {
		(names.usa, None)
	} else if any_native && names.pal_native != names.pal {
		(names.pal_native, Some("PAL v1.00 disc: native mods get the ntsc address layout (same data layout)"))
	} else {
		(names.pal, None)
	}
}

/// The run-log line for the disc that runs: on the Japan disc the PAL line ("PAL v1.00 disc ...") is replaced by its own wording (the
/// loader is told the same name; the data addresses are moved to the Japan disc by the pack's data map, `data_map.rs` `jp L`).
pub fn note_for(disc: super::data_map::MapDisc, note: Option<&'static str>) -> Option<&'static str> {
	match (disc, note) {
		(super::data_map::MapDisc::Jp, Some(n)) if n.starts_with("PAL v1.00 disc") => {
			Some("Japanese disc: native mods get the ntsc address layout; the pack's data map moves their addresses to this disc")
		}
		_ => note,
	}
}

/// [b84 I] The binding text for a loader told "ntsc2" (R&C2's USA v2.00 disc): every object with an "ntsc" value and no "ntsc2" one gets
/// "ntsc2" = that value (bases, field addresses, hook symbols, anywhere), and the top-level `discs` list gets "ntsc2" after "ntsc". The
/// pack's USA binding already holds this disc's addresses in its "ntsc" column (R&C2 `omni_bind::usa_binding`).
pub fn ntsc2_as_ntsc(text: &str) -> Result<String, String> {
	fn walk(j: &mut Json) {
		match j {
			Json::Obj(v) => {
				v.iter_mut().for_each(|(_, x)| walk(x));
				if !v.iter().any(|(k, _)| k == "ntsc2") {
					if let Some(n) = v.iter().find(|(k, _)| k == "ntsc").map(|(_, x)| x.clone()) {
						v.push(("ntsc2".into(), n));
					}
				}
			}
			Json::Arr(a) => a.iter_mut().for_each(walk),
			_ => {}
		}
	}
	let mut j = super::json::parse(text)?;
	walk(&mut j);
	if let Json::Obj(top) = &mut j {
		if let Some((_, Json::Arr(d))) = top.iter_mut().find(|(k, _)| k == "discs") {
			let has = |s: &str| d.iter().any(|x| matches!(x, Json::Str(v) if v == s));
			if has("ntsc") && !has("ntsc2") {
				d.push(Json::Str("ntsc2".into()));
			}
		}
	}
	Ok(j.to_text())
}

/// Sets the "pal" value of `obj` to its "ntsc" value (when both exist).
fn pal_from_ntsc(obj: &mut Json) {
	if let Json::Obj(v) = obj {
		let Some(ntsc) = v.iter().find(|(k, _)| k == "ntsc").map(|(_, x)| x.clone()) else { return };
		if let Some(p) = v.iter_mut().find(|(k, _)| k == "pal") {
			p.1 = ntsc;
		}
	}
}

/// [JP gaps] The binding text with every base and every field address (each disc column, a "0x.." string) run through the pack's mapper
/// (`game_ext::set_abs_map`); window addresses, offsets and hook symbols stay as they are. A global the mapper does not know (None) gets
/// address 0 (unsupported, `Binding::has_field` false).
pub fn map_abs(text: &str, f: super::game_ext::AbsMap) -> Result<String, String> {
	fn cols(obj: &mut Json, f: super::game_ext::AbsMap) {
		let Json::Obj(v) = obj else { return };
		for (_, x) in v.iter_mut() {
			let Json::Str(s) = x else { continue };
			let Some(h) = s.trim().strip_prefix("0x").or_else(|| s.trim().strip_prefix("0X")) else { continue };
			let Ok(a) = u32::from_str_radix(h, 16) else { continue };
			if !super::window::in_window(a) {
				*s = format!("0x{:08X}", f(a).unwrap_or(0));
			}
		}
	}
	let mut j = super::json::parse(text)?;
	if let Json::Obj(top) = &mut j {
		for (k, v) in top.iter_mut() {
			match (k.as_str(), v) {
				("bases", Json::Obj(bases)) => bases.iter_mut().for_each(|(_, b)| cols(b, f)),
				("fields", Json::Arr(fields)) => {
					for fd in fields.iter_mut() {
						if let Json::Obj(fv) = fd {
							fv.iter_mut().filter(|(k, _)| k == "address").for_each(|(_, a)| cols(a, f));
						}
					}
				}
				_ => {}
			}
		}
	}
	Ok(j.to_text())
}

/// The binding text with every base and every field address of the "pal" column set to the "ntsc" one (hook symbols stay as they are).
pub fn pal_as_ntsc(text: &str) -> Result<String, String> {
	let mut j = super::json::parse(text)?;
	if let Json::Obj(top) = &mut j {
		for (k, v) in top.iter_mut() {
			match (k.as_str(), v) {
				("bases", Json::Obj(bases)) => bases.iter_mut().for_each(|(_, b)| pal_from_ntsc(b)),
				("fields", Json::Arr(fields)) => {
					for f in fields.iter_mut() {
						if let Json::Obj(fv) = f {
							fv.iter_mut().filter(|(k, _)| k == "address").for_each(|(_, a)| pal_from_ntsc(a));
						}
					}
				}
				_ => {}
			}
		}
	}
	Ok(j.to_text())
}
