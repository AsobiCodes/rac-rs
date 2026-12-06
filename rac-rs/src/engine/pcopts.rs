//! The PC options file (`<player dir>/pc_options.txt`, next to card.bin): what the player chose in the game's own menus and
//! that the retail memory card does not hold. Plain `key=value` lines, written by the game, never typed by the player:
//!
//! ```text
//! version=1
//! lang=de          en fr de es it   (Options -> Language at the title)
//! camera=modern    modern classic   (Pause -> Options -> Camera Options -> Camera)
//! camfeel=smooth   smooth static    (Pause -> Options -> Camera Options -> Camera, the Modern camera's feel: Smooth = the dynamic camera of
//!                   modcam.rs, Static = the plain Modern camera; absent = smooth, only `static` is written; the row is Classic / Static /
//!                   Smooth, `camera=` keeps meaning Classic or Modern)
//! strafe=on        on off           (Pause -> Options -> Camera Options -> Strafe aiming)
//! buyall=on        on off           (Pause -> Options -> Camera Options -> Buy all ammo: Square at a Gadgetron vendor)
//! lockon=auto      auto on off      (Pause -> Options -> Camera Options -> Lock-on: the strafe aim's red lock circle; auto = on with a
//!                   pad, off with keyboard and mouse)
//! lockon_strength=100  0..100 in steps of 10   (Options -> Camera -> Aiming -> Lock-on strength, in percent: the strafe lock-on
//!                   cone about the crosshair is scaled by it, 100 = the full cone, 0 = no lock; written once the player changes it)
//! metal_reflect=75  0..100 in steps of 5   (Graphics -> Effects -> Metal reflections, in percent: the metal look's reflection strength,
//!                   100 = the full look, 0 = no reflections, highlights stay; default 75 when the key is absent)
//! metal_detail=high high medium low (the Low / Medium / High of Graphics -> Effects -> Metal, with metal=on: the metal floor reflection
//!                   at 1/4, 1/6, 1/8 of the render size; absent = the game's default (R&C1 high); viewer/metal_detail.rs)
//! camspeed=50      10..200 in steps of 10   (Pause -> Options -> Camera Options -> Camera speed, in percent: 50 = retail's Fast; the
//!                   key is only written once the player changes the row, absent = retail's own Slow / Medium / Fast row untouched; stick only)
//! mousespeed=50    10..200 in steps of 10   (Pause -> Options -> Camera Options -> Mouse speed, in percent: the Modern camera's mouse turn;
//!                   50 = the default feel, the key is only written once the player changes the row)
//! keys=cross:KeyK,start:Escape+Enter   (Pause -> Options -> Controls: keyboard keys that differ from the defaults, function:key names; binds.rs)
//! pad=cross:b,circle:a                  (Pause -> Options -> Controls: controller buttons that differ from the defaults; binds.rs)
//! lighting=enhanced   classic enhanced   (Pause -> Options -> Graphics -> Lighting; viewer/post.rs. Older files: original reads
//!                   as classic, modern / experimental as enhanced)
//! ao=high           off low medium high   (Pause -> Options -> Graphics -> Ambient occlusion: with Lighting Enhanced; older files: on = high)
//! shadows=high      off low medium high   (Pause -> Options -> Graphics -> Dynamic shadows: with Lighting Enhanced; older files: on = high)
//! display=fullscreen   windowed fullscreen   (Pause -> Options -> Graphics -> Display mode: borderless on the window's monitor)
//! resolution=1920x1080   WxH   (Options -> Display -> Screen -> Resolution, modern menu only: absent = Desktop (the window as it is);
//!                   windowed = the window's client size, fullscreen = the size the whole frame is drawn at, scaled to the screen; a size
//!                   the monitor cannot show reads as Desktop; no RAM byte; viewer/resolution.rs, rac1/host/handler/display_res.rs)
//! brightness=50     0..100 in steps of 5   (Options -> Display -> Picture -> Brightness, modern menu only: a gamma lift of the game picture
//!                   before the HUD; absent = 50 = today's picture, only other values are written; no RAM byte; viewer/picture_adjust.rs)
//! contrast=50       0..100 in steps of 5   (Options -> Display -> Picture -> Contrast, modern menu only: slope about mid-grey, as above)
//! water=high        classic low medium high   (Pause -> Options -> Graphics -> Water: with Lighting Enhanced; viewer/waterfx.rs; older files: enhanced = high)
//! particles=high    classic low medium high   (Pause -> Options -> Graphics -> Particles: with Lighting Enhanced; older files: enhanced = high)
//! sunrays=high      off low medium high   (Pause -> Options -> Graphics -> Sun rays: with Lighting Enhanced; older files: on = high)
//! smoothing=on      on off           (Pause -> Options -> Graphics -> Frame smoothing; rac1/interp.rs)
//! vegetation=moderate   off moderate lush   (Pause -> Options -> Graphics -> Vegetation: with Lighting Enhanced; viewer/vegfx.rs)
//! culling=on        on off           (Pause -> Options -> Graphics -> Culling: Off draws what the renderer would leave out; viewer/gpu.rs)
//! culling_off=kept  kept (absent)    (the marker of a Culling Off the player chose since v0.4.1: `culling=off` WITHOUT it is a v0.4.0 leftover and
//!                   reads as On (the one-time reset), the next save writes On. `to_text` writes the marker exactly while Culling is Off, so the
//!                   menu's Off (after its warning) keeps it, a preset or On drops it. The game writes the marker itself; the launcher
//!                   never writes it (it keeps an existing line and drops it with `culling=off` when a preset is applied). The value is
//!                   read case-insensitively. `parse` takes the marker out of the unknown keys; `culling_reset` tells `pcext::init` that
//!                   it reset a v0.4.0 Off, so it writes the file once at start.)
//! gi=off            off low medium high   (Pause -> Options -> Graphics -> Global illumination: with Lighting Enhanced; viewer/post.rs)
//! metal=on          on off           (Graphics -> Effects -> Metal: off = Off, on = Low..High with metal_detail; added metal look and the chrome adjustment, with Lighting Enhanced)
//! waves=on          on off           (classic Graphics page -> Waves; the modern Water row sets it, on at Medium / High, since 2026-11-08:
//!                   the sea's geometric waves at Water Medium / High; viewer/waterfx.rs)
//! underwater=on     on off           (launcher only since 2026-11-08, was the modern Underwater look row: off = retail's underwater picture at any
//!                   Water quality (its fog at full strength, no volumetric fog), the water surface keeps it; absent = on; no RAM byte;
//!                   viewer/under_choice.rs)
//! draw=medium       low medium high   (Pause -> Options -> Graphics -> Draw distance, with either Lighting: low = retail's distances and
//!                   PS2 far LODs, medium = 4x farther up to 720 m, high = up to 2 km; viewer/fardraw.rs)
//! clouds=high       classic low medium high   (Pause -> Options -> Graphics -> Effects -> Volumetric clouds: dynamic 3D sky clouds, with Lighting Enhanced; viewer/volclouds.rs)
//! fur=high          off low medium high   (Pause -> Options -> Graphics -> More effects -> Fur: a shader on Ratchet's furry parts, with Lighting Enhanced; a file without the key
//!                   reads as the fur level of the Graphics preset the other rows match, else off: retail/pcext/furopt.rs)
//! furstyle=soft     soft fluffy (Graphics -> More effects -> Fur style: short soft fluff or long fluffy strands; "long" is read as fluffy; not part of a preset)
//! fire=high         off low medium high   (Graphics -> More effects -> Fire: realistic flames and burning buildings, with Lighting Enhanced; viewer/firefx.rs)
//! smoke=high        off low medium high   (Graphics -> More effects -> Smoke: volumetric smoke, with Lighting Enhanced; viewer/volsmoke.rs). A file without the fire / smoke
//!                   key reads like the fur key (retail/pcext/furopt.rs `rows`)
//! snow=high        off low medium high   (Graphics -> Effects -> Snow & sand: footprints and kicked-up powder on snow and sand; engine
//!                   snow_option.rs, viewer/groundfx; an extra key, no key = high)
//! snowdepth=30 snowrefill=90 snowmelt=on meltrefill=180 craters=on cratersize=100 cratersettle=120 sandsettle=12 groundwalkers=on groundpuffs=on
//!                   snowrange=auto cratercoll=on   (the fine knobs of Snow & sand, launcher rows; Game -> Sand craters = cratercoll; engine ground_tune.rs)
//! fog=high         classic low medium high   (Pause -> Options -> Graphics -> Effects -> Fog: volumetric fog and light shafts, with Lighting Enhanced; viewer/volfog.rs)
//! hudpos=corners   corners (4:3 = absent)   (Pause -> Options -> Graphics -> Display -> HUD position: Corners puts the top HUD boxes in the window's corners on
//!                   wide screens, gameplay only; retail/pcdisp.rs, viewer/handler/hud_place.rs; only `corners` is written)
//! hudscale=75      75..150 in steps of 5   (Display -> HUD scale in percent; absent = 100; the key is removed at 100)
//! fps=60           30 60 120 144 off   (Display -> FPS limit: the frame cap with Mailbox / Immediate present, viewer/pace.rs; absent = the display's rate,
//!                   at least 50, as before; RAC_FPS_CAP still wins)
//! renderscale=150  50 75 125 150 200   (Display -> Render scale in percent of the window size; absent = 100; only the value is kept here,
//!                   `pcdisp::render_scale_pct`)
//! upscaler=fsr     off fsr dlss   (Options -> Graphics -> Resolution -> Upscaler, modern menu only: AMD FSR / NVIDIA DLSS draw the game smaller and scale it up;
//!                   old fsr1 = fsr; one this PC cannot run = off; absent = off; viewer/upscale/choice.rs; RAC_UPSCALE still wins; Render scale applies only with off)
//! upscale_q=quality native quality balanced performance   (... -> Upscale quality: 100 / 67 / 59 / 50 % of the window per side; absent = quality)
//! dlss_preset=l     m l k j   (launcher only since 2026-11-08, was the modern DLSS preset row; with upscaler=dlss: the NVIDIA DLSS model in
//!                   every mode; absent / unknown = Auto = K (M before 2026-11-08),
//!                   L at Ultra performance; written only when not Auto; viewer/upscale/dlss_preset.rs; RAC_DLSS_PRESET wins)
//! scene_msaa=4x     4x upscaler_off   (no screen writes it since 2026-11-08; absent = the pack's mode, R&C1 upscaler_off: the scene at
//!                   1 sample while DLSS / FSR was chosen at start-up and can run; applies at the next start; viewer/scene_msaa.rs;
//!                   RAC_SCENE_MSAA wins)
//! framegen=off      off fsr dlss2 dlss3 dlss4   (... -> Frame Generation; lane fglive: offers only the running Upscaler's maker (DLSS -> dlss2..4,
//!                   FSR -> fsr; dimmed with the Upscaler off), in force while it fits the Upscaler (else paused, the key unchanged); live within
//!                   the maker the run started with, another maker after a restart; viewer/fgen/choice.rs + follow.rs; RAC_FG still wins)
//! hud=sharp         sharp original   (the HUD and menus drawn again at the window's resolution, no new art; original = the 512-wide picture;
//!                   gscap/draw/gpu.rs, gpu.wgsl k_hd; Pause -> Options -> Graphics -> Picture -> HUD, applied at once; only on windows at least
//!                   896 px tall (gscap.rs HD_MIN_PX_PER_ROW); RAC_HUD=original forces Original)
//! renderer=vulkan   vulkan dx12     (Pause -> Options -> Graphics -> Screen -> Renderer: which graphics API the window uses, read before the window opens, so a
//!                   change applies after a restart; missing = vulkan; WGPU_BACKEND still overrides; an outside launcher writes the same key;
//!                   viewer/gpu/renderer.rs)
//! intro=play       play skip        (Pause -> Options -> Graphics -> System -> Skip intro: skip ends the boot logo movie at once; play = retail's, the default; pcintro.rs)
//! skipcut=on       on off           (Pause -> Options -> Graphics -> System -> Start skips cutscenes: on (the default) = a plain Start (Enter / Esc, the
//!                   controller's Start) ends a movie, a scene or a ship flight on both discs; off = retail's rule (Start alone only in Veldin, in
//!                   the New Game intro, in New Game+ and after the game is beaten, otherwise with L1 + R1 + L2 + R2 held); pcskip.rs)
//! gscap_gpu=auto   auto off         (the GPU capture of the HUD, gscap_guard.rs: auto = on where the GPU supports it, off = the CPU capture (Original HUD);
//!                   a start that froze while the GPU capture opened writes `off` itself, with `gscap_gpu_note` (what happened) and `gscap_gpu_froze`
//!                   (the game version): a newer game version tries `auto` again once; the player or an outside launcher sets it back to `auto`)
//! debug=off        off on           (Pause -> Options -> Controls -> Debug -> Debug mode: On switches the test keys of retail/devtools.rs (F1 planet
//!                   list / warp, F2 free camera) and retail/debugkeys.rs (F5 immortality, F6 infinite ammo, F8 +10000 bolts, F3 draw distance A/B)
//!                   on; only `on` is written, the env switches RAC_DEV_TOOLS / RAC_DEBUG_KEYS still force them on)
//! ```
//!
//! A missing file, a missing key or a value that cannot be read gives that key's default (camera modern, strafe on, language
//! not chosen yet = the console language of the cold boot, lighting classic = the retail picture, ambient occlusion,
//! dynamic shadows, water, particles and sun rays high (the full Enhanced picture) and vegetation moderate for when the player picks
//! Lighting Enhanced, global illumination off, display windowed, draw distance medium). The six quality rows hold a level 0..3 (off / classic, low, medium, high). Keys this build does not know are kept when the file is rewritten.
//! The file is written to a temporary name and renamed, so a crash never leaves half a file.
use std::path::{Path, PathBuf};

