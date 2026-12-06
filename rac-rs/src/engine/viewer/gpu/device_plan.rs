//! [PC] v0.5.2 (GitHub #98: no start on an Intel HD Graphics 520, the Intel Vulkan driver `igvk64.dll` crashed inside `vkCreateDescriptorPool`
//! while wgpu made the device). Which features and limits the window's device asks from an adapter, and what happens when it refuses.
//!
//! Three rungs, each asking for less than the one before:
//!  0 `Full`: today's device (bindless texture arrays + multi-draw, stencil32, BC textures, GPU timers, subgroups, bigger storage binding).
//!  1 `NoBindless`: the same optional features, but the tie / shrub draws use one bind group per draw (slower on the CPU, same picture).
//!  2 `Bare`: no optional feature at all, wgpu's default limits. Every later user of an optional feature asks `device.features()`.
//! Start rung: 0, but 1 on Intel Vulkan integrated GPUs of the generation that crashed (device ids 0x19xx, 0x59xx, 0x3Exx, 0x5Axx, 0x31xx:
//! HD / UIG 5xx / 6xx and UHD 6xx, the one from the report is 0x1916), and 2 where an earlier start died inside the device creation on this
//! adapter and driver: a marker file is written before the request and removed after it (`gpu_device_start.txt`); a start that finds it
//! turns it into `gpu_device_safe.txt` (adapter + driver) and every later start on that adapter and driver begins at `Bare`. Deleting
//! the safe file (next to `pc_options.txt`) tries the full device again. An `Err` from the request goes one rung down at once; when
//! even `Bare` is refused, a box names the refusal and the game ends.

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Rung {
	Full,
	NoBindless,
	Bare,
}

/// What the decision needs to know of the adapter (no wgpu adapter, so a test can name any card).
pub(super) struct Facts {
	pub vulkan: bool,
	pub vendor: u32,
	pub device: u32,
	pub integrated: bool,
	pub features: wgpu::Features,
	pub max_binding_array: u32,
	pub max_storage_bind: u64,
	/// The adapter's max_buffer_size (buffer_fit.rs asks for up to 1 GiB of it).
	pub max_buffer: u64,
	/// The optional features the other modules want (stencil32, BC, timers, subgroups ...), already cut to what the adapter has.
	pub optional: wgpu::Features,
	/// RAC_BINDLESS=0.
	pub bindless_off: bool,
}

/// The device the window asks for at a rung.
pub(super) struct Plan {
	pub rung: Rung,
	pub bindless: bool,
	pub multi: bool,
	pub features: wgpu::Features,
	pub storage_bind: u64,
	pub max_buffer: u64,
}

const INTEL: u32 = 0x8086;

/// Intel's Gen9 integrated GPUs (Skylake .. Comet Lake, Apollo / Gemini Lake): the family whose Vulkan driver crashed in #98.
pub(super) fn intel_gen9(vendor: u32, device: u32) -> bool {
	vendor == INTEL && matches!(device & 0xff00, 0x1900 | 0x5900 | 0x3e00 | 0x5a00 | 0x3100)
}

/// The rung a start begins at (`safe`: this adapter + driver is on the safe list).
pub(super) fn start_rung(f: &Facts, safe: bool) -> Rung {
	if safe {
		Rung::Bare
	} else if f.vulkan && f.integrated && intel_gen9(f.vendor, f.device) {
		Rung::NoBindless
	} else {
		Rung::Full
	}
}

/// The features and limits asked at `rung` from an adapter with `f`. Pure.
pub(super) fn plan(rung: Rung, f: &Facts) -> Plan {
	let default_bind = wgpu::Limits::default().max_storage_buffer_binding_size;
	let has_array = f.features.contains(crate::viewer::bindless::features()) && f.max_binding_array >= crate::viewer::bindless::TEX_CAP;
	let bindless = rung == Rung::Full && !f.bindless_off && has_array;
	let multi = bindless && f.features.contains(wgpu::Features::INDIRECT_FIRST_INSTANCE);
	let optional = if rung == Rung::Bare { wgpu::Features::empty() } else { f.optional & f.features };
	let storage_bind = if rung == Rung::Bare { default_bind } else { f.max_storage_bind.min(512 << 20).max(default_bind) };
	let max_buffer = super::buffer_fit::want_of(f.max_buffer); // [b86 D] every rung (the Bare rung's default 256 MiB cut R&C2's 342 MB tie level); never above the adapter's value
	Plan { rung, bindless, multi, features: optional, storage_bind, max_buffer }
}

/// The wgpu descriptor of a plan.
pub(super) fn desc(p: &Plan) -> wgpu::DeviceDescriptor<'static> {
	let mut features = p.features;
	let mut limits = wgpu::Limits { max_storage_buffer_binding_size: p.storage_bind, max_buffer_size: p.max_buffer, ..Default::default() };
	if p.bindless {
		features |= crate::viewer::bindless::features();
		limits.max_binding_array_elements_per_shader_stage = crate::viewer::bindless::TEX_CAP;
	}
	if p.multi {
		features |= wgpu::Features::INDIRECT_FIRST_INSTANCE;
	}
	wgpu::DeviceDescriptor { required_features: features, required_limits: limits, ..Default::default() }
}

