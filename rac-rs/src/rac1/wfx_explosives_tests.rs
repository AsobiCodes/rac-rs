use super::*;
use rac_engine::viewer::wfx::rows::{Class, Kind, When};
use std::collections::HashMap;

fn with<R>(ram: &HashMap<u32, u32>, hero: Option<[f32; 3]>, mobys: &[(u32, u32, [f32; 3])], go: impl FnOnce(&Field<'_>) -> R) -> R {
	let rd = |a: u32| ram.get(&a).copied().unwrap_or(0);
	let f = Field { frames: 1, hero, mobys, sprites: &[], gate: &[], bombs: &[], bolts: &[], rd32: &rd };
	go(&f)
}

/// Every row is a point row of its own tag, hides nothing, and its look ends in a blast (Death parts with a light).
#[test]
fn wfx_explosive_rows_are_points_with_a_blast() {
	let r = rows();
	assert_eq!(r.len(), 9);
	for (i, w) in r.iter().enumerate() {
		let Src::Point(tag) = w.src else { panic!("row {i} is not a point row") };
		assert!((0x40..0x60).contains(&tag));
		assert!(!w.hide);
		assert!(w.look.parts.iter().any(|p| p.when == When::Death && matches!(p.kind, Kind::Light { .. } | Kind::LineLight { .. })), "{} has no blast", w.look.name);
		assert!(w.look.parts.iter().any(|p| p.when == When::Live), "{} has nothing in flight", w.look.name);
	}
	// [b133 WA2] The fireball = the engine's fire book (look_blast.rs: a 64-frame alpha-over Sprite-class card on a one-card burst).
	let fireballs = r.iter().filter(|w| w.look.parts.iter().any(|p| p.when == When::Death && p.class == Class::Sprite && !p.additive && p.cell.frames == 64)).count();
	assert_eq!(fireballs, 8, "every explosive but the Doom capsule draws the generated fireball");
}

/// A bomb in the glove (state 0) and one going off (2) are no points; a thrown one is, gold when the gold byte is set.
#[test]
fn wfx_bombs_only_while_thrown() {
	let mut ram = HashMap::new();
	ram.insert(0x10_0020, 0); // state 0: in the glove
	ram.insert(0x10_0120, 1); // thrown
	ram.insert(0x10_0220, 2); // going off
	let m = [(BOMB, 0x10_0000, [0.0; 3]), (BOMB, 0x10_0100, [5.0, 0.0, 0.0]), (BOMB, 0x10_0200, [9.0, 0.0, 0.0])];
	let pts = with(&ram, None, &m, |f| {
		let mut v = Vec::new();
		points(f, &mut v);
		v
	});
	assert_eq!(pts.iter().map(|p| (p.tag, p.id)).collect::<Vec<_>>(), vec![(T_BOMB, 0x10_0100)]);
	ram.insert(0x13e528, 0x0001_0000); // byte 0x13e52a = the Bomb Glove's (item 10) gold byte
	let gold = with(&ram, None, &m, |f| classify(f, BOMB, 0x10_0100, [5.0, 0.0, 0.0]));
	assert_eq!(gold, Some((T_BOMB_GOLD, 0x10_0100)));
}

/// A mine or Doom capsule at the hero's hand gets no point; laid / thrown away from him it does.
#[test]
fn wfx_mines_and_capsules_in_the_hand_are_no_points() {
	let ram = HashMap::new();
	let hero = Some([10.0, 10.0, 1.0]);
	with(&ram, hero, &[], |f| {
		assert_eq!(classify(f, MINE, 0x20_0000, [10.3, 10.0, 1.5]), None);
		assert_eq!(classify(f, MINE, 0x20_0000, [14.0, 10.0, 1.5]), Some((T_MINE, 0x20_0000)));
		assert_eq!(classify(f, DOOM_CAPSULE, 0x20_0100, [10.0, 10.5, 1.2]), None);
		assert_eq!(classify(f, DOOM_CAPSULE, 0x20_0100, [16.0, 10.5, 1.2]), Some((T_DOOM, 0x20_0100)));
		assert_eq!(classify(f, 573, 0x20_0200, [16.0, 10.5, 1.2]), None, "an enemy");
		assert_eq!(classify(f, 305, 0x20_0300, [16.0, 10.5, 1.2]), None, "a Blaster bolt (WD's)");
	});
}

/// A gold Devastator rocket that bounced (pvar +0x40 counts) is a new id: its old id's Death is the bounce's blast.
#[test]
fn wfx_devastator_bounce_is_a_new_rocket() {
	let mut ram = HashMap::new();
	ram.insert(0x30_0078, 0x0050_1000);
	let before = with(&ram, None, &[], |f| classify(f, DEVASTATOR, 0x30_0000, [0.0; 3]));
	ram.insert(0x50_1040, 1);
	ram.insert(0x13e528, 0x0100_0000); // byte 0x13e52b = the Devastator's (item 11) gold byte
	let after = with(&ram, None, &[], |f| classify(f, DEVASTATOR, 0x30_0000, [0.0; 3]));
	assert_eq!(before, Some((T_DEV, 0x30_0000)));
	assert_eq!(after, Some((T_DEV_GOLD, 0x30_0000 ^ (1 << 25))));
}

/// Shots with no real place (NaN, a wild record) are skipped.
#[test]
fn wfx_explosive_points_skip_wild_places() {
	let ram = HashMap::new();
	let m = [(RYNO, 0x40_0000, [f32::NAN, 0.0, 0.0]), (RYNO, 0x40_0100, [2.0e7, 0.0, 0.0]), (VISIBOMB, 0x40_0200, [1.0, 2.0, 3.0])];
	let pts = with(&ram, None, &m, |f| {
		let mut v = Vec::new();
		points(f, &mut v);
		v
	});
	assert_eq!(pts.len(), 1);
	assert_eq!((pts[0].tag, pts[0].pos), (T_VISI, [1.0, 2.0, 3.0]));
}

fn look_of(tag: u8) -> &'static rac_engine::viewer::wfx::rows::Look {
	rows().iter().find(|w| w.src == Src::Point(tag)).expect("row").look
}

