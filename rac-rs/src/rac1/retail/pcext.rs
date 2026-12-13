//! PC options in the game's own pause menu (Pause -> Options -> Camera Options, retail page id 0x1d): two extra rows in the
//! retail look, remembered between sessions (`pcopts.rs`, `<player dir>/pc_options.txt`).
//!
//! - `Camera: Classic / Static / Smooth`: Static and Smooth = the mouse-driven modern camera (modcam.rs; Smooth is its dynamic layer,
//!   Static the plain Modern camera of before), Classic = retail's camera and controls. A new player starts with Smooth.
//! - `Strafe aiming: Raised / Shoulder / Off`: the right mouse button's strafe mode (modcam's aim mode, strafe.rs; Shoulder =
//!   modcam/shoulder.rs). With Camera Classic the modern camera drives only while it is held (user 2026-10-23). New players: Raised.
//!
//! How (design: scratch_race/OPTIONS_DESIGN.md): the retail multi-choice item (update 0x27e898 / draw 0x27ea40 on every level)
//! reads its rows from a table of 6-word records `{label id, byte*, choice0..3}` ended by a zero word, so a row is data:
//! - `patch_rows` (worker, each field): on the running level, when the retail table sits where the signature says, a copy
//!   with five records (the three retail ones + Camera + Strafe) is built in reserved RAM and the item's table pointer (+0x34) is
//!   repointed to it. Overlay data is initialised by every level load, so the poll patches again after a reload.
//! - The rows' values are bytes in reserved RAM (`BASE`), outside the save struct, so the memory card stays 1:1. The
//!   retail update toggles them itself; `pre_field` reads them back every field, applies them (modcam's camera, the strafe gate)
//!   and writes the file when one changed. F7 flips the camera byte.
//! - Three texts are new (ids 0x7f01..0x7f03: Classic, Modern, the strafe label). A wrapping hand on the retail text lookup
//!   (`FUN_00203620` twin, 16 instructions, per level) answers them from a pool in reserved RAM in the game's current language
//!   and declines every other id, so retail's own lookup runs for those. Labels and On/Off reuse retail's text ids
//!   (0x4f23 Camera, 0x4f5a On, 0x4f5b Off), so only three strings have wording of their own.
//! - Language: Options -> Language (title) already exists; the host watches the game's language word and remembers it
//!   (`watch_language`), and a cold boot starts in that language (`init`). The retail card is untouched.
//! - Graphics page (Pause -> Options -> Graphics, `patch_graphics`): the Options list (button/list item 0x2781d0 twin) reads its
//!   rows from 12-byte records `{text id, type, arg}` (type 3 = go to the page at arg), its description item (flags 0x90) and its picture item (flags 0x20) index their own tables by the list row, so a row is data too: copies with a Graphics row
//!   before Quit Game go to reserved RAM and the three pointers are repointed. The row opens a copy of the Camera Options
//!   page (same page id 0x1d, layout, header and multi-choice item; the header shows "Graphics Options" and the item reads
//!   the Graphics rows), so it is drawn, steered and sounds exactly like the retail value pages. Rows: Lighting
//!   Classic / Enhanced, Ambient occlusion and Dynamic shadows Off / High / Medium / Low (the menu bytes 0..3 keep today's 0 Off, 1 On = High; `swap_level` maps them to the levels), Display mode Windowed / Fullscreen,
//!   Water and Particles Classic / High / Medium / Low, Sun rays Off / High / Medium / Low (`graphics`, viewer/post.rs; High is
//!   the full Enhanced picture, Low and Medium cost the GPU less: `Graphics::ao_q` ..), Frame smoothing Off / On (rac1/interp.rs),
//!   Vegetation Off / Moderate / Lush, Culling On / Off, Global illumination Off / High / Medium / Low (viewer/post.rs `fs_gi`), Waves On / Off (viewer/waterfx.rs `geo_look`), Draw distance Medium / High / Low (viewer/fardraw.rs, with either Lighting;
//!   the byte order puts the default Medium at 0 and still cycles Low -> Medium -> High); a new player sees the retail lighting
//!   (Original) with today's Medium draw distance. The picture of the row is help_ss 5 (the lit planet), from the same ToC.
//! - Paged Graphics / Controls (pcctl.rs): Graphics shows at most 8 rows, row 0 is a "Page" selector (Left / Right
//!   or Cross steps and wraps): Graphics has Picture, Effects, More effects (Fur, Fur style), Screen, Display and System sections. Effects includes Metal;
//!   Vegetation and Metal are both on Effects, Frame smoothing on Display. Controls has eleven sections (pcctl.rs).
//!   `HUD: Sharp / Original` is a byte of the pcctl block that `sync` applies to `hud_sharp_now()` and `hud=` in the file. The title's Graphics page shows the same sections and rows (`pcext/titlegfx.rs`, v0.4.2).
//! - Preset row (Graphics -> Picture, `presets.rs`): Low / Medium / High / Custom from ONE data file, `assets/gfx_presets.txt`
//!   (the RAC-RS Launcher shows the same table). `sync` calls `presets::choose` before the rows are stepped (a chosen preset writes its
//!   values into the rows and the HUD row) and `presets::show` at its end (the row shows the preset that matches the rows now, else
//!   Custom). A preset never touches camera, controls, language, display mode or the renderer, and it sets Culling On (v0.4.1);
//!   High is today's default picture.
//!   Culling Off shows a warning in the page's title bar (`pcext/cullwarn.rs`, called at the end of `sync`).
//! - Mods page (`pcmods.rs`): Pause -> Options -> Mods = the 10th row, only while a mod is on in `active.txt` (`pcmods::load_store`);
//!   packs On/Off + running script mods' settings. Title -> Options -> Mods (`build_title`): mod On/Off + settings + packs.
//! - Title screen: Options -> Graphics (`title_options`, a hand on the front end's Options list set-up) shows the same rows on
//!   a copy of the Video Options page; `front_field` applies and remembers them, the mirror draws them (viewer/front_mirror.rs,
//!   frontend.rs `Page::Graphics`). The Options rows themselves are retail's of the disc's region (USA: no Video row).
//!
//! - Debug mode (Controls -> Debug, pcctl.rs; `debug=on` in the file, default Off): `sync` hands the row's byte to `devtools::set_menu`, so the
//!   dev tools (F1 planet list / warp, F2 free camera) and the debug keys (F3 draw distance A/B, F5 immortality, F6 infinite ammo, F8
//!   +10000 bolts) work without the environment variables (those still force them on); switching it On draws a notice with the keys
//!   and a warning. Off, nothing is taken, drawn or written.
//!
//! `RAC_PC_EXT=0` registers nothing and writes nothing (today's bit-exact path); the oracle's gates never link this file.
use super::pcopts::{self, Lang, PcOptions};
use super::{modcam, FieldIn};
use ee_oracle::cpu::Cpu;
use ee_oracle::mem::Mem;
use ee_oracle::rec::{register_hand, Hand};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
mod cloudopt;
mod fireopt;
mod furopt;
mod rows;
mod smokeopt;
pub mod achrow;
mod gfxword;
use gfxword::{gfx_level, pack_gfx, swap_level, swap_rows, unpack_gfx};
pub use furopt::{ID_FUR, ID_FURSTYLE, ID_FLUFFY, ID_SOFT};
pub use fireopt::ID_FIRE;
pub use smokeopt::ID_SMOKE;
use achrow::{ID_ACH, ID_ACH_DESC, ID_ACH_OFF};
use super::pcctl::copy_words;
use rows::GROWS;
#[cfg(test)]
use rows::row_values;
pub(in crate::retail) use rows::ROWS;
pub(crate) use crate::texfilter;
pub mod fogopt;
pub mod cullwarn;
mod presets; pub mod ui_bridge; pub mod mstyle; pub mod quitrow; pub mod tabrows;
pub(crate) mod titlegfx;
pub mod crater_coll; // [b88 D4f] sand-crater collision glue (rac_formats::coll_drive)
mod texts;
pub(crate) mod jp_text; // [JP] the PC rows' Japanese in JP retail bytes
use texts::{lang_of, pool_slot, text_for, NEW_IDS, TEXTS};
/// Reserved RAM: all zero in every savestate scanned, below the ELF image (0x100000) and outside the rec/hand range.
pub const BASE: u32 = 0xB0000;
/// "PCX1": the region has been set up (fresh RAM after a start, a savestate load or a cold boot reads 0 here).
const MAGIC: u32 = 0x3158_4350;
/// Camera style: 0 Classic, 1 Modern (the byte the retail row toggles).
pub const CAM: u32 = BASE + 4;
/// Strafe aiming: 0 Raised, 1 Shoulder, 2 Off (`pcinput::STRAFE_*`; the file's `strafe=on|off` + `aimcam=shoulder`).
pub const STRAFE: u32 = BASE + 5;
/// Buy all ammo at a vendor: 0 Off, 1 On.
pub const BUYALL: u32 = BASE + 6;
/// Graphics -> Lighting: 0 Classic (the retail picture), 1 Enhanced.
pub const LIGHT: u32 = BASE + 8;
/// Graphics -> Ambient occlusion: 0 Off, 1 Low, 2 Medium, 3 High.
pub const AO: u32 = BASE + 9;
/// Graphics -> Dynamic shadows: 0 Off, 1 Low, 2 Medium, 3 High.
pub const SHADOWS: u32 = BASE + 10;
/// Graphics -> Display mode: 0 Windowed, 1 Fullscreen (borderless, viewer/handler.rs `apply_display`).
pub const DISPLAY: u32 = BASE + 11;
/// Graphics -> Water: 0 Classic, 1 Low, 2 Medium, 3 High (viewer/waterfx.rs; with Lighting Enhanced).
pub const WATER: u32 = BASE + 12;
/// Graphics -> Particles: 0 Classic, 1 Low, 2 Medium, 3 High (with Lighting Enhanced).
pub const PARTICLES: u32 = BASE + 13;
/// Graphics -> Sun rays: 0 Off, 1 Low, 2 Medium, 3 High (with Lighting Enhanced).
pub const SUNRAYS: u32 = BASE + 14;
/// Graphics -> Frame smoothing: 0 Off, 1 On (rac1/interp.rs: the picture between two fields).
pub const SMOOTH: u32 = BASE + 15;
/// Graphics -> Vegetation: 0 Off, 1 Moderate, 2 Lush (viewer/vegfx.rs; with Lighting Enhanced).
pub const VEG: u32 = BASE + 16;
/// Graphics -> Culling: 0 On, 1 Off (the renderer draws what it would leave out as hidden or out of view; viewer/gpu.rs
/// `culling`). 0 = On so a new player's byte is the zero RAM held there before the row existed.
pub const CULL: u32 = BASE + 17;
/// Graphics -> Global illumination: 0 Off, 1 High, 2 Medium, 3 Low (the effect rows' bytes, `swap_level`; viewer/post.rs `fs_gi`;
/// with Lighting Enhanced). 0 = Off, also the zero RAM held there before the row existed.
pub const GI: u32 = BASE + 18;
/// Graphics -> Waves: 0 On, 1 Off (the geometric sea waves of Water Medium / High, viewer/waterfx.rs `geo_look`; Off keeps the
/// flat sea with its shaded ripples). 0 = On so a new player's byte is the zero RAM held there before the row existed.
pub const WAVES: u32 = BASE + 19;
/// Graphics -> Draw distance: 0 Medium, 1 High, 2 Low (`pcopts::draw_level`; viewer/fardraw.rs, with either Lighting). 0 = Medium
/// so a new player's byte is the zero RAM held there before the row existed (today's Enhanced distances).
pub const DRAW: u32 = BASE + 20;
/// The copy of the Camera Options row table (9 rows + the zero record = 10 records of 24 bytes, ending at BASE + 0x12f0): in the
/// camopts block after its text slots (BASE + 0x1000..0x1800); of BASE + 0x40..0x100 only lockstr.rs' value slot is used.
const TAB: u32 = BASE + 0x1200;
/// String pool: one 0x40-byte slot per new text (`NEW_IDS` order; 28 slots end at BASE + 0x800, the rest from `POOL2`).
const POOL: u32 = BASE + 0x100;
const POOL_SLOTS: usize = 28;
/// The string pool's second part: after the title's Graphics rows (they end at BASE + 0xef8), before prompts.rs (4 slots).
const POOL2: u32 = BASE + 0xf00;
/// The string pool's third part (the 33rd text on; the 4 slots of `POOL2` were full): in the Camera Options block (BASE + 0x1000..0x1800,
/// skipped by prompts.rs' canary), after the row-table copy `TAB` (ends BASE + 0x12d8) and clear of every other section.
const POOL3: u32 = BASE + 0x1300;
const POOL2_SLOTS: usize = 4;
/// Graphics page (`patch_graphics`): the Options list records (up to 14 + the zero record, 12 bytes each), its row descriptions (14 + 0),
/// its row pictures (14 ToC records {sector, sectors}), the page (a copy of Camera Options; 0x100 bytes, zero after its 0x60:
/// the menu engine reads item slots past the page's zero item, retail's own pages are followed by zeros there), its header
/// item, its multi-choice item and that item's rows (13 + the zero record, 24 bytes each, ending at BASE + 0xbf0; prompts.rs starts at
/// BASE + 0x1000).
const OPT_RECS: u32 = BASE + 0x800;
const OPT_DESC: u32 = BASE + 0x8b8; // the records end at 0x8b4: 14 rows + the zero record (Modern + Mods on); 15 descriptions end at 0x8f4
/// The Options pictures (up to 14 records) live in the Controls block (`pcctl.rs`): they would reach GPAGE here.
const OPT_PICS: u32 = super::pcctl::PICS;
pub const GPAGE: u32 = BASE + 0x900;
const GHDR: u32 = BASE + 0xa00;
pub const GVAL: u32 = BASE + 0xa60;
const GTAB: u32 = BASE + 0xaa0;
/// The title's Graphics page (`title_options`): the Options list records (up to 4 + the zero record, 12 bytes each), the page
/// (a copy of Video Options; 0x100 bytes, zero after its 0x88), its header item, its value item and that item's rows (13 + the
/// zero record, 20 bytes each: the front end's value item reads 5-word rows), ending at BASE + 0xef8.
const TRECS: u32 = BASE + 0xc00;
pub const TGPAGE: u32 = BASE + 0xc40;
const TGHDR: u32 = BASE + 0xd40;
pub const TGVAL: u32 = BASE + 0xda0;
const TGTAB: u32 = BASE + 0xde0;
/// Front end texts (frontbin): the Options rows Video and Sound, the Video Options header and its one row.
const FRONT_VIDEO: u32 = 0x4f21;
const FRONT_SOUND: u32 = 0x4f22;
const FRONT_VIDEO_HDR: u32 = 0x4f3a;
pub(super) const FRONT_VIDEO_ROW: u32 = 0x4f3b;
/// The Graphics row of the Options list: before Quit Game (the 7th retail row).
const GRAPHICS_ROW: usize = 6;
/// The retail Options rows (text ids, list item records at +0x34): HelpDesk, Save, Load, Sound, Camera, Subtitles, Quit Game.
const OPTIONS_ROWS: [u32; 7] = [0x4f1e, 0x4f1f, 0x4f20, 0x4f22, 0x4f23, 0x4f24, 0x4f26];
/// The Camera Options header text (its header item's +0x34).
const ID_CAMERA_OPTIONS: u32 = 0x4f42;
/// The game's language word.
const LANG_WORD: u32 = 0x15ed88;

