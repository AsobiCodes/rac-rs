//! [PC] Snow & sand, build 88 (b88\D\DESIGN.md section 3; handoff_D "STAGE D2e" step 1): the snow layer's mesh worker and its
//! double-buffered upload. A rebuild of the layer (LODs + tessellation) took 9-13 ms on the render thread about every 50 walking
//! fields; now a worker thread owns the `LayerMesh` and builds it, the render thread only sends the surface's snow triangles (once
//! per surface) and the eye (every `EYE_STEP_M`), then copies a finished mesh into the BACK buffers in pieces of at most `PIECE`
//! bytes per frame and swaps them to the front when all of it is in. The front is drawn meanwhile. RAC_SNOW_LOG=1: the worker's
//! build time, the pieces per swap and the slowest piece on the render thread.

use super::super::GatedQueue;
use super::layer_mesh::{Built, LayerMesh};
use super::crater_mesh::{self, CraterMesh};
use super::surface::Tri;
use crate::ground_crater::Crater;
use crate::ground_rows::GroundKind;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::time::Instant;

/// The most bytes written into the back buffers per frame.
pub const PIECE: usize = 1 << 20;
/// The eye moves this far (m) before the worker is asked for the LODs again.
pub const EYE_STEP_M: f32 = 0.5;

enum Job {
	/// A new surface: its snow triangles and ([b109 S]) the faces the layer leaves uncovered.
	Surface(u64, Vec<Tri>, std::sync::Arc<super::keep_clear::Keep>),
	/// The LODs at the eye: eye, draw range, extra coarsening, triangle cap, [b110 K] m5 the keep reach in force and the keep's
	/// `stamp` (a tie's keep faces came or went: build again).
	Eye([f32; 3], f32, u32, usize, f32, u32),
}

/// The worker's answer to an `Eye` job: the surface it holds, the mesh (None = the LODs did not change) and its time (ms).
struct Done {
	surface: Option<u64>,
	built: Option<Built>,
	ms: f32,
}

/// The layer's mesh worker (one thread; it ends when this is dropped).
pub(super) struct LayerJob {
	tx: Sender<Job>,
	rx: Receiver<Done>,
	surface: Option<u64>,
	/// An `Eye` job is in flight.
	busy: bool,
	/// The last `Eye` job's eye and parameters.
	asked: Option<Asked>,
}

/// An `Eye` job's eye, range, coarsening, cap, keep reach and keep `stamp`.
type Asked = ([f32; 3], f32, u32, usize, f32, u32);

/// What a frame's `tick` brought: the surface changed (the front is stale) and / or a finished mesh (+ the worker's ms).
pub(super) struct Tick {
	pub new_surface: bool,
	pub built: Option<(Built, f32)>,
}

fn work(rx: Receiver<Job>, tx: Sender<Done>) {
	let mut mesh: Option<LayerMesh> = None;
	let mut params: Option<(f32, u32, usize, f32, u32)> = None;
	while let Ok(job) = rx.recv() {
		match job {
			Job::Surface(id, tris, keep) => {
				let t0 = Instant::now();
				let n = tris.len();
				mesh = Some(LayerMesh::from_tris(id, tris).with_keep(keep));
				params = None;
				if super::log() >= 1 {
					eprintln!("snow: layer worker: surface {id:#x} {n} snow tris prepared in {:.1} ms", t0.elapsed().as_secs_f32() * 1000.0);
				}
			}
			Job::Eye(eye, range, coarse, cap, reach, stamp) => {
				let t0 = Instant::now();
				let (surface, built) = match mesh.as_mut() {
					Some(m) => {
						let fresh = params != Some((range, coarse, cap, reach, stamp));
						params = Some((range, coarse, cap, reach, stamp));
						m.set_keep_reach(reach);
						let changed = m.update(eye, range) | fresh;
						(Some(m.surface), changed.then(|| m.build(coarse, cap)))
					}
					None => (None, None),
				};
				if tx.send(Done { surface, built, ms: t0.elapsed().as_secs_f32() * 1000.0 }).is_err() {
					return;
				}
			}
		}
	}
}

impl LayerJob {
	/// Starts the worker; None if the thread cannot be made (the layer is then not drawn).
	pub fn new() -> Option<LayerJob> {
		let (tx, jobs) = channel();
		let (answers, rx) = channel();
		std::thread::Builder::new().name("snow layer".into()).spawn(move || work(jobs, answers)).ok()?;
		Some(LayerJob { tx, rx, surface: None, busy: false, asked: None })
	}

