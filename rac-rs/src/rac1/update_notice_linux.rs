//! Game-specific update notice data.
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

const WINDOW_TITLE: &str = "Ratchet & Clank (rac-rs)";
pub(crate) const REPO_RAW: &str = "https://raw.githubusercontent.com/AsobiCodes/rac-rs/main";

/// The window text.
pub(crate) fn notice_text(local: &str, remote: &str) -> String {
	format!(
		"Update available: v{local} to v{remote}\n\nTo update, open the RAC-RS Launcher and press the update button. \
		 The game is rebuilt on your PC, so it takes a while; your saves and settings are kept.\n\n\
		 The launcher is at github.com/AsobiCodes/rac-rs-launcher if you do not have it yet."
	)
}

#[cfg(target_os = "linux")]
pub fn start_from_exe(root: std::path::PathBuf) {
	use rac_engine::update_notice::{self, Notice};
	update_notice::start(root, Notice { repo_raw: REPO_RAW, title: WINDOW_TITLE, text: notice_text });
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_window_tells_the_player_to_open_the_launcher() {
		let t = notice_text("0.4.1", "0.4.2");
		assert!(t.starts_with("Update available: v0.4.1 to v0.4.2"), "{t}");
		assert!(t.contains("open the RAC-RS Launcher"), "{t}");
		assert!(t.contains("saves and settings are kept"), "{t}");
	}
}
