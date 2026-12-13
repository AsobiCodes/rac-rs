//! Draw steps before the render passes: uniforms and sun, water and particle flags, surface image and encoder, HUD quads and
//! indirect arguments. Each step is a contiguous block of the old `Gpu::draw`, in the same order.

use super::*;

impl Gpu {
	pub(super) fn frame_uniforms(&mut self, cam: &Camera) -> Option<DrawFrame> {
		{ let _s = super::profile::span("d_ice"); self.tag_ice(); }
		self.cull_shrubs(cam);
		self.cull_ties();
		self.cull_tfrags();
		let scene = self.scene.as_ref()?;
		let aspect = self.config.width as f32 / self.config.height as f32;
		let eye = Camera { pos: [0.0; 3], yaw: cam.yaw, pitch: cam.pitch, tan_half: cam.tan_half, up: cam.up };
		let sp_un = super::profile::span("d_uniforms");
		// [PC] Draw distance High pushes the world far plane out (fardraw.rs); Low and Medium keep retail's.
		let wfar = self.world_far();
		let mut u = self.uniforms(cam, &eye, aspect, (RETAIL_NEAR, wfar));
		self.upscale.apply(&self.queue, &mut u); // [PC] RAC_UPSCALE_PREP (upscale.rs): the plain matrices kept, the frame's jitter applied
		drop(sp_un);
		// [PC] Graphics -> Lighting Enhanced (post.rs): the level pass resolves into the post scene target, the post
		// passes grade it and the HUD pass draws over the result. Dynamic shadows On adds the cascades (sunshadow.rs) from the
		// level's key light. Classic: the frame below is drawn exactly as before (the shadow uniforms stay zero).
		let gfx = crate::gfx::graphics();
		let post_on = crate::splitview::fx(gfx.enhanced() && self.modern_ok && !super::super::pipe_guard::off(super::super::pipe_guard::Effect::Post)); // [PC] split view: the one gate of every Enhanced pass below (pipe_guard.rs: off when the driver refused the post shaders)
		let sp_sun = super::profile::span("d_sun");
		let sun = match super::sunshadow::casts(post_on, gfx.shadows, scene.warp_shown, self.ship_fight, (crate::looks::get().sunless)(self.level)) {
			true => {
				let rows = self.sun_rows();
				let id = scene.world_verts.len() ^ (scene.radius.to_bits() as usize) << 20;
				self.sun.frame(cam, aspect, &rows, id, super::sunshadow::quality(gfx.shadows_q), (crate::looks::get().sun_mobys_only)(self.level).then(|| (&self.shadow.casters[..], (crate::looks::get().sun_small_casters)(self.level))), (crate::looks::get().sun_min_rise)(self.level))
			}
			false => None,
		};
		drop(sp_sun);
		super::sunshadow::write_uniforms(&mut u, sun.as_ref());
		// [PC] Enhanced flag for the shaders (`crisp_leaf`).
		u.sun_texel[3] = if !post_on { 0.0 } else if sun.is_some() && (crate::looks::get().sun_face_test)(self.level) { 2.0 } else { 1.0 }; // [PC] b103 W4: 2 = Enhanced + the receiver face test (sunrecv.wgsl `sun_baked`)
		u.keep_tail[1] = if post_on && crate::viewer::metalfx::active() { 1.0 } else { 0.0 };
		// [PC] Metal On / Off pipeline set for this pass (metalpipe.rs: Off runs the level shader without the metal code). A split
		// frame's Classic pass is recorded and submitted before its Enhanced pass, so one flag per prepare is right.
		crate::viewer::metalpipe::set_on(u.keep_tail[1] > 0.0);
		// [PC] Metal: the first On frame makes the real sources (metalenv.rs), a new render size a new reflection source; then the groups
		// that hold the old ones are rebound. Off allocates none. Before the uniforms: a remade source is not read this frame.
		if self.metalenv.alloc(u.keep_tail[1] > 0.0, self.config.width, self.config.height) {
			rebind_metal(&self.device, &self.volfog.soft, &self.sun, &self.metalenv, (&mut self.pbind, &self.pbuf), (&mut self.mirror, &mut self.bed));
			self.ubind = level_bind(&self.device, &self.volfog.soft, &self.sun, &self.ubuf, &self.metalenv);
		}
		self.metalenv.write_uniforms(&mut u, self.level);
		self.metalenv.plan_planar(&mut u, &scene.metal_floors, cam.pos, scene.warp_shown); // [PC] Metal: the planar floor reflection (metalplanar.rs)
		if !crate::splitview::classic() {
			self.waterfx.mirror_cull.set_metal(self.metalenv.planar_height()); // [PC] lane pwat: next frame's tfrag cull (gpu/mirror_cull.rs), not the Classic half's
		}
		[u.keep_tail[2], u.keep_tail[3]] = super::super::moby_fire::words(!super::super::moby_fire::classes(self.level).is_empty(), self.firefx.shown());
		u.sun_q[3] = crate::texfilter::enabled(post_on) as u8 as f32;
		u.detail = crate::viewer::detailfx::uniform(crate::detail_option::level(), post_on); // [PC] Surface detail (detailfx.wgsl; zero = Off / Classic)
		// [PC] Volumetric fog (volfog/frame.rs `Plan`): decided here, from the inputs the pass is drawn with, so retail's own fog is faded
		// exactly while the pass draws (Classic, under water, a level without a volume: 1.0 = the retail picture, the same frame).
		let sp_fog = super::profile::span("d_fog");
		// [PC] An Enhanced pass at Water Classic / Off runs no underwater pass, so no amount of it is left (underwater.rs `settle`; not
		// in the Classic half of the split view, whose Graphics read Classic while the other half runs the pass).
		if post_on {
			self.under.settle(gfx.water);
		}
		let fog_active = post_on && !scene.warp_shown && !self.ship_fight && !(gfx.water && self.under_flag) && !self.under.active()
			&& super::super::volfog::soft::fits_extra((self.config.width, self.config.height), crate::viewer::metalfx::diag::extra_bytes((self.config.width, self.config.height)), super::super::volfog::soft::buffer_limit(&self.device.limits()));
		let fog = super::super::volfog::Plan::new(&gfx, self.level, u.fog, fog_active, &self.volfog.ocean_heights);
		if fog.is_none() {
			self.volfog.idle();
		}
		crate::gfx::set_gs_scale(super::super::volfog::retail_fog_scale(fog));
		let gi_eff = if post_on && !self.under_flag && !self.under.active() { gfx.gi_q } else { 0 }; // (as `frame_target`'s gi_level)
		// [PC] Weapon lights (shotlight.rs): into the free point-light slots before the level uniform is written; gate = `part_on` + GI not Off.
		crate::viewer::shotlight::frame(&mut u.points, cam.pos, post_on && gfx.particles && !scene.warp_shown && gi_eff > 0, self.level, gi_eff); // [PC] weapon lights: on and how many by the frame's effective Global illumination (user 2026-11-04)
		self.queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&super::super::volfog::fade_retail_fog(u)));
		drop(sp_fog);
		// [PC] PREVIEW (vegfx.rs, RAC_VEG): more vegetation with Lighting Enhanced.
		let sp_veg = super::profile::span("d_veg");
		self.firefx.burn_follow(cam.pos);
		let burn = self.firefx.burn_rows(); // [PC] burnt grass (vegfx/burn.rs, burn map vegfx/burnmap.rs)
		self.veg.prepare(&self.queue, scene, post_on && !super::super::pipe_guard::off(super::super::pipe_guard::Effect::Veg) && !scene.warp_shown && !self.ship_fight, cam.pos, &u.view_proj, &burn, self.firefx.burn_follow(cam.pos));
		drop(sp_veg);
		Some(DrawFrame { aspect, eye, wfar, u, gfx, post_on, sun, fog })
	}

	pub(super) fn frame_effects(&mut self, cam: &Camera, dc: &DrawFrame) -> Option<DrawFx> {
		let scene = self.scene.as_ref()?;
		let (aspect, wfar, post_on, gfx, u) = (dc.aspect, dc.wfar, dc.post_on, dc.gfx, &dc.u);
		// [PC] Graphics -> Water Enhanced (waterfx.rs): the level pass records its water draws for the water pass.
		let water_on = post_on && gfx.water && !super::super::pipe_guard::off(super::super::pipe_guard::Effect::Water) && !scene.warp_shown && !self.ship_fight;
		let mut wrec: Vec<super::waterfx::WaterDraw> = Vec::new();
		let strips_water = water_on && super::waterfx::strips_are_water(self.level);
		self.waterfx.clear_falls();
		let sp_strip = super::profile::span("d_fx_strip");
		let strip_flows = if strips_water { self.waterfx.strip_flows(&self.strip_draws) } else { Vec::new() };
		drop(sp_strip);
		// [PC] Water Enhanced: a river drawn as effect quads (Batalia) goes to the water pass, grouped by its flow downstream.
		let sp_river = super::profile::span("d_fx_river");
		let river: Vec<usize> = match super::waterfx::river_fx_tex(self.level).filter(|t| water_on && self.fx_tex.contains_key(t)) {
			Some(t) => (0..self.fx_quads.len()).filter(|&i| !self.fx_quads[i].additive && crate::prims::plain_tex(self.fx_quads[i].tex) == t).collect(),
			None => Vec::new(),
		};
		let river_groups = if river.is_empty() { Vec::new() } else { self.waterfx.quad_flows(&river.iter().map(|&i| (self.fx_quads[i].pos, self.fx_quads[i].uv)).collect::<Vec<_>>()) };
		drop(sp_river);
		// [PC] Water Enhanced: waterfall sheets drawn as effect quads (Pokitaru) churn the water at their feet.
		let sp_falls = super::profile::span("d_fx_falls");
		let fall_tex = super::waterfx::fall_fx_tex(self.level);
		if water_on && !fall_tex.is_empty() {
			use crate::prims::{plain_tex, FX_REFILL};
			self.waterfx.sheet_falls(self.level, self.fx_quads.iter().filter(|q| fall_tex.contains(&(plain_tex(q.tex) & !FX_REFILL))).map(|q| (q.pos, q.uv, q.colour, q.tex & FX_REFILL != 0)));
		}
		drop(sp_falls);
		// [PC] Graphics -> Particles Enhanced (partfx.rs): the level pass keeps its MSAA colour for the particle pass.
		let part_on = post_on && gfx.particles && !scene.warp_shown;
		// [PC] Graphics -> Sun rays On (post.rs `fs_rays`): from the sun the level's sky paints (`sky_sun`); off in ship fights.
		let rays = match post_on && gfx.sun_rays && !scene.warp_shown && !self.ship_fight {
			// [PC] b131 PFA: the sky's own sun disc first where the pack knows one apart from `sky_sun` (Looks::rays_sun).
			true => match super::post::disc_sun(self.level) {
				Some(to) => super::post::sun_on_screen(&u.view_proj, cam.pos, to.map(|c| -c), 1.0),
				// [PC] No painted sun known (R&C2): the rays come from the level's key light (Looks::rays_from_key).
				None if (crate::looks::get().rays_from_key)(self.level) => {
					let (a, b, t, _) = self.hero_env;
					super::sunshadow::key_light(&self.light_rows(), a, b, t).and_then(|(dir, luma)| super::post::sun_on_screen(&u.view_proj, cam.pos, dir, luma))
				}
				None => None,
			},
			false => None,
		};
		if crate::viewer::gfxq::sun_log() && post_on && gfx.sun_rays {
			eprintln!("sun rays: level {} sun uv/strength {:?}", self.level, rays);
		}
		// Dev only (RAC_TUNE=sun_x=0.6,sun_y=0.3): the sun at a fixed screen uv, to time the ray passes without aiming the camera at it.
		let rays = match (post_on && gfx.sun_rays, crate::devtune::f32("sun_x", -1.0)) {
			(true, x) if x >= 0.0 => Some(([x, crate::devtune::f32("sun_y", 0.3)], 1.0)),
			_ => rays,
		};
		self.post.rays_tight = self.volclouds.sky.skip() != 0;
		let sp_wf = super::profile::span("d_fx_wf");
		let water_frame = water_on.then(|| {
			let rows = self.light_rows();
			let (a, b, t, _) = self.hero_env;
			super::waterfx::WaterFrame {
				vp: u.view_proj,
				eye: cam.pos,
				proj: [cam.tan_half * aspect, cam.tan_half, RETAIL_NEAR, wfar],
				key: super::sunshadow::key_light(&rows, a, b, t),
				fog: [u.fog_colour[0], u.fog_colour[1], u.fog_colour[2]],
				level: gfx.water_q,
				game: self.level,
				waves: gfx.waves,
			}
		});
		drop(sp_wf);
		Some(DrawFx { water_on, wrec, strips_water, strip_flows, river, river_groups, part_on, rays, water_frame })
	}

	pub(super) fn frame_target(&mut self, cam: &Camera, dc: &DrawFrame) -> Option<(DrawTarget, Vec<Quad>)> {
		self.scene.as_ref()?;
		let (aspect, post_on, gfx, sun) = (dc.aspect, dc.post_on, dc.gfx, &dc.sun);
		let sp_warp = super::profile::span("d_warp");
		self.write_warp_uniforms(cam, aspect);
		let warp_hud = self.warp_hud(self.config.width as f32, self.config.height as f32);
		drop(sp_warp);
		super::profile::lap(super::profile::Phase::Cull);
		// [PC] Split view (split.rs): the Classic pass draws into the offscreen target and acquires / presents nothing.
		let frame = match crate::splitview::classic() {
			true => None,
			false => Some(self.acquire_frame()?),
		};
		let view = match &frame {
			// [PC] Render scale (rscale.rs): below / above 100 % the frame is drawn into the offscreen picture and copied to `frame` in frame_finish.
			Some(f) => self.rscale_view().or_else(|| self.abox_view()).unwrap_or_else(|| f.texture().create_view(&Default::default())), // [PC] or the Aspect ratio box picture (aspect_pass.rs)
			None => super::split::view()?,
		};
		let (frame, view) = self.frame_sizes_check(frame, view)?; // [PC] frame_sizes.rs: targets of another plan = frame skipped, planned again
		let scene = self.scene.as_ref()?;
		let sp_tgt = super::profile::span("e_tgt");
		let mut enc = self.device.create_command_encoder(&Default::default());
		if let Some(g) = &scene.tie_gpu {
			g.encode(&mut enc);
		}
		if let Some(h) = &scene.marker_gpu {
			h.record(&mut enc);
		}
		let mut cuts = super::presenter::Cuts::new();
		// [PC] Global illumination (post.rs `fs_gi`): with Lighting Enhanced, not under water (the underwater look replaces the light).
		let gi_level = if post_on && !self.under_flag && !self.under.active() { gfx.gi_q } else { 0 };
		if post_on {
			self.post.prepare(&self.device, self.config.width, self.config.height, &self.depth, gi_level);
			// [PC] Volumetric fog (volfog/soft.rs): the no-Z texel buffer emptied for this frame; a new one is rebound in group 0.
			// Without a fog plan this frame its header is zeroed instead and nothing is emptied (b104 RV2c-F1).
			// [PC] b119 M find-out (metalfx/diag.rs, RAC_METAL_DIAG; off = both calls return at once, fog flag unchanged).
			let md_size = (self.config.width, self.config.height);
			crate::viewer::metalfx::diag::before(&self.device, &mut enc, self.volfog.soft.buffer(), md_size);
			if self.volfog.soft.prepare(&self.device, &self.queue, &mut enc, md_size, dc.fog.is_some() || crate::viewer::metalfx::diag::on()) {
				// (None = too large for a storage binding: the off buffer, as at start-up.)
				self.ubind = level_bind(&self.device, &self.volfog.soft, &self.sun, &self.ubuf, &self.metalenv);
			}
			crate::viewer::metalfx::diag::after(&mut enc, self.volfog.soft.buffer(), md_size);
		}
		drop(sp_tgt);
		if let Some(f) = &sun {
			let skin = Some((&self.props_gpu.bind, scene.props_sj.as_ref()));
			self.sun.encode(&self.device, &self.queue, &mut enc, scene, f, skin);
			cuts.cut(&self.device, &mut enc, "f_sun");
		}
		let sp_tgt = super::profile::span("e_tgt");
		self.draw_item_panel(&mut enc, cam, scene);
		cuts.cut(&self.device, &mut enc, "f_pre");
		drop(sp_tgt);
		let rs = !crate::splitview::classic() && !self.rscale.scaled() && !self.upscale.slot_on() && !self.abox_on() && self.reshade_begin(); // ReShade only at render scale 100 %, never with RAC_UPSCALE or an Aspect ratio box
		Some((DrawTarget { frame, view, enc, cuts, gi_level, rs }, warp_hud))
	}

	/// The next window image. The surface holds one acquired image at a time: the previous frame's present (on the present thread)
	/// must have returned before the next acquire, or wgpu panics "Surface image is already acquired" (seen 2026-10-19 on
	/// fg1/1_0016, dev s49). None = skip the frame (surface outdated / lost: reconfigured).
	fn acquire_frame(&mut self) -> Option<crate::viewer::fgen::present::FrameImage> {
		use crate::viewer::fgen::present::Acquired;
		self.presenter.flush();
		self.screen.clear_pending(); // [PC] fgen/present.rs: a dropped frame's generation inputs never reach this frame
		let acquire = crate::runlog::waiting("the GPU driver's next window image (vsync / swapchain)");
		self.screen.sl_begin(); // [S3] fgen/sl.rs: DLSS frame generation's frame token, Reflex sleep and markers
		let frame = match self.screen.acquire() { // [PC] fgen/present.rs: wgpu's surface texture or our own swapchain's image
			Acquired::Frame(f) => f,
			Acquired::Outdated => {
				self.presenter.flush();
				self.reconfigure_surface();
				self.presenter.settle_listed(true); // [PC] ntex: no hand-over for this frame: its writes are applied, not kept
				return None;
			}
			_ => {
				self.presenter.settle_listed(true);
				return None;
			}
		};
		drop(acquire);
		super::profile::lap(super::profile::Phase::Acquire);
		Some(frame)
	}

	pub(super) fn frame_buffers(&mut self, warp_hud: Vec<Quad>) -> Option<DrawBufs> {
		let _sp = super::profile::span("e_bufs");
		self.ach_icons_ensure();
		let scene = self.scene.as_ref()?;
		// Overlay quads to clip space, one draw per run of the same texture.
		let (sw, sh) = (self.config.width as f32, self.config.height as f32);
		crate::omni::draw::note_view(&self.hud, RETAIL_OV_TEX, sw, sh);
		let (mut hv, mut hi, mut hd) = (Vec::new(), Vec::new(), Vec::<(Draw, bool)>::new());
		// BRIDGE-36 (c4): the draw group of the first quad after the prompt model (`hud_split`).
		let (split, mut split_group) = (self.hud_split.filter(|&s| s <= self.hud.len()), None);
		for (qi, q) in self.hud.iter().chain(&warp_hud).enumerate() {
			let at_split = split == Some(qi);
			if at_split {
				split_group = Some(hd.len());
			}
			let [x, y, w, h] = q.rect;
			let base = hv.len() as u32;
			// [PC] Sharp title / main menu (hudsharp.rs): the quad's UV rectangle rides in the flat vertex light; off: zero as before.
			let sharp = super::hudsharp::wants(q.tex, self.hud_textures.len());
			let (cx, cy, (sa, ca)) = (x + w / 2.0, y + h / 2.0, q.angle.sin_cos());
			for (k, (px, py, u, v)) in [(x, y, q.uv[0], q.uv[1]), (x + w, y, q.uv[2], q.uv[1]), (x + w, y + h, q.uv[2], q.uv[3]), (x, y + h, q.uv[0], q.uv[3])].into_iter().enumerate() {
				// BRIDGE-74: four free corners (window pixels) replace the rotated rect, with the same UV pattern.
				let (px, py) = match q.corners {
					Some(c) => (c[k][0], c[k][1]),
					None => {
						let (dx, dy) = (px - cx, py - cy);
						(cx + dx * ca - dy * sa, cy + dx * sa + dy * ca)
					}
				};
				let [r, g, b, a] = q.colour;
				hv.push(Vertex { pos: [px / sw * 2.0 - 1.0, 1.0 - py / sh * 2.0, 0.0], uv: [u, v], normal: [0.0; 3], colour: [r, g, b, a.abs()], light: if sharp { q.uv } else { [0.0; 4] } });
			}
			let add = q.colour[3] < 0.0;
			if let Some((d, _)) = hd.last_mut().filter(|(d, a)| !at_split && d.texture == q.tex && *a == add && (d.inst != 0) == sharp) {
				d.count += 6;
			} else {
				// `inst` (unused by the HUD pipelines) marks a sharp group.
				hd.push((Draw { inst: sharp as u32, cull: 0, texture: q.tex, start: hi.len() as u32, count: 6 }, add));
			}
			hi.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
		}
		if split == Some(self.hud.len()) && split_group.is_none() {
			split_group = Some(hd.len());
		}
		// [PC] perf round 3 (bindless.rs): this frame's tie and shrub draw lists as indirect arguments (multi-draw runs).
		let sp_args = super::profile::span("d_args");
		let multi = match (&mut self.bindless, &scene.tex_array) {
			(Some(bl), Some(_)) if bl.indirect.is_some() => {
				let mut args = Vec::with_capacity(scene.ties.draws.len() + scene.shrub_opaque.len() + scene.shrub_faded.len());
				let ties = super::bindless::push_args(&mut args, scene.ties.draws.iter().copied(), true);
				let opaque = super::bindless::push_args(&mut args, scene.shrub_opaque.iter().map(|&k| scene.shrubs.draws[k]), true);
				let faded = super::bindless::push_args(&mut args, scene.shrub_faded.iter().map(|&k| scene.shrubs.draws[k]), false);
				bl.write_args(&self.device, &self.queue, &args);
				Some((ties, opaque, faded))
			}
			_ => None,
		};
		drop(sp_args);
		let sharp_pipes = hd.iter().any(|(d, _)| d.inst != 0).then(|| super::hudsharp::pipelines(&self.device, &self.pipeline, &self.tex_layout, self.config.format, self.depth_format)).flatten();
		let hud_buffers = (!hv.is_empty()).then(|| {
			let vb = crate::viewer::framebuf::upload(&self.device, &self.queue, "hud vertices", bytemuck::cast_slice(&hv), wgpu::BufferUsages::VERTEX);
			let ib = crate::viewer::framebuf::upload(&self.device, &self.queue, "hud indices", bytemuck::cast_slice(&hi), wgpu::BufferUsages::INDEX);
			(vb, ib)
		});
		Some(DrawBufs { sw, sh, hd, split_group, multi, sharp_pipes, hud_buffers })
	}

}

