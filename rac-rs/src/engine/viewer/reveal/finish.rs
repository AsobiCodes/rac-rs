use super::Callout;
pub type Detail = (&'static str, &'static str, &'static str, [u8; 3]);

// One collection per AM2016 tier. Longer classic progressions keep a series number.
const FINISHES: [[&str; 4]; 9] = [
    ["ALLOY", "TITANIUM", "CARBON", "ION"],
    ["COBALT", "PRISM", "CERAMIC", "PLASMA"],
    ["QUARTZ", "CHROME", "GRAPHITE", "NEON"],
    ["AURIC", "SOLAR", "OBSIDIAN", "NOVA"],
    ["FROST", "POLAR", "ONYX", "PHOTON"],
    ["IRIDIUM", "STELLAR", "CINDER", "LUNAR"],
    ["OPAL", "ECLIPSE", "CRYSTAL", "COSMIC"],
    ["ASTRAL", "QUANTUM", "BASALT", "PULSAR"],
    ["OMEGA", "INFINITY", "ROYAL", "ZENITH"],
];

// Once the first two construction details have been introduced, describe
// the finish awarded at that tier. Flavor text does not promise a stat bonus.
const SURFACES: [[&str; 4]; 7] = [
    [
        "Frosted crystal facets",
        "Mirror-polished edges",
        "Fine carbon weave",
        "Luminous blue seams",
    ],
    [
        "Gold leaf accents",
        "Sunburst engraving",
        "Volcanic glass trim",
        "Star-shaped inlay",
    ],
    [
        "Ice-blue highlights",
        "Spiral etching",
        "Polished black stone",
        "Pulsing light strips",
    ],
    [
        "Iridescent coating",
        "Constellation map",
        "Ember-red seams",
        "Moonstone accents",
    ],
    [
        "Opal flecks",
        "Dark central ring",
        "Clear crystal casing",
        "Stardust finish",
    ],
    [
        "Star chart engraving",
        "Shifting grid pattern",
        "Lava stone texture",
        "Rhythmic glow",
    ],
    [
        "Mastery crest",
        "Interlocking loops",
        "Crown of gold",
        "Radiant starburst",
    ],
];

pub fn labels(parts: [Detail; 4], level: u8) -> [Callout; 4] {
    let tier = usize::from(level.saturating_sub(2));
    std::array::from_fn(|i| {
        let (part, one, two, point) = parts[i];
        let finish = FINISHES[tier % FINISHES.len()][i];
        let mut title = format!("{finish} {part}");
        if tier >= FINISHES.len() {
            title.push_str(&format!("  {:02}", level));
        }
        let detail = match tier % FINISHES.len() {
            0 => one,
            1 => two,
            n => SURFACES[n - 2][i],
        };
        Callout {
            title,
            detail,
            point: point.map(|x| x as f32 / 100.),
        }
    })
}