const ID_CAMERA: u32 = 0x4f23;
const ID_ON: u32 = 0x4f5a;
const ID_OFF: u32 = 0x4f5b;
pub const ID_CLASSIC: u32 = 0x7f01;
pub const ID_MODERN: u32 = 0x7f02;
pub const ID_STRAFE: u32 = 0x7f03;
pub const ID_BUYALL: u32 = 0x7f04;
/// The Buy plate text with the new line: retail's "[Cross] Buy", a newline, "[Square] label" (vendor.rs draws it on the plate).
pub const ID_BUYALL_PROMPT: u32 = 0x7f05;
/// Graphics page texts: the Options row, the page header, the row's description, the three row labels and two values.
pub const ID_GRAPHICS: u32 = 0x7f06;
pub const ID_GRAPHICS_HDR: u32 = 0x7f07;
pub const ID_GRAPHICS_DESC: u32 = 0x7f08;
pub const ID_LIGHTING: u32 = 0x7f09;
pub const ID_LIGHT_CLASSIC: u32 = 0x7f0a;
pub const ID_ENHANCED: u32 = 0x7f0b;
pub const ID_AO: u32 = 0x7f0c;
pub const ID_SHADOWS: u32 = 0x7f0d;
pub const ID_DISPLAY: u32 = 0x7f0e;
pub const ID_WINDOWED: u32 = 0x7f0f;
pub const ID_FULLSCREEN: u32 = 0x7f10;
pub const ID_WATER: u32 = 0x7f11;
pub const ID_PARTICLES: u32 = 0x7f12;
pub const ID_SUNRAYS: u32 = 0x7f13;
/// Particles' Classic (plural: les particules, los efectos, le particelle). (0x7f14 and 0x7f16, the old Enhanced values of Water
/// and Particles, are free: High replaced them.)
pub const ID_PART_CLASSIC: u32 = 0x7f15;
pub const ID_SMOOTHING: u32 = 0x7f17;
/// Vegetation and its values (feminine: la vegetation, la vegetacion, la vegetazione).
pub const ID_VEGETATION: u32 = 0x7f18;
pub const ID_VEG_MODERATE: u32 = 0x7f19;
pub const ID_VEG_LUSH: u32 = 0x7f1a;
/// The quality levels of the five effect rows (Ambient occlusion, Dynamic shadows, Water, Particles, Sun rays).
pub const ID_LOW: u32 = 0x7f1b;
pub const ID_MEDIUM: u32 = 0x7f1c;
pub const ID_HIGH: u32 = 0x7f1d;
pub const ID_CULLING: u32 = 0x7f1e;
pub const ID_GI: u32 = 0x7f1f;
pub const ID_WAVES: u32 = 0x7f20;
pub const ID_DRAW: u32 = 0x7f21;
pub const ID_FOG: u32 = 0x7f22;
pub const ID_CLOUDS: u32 = 0x7f23;
/// The retail Camera Options row table per level (index = level byte 0x15ed84): `{0x4fa2, 0x15ede0, 0x4fa5, 0x4fa4, 0, 0}` is its
/// first record; the item (+0x34 = table pointer) follows at +0x60, so the pointer to patch is at +0x94. Computed from
/// extracted/levels/N_*/overlay.elf (test `tables_match_the_overlays`).
pub static TABLES: [u32; 19] = [
	0x1b5b40, 0x1b5f40, 0x1b60c0, 0x1b5bc0, 0x1b5c40, 0x1b5fc0, 0x1b6240, 0x1b5b40, 0x1b62c0, 0x1b5c40, 0x1b5f40, 0x1b64c0, 0x1b5f40, 0x1b5dc0, 0x1b6240, 0x1b60c0, 0x1b5f40, 0x1b63c0, 0x1b64c0,
];
/// `TABLES` on the USA disc (tools/racrs_va.py: every address mapped in its level; generated, do not edit).
pub static TABLES_USA: [u32; 19] = [
	0x1b5b40, 0x1b5fc0, 0x1b6140, 0x1b5c40, 0x1b5cc0, 0x1b5fc0, 0x1b62c0, 0x1b5bc0, 0x1b6340, 0x1b5cc0, 0x1b5fc0, 0x1b6540, 0x1b5fc0, 0x1b5e40, 0x1b6240, 0x1b6140, 0x1b5fc0, 0x1b6440, 0x1b6540,
];
/// Japan twin of `TABLES` (rc1/tools/gen_jp_twins.py: each address mapped by disc_map_jp.rs in its row's level).
pub static TABLES_JP: [u32; 19] = [
	0x1b5cc0, 0x1b60c0, 0x1b6240, 0x1b5d40, 0x1b5dc0, 0x1b6140, 0x1b63c0, 0x1b5cc0, 0x1b6440, 0x1b5dc0, 0x1b60c0, 0x1b6640, 0x1b60c0, 0x1b5f40, 0x1b63c0, 0x1b6240, 0x1b60c0, 0x1b6540, 0x1b6640,
];
const PTR_OFF: u32 = 0x94;
const SIG: [u32; 2] = [0x4fa2, 0x15ede0];