/// The PC option globals (the pcdisp rows, the pcskip row) are process-wide atomics that `pcctl::build_gfx` copies into the menu bytes
/// and `rscale` reads. A test that sets one, or reads one together with code that sets it, holds this guard for its whole body.
/// One lock for all of them (`pcext`'s tests use the same one as `SERIAL`): the PC menu statics (`pcinput`, `titlegfx`'s
/// `presets::TITLE_LAST`, `HUD_SHARP`, ...) are shared by every test that runs `pcext::sync`, so a test holds it for its whole body
/// and never takes it twice.
#[cfg(any(test, feature = "test-api"))]
pub static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
#[cfg(any(test, feature = "test-api"))]
pub fn globals_guard() -> std::sync::MutexGuard<'static, ()> {
	TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// The language of a setup that wrote `lang=` into generated/play.cfg (`main::launch_args`, the no-argument start; today's setup writes
/// none): the cold-boot language only while the player has not picked one. Set once, before any thread starts.
static SETUP_LANG: std::sync::OnceLock<Lang> = std::sync::OnceLock::new();

pub fn set_setup_lang(l: Lang) {
	let _ = SETUP_LANG.set(l);
}

/// The language a cold boot starts in (`pcext::init`), with where it came from: the player's choice (`lang=` here: Options -> Language
/// at the title, or the launcher), else the setup's, else None = the console default (English). None too when `free` is false: not a
/// cold boot, or COLD_LANG forces one (tests and tools; `ee_oracle::cold` reads it).
pub fn cold_lang(free: bool, remembered: Option<Lang>) -> Option<(Lang, &'static str)> {
	cold_lang_from(free, remembered, SETUP_LANG.get().copied())
}

fn cold_lang_from(free: bool, remembered: Option<Lang>, setup: Option<Lang>) -> Option<(Lang, &'static str)> {
	if !free {
		return None;
	}
	remembered.map(|l| (l, "remembered")).or_else(|| setup.map(|l| (l, "setup")))
}

/// The five languages of the PAL disc.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
	En,
	Fr,
	De,
	Es,
	It,
}

impl Lang {
	pub const ALL: [Lang; 5] = [Lang::En, Lang::Fr, Lang::De, Lang::Es, Lang::It];

	pub fn code(self) -> &'static str {
		["en", "fr", "de", "es", "it"][self as usize]
	}

	pub fn from_code(s: &str) -> Option<Lang> {
		Lang::ALL.into_iter().find(|l| l.code() == s.trim().to_ascii_lowercase())
	}

	/// The PS2 console's OSD language number a cold boot reports (`ee_oracle::cold::set_language`): English 1, French 2, Spanish 3,
	/// German 4, Italian 5.
	pub fn osd(self) -> u32 {
		[1, 2, 4, 3, 5][self as usize]
	}

	/// The game's own language word (0x15ed88): English 0, French 2, German 3, Spanish 4, Italian 5 (the value Options -> Language
	/// stores; the OSD numbers map 1 -> 0, 2 -> 2, 3 -> 4, 4 -> 3, 5 -> 5).
	pub fn word(self) -> u32 {
		[0, 2, 3, 4, 5][self as usize]
	}

	pub fn from_word(w: u32) -> Option<Lang> {
		Lang::ALL.into_iter().find(|l| l.word() == w)
	}
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PcOptions {
	/// None: not chosen yet.
	pub lang: Option<Lang>,
	/// Some(true) = Modern, Some(false) = Classic; None: never changed (the default applies).
	pub camera: Option<bool>,
	/// Camera Options -> Camera, the Modern camera's feel: Some(true) = Smooth, Some(false) = Static; None: never changed (Smooth).
	pub camfeel: Option<bool>,
	/// Some(true) = On; None: never changed.
	pub strafe: Option<bool>,
	/// Some(true) = On (Square buys all ammo at a vendor); None: never changed.
	pub buyall: Option<bool>,
	/// Camera Options -> Lock-on: Some(0 Auto, 1 On, 2 Off); None: never changed (Auto).
	pub lockon: Option<u8>,
	/// Camera -> Aiming -> Lock-on strength in percent: Some(0..=100, steps of 10); None: never changed (100, the full cone).
	pub lockon_strength: Option<u8>,
	/// Graphics -> Effects -> Metal reflections in percent: Some(0..=100, steps of 5); None: never changed (75).
	pub metal_reflect: Option<u8>,
	/// Camera Options -> Camera speed in percent: Some(10..=200, steps of 10; 50 = retail's Fast); None: never changed (retail's own
	/// Slow / Medium / Fast row decides).
	pub camspeed: Option<u8>,
	/// Camera Options -> Mouse speed in percent (same grid as `camspeed`; 50 = the default mouse feel); None: never changed (50).
	pub mousespeed: Option<u8>,
	/// Graphics -> Lighting: 0 Classic (the retail picture), 1 Enhanced; None: never changed (Classic).
	pub lighting: Option<u8>,
	/// Graphics -> Ambient occlusion: Some(0 Off, 1 Low, 2 Medium, 3 High); None: never changed (High).
	pub ao: Option<u8>,
	/// Graphics -> Dynamic shadows: Some(0 Off, 1 Low, 2 Medium, 3 High); None: never changed (High).
	pub shadows: Option<u8>,
	/// Graphics -> Display mode: Some(true) = Fullscreen; None: never changed (Windowed).
	pub fullscreen: Option<bool>,
	/// Graphics -> Water: Some(0 Classic, 1 Low, 2 Medium, 3 High); None: never changed (High).
	pub water: Option<u8>,
	/// Graphics -> Particles: Some(0 Classic, 1 Low, 2 Medium, 3 High); None: never changed (High).
	pub particles: Option<u8>,
	/// Graphics -> Sun rays: Some(0 Off, 1 Low, 2 Medium, 3 High); None: never changed (High).
	pub sun_rays: Option<u8>,
	/// Graphics -> Frame smoothing: Some(true) = On; None: never changed (On).
	pub smoothing: Option<bool>,
	/// Graphics -> Vegetation: Some(0) Off, 1 Moderate, 2 Lush; None: never changed (Moderate).
	pub vegetation: Option<u8>,
	/// Graphics -> Culling: Some(true) = On; None: never changed (On).
	pub culling: Option<bool>,
	/// Graphics -> Global illumination: Some(0 Off, 1 Low, 2 Medium, 3 High); None: never changed (Off).
	pub gi: Option<u8>,
	/// Graphics -> Waves: Some(true) = On; None: never changed (On).
	pub waves: Option<bool>,
	/// Graphics -> Draw distance: Some(0 Low = retail, 1 Medium, 2 High); None: never changed (Medium).
	pub draw: Option<u8>,
	/// Graphics -> Fog (volumetric fog, viewer/volfog.rs): Some(0 Classic, 1 Low, 2 Medium, 3 High); None: never changed (High, shown with Lighting Enhanced).
	pub fog: Option<u8>,
	/// Graphics -> Volumetric clouds (viewer/volclouds.rs): Some(0 Classic, 1 Low, 2 Medium, 3 High); None: never changed (High, shown with Lighting Enhanced).
	pub clouds: Option<u8>,
	/// Graphics -> Fur (Ratchet's fur shader): Some(0 Off, 1 Low, 2 Medium, 3 High); None: never set (the pack decides: the preset the other rows match, else Off; `graphics_rows` says High).
	pub fur: Option<u8>,
	/// Graphics -> Fur style: Some(true) = Fluffy, Some(false) = Soft; None: Soft.
	pub furstyle: Option<bool>,
	/// Graphics -> Fire (realistic flames, viewer/firefx.rs): Some(0 Off, 1 Low, 2 Medium, 3 High); None: never set (the pack decides like for `fur`; `graphics_rows` says High).
	pub fire: Option<u8>,
	/// Graphics -> Smoke (volumetric smoke, viewer/volsmoke.rs): the same numbering and rule as `fire`.
	pub smoke: Option<u8>,
	/// Smooth texture detail transitions with Lighting Enhanced (default true); classic keeps retail mip selection.
	pub texfilter: Option<bool>,
	/// HUD: Some(true) = Sharp (the HUD drawn again at the window's resolution, gscap/draw/gpu.rs), Some(false) = Original; None: Sharp.
	pub hud: Option<bool>,
	/// Graphics -> Screen -> Renderer: Some(true) = DirectX 12, Some(false) = Vulkan; None: Vulkan (the key says `vulkan` or `dx12`).
	pub renderer: Option<bool>,
	/// `intro=play|skip` (Some(true) = skip the boot logo movie; pcintro.rs).
	pub intro: Option<bool>,
	/// `skipcut=on|off` (Some(true) = a plain Start skips cutscenes; pcskip.rs). None = on.
	pub skipcut: Option<bool>,
	/// The GPU capture of the HUD (`gscap_guard.rs`): Some(false) = off (the player's choice or the start-up guard's), Some(true) / None = auto.
	pub gscap_gpu: Option<bool>,
	/// `gscap_gpu_note`: what the guard saw ("(auto: start on <adapter> froze <date>)"); `gscap_gpu_froze`: the game version that froze.
	pub gscap_note: Option<String>,
	pub gscap_froze: Option<String>,
	/// Debug mode (Controls -> Debug): Some(true) = On; None: Off. Only `debug=on` is written.
	pub debug: Option<bool>,
	/// `parse` read a v0.4.0 `culling=off` without the marker as On: the file still says Off until it is written (`pcext::init`).
	pub culling_reset: bool,
	/// Lines this build does not know, kept verbatim on rewrite.
	extra: Vec<(String, String)>,
}

