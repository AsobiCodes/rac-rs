//! [LV3] The floating rocks: the packed meshes and texture, and the lifecycle (rocks.rs `state`, the twin of lavafx.wgsl `rock_at`).

use super::super::rocks::*;

const LAT: (f32, u32) = (4.5, 10);

#[test]
fn the_rock_meshes_unpack_closed_outward_and_inside_their_bounds() {
	let v = verts().expect("lavarocks.bin.z unpacks");
	assert_eq!(v.len(), (VARIANTS * VERTS * 3) as usize);
	let sn16 = |w: u32, hi: bool| ((if hi { w >> 16 } else { w & 0xffff }) as u16 as i16) as f32 / 32767.0;
	let sn8 = |w: u32, k: u32| ((w >> (8 * k)) as u8 as i8) as f32 / 127.0;
	for var in 0..VARIANTS as usize {
		let vs = &v[var * VERTS as usize * 3..(var + 1) * VERTS as usize * 3];
		let p: Vec<[f32; 3]> = vs.chunks_exact(3).map(|w| [sn16(w[0], false), sn16(w[0], true), sn16(w[1], false)]).collect();
		let zmax = p.iter().map(|p| p[2]).fold(f32::MIN, f32::max);
		assert!((zmax - TOP).abs() < 2e-3, "variant {var}: top {zmax}");
		assert!(p.iter().all(|p| p[2] >= -1.0 && p[0].hypot(p[1]) <= 1.001), "variant {var}: bounds");
		let mut outward = 0;
		for (t, w) in p.chunks_exact(3).zip(vs.chunks_exact(9)) {
			let n = [sn8(w[2], 0), sn8(w[2], 1), sn8(w[2], 2)];
			let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
			assert!((0.95..1.05).contains(&len), "variant {var}: normal length {len}");
			let e1 = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
			let e2 = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
			let f = [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]];
			outward += (f[0] * n[0] + f[1] * n[1] + f[2] * n[2] >= 0.0) as u32;
		}
		assert!(outward * 100 >= (VERTS / 3) * 97, "variant {var}: {outward} of {} faces wind outward (CCW, back faces culled)", VERTS / 3);
	}
	let l = tex_levels();
	assert_eq!((l.len(), l[0].len()), (9, (TEX_SIDE * TEX_SIDE * 4) as usize));
	assert!(l[0].chunks_exact(4).any(|p| p[1] > 200) && l[0].chunks_exact(4).any(|p| p[0] > 100), "the detail texture is not the fallback");
}

#[test]
fn the_lattice_drifts_with_the_tile_flow_and_the_window_holds_the_look_point() {
	let (c, k) = lattice(9.0, 5);
	assert!((c * k as f32 - 45.0).abs() < 1e-3 && (3.0..3.5).contains(&c), "{c} x {k}");
	assert_eq!(lattice(9.0, 0), (3.2, 0));
	let (side, dens) = window(3);
	assert!(side >= 14 && (0.5..0.8).contains(&dens));
	let eye = [100.0, -40.0, 8.0];
	for t in [0.0, 200.0, 511.0] {
		let b = window_base(eye, [0.0, 1.0, 0.0], (1.0, 0.0), (c, k), side, t);
		// The look point (`AHEAD` ahead) in the moving lattice's cells lies in the middle of the window.
		let cx = ((eye[0] - k as f32 * c * t / 512.0) / c).floor() as i32;
		let cy = ((eye[1] + AHEAD) / c).floor() as i32;
		assert_eq!([cx - b[0], cy - b[1]], [side as i32 / 2, side as i32 / 2]);
	}
}

fn cells() -> impl Iterator<Item = [i32; 2]> {
	(-13..13).flat_map(|x| (-7..7).map(move |y| [x * 3 + 1, y * 5 - 2]))
}