/// The text lookup (`FUN_00203620` twin) of every level: entry, end = entry + 0x40, FNV hash of the code (jal targets differ per
/// level). est 13 = the retail function's own length.
static HANDS: [Hand; 21] = [
	Hand { entry: 0x203620, end: 0x203660, hash: 0x3629dc5b6b49d307, est: 13, f: text_hook }, // 0 veldin_tutorial
	Hand { entry: 0x2254b0, end: 0x2254f0, hash: 0x7e7b1f7e1623414b, est: 13, f: text_hook }, // 1 novalis
	Hand { entry: 0x214608, end: 0x214648, hash: 0x85b7ba437d360729, est: 13, f: text_hook }, // 2 aridia
	Hand { entry: 0x1fcf38, end: 0x1fcf78, hash: 0xeb24b940634c9005, est: 13, f: text_hook }, // 3 kerwan
	Hand { entry: 0x1f6b80, end: 0x1f6bc0, hash: 0x6da79bf77928f66f, est: 13, f: text_hook }, // 4 eudora
	Hand { entry: 0x232308, end: 0x232348, hash: 0x3f708f5518982169, est: 13, f: text_hook }, // 5 rilgar
	Hand { entry: 0x21b640, end: 0x21b680, hash: 0xa3eb0366abb23fbf, est: 13, f: text_hook }, // 6 nebula_g34
	Hand { entry: 0x22b408, end: 0x22b448, hash: 0x15c56ecb291b9929, est: 13, f: text_hook }, // 7 umbris
	Hand { entry: 0x216120, end: 0x216160, hash: 0xda3f93931e3c60c7, est: 13, f: text_hook }, // 8 batalia
	Hand { entry: 0x223280, end: 0x2232c0, hash: 0x61e854250e8f17af, est: 13, f: text_hook }, // 9 gaspar
	Hand { entry: 0x1f6c08, end: 0x1f6c48, hash: 0xbcc287a94ed20b29, est: 13, f: text_hook }, // 10 orxon
	Hand { entry: 0x234f08, end: 0x234f48, hash: 0x77db3b94ebeea8e9, est: 13, f: text_hook }, // 11 pokitaru
	Hand { entry: 0x2264b0, end: 0x2264f0, hash: 0x41a7c7eb53740d4b, est: 13, f: text_hook }, // 12 hoven
	Hand { entry: 0x20f088, end: 0x20f0c8, hash: 0x7a1c9242706d3909, est: 13, f: text_hook }, // 13 oltanis_orbit
	Hand { entry: 0x216c30, end: 0x216c70, hash: 0x8b9c875f10f60eeb, est: 13, f: text_hook }, // 14 oltanis
	Hand { entry: 0x1fcd18, end: 0x1fcd58, hash: 0x9ad2134b19b2bbed, est: 13, f: text_hook }, // 15 quartu
	Hand { entry: 0x201e08, end: 0x201e48, hash: 0x6f83b2093c7fd729, est: 13, f: text_hook }, // 16 kalebo_iii
	Hand { entry: 0x200648, end: 0x200688, hash: 0xe641001c37a5fe99, est: 13, f: text_hook }, // 17 veldin_orbit
	Hand { entry: 0x20c388, end: 0x20c3c8, hash: 0xee17fd3646c79949, est: 13, f: text_hook }, // 18 veldin_finale
	// The same function in the boot ELF and in the front end (frontbin: title, New Game, memory card), for the keyboard prompts.
	Hand { entry: 0x1fd7d8, end: 0x1fd818, hash: 0xa54b5b2195d3c76f, est: 13, f: text_hook }, // boot ELF
	Hand { entry: 0x1fd518, end: 0x1fd558, hash: 0x3c354b39385afa9f, est: 13, f: text_hook }, // frontbin
];

// ---- switch and gates -----------------------------------------------------------------------------------------------

/// The extension is on unless `RAC_PC_EXT=0` (read once). Off: nothing is registered, patched or written.
pub fn enabled() -> bool {
	// Off on the USA disc with RAC_USA_EXTRAS=0 (retail/disc.rs).
	if super::disc::extras_off() {
		return false;
	}
	static E: OnceLock<bool> = OnceLock::new();
	*E.get_or_init(|| !std::env::var("RAC_PC_EXT").is_ok_and(|v| v == "0"))
}

/// The camera row as the worker last applied it (true = Modern). The defaults hold until `init` / the first field.
static CAM_MODERN: AtomicBool = AtomicBool::new(true);
/// The strafe row as last applied (true = On).
static STRAFE_ON: AtomicBool = AtomicBool::new(true);
/// The buy-all-ammo row as last applied (true = On).
static BUYALL_ON: AtomicBool = AtomicBool::new(true);
/// The HUD row as last applied (true = Sharp, false = Original); the Graphics page's HUD row (pcctl.rs) writes it.
static HUD_SHARP: AtomicBool = AtomicBool::new(true);

/// The HUD style the Graphics row asks for (true = Sharp, false = Original): `Retail::set_hud_target` reads it every frame.
pub fn hud_sharp_now() -> bool {
	HUD_SHARP.load(Ordering::Relaxed)
}

/// The Graphics rows as last applied (`pack_gfx`; default Classic, the rest On / Enhanced for when the player picks Enhanced).
static GFX: AtomicU32 = AtomicU32::new(pack_gfx(DEFAULT_ROWS));
/// The row bytes of a new player (`PcOptions::graphics_rows` of no file): Classic lighting, the effect rows at High, Windowed,
/// frame smoothing On, Moderate vegetation, culling On, global illumination Off (a new look and GPU cost the player opts into),
/// waves On, draw distance Medium (byte 0).
const DEFAULT_ROWS: [u8; 19] = [0, 1, 1, 0, 1, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 0, 1, 1];
/// The Display mode row as last applied (true = Fullscreen).
static FULLSCREEN: AtomicBool = AtomicBool::new(false);

/// The Display mode the window should have (viewer/handler.rs, every frame): false with the extension off.
pub fn fullscreen() -> bool {
	enabled() && FULLSCREEN.load(Ordering::Relaxed)
}

/// The vendor's buy-all-ammo option (vendor.rs): the menu row; false with the extension off (no row, no text, retail exact).
pub fn buyall_on() -> bool {
	enabled() && BUYALL_ON.load(Ordering::Relaxed)
}

pub use crate::gfx::Graphics;

/// The Graphics page's verdict as the running pass sees it (through the split view; the engine's `gfx::graphics`).
pub fn graphics() -> Graphics {
	super::splitview::pass(menu_graphics())
}

/// The Graphics page's verdict (render thread, every frame; R&C1's `pack::Pack::graphics`). Classic with the extension off
/// (`RAC_PC_EXT=0`, the smoke path).
pub fn menu_graphics() -> Graphics {
	if !enabled() {
		return Graphics::CLASSIC;
	}
	let r = swap_rows(unpack_gfx(GFX.load(Ordering::Relaxed)));
	Graphics { lighting: r[0], ao: r[1] != 0, shadows: r[2] != 0, water: r[4] != 0, particles: r[5] != 0, sun_rays: r[6] != 0, smoothing: r[7] != 0, veg: r[8], culling: r[9] == 0, ao_q: r[1], shadows_q: r[2], water_q: r[4], particles_q: r[5], sun_q: r[6], gi_q: r[10], waves: r[11] == 0, draw: pcopts::draw_level(r[12]), fog_q: fogopt::level(), clouds_q: cloudopt::level(), fur_q: furopt::level(), fur_long: furopt::fluffy() }
}

/// The Vegetation row for a level load (viewer/vegfx.rs `plan_veg`): the first level is built before `init` reads the file.
pub fn veg_for_load() -> u8 {
	if !enabled() {
		return 0;
	}
	if ST.lock().is_ok_and(|s| s.path.is_some()) {
		return graphics().veg;
	}
	PcOptions::load(&pcopts::file()).graphics_rows()[8]
}

/// The one gate of the right-mouse-button strafe mode (modcam's aim mode and strafe.rs): the menu's verdict. With the extension
/// on it is true while Strafe aiming is On, with either camera (Classic: modcam drives while the aim is held). With `RAC_PC_EXT=0`
/// there is no menu, the old switches (`--modern-cam` / RAC_MODERN_CAM, RAC_MOVE_CLASSIC) decide as before and this answers true.
/// False when a mod replaces it (omni/clash.rs).
pub fn strafe_on() -> bool {
	gate(enabled(), STRAFE_ON.load(Ordering::Relaxed)) && !crate::omni::clash::off(crate::omni_bind::STRAFE_AIM)
}

