//! The English -> Japanese table of `ui::ja`: TSV text in, exact and upper-case maps plus templates out. Plain data, no globals
//! (the switch and the live table are in `ja/mod.rs`), so the tests build their own tables.
//!
//! TSV: one entry per line, `en<TAB>ja[<TAB>anything...]`; extra columns are ignored (the translators' `strings_*.tsv` work files
//! load as they are), a line starting with `#`, a blank line, the header line `en<TAB>ja...` and a row with an empty `ja` are
//! skipped. `\n`, `\t` and `\\` in a cell are a newline, a tab and a backslash. An `en` without an ASCII letter is skipped (the
//! quick reject in `Table::get` never looks such a text up).
//!
//! Templates: an `en` with `{name}` holes (`name` = ASCII letters, digits, `_`), e.g. `Slot {n}` -> `スロット {n}`. A hole takes
//! one or more characters; the `ja` cell names the same holes in any order. A hole's text is itself looked up (exact or
//! upper-case entry), so `{a}: {b}` with `a` = `Camera` gives the Japanese camera word. The template with the most literal
//! characters is tried first. A hole whose name starts with `num` takes only digits and `,` (`{num_a} of {num_b}` must not
//! turn an unrelated "X of Y" text into "X / Y"). `{btn}` in a cell stands for an inline button chip (`ui::inline`): a text with chips is looked up
//! with each chip as `{btn}` and the chips go back in their order.
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Mutex;

/// The chip stand-in of a key (`ui::inline` chips are private-use characters, never typed into a TSV).
pub const BTN: &str = "{btn}";
/// Template results and misses kept per table; a full cache is cleared (texts of a scrolling list come back each frame).
const CACHE_MAX: usize = 4096;

#[derive(Clone, Debug, PartialEq)]
enum Part {
	Lit(String),
	Hole(usize),
}

#[derive(Debug)]
struct Template {
	/// `lits.len() == holes + 1`: literal, hole 0, literal, hole 1, ..., literal (a literal may be empty).
	lits: Vec<String>,
	ja: Vec<Part>,
	/// Characters in `lits` (the sort key: more specific first).
	weight: usize,
	/// Per hole: a `num…` hole (digits and `,` only).
	nums: Vec<bool>,
}

#[derive(Debug, Default)]
pub struct Table {
	exact: HashMap<&'static str, &'static str>,
	/// Upper-cased `en` -> upper-cased `ja` (pages upper-case a title after picking it: `kit::text::upper`).
	upper: HashMap<String, &'static str>,
	templates: Vec<Template>,
	/// Same templates with upper-cased literals.
	templates_up: Vec<Template>,
	cache: Mutex<HashMap<String, Option<String>>>,
}

/// `\n`, `\t`, `\\` of a TSV cell.
pub fn unescape(s: &str) -> Cow<'_, str> {
	if !s.contains('\\') {
		return Cow::Borrowed(s);
	}
	let mut out = String::with_capacity(s.len());
	let mut it = s.chars();
	while let Some(c) = it.next() {
		if c != '\\' {
			out.push(c);
			continue;
		}
		match it.next() {
			Some('n') => out.push('\n'),
			Some('t') => out.push('\t'),
			Some('\\') => out.push('\\'),
			Some(o) => {
				out.push('\\');
				out.push(o);
			}
			None => out.push('\\'),
		}
	}
	Cow::Owned(out)
}

