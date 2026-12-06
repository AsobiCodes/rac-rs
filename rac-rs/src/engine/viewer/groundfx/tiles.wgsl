// [PC] Snow & sand, the deformation field's passes (tiles_gpu.rs, b88\D\DESIGN.md section 2): the stamps (blend Max into one tile
// layer), the decay (a full-layer triangle of 1.0 under blend ReverseSubtract by the blend constant = whole 1/255 units per channel)
// and the clear map (discs of the objects standing in the snow, blend Max). Tile-local metres: x along the texture columns, y down
// the rows (uv = m / TILE_M), as tiles.rs `place` / `mark` and the layer's lookup (layer.wgsl `field_at`).
const TILE_M: f32 = 8.0;
const CLEAR_M: f32 = 128.0;
const PI: f32 = 3.14159265;

struct SOut {
	@builtin(position) pos: vec4<f32>,
	@location(0) m: vec2<f32>,
	@location(1) @interpolate(flat) a: vec4<f32>,
	@location(2) @interpolate(flat) b: vec4<f32>,
	@location(3) @interpolate(flat) v: vec4<f32>,
};

// The corners of a quad as two triangles, -1..1.
fn corner(vi: u32) -> vec2<f32> {
	let x = select(-1.0, 1.0, vi == 1u || vi == 4u || vi == 5u);
	let y = select(-1.0, 1.0, vi == 2u || vi == 3u || vi == 5u);
	return vec2<f32>(x, y);
}

// Instance (tiles.rs `Inst`): a = (centre x, y, half along the heading, half across), b = (heading, soft, rim width, bowl), v = value.
@vertex
fn vs_stamp(@builtin(vertex_index) vi: u32, @location(0) a: vec4<f32>, @location(1) b: vec4<f32>, @location(2) v: vec4<f32>) -> SOut {
	let ext = max(a.z, a.w) + b.z + 0.02;
	let m = a.xy + corner(vi) * ext;
	var o: SOut;
	o.pos = vec4<f32>(m.x / TILE_M * 2.0 - 1.0, 1.0 - m.y / TILE_M * 2.0, 0.0, 1.0);
	o.m = m;
	o.a = a;
	o.b = b;
	o.v = v;
	return o;
}

// tiles.rs `mark` (the CPU twin, tested there).
@fragment
fn fs_stamp(i: SOut) -> @location(0) vec4<f32> {
	let d = i.m - i.a.xy;
	let c = cos(i.b.x);
	let s = sin(i.b.x);
	let u = d.x * c + d.y * s;
	let w = -d.x * s + d.y * c;
	// A capsule: a segment along the longer half axis, rounded by the shorter (a disc when both are equal). Marks laid end to end
	// (deform.rs `trench`, `walker`) then join without scallops: under Max their union is the same profile over the distance to the path.
	let r = min(i.a.z, i.a.w);
	let e = vec2<f32>(max(abs(u) - (i.a.z - r), 0.0), max(abs(w) - (i.a.w - r), 0.0));
	let dm = length(e) - r;
	let t = clamp((dm + i.b.y) / i.b.y, 0.0, 1.0);
	var inner = 1.0 - t * t * (3.0 - 2.0 * t);
	// [b89] P4 b.w > 0: a bowl (a blast pit), min(1, b.w (1 - s^2)), s = the distance to the path over the half width.
	if (i.b.w > 0.0) {
		let q = clamp((dm + r) / max(r, 1e-4), 0.0, 1.0);
		inner = min(i.b.w * (1.0 - q * q), 1.0);
	}
	var rim = 0.0;
	if (i.b.z > 0.0 && dm > 0.0 && dm < i.b.z) {
		rim = sin(PI * dm / i.b.z);
	}
	return vec4<f32>(i.v.xyz * inner, i.v.w * rim);
}

@vertex
fn vs_full(@builtin(vertex_index) vi: u32) -> @builtin(position) vec4<f32> {
	let x = f32((vi << 1u) & 2u) * 2.0 - 1.0;
	let y = f32(vi & 2u) * 2.0 - 1.0;
	return vec4<f32>(x, y, 0.0, 1.0);
}

@fragment
fn fs_one() -> @location(0) vec4<f32> {
	return vec4<f32>(1.0);
}

struct COut {
	@builtin(position) pos: vec4<f32>,
	@location(0) m: vec2<f32>,
	@location(1) @interpolate(flat) c: vec4<f32>,
};

// Clear disc (map-local metres): c = (x, y, radius, taper).
@vertex
fn vs_clear(@builtin(vertex_index) vi: u32, @location(0) c: vec4<f32>) -> COut {
	let m = c.xy + corner(vi) * (c.z + c.w + 0.05);
	var o: COut;
	o.pos = vec4<f32>(m.x / CLEAR_M * 2.0 - 1.0, 1.0 - m.y / CLEAR_M * 2.0, 0.0, 1.0);
	o.m = m;
	o.c = c;
	return o;
}

@fragment
fn fs_clear(i: COut) -> @location(0) vec4<f32> {
	let d = distance(i.m, i.c.xy);
	let k = 1.0 - smoothstep(i.c.z, i.c.z + i.c.w, d);
	return vec4<f32>(k, k, k, k);
}