/// The Fur level as last applied (0 Off .. 3 High): the classic menu's dead-row rules read it (deadrows.rs).
pub fn fur_level() -> u8 {
	furopt::level()
}

fn gate(ext: bool, strafe: bool) -> bool {
	!ext || strafe
}

/// Registers the text hands (Retail::load, after modcam's, so a hand of the swarm on the same entry is replaced).
pub fn register() {
	if enabled() {
		register_hand(crate::retail::disc::hands(&HANDS));
		register_hand(crate::retail::disc::hands(&super::prompts::GLYPH_HANDS));
	}
}

// ---- state ----------------------------------------------------------------------------------------------------------

struct St {
	opts: PcOptions,
	path: Option<PathBuf>,
	/// The row bytes last seen in RAM (None: the region was not set up yet).
	last: Option<(u8, u8, u8)>,
	/// The Graphics row bytes last seen in RAM (`GROWS` order).
	glast: Option<[u8; 19]>,
	/// The language word last seen by the watcher.
	lang_seen: Option<u32>,
	/// A failed write was reported.
	warned: bool,
}

static ST: Mutex<St> = Mutex::new(St { opts: PcOptions::new(), path: None, last: None, glast: None, lang_seen: None, warned: false });

impl St {
	fn save(&mut self) {
		let Some(path) = &self.path else { return };
		if let Err(e) = self.opts.store(path) {
			if !self.warned {
				self.warned = true;
				eprintln!("retail: PC options: cannot write {}: {e}", path.display());
			}
		}
	}
}

/// Retail::load, before the machine exists: reads the options file, applies the camera style to modcam and, on a cold boot,
/// starts the console in the remembered language (the dev override COLD_LANG wins).
pub fn init(cold: bool) {
	if !enabled() {
		return;
	}
	let path = pcopts::file();
	let opts = PcOptions::load(&path);
	eprintln!(
		"retail: PC options {}: camera {}, strafe aiming {}, language {}, lighting {}, ambient occlusion {}, dynamic shadows {}",
		path.display(),
		["Classic", "Static", "Smooth"][opts.camera_byte() as usize],
		["Raised", "Shoulder", "Steady", "Off"][modcam::steady::ui_value(super::pcinput::strafe_row(&opts), modcam::steady::from_opts(&opts)) as usize],
		opts.lang.map_or("(not chosen)", |l| l.code()),
		pcopts::LIGHTING[opts.lighting_or_default() as usize],
		pcopts::LEVELS[opts.ao_level() as usize],
		pcopts::LEVELS[opts.shadows_level() as usize]
	);
	if let Some((l, from)) = pcopts::cold_lang(cold && std::env::var_os("COLD_LANG").is_none(), opts.lang) {
		ee_oracle::cold::set_language(l.osd());
		eprintln!("retail: PC options: cold boot in the {from} language ({})", l.code());
	}
	super::binds::init_kbm(opts.extra_get("kbm"), opts.extra_get("keys"), opts.extra_get("pad"), opts.extra_get("gamepad"));
	CAM_MODERN.store(opts.camera_modern(), Ordering::Relaxed);
	STRAFE_ON.store(opts.strafe_on(), Ordering::Relaxed);
	BUYALL_ON.store(opts.buyall_on(), Ordering::Relaxed);
	HUD_SHARP.store(opts.hud_sharp(), Ordering::Relaxed);
	super::pcrender::init(&opts); super::pcintro::init(&opts); super::pcskip::init(&opts); super::pcdisp::init(&opts); super::pcinput::init(&opts); super::glyphs::init(&opts); super::pcmetal::init(&opts); super::pcsupp::init(&opts); super::wrench_throw::init(&opts); super::fast_travel::init(&opts); rac_engine::viewer::upscale_choice::init(&opts); rac_engine::viewer::fgen_choice::init(&opts); rac_engine::viewer::under_choice::init(&opts); crate::retail::pcmetal::init_detail(&opts); rac_engine::viewer::aspect_box::init(&opts); rac_engine::viewer::resolution::init(&opts); rac_engine::viewer::picture_adjust::init(&opts); crate::modern_menu::style::init(&opts); super::qs_pause::init(&opts); super::auto_gadget::init(&opts); super::pcmouseinv::init(&opts);
	let rows = furopt::rows(&opts);
	GFX.store(pack_gfx(swap_rows(rows)), Ordering::Relaxed);
	(fogopt::set(rows[13]), cloudopt::set(rows[14]), furopt::set(rows[15], rows[16]), fireopt::set(rows[17]), smokeopt::set(rows[18]));
	texfilter::set(opts.texfilter.unwrap_or(true)); rac_engine::snow_option::init(&opts); rac_engine::achievements::popup::init(&opts); /* [b133 T] achpopup= */rac_engine::detail_option::init(&opts); rac_engine::lava_option::init(&opts); /* [b133 LV2] Lava (key lavalook=) */ rac_engine::wfx_option::init(&opts); /* [b133 WD] Weapon effects: no longer greyed out, R&C1 has rows (rac1/wfx_rows.rs) */ rac_engine::ground_tune::init(&opts); rac_engine::ui::live::set_dim("cratercoll", rac_engine::ground_tune::coll_dim(&opts)); // [PC] Snow & sand (keys snow=, ground_tune.rs); [b104 BM-1] Surface detail (key surfdetail=)
	FULLSCREEN.store(opts.fullscreen_on(), Ordering::Relaxed);
	modcam::set_active(opts.camera_modern());
	modcam::set_smooth(opts.camfeel_smooth());
	// Debug mode from the file (no notice: the player switched it on in an earlier session).
	super::devtools::set_menu(opts.debug_on(), false);
	camopts_init(&opts);
	if let Ok(mut s) = ST.lock() {
		let reset = opts.culling_reset;
		*s = St { opts, path: Some(path), last: None, glast: None, lang_seen: None, warned: false };
		// A v0.4.0 file's Culling Off was read as On: write it, so the file (and the launcher, and an older exe) say On too.
		if reset {
			eprintln!("retail: PC options: Culling reset to On (v0.4.0 file without the culling_off=kept marker), file rewritten");
			s.save();
		}
	}
}

// ---- worker ---------------------------------------------------------------------------------------------------------

/// Worker, before each field of a level (not in the front end): sets up the reserved region on fresh RAM, applies F7 (flips the
/// camera byte), reads the row bytes back and applies / remembers a change, and patches the Camera Options table of the running
/// level. Returns the field's input with the F7 press taken out (it is consumed here).
pub fn pre_field(m: &mut ee_oracle::Machine, fin: &FieldIn) -> FieldIn {
	crater_coll::field(m); // [b88 D4f] before the switch test: the collision has its own (crater_coll.rs)
	let mut out = *fin;
	if !enabled() {
		return out;
	}
	let level = m.level();
	if let Ok(mut s) = ST.lock() {
		if sync(&mut m.cpu.mem, level, fin.mc.toggle, &mut s) {
			out.mc.toggle = false;
		}
		// The Lock-on and Camera speed rows (camopts section).
		camopts_field(&mut m.cpu.mem, level, fin.buttons, &mut s);
	}
	super::pcctl::field(&mut m.cpu.mem, level, fin.buttons, &ROWS, GTAB);
	cullwarn::sync(&mut m.cpu.mem); // a section change of this field shows the right title at once
	super::pcmods::field(&mut m.cpu.mem, level, fin.buttons);
	out
}

/// Worker, before each field of the front end: once the title's Options page has set the region up (`title_options`), the
/// Graphics rows changed there are applied and remembered as in a level. Until then it writes nothing (a cold boot that
/// never opens Options keeps today's RAM).
pub fn front_field(m: &mut ee_oracle::Machine) {
	if !enabled() || m.rd32(BASE) != MAGIC {
		return;
	}
	if let Ok(mut s) = ST.lock() {
		sync(&mut m.cpu.mem, u32::MAX, false, &mut s);
	}
}

/// Fresh RAM (start, savestate load, cold boot): the options file's values go in.
fn setup(mem: &mut Mem, s: &mut St) {
	if mem.rd32(BASE) == MAGIC {
		return;
	}
	mem.wr32(BASE, MAGIC);
	let (c, t, b) = (s.opts.camera_byte(), super::pcinput::strafe_row(&s.opts), s.opts.buyall_on() as u8);
	mem.wr8(CAM, c);
	mem.wr8(STRAFE, t);
	mem.wr8(BUYALL, b);
	s.last = Some((c, t, b));
	apply(s, c, t, b, false);
	let g = swap_rows(furopt::rows(&s.opts));
	for (a, v) in GROWS.iter().zip(g) {
		mem.wr8(*a, v);
	}
	s.glast = Some(g);
	apply_graphics(s, g, false);
	camopts_setup(mem, s);
}