/// The Lighting values as the file writes them (index = the Graphics page's value byte).
pub const LIGHTING: [&str; 2] = ["classic", "enhanced"];

/// A stored Lighting value: the names above, plus the first test build's (original = classic, modern / experimental = enhanced).
fn lighting_value(v: &str) -> Option<u8> {
	match v.trim().to_ascii_lowercase().as_str() {
		"classic" | "original" => Some(0),
		"enhanced" | "modern" | "experimental" => Some(1),
		_ => None,
	}
}

fn vegetation_value(v: &str) -> Option<u8> {
	match v.trim().to_ascii_lowercase().as_str() {
		"off" => Some(0),
		"moderate" => Some(1),
		"lush" => Some(2),
		_ => None,
	}
}

/// The quality level names of the five effect rows (index = the row byte; 0 is Off, or Classic for Water and Particles).
pub const LEVELS: [&str; 4] = ["off", "low", "medium", "high"];
pub const LEVELS_CLASSIC: [&str; 4] = ["classic", "low", "medium", "high"];
/// The Draw distance levels as the file writes them (index = the level: 0 Low = retail, 1 Medium, 2 High).
pub const DRAW: [&str; 3] = ["low", "medium", "high"];

/// The Graphics page's Draw distance byte of a level and back: the byte order is Medium, High, Low, so a new player's zero byte
/// is Medium (the default) and the menu still cycles Low -> Medium -> High -> Low.
pub const fn draw_byte(level: u8) -> u8 {
	let l = if level > 2 { 2 } else { level };
	(l + 2) % 3
}
pub const fn draw_level(byte: u8) -> u8 {
	let b = if byte > 2 { 2 } else { byte };
	(b + 1) % 3
}

fn draw_value(v: &str) -> Option<u8> {
	DRAW.iter().position(|d| v.trim().eq_ignore_ascii_case(d)).map(|l| l as u8)
}

/// A stored quality level: 0 off / classic, 1 low, 2 medium, 3 high. The older files' on / enhanced (and true, 1, yes) mean the
/// full picture, high; their off / classic mean 0.
fn level_value(v: &str) -> Option<u8> {
	match v.trim().to_ascii_lowercase().as_str() {
		"off" | "classic" | "false" | "0" | "no" => Some(0),
		"low" => Some(1),
		"medium" => Some(2),
		"high" | "on" | "enhanced" | "true" | "1" | "yes" => Some(3),
		_ => None,
	}
}

/// The Lock-on values as the file writes them (index = the row byte: 0 Auto, 1 On, 2 Off).
pub const LOCKON: [&str; 3] = ["auto", "on", "off"];

fn lockon_value(v: &str) -> Option<u8> {
	LOCKON.iter().position(|d| v.trim().eq_ignore_ascii_case(d)).map(|l| l as u8)
}

/// A Lock-on strength percent snapped to its row's grid: nearest multiple of 10, at most 100.
pub fn snap_lockstr(p: u8) -> u8 {
	((p as u16 + 5) / 10 * 10).min(100) as u8
}

/// A stored Lock-on strength: an integer percent (a trailing % is accepted), snapped; unreadable values give None.
fn lockstr_value(v: &str) -> Option<u8> {
	let n: u32 = v.trim().trim_end_matches('%').trim().parse().ok()?;
	Some(snap_lockstr(n.min(255) as u8))
}

/// A Metal reflections percent snapped to its row's grid: nearest multiple of 5, at most 100.
pub fn snap_metal_refl(p: u8) -> u8 {
	((p as u16 + 2) / 5 * 5).min(100) as u8
}

/// A stored Metal reflections percent: an integer (a trailing % is accepted), snapped; unreadable values give None (= the default).
fn metal_refl_value(v: &str) -> Option<u8> {
	let n: u32 = v.trim().trim_end_matches('%').trim().parse().ok()?;
	Some(snap_metal_refl(n.min(255) as u8))
}

/// The camera speed range of the row, in percent (50 = retail's Fast).
pub const CAMSPEED_MIN: u8 = 10;
pub const CAMSPEED_MAX: u8 = 200;
pub const CAMSPEED_STEP: u8 = 10;

/// A camera speed percent snapped to the row's grid: nearest multiple of 10 inside 10..=200.
pub fn snap_camspeed(p: u8) -> u8 {
	((p as u16 + 5) / 10 * 10).clamp(CAMSPEED_MIN as u16, CAMSPEED_MAX as u16) as u8
}

/// A stored camera speed: an integer percent (a trailing % is accepted), snapped to the grid; unreadable values give None.
fn camspeed_value(v: &str) -> Option<u8> {
	let n: u32 = v.trim().trim_end_matches('%').trim().parse().ok()?;
	Some(snap_camspeed(n.min(255) as u8))
}

fn flag(v: &str, yes: &str, no: &str) -> Option<bool> {
	let v = v.trim().to_ascii_lowercase();
	match v.as_str() {
		x if x == yes || x == "true" || x == "1" || x == "yes" => Some(true),
		x if x == no || x == "false" || x == "0" || x == "no" => Some(false),
		_ => None,
	}
}

// ---- Display rows (moved from rac1/retail/pcdisp.rs as a pure move, R&C2 parity wave 1: R&C2 reads the same keys) --------------

/// The HUD scale range in percent (default 100).
pub const HUD_MIN: u8 = 75;
pub const HUD_MAX: u8 = 150;
pub const HUD_STEP: u8 = 5;
/// FPS limit values: 0 = the display's refresh rate (today's default), `u32::MAX` = Off (uncapped).
pub const FPS_LIST: [u32; 6] = [0, 30, 60, 120, 144, u32::MAX];
/// Render scale values in percent.
pub const RS_LIST: [u8; 6] = [50, 75, 100, 125, 150, 200];

/// A HUD scale from the file: the nearest step of 5 inside 75..=150.
pub fn snap_hud(v: u32) -> u8 {
	let v = v.clamp(HUD_MIN as u32, HUD_MAX as u32);
	((v + HUD_STEP as u32 / 2) / HUD_STEP as u32 * HUD_STEP as u32).clamp(HUD_MIN as u32, HUD_MAX as u32) as u8
}

/// The FPS limit of a file value: `display`, `off` or a number (the nearest listed limit); anything else = the display's rate.
pub fn parse_fps(s: &str) -> u32 {
	match s.trim().to_ascii_lowercase().as_str() {
		"off" => u32::MAX,
		t => t.parse::<u32>().ok().filter(|&n| n > 0).map_or(0, |n| FPS_LIST[1..5].iter().copied().min_by_key(|&l| l.abs_diff(n)).unwrap_or(0)),
	}
}

/// A render scale from the file: the nearest listed value, 100 when it is not a number.
pub fn parse_rscale(s: &str) -> u8 {
	s.trim().trim_end_matches('%').parse::<u32>().map_or(100, |n| RS_LIST.iter().copied().min_by_key(|&l| (l as u32).abs_diff(n)).unwrap_or(100))
}

impl PcOptions {
	/// The FPS limit row of the file (`fps=`): 0 = the display's refresh rate (no key), `u32::MAX` = Off, else Hz (`parse_fps`).
	pub fn fps_limit(&self) -> u32 {
		self.extra_get("fps").map_or(0, parse_fps)
	}

	/// The Render scale row of the file (`renderscale=`) in percent, 100 without the key (`parse_rscale`).
	pub fn render_scale(&self) -> u32 {
		self.extra_get("renderscale").map_or(100, parse_rscale) as u32
	}
}