	/// The frame's step: a new surface goes to the worker, finished meshes come back, and while `idle` (no copy in progress) and
	/// nothing is in flight the eye goes out again once it moved `EYE_STEP_M` or the parameters changed.
	pub fn tick(&mut self, surf: &super::Surface, eye: [f32; 3], range: f32, coarse: u32, cap: usize, idle: bool) -> Tick {
		let mut t = Tick { new_surface: false, built: None };
		if self.surface != Some(surf.id) {
			let tris: Vec<Tri> = surf.tris.iter().filter(|t| t.kind == GroundKind::Snow).copied().collect();
			if self.tx.send(Job::Surface(surf.id, tris, surf.keep.clone())).is_err() {
				return t;
			}
			self.surface = Some(surf.id);
			self.asked = None;
			t.new_surface = true;
		}
		while let Ok(d) = self.rx.try_recv() {
			self.busy = false;
			match d.built {
				Some(b) if d.surface == self.surface => {
					if super::log() >= 1 {
						eprintln!("snow: layer worker: {} verts {} tris in {:.1} ms", b.verts.len(), b.idx.len() / 3, d.ms);
					}
					t.built = Some((b, d.ms));
				}
				_ => {}
			}
		}
		// [b110 K] m5: the snow depth in force (an options reload changes it without a level load) and the keep's tie switches.
		let (reach, stamp) = (crate::ground_tune::get().snow_depth_m() + super::keep_clear::OVER, surf.keep.stamp());
		let moved = |a: &Asked| {
			let d = [eye[0] - a.0[0], eye[1] - a.0[1], eye[2] - a.0[2]];
			d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > EYE_STEP_M * EYE_STEP_M || (a.1, a.2, a.3, a.4, a.5) != (range, coarse, cap, reach, stamp)
		};
		// [b114 R] RV113 m2: no eye before the keep set is there (a late Keep, keep_job.rs): the worker would wait for it in `factor_at`
		// while `set_tie` bumps no stamp meanwhile; the first build, asked after it from this thread, reads every tie bit set before.
		if idle && !self.busy && t.built.is_none() && surf.keep.ready() && self.asked.as_ref().is_none_or(moved) && self.tx.send(Job::Eye(eye, range, coarse, cap, reach, stamp)).is_ok() {
			self.busy = true;
			self.asked = Some((eye, range, coarse, cap, reach, stamp));
		}
		t
	}
}

/// One vertex + index buffer pair and the runs it holds.
#[derive(Default)]
struct Bufs {
	vbuf: Option<(wgpu::Buffer, u64)>,
	ibuf: Option<(wgpu::Buffer, u64)>,
	count: u32,
	runs: Vec<(u32, u32, u32)>,
	/// [b106 FPS1b] The index stamp of the indices `ibuf` holds (crater_mesh.rs `CraterMesh::geom`); None = not known.
	geom: Option<u64>,
}

/// A mesh being copied into the back buffers: bytes written so far (vertices, indices), pieces, the slowest piece (ms).
struct Stage {
	built: Built,
	at: (usize, usize),
	pieces: u32,
	worst: f32,
	worker: f32,
	/// [b106 FPS1b] Its index stamp (None: the snow layer); the back already held these indices (only the vertices were copied).
	geom: Option<u64>,
	idx_kept: bool,
}

/// The layer's front (drawn) and back (being filled) buffers.
#[derive(Default)]
pub(super) struct LayerBufs {
	front: Bufs,
	back: Bufs,
	stage: Option<Stage>,
}

/// A buffer of at least `need` bytes with `usage` in `slot` (grown to a power of two).
fn grow<'a>(device: &wgpu::Device, slot: &'a mut Option<(wgpu::Buffer, u64)>, need: u64, usage: wgpu::BufferUsages, label: &str) -> &'a wgpu::Buffer {
	if slot.as_ref().is_none_or(|s| s.1 < need) {
		let size = need.next_power_of_two().max(4096);
		*slot = Some((device.create_buffer(&wgpu::BufferDescriptor { label: Some(label), size, usage: usage | wgpu::BufferUsages::COPY_DST, mapped_at_creation: false }), size));
	}
	&slot.as_ref().expect("made").0
}

impl LayerBufs {
	/// Nothing drawn and nothing being copied (a new surface, the layer switched off).
	pub fn clear(&mut self) {
		self.front.count = 0;
		self.front.runs.clear();
		self.stage = None;
	}