#[test]
fn a_rock_never_pops_and_never_jumps_while_it_shows() {
	let dt = 0.05f32;
	let v = LAT.0 * LAT.1 as f32 / 512.0;
	let (mut shown, mut lives, mut dips, mut founders) = (0u32, 0u32, 0u32, 0u32);
	for c in cells() {
		let mut a = state(c, 0.0, LAT, 1.0);
		let mut was_dip = false;
		for i in 1..=(512.0 / dt) as u32 {
			let b = state(c, i as f32 * dt, LAT, 1.0);
			let same = a.variant == b.variant && a.size == b.size && a.present == b.present;
			if !same {
				// A new life: the old and the new rock are both wholly under the lava.
				assert!(!a.above() && !b.above(), "cell {c:?} t {}: identity changed while shown ({a:?} -> {b:?})", i as f32 * dt);
				lives += 1;
				was_dip = false;
			}
			if a.above() && b.above() {
				shown += 1;
				let dq = (b.q[0] - a.q[0] - v * dt).abs() + (b.q[1] - a.q[1]).abs();
				assert!(dq < 1e-3, "cell {c:?}: the drift jumped by {dq}");
				assert!((b.centre_z() - a.centre_z()).abs() < 0.06 && (b.scale() - a.scale()).abs() < 0.01, "cell {c:?}: height / size jump");
				assert!((b.yaw - a.yaw).abs() < 0.01 && (b.tilt - a.tilt).abs() < 0.02, "cell {c:?}: turn jump");
			}
			if b.present && b.sink > 0.2 && b.sink < 0.8 && b.above() && !was_dip {
				was_dip = true;
				dips += 1;
			}
			if b.present && b.sink == 1.0 && a.sink < 1.0 && b.temp > 0.85 {
				founders += 1;
			}
			// Sink depth bounded: never deeper than the full sink, and a full sink is wholly under.
			assert!(b.centre_z() >= b.size * (FLOAT_Z - SINK_Z - BOB_Z) - 1e-5);
			if b.sink >= 1.0 {
				assert!(!b.above(), "cell {c:?}: a fully sunk rock shows");
			}
			a = b;
		}
	}
	assert!(shown > 100_000 && lives > 1000 && dips > 100 && founders > 100, "the mix: {shown} shown steps, {lives} lives, {dips} dips, {founders} sinkings");
}

#[test]
fn the_loop_wraps_without_a_seam() {
	let (c, k) = LAT;
	for cell in cells() {
		let end = state(cell, 512.0 - 1e-3, (c, k), 0.7);
		// At the wrap the lattice has moved K cells: cell + K at t = 0 stands where `cell` stands at t = 512.
		let start = state([cell[0] + k as i32, cell[1]], 0.0, (c, k), 0.7);
		assert_eq!((end.present, end.variant, end.size), (start.present, start.variant, start.size), "cell {cell:?}");
		let d = (end.q[0] - start.q[0]).abs() + (end.q[1] - start.q[1]).abs();
		assert!(d < 0.01, "cell {cell:?}: position seam {d}");
		assert!((end.sink - start.sink).abs() < 0.01 && (end.centre_z() - start.centre_z()).abs() < 0.01, "cell {cell:?}: height seam");
	}
}

#[test]
fn a_rocks_whole_drift_path_is_its_life_and_the_density_holds() {
	let mut present = 0;
	let all = cells().count();
	for c in cells() {
		let r = state(c, 123.0, LAT, 0.6);
		present += r.present as usize;
		// The path's ends bracket the rock and run along the flow.
		assert!(r.q0[0] <= r.q[0] + 1e-3 && r.q[0] <= r.q1[0] + 1e-3 && r.q0[1] == r.q[1] && r.q1[1] == r.q[1]);
		assert!(r.size >= 0.55 && r.size <= 0.5 * LAT.0 + 1e-6);
	}
	let share = present as f32 / all as f32;
	assert!((0.5..0.7).contains(&share), "share of cells with a rock: {share}");
}