impl PcOptions {
	pub const fn new() -> PcOptions {
		PcOptions { lang: None, camera: None, camfeel: None, strafe: None, buyall: None, lockon: None, lockon_strength: None, metal_reflect: None, camspeed: None, mousespeed: None, lighting: None, ao: None, shadows: None, fullscreen: None, water: None, particles: None, sun_rays: None, smoothing: None, vegetation: None, culling: None, gi: None, waves: None, draw: None, fog: None, clouds: None, fur: None, furstyle: None, fire: None, smoke: None, texfilter: None, hud: None, renderer: None, intro: None, skipcut: None, gscap_gpu: None, gscap_note: None, gscap_froze: None, debug: None, culling_reset: false, extra: Vec::new() }
	}

	/// Lock-on with the default: Auto (0).
	pub fn lockon_mode(&self) -> u8 {
		self.lockon.unwrap_or(0).min(2)
	}

	/// Lock-on strength with the default: 100 (the full cone).
	pub fn lockon_strength_pct(&self) -> u8 {
		self.lockon_strength.map_or(100, snap_lockstr)
	}

	/// Metal reflections with the default: 75.
	pub fn metal_reflect_pct(&self) -> u8 {
		self.metal_reflect.map_or(75, snap_metal_refl)
	}

	/// Debug mode with the default: Off.
	pub fn debug_on(&self) -> bool {
		self.debug.unwrap_or(false)
	}

	/// The Renderer row with the default: Vulkan (false); true = DirectX 12.
	/// `intro=skip`: the boot logo movie ends at once (missing = play, retail's).
	pub fn intro_skip(&self) -> bool {
		self.intro.unwrap_or(false)
	}

	/// `skipcut=off`: retail's skip rule for movies, scenes and flights (missing = on: a plain Start skips them).
	pub fn skipcut_on(&self) -> bool {
		self.skipcut.unwrap_or(true)
	}

	pub fn renderer_dx12(&self) -> bool {
		self.renderer.unwrap_or(false)
	}

	/// The HUD row with the default: Sharp.
	pub fn hud_sharp(&self) -> bool {
		self.hud.unwrap_or(true)
	}

	/// Lighting with the default: Classic (0).
	pub fn lighting_or_default(&self) -> u8 {
		self.lighting.unwrap_or(0).min(1)
	}

	/// Ambient occlusion with the default: High (3).
	pub fn ao_level(&self) -> u8 {
		self.ao.unwrap_or(3).min(3)
	}

	/// Dynamic shadows with the default: High (3).
	pub fn shadows_level(&self) -> u8 {
		self.shadows.unwrap_or(3).min(3)
	}

	/// The Graphics page's row bytes (retail/pcext.rs `GROWS` order: lighting, ambient occlusion, dynamic shadows, display mode,
	/// water, particles, sun rays, frame smoothing, vegetation, culling: 0 On, 1 Off, global illumination, waves: 0 On, 1 Off, draw
	/// distance: `draw_byte`) with the defaults.
	pub fn graphics_rows(&self) -> [u8; 19] {
		[
			self.lighting_or_default(),
			self.ao_level(),
			self.shadows_level(),
			self.fullscreen_on() as u8,
			self.water.unwrap_or(3).min(3),
			self.particles.unwrap_or(3).min(3),
			self.sun_rays.unwrap_or(3).min(3),
			self.smoothing.unwrap_or(true) as u8,
			self.vegetation.unwrap_or(1),
			!self.culling.unwrap_or(true) as u8,
			self.gi.unwrap_or(0).min(3),
			!self.waves.unwrap_or(true) as u8,
			draw_byte(self.draw.unwrap_or(1)),
			self.fog.unwrap_or(3).min(3),
			self.clouds.unwrap_or(3).min(3),
			self.fur.unwrap_or(3).min(3),
			self.furstyle.unwrap_or(false) as u8,
			self.fire.unwrap_or(3).min(3),
			self.smoke.unwrap_or(3).min(3),
		]
	}

	/// The player chose `g` (`graphics_rows` order): every Graphics key is written.
	pub fn set_graphics_rows(&mut self, g: [u8; 19]) {
		self.lighting = Some(g[0].min(1));
		self.ao = Some(g[1].min(3));
		self.shadows = Some(g[2].min(3));
		self.fullscreen = Some(g[3] == 1);
		self.water = Some(g[4].min(3));
		self.particles = Some(g[5].min(3));
		self.sun_rays = Some(g[6].min(3));
		self.smoothing = Some(g[7] == 1);
		self.vegetation = Some(g[8].min(2));
		self.culling = Some(g[9] != 1);
		self.gi = Some(g[10].min(3));
		self.waves = Some(g[11] != 1);
		self.draw = Some(draw_level(g[12]));
		self.fog = Some(g[13].min(3));
		self.clouds = Some(g[14].min(3));
		self.fur = Some(g[15].min(3));
		self.furstyle = Some(g[16] == 1);
		self.fire = Some(g[17].min(3));
		self.smoke = Some(g[18].min(3));
	}

	/// The value of a key this file type does not model itself (`keys`, `pad`: binds.rs).
	pub fn extra_get(&self, key: &str) -> Option<&str> {
		self.extra.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
	}

	/// Sets (Some) or removes (None) such a key; it is written with the other unknown keys.
	pub fn extra_set(&mut self, key: &str, value: Option<String>) {
		self.extra.retain(|(k, _)| k != key);
		if let Some(v) = value {
			self.extra.push((key.to_string(), v));
		}
	}

	/// Display mode with the default: Windowed (false).
	pub fn fullscreen_on(&self) -> bool {
		self.fullscreen.unwrap_or(false)
	}

	/// Camera style with the default: Modern.
	pub fn camera_modern(&self) -> bool {
		self.camera.unwrap_or(true)
	}

	/// The Modern camera's feel with the default: Smooth (true), Static (false).
	pub fn camfeel_smooth(&self) -> bool {
		self.camfeel.unwrap_or(true)
	}

	/// The Camera row's byte: 0 Classic, 1 Static, 2 Smooth.
	pub fn camera_byte(&self) -> u8 {
		match (self.camera_modern(), self.camfeel_smooth()) {
			(false, _) => 0,
			(true, false) => 1,
			(true, true) => 2,
		}
	}

	/// The player chose the Camera row's byte `b` (0 Classic, 1 Static, 2 Smooth): Classic keeps the remembered feel (F7 flips between
	/// Classic and it); the feel is only remembered as Static (Smooth is the default and leaves no key).
	pub fn set_camera_byte(&mut self, b: u8) {
		self.camera = Some(b != 0);
		if b != 0 {
			self.camfeel = (b < 2).then_some(false);
		}
	}

	/// Buy all ammo with the default: On.
	pub fn buyall_on(&self) -> bool {
		self.buyall.unwrap_or(true)
	}

	/// Strafe aiming with the default: On.
	pub fn strafe_on(&self) -> bool {
		self.strafe.unwrap_or(true)
	}

	/// Reads the text of a file: tolerant, never fails.
	pub fn parse(text: &str) -> PcOptions {
		let mut o = PcOptions::default();
		for line in text.lines() {
			let line = line.trim_start_matches('\u{feff}').trim();
			let Some((k, v)) = line.split_once('=') else { continue };
			let (k, v) = (k.trim().to_ascii_lowercase(), v.trim());
			match k.as_str() {
				"version" => {}
				"lang" => o.lang = Lang::from_code(v),
				"camera" => o.camera = flag(v, "modern", "classic"),
				"camfeel" => o.camfeel = flag(v, "smooth", "static"),
				"strafe" => o.strafe = flag(v, "on", "off"),
				"buyall" => o.buyall = flag(v, "on", "off"),
				"lockon" => o.lockon = lockon_value(v),
				"lockon_strength" => o.lockon_strength = lockstr_value(v),
				"metal_reflect" => o.metal_reflect = metal_refl_value(v),
				"camspeed" => o.camspeed = camspeed_value(v),
				"mousespeed" => o.mousespeed = camspeed_value(v),
				"lighting" => o.lighting = lighting_value(v),
				"ao" => o.ao = level_value(v),
				"shadows" => o.shadows = level_value(v),
				"display" => o.fullscreen = flag(v, "fullscreen", "windowed"),
				"water" => o.water = level_value(v),
				"particles" => o.particles = level_value(v),
				"sunrays" => o.sun_rays = level_value(v),
				"smoothing" => o.smoothing = flag(v, "on", "off"),
				"vegetation" => o.vegetation = vegetation_value(v),
				"culling" => o.culling = flag(v, "on", "off"),
				"gi" => o.gi = level_value(v),
				"waves" => o.waves = flag(v, "on", "off"),
				"draw" => o.draw = draw_value(v),
				"fog" => o.fog = level_value(v),
				"clouds" => o.clouds = level_value(v),
				"fur" => o.fur = level_value(v),
				"fire" => o.fire = level_value(v),
				"smoke" => o.smoke = level_value(v),
				"furstyle" => o.furstyle = if v.trim().eq_ignore_ascii_case("long") { Some(true) } else { flag(v, "fluffy", "soft") },
				"texfilter" => o.texfilter = flag(v, "smooth", "classic"),
				"hud" => o.hud = flag(v, "sharp", "original"),
				"renderer" => o.renderer = flag(v, "dx12", "vulkan"),
				"intro" => o.intro = flag(v, "skip", "play"),
				"skipcut" => o.skipcut = flag(v, "on", "off"),
				"gscap_gpu" => o.gscap_gpu = flag(v, "auto", "off"),
				"gscap_gpu_note" => o.gscap_note = Some(v.to_string()).filter(|v| !v.is_empty()),
				"gscap_gpu_froze" => o.gscap_froze = Some(v.to_string()).filter(|v| !v.is_empty()),
				"debug" => o.debug = flag(v, "on", "off"),
				_ if !k.is_empty() && !k.starts_with('#') => {
					o.extra.retain(|(e, _)| *e != k);
					o.extra.push((k, v.to_string()));
				}
				_ => {}
			}
		}
		// The Culling reset of v0.4.1: an Off without the marker is a v0.4.0 file's, it reads On (the next save writes On).
		let kept = o.extra_get("culling_off").is_some_and(|v| v.eq_ignore_ascii_case("kept"));
		o.extra_set("culling_off", None);
		if o.culling == Some(false) && !kept {
			o.culling = Some(true);
			o.culling_reset = true;
		}
		o
	}