	/// No copy in progress.
	pub fn idle(&self) -> bool {
		self.stage.is_none()
	}

	/// Something to draw.
	pub fn shown(&self) -> bool {
		self.front.count > 0
	}

	/// Starts copying `built` (the worker took `worker` ms) into the back buffers. [b106 FPS1b] `geom`: its index stamp (crater
	/// mesh), None = unknown (the snow layer: always copied whole).
	pub fn start(&mut self, built: Built, worker: f32, geom: Option<u64>) {
		self.stage = Some(Stage { built, at: (0, 0), pieces: 0, worst: 0.0, worker, geom, idx_kept: false });
	}

	/// Writes at most `PIECE` bytes of the staged mesh into the back buffers; swaps them to the front when all of it is in (true = it
	/// swapped this call; [b90] K3: the crater rows are promoted on exactly that swap). `what` names the mesh in the buffer labels and
	/// the RAC_SNOW_LOG line ("layer", "craters").
	pub fn pump(&mut self, device: &wgpu::Device, queue: &GatedQueue, what: &str) -> bool {
		let Some(st) = self.stage.as_mut() else { return false };
		let t0 = Instant::now();
		let (vb, ib) = (st.built.verts.len() * std::mem::size_of::<super::layer_mesh::Vert>(), st.built.idx.len() * 4);
		if st.pieces == 0 {
			grow(device, &mut self.back.vbuf, vb.max(64) as u64, wgpu::BufferUsages::VERTEX, what);
			let ineed = ib.max(4) as u64;
			if self.back.ibuf.as_ref().is_none_or(|s| s.1 < ineed) {
				self.back.geom = None;
			}
			grow(device, &mut self.back.ibuf, ineed, wgpu::BufferUsages::INDEX, what);
			if st.geom.is_some() && st.geom == self.back.geom {
				// [b106 FPS1b] The back already holds these very indices (the same stamp: the same bytes, the same length).
				st.at.1 = ib;
				st.idx_kept = true;
			} else {
				// Its indices are overwritten from here on: not known until the swap.
				self.back.geom = None;
			}
		}
		let mut budget = PIECE;
		if st.at.0 < vb {
			let n = (vb - st.at.0).min(budget);
			let bytes: &[u8] = bytemuck::cast_slice(&st.built.verts);
			queue.write_buffer(&self.back.vbuf.as_ref().expect("made").0, st.at.0 as u64, &bytes[st.at.0..st.at.0 + n]);
			st.at.0 += n;
			budget -= n;
		}
		if budget > 0 && st.at.1 < ib {
			let n = (ib - st.at.1).min(budget);
			let bytes: &[u8] = bytemuck::cast_slice(&st.built.idx);
			queue.write_buffer(&self.back.ibuf.as_ref().expect("made").0, st.at.1 as u64, &bytes[st.at.1..st.at.1 + n]);
			st.at.1 += n;
		}
		st.pieces += 1;
		st.worst = st.worst.max(t0.elapsed().as_secs_f32() * 1000.0);
		if st.at.0 >= vb && st.at.1 >= ib {
			let st = self.stage.take().expect("staged");
			self.back.count = st.built.idx.len() as u32;
			self.back.runs = st.built.runs;
			self.back.geom = st.geom;
			std::mem::swap(&mut self.front, &mut self.back);
			if super::log() >= 1 {
				let kept = if st.idx_kept { ", indices kept" } else { "" };
				eprintln!("snow: {what} swap {} tris in {} runs: worker {:.1} ms, {} pieces, slowest piece {:.2} ms (render thread){kept}", self.front.count / 3, self.front.runs.len(), st.worker, st.pieces, st.worst);
			}
			return true;
		}
		false
	}

	/// Draws the front mesh run by run; `bind` sets bind group 1 for a run's texture slot key.
	pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>, mut bind: impl FnMut(&mut wgpu::RenderPass<'_>, u32)) {
		if let (true, Some(v), Some(i)) = (self.front.count > 0, self.front.vbuf.as_ref(), self.front.ibuf.as_ref()) {
			pass.set_vertex_buffer(0, v.0.slice(..));
			pass.set_index_buffer(i.0.slice(..), wgpu::IndexFormat::Uint32);
			for &(key, first, n) in &self.front.runs {
				if n > 0 {
					bind(pass, key);
					pass.draw_indexed(first..first + n, 0, 0..1);
				}
			}
		}
	}
}

