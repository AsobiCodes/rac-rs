//! Shared follow-camera math. The packs supply their own field duration and tuning.
use crate::fmath::Fm;

#[cfg(test)]
mod tests;

pub type Rows = [V3; 3];
pub type V3 = [f32; 3];

pub fn dot3(a: V3, b: V3) -> f32 {
	a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross3(a: V3, b: V3) -> V3 {
	[a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len3(a: V3) -> f32 {
	dot3(a, a).sqrt()
}

pub fn add3(a: V3, b: V3) -> V3 {
	[a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn sub(a: V3, b: V3) -> V3 {
	[a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn scale3(a: V3, k: f32) -> V3 {
	[a[0] * k, a[1] * k, a[2] * k]
}

/// A hero up as the camera uses it: unit length (else world z: the level loads with zeros), snapped to exactly z within 1e-4 so flat
/// ground runs the unchanged formulas.
pub fn clean_up(u: V3) -> V3 {
	let l = len3(u);
	if !l.is_finite() || (l - 1.0).abs() > 0.1 {
		return [0.0, 0.0, 1.0];
	}
	let u = [u[0] / l, u[1] / l, u[2] / l];
	if len3(sub(u, [0.0, 0.0, 1.0])) < 1e-4 { [0.0, 0.0, 1.0] } else { u }
}

/// Rotate the camera rows into an orbit frame. Flat frames use rows() directly
/// to preserve signs of zero, including the pitch and yaw components.
pub fn orbit_rows(a: V3, b: V3, u: V3, yaw: f32, pitch: f32) -> Rows {
	rows(yaw, pitch).map(|[x, y, z]| [
		a[0] * x + b[0] * y + u[0] * z,
		a[1] * x + b[1] * y + u[1] * z,
		a[2] * x + b[2] * y + u[2] * z,
	])
}

/// An angle wrapped to -pi..pi.
pub fn wrap(a: f32) -> f32 {
	let t = std::f32::consts::TAU;
	let mut a = a % t;
	if a > std::f32::consts::PI {
		a -= t;
	} else if a < -std::f32::consts::PI {
		a += t;
	}
	a
}

/// Camera rows for a view yaw / pitch (pitch > 0 looks down): row 0 forward, row 1 left, row 2 up.
pub fn rows(yaw: f32, pitch: f32) -> Rows {
	let (sy, cy) = yaw.fsin_cos();
	let (sp, cp) = pitch.fsin_cos();
	[[cy * cp, sy * cp, -sp], [-sy, cy, 0.0], [cy * sp, sy * sp, cp]]
}

/// The eye for a pivot, view yaw / pitch and boom length: behind the pivot along the view direction.
pub fn eye(pivot: V3, yaw: f32, pitch: f32, len: f32) -> V3 {
	eye_from_forward(pivot, rows(yaw, pitch)[0], len)
}

pub fn eye_from_forward(pivot: V3, f: V3, len: f32) -> V3 {
	[pivot[0] - f[0] * len, pivot[1] - f[1] * len, pivot[2] - f[2] * len]
}

/// Yaw / pitch of camera rows (the inverse of `rows` for an unrolled view).
pub fn angles(r: &Rows) -> (f32, f32) {
	forward_angles(r[0])
}

pub fn forward_angles(f: V3) -> (f32, f32) {
	(f[1].fatan2(f[0]), (-f[2]).clamp(-1.0, 1.0).fasin())
}

// ---- springs ---------------------------------------------------------------------------------------------------------------

pub fn sstep(x: f32) -> f32 {
	let x = x.clamp(0.0, 1.0);
	x * x * (3.0 - 2.0 * x)
}

/// The share of the way to a goal one field (`dt` s) covers with a first-order lag of `tau` seconds.
pub fn k_of(dt: f32, tau: f32) -> f32 {
	if tau <= 1e-4 { 1.0 } else { 1.0 - (-dt / tau).fexp() }
}

/// One field of a critically damped spring on the offset `y` (velocity `v`) from its goal, smoothing time `ts` (w = 2 / ts, the exact
/// solution, so no overshoot and no step-size trouble): (y, v) afterwards.
pub fn crit(dt: f32, y: f32, v: f32, ts: f32) -> (f32, f32) {
	let w = 2.0 / ts.max(0.02);
	let e = (-w * dt).fexp();
	let t = v + w * y;
	((y + t * dt) * e, (v - w * t * dt) * e)
}

/// A stick axis `tgt` ramped from `r`: up at `ramp_up` full deflections a second, down (or through zero) at `ramp_dn`.
pub fn ramp1(dt: f32, r: f32, tgt: f32, ramp_up: f32, ramp_dn: f32) -> f32 {
	let rate = if tgt.abs() > r.abs() && tgt * r >= 0.0 { ramp_up } else { ramp_dn };
	let m = rate * dt;
	r + (tgt - r).clamp(-m, m)
}