/// `pre_field` on the memory: true when the F7 press was consumed.
fn sync(mem: &mut Mem, level: u32, toggle: bool, s: &mut St) -> bool {
	setup(mem, s); ui_bridge::drain(mem, s); // the modern screen's changes (ui_bridge.rs), before the Preset row and the GROWS read
	if toggle {
		// Classic <-> the remembered Modern feel (Static or Smooth).
		let c = mem.rd8(CAM);
		let to = if c != 0 { 0 } else if s.opts.camfeel_smooth() { 2 } else { 1 };
		mem.wr8(CAM, to);
		eprintln!("retail: F7: camera {}", ["Classic", "Static", "Smooth"][to as usize]);
	}
	let (c, t, b) = (mem.rd8(CAM).min(2), mem.rd8(STRAFE).min(2), mem.rd8(BUYALL));
	if s.last != Some((c, t, b)) {
		s.last = Some((c, t, b));
		apply(s, c, t, b, true);
	}
	// The Preset row (presets.rs): a chosen preset becomes the rows' bytes before they are read (title page: titlegfx.rs steps it).
	let in_level = level != u32::MAX;
	if in_level { presets::choose(mem, s); } else if titlegfx::active() { presets::choose_title(mem, s); }
	let mut g = GROWS.map(|a| mem.rd8(a));
	g[0] = g[0].min(1);
	// J4: a dead Fur style row keeps its value (the retail item flipped the byte: put it back), whatever pressed it.
	if let Some(last) = s.glast.filter(|l| g[16] != l[16] && deadrows::row_dead(ID_FURSTYLE)) {
		g[16] = last[16];
		mem.wr8(GROWS[16], last[16]);
	}
	rows::step_multi(&mut g, s.glast.as_ref(), |i, v| mem.wr8(GROWS[i], v)); // the rows with more than two values step on from their last value
	if s.glast != Some(g) {
		s.glast = Some(g);
		apply_graphics(s, g, true);
	}
	patch_rows(mem, level);
	patch_graphics(mem, level); achrow::sync_desc(mem, OPT_DESC); // the Achievements row's description says so once the session cheated
	// The title Graphics page's stepper (titlegfx.rs); the Controls page (pcctl.rs) is the pause menu's, its magic outlives a level.
	if !in_level { titlegfx::sync(mem); } else { super::pcctl::sync(mem); super::help_ctl::sync(mem, level); }
	super::pcmods::sync(mem, level);
	if let Some(sharp) = super::pcctl::hud_sharp(mem).filter(|&h| HUD_SHARP.swap(h, Ordering::Relaxed) != h) {
		eprintln!("retail: PC options: HUD {}", if sharp { "Sharp" } else { "Original" });
		s.opts.hud = Some(sharp);
		s.save();
	}
	if super::pcrender::sync(mem, &mut s.opts) | super::pcintro::sync(mem, &mut s.opts) | super::pcskip::sync(mem, &mut s.opts) | super::pcdisp::sync(mem, &mut s.opts) | super::pcinput::sync(mem, &mut s.opts) | super::glyphs::sync(mem, &mut s.opts) | super::pcmetal::sync(mem, &mut s.opts) | super::pcsupp::sync(mem, &mut s.opts) | super::pcmore::sync(mem, &mut s.opts) | super::pcmrefl::sync(&mut s.opts) | mstyle::sync(mem, &mut s.opts) | super::pcmouseinv::sync(mem, &mut s.opts) { s.save(); } // Renderer (pcrender.rs), Skip intro (pcintro.rs), Start skips cutscenes (pcskip.rs), Display rows (pcdisp.rs), Quick Select mouse / Stick dead zone (pcinput.rs); no short circuit
	// Debug mode (Controls -> Debug): the row's byte opens / closes the dev tools and debug keys at once and is remembered (`debug=on`).
	if let (true, Some(on)) = (in_level, super::pcctl::debug_on(mem)) {
		if super::devtools::set_menu(on, true) {
			eprintln!("retail: PC options: Debug mode {}", if on { "On" } else { "Off" });
			s.opts.debug = on.then_some(true);
			s.save();
		}
	}
	if let Some((kbm, pad)) = super::binds::take_changes_kbm() {
		eprintln!("retail: PC options: controls kbm {} gamepad {}", kbm.as_deref().unwrap_or("(default)"), pad.as_deref().unwrap_or("(default)"));
		s.opts.extra_set("kbm", kbm);
		s.opts.extra_set("keys", None); // the old function-per-key line is replaced by `kbm=` (binds.rs / kbm/file.rs convert it on read)
		s.opts.extra_set("pad", None); // the old function-per-button line is replaced by `gamepad=` (kbm/padfile.rs converts it on read)
		s.opts.extra_set("gamepad", pad);
		s.save();
	}
	if in_level { presets::show(mem, s); } // the title page shows its Preset from `detect_now`
	cullwarn::sync(mem); ui_bridge::publish(mem);
	toggle
}

/// A Graphics byte changed (or the region was set up): the renderer follows (`graphics`); a change is remembered.
fn apply_graphics(s: &mut St, g: [u8; 19], changed: bool) {
	GFX.store(pack_gfx(g), Ordering::Relaxed);
	fogopt::set(swap_level(g[13]));
	cloudopt::set(swap_level(g[14]));
	furopt::set(swap_level(g[15]), g[16]);
	fireopt::set(swap_level(g[17]));
	smokeopt::set(swap_level(g[18]));
	texfilter::set(s.opts.texfilter.unwrap_or(true));
	FULLSCREEN.store(g[3] == 1, Ordering::Relaxed);
	if changed {
		let on = |v: u8| if v == 1 { "On" } else { "Off" };
		let lv = |v: u8| pcopts::LEVELS[swap_level(v) as usize];
		let lvc = |v: u8| pcopts::LEVELS_CLASSIC[swap_level(v) as usize];
		eprintln!(
			"retail: PC options: lighting {}, ambient occlusion {}, dynamic shadows {}, display {}, water {}, particles {}, sun rays {}, frame smoothing {}, vegetation {}, culling {}, global illumination {}, waves {}, draw distance {}, volumetric fog {}, volumetric clouds {}, fur {}, fur style {}, fire {}, smoke {}",
			pcopts::LIGHTING[g[0] as usize],
			lv(g[1]),
			lv(g[2]),
			if g[3] == 1 { "Fullscreen" } else { "Windowed" },
			lvc(g[4]),
			lvc(g[5]),
			lv(g[6]),
			on(g[7]),
			["Off", "Moderate", "Lush"][g[8].min(2) as usize],
			if g[9] == 1 { "Off" } else { "On" },
			lv(g[10]),
			if g[11] == 1 { "Off" } else { "On" },
			pcopts::DRAW[pcopts::draw_level(g[12]) as usize],
			fogopt::name(swap_level(g[13])),
			fogopt::name(swap_level(g[14])),
			lv(g[15]),
			["Soft", "Fluffy"][g[16].min(1) as usize],
			lv(g[17]),
			lv(g[18])
		);
		s.opts.set_graphics_rows(swap_rows(g));
		s.save();
	}
}

/// A row byte changed (or the region was set up): the camera hands and the strafe gate follow; a change is remembered.
fn apply(s: &mut St, cam: u8, strafe: u8, buyall: u8, changed: bool) {
	// The Camera row: 0 Classic, 1 Static, 2 Smooth. Static and Smooth are both the Modern camera (every other gate asks only
	// "not Classic"); the feel is modcam's dynamic layer.
	let cam = cam.min(2);
	let (modern, strafe_row, buyall) = (cam != 0, strafe.min(2), buyall == 1);
	BUYALL_ON.store(buyall, Ordering::Relaxed);
	CAM_MODERN.store(modern, Ordering::Relaxed);
	STRAFE_ON.store(strafe_row != super::pcinput::STRAFE_OFF, Ordering::Relaxed);
	super::modcam::shoulder::set(strafe_row == super::pcinput::STRAFE_SHOULDER);
	modcam::set_active(modern);
	modcam::set_smooth(cam != 1);
	if changed {
		eprintln!("retail: PC options: camera {}, strafe aiming {}", ["Classic", "Static", "Smooth"][cam as usize], ["Raised", "Shoulder", "Steady", "Off"][modcam::steady::ui_value(strafe_row, modcam::steady::on()) as usize]);
		s.opts.set_camera_byte(cam);
		super::pcinput::set_strafe_row(&mut s.opts, strafe_row);
		s.opts.buyall = Some(buyall);
		s.save();
	}
}

/// The Camera Options table of `level`, when the retail one is there: builds the seven-row copy and repoints the item to it.
/// Idempotent: a second look finds the copy's address, not the table's. Guards: the level has a row, the item points at the
/// table and the table starts with the retail signature, so another overlay (loading, other level) is never touched.
fn patch_rows(mem: &mut Mem, level: u32) -> bool {
	let Some(&t) = (*crate::retail::disc::pick3(&TABLES, &TABLES_USA, &TABLES_JP)).get(level as usize) else { return false };
	patch_rows_at(mem, t)
}

/// `patch_rows` for the retail table at `t` (a `TABLES` / `TABLES_USA` / `TABLES_JP` entry).
fn patch_rows_at(mem: &mut Mem, t: u32) -> bool {
	patch_rows_on(mem, t, sig(), crate::retail::disc::tid_disc)
}