// ---- Build 89 (review 88 A-M2): the sand crater mesh worker. Build 88 built the crater mesh (`crater_mesh::build`: the ground fit
// per crater, clipping, tessellation) on the render thread whenever the crater list changed; now its own thread builds it and the
// render thread sends the surface's listed triangles (once per surface; [b91] K m2: all of them when it has sand, so the worker's
// `fit` sees the same ground as the source's `accept`) and the crater list (when it changes), then copies the finished mesh in pieces
// (`LayerBufs`, as the snow layer).

enum CraterWork {
	/// A new surface: all its listed triangles in the surface's order (none when it has no sand). [b91] K m2 (review 90 A-m2): build
	/// 89 / 90 sent the sand alone, so where snow or another floor lies within a probe's reach over the sand the worker's `fit`
	/// differed from the source's (`accept` over the whole listed ground): a crater shown cut short or not at all while it dents.
	Surface(u64, Vec<Tri>, Vec<[[f32; 3]; 3]>),
	/// A crater list (its sequence number).
	Craters(u64, Vec<Crater>),
}

/// The crater worker's answer: the surface and list (sequence) it was built for, the mesh, the worker's ms.
pub(super) struct CraterDone {
	pub surface: u64,
	pub seq: u64,
	pub mesh: CraterMesh,
	pub ms: f32,
}

fn crater_work(rx: Receiver<CraterWork>, tx: Sender<CraterDone>) {
	let mut surf = super::Surface::default();
	// [b106 FPS1b] The last build (crater_mesh.rs `build_reusing`): a settle step keeps its plan and the vertices away from it.
	let mut last: Option<crater_mesh::Last> = None;
	while let Ok(first) = rx.recv() {
		// Everything queued: a surface drops an older list, only the last list is built.
		let mut list = None;
		let mut next = Some(first);
		while let Some(job) = next.take().or_else(|| rx.try_recv().ok()) {
			match job {
				CraterWork::Surface(id, tris, over) => {
					surf = super::Surface::default();
					surf.id = id;
					for t in tris {
						surf.push(t);
					}
					surf.mark_over(over.into_iter()); // [b132 K] the same faces, kept again over the same ground
					list = None;
					last = None;
				}
				CraterWork::Craters(seq, l) => list = Some((seq, l)),
			}
		}
		let Some((seq, list)) = list else { continue };
		let t0 = Instant::now();
		let mesh = crater_mesh::build_reusing(&surf, &list, crater_mesh::CAP, &mut last);
		let ms = t0.elapsed().as_secs_f32() * 1000.0;
		if super::log() >= 1 {
			let (kept, n) = last.as_ref().map_or((false, 0), |l| (l.kept_plan, l.built_verts));
			let how = if kept { format!("plan kept, {n} of {} vertices changed", mesh.built.verts.len()) } else { "from scratch".to_string() };
			eprintln!("snow: crater worker: {} craters ({} shown) {} tris in {ms:.1} ms ({how})", list.len(), mesh.shown, mesh.built.idx.len() / 3);
		}
		if tx.send(CraterDone { surface: surf.id, seq, mesh, ms }).is_err() {
			return;
		}
	}
}

/// The crater mesh's worker (one thread "sand craters"; it ends when this is dropped).
pub(super) struct CraterJob {
	tx: Sender<CraterWork>,
	rx: Receiver<CraterDone>,
	surface: Option<u64>,
	/// The last list's sequence number; answers older than `floor` are dropped (the list was cleared since).
	seq: u64,
	floor: u64,
}

impl CraterJob {
	/// Starts the worker; None if the thread cannot be made (no crater mesh then).
	pub fn new() -> Option<CraterJob> {
		let (tx, jobs) = channel();
		let (answers, rx) = channel();
		std::thread::Builder::new().name("sand craters".into()).spawn(move || crater_work(jobs, answers)).ok()?;
		Some(CraterJob { tx, rx, surface: None, seq: 0, floor: 0 })
	}