fn leak(c: Cow<'static, str>) -> &'static str {
	match c {
		Cow::Borrowed(s) => s,
		Cow::Owned(s) => Box::leak(s.into_boxed_str()),
	}
}

/// `{name}` holes of `s` (BTN excluded: chips are matched by position, not as holes): literals and hole names, or None when `s` has
/// no hole.
fn holes(s: &str) -> Option<(Vec<String>, Vec<String>)> {
	let mut lits = vec![String::new()];
	let mut names = Vec::new();
	let mut rest = s;
	while let Some(i) = rest.find('{') {
		let after = &rest[i + 1..];
		let end = after.find('}').filter(|&e| e > 0 && after[..e].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
		match end {
			Some(e) if &rest[i..i + e + 2] != BTN => {
				lits.last_mut().unwrap().push_str(&rest[..i]);
				names.push(after[..e].to_string());
				lits.push(String::new());
				rest = &after[e + 1..];
			}
			_ => {
				lits.last_mut().unwrap().push_str(&rest[..i + 1]);
				rest = after;
			}
		}
	}
	lits.last_mut().unwrap().push_str(rest);
	(!names.is_empty()).then_some((lits, names))
}

fn template(en: &str, ja: &str) -> Option<Template> {
	let (lits, names) = holes(en)?;
	let mut parts = Vec::new();
	match holes(ja) {
		None => parts.push(Part::Lit(ja.to_string())),
		Some((jl, jn)) => {
			for (k, l) in jl.into_iter().enumerate() {
				if !l.is_empty() {
					parts.push(Part::Lit(l));
				}
				if let Some(n) = jn.get(k) {
					// A hole the English does not have stays as written (a translator's typo shows, it does not vanish).
					match names.iter().position(|x| x == n) {
						Some(i) => parts.push(Part::Hole(i)),
						None => parts.push(Part::Lit(format!("{{{n}}}"))),
					}
				}
			}
		}
	}
	let weight = lits.iter().map(|l| l.chars().count()).sum();
	let nums = names.iter().map(|n| n.starts_with("num")).collect();
	Some(Template { lits, ja: parts, weight, nums })
}

fn upper_template(t: &Template) -> Template {
	let up = |p: &Part| match p {
		Part::Lit(s) => Part::Lit(s.to_uppercase()),
		Part::Hole(i) => Part::Hole(*i),
	};
	Template { lits: t.lits.iter().map(|l| l.to_uppercase()).collect(), ja: t.ja.iter().map(up).collect(), weight: t.weight, nums: t.nums.clone() }
}

/// Why a template can never be matched sanely (None = fine): all its literals empty, or an empty literal between two holes.
fn unmatchable(t: &Template) -> Option<&'static str> {
	if t.lits.iter().all(|l| l.is_empty()) {
		return Some("no literal text");
	}
	let n = t.lits.len();
	if n > 2 && t.lits[1..n - 1].iter().any(|l| l.is_empty()) {
		return Some("two holes with no text between them");
	}
	None
}

/// The hole texts of `s` under `t`, or None. Literals are found leftmost in order; every hole takes at least one character.
fn capture<'s>(t: &Template, s: &'s str) -> Option<Vec<&'s str>> {
	let n = t.lits.len();
	let first = &t.lits[0];
	let last = &t.lits[n - 1];
	if !s.starts_with(first.as_str()) || s.len() < first.len() + last.len() || !s.ends_with(last.as_str()) {
		return None;
	}
	let body = &s[first.len()..s.len() - last.len()];
	let mut out = Vec::with_capacity(n - 1);
	let mut at = 0;
	for lit in &t.lits[1..n - 1] {
		// The hole before `lit` takes at least one character.
		let from = at + body[at..].chars().next()?.len_utf8();
		let i = body.get(from..)?.find(lit.as_str())? + from;
		out.push(&body[at..i]);
		at = i + lit.len();
	}
	let tail = &body[at..];
	if tail.is_empty() {
		return None;
	}
	out.push(tail);
	Some(out)
}

/// Text a translation can never have a key for: no ASCII letter (numbers, punctuation, Japanese).
pub fn hopeless(s: &str) -> bool {
	!s.bytes().any(|b| b.is_ascii_alphabetic())
}

impl Table {
	/// The table of `tsvs` in order; a later `en` replaces an earlier one (a pack overrides the engine).
	pub fn from_tsvs(tsvs: &[&'static str]) -> Table {
		let mut t = Table::default();
		let mut temps: Vec<Template> = Vec::new();
		for tsv in tsvs {
			for line in tsv.lines() {
				let line = line.strip_suffix('\r').unwrap_or(line);
				if line.is_empty() || line.starts_with('#') || line.starts_with("en\tja") {
					continue;
				}
				let mut cells = line.split('\t');
				let (Some(en), Some(ja)) = (cells.next(), cells.next()) else { continue };
				if en.is_empty() || ja.is_empty() || hopeless(en) {
					continue;
				}
				let (en, ja) = (leak(unescape(en)), leak(unescape(ja)));
				if let Some(tp) = template(en, ja) {
					// [b127 RE] A template that cannot be matched sanely is refused with a log line, not loaded: one with no literal at all
					// (`{key}` -> `{key}` matched ANY text and made every lookup an owned copy, review B2 m1) and one with an empty literal between
					// two holes (the first hole would always take one character, review B2 n1).
					if let Some(why) = unmatchable(&tp) {
						eprintln!("ui::ja: template refused ({why}): {en:?}");
						continue;
					}
					temps.retain(|o| o.lits != tp.lits);
					temps.push(tp);
					continue;
				}
				t.exact.insert(en, ja);
				let ja_up = ja.to_uppercase();
				let ja_up: &'static str = if ja_up == ja { ja } else { leak(Cow::Owned(ja_up)) };
				t.upper.insert(en.to_uppercase(), ja_up);
			}
		}
		temps.sort_by(|a, b| b.weight.cmp(&a.weight)); // stable: file order among equals
		t.templates_up = temps.iter().map(upper_template).collect();
		t.templates = temps;
		t
	}

	pub fn len(&self) -> usize {
		self.exact.len() + self.templates.len()
	}

	pub fn is_empty(&self) -> bool {
		self.len() == 0
	}

	/// Exact entry, else the upper-case entry of a text without lower-case ASCII letters.
	fn plain(&self, s: &str) -> Option<&'static str> {
		if let Some(j) = self.exact.get(s) {
			return Some(j);
		}
		if !s.bytes().any(|b| b.is_ascii_lowercase()) {
			return self.upper.get(s).copied();
		}
		None
	}

