//! [PC] b137 R: which of a field's line segments are the game's rain, and what that rain is (amount, fall direction, length, colour).
//! Game-neutral: a pack hands its world line segments (R&C2: the effect program's untextured lines, rac2 host/ov_rain.rs; the effect
//! pool's lines, gpu/particle_fx.rs); a field rains when enough of them are long, steep and parallel. Sparks are short, point every way
//! and come in small bursts, so they never make a rain field; a steep spark inside a rain field is taken as a drop (hidden with it).

/// One world line segment of a field and its colour (rgb 0..1, alpha = the blend factor 0..1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seg {
	pub a: [f32; 3],
	pub b: [f32; 3],
	pub rgba: [f32; 4],
}

/// The game's rain of one field.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rain {
	/// Rain streaks the game drew.
	pub n: u32,
	/// Unit fall direction (z < 0: down, the wind's slant in x / y).
	pub dir: [f32; 3],
	/// Mean streak length (m).
	pub len: f32,
	/// Mean colour (rgb) and blend factor (alpha) of the game's streaks.
	pub rgba: [f32; 4],
	/// Mean horizontal distance of the streaks from the eye (m): how far out the game's rain volume reaches.
	pub reach: f32,
}

/// Streak length the game's rain can have (m).
pub const MIN_LEN: f32 = 0.08;
pub const MAX_LEN: f32 = 14.0;
/// A streak falls at least this steeply (|dz| / length).
pub const STEEP: f32 = 0.6;
/// Fewest streaks of one field that make rain.
pub const MIN_N: usize = 10;
/// The streaks agree on their direction: the length of their mean unit direction.
pub const COHERENT: f32 = 0.85;
/// A streak belongs to the field's rain when its direction is within this cosine of the rain's.
pub const SAME_DIR: f32 = 0.8;

/// The unit fall direction of a steep segment of a plausible length (pointing down), None for anything else.
pub fn streak_dir(s: &Seg) -> Option<[f32; 3]> {
	let d = [s.b[0] - s.a[0], s.b[1] - s.a[1], s.b[2] - s.a[2]];
	let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
	if !(MIN_LEN..=MAX_LEN).contains(&len) || d[2].abs() < STEEP * len {
		return None;
	}
	let k = if d[2] < 0.0 { 1.0 / len } else { -1.0 / len };
	Some(d.map(|x| x * k))
}

/// The rain of a field's segments (None: the field does not rain).
pub fn detect(segs: &[Seg], eye: [f32; 3]) -> Option<Rain> {
	let (mut n, mut sum, mut len, mut col, mut reach) = (0usize, [0.0f32; 3], 0.0f32, [0.0f32; 4], 0.0f32);
	for s in segs {
		let Some(d) = streak_dir(s) else { continue };
		n += 1;
		(0..3).for_each(|k| sum[k] += d[k]);
		let l: f32 = (0..3).map(|k| (s.b[k] - s.a[k]).powi(2)).sum::<f32>().sqrt();
		len += l;
		(0..4).for_each(|k| col[k] += s.rgba[k]);
		reach += ((s.a[0] - eye[0]).powi(2) + (s.a[1] - eye[1]).powi(2)).sqrt();
	}
	if n < MIN_N {
		return None;
	}
	let k = 1.0 / n as f32;
	let m = sum.map(|x| x * k);
	let ml = (m[0] * m[0] + m[1] * m[1] + m[2] * m[2]).sqrt();
	if ml < COHERENT {
		return None;
	}
	Some(Rain { n: n as u32, dir: m.map(|x| x / ml), len: len * k, rgba: col.map(|x| x * k), reach: reach * k })
}

/// Per segment: is it a drop of `rain` (the segments to hide while the Enhanced rain draws)?
pub fn drops(segs: &[Seg], rain: &Rain) -> Vec<bool> {
	segs.iter().map(|s| streak_dir(s).is_some_and(|d| d[0] * rain.dir[0] + d[1] * rain.dir[1] + d[2] * rain.dir[2] >= SAME_DIR)).collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	fn seg(x: f32, y: f32, dx: f32, dz: f32) -> Seg {
		Seg { a: [x, y, 10.0], b: [x + dx, y, 10.0 + dz], rgba: [0.5, 0.55, 0.6, 0.5] }
	}

	/// Many long steep parallel lines are rain; its direction points down with the slant, both line orders give the same.
	#[test]
	fn steep_parallel_lines_are_rain() {
		let mut v: Vec<Seg> = (0..40).map(|i| seg(i as f32, 3.0, 0.2, -1.0)).collect();
		v.extend((0..10).map(|i| {
			let s = seg(i as f32, -3.0, 0.2, -1.0);
			Seg { a: s.b, b: s.a, ..s }
		}));
		let r = detect(&v, [0.0, 0.0, 10.0]).expect("rain");
		assert_eq!(r.n, 50);
		assert!(r.dir[2] < -0.97 && r.dir[0] > 0.15, "{:?}", r.dir);
		assert!((r.len - (1.04f32).sqrt()).abs() < 1e-3);
		assert!((r.rgba[3] - 0.5).abs() < 1e-5);
		assert!(drops(&v, &r).iter().all(|&d| d));
	}

	/// A spark burst (short, every direction) and a few steep lines are no rain; flat lines are never drops.
	#[test]
	fn sparks_and_few_lines_are_not_rain() {
		let burst: Vec<Seg> = (0..60).map(|i| {
			let a = i as f32 * 0.7;
			Seg { a: [0.0; 3], b: [a.cos() * 0.3, a.sin() * 0.3, (a * 1.3).sin() * 0.3], rgba: [1.0; 4] }
		}).collect();
		assert!(detect(&burst, [0.0; 3]).is_none());
		let few: Vec<Seg> = (0..MIN_N - 1).map(|i| seg(i as f32, 0.0, 0.0, -1.0)).collect();
		assert!(detect(&few, [0.0; 3]).is_none());
		let scattered: Vec<Seg> = (0..30).map(|i| seg(i as f32, 0.0, if i % 2 == 0 { 1.2 } else { -1.2 }, if i % 3 == 0 { 1.0 } else { -1.0 })).collect();
		assert!(detect(&scattered, [0.0; 3]).is_none(), "steep but not parallel");
		let r = Rain { n: 20, dir: [0.0, 0.0, -1.0], len: 1.0, rgba: [1.0; 4], reach: 5.0 };
		assert_eq!(drops(&[seg(0.0, 0.0, 1.0, 0.0), seg(0.0, 0.0, 0.0, -1.0)], &r), vec![false, true]);
	}
}