	/// The frame's step: a new surface sends its listed triangles (and the list again), a list other than `sent` goes out (then
	/// `sent` = it); returns (the surface changed: the shown mesh is stale, the newest finished mesh for this surface).
	pub fn tick(&mut self, surf: &super::Surface, craters: &[Crater], sent: &mut Vec<Crater>) -> (bool, Option<CraterDone>) {
		let mut new_surface = false;
		if self.surface != Some(surf.id) {
			// [b91] K m2: re-pushed in the same order, the worker's surface has the same tiles in the same order as this one, so its
			// `fit` gives the source's answers bit for bit (`crater_mesh::plan` keeps only the diggable triangles itself; [b103] R43: snow too).
			let tris: Vec<Tri> = if surf.tris.iter().any(|t| crate::ground_crater::diggable(t.kind)) { surf.tris.clone() } else { Vec::new() };
			let over = if tris.is_empty() { Vec::new() } else { surf.over.clone() };
			if self.tx.send(CraterWork::Surface(surf.id, tris, over)).is_err() {
				return (false, None);
			}
			self.surface = Some(surf.id);
			self.floor = self.seq + 1;
			sent.clear();
			new_surface = true;
		}
		if !craters.is_empty() && craters != &sent[..] {
			self.seq += 1;
			if self.tx.send(CraterWork::Craters(self.seq, craters.to_vec())).is_ok() {
				*sent = craters.to_vec();
			}
		}
		let mut best: Option<CraterDone> = None;
		while let Ok(d) = self.rx.try_recv() {
			if Some(d.surface) == self.surface && d.seq >= self.floor && best.as_ref().is_none_or(|b| d.seq > b.seq) {
				best = Some(d);
			}
		}
		(new_surface, best)
	}

