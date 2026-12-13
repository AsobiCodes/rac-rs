//! Offline camera tracks for hidden --shot runs. Index by captured field,
//! not wall time, so separate passes have the same camera at every cut.
use crate::retail::devtools::Cam;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
struct Key {
    pose: [f32; 5],
    divider: Option<f32>,
}

fn key(line: &str) -> Option<Key> {
    let v = line
        .split_ascii_whitespace()
        .map(str::parse::<f32>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    if !(5..=6).contains(&v.len()) || !v.iter().all(|n| n.is_finite()) {
        return None;
    }
    Some(Key {
        pose: v[..5].try_into().ok()?,
        divider: v.get(5).copied(),
    })
}

pub(super) fn camera(capture: bool, lens: f32) -> Option<Cam> {
    if !capture || !crate::retail::devtools::enabled() {
        return None;
    }
    static TRACK: OnceLock<Option<Vec<Key>>> = OnceLock::new();
    let track = TRACK
        .get_or_init(|| {
            let text = std::env::var("RAC_CINE_PATH").ok()?;
            text.split(';').map(key).collect::<Option<Vec<_>>>()
        })
        .as_ref()?;
    let i = crate::retail::SHOT_ALLOW.load(std::sync::atomic::Ordering::Relaxed) as usize;
    let k = track.get(i).or_else(|| track.last())?;
    if let Some(x) = k.divider {
        rac_engine::splitview::capture_divider(x);
    }
    let [x, y, z, az, el] = k.pose;
    Some(([x, y, z], az.to_radians(), el.to_radians(), lens))
}

#[test]
fn mastery149_capture_path() {
    let k = key("-1.25 0 42 180 -30 0.25").unwrap();
    assert_eq!(k.divider, Some(0.25));
    assert_eq!(k.pose[4], -30.);
    assert!(key("0 1 2 NaN 0").is_none());
    assert!(key("0 1 2 3").is_none());
}