	/// The file text: only the keys the player has set, plus the unknown ones.
	pub fn to_text(&self) -> String {
		let mut s = String::from("version=1\n");
		if let Some(l) = self.lang {
			s += &format!("lang={}\n", l.code());
		}
		if let Some(c) = self.camera {
			s += &format!("camera={}\n", if c { "modern" } else { "classic" });
		}
		// Smooth is the default: only Static is written.
		if self.camfeel == Some(false) {
			s += "camfeel=static\n";
		}
		if let Some(t) = self.strafe {
			s += &format!("strafe={}\n", if t { "on" } else { "off" });
		}
		if let Some(t) = self.buyall {
			s += &format!("buyall={}\n", if t { "on" } else { "off" });
		}
		if let Some(l) = self.lockon {
			s += &format!("lockon={}\n", LOCKON[(l as usize).min(LOCKON.len() - 1)]);
		}
		if let Some(p) = self.lockon_strength {
			s += &format!("lockon_strength={}\n", snap_lockstr(p));
		}
		if let Some(p) = self.metal_reflect {
			s += &format!("metal_reflect={}\n", snap_metal_refl(p));
		}
		if let Some(p) = self.camspeed {
			s += &format!("camspeed={}\n", snap_camspeed(p));
		}
		if let Some(p) = self.mousespeed {
			s += &format!("mousespeed={}\n", snap_camspeed(p));
		}
		if let Some(l) = self.lighting {
			s += &format!("lighting={}\n", LIGHTING[(l as usize).min(LIGHTING.len() - 1)]);
		}
		if let Some(l) = self.ao {
			s += &format!("ao={}\n", LEVELS[l.min(3) as usize]);
		}
		if let Some(l) = self.shadows {
			s += &format!("shadows={}\n", LEVELS[l.min(3) as usize]);
		}
		if let Some(f) = self.fullscreen {
			s += &format!("display={}\n", if f { "fullscreen" } else { "windowed" });
		}
		if let Some(l) = self.water {
			s += &format!("water={}\n", LEVELS_CLASSIC[l.min(3) as usize]);
		}
		if let Some(l) = self.particles {
			s += &format!("particles={}\n", LEVELS_CLASSIC[l.min(3) as usize]);
		}
		if let Some(l) = self.sun_rays {
			s += &format!("sunrays={}\n", LEVELS[l.min(3) as usize]);
		}
		if let Some(t) = self.smoothing {
			s += &format!("smoothing={}\n", if t { "on" } else { "off" });
		}
		if let Some(t) = self.vegetation {
			s += &format!("vegetation={}\n", ["off", "moderate", "lush"][t.min(2) as usize]);
		}
		if let Some(t) = self.culling {
			s += &format!("culling={}\n", if t { "on" } else { "off" });
			if !t {
				s += "culling_off=kept\n";
			}
		}
		if let Some(l) = self.gi {
			s += &format!("gi={}\n", LEVELS[l.min(3) as usize]);
		}
		if let Some(t) = self.waves {
			s += &format!("waves={}\n", if t { "on" } else { "off" });
		}
		if let Some(l) = self.draw {
			s += &format!("draw={}\n", DRAW[l.min(2) as usize]);
		}
		if let Some(l) = self.fog {
			s += &format!("fog={}\n", LEVELS_CLASSIC[l.min(3) as usize]);
		}
		if let Some(l) = self.clouds {
			s += &format!("clouds={}\n", LEVELS_CLASSIC[l.min(3) as usize]);
		}
		if let Some(l) = self.fur {
			s += &format!("fur={}\n", LEVELS[l.min(3) as usize]);
		}
		if let Some(t) = self.furstyle {
			s += &format!("furstyle={}\n", if t { "fluffy" } else { "soft" });
		}
		if let Some(l) = self.fire {
			s += &format!("fire={}\n", LEVELS[l.min(3) as usize]);
		}
		if let Some(l) = self.smoke {
			s += &format!("smoke={}\n", LEVELS[l.min(3) as usize]);
		}
		if let Some(t) = self.texfilter {
			s += &format!("texfilter={}\n", if t { "smooth" } else { "classic" });
		}
		if let Some(t) = self.hud {
			s += &format!("hud={}\n", if t { "sharp" } else { "original" });
		}
		if let Some(t) = self.renderer {
			s += &format!("renderer={}\n", if t { "dx12" } else { "vulkan" });
		}
		if let Some(t) = self.intro {
			s += &format!("intro={}\n", if t { "skip" } else { "play" });
		}
		if let Some(t) = self.skipcut {
			s += &format!("skipcut={}\n", if t { "on" } else { "off" });
		}
		if let Some(t) = self.gscap_gpu {
			s += &format!("gscap_gpu={}\n", if t { "auto" } else { "off" });
		}
		for (k, v) in [("gscap_gpu_note", &self.gscap_note), ("gscap_gpu_froze", &self.gscap_froze)] {
			if let Some(v) = v {
				s += &format!("{k}={}\n", v.replace(['\r', '\n'], " "));
			}
		}
		if self.debug == Some(true) {
			s += "debug=on\n";
		}
		for (k, v) in &self.extra {
			s += &format!("{k}={v}\n");
		}
		s
	}

	/// The file's options; the defaults when it is missing or unreadable.
	pub fn load(path: &Path) -> PcOptions {
		std::fs::read(path).map(|b| PcOptions::parse(&String::from_utf8_lossy(&b))).unwrap_or_default()
	}

	/// Writes the file atomically (temporary file + rename).
	pub fn store(&self, path: &Path) -> std::io::Result<()> {
		self.store_via(path, ".tmp")
	}

	/// `store` through the temp file `<path><tmp_suffix>` (the crash path writes beside the game's own saver, rtss_crash.rs).
	pub fn store_via(&self, path: &Path, tmp_suffix: &str) -> std::io::Result<()> {
		if let Some(dir) = path.parent() {
			std::fs::create_dir_all(dir)?;
		}
		// [b104 RV4-B2] The tmp name carries the process id (the launcher and the game, or two game windows, never share one), the
		// text is forced to disk before the rename (a power loss leaves the old file or the new one), and a PermissionDenied (a scanner
		// or a reader holding the file on Windows) is tried again 6 times, 25 ms apart (achievements/writer.rs `write_atomic`).
		let mut tmp = path.as_os_str().to_owned();
		tmp.push(format!(".{}{tmp_suffix}", std::process::id()));
		let tmp = PathBuf::from(tmp);
		let text = self.to_text();
		let mut r = write_synced(&tmp, path, &text);
		for _ in 0..5 {
			match &r {
				Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
					std::thread::sleep(std::time::Duration::from_millis(25));
					r = write_synced(&tmp, path, &text);
				}
				_ => break,
			}
		}
		r?;
		crate::diag::options_saved(&text); // [PC] RAC_DIAG: the change goes into the session's system.txt
		Ok(())
	}
}

/// One try of `store_via`: create + write + `sync_all` on `tmp`, then rename over `path`; a failed step removes `tmp` again.
fn write_synced(tmp: &Path, path: &Path, text: &str) -> std::io::Result<()> {
	use std::io::Write;
	let written = std::fs::File::create(tmp).and_then(|mut f| {
		f.write_all(text.as_bytes())?;
		f.sync_all()
	});
	let done = written.and_then(|()| std::fs::rename(tmp, path));
	if done.is_err() {
		let _ = std::fs::remove_file(tmp);
	}
	done
}

/// The player dir: the player's card, options, logs, mods and pipeline cache (`RAC_PLAYER_DIR`, else `<dev>/rac-rs/` + the game's
/// `Pack::player`: R&C1 `player`, R&C2 `rac2/player`; stage E2: moved here from rac1/retail/memcard.rs, which re-exports it).
pub fn player_dir() -> PathBuf {
	std::env::var_os("RAC_PLAYER_DIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")).join(crate::pack::get().player))
}

/// `<player dir>/pc_options.txt`.
pub fn file() -> PathBuf {
	player_dir().join("pc_options.txt")
}

#[cfg(test)]
mod tests {
	use super::*;

	fn scratch(name: &str) -> PathBuf {
		let d = std::env::temp_dir().join(format!("pcopts_test_{}_{name}", std::process::id()));
		let _ = std::fs::remove_dir_all(&d);
		d
	}

	#[test]
	fn missing_file_gives_the_defaults() {
		let d = scratch("missing");
		let o = PcOptions::load(&d.join("pc_options.txt"));
		assert_eq!(o.lang, None);
		assert!(o.camera_modern(), "a new player starts with the modern camera");
		assert!(o.strafe_on(), "a new player starts with strafe aiming on");
		assert!(o.buyall_on(), "a new player starts with buy all ammo on");
		assert_eq!(o.lighting_or_default(), 0, "a new player sees the retail picture (Lighting Classic)");
		assert_eq!((o.ao_level(), o.shadows_level()), (3, 3), "ambient occlusion and dynamic shadows wait at High for Enhanced");
		assert_eq!(o.to_text(), "version=1\n", "nothing is written until the player chooses something");
	}

	#[test]
	fn round_trip_and_atomic_write() {
		let d = scratch("round");
		let p = d.join("pc_options.txt");
		let o = PcOptions { lang: Some(Lang::De), camera: Some(false), strafe: Some(false), buyall: Some(false), ..Default::default() };
		o.store(&p).unwrap();
		assert_eq!(std::fs::read_to_string(&p).unwrap(), "version=1\nlang=de\ncamera=classic\nstrafe=off\nbuyall=off\n");
		assert_eq!(PcOptions::load(&p), o);
		let names: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
		assert_eq!(names, ["pc_options.txt"], "no temporary file is left behind");
		// A second write replaces the first.
		let o2 = PcOptions { camera: Some(true), ..o.clone() };
		o2.store(&p).unwrap();
		assert_eq!(PcOptions::load(&p).camera, Some(true));
		let _ = std::fs::remove_dir_all(&d);
	}