/// `patch_rows_at` with the disc's signature and its text-id numbering `tid` (PAL id -> the running disc's; Japan: PAL + 1 for
/// the Camera Options texts, `text_ids_jp::to_jp`) given, so tests run it for every disc.
fn patch_rows_on(mem: &mut Mem, t: u32, sig: [u32; 2], tid: impl Fn(u32) -> u32) -> bool {
	if mem.rd32(t + PTR_OFF) != t || mem.rd32(t) != sig[0] || mem.rd32(t + 4) != sig[1] {
		return false;
	}
	// The retail records Left / Right and Up / Down, then the Camera speed row (the retail Slow / Medium / Fast record is replaced
	// by the percent row, camopts section), Mouse speed (mousespeed.rs), Camera, Strafe (Raised / Shoulder / Off), Buy all, Lock-on and Lock-on strength (lockstr.rs), then the zero record: 9 rows + 1 = the 10 records (240 bytes) at `TAB`.
	let mut w: Vec<u32> = (0..12).map(|i| mem.rd32(t + 4 * i)).collect();
	w.extend([mem.rd32(t + 48), CAMSEL, ID_PCT, ID_PCT, 0, 0]);
	w.extend([ID_MOUSE, MOUSESEL, ID_MPCT, ID_MPCT, 0, 0]);
	w.extend([ID_CAMERA, CAM, ID_CLASSIC, ID_STATIC, ID_SMOOTH, 0]);
	w.extend([ID_STRAFE, STRAFE, super::pcinput::ID_RAISED, super::pcinput::ID_SHOULDER, ID_OFF, 0]);
	w.extend([ID_BUYALL, BUYALL, ID_OFF, ID_ON, 0, 0]);
	w.extend([ID_LOCKON, LOCKON, ID_AUTO, ID_ON, ID_OFF, 0]);
	w.extend([ID_LOCKSTR, LOCKSTRSEL, ID_LPCT, ID_LPCT, 0, 0]);
	w.extend([0; 6]);
	for (i, v) in w.iter().enumerate() {
		// The retail records (words 0..=12) are copied as read; the PC rows' retail ids (On / Off) as the disc numbers them.
		mem.wr32(TAB + 4 * i as u32, if i > 12 { tid(*v) } else { *v });
	}
	mem.wr32(t + PTR_OFF, TAB);
	true
}

/// `SIG` as the running disc has it (Japan: the text id's twin, text_ids_jp.rs, and the moved core address).
fn sig() -> [u32; 2] {
	sig_with(crate::retail::disc::tid_disc, crate::retail::disc::va::<u32>)
}

/// `SIG` through a text-id map `tid` and a core-address map `core` (tests: Japan's `to_jp` and its core table).
fn sig_with(tid: impl Fn(u32) -> u32, core: impl Fn(u32) -> u32) -> [u32; 2] {
	[tid(SIG[0]), core(SIG[1])]
}

/// Whether `a` holds the retail Options list records: the seven rows (`OPTIONS_ROWS`), then the zero record.
fn is_options_list(mem: &mut Mem, a: u32) -> bool {
	(0x10_0000..0x200_0000).contains(&a) && OPTIONS_ROWS.iter().enumerate().all(|(i, &id)| crate::retail::disc::tid_pal(mem.rd32(a + 12 * i as u32) & 0xffff) == id) && mem.rd32(a + 12 * 7) == 0
}

/// The Graphics page of `level` (module doc): when the Options list of the running level still reads its retail records, the
/// Graphics row, its description and picture, the page, its header and value items and the row table are (re)built in reserved
/// RAM and the three Options pointers repointed, last, so the game never sees half a page. Every address is found through the
/// Camera Options page of `TABLES` and checked against the retail signatures (Camera Options page id 0x1d whose parent is the
/// Options page id 8; the list, description and picture items by their data), so another overlay is never touched. Idempotent:
/// a patched list points at `OPT_RECS`. Overlay data is initialised by every level load, so the poll patches again after one.
fn patch_graphics(mem: &mut Mem, level: u32) -> bool {
	let Some(&t) = (*crate::retail::disc::pick3(&TABLES, &TABLES_USA, &TABLES_JP)).get(level as usize) else { return false };
	let (cp, val) = (t - 0xe0, t + 0x60);
	let sig = sig();
	if mem.rd32(t) != sig[0] || mem.rd32(t + 4) != sig[1] || mem.rd32(cp + 0x3c) != 0x1d {
		return false;
	}
	let opt = mem.rd32(cp + 0x38);
	if !(0x10_0000..0x200_0000).contains(&opt) || mem.rd32(opt + 0x3c) != 8 {
		return false;
	}
	let items: Vec<u32> = (0..14).map(|k| mem.rd32(opt + 0x44 + 4 * k)).take_while(|&a| (0x10_0000..0x200_0000).contains(&a)).collect();
	let Some(list) = items.iter().copied().find(|&it| {
		let a = mem.rd32(it + 0x34);
		is_options_list(mem, a)
	}) else {
		return false;
	};
	let text = items.iter().copied().find(|&it| {
		let d = mem.rd32(it + 0x34);
		mem.rd32(it + 0x30) == 0x90 && crate::retail::disc::tid_pal(mem.rd32(d + 4 * GRAPHICS_ROW as u32)) == 0x4f39
	});
	let pic = items.iter().copied().find(|&it| mem.rd32(it + 0x34) == 0x20 && mem.rd32(it + 0x38) == 0x93 && mem.rd32(it + 0x3c) == 0x85);
	let cam_items: Vec<u32> = (0..14).map(|k| mem.rd32(cp + 0x44 + 4 * k)).take_while(|&a| (0x10_0000..0x200_0000).contains(&a)).collect();
	let hdr = cam_items.into_iter().find(|&it| crate::retail::disc::tid_pal(mem.rd32(it + 0x34)) == ID_CAMERA_OPTIONS);
	let (Some(text), Some(pic), Some(hdr)) = (text, pic, hdr) else { return false };
	// The pictures: the seven Options ones and, for Graphics, help_ss 5 (the ToC's help_ss records end where options_ss start).
	let src = mem.rd32(pic + 0x30);
	let mut pics: Vec<[u32; 2]> = (0..7).map(|i| [mem.rd32(src.wrapping_add(8 * i)), mem.rd32(src.wrapping_add(8 * i + 4))]).collect();
	let planet = [mem.rd32(src.wrapping_sub(0x10)), mem.rd32(src.wrapping_sub(0xc))];
	if !(0x10_0000..0x200_0000).contains(&src) || pics.iter().chain([&planet]).any(|p| p[1] == 0) {
		return false;
	}
	// Before Quit Game: Graphics (the planet picture), Controls (the Camera row's picture) and, only when a mod is switched on
	// (`load_store`, once per planet load), Mods (Graphics' planet again): `n` rows, each with its record, description and picture.
	let store = super::pcmods::load_store();
	let n = 2 + store.is_some() as usize;
	pics.splice(GRAPHICS_ROW..GRAPHICS_ROW, achrow::with_row([planet, pics[4], planet], n, [planet, planet]));
	let (recs, descs) = (mem.rd32(list + 0x34), mem.rd32(text + 0x34));
	let mut rows: Vec<[u32; 3]> = (0..7).map(|i| [mem.rd32(recs + 12 * i), mem.rd32(recs + 12 * i + 4), mem.rd32(recs + 12 * i + 8)]).collect();
	let new_rows = [[ID_GRAPHICS | 3 << 16, GPAGE, 0], [super::pcctl::ID_CONTROLS | 3 << 16, super::pcctl::PAGE_AT, 0], [super::pcmods::ID_MODS | 3 << 16, super::pcmods::PAGE_AT, 0]];
	rows.splice(GRAPHICS_ROW..GRAPHICS_ROW, achrow::with_row(new_rows, n, [[ID_ACH | 3 << 16, rows[GRAPHICS_ROW][1], 0], quitrow::record(rows[GRAPHICS_ROW][1])]));
	rows.push([0; 3]);
	let mut desc: Vec<u32> = (0..7).map(|i| mem.rd32(descs + 4 * i)).collect();
	desc.splice(GRAPHICS_ROW..GRAPHICS_ROW, achrow::with_row([ID_GRAPHICS_DESC, super::pcctl::ID_DESC, super::pcmods::ID_DESC], n, [ID_ACH_DESC, quitrow::ID_QUITD_DESC]));
	desc.push(0);
	tabrows::add(GRAPHICS_ROW, &mut pics, planet, &mut rows, &mut desc); // Modern style: Display and Game around Graphics
	for (i, r) in rows.iter().enumerate() {
		for (k, w) in r.iter().enumerate() {
			mem.wr32(OPT_RECS + 12 * i as u32 + 4 * k as u32, *w);
		}
	}
	for (i, d) in desc.iter().enumerate() {
		mem.wr32(OPT_DESC + 4 * i as u32, *d);
	}
	for (i, p) in pics.iter().enumerate() {
		mem.wr32(OPT_PICS + 8 * i as u32, p[0]);
		mem.wr32(OPT_PICS + 8 * i as u32 + 4, p[1]);
	}
	// The page: Camera Options' own (14 panel sequences, parent = Options, id 0x1d, items) with our header and value items.
	let copy = |mem: &mut Mem, from: u32, to: u32, len: u32| {
		for o in (0..len).step_by(4) {
			let w = mem.rd32(from + o);
			mem.wr32(to + o, w);
		}
	};
	copy(mem, cp, GPAGE, 0x60);
	for o in (0x60..0x100).step_by(4) {
		mem.wr32(GPAGE + o, 0);
	}
	// The value panel (slot 3) plays the Sound page's slot-3 sequence: its rect (53,127,406,164) holds the 13 rows at a wider
	// pitch than Camera Options' (69,176,381,91), since the item spaces rows at height / (rows + 1) (title_assets.md
	// "Page rect table"). The Sound page is the Options row with text 0x4f22 (type 3, arg = page, parent = Options).
	let mut sound_seq = None;
	if let Some(sound) = rows.iter().find(|r| r[0] == 0x4f22 | 3 << 16).map(|r| r[1]).filter(|&p| (0x10_0000..0x200_0000).contains(&p) && mem.rd32(p + 0x38) == opt) {
		let seq = mem.rd32(sound + 0xc);
		mem.wr32(GPAGE + 0xc, seq);
		// Camera Options now has 7 rows (Camera speed, Lock-on): its own value panel (69,176,381,91) is too short for them (rows
		// 11 px apart overlap), so its value panel plays the Sound page's taller one too (rows 20 px apart).
		mem.wr32(cp + 0xc, seq);
		sound_seq = Some(seq);
	}
	for o in (0x40..0x60).step_by(4) {
		match mem.rd32(GPAGE + o) {
			a if a == hdr => mem.wr32(GPAGE + o, GHDR),
			a if a == val => mem.wr32(GPAGE + o, GVAL),
			_ => {}
		}
	}
	copy(mem, hdr, GHDR, 0x58);
	mem.wr32(GHDR + 0x34, ID_GRAPHICS_HDR);
	copy(mem, val, GVAL, 0x40);
	mem.wr32(GVAL + 0x34, GTAB);
	mem.wr32(GVAL + 0x38, 0);
	mem.wr32(GVAL + 0x3c, 0);
	// 6-word rows {label, byte, value 0, value 1, value 2 or 0, value 3 or 0} and the zero record.
	titlegfx::deactivate(); // the pause page is the one on screen now
	super::pcctl::build_gfx(mem, GTAB, &ROWS, HUD_SHARP.load(Ordering::Relaxed), super::pcrender::wanted_dx12());
	// The Controls page, from the same Camera Options items.
	super::pcctl::build_page(mem, cp, hdr, val, sound_seq);
	// The Mods page (pcmods.rs), likewise, only when its row is in the list.
	if let Some(store) = store {
		super::pcmods::build_page(mem, cp, hdr, val, sound_seq, store);
	}
	mem.wr32(text + 0x34, OPT_DESC);
	mem.wr32(pic + 0x30, OPT_PICS);
	mem.wr32(list + 0x34, OPT_RECS);
	true
}

