//! [PC] Weapon effects (b126 B0): the frame budget. The kit's cost is fill (overlapping transparent cards), so every card's covered
//! pixels are estimated on the CPU (its size over its distance at the picture's pixel scale) and `fit` keeps a frame under the pixel
//! budget and the card cap of the Particles quality, dropping the lowest classes first (debris < smoke < sparks < trail < sprite <
//! flash) and, within a class, the farthest first.

use super::parts::{pos_at, Card};

/// Particle counts per quality (1 Low, 2 Medium, 3 High).
pub(crate) fn scale(q: u8) -> f32 {
	match q {
		0 | 1 => 0.25,
		2 => 0.5,
		_ => 1.0,
	}
}

/// Cards a frame.
pub(crate) fn cards_cap(q: u8) -> usize {
	match q {
		0 | 1 => 1024,
		2 => 2048,
		_ => 4096,
	}
}

/// Covered pixels a frame.
pub(crate) fn px_budget(q: u8) -> f32 {
	match q {
		0 | 1 => 4.0e6,
		2 => 8.0e6,
		_ => 16.0e6,
	}
}

/// The pixels a card of `size` m covers at `dist` m: `px_per_m` = pixels of one metre at one metre (picture height / (2 tan(fov / 2))).
pub(crate) fn px_cost(size: f32, dist: f32, px_per_m: f32) -> f32 {
	let s = size * px_per_m / dist.max(0.1);
	s * s
}