	/// [b104 RV4-B2] The tmp file of a write is per process (`pc_options.txt.<pid>.tmp`): another process's tmp file with the old
	/// fixed name is neither used nor removed, and a write over an existing file leaves no tmp file of its own.
	#[test]
	fn the_tmp_file_is_per_process() {
		let d = scratch("pidtmp");
		std::fs::create_dir_all(&d).unwrap();
		let p = d.join("pc_options.txt");
		std::fs::write(d.join("pc_options.txt.tmp"), "OTHER PROCESS").unwrap();
		let o = PcOptions { camera: Some(false), ..Default::default() };
		o.store(&p).unwrap();
		o.store_via(&p, ".crash.tmp").unwrap();
		assert_eq!(PcOptions::load(&p), o);
		assert_eq!(std::fs::read_to_string(d.join("pc_options.txt.tmp")).unwrap(), "OTHER PROCESS");
		let mut names: Vec<_> = std::fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
		names.sort();
		assert_eq!(names, ["pc_options.txt", "pc_options.txt.tmp"]);
		// The tmp name write_synced is given carries this process's id.
		let tmp = d.join(format!("pc_options.txt.{}.tmp", std::process::id()));
		write_synced(&tmp, &p, "version=1\n").unwrap();
		assert!(!tmp.exists());
		assert_eq!(std::fs::read_to_string(&p).unwrap(), "version=1\n");
		let _ = std::fs::remove_dir_all(&d);
	}

	/// `renderer=vulkan|dx12` (the Renderer row; an outside launcher writes the same key): missing = Vulkan, case does not matter, a bad
	/// value is ignored, the key is kept on rewrite.
	/// `gscap_gpu=auto|off` and the guard's two notes (gscap_guard.rs): round trip, the other keys stay.
	#[test]
	fn the_gscap_gpu_keys() {
		assert_eq!(PcOptions::parse("").gscap_gpu, None);
		assert_eq!(PcOptions::parse("gscap_gpu=OFF\n").gscap_gpu, Some(false));
		assert_eq!(PcOptions::parse("gscap_gpu=auto\n").gscap_gpu, Some(true));
		assert_eq!(PcOptions::parse("gscap_gpu=maybe\n").gscap_gpu, None);
		let o = PcOptions::parse("camera=modern\ngscap_gpu=off\ngscap_gpu_note=(auto: start on X froze 2026-10-23)\ngscap_gpu_froze=rac-rs v0.3.5\nfuture=1\n");
		assert_eq!(o.gscap_froze.as_deref(), Some("rac-rs v0.3.5"));
		let t = o.to_text();
		assert!(t.contains("gscap_gpu=off\n") && t.contains("gscap_gpu_note=(auto: start on X froze 2026-10-23)\n") && t.contains("future=1\n") && t.contains("camera=modern\n"), "{t}");
		assert_eq!(PcOptions::parse(&t), o);
	}

	#[test]
	fn the_intro_key() {
		assert!(!PcOptions::parse("").intro_skip(), "a new player plays the intro as retail does");
		assert_eq!(PcOptions::parse("intro=skip\n").intro, Some(true));
		assert!(PcOptions::parse("intro=SKIP\n").intro_skip());
		assert_eq!(PcOptions::parse("intro=play\n").intro, Some(false));
		assert_eq!(PcOptions::parse("intro=never\n").intro, None);
		assert_eq!(PcOptions { intro: Some(true), ..Default::default() }.to_text(), "version=1\nintro=skip\n");
		assert_eq!(PcOptions { intro: Some(false), ..Default::default() }.to_text(), "version=1\nintro=play\n");
	}

	#[test]
	fn the_skipcut_key() {
		assert!(PcOptions::parse("").skipcut_on(), "a new player skips cutscenes with a plain Start");
		assert_eq!(PcOptions::parse("skipcut=off\n").skipcut, Some(false));
		assert!(!PcOptions::parse("skipcut=OFF\n").skipcut_on());
		assert_eq!(PcOptions::parse("skipcut=on\n").skipcut, Some(true));
		assert_eq!(PcOptions::parse("skipcut=maybe\n").skipcut, None);
		assert_eq!(PcOptions { skipcut: Some(false), ..Default::default() }.to_text(), "version=1\nskipcut=off\n");
		assert_eq!(PcOptions { skipcut: Some(true), ..Default::default() }.to_text(), "version=1\nskipcut=on\n");
	}

	#[test]
	fn the_renderer_key() {
		assert!(!PcOptions::parse("").renderer_dx12(), "a new player starts on Vulkan");
		assert_eq!(PcOptions::parse("renderer=dx12\n").renderer, Some(true));
		assert!(PcOptions::parse("renderer=DX12\n").renderer_dx12());
		assert_eq!(PcOptions::parse("renderer=Vulkan\n").renderer, Some(false));
		assert_eq!(PcOptions::parse("renderer=metal\n").renderer, None);
		let o = PcOptions { renderer: Some(true), ..Default::default() };
		assert_eq!(o.to_text(), "version=1\nrenderer=dx12\n");
		assert_eq!(PcOptions::parse(&o.to_text()), o);
		assert_eq!(PcOptions { renderer: Some(false), ..Default::default() }.to_text(), "version=1\nrenderer=vulkan\n");
		assert_eq!(PcOptions::new().to_text(), "version=1\n", "nothing is written until the player or the launcher chooses");
	}

	#[test]
	fn garbage_lines_and_bad_values_keep_the_other_keys() {
		let o = PcOptions::parse("\u{feff}version=1\nthis is not a setting\n=\nlang = FR \ncamera=sideways\nstrafe=OFF\n\n");
		assert_eq!(o.lang, Some(Lang::Fr), "case and spaces do not matter");
		assert_eq!(o.camera, None, "a bad value falls back to the default for that key only");
		assert!(o.camera_modern());
		assert_eq!(o.strafe, Some(false));
		assert_eq!(PcOptions::parse("buyall=OFF\nstrafe=maybe\n").buyall, Some(false));
		let o = PcOptions::parse("lang=klingon\ncamera=classic\n");
		assert_eq!(o.lang, None);
		assert_eq!(o.camera, Some(false));
	}

	#[test]
	fn camera_feel_key_round_trips() {
		// Defaults: Smooth; old files (camera= only) read as Smooth.
		assert!(PcOptions::new().camfeel_smooth());
		assert_eq!(PcOptions::new().camera_byte(), 2, "a new player: Modern + Smooth = byte 2");
		let old = PcOptions::parse("version=1\ncamera=modern\nstrafe=on\n");
		assert_eq!((old.camfeel, old.camfeel_smooth(), old.camera_byte()), (None, true, 2), "old file: smooth");
		assert_eq!(PcOptions::parse("camera=classic\n").camera_byte(), 0);
		assert_eq!(PcOptions::parse("camera=modern\ncamfeel=static\n").camera_byte(), 1);
		assert_eq!(PcOptions::parse("camera=modern\ncamfeel=SMOOTH\n").camera_byte(), 2);
		assert_eq!(PcOptions::parse("camfeel=sideways\n").camfeel, None, "unreadable: default");
		// Static is the only value written; Smooth is the default and leaves no key.
		let st = PcOptions { camera: Some(true), camfeel: Some(false), ..Default::default() };
		assert_eq!(st.to_text(), "version=1\ncamera=modern\ncamfeel=static\n");
		assert_eq!(PcOptions::parse(&st.to_text()), st, "round trip");
		let sm = PcOptions { camera: Some(true), camfeel: Some(true), ..Default::default() };
		assert_eq!(sm.to_text(), "version=1\ncamera=modern\n", "smooth = default, not written");
		// set_camera_byte: all three values; Classic keeps the remembered feel.
		let mut o = PcOptions::new();
		o.set_camera_byte(1);
		assert_eq!((o.camera, o.camfeel, o.camera_byte()), (Some(true), Some(false), 1));
		o.set_camera_byte(0);
		assert_eq!((o.camera, o.camfeel, o.camera_byte()), (Some(false), Some(false), 0), "Classic keeps the feel");
		o.set_camera_byte(2);
		assert_eq!((o.camera, o.camfeel, o.camera_byte()), (Some(true), None, 2));
		assert_eq!(o.to_text(), "version=1\ncamera=modern\n");
		// Written between camera and strafe, the other keys undisturbed.
		let o = PcOptions { camera: Some(true), camfeel: Some(false), strafe: Some(false), ..Default::default() };
		assert_eq!(o.to_text(), "version=1\ncamera=modern\ncamfeel=static\nstrafe=off\n");
	}

	#[test]
	fn debug_key_round_trips() {
		// Default Off; a file without the key is Off; only `on` is written.
		assert!(!PcOptions::new().debug_on());
		assert!(!PcOptions::parse("version=1\ncamera=modern\n").debug_on());
		let on = PcOptions::parse("debug=on\n");
		assert_eq!((on.debug, on.debug_on()), (Some(true), true));
		assert_eq!(on.to_text(), "version=1\ndebug=on\n");
		for v in ["ON", "true", "1", "yes"] {
			assert!(PcOptions::parse(&format!("debug={v}\n")).debug_on(), "debug={v}");
		}
		let off = PcOptions::parse("debug=off\n");
		assert_eq!((off.debug, off.debug_on()), (Some(false), false));
		assert_eq!(off.to_text(), "version=1\n", "Off is the default: no key");
		assert_eq!(PcOptions::parse("debug=maybe\n").debug, None, "unreadable: Off");
		// Switching off again drops the key; the other keys and unknown lines stay.
		let mut o = PcOptions::parse("camera=modern\ndebug=on\nstrafe=off\nzzz=1\n");
		assert_eq!(o.to_text(), "version=1\ncamera=modern\nstrafe=off\ndebug=on\nzzz=1\n");
		o.debug = Some(false);
		assert_eq!(o.to_text(), "version=1\ncamera=modern\nstrafe=off\nzzz=1\n");
		let back = PcOptions::parse(&o.to_text());
		assert!(!back.debug_on());
		let mut o2 = PcOptions::new();
		o2.debug = Some(true);
		assert!(PcOptions::parse(&o2.to_text()).debug_on(), "round trip");
	}