	/// The list went empty: answers still in flight are dropped, the next list goes out again.
	pub fn forget(&mut self, sent: &mut Vec<Crater>) {
		self.floor = self.seq + 1;
		sent.clear();
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use super::super::Surface;

	#[test]
	fn the_worker_builds_once_per_change_and_answers_every_eye() {
		let p = |x: f32, y: f32| [x, y, 0.0];
		let mut tris = Vec::new();
		for (x, y) in [(0.0, 0.0), (4.0, 0.0), (0.0, 4.0), (4.0, 4.0)] {
			tris.push(Tri::plain([p(x, y), p(x + 4.0, y), p(x, y + 4.0)], GroundKind::Snow, [1.0; 3]));
			tris.push(Tri::plain([p(x + 4.0, y), p(x + 4.0, y + 4.0), p(x, y + 4.0)], GroundKind::Snow, [1.0; 3]));
		}
		let mut surf = Surface::default();
		(surf.tris, surf.id) = (tris, 7);
		let mut job = LayerJob::new().expect("thread");
		let t = job.tick(&surf, [4.0, 4.0, 1.0], 40.0, 0, 100_000, true);
		assert!(t.new_surface && t.built.is_none() && job.busy);
		let d = job.rx.recv_timeout(std::time::Duration::from_secs(10)).expect("answer");
		assert_eq!(d.surface, Some(7));
		assert!(d.built.as_ref().is_some_and(|b| !b.idx.is_empty()), "the first eye builds");
		job.busy = false;
		// The eye moved less than the step: nothing asked.
		let t = job.tick(&surf, [4.1, 4.0, 1.0], 40.0, 0, 100_000, true);
		assert!(!t.new_surface && !job.busy);
		// New parameters: asked again, answered without a rebuild only when nothing changed.
		job.tick(&surf, [4.1, 4.0, 1.0], 40.0, 1, 100_000, true);
		assert!(job.busy);
		let d = job.rx.recv_timeout(std::time::Duration::from_secs(10)).expect("answer");
		assert!(d.built.is_some(), "new parameters rebuild");
	}

	#[test]
	fn no_eye_goes_out_before_a_late_keep_set_and_its_early_tie_bits_bump_nothing_b114_r() {
		// [b114 R] RV113 m2: a late Keep (keep_job.rs `spawn`): no `Eye` job until its set is there, an early `set_tie` records the
		// bit without a stamp bump, and the first build after the set is the only one (no second build per arrival).
		use super::super::keep_clear::{Keep, TIE_MOVED};
		let p = |x: f32, y: f32| [x, y, 0.0];
		let mut surf = Surface::default();
		surf.tris.push(Tri::plain([p(0.0, 0.0), p(4.0, 0.0), p(0.0, 4.0)], GroundKind::Snow, [1.0; 3]));
		surf.tris.push(Tri::plain([p(4.0, 0.0), p(4.0, 4.0), p(0.0, 4.0)], GroundKind::Snow, [1.0; 3]));
		surf.id = 13;
		let (keep, late) = Keep::late(0.45, 0.75, 4);
		surf.keep = std::sync::Arc::new(keep);
		let mut job = LayerJob::new().expect("thread");
		let eye = [2.0, 2.0, 1.0];
		let t = job.tick(&surf, eye, 40.0, 0, 100_000, true);
		assert!(t.new_surface && !job.busy, "the surface goes out, no eye before the keep set");
		assert!(!surf.keep.set_tie(2, TIE_MOVED, true), "an early tie bit: recorded, no change answered");
		assert_eq!(surf.keep.stamp(), 0, "and no stamp bump");
		job.tick(&surf, eye, 40.0, 0, 100_000, true);
		assert!(!job.busy, "still no set: still no eye");
		assert!(late.cell.set(Keep::default()).is_ok());
		job.tick(&surf, eye, 40.0, 0, 100_000, true);
		assert!(job.busy, "the set is there: the first eye goes out");
		let d = job.rx.recv_timeout(std::time::Duration::from_secs(10)).expect("answer");
		assert!(d.built.is_some(), "the first eye builds");
		job.busy = false;
		job.tick(&surf, eye, 40.0, 0, 100_000, true);
		assert!(!job.busy, "the same eye, the same stamp: no second build");
	}

	#[test]
	fn the_crater_worker_builds_the_last_list_and_drops_answers_after_a_clear() {
		let p = |x: f32, y: f32| [x, y, 0.0];
		let mut surf = Surface::default();
		surf.id = 9;
		for j in -2..2 {
			for i in -2..2 {
				let (x, y) = (i as f32 * 2.0, j as f32 * 2.0);
				surf.push(Tri::plain([p(x, y), p(x + 2.0, y), p(x + 2.0, y + 2.0)], GroundKind::Sand, [0.6; 3]));
				surf.push(Tri::plain([p(x, y), p(x + 2.0, y + 2.0), p(x, y + 2.0)], GroundKind::Sand, [0.6; 3]));
			}
		}
		let c = Crater::sized([0.3, 0.2, 0.0], 1.2, 0.32).expect("crater");
		let mut job = CraterJob::new().expect("thread");
		let mut sent = Vec::new();
		let (fresh, done) = job.tick(&surf, &[c], &mut sent);
		assert!(fresh && done.is_none() && sent == vec![c], "a new surface: the sand and the list go out, nothing back yet");
		let d = job.rx.recv_timeout(std::time::Duration::from_secs(10)).expect("answer");
		assert_eq!((d.surface, d.seq), (9, 1));
		assert!(d.mesh.shown == 1 && !d.mesh.built.idx.is_empty(), "the worker built the bowl");
		// The same list again: nothing sent.
		let (fresh, _) = job.tick(&surf, &[c], &mut sent);
		assert!(!fresh && job.seq == 1);
		// A new list, then a clear: its answer is older than the floor.
		let c2 = Crater::sized([-0.5, 0.1, 0.0], 0.8, 0.22).expect("crater");
		job.tick(&surf, &[c, c2], &mut sent);
		assert_eq!(job.seq, 2);
		job.forget(&mut sent);
		assert!(sent.is_empty() && job.floor > 2);
		let d = job.rx.recv_timeout(std::time::Duration::from_secs(10)).expect("answer");
		assert!(d.seq < job.floor, "dropped by `tick`");
	}

	#[test]
	fn the_crater_worker_builds_a_snow_crater_on_snow_alone() {
		// [b103] R43: a level whose listed ground is snow only (Grelbin): the surface goes out and the bowl is built.
		let p = |x: f32, y: f32| [x, y, 0.0];
		let mut surf = Surface::default();
		surf.id = 11;
		for j in -2..2 {
			for i in -2..2 {
				let (x, y) = (i as f32 * 2.0, j as f32 * 2.0);
				surf.push(Tri::plain([p(x, y), p(x + 2.0, y), p(x + 2.0, y + 2.0)], GroundKind::Snow, [0.6; 3]));
				surf.push(Tri::plain([p(x, y), p(x + 2.0, y + 2.0), p(x, y + 2.0)], GroundKind::Snow, [0.6; 3]));
			}
		}
		let c = Crater::sized([0.3, 0.2, 0.0], 1.2, 0.6).expect("crater");
		let mut job = CraterJob::new().expect("thread");
		let mut sent = Vec::new();
		let (fresh, _) = job.tick(&surf, &[c], &mut sent);
		assert!(fresh && sent == vec![c], "snow ground is diggable: the surface and the list go out");
		let d = job.rx.recv_timeout(std::time::Duration::from_secs(10)).expect("answer");
		assert!(d.mesh.shown == 1 && !d.mesh.built.idx.is_empty(), "the worker built the snow bowl");
	}
}