fn dist(a: [f32; 3], b: [f32; 3]) -> f32 {
	((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

/// The length a card covers (a segment: its length; a stretched spark: its streak) besides its size.
fn extent(c: &Card, t: f32) -> f32 {
	match c.kind() {
		super::parts::K_SEG => dist([c.p0[0], c.p0[1], c.p0[2]], [c.b[0], c.b[1], c.b[2]]),
		super::parts::K_SPARK => (c.v0[0].powi(2) + c.v0[1].powi(2) + c.v0[2].powi(2)).sqrt() * c.g[0] * (-c.m[1] * (t - c.p0[3]).max(0.0)).exp(),
		_ => 0.0,
	}
}

/// [b134 F1] A card covering at least this share of the picture is a big one (a near blast's fireball, its smoke cloud, a flash):
/// the costliest big card of each class is never dropped by the pixel budget (`fit`).
const BIG_SHARE: f32 = 1.0 / 16.0;

/// Keeps the cards that fit (dead ones go too), in no particular order. `scratch` is kept between frames by the caller; `screen` =
/// the picture's pixels (width x height).
/// [b134 F1] RV133 B M1: a card's cost is capped at the picture (a card never covers more than the screen; the uncapped estimate
/// grew past the whole budget for a near Gravity Bomb / Mini-Nuke cloud and dropped it), and the costliest big card of each class
/// (`BIG_SHARE`) is kept even over the budget (it still counts, so the rest of its class and the lower classes thin out instead):
/// a near blast keeps its fireball and its cloud at every quality and size, also as they grow mid-life. Over-budget fill is bounded
/// by one picture per class.
#[allow(clippy::too_many_arguments)]
pub(crate) fn fit(cards: &mut Vec<Card>, scratch: &mut Vec<(u32, f32, f32, u32)>, eye: [f32; 3], t: f32, px_per_m: f32, screen: f32, q: u8) {
	scratch.clear();
	let screen = if screen.is_finite() && screen > 0.0 { screen } else { f32::MAX };
	// Per class (index = class, 0..8): the costliest big card by its UNCAPPED cost (several near cards all cap at the screen: the
	// largest on screen wins, a blast's cloud over its puffs), its distance, its index; nearer wins a tie.
	let mut top: [Option<(f32, f32, u32)>; 8] = [None; 8];
	for (i, c) in cards.iter().enumerate() {
		let Some(p) = pos_at(c, t) else { continue };
		let d = dist(p, eye);
		let s = c.size_at(t);
		let raw = px_cost(s, d, px_per_m) * (1.0 + extent(c, t) / s.max(1e-3)).min(64.0);
		// [b128 K] RV127 C n4: a card with a NaN place or size would turn the pixel sum NaN and switch the budget off.
		if !d.is_finite() || !raw.is_finite() {
			continue;
		}
		let cost = raw.min(screen);
		let class = c.class();
		if cost >= BIG_SHARE * screen {
			let slot = &mut top[(class as usize).min(7)];
			if slot.is_none_or(|(tr, td, _)| raw > tr || (raw == tr && d < td)) {
				*slot = Some((raw, d, i as u32));
			}
		}
		scratch.push((class, d, cost, i as u32));
	}
	// Highest class first, near before far.
	scratch.sort_unstable_by(|a, b| b.0.cmp(&a.0).then(a.1.total_cmp(&b.1)));
	let (cap, budget) = (cards_cap(q), px_budget(q));
	let mut keep = vec![false; cards.len()];
	let (mut n, mut px) = (0usize, 0.0f32);
	for &(class, _, cost, i) in scratch.iter() {
		let is_top = top[(class as usize).min(7)].is_some_and(|x| x.2 == i);
		if n >= cap || (px + cost > budget && !is_top) {
			continue;
		}
		n += 1;
		px += cost;
		keep[i as usize] = true;
	}
	let mut k = keep.into_iter();
	cards.retain(|_| k.next().unwrap_or(false));
}

/// `f32` distance as a totally ordered integer key (non-negative or NaN-free after `fit`; `total_cmp` order).
fn ordered(d: f32) -> i32 {
	let b = d.to_bits() as i32;
	b ^ (((b >> 31) as u32) >> 1) as i32
}

/// Far to near at time `t` (the premultiplied blend wants the farthest first).
pub(crate) fn sort_far_to_near(cards: &mut [Card], eye: [f32; 3], t: f32) {
	// [b128 K] RV127 C n5: the distance is computed once per card.
	cards.sort_by_cached_key(|c| std::cmp::Reverse(ordered(pos_at(c, t).map_or(0.0, |p| dist(p, eye)))));
}

#[cfg(test)]
mod tests {
	use super::super::parts::{NO_FLOOR, K_SPRITE};
	use super::super::rows::Class;
	use super::*;

	/// A picture so large that no test card is a big one (the plain budget rules).
	const HUGE: f32 = 1.0e12;

	fn card(class: Class, x: f32, size: f32) -> Card {
		Card { p0: [x, 0.0, 0.0, 0.0], v0: [0.0, 0.0, 0.0, 10.0], m: [0.0, 0.0, size, size], b: [0.0, 0.0, 0.0, (K_SPRITE + 16 * class as u32) as f32], g: [0.0, NO_FLOOR, 0.0, 2.0], ..Default::default() }
	}

	#[test]
	fn the_lowest_class_goes_first() {
		// Each card 1000 x 1000 px at 1 m: the Low budget (4 Mpx) keeps four.
		let mut cards: Vec<Card> = [Class::Debris, Class::Flash, Class::Smoke, Class::Spark, Class::Sprite, Class::Trail].iter().map(|&c| card(c, 1.0, 1.0)).collect();
		fit(&mut cards, &mut Vec::new(), [0.0; 3], 1.0, 1000.0, HUGE, 1);
		let mut kept: Vec<u32> = cards.iter().map(|c| c.class()).collect();
		kept.sort();
		assert_eq!(kept, vec![Class::Spark as u32, Class::Trail as u32, Class::Sprite as u32, Class::Flash as u32]);
	}

	#[test]
	fn far_cards_go_before_near_ones() {
		let mut cards = vec![card(Class::Spark, 1.0, 1.0), card(Class::Spark, 1.1, 1.0), card(Class::Spark, 50.0, 1.0)];
		// At 1500 px per m: 2.25 Mpx at 1 m, 1.86 Mpx at 1.1 m, 900 px at 50 m against the Low budget of 4 Mpx.
		fit(&mut cards, &mut Vec::new(), [0.0; 3], 1.0, 1500.0, HUGE, 1);
		let xs: Vec<f32> = cards.iter().map(|c| c.p0[0]).collect();
		assert_eq!(xs, vec![1.0, 50.0], "2.25 + 1.86 Mpx is over 4 Mpx: the second nearest is dropped, the far small one fits");
	}

	#[test]
	fn caps_and_dead_cards() {
		let mut cards: Vec<Card> = (0..5000).map(|i| card(Class::Spark, 100.0 + i as f32, 0.01)).collect();
		cards.push(Card { v0: [0.0, 0.0, 0.0, 0.5], ..card(Class::Flash, 1.0, 0.01) });
		fit(&mut cards, &mut Vec::new(), [0.0; 3], 1.0, 1000.0, HUGE, 3);
		assert_eq!(cards.len(), 4096);
		assert!(cards.iter().all(|c| c.class() == Class::Spark as u32), "the dead flash is gone");
		assert_eq!((cards_cap(2), px_budget(2), scale(2)), (2048, 8.0e6, 0.5));
	}

	/// [b134 F1] RV133 B M1: a card's cost is capped at the picture, and each class's costliest big card stays over the budget.
	#[test]
	fn a_card_costs_at_most_the_screen_and_the_top_big_card_of_a_class_stays() {
		// 1440p: 3.69 Mpx. A 20 m card at 2 m (1028 px per m) would be ~1e8 px uncapped: capped it is one screen and fits Low's 4 Mpx.
		let (screen, ppm) = (2560.0 * 1440.0, 1028.0);
		let mut cards = vec![card(Class::Smoke, 2.0, 20.0)];
		fit(&mut cards, &mut Vec::new(), [0.0; 3], 1.0, ppm, screen, 1);
		assert_eq!(cards.len(), 1, "capped at the screen it fits");
		// 4K (8.3 Mpx) is over Low's whole budget: the class's costliest big card still stays, a second big one of the class goes,
		// and the small far cards of the class thin out (the budget is spent).
		let screen = 3840.0 * 2160.0;
		let mut cards = vec![card(Class::Smoke, 2.0, 20.0), card(Class::Smoke, 3.0, 20.0), card(Class::Smoke, 60.0, 0.5), card(Class::Flash, 2.5, 20.0)];
		fit(&mut cards, &mut Vec::new(), [0.0; 3], 1.0, ppm, screen, 1);
		let kept: Vec<(u32, f32)> = cards.iter().map(|c| (c.class(), c.p0[0])).collect();
		assert_eq!(kept, vec![(Class::Smoke as u32, 2.0), (Class::Flash as u32, 2.5)], "one big card per class, nearer wins the tie");
		// A small card is never kept over the budget.
		let mut cards = vec![card(Class::Spark, 1.0, 3.0), card(Class::Spark, 1.0, 0.2)];
		fit(&mut cards, &mut Vec::new(), [0.0; 3], 1.0, 1000.0, 1.0e9, 1);
		assert_eq!(cards.len(), 1, "9 Mpx: no big card on a 1e9 px picture, over Low's budget: dropped; the 40 kpx one fits");
		assert_eq!(cards[0].size_at(1.0), 0.2);
	}

	#[test]
	fn sorting_is_far_to_near() {
		let mut cards = vec![card(Class::Spark, 1.0, 1.0), card(Class::Spark, 9.0, 1.0), card(Class::Spark, 4.0, 1.0)];
		sort_far_to_near(&mut cards, [0.0; 3], 1.0);
		assert_eq!(cards.iter().map(|c| c.p0[0]).collect::<Vec<_>>(), vec![9.0, 4.0, 1.0]);
	}
}
