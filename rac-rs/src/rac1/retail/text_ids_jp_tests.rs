use super::*;

#[test]
fn proven_pairs() {
	// [C] pairs read in code (jt\textid_lits_rc1.tsv) and by content (J1T2).
	for (pal, jp) in [(0x3f2, 0x3f2), (0x4f27, 0x4f27), (0x4f28, 0x4f29), (0x4f3f, 0x4f40), (0x4fdc, 0x4fdd), (0x4fff, 0x5000), (0x5136, 0x518c), (0x5177, 0x51cd), (0x5212, 0x5268), (0x5232, 0x5288), (0x5233, 0x528a), (0x524e, 0x52a5), (0x52db, 0x5332), (0x5310, 0x5367), (0x53d6, 0x542d), (0x53fc, 0x5453)] {
		assert_eq!(to_jp(pal), Some(jp), "{pal:#x}");
		assert_eq!(to_pal(jp), pal, "{jp:#x}");
	}
}

#[test]
fn jp_only_and_dropped() {
	for jp in [0x4f28, 0x5137, 0x518b, 0x5289] {
		assert!((JP_ONLY..JP_ONLY + 0x600).contains(&to_pal(jp)), "{jp:#x}");
	}
	assert_eq!(to_jp(0x51a6), None);
	assert_eq!(to_jp(0x5211), None);
	// PC ids and addresses pass unchanged both ways.
	for id in [0x7f00, 0x7f70, 0x15ede0, 0] {
		assert_eq!((to_jp(id), to_pal(id)), (Some(id), id));
	}
}

#[test]
fn round_trip_injective() {
	let mut seen = std::collections::HashSet::new();
	for jp in 0..=JP_LAST {
		assert!(seen.insert(to_pal(jp)), "two JP ids on one PAL id at {jp:#x}");
		let p = to_pal(jp);
		if p < JP_ONLY {
			assert_eq!(to_jp(p), Some(jp), "{jp:#x}");
		}
	}
}

/// Every hex literal of the pack's non-test source in the text-id range (0x4e00..=PAL_LAST) has a JP twin: a PAL id the pack
/// hard-codes (a row label, a page title, an id it writes into retail RAM) reaches its Japanese string through `to_jp` /
/// the bank's PAL keys. A literal in the range that is no text id passes too unless it falls on the JP-less Goodies block
/// (0x51a6..=0x5211): such an id needs a JP-only skip at its page before it joins JP_LESS here.
#[test]
fn every_hard_coded_pal_id_has_a_jp_twin() {
	const JP_LESS: [u32; 0] = [];
	let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../src/rac1");
	let mut stack = vec![root.clone()];
	let (mut files, mut ids, mut bad) = (0, 0, Vec::new());
	while let Some(dir) = stack.pop() {
		for e in std::fs::read_dir(&dir).expect("src/rac1 readable").flatten() {
			let p = e.path();
			if p.is_dir() {
				stack.push(p);
				continue;
			}
			let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
			if !name.ends_with(".rs") || name.contains("test") || name == "text_ids_jp.rs" {
				continue;
			}
			files += 1;
			let src = std::fs::read_to_string(&p).unwrap_or_default();
			for (n, line) in src.lines().enumerate() {
				let code = line.split("//").next().unwrap_or("");
				if code.trim_start().starts_with("#[cfg(test)]") {
					break; // the file's own test module
				}
				for v in hex_literals(code).filter(|&v| (0x4e00..=PAL_LAST).contains(&v)) {
					ids += 1;
					if to_jp(v).is_none() && !JP_LESS.contains(&v) {
						bad.push(format!("{}:{} {v:#x}", p.display(), n + 1));
					}
				}
			}
		}
	}
	assert!(files > 300 && ids > 300, "the scan saw the pack ({files} files, {ids} ids)");
	assert!(bad.is_empty(), "PAL text ids with no JP twin (hide them on Japan, then list them in JP_LESS): {bad:?}");
}

/// The values of the `0x...` literals in `code` (underscores and a type suffix allowed).
fn hex_literals(code: &str) -> impl Iterator<Item = u32> + '_ {
	code.match_indices("0x").filter_map(move |(i, _)| {
		if code[..i].chars().next_back().is_some_and(|c| c.is_ascii_alphanumeric() || c == '_') {
			return None;
		}
		let digits: String = code[i + 2..].chars().take_while(|c| c.is_ascii_hexdigit() || *c == '_').filter(|c| *c != '_').collect();
		u32::from_str_radix(&digits, 16).ok()
	})
}