/// The front end's Options list set-up (11 instructions, boot ELF 0x219ca8 on the PAL title, also in frontbin and on the USA
/// disc): `item+0x34` = the PAL rows Language, Video, Sound, or the NTSC rows Language, Sound, by the region word 0x15ee90.
/// The words that hold addresses (the region word, the two lists) are masked.
const TITLE_CODE: [(u32, u32); 11] = [
	(0x3c02_0000, 0xffff_0000), // lui v0, hi(region)
	(0x8c42_0000, 0xffff_0000), // lw v0, lo(region)(v0)
	(0x5040_0004, !0),          // beql v0, zero, +4
	(0x3c02_0000, 0xffff_0000), // lui v0, hi(lists)
	(0x3c02_0000, 0xffff_0000), // lui v0, hi(lists)
	(0x1000_0002, !0),          // b +2
	(0x2442_0000, 0xffff_0000), // addiu v0, v0, lo(PAL list)
	(0x2442_0000, 0xffff_0000), // addiu v0, v0, lo(NTSC list)
	(0xac82_0034, !0),          // sw v0, 0x34(a0)
	(0x03e0_0008, !0),          // jr ra
	(0x0000_102d, !0),          // move v0, zero
];

/// The Options-list function stays interpreted (the compiled front-end crates l19 / l20 leave it out: recgen_iso.py FE_DROP; hands
/// are only consulted from compiled entries): the Options hook is an oracle host stub on every copy of `TITLE_CODE` in the code
/// range, applied only while RAM still holds that function. Called when the front end starts (title in the boot ELF, frontbin after Quit Game).
pub fn hook_front(m: &mut ee_oracle::Machine) {
	if !enabled() {
		return;
	}
	if super::disc::jp() {
		let done = jp_route(&mut m.cpu.mem, JpRoute::of_disc());
		eprintln!("retail: PC options: Japan title root -> Options page: {done}");
	}
	let ram = &m.cpu.mem.ram;
	let rd = |a: usize| u32::from_le_bytes(ram[a..a + 4].try_into().unwrap());
	let found: Vec<u32> = (0x10_0000..0x40_0000 - 4 * TITLE_CODE.len()).step_by(4).filter(|&a| TITLE_CODE.iter().enumerate().all(|(k, &(v, mask))| rd(a + 4 * k) & mask == v)).map(|a| a as u32).collect();
	for a in found {
		let sig = [0, 1, 2, 3].map(|k| m.rd32(a + 4 * k));
		m.cpu.add_host_stub(a, "title Options list (pcext)", sig, title_options);
		eprintln!("retail: PC options: title Options hook at {a:#x}");
	}
}

/// Japan (SCPS-15037): where the title's route to the Options page lives (`jp_route`). PAL page structs through `va` (JP = PAL +
/// 0x200 in both front-end scopes [C], test `jp_route_addresses`): the root's third button record (PAL 0x1d4600 = [Options 0x4ee7,
/// page 0x1d4708, 0]), the root page, the Options page and the Sound page.
#[derive(Clone, Copy, Debug)]
pub(super) struct JpRoute {
	rec: u32,
	root: u32,
	options: u32,
	sound: u32,
}

impl JpRoute {
	fn of_disc() -> Self {
		use super::disc::va;
		use super::menu_model::addrs::{P_OPTIONS, P_ROOT, P_SOUND};
		JpRoute { rec: va(0x1d4600_u32), root: va(P_ROOT), options: va(P_OPTIONS[0]), sound: va(P_SOUND) }
	}
}

/// The PAL Options text (the root's third row there); Japan numbers it the same (`text_ids_jp::to_jp` identity below 0x4f28) and
/// holds its own Japanese word under it.
const ID_TITLE_OPTIONS: u32 = 0x4ee7;
/// The Language row of the title Options lists (PAL id; Japan's raw 0x4f2c).
const FRONT_LANGUAGE: u32 = 0x4f2b;
/// The Sound page's slot sequences 2..4 under Options (PAL [C]: 0xca, 0xd2, 0xd7; class 0x472). Japan's Sound page, moved to the
/// root, plays 0xd8..0xda, the three sequences its class adds right after PAL's last (0xd7) [I: the table below them is PAL's:
/// Options / Language / Video keep 0xbe..0xcb on JP].
const SOUND_SEQS: [u32; 3] = [0xca, 0xd2, 0xd7];

/// Japan's title root lists New Game, Load Game, Sound: the disc keeps the whole title Options page (0x1d4908: parent root, id
/// 0x2f, its list set-up is the `TITLE_CODE` copy `hook_front` binds) with nothing pointing at it. This gives the root the PAL /
/// USA route: the third record opens Options (label: the disc's own Options text), and the Sound page is Options' child again
/// (parent word +0x38, PAL's fly-in sequences), so `build_title` finds Video and Sound under one parent and adds the PC pages.
/// Checks every word first (retail JP data or this route already set); false = left as it is.
pub(super) fn jp_route(mem: &mut Mem, a: JpRoute) -> bool {
	let ok = |a: u32| (0x10_0000..0x200_0000).contains(&a);
	if ![a.rec, a.root, a.options, a.sound].iter().all(|&x| ok(x)) {
		return false;
	}
	let pages = mem.rd32(a.root + 0x38) == 0 && mem.rd32(a.root + 0x3c) == 0x2e && mem.rd32(a.options + 0x38) == a.root && mem.rd32(a.options + 0x3c) == 0x2f && mem.rd32(a.sound + 0x3c) == 0x20;
	let label = 3 << 16 | super::text_ids_jp::to_jp(ID_TITLE_OPTIONS).unwrap_or(ID_TITLE_OPTIONS);
	let (r0, r1) = (mem.rd32(a.rec), mem.rd32(a.rec + 4));
	let retail = r0 == 3 << 16 | FRONT_SOUND && r1 == a.sound && mem.rd32(a.sound + 0x38) == a.root;
	let set = r0 == label && r1 == a.options && mem.rd32(a.sound + 0x38) == a.options;
	if !pages || !(retail || set) {
		return false;
	}
	// The record's third word is the menu's own (runtime): kept.
	mem.wr32(a.rec, label);
	mem.wr32(a.rec + 4, a.options);
	mem.wr32(a.sound + 0x38, a.options);
	for (k, s) in SOUND_SEQS.iter().enumerate() {
		mem.wr32(a.sound + 8 + 4 * k as u32, *s);
	}
	true
}

/// The title's Options page (host stub on its list set-up, `hook_front`): the retail rows of the disc's region and a Graphics row
/// that opens a copy of the Video Options page reading the Graphics rows (`ROWS`: the bytes of the pause menu's Graphics
/// page), all in reserved RAM. The region is set up first (`setup`), so the rows show the remembered values. The instruction
/// count advances as retail's would (9 instructions with the PAL rows, 8 with the NTSC ones).
fn title_options(c: &mut Cpu) -> bool {
	let item = c.g(4) as u32;
	let Ok(mut s) = ST.lock() else { return false };
	let Some(n) = build_title(&mut c.mem, c.pc, item, &mut s) else { return false };
	c.s(2, 0);
	c.icount += n;
	c.mem.now = c.icount;
	true
}

/// `title_options` on the memory; Some(the instructions retail runs). Every address comes from the function's own code at `pc`
/// (the region word, both row lists) and the Video page the PAL list names, checked against the retail texts, so the same body
/// runs on both discs. None when a check fails: the retail function then runs (no Graphics row). The page's slots, items and
/// row table are rebuilt on every entry to Options, the list records only when the rows changed (their third word is the
/// menu's own).
fn build_title(mem: &mut Mem, pc: u32, item: u32, s: &mut St) -> Option<u64> {
	build_title_on(mem, pc, item, s, super::disc::jp())
}