	#[test]
	fn camera_option_keys_round_trip() {
		for (name, mode) in [("auto", 0u8), ("On", 1), ("OFF", 2)] {
			let o = PcOptions::parse(&format!("lockon={name}\n"));
			assert_eq!((o.lockon, o.lockon_mode()), (Some(mode), mode), "lockon={name}");
			assert_eq!(o.to_text(), format!("version=1\nlockon={}\n", name.to_ascii_lowercase()));
		}
		assert_eq!(PcOptions::new().lockon_mode(), 0, "default Auto");
		assert_eq!(PcOptions::parse("lockon=maybe\n").lockon, None, "unreadable value: Auto");
		// Lock-on strength: percent 0..100 in steps of 10, default 100, written right after lockon once changed.
		for (text, want) in [("100", 100u8), ("0", 0), ("50", 50), ("4", 0), ("5", 10), ("44", 40), ("255", 100), ("999", 100), ("70%", 70), (" 30 ", 30)] {
			let o = PcOptions::parse(&format!("lockon_strength={text}\n"));
			assert_eq!((o.lockon_strength, o.lockon_strength_pct()), (Some(want), want), "lockon_strength={text}");
			assert_eq!(o.to_text(), format!("version=1\nlockon_strength={want}\n"));
		}
		assert_eq!(PcOptions::new().lockon_strength_pct(), 100, "default: the full cone");
		assert_eq!(PcOptions::parse("lockon_strength=strong\n").lockon_strength, None);
		// Metal reflections: percent 0..100 in steps of 5, default 75, garbage = default.
		for (text, want) in [("0", 0), ("75", 75), ("100", 100), ("62", 60), ("63", 65), ("90%", 90), ("250", 100)] {
			let o = PcOptions::parse(&format!("metal_reflect={text}\n"));
			assert_eq!((o.metal_reflect, o.metal_reflect_pct()), (Some(want), want), "metal_reflect={text}");
			assert_eq!(o.to_text(), format!("version=1\nmetal_reflect={want}\n"));
		}
		assert_eq!(PcOptions::new().metal_reflect_pct(), 75, "default 75");
		assert_eq!(PcOptions::parse("metal_reflect=shiny\n").metal_reflect, None);
		let o = PcOptions { lockon: Some(1), lockon_strength: Some(60), camspeed: Some(70), ..Default::default() };
		assert_eq!(o.to_text(), "version=1\nlockon=on\nlockon_strength=60\ncamspeed=70\n");
		// Camera speed: percent, 10..200 in steps of 10; absent = None (retail's own row untouched).
		for (text, want) in [("100", 100u8), ("50", 50), ("10", 10), ("200", 200), ("5", 10), ("0", 10), ("999", 200), ("255", 200), ("44", 40), ("45", 50), ("75%", 80), (" 120 ", 120)] {
			let o = PcOptions::parse(&format!("camspeed={text}\n"));
			assert_eq!(o.camspeed, Some(want), "camspeed={text}");
			assert_eq!(o.to_text(), format!("version=1\ncamspeed={want}\n"));
			assert_eq!(PcOptions::parse(&o.to_text()).camspeed, Some(want), "round trip");
		}
		assert_eq!(PcOptions::parse("camspeed=fast\n").camspeed, None);
		assert_eq!(PcOptions::new().camspeed, None);
		// Mouse speed: the same grid and parser, its own key, written right after camspeed; absent = None, nothing written.
		for (text, want) in [("100", 100u8), ("50", 50), ("10", 10), ("200", 200), ("5", 10), ("999", 200), ("44", 40), ("45", 50), ("75%", 80), (" 120 ", 120)] {
			let o = PcOptions::parse(&format!("mousespeed={text}\n"));
			assert_eq!((o.mousespeed, o.camspeed), (Some(want), None), "mousespeed={text}");
			assert_eq!(o.to_text(), format!("version=1\nmousespeed={want}\n"));
			assert_eq!(PcOptions::parse(&o.to_text()).mousespeed, Some(want), "round trip");
		}
		assert_eq!(PcOptions::parse("mousespeed=fast\n").mousespeed, None);
		assert_eq!(PcOptions::new().mousespeed, None);
		let both = PcOptions { camspeed: Some(70), mousespeed: Some(30), lighting: Some(1), ..Default::default() };
		assert_eq!(both.to_text(), "version=1\ncamspeed=70\nmousespeed=30\nlighting=enhanced\n", "mousespeed right after camspeed");
		let back = PcOptions::parse(&both.to_text());
		assert_eq!((back.camspeed, back.mousespeed), (Some(70), Some(30)), "the two keys are independent");
		assert_eq!(PcOptions::new().to_text(), "version=1\n", "neither key is written until the player changes the row");
		// Written after buyall, before the Graphics keys.
		let o = PcOptions { buyall: Some(true), lockon: Some(2), camspeed: Some(70), lighting: Some(1), ..Default::default() };
		assert_eq!(o.to_text(), "version=1\nbuyall=on\nlockon=off\ncamspeed=70\nlighting=enhanced\n");
	}

	#[test]
	fn graphics_keys_round_trip() {
		let o = PcOptions::parse("version=1\nlighting=Enhanced\nao=off\nshadows=ON\n");
		assert_eq!((o.lighting, o.ao, o.shadows), (Some(1), Some(0), Some(3)), "an old file's on = High");
		assert_eq!(o.to_text(), "version=1\nlighting=enhanced\nao=off\nshadows=high\n", "rewritten with the new names");
		// The first test build's names still read: original = classic, modern / experimental = enhanced; rewritten new.
		assert_eq!(PcOptions::parse("lighting=original\n").to_text(), "version=1\nlighting=classic\n");
		assert_eq!(PcOptions::parse("lighting=Modern\n").to_text(), "version=1\nlighting=enhanced\n");
		let o = PcOptions::parse("display=Fullscreen\n");
		assert!(o.fullscreen_on());
		assert_eq!(o.to_text(), "version=1\ndisplay=fullscreen\n");
		assert_eq!(PcOptions::parse("display=windowed\n").fullscreen, Some(false));
		assert!(!PcOptions::parse("display=huge\n").fullscreen_on(), "unreadable value: Windowed");
		let o = PcOptions::parse("water=classic\nparticles=Enhanced\nsunrays=off\n");
		assert_eq!(o.graphics_rows(), [0, 3, 3, 0, 0, 3, 0, 1, 1, 0, 0, 0, 0, 3, 3, 3, 0, 3, 3], "old enhanced = High");
		assert_eq!(o.to_text(), "version=1\nwater=classic\nparticles=high\nsunrays=off\n");
		assert_eq!(PcOptions::default().graphics_rows(), [0, 3, 3, 0, 3, 3, 3, 1, 1, 0, 0, 0, 0, 3, 3, 3, 0, 3, 3], "defaults: Classic lighting, the rest ready for Enhanced at High, GI Off, waves On, draw distance Medium, fog, clouds, fur, fire and smoke High, fur style Soft");
		let o = PcOptions::parse("vegetation=Lush\n");
		assert_eq!((o.vegetation, o.graphics_rows()[8]), (Some(2), 2));
		assert_eq!(o.to_text(), "version=1\nvegetation=lush\n");
		assert_eq!(PcOptions::parse("vegetation=off\n").vegetation, Some(0));
		assert_eq!(PcOptions::parse("vegetation=jungle\n").graphics_rows()[8], 1, "unreadable value: Moderate");
		// Culling (v0.4.1 reset): a v0.4.0 file's Off reads On and is saved as On; an Off with the marker stays Off and keeps it.
		let o = PcOptions::parse("culling=Off\n");
		assert_eq!((o.culling, o.graphics_rows()[9]), (Some(true), 0), "v0.4.0 culling=off reads On");
		assert_eq!(o.to_text(), "version=1\nculling=on\n");
		let o = PcOptions::parse("culling=Off\nculling_off=kept\nmods=x\n");
		assert_eq!((o.culling, o.graphics_rows()[9]), (Some(false), 1), "Off with the marker stays Off");
		assert_eq!(o.to_text(), "version=1\nculling=off\nculling_off=kept\nmods=x\n", "the marker is written once, unknown keys stay");
		assert_eq!(PcOptions::parse(&o.to_text()).culling, Some(false), "Off survives a save / load round trip");
		let mut c = PcOptions::new();
		let mut g = c.graphics_rows();
		g[9] = 1;
		c.set_graphics_rows(g);
		assert!(c.to_text().contains("culling=off\nculling_off=kept\n"), "the menu's Off writes the marker");
		assert_eq!(PcOptions::parse(&c.to_text()).graphics_rows()[9], 1);
		g[9] = 0;
		c.set_graphics_rows(g);
		assert!(c.to_text().contains("culling=on\n") && !c.to_text().contains("culling_off"), "On (a preset) drops the marker");
		assert_eq!(PcOptions::parse("culling_off=kept\n").culling, None, "a marker alone changes nothing");
		assert_eq!(PcOptions::new().graphics_rows()[9], 0, "default On");
		assert_eq!(PcOptions::parse("culling=off\nculling_off=kept\nculling_off=kept\n").to_text(), "version=1\nculling=off\nculling_off=kept\n", "a doubled marker is written once");
		assert_eq!(PcOptions::parse("culling=on\nculling_off=kept\n").to_text(), "version=1\nculling=on\n", "marker with On: dropped");
		assert_eq!(PcOptions::parse("culling_off=kept\nculling=off\n").culling, Some(false), "the marker may come before the culling line");
		assert_eq!(PcOptions::parse("culling=off\nculling_off=Kept\n").culling, Some(false), "the marker's value is not case sensitive");
		assert_eq!(PcOptions::parse("culling=off\nculling_off=nope\n").culling, Some(true), "any other value is no marker");
		assert!(PcOptions::parse("culling=off\n").culling_reset, "a reset v0.4.0 Off is reported");
		assert!(!PcOptions::parse("culling=off\nculling_off=kept\n").culling_reset && !PcOptions::parse("culling=on\n").culling_reset && !PcOptions::new().culling_reset);
		let o = PcOptions::parse("gi=Medium\n");
		assert_eq!((o.gi, o.graphics_rows()[10]), (Some(2), 2));
		assert_eq!(o.to_text(), "version=1\ngi=medium\n");
		assert_eq!(PcOptions::parse("gi=on\n").gi, Some(3));
		assert_eq!(PcOptions::new().graphics_rows()[10], 0, "default Off");
		let o = PcOptions::parse("waves=Off\n");
		assert_eq!((o.waves, o.graphics_rows()[11]), (Some(false), 1));
		assert_eq!(o.to_text(), "version=1\nwaves=off\n");
		assert_eq!(PcOptions::new().graphics_rows()[11], 0, "default On");
		// Draw distance: the file names the level (low, medium, high), the page's byte is Medium 0, High 1, Low 2.
		for (name, level, byte) in [("low", 0u8, 2u8), ("Medium", 1, 0), ("HIGH", 2, 1)] {
			let o = PcOptions::parse(&format!("draw={name}\n"));
			assert_eq!((o.draw, o.graphics_rows()[12]), (Some(level), byte), "draw={name}");
			assert_eq!(o.to_text(), format!("version=1\ndraw={}\n", name.to_ascii_lowercase()));
			let mut r = PcOptions::default();
			r.set_graphics_rows(o.graphics_rows());
			assert_eq!(PcOptions::parse(&r.to_text()).draw, Some(level), "draw={name} round trip");
		}
		assert_eq!(PcOptions::new().graphics_rows()[12], 0, "default Medium = byte 0");
		// Fog: the file names the level, the page's byte is Classic 0, High 1, Medium 2, Low 3 (pcext `swap_level`); default High.
		for (name, level) in [("classic", 0u8), ("Low", 1), ("MEDIUM", 2), ("high", 3)] {
			let o = PcOptions::parse(&format!("fog={name}\n"));
			assert_eq!((o.fog, o.graphics_rows()[13]), (Some(level), level), "fog={name}");
			assert_eq!(o.to_text(), format!("version=1\nfog={}\n", name.to_ascii_lowercase()));
			let mut r = PcOptions::default();
			r.set_graphics_rows(o.graphics_rows());
			assert_eq!(PcOptions::parse(&r.to_text()).fog, Some(level), "fog={name} round trip");
		}
		for (name, level) in [("classic", 0u8), ("Low", 1), ("MEDIUM", 2), ("high", 3)] {
			let o = PcOptions::parse(&format!("clouds={name}\n"));
			assert_eq!((o.clouds, o.graphics_rows()[14]), (Some(level), level), "clouds={name}");
			assert_eq!(o.to_text(), format!("version=1\nclouds={}\n", name.to_ascii_lowercase()));
			let mut r = PcOptions::default();
			r.set_graphics_rows(o.graphics_rows());
			assert_eq!(PcOptions::parse(&r.to_text()).clouds, Some(level), "clouds={name} round trip");
		}
		assert_eq!((PcOptions::new().graphics_rows()[14], PcOptions::parse("clouds=thick\n").clouds), (3, None), "default High; an unreadable value is the default");
		// Fur and Fur style: the row bytes 15 and 16 (fur is a level 0 Off .. 3 High, the style 0 Soft / 1 Fluffy), both keys round trip.
		for (name, level) in [("off", 0u8), ("Low", 1), ("MEDIUM", 2), ("high", 3)] {
			let o = PcOptions::parse(&format!("fur={name}\n"));
			assert_eq!((o.fur, o.graphics_rows()[15]), (Some(level), level), "fur={name}");
			assert_eq!(o.to_text(), format!("version=1\nfur={}\n", name.to_ascii_lowercase()));
			let mut r = PcOptions::default();
			r.set_graphics_rows(o.graphics_rows());
			assert_eq!(PcOptions::parse(&r.to_text()).fur, Some(level), "fur={name} round trip");
		}
		for (name, long) in [("soft", false), ("Fluffy", true)] {
			let o = PcOptions::parse(&format!("furstyle={name}\n"));
			assert_eq!((o.furstyle, o.graphics_rows()[16]), (Some(long), long as u8), "furstyle={name}");
			assert_eq!(o.to_text(), format!("version=1\nfurstyle={}\n", name.to_ascii_lowercase()));
			let mut r = PcOptions::default();
			r.set_graphics_rows(o.graphics_rows());
			assert_eq!(PcOptions::parse(&r.to_text()).furstyle, Some(long), "furstyle={name} round trip");
		}
		assert_eq!(PcOptions::parse("furstyle=Long\n").furstyle, Some(true), "the old word long reads as fluffy");
		assert_eq!((PcOptions::new().graphics_rows()[15..].to_vec(), PcOptions::parse("fur=thick\nfurstyle=silky\n").fur, PcOptions::parse("furstyle=silky\n").furstyle), (vec![3, 0, 3, 3], None, None), "default High / Soft; an unreadable value is the default");
		// Fire and Smoke: the row bytes 17 and 18 (levels 0 Off .. 3 High), both keys round trip; the default is High; unreadable = the default.
		for (key, at) in [("fire", 17usize), ("smoke", 18)] {
			for (name, level) in [("off", 0u8), ("Low", 1), ("MEDIUM", 2), ("high", 3)] {
				let o = PcOptions::parse(&format!("{key}={name}\n"));
				assert_eq!(o.graphics_rows()[at], level, "{key}={name}");
				assert_eq!(o.to_text(), format!("version=1\n{key}={}\n", name.to_ascii_lowercase()));
				let mut r = PcOptions::default();
				r.set_graphics_rows(o.graphics_rows());
				assert_eq!(PcOptions::parse(&r.to_text()).graphics_rows()[at], level, "{key}={name} round trip");
			}
			assert_eq!(PcOptions::parse(&format!("{key}=thick\n")).graphics_rows()[at], 3);
			assert_eq!(PcOptions::new().graphics_rows()[at], 3);
		}
		assert_eq!(PcOptions::parse("fire=low\nsmoke=medium\n").to_text(), "version=1\nfire=low\nsmoke=medium\n");
		assert_eq!((PcOptions::new().graphics_rows()[13], PcOptions::parse("fog=thick\n").fog), (3, None), "default High; an unreadable value is the default");
		assert_eq!(PcOptions::parse("draw=far\n").draw, None, "unreadable value: Medium");
		assert_eq!([0u8, 1, 2].map(draw_level), [1, 2, 0]);
		assert_eq!([0u8, 1, 2].map(draw_byte), [2, 0, 1]);
		assert_eq!(PcOptions::parse("lighting=experimental\n").lighting, Some(1));
		let bad = PcOptions::parse("lighting=rtx\nao=maybe\n");
		assert_eq!((bad.lighting_or_default(), bad.ao_level()), (0, 3), "a bad value falls back to the default");
	}

