//! Cosmetic inspection text. Names are presentation fiction, independent of stats.
//! Order is upper left, upper right, lower left, lower right. Coordinates are
//! percentages of the upright inventory bounds. The projected point follows a vertex.
use rac_engine::viewer::reveal::finish::Detail;
use rac_engine::viewer::reveal::Callout;

fn layout(name: &str) -> [Detail; 4] {
    match name {
        "blaster" => [
            ("CREST", "Raised top plate", "Split crown", [29, 95, 32]),
            (
                "HALO",
                "Light around the rim",
                "Twin light bands",
                [91, 77, 64],
            ),
            ("DIAL", "Glowing center", "Eight-sided inlay", [49, 55, 14]),
            (
                "FIN",
                "Sliding outer panel",
                "Folding light panel",
                [87, 33, 56],
            ),
        ],
        "ryno" => [
            (
                "COWL",
                "Striped side panel",
                "Inset hazard stripes",
                [19, 81, 28],
            ),
            (
                "ARRAY",
                "Nine linked stars",
                "Rotating star field",
                [96, 85, 62],
            ),
            ("KEEL", "Suspended frame", "Floating spine", [47, 9, 47]),
            (
                "LOOM",
                "Paired light cables",
                "Braided light paths",
                [71, 68, 31],
            ),
        ],
        "suck_cannon" => [
            ("HOOD", "Curved back plate", "Layered shell", [18, 76, 30]),
            ("VORTEX", "Spiral of light", "Twin spiral", [92, 79, 63]),
            ("YOKE", "Forked support", "Curved cradle", [15, 18, 24]),
            (
                "BELLY",
                "Rounded lower hull",
                "Seamless lower hull",
                [71, 33, 26],
            ),
        ],
        "devastator" => [
            (
                "CAP",
                "Faceted end plate",
                "Segmented end plate",
                [9, 74, 40],
            ),
            (
                "LENS",
                "Bright red glass",
                "Ruby light filter",
                [60, 96, 55],
            ),
            ("BRACE", "Angled support", "Floating support", [25, 10, 26]),
            (
                "MANTLE",
                "Vented outer skin",
                "Slotted outer skin",
                [82, 52, 55],
            ),
        ],
        "visibomb" => [
            ("PRISM", "Raised optic", "Split viewfinder", [22, 94, 32]),
            ("GUARD", "Paired fins", "Folding vanes", [88, 83, 56]),
            ("SPINE", "Lower support", "Inset ribbing", [28, 14, 30]),
            ("RIM", "Octagonal trim", "Beveled trim", [93, 33, 60]),
        ],
        "taunter" => [
            ("ECHO", "Rear resonator", "Echo chamber", [12, 83, 25]),
            (
                "BELL",
                "Flared voice cone",
                "Layered voice cone",
                [94, 87, 62],
            ),
            ("PENDANT", "Lower casing", "Suspended casing", [40, 4, 36]),
            (
                "THROAT",
                "Rippled collar",
                "Nested sound rings",
                [65, 58, 50],
            ),
        ],
        "pyrocitor" => [
            (
                "SHROUD",
                "Raised heat shield",
                "Slotted top cover",
                [36, 94, 35],
            ),
            (
                "EMBER",
                "Bright ember ring",
                "Twin ember rings",
                [95, 70, 56],
            ),
            (
                "FLASK",
                "Hanging reservoir",
                "Sealed lower pod",
                [40, 10, 34],
            ),
            ("LOOP", "Flexible conduit", "Braided conduit", [75, 35, 28]),
        ],
        other => accessory_layout(other),
    }
}
fn accessory_layout(name: &str) -> [Detail; 4] {
    match name {
        "tesla_claw" => [
            ("COIL", "Raised arc band", "Braided arc band", [24, 82, 24]),
            ("TALON", "Upper arc tip", "Etched upper tip", [85, 84, 66]),
            (
                "CUFF",
                "Striped wrist plate",
                "Inset wrist plate",
                [24, 18, 29],
            ),
            ("HOOK", "Lower arc tip", "Curved lower tip", [82, 16, 52]),
        ],
        "morph_o_ray" => [
            ("DOME", "Rounded rear cap", "Faceted rear cap", [14, 75, 35]),
            ("AURA", "Golden light rim", "Prismatic rim", [89, 87, 64]),
            ("CRADLE", "Lower cradle", "Suspended cradle", [26, 10, 31]),
            ("ARC", "Looped filament", "Twisted filament", [59, 29, 30]),
        ],
        "drone_device" => [
            ("BEACON", "Left signal tip", "Left pulse light", [7, 95, 35]),
            (
                "RELAY",
                "Right signal tip",
                "Right pulse light",
                [93, 95, 58],
            ),
            ("STEM", "Remote housing", "Slim control stem", [49, 14, 34]),
            ("LINK", "Central indicator", "Signal dial", [57, 47, 24]),
        ],
        "wrench" => [
            ("CLAW", "Outer curve", "Beveled jaw", [10, 90, 25]),
            (
                "CROWN",
                "Raised upper edge",
                "Polished upper rim",
                [84, 92, 55],
            ),
            ("LOOP", "Lower inlay", "Curved lower band", [36, 11, 30]),
            ("SHAFT", "Central spine", "Ribbed spine", [58, 45, 38]),
        ],
        other => {
            let crest = match other {
                "bomb_glove" => ("SUN", "Amber crest", "Solar inlay"),
                "mine_glove" => ("RUNE", "Crimson crest", "Ruby inlay"),
                "glove_of_doom" => ("SIGIL", "Crimson seal", "Twin scarlet rings"),
                "decoy" => ("VEIL", "Violet crest", "Mirrored crest"),
                _ => ("KNUCKLE", "Rounded face", "Curved faceplate"),
            };
            [
                ("CUFF", "Wrist shell", "Nested wrist bands", [16, 63, 29]),
                (
                    "RIDGE",
                    "Raised top seam",
                    "Overlapping plates",
                    [73, 78, 56],
                ),
                ("LINER", "Padded wrist", "Woven wrist lining", [16, 24, 28]),
                (crest.0, crest.1, crest.2, [81, 37, 29]),
            ]
        }
    }
}

pub(super) fn labels(name: &str, level: u8) -> [Callout; 4] {
    rac_engine::viewer::reveal::finish::labels(layout(name), level)
}

#[test]
fn upgrade_maps_mod_events_labels() {
    for name in [
        "wrench",
        "blaster",
        "ryno",
        "suck_cannon",
        "bomb_glove",
        "devastator",
        "visibomb",
        "taunter",
        "pyrocitor",
        "mine_glove",
        "walloper",
        "tesla_claw",
        "glove_of_doom",
        "morph_o_ray",
        "drone_device",
        "decoy",
    ] {
        assert!(super::model(name).is_some());
        for i in 0..4 {
            let unique = (2..=10)
                .map(|l| labels(name, l)[i].detail)
                .collect::<std::collections::HashSet<_>>();
            assert_eq!(unique.len(), 9);
        }
        for level in 2..99 {
            let prev = labels(name, level);
            let next = labels(name, level + 1);
            for (p, n) in prev.iter().zip(next) {
                for item in [&p, &n] {
                    let mut words = item.title.split_whitespace();
                    assert_ne!(words.next(), words.next(), "{}", item.title);
                }
                assert_ne!(p.title, n.title);
                assert_ne!(p.detail, n.detail);
                assert!(p.title.len() <= 24 && p.detail.len() <= 26);
            }
        }
    }
}