	fn by_template(&self, s: &str) -> Option<String> {
		let list = if s.bytes().any(|b| b.is_ascii_lowercase()) { &self.templates } else { &self.templates_up };
		for t in list {
			let Some(caps) = capture(t, s) else { continue };
			if caps.iter().zip(&t.nums).any(|(c, &num)| num && !c.bytes().all(|b| b.is_ascii_digit() || b == b',')) {
				continue;
			}
			let mut out = String::with_capacity(s.len() * 2);
			for p in &t.ja {
				match p {
					Part::Lit(l) => out.push_str(l),
					Part::Hole(i) => {
						let h = caps[*i];
						out.push_str(self.plain(h).unwrap_or(h));
					}
				}
			}
			return Some(out);
		}
		None
	}

	/// `s` with every inline chip as `BTN`, and the chips in order.
	fn unchip(s: &str) -> (String, Vec<&str>) {
		use crate::ui::inline::{CLOSE, OPEN};
		let mut key = String::with_capacity(s.len());
		let mut chips = Vec::new();
		let mut rest = s;
		while let Some(i) = rest.find(OPEN) {
			let Some(e) = rest[i..].find(CLOSE) else { break };
			key.push_str(&rest[..i]);
			key.push_str(BTN);
			chips.push(&rest[i..i + e + CLOSE.len_utf8()]);
			rest = &rest[i + e + CLOSE.len_utf8()..];
		}
		key.push_str(rest);
		(key, chips)
	}

	/// The slow path: chips, then templates.
	fn compose(&self, s: &str) -> Option<String> {
		if crate::ui::inline::has(s) {
			let (key, chips) = Self::unchip(s);
			let ja = self.plain(&key).map(str::to_string).or_else(|| self.by_template(&key))?;
			let mut out = String::with_capacity(ja.len() + chips.iter().map(|c| c.len()).sum::<usize>());
			let mut rest = ja.as_str();
			let mut it = chips.into_iter();
			while let Some(i) = rest.find(BTN) {
				out.push_str(&rest[..i]);
				out.push_str(it.next().unwrap_or(""));
				rest = &rest[i + BTN.len()..];
			}
			out.push_str(rest);
			return Some(out);
		}
		self.by_template(s)
	}

	/// The Japanese of `s`, or `s` itself (no entry, already Japanese, a number).
	pub fn get<'a>(&self, s: &'a str) -> Cow<'a, str> {
		if hopeless(s) || s.starts_with(super::KEEP) {
			return Cow::Borrowed(s);
		}
		if let Some(j) = self.plain(s) {
			return Cow::Borrowed(j);
		}
		if self.templates.is_empty() && !crate::ui::inline::has(s) {
			return Cow::Borrowed(s);
		}
		let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
		if let Some(hit) = cache.get(s) {
			return hit.clone().map_or(Cow::Borrowed(s), Cow::Owned);
		}
		let got = self.compose(s);
		if cache.len() >= CACHE_MAX {
			cache.clear();
		}
		cache.insert(s.to_string(), got.clone());
		got.map_or(Cow::Borrowed(s), Cow::Owned)
	}
}

#[cfg(test)]
mod guard_tests {
	use super::*;

	/// [b127 RE] B2 m1 / n1: a row with no literal (`{key}` -> `{key}`) or with two holes side by side is not loaded; a normal template is.
	#[test]
	fn unmatchable_templates_are_refused() {
		let t = Table::from_tsvs(&["en	ja
{key}	{key}
{a}{b}	{a}{b}
{key}ACHIEVEMENTS  {got}/{all}{tail}	x
Slot {n}	スロット {n}
{a}: {b}	{a}: {b}
"]);
		assert_eq!(t.templates.len(), 2, "only `Slot {{n}}` and `{{a}}: {{b}}` load");
		assert!(matches!(t.get("W"), Cow::Borrowed("W")), "a key cap name stays borrowed (no owned copy)");
		assert_eq!(t.get("Slot 3"), "スロット 3");
	}
}