/// Group 0 of the level pass: the fog's no-Z buffer when there is one (volfog/soft.rs), else the off buffer. (Free fn over the parts:
/// the callers hold `scene`, a borrow of `self.scene`.)
fn level_bind(device: &wgpu::Device, soft: &super::super::volfog::soft::Soft, sun: &super::sunshadow::SunShadow, ubuf: &wgpu::Buffer, metal: &super::metalenv::MetalEnv) -> wgpu::BindGroup {
	let layout = soft.layout();
	match soft.buffer() {
		Some(buf) => device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("uniforms"), layout, entries: &sun.entries_soft(ubuf, buf, metal, true) }),
		None => device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("uniforms"), layout, entries: &sun.entries_level(ubuf, metal) }),
	}
}

/// The first frame with Metal On made the real sources (metalenv.rs `alloc`): the persistent group 0 that hold the 1 x 1 stand-ins
/// (the 8 preview panels', the mirrors' and the mirror bed's; the level's is `level_bind`) are rebuilt over the same uniform buffers.
fn rebind_metal(device: &wgpu::Device, soft: &super::super::volfog::soft::Soft, sun: &super::sunshadow::SunShadow, metal: &super::metalenv::MetalEnv, (pbind, pbuf): (&mut [wgpu::BindGroup; 8], &[wgpu::Buffer; 8]), (mirror, bed): (&mut Vec<super::mirror::Mirror>, &mut super::mirror::Mirror)) {
	let layout = soft.layout();
	for (bind, buf) in pbind.iter_mut().zip(pbuf) {
		*bind = device.create_bind_group(&wgpu::BindGroupDescriptor { label: Some("preview uniforms"), layout, entries: &sun.entries(buf, metal) });
	}
	for m in mirror.iter_mut().chain(std::iter::once(bed)) {
		m.rebind(device, layout, sun, metal);
	}
}