fn death_max(tag: u8, class: Class, f: impl Fn(&rac_engine::viewer::wfx::rows::Part) -> f32) -> f32 {
	look_of(tag).parts.iter().filter(|p| p.when == When::Death && p.class == class).map(f).fold(0.0, f32::max)
}

/// [b134 WC2] Tour 133 B: the mine's fireball hid the hero and its smoke filled the picture 50+ fields. The mine's blast is now the
/// retail burst's size (smaller than a Devastator rocket's, gold bigger than plain) and its smoke lives under half as long.
#[test]
fn wfx_mine_blast_is_small_and_its_smoke_short() {
	let size = |tag| death_max(tag, Class::Sprite, |p| p.size[1]);
	assert!(size(T_MINE) > 0.0 && size(T_MINE) < 0.5 * size(T_DEV), "mine {} dev {}", size(T_MINE), size(T_DEV));
	assert!(size(T_MINE_GOLD) > size(T_MINE));
	let smoke = |tag| death_max(tag, Class::Smoke, |p| p.life);
	assert!(smoke(T_MINE) > 0.0, "a little smoke stays");
	assert!(smoke(T_MINE) <= 0.5 * smoke(T_DEV), "mine smoke {} s, Devastator {} s", smoke(T_MINE), smoke(T_DEV));
}

/// [b134 WC2] Tour 133 B: the Doom capsule left a grey cloud with dark fragments. It opens violet now: no smoke, no dark debris, a
/// violet light and violet sparks.
#[test]
fn wfx_doom_capsule_opens_violet_without_smoke() {
	let l = look_of(T_DOOM);
	let death: Vec<_> = l.parts.iter().filter(|p| p.when == When::Death).collect();
	assert!(!death.iter().any(|p| p.class == Class::Smoke), "no smoke");
	assert!(!death.iter().any(|p| p.class == Class::Debris && !p.additive), "no dark debris");
	let light = death.iter().find(|p| matches!(p.kind, Kind::Light { .. } | Kind::LineLight { .. })).expect("a light");
	assert!(light.colour[0][2] > 1.5 * light.colour[0][1] && light.colour[0][2] > light.colour[0][0], "violet light {:?}", light.colour[0]);
	assert!(death.iter().any(|p| p.class == Class::Spark && p.colour[0][2] > p.colour[0][1]), "violet sparks");
}

/// [b134 WC2] `reshape` touches only the blast's smoke and (when asked) its alpha-over debris.
#[test]
fn wfx_reshape_keeps_everything_but_the_blast_smoke() {
	use super::reshape::{parts, Reshape};
	let base = rac_engine::viewer::wfx::look_blast::bomb("wc2t", "wc2 test", rac_engine::viewer::wfx::look_blast::FIRE, blast(2.0, true, 1.0), true);
	assert_eq!(parts(base.parts, Reshape::NONE), base.parts.to_vec());
	let s = parts(base.parts, Reshape { smoke_life: 0.5, smoke_alpha: 0.5, no_debris: true });
	assert_eq!(s.len(), base.parts.iter().filter(|p| !(p.when == When::Death && p.class == Class::Debris && !p.additive)).count());
	for (a, b) in base.parts.iter().filter(|p| !(p.when == When::Death && p.class == Class::Debris && !p.additive)).zip(&s) {
		if a.when == When::Death && a.class == Class::Smoke {
			assert_eq!((b.life, b.colour[1][3]), (0.5 * a.life, 0.5 * a.colour[1][3]));
		} else {
			assert_eq!(a, b);
		}
	}
}
