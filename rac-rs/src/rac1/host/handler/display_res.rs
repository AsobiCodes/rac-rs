use super::*;

pub(super) fn start_size(el: &ActiveEventLoop) -> Option<winit::dpi::PhysicalSize<u32>> {
	let options = rac_engine::pcopts::PcOptions::load(&rac_engine::pcopts::file());
	rac_engine::display_res::start_size(el, &options)
}

impl App {
	pub(super) fn display_res_frame(&mut self) {
		let Some(g) = &self.gpu else { return };
		rac_engine::display_res::frame(&g.window, self.fullscreen, super::display::test_window());
	}
}