/// `build_title` on the disc `jp` says (tests pass it). Japan: text ids compared as PAL numbers them (`text_ids_jp::to_pal`: the
/// Video header / row are PAL + 1 there) and no Language row (a one-language disc; its page lists nothing to pick).
fn build_title_on(mem: &mut Mem, pc: u32, item: u32, s: &mut St, jp: bool) -> Option<u64> {
	let pal_id = |id: u32| if jp { super::text_ids_jp::to_pal(id) } else { id };
	let ok = |a: u32| (0x10_0000..0x200_0000).contains(&a);
	let imm = |w: u32| w as u16 as i16 as i32 as u32;
	// lui v0,hi; lw v0,lo(v0) (the region word); ...; lui v0,hi; ...; addiu v0,v0,pal; addiu v0,v0,ntsc.
	let (w0, w1, w3, w6, w7) = (mem.rd32(pc), mem.rd32(pc + 4), mem.rd32(pc + 0xc), mem.rd32(pc + 0x18), mem.rd32(pc + 0x1c));
	let region = ((w0 & 0xffff) << 16).wrapping_add(imm(w1));
	let (pal, ntsc) = (((w3 & 0xffff) << 16).wrapping_add(imm(w6)), ((w3 & 0xffff) << 16).wrapping_add(imm(w7)));
	if !ok(item) || !ok(region) || !ok(pal) || !ok(ntsc) {
		return None;
	}
	let rows = |mem: &mut Mem, a: u32| -> Vec<[u32; 3]> { (0..5).map(|i| [mem.rd32(a + 12 * i), mem.rd32(a + 12 * i + 4), mem.rd32(a + 12 * i + 8)]).take_while(|r| r[0] != 0).collect() };
	let page = |rs: &[[u32; 3]], id: u32| rs.iter().find(|r| r[0] >> 16 == 3 && pal_id(r[0] & 0xffff) == id).map(|r| r[1]).filter(|&p| ok(p));
	let is_pal = mem.rd32(region) != 0;
	let shown = if is_pal { pal } else { ntsc };
	let mut recs = rows(mem, shown);
	if jp {
		recs.retain(|r| pal_id(r[0] & 0xffff) != FRONT_LANGUAGE);
	}
	let (Some(video), Some(sound)) = (page(&rows(mem, pal), FRONT_VIDEO), page(&recs, FRONT_SOUND)) else { return None };
	if recs.len() > 3 || recs.iter().any(|r| r[0] >> 16 != 3) || mem.rd32(video + 0x38) != mem.rd32(sound + 0x38) {
		return None;
	}
	let items: Vec<u32> = (0..14).map(|k| mem.rd32(video + 0x44 + 4 * k)).filter(|&a| ok(a)).collect();
	let hdr = items.iter().copied().find(|&it| pal_id(mem.rd32(it + 0x34)) == FRONT_VIDEO_HDR);
	let val = items.iter().copied().find(|&it| {
		let t = mem.rd32(it + 0x34);
		ok(t) && pal_id(mem.rd32(t)) == FRONT_VIDEO_ROW
	});
	let (Some(hdr), Some(val)) = (hdr, val) else { return None };
	setup(mem, s);
	recs.push([ID_GRAPHICS | 3 << 16, TGPAGE, 0]);
	let seq = mem.rd32(sound + 0xc);
	let trecs = super::pcmods::title_extend(mem, [video, hdr, val], seq, &mut recs, TRECS);
	let same = recs.iter().enumerate().all(|(i, r)| mem.rd32(trecs + 12 * i as u32) == r[0] && mem.rd32(trecs + 12 * i as u32 + 4) == r[1]) && mem.rd32(trecs + 12 * recs.len() as u32) == 0;
	if !same {
		for (i, r) in recs.iter().chain([&[0u32; 3]]).enumerate() {
			for (k, w) in r.iter().enumerate() {
				mem.wr32(trecs + 12 * i as u32 + 4 * k as u32, *w);
			}
		}
	}
	// The page: Video Options' own (slot sequences, parent = Options, id, items) with our header and value items. The value
	// panel (slot 3) plays the Sound page's slot-3 sequence: its rect (47,125,419,164) holds the section stepper and up to 6 rows, Video's holds one.
	copy_words(mem, video, TGPAGE, 0x88);
	for o in (0x88..0x100).step_by(4) {
		mem.wr32(TGPAGE + o, 0);
	}
	mem.wr32(TGPAGE + 0xc, seq);
	for o in (0x40..0x80).step_by(4) {
		match mem.rd32(TGPAGE + o) {
			a if a == hdr => mem.wr32(TGPAGE + o, TGHDR),
			a if a == val => mem.wr32(TGPAGE + o, TGVAL),
			_ => {}
		}
	}
	copy_words(mem, hdr, TGHDR, 0x58);
	mem.wr32(TGHDR + 0x34, ID_GRAPHICS_HDR);
	copy_words(mem, val, TGVAL, 0x40);
	mem.wr32(TGVAL + 0x34, TGTAB);
	mem.wr32(TGVAL + 0x38, 0);
	mem.wr32(TGVAL + 0x3c, 0);
	titlegfx::build(mem); // the stepper and the section's rows (5-word records, the same rows as the pause page)
	mem.wr32(item + 0x34, trecs);
	Some(if is_pal { 9 } else { 8 })
}

/// The title's Graphics page as the mirror draws it (viewer/front_mirror.rs): the stepper and the current section's rows, each
/// with its label and the text id of the value it shows (titlegfx.rs).
pub fn title_rows() -> Vec<(u32, u32)> {
	titlegfx::rows()
}

/// The new texts in `lang` (0 En .. 4 It) as the mirror's strings (font bytes as chars, like the disc's texts).
pub fn texts(lang: usize) -> impl Iterator<Item = (u32, String)> {
	NEW_IDS.iter().enumerate().map(move |(k, &id)| (id, jp_text::pick(lang, jp_text::SLOT, |l| TEXTS[k][l.min(4)].to_vec()).iter().map(|&b| b as char).collect())).chain(std::iter::once(cullwarn::text_item(lang)))
}

/// The text lookup hand: the three new ids get their string for the game's language; every other id goes to `prompts::lookup`
/// (keyboard prompts; it declines with a gamepad, so retail runs).
fn text_hook(c: &mut Cpu) -> bool {
	let id = quitrow::swapped(super::disc::tid_pal(c.g(4) as u32)); // retail's Quit Game texts become the Quit to Desktop ones while that row opened the page (quitrow.rs)
	// The Lock-on / Camera speed rows' texts (camopts section below): own pool, one slot per id.
	if (ID_LOCKON..=ID_LPCT).contains(&id) {
		return camopt_text(c, id);
	}
	let lang = lang_of(&mut c.mem);
	// The Controls page's texts (pcctl.rs): they follow the bindings at every look; the Debug section's ids have a pool of their own.
	if (0x7f40..super::pcctl::ID_LAST).contains(&id) || (super::pcctl::ID_DBG0..super::pcctl::ID_DBG_END).contains(&id) || super::pcdisp::serves(id) {
		let r = super::pcctl::text_hook(c, id, lang);
		if r {
			jp_text::rewrite_v0(c); // [JP] in place, never longer
		}
		return r;
	}
	// The Culling warning in the Graphics title bar (cullwarn.rs).
	if id == cullwarn::ID {
		return cullwarn::text_hook(c, lang);
	}
	// The Mods page's texts (pcmods.rs).
	if (super::pcmods::ID_FIRST..super::pcmods::ID_END).contains(&id) {
		let r = super::pcmods::text_hook(c, id, lang);
		if r {
			jp_text::rewrite_v0(c);
		}
		return r;
	}
	// Not one of ours: the keyboard's button prompts (prompts.rs) or retail's own lookup.
	let Some(k) = NEW_IDS.iter().position(|&n| n == id) else { return super::prompts::lookup(c) };
	let at = pool_slot(k);
	let s = jp_text::pick(lang, if deadrows::value_dead(id) { jp_text::SLOT - 4 } else { jp_text::SLOT }, |l| text_for(k, l)); // [JP] the Japanese on the Japan disc; room for `dim`'s marks
	let s = if deadrows::value_dead(id) { deadrows::dim(&s) } else { s }; // J4: a dead row's value has no arrows
	// Keyboard: key names for the glyphs (slot is 0x40 bytes with the terminator).
	let s = super::prompts::for_device(&s).filter(|t| t.len() < 0x40).unwrap_or(s);
	for (i, b) in s.iter().enumerate() {
		c.mem.wr8(at + i as u32, *b);
	}
	c.mem.wr8(at + s.len() as u32, 0);
	c.s(2, at as u64);
	true
}

/// Cold boots only: remembers Options -> Language. Called each field while the front end runs: the game sets its language word
/// from the console language during the first fields, so the baseline is taken from field 4; a later change is the
/// player's choice.
pub fn watch_language(m: &ee_oracle::Machine, field: u32, in_front: bool) {
	if !enabled() || field < 4 || !in_front {
		return;
	}
	let w = m.rd32(crate::retail::disc::va(LANG_WORD));
	let Ok(mut s) = ST.lock() else { return };
	match s.lang_seen {
		None => s.lang_seen = Some(w),
		Some(p) if p != w => {
			s.lang_seen = Some(w);
			if let Some(l) = Lang::from_word(w) {
				eprintln!("retail: PC options: language {} remembered (field {field})", l.code());
				s.opts.lang = Some(l);
				s.save();
			}
		}
		_ => {}
	}
}

mod camopts;
pub mod deadrows;
mod lockstr;
mod mousespeed;
pub mod renderer_switch;
pub use {camopts::*, lockstr::*, mousespeed::*};

#[cfg(test)]
mod camopts_tests;
#[cfg(test)]
mod gfx_word_tests;

#[cfg(test)]
mod gate_tests;
#[cfg(test)]
mod jp_title_tests;

#[cfg(test)]
mod tests;
