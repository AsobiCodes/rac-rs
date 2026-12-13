//! Arsenal Mastery names are stable across discs. Resolve the inventory model in this pack.
use rac_engine::viewer::reveal;
pub(crate) mod gold;
mod parts;

fn model(name: &str) -> Option<u32> {
    let slot = match name {
        "wrench" => return Some(WRENCH_PREVIEW),
        "suck_cannon" => 9,
        "bomb_glove" => 10,
        "devastator" => 11,
        "visibomb" => 13,
        "taunter" => 14,
        "blaster" => 15,
        "pyrocitor" => 16,
        "mine_glove" => 17,
        "walloper" => 18,
        "tesla_claw" => 19,
        "glove_of_doom" => 20,
        "morph_o_ray" => 21,
        "ryno" => 23,
        "drone_device" => 24,
        "decoy" => 25,
        _ => return None,
    };
    crate::inventory::preview_class(slot)
}

// Gadget bind poses point along -Y with +X up. Keep this conversion
// in the adapter so the presentation camera can orbit in its own axes.
fn upright([x, y, z]: [f32; 3]) -> [f32; 3] {
    [-y, x, z]
}

// Pick the choreography here. The engine finds the actual sections on each disc.
fn assembly(name: &str, level: u8) -> reveal::Assembly {
    reveal::Assembly {
        parts: parts::labels(name, level),
        pattern: match name {
            "ryno" => reveal::Pattern::Matrix,
            "bomb_glove" | "mine_glove" | "walloper" | "glove_of_doom" | "decoy" => {
                reveal::Pattern::Shell
            }
            "tesla_claw" | "taunter" | "drone_device" => reveal::Pattern::Fan,
            "wrench" => reveal::Pattern::Wrench,
            _ => reveal::Pattern::Axial,
        },
        mesh: include_bytes!("upgrade.bin"),
        mount: (name == "blaster").then_some([0., 0.230, -0.030]),
    }
}

pub fn hold(audio: Option<&mut crate::audio::Audio>) -> bool {
    reveal::advance(
        crate::modern_menu::style::modern(),
        model,
        upright,
        assembly,
        audio,
    )
}

#[test]
fn upgrade_maps_mod_events() {
    assert!(assembly("blaster", 2).mount.is_some());
    assert!(assembly("ryno", 2).mount.is_none());
    let data = assembly("blaster", 2).mesh;
    let n = u32::from_le_bytes(data[..4].try_into().unwrap()) as usize;
    let (verts, ix) = data[8..].split_at(n * 20);
    assert!(verts.chunks_exact(20).all(|p| p[18] < 46 && p[19] < 10));
    assert_eq!(
        ix.len(),
        u32::from_le_bytes(data[4..8].try_into().unwrap()) as usize * 4
    );
    for tri in ix.chunks_exact(12) {
        let group =
            |x: &[u8]| verts[u32::from_le_bytes(x[..4].try_into().unwrap()) as usize * 20 + 18];
        assert_eq!(group(tri), group(&tri[4..]));
        assert_eq!(group(tri), group(&tri[8..]));
    }
    assert_eq!(model("wrench"), Some(WRENCH_PREVIEW));
    assert_eq!(model("blaster"), Some(168));
    assert_eq!(upright([0., -1., 0.]), [1., 0., 0.]);
    assert_eq!(upright([-1., 0., 0.]), [0., -1., 0.]);
    assert_eq!(model("none"), None);
    assert!(reveal::parse("arsenal-mastery", "rac.upgrade blaster 1 2").is_some());
    for line in [
        "rac.upgrade blaster 2 2",
        "rac.upgrade blaster 2 1",
        "rac.upgrade blaster 0 1",
        "rac.upgrade blaster 1 2 extra",
    ] {
        assert!(reveal::parse("arsenal-mastery-2016", line).is_none());
    }
    assert!(reveal::parse("other", "rac.upgrade blaster 1 2").is_none());
}

// Use the held pose only in the reveal. The menu still addresses the original class.
pub(crate) const WRENCH_PREVIEW: u32 = 0x5e01_0047;
pub(crate) fn held_wrench(
    mut mesh: crate::mesh::Mesh,
    held: &(Vec<[f32; 3]>, Vec<[f32; 3]>),
) -> crate::mesh::Mesh {
    mesh.positions.clone_from(&held.0);
    mesh.normals.clone_from(&held.1);
    mesh
}

#[test]
#[ignore = "private PAL preview geometry calibration"]
fn mastery_preview_geometry() {
    let path = std::env::var("ORACLE_ISO").unwrap();
    let mut disc = crate::iso::Disc::open(std::path::Path::new(&path)).unwrap();
    let levels = crate::toc::read_levels(&mut disc).unwrap();
    let l = crate::level::Level::load(&mut disc, &levels[3]).unwrap();
    let classes = crate::mobies::gadget_classes(&l).unwrap();
    for id in [9, 10, 11, 13, 14, 15, 16, 17, 18, 19, 20, 21, 23, 24, 25] {
        let class = crate::inventory::preview_class(id).unwrap();
        let m = &classes[&class].mesh;
        assert!(!m.positions.is_empty());
        if let Ok(dir) = std::env::var("RAC_PREVIEW_CALIBRATION") {
            std::fs::write(
                std::path::Path::new(&dir).join(format!("{id}.obj")),
                crate::mesh::to_obj(std::slice::from_ref(m)),
            )
            .unwrap();
        }
    }
}
