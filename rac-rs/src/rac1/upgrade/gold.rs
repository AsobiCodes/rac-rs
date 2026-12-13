//! Detect a purchase inside one retail field, excluding changes from PC mod ticks.
use crate::retail::disc::va;

const GOLD: [(usize, &str); 10] = [
    (9, "suck_cannon"),
    (10, "bomb_glove"),
    (11, "devastator"),
    (15, "blaster"),
    (16, "pyrocitor"),
    (17, "mine_glove"),
    (19, "tesla_claw"),
    (20, "glove_of_doom"),
    (21, "morph_o_ray"),
    (25, "decoy"),
];

#[derive(Clone, Copy)]
pub(crate) struct Snapshot {
    planet: u32,
    bolts: u32,
    flags: u16,
}

pub(crate) fn sample(ram: &[u8]) -> Snapshot {
    let word = |n: usize| u32::from_le_bytes(ram[va(n)..][..4].try_into().unwrap());
    let base = va(0x13e520);
    let mut flags = 0;
    for (i, (slot, _)) in GOLD.iter().enumerate() {
        flags |= u16::from(ram[base + slot] != 0) << i;
    }
    Snapshot {
        planet: word(0x15ed84),
        bolts: word(0x15ed98),
        flags,
    }
}

fn purchase(a: Snapshot, b: Snapshot) -> Option<&'static str> {
    let delta = a.flags ^ b.flags;
    if !(1..19).contains(&a.planet)
        || a.planet != b.planet
        || b.bolts >= a.bolts
        || !delta.is_power_of_two()
        || delta & a.flags != 0
    {
        return None;
    }
    Some(GOLD[delta.trailing_zeros() as usize].1)
}

pub(crate) fn observe(before: Snapshot, ram: &[u8]) {
    if let Some(name) = purchase(before, sample(ram)) {
        super::reveal::gold_upgrade(name);
    }
}

#[test]
fn mastery149_gold_purchase() {
    let a = Snapshot {
        planet: 1,
        bolts: 30000,
        flags: 1,
    };
    let b = Snapshot {
        bolts: 10000,
        flags: 9,
        ..a
    };
    assert_eq!(purchase(a, b), Some("blaster"));
    assert_eq!(
        purchase(
            a,
            Snapshot {
                bolts: a.bolts,
                ..b
            }
        ),
        None
    );
    assert_eq!(purchase(a, Snapshot { planet: 13, ..b }), None);
    assert_eq!(purchase(a, Snapshot { flags: 0, ..b }), None);
    assert_eq!(purchase(a, Snapshot { flags: 13, ..b }), None);
}
