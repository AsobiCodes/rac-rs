
// [PC] speed (worldz.rs): the exact depth pre-pass of the world and tfrag batches, appended to the level text in the pre-pass's own
// module (same `vs` / `vs_tfrag`, `world_texel`, `shrub_bb_texel`, `world_alpha`, `moby_tail`, `crater_hole` as `fs` / `fs_tfrag`, so the
// same fragments pass the same discards). No colour output (the pipelines write no colour).
// World Z: every fragment `fs` keeps (blend None: it overwrites the colour) writes its Z.
@fragment fn fs_worldz(i: VOut) {
	let gn = cross(dpdx(i.w), dpdy(i.w));
	var c = world_texel(i);
	if (i.c.a >= 0.0 && i.kmx.y >= 0.0) { c = textureSampleLevel(tex, samp, i.uv, gs_level(i)); }
	if (c.a < 0.25) { discard; }
	if ((i.c.a >= 0.0 || (moby_tail(i) && u.keep_tail.x <= 0.0)) && floor(c.a * 128.0 + 0.5) < 128.0) { discard; }
	if (i.c.a >= 0.0 && i.c.a - floor(i.c.a + 0.5) > 0.0005) { discard; }
	if (i.c.a < -1.5) {
		if (i.c.a < -2.0005) { discard; }
		if (crater_hole(i.w, gn, false)) { discard; }
	}
}

// The tfrag alpha of `fs_tfrag` (-1 = discarded there).
fn tfragz_alpha(i: VOut, gn: vec3<f32>) -> f32 {
	if (i.c.a < -2.0005) { return -1.0; }
	if (crater_hole(i.w, gn, true)) { return -1.0; }
	let ra = world_alpha(shrub_bb_texel(i));
	if (ra * 128.0 < 96.0) { return -1.0; }
	return ra;
}

// Mark: tfrag texels that blend AND write Z in `fs_tfrag` (alpha 0x60..0x7f) mark their samples (stencil): there no Z is pre-written.
@fragment fn fs_tfragz_mark(i: VOut) {
	let gn = cross(dpdx(i.w), dpdy(i.w));
	let ra = tfragz_alpha(i, gn);
	if (ra < 0.0 || ra >= 1.0) { discard; }
}

// Z: the fully opaque tfrag texels (alpha 0x80: `fs_tfrag` overwrites the colour) write their Z on the unmarked samples.
@fragment fn fs_tfragz_z(i: VOut) {
	let gn = cross(dpdx(i.w), dpdy(i.w));
	if (tfragz_alpha(i, gn) < 1.0) { discard; }
}
