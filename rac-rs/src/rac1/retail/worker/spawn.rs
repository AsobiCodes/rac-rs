//! `load`, part 4: the worker thread (`spawn_worker`, what it takes along: `ThreadIn`) and its field loop (`worker_main`).

use super::*;

pub(super) struct ThreadIn {
	pub(super) level: u32,
	pub(super) m: ee_oracle::Machine,
	pub(super) hold_card: bool,
	pub(super) gtx: Option<std::sync::mpsc::SyncSender<crate::gsfull::pipe::FieldIn>>,
	pub(super) jobs_rx: Option<std::sync::mpsc::Receiver<ee_oracle::gs::Job>>,
	pub(super) prx: std::sync::mpsc::Receiver<FieldIn>,
	pub(super) booting: bool,
	pub(super) play: Option<playfeed::Feed>,
	pub(super) vush: efx_vu::Shadow,
	pub(super) cold_front: bool,
	pub(super) cold: Option<&'static String>,
	pub(super) dir: &'static String,
	pub(super) cap: Option<Capture>,
	pub(super) gsh: Option<Arc<crate::gsfull::pipe::GsFull>>,
	pub(super) pipe: Option<snap_pipe::Pipe>,
	pub(super) picker: Option<efx_vu::Picker>,
	pub(super) par: Option<snap_pipe::Par>,
	pub(super) layers_used: (u32, Vec<crate::anim::ListLayer>),
	pub(super) swap_lag: Option<SwapWords>,
	pub(super) ptx: std::sync::mpsc::Sender<Snap>,
}

pub(super) fn spawn_worker(inp: ThreadIn) -> Option<std::thread::JoinHandle<()>> {
	let worker = std::thread::Builder::new()
		.name("retail".into())
		// Recompiled retail code nests a Rust frame per retail call.
		.stack_size(256 << 20)
		.spawn(move || {
			worker_main(inp);
		})
		.ok()?;
	Some(worker)
}

/// [PC] The worker's steps for the run log's stall notes (rac-rs#126: a hang after a death where the log could not name the
/// worker's step). Index = the order in `worker_main`; one relaxed store per step.
const STEPS: &[&str] = &[
	"field_begin (pad, travel, replay)",
	"field_ee (the EE field: Machine::frame, mod scripts)",
	"field_front (front end / load gates)",
	"field_load_loop",
	"field_post (GS capture hand-over)",
	"field_capture_end",
	"field_snap (snapshot, snap pipe)",
	"field_levels",
	"field_overlay",
	"field_end (send the snapshot)",
	"waiting for the main thread's next field request",
	"start (opening the machine)",
	"finished",
];
static PHASE: crate::runlog::Phase = crate::runlog::Phase::new(STEPS);

fn worker_main(inp: ThreadIn) {
	crate::runlog::watch(&PHASE);
	crate::runlog::watch_names(&["ee", "gs", "vu1", "snap", "snap-prep", "gscap", "present"]);
	PHASE.set(11);
	let mut w = Worker::start(inp);
	PHASE.set(10);
	while let Ok(fin) = w.prx.recv() {
		PHASE.set(0);
		let t = w.field_begin(fin);
		PHASE.set(1);
		let (r, frame_ns) = w.field_ee();
		// b116 F3 (RV115 m2): the game thread never handed `cpu` back: the rest of the field and `finish`'s card flush would read it
		// while it runs. End here; the main thread sees the closed channel (the run failed).
		if w.m.is_lost() {
			eprintln!("retail: {} (the game thread did not stop; the worker ends without reading its state)", r.as_ref().err().map_or("", |e| e.as_str()));
			PHASE.set(12);
			return;
		}
		PHASE.set(2);
		let in_front = w.field_front(frame_ns);
		PHASE.set(3);
		let turbo = w.field_load_loop(in_front);
		PHASE.set(4);
		let own = w.field_post(frame_ns);
		PHASE.set(5);
		w.field_capture_end(turbo);
		PHASE.set(6);
		let mut s = w.field_snap(own);
		PHASE.set(7);
		w.field_levels(&mut s, turbo);
		PHASE.set(8);
		w.field_overlay(&mut s);
		PHASE.set(9);
		if w.field_end(s, t, r, frame_ns).is_break() {
			break;
		}
		PHASE.set(10);
	}
	PHASE.set(12);
	w.finish();
}