fn key(info: &wgpu::AdapterInfo) -> String {
	format!("{:?}|{:#06x}|{:#06x}|{}|{}", info.backend, info.vendor, info.device, info.driver, info.driver_info).replace('\n', " ")
}

fn dir() -> PathBuf {
	crate::pcopts::player_dir()
}

/// The marker `gpu_device_start.txt`: line 1 the adapter key, line 2 `pid start-time` of the process inside the request ([b86 D]: a
/// second start of the same install while the first is still inside `request_device` must not turn that live marker into a safe entry).
fn marker_text(k: &str) -> String {
	let pid = std::process::id();
	format!("{k}
{pid} {}
", crate::gscap_guard::started(pid).unwrap_or(0))
}

/// The adapter key of a marker whose writer is gone (a crash inside the request), None for a live writer's marker. A marker
/// without a pid line (an older build's) counts as dead.
fn dead_marker_key(marker: &str) -> Option<String> {
	let mut lines = marker.lines();
	let key = lines.next()?.trim().to_string();
	if let Some((pid, t0)) = lines.next().and_then(|l| l.split_once(' ')).and_then(|(p, t)| Some((p.parse::<u32>().ok()?, t.trim().parse::<u64>().ok()?))) {
		if crate::gscap_guard::started(pid).is_some_and(|now| t0 == 0 || now == t0) {
			return None;
		}
	}
	Some(key)
}

/// A start that died inside the device creation leaves `gpu_device_start.txt`; this start turns it into the safe list entry.
/// True when `key` is on the safe list.
fn on_safe_list(k: &str) -> bool {
	let (start, safe) = (dir().join("gpu_device_start.txt"), dir().join("gpu_device_safe.txt"));
	if let Some(prev) = std::fs::read_to_string(&start).ok().and_then(|m| dead_marker_key(&m)) {
		eprintln!("gpu: the last start ended inside the device creation ({}): this adapter and driver start with the plain device from now on (delete gpu_device_safe.txt to try the full one again)", prev.trim());
		let mut list = std::fs::read_to_string(&safe).unwrap_or_default();
		if !list.lines().any(|l| l == prev.trim()) {
			list.push_str(prev.trim());
			list.push('\n');
			let _ = std::fs::write(&safe, list);
		}
		let _ = std::fs::remove_file(&start);
	}
	std::fs::read_to_string(&safe).is_ok_and(|s| s.lines().any(|l| l == k))
}

fn text(info: &wgpu::AdapterInfo, err: &str) -> String {
	format!(
		"The graphics card \"{}\" ({:?}, driver {}) refused to start the game.\n\nWhat it said: {}\n\nTry the other Renderer (Vulkan <-> DirectX 12: renderer=dx12 or renderer=vulkan in pc_options.txt) and update the graphics driver from Intel / AMD / NVIDIA. If it still fails, send run log.txt with a bug report.",
		info.name, info.backend, info.driver, err
	)
}

/// The window's device: the ladder above. Returns the device, its queue and the plan that worked.
pub(super) fn open(adapter: &wgpu::Adapter, optional: wgpu::Features) -> (wgpu::Device, wgpu::Queue, Plan) {
	let info = adapter.get_info();
	let l = adapter.limits();
	let f = Facts {
		vulkan: info.backend == wgpu::Backend::Vulkan,
		vendor: info.vendor,
		device: info.device,
		integrated: info.device_type == wgpu::DeviceType::IntegratedGpu,
		features: adapter.features(),
		max_binding_array: l.max_binding_array_elements_per_shader_stage,
		max_storage_bind: l.max_storage_buffer_binding_size,
		max_buffer: l.max_buffer_size,
		optional,
		bindless_off: std::env::var("RAC_BINDLESS").is_ok_and(|v| v == "0"),
	};
	let k = key(&info);
	let mut rung = start_rung(&f, on_safe_list(&k));
	if rung != Rung::Full {
		eprintln!("gpu: device at the {rung:?} rung on this adapter (see gpu/device_plan.rs)");
	}
	let start = dir().join("gpu_device_start.txt");
	let mut last = String::new();
	loop {
		let p = plan(rung, &f);
		let _ = std::fs::write(&start, marker_text(&k)); // before the request: a driver crash inside it leaves this file
		let r = super::dlss_vk::request_device(adapter, &desc(&p));
		let _ = std::fs::remove_file(&start);
		match r {
			Ok((d, q)) => return (d, q, p),
			Err(e) => {
				last = e.to_string();
				eprintln!("gpu: the device was refused at the {rung:?} rung: {last}");
				rung = match rung {
					Rung::Full => Rung::NoBindless,
					Rung::NoBindless => Rung::Bare,
					Rung::Bare => break,
				};
			}
		}
	}
	let t = text(&info, &last);
	eprintln!("gpu: {t}");
	crate::gscap_guard::message_box(&t, "Ratchet & Clank (rac-rs) - graphics card refused", 0x10 | 0x4_0000);
	panic!("no GPU device: {last}");
}

#[cfg(test)]
mod tests {
	use super::*;

	fn facts(vulkan: bool, vendor: u32, device: u32, integrated: bool) -> Facts {
		let b = crate::viewer::bindless::features();
		Facts {
			vulkan,
			vendor,
			device,
			integrated,
			features: b | wgpu::Features::INDIRECT_FIRST_INSTANCE | wgpu::Features::TIMESTAMP_QUERY,
			max_binding_array: 1 << 20,
			max_storage_bind: 2 << 30,
			max_buffer: 2 << 30,
			optional: wgpu::Features::TIMESTAMP_QUERY | wgpu::Features::TEXTURE_COMPRESSION_BC,
			bindless_off: false,
		}
	}

	#[test]
	fn the_hd520_of_issue_98_starts_without_bindless() {
		let f = facts(true, 0x8086, 0x1916, true);
		assert_eq!(start_rung(&f, false), Rung::NoBindless);
		let p = plan(Rung::NoBindless, &f);
		assert!(!p.bindless && !p.multi);
		assert!(p.features.contains(wgpu::Features::TIMESTAMP_QUERY), "optional features it has stay");
		assert!(!p.features.contains(wgpu::Features::TEXTURE_COMPRESSION_BC), "never asks what the adapter lacks");
		assert!(!desc(&p).required_features.intersects(crate::viewer::bindless::features()));
	}

	#[test]
	fn other_cards_keep_today_s_device() {
		for (v, d, i) in [(0x10de, 0x2684, false), (0x1002, 0x73ff, false), (0x8086, 0x56a0, false), (0x8086, 0x9a49, true)] {
			let f = facts(true, v, d, i);
			assert_eq!(start_rung(&f, false), Rung::Full);
			let p = plan(Rung::Full, &f);
			assert!(p.bindless && p.multi);
			assert_eq!(desc(&p).required_limits.max_binding_array_elements_per_shader_stage, crate::viewer::bindless::TEX_CAP);
		}
		assert_eq!(start_rung(&facts(false, 0x8086, 0x1916, true), false), Rung::Full, "the driver crash is a Vulkan one");
	}

	#[test]
	fn a_card_without_binding_arrays_or_with_the_switch_off_has_none() {
		let mut f = facts(true, 0x10de, 1, false);
		f.max_binding_array = 16;
		assert!(!plan(Rung::Full, &f).bindless);
		let mut g = facts(true, 0x10de, 1, false);
		g.bindless_off = true;
		assert!(!plan(Rung::Full, &g).bindless);
	}

	#[test]
	fn the_safe_list_and_the_last_rung_ask_for_nothing_optional() {
		let f = facts(true, 0x10de, 1, false);
		assert_eq!(start_rung(&f, true), Rung::Bare);
		let p = plan(Rung::Bare, &f);
		let d = desc(&p);
		assert!(d.required_features.is_empty());
		assert_eq!(d.required_limits.max_storage_buffer_binding_size, wgpu::Limits::default().max_storage_buffer_binding_size);
	}

	#[test]
	fn every_rung_asks_the_adapters_buffer_size() {
		let mut f = facts(true, 0x10de, 1, false);
		f.max_buffer = 600 << 20;
		for r in [Rung::Full, Rung::NoBindless, Rung::Bare] {
			assert_eq!(plan(r, &f).max_buffer, 600 << 20);
		}
		f.max_buffer = 4 << 30;
		assert_eq!(plan(Rung::Bare, &f).max_buffer, 1 << 30);
		f.max_buffer = 0;
		assert_eq!(plan(Rung::Bare, &f).max_buffer, wgpu::Limits::default().max_buffer_size);
	}

	#[test]
	fn a_marker_of_a_live_process_is_not_a_crash() {
		let live = marker_text("k");
		assert_eq!(dead_marker_key(&live), None);
		assert_eq!(dead_marker_key("k
"), Some("k".into()));
		assert_eq!(dead_marker_key("k
4294967290 0
"), Some("k".into()));
		assert_eq!(dead_marker_key(""), None);
	}

	#[test]
	fn the_storage_binding_is_capped_and_never_below_the_default() {
		let mut f = facts(true, 0x10de, 1, false);
		assert_eq!(plan(Rung::Full, &f).storage_bind, 512 << 20);
		f.max_storage_bind = 1 << 20;
		assert_eq!(plan(Rung::Full, &f).storage_bind, wgpu::Limits::default().max_storage_buffer_binding_size);
	}
}