	#[test]
	fn quality_levels_read_old_and_new_files() {
		// Every older value maps to the level that was the whole picture: on / enhanced = High, off / classic = 0.
		let old = PcOptions::parse("ao=on\nshadows=off\nwater=enhanced\nparticles=classic\nsunrays=on\n");
		assert_eq!((old.ao, old.shadows, old.water, old.particles, old.sun_rays), (Some(3), Some(0), Some(3), Some(0), Some(3)));
		// The new names, any case; rows keep their own zero name when written.
		let new = PcOptions::parse("ao=Low\nshadows=MEDIUM\nwater=low\nparticles=Medium\nsunrays=high\n");
		assert_eq!((new.ao, new.shadows, new.water, new.particles, new.sun_rays), (Some(1), Some(2), Some(1), Some(2), Some(3)));
		assert_eq!(new.graphics_rows(), [0, 1, 2, 0, 1, 2, 3, 1, 1, 0, 0, 0, 0, 3, 3, 3, 0, 3, 3]);
		assert_eq!(new.to_text(), "version=1\nao=low\nshadows=medium\nwater=low\nparticles=medium\nsunrays=high\n");
		let zero = PcOptions::parse("ao=off\nshadows=off\nwater=classic\nparticles=classic\nsunrays=off\n");
		assert_eq!(zero.to_text(), "version=1\nao=off\nshadows=off\nwater=classic\nparticles=classic\nsunrays=off\n");
		// An unreadable name is ignored (default High); a row set from the page round-trips through the file text.
		assert_eq!(PcOptions::parse("ao=ultra\n").ao_level(), 3);
		let mut o = PcOptions::default();
		o.set_graphics_rows([1, 2, 1, 1, 3, 0, 2, 0, 2, 1, 2, 1, 2, 2, 1, 2, 1, 1, 2]);
		assert_eq!(PcOptions::parse(&o.to_text()).graphics_rows(), [1, 2, 1, 1, 3, 0, 2, 0, 2, 1, 2, 1, 2, 2, 1, 2, 1, 1, 2]);
		assert_eq!(PcOptions::parse(&o.to_text()), o);
	}

	#[test]
	fn unknown_keys_survive_a_rewrite() {
		let o = PcOptions::parse("version=1\nfuture_thing=7\ncamera=classic\nfuture_thing=8\n");
		assert_eq!(o.to_text(), "version=1\ncamera=classic\nfuture_thing=8\n");
	}

	#[test]
	fn language_numbers_both_ways() {
		// OSD number (what the cold kernel reports) and the game's language word (what Options -> Language stores).
		let want = [(Lang::En, "en", 1, 0), (Lang::Fr, "fr", 2, 2), (Lang::De, "de", 4, 3), (Lang::Es, "es", 3, 4), (Lang::It, "it", 5, 5)];
		for (l, code, osd, word) in want {
			assert_eq!((l.code(), l.osd(), l.word()), (code, osd, word));
			assert_eq!(Lang::from_code(code), Some(l));
			assert_eq!(Lang::from_word(word), Some(l));
			// The cold kernel's own parser agrees with the OSD number.
			assert_eq!(ee_oracle::cold::parse_language(code), Some(osd));
		}
		assert_eq!(Lang::from_word(1), None, "word 1 is not on the disc");
		assert_eq!(Lang::from_word(6), None);
	}

	#[test]
	fn a_cold_boot_starts_in_the_players_language_then_the_setups_then_english() {
		use Lang::*;
		assert_eq!(cold_lang_from(true, Some(De), Some(Es)), Some((De, "remembered")));
		assert_eq!(cold_lang_from(true, None, Some(Es)), Some((Es, "setup")));
		assert_eq!(cold_lang_from(true, None, None), None, "nothing chosen: the console default (English)");
		assert_eq!(cold_lang_from(false, Some(De), Some(Es)), None, "COLD_LANG forces one, or not a cold boot");
	}

	/// The no-argument start (desktop shortcut, launcher, Setup's Play) must not force COLD_LANG: it beat the language the player picked
	/// on every start (v0.4.0: the title came up in English after picking German).
	#[test]
	fn the_no_argument_start_does_not_force_a_language() {
		let main = include_str!("../main.rs").replace("\r\n", "\n");
		let launch = &main[main.find("fn launch_args()").expect("launch_args in main.rs")..];
		let launch = &launch[..launch.find("\n}\n").expect("end of launch_args")];
		assert!(!launch.contains("set_var(\"COLD_LANG\""), "launch_args sets COLD_LANG again");
		assert!(launch.contains("set_setup_lang"), "play.cfg's lang= no longer reaches the cold boot");
	}
}
