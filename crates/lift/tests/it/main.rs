//! Snapshot tests: one SVG per crane type and view at the type's defaults, a second pose for the
//! ported types and each type with its own recipe, and a third, type-specific pose for the new
//! types. Compared byte for byte; `UPDATE_SNAPSHOTS=1 cargo test -p
//! cadcraft-lift` rewrites them. A changed snapshot is reviewed by eye before it is accepted.

mod poses;
mod svg;

use std::path::PathBuf;

use cadcraft_lift::{CraneType, LiftParams, View, build};
use poses::{default_pose, second_pose, third_pose};

/// Types with a third, type-specific pose snapshot (`_pose3`); each type task adds its type.
const WITH_THIRD: [CraneType; 5] =
    [CraneType::TruckMounted, CraneType::RoughTerrain, CraneType::MiniSpider, CraneType::PickAndCarry, CraneType::Tower];

/// Types with the second pose snapshot (`_pose2`): the ported four and each new type.
const WITH_SECOND: [CraneType; 9] = [
    CraneType::AllTerrain,
    CraneType::WheeledLattice,
    CraneType::CrawlerLattice,
    CraneType::CrawlerTelescopic,
    CraneType::TruckMounted,
    CraneType::RoughTerrain,
    CraneType::MiniSpider,
    CraneType::PickAndCarry,
    CraneType::Tower,
];

fn type_name(t: CraneType) -> String {
    let s = format!("{t:?}");
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if ch.is_uppercase() && i > 0 {
            out.push('_');
        }
        out.extend(ch.to_lowercase());
    }
    out
}

fn view_name(v: View) -> &'static str {
    match v {
        View::Elevation => "elevation",
        View::Plan => "plan",
    }
}

fn cases() -> Vec<(String, LiftParams)> {
    let mut out = Vec::new();
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            out.push((format!("{}_{}", type_name(t), view_name(v)), default_pose(t, v)));
            if WITH_THIRD.contains(&t) {
                out.push((format!("{}_{}_pose3", type_name(t), view_name(v)), third_pose(t, v)));
            }
            if WITH_SECOND.contains(&t) {
                out.push((format!("{}_{}_pose2", type_name(t), view_name(v)), second_pose(t, v)));
            }
        }
    }
    out
}

#[test]
fn snapshots() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots");
    let update = std::env::var_os("UPDATE_SNAPSHOTS").is_some_and(|v| v == "1");
    let mut failed = Vec::new();
    for (name, p) in cases() {
        let got = svg::render(&build(&p));
        let path = dir.join(format!("{name}.svg"));
        if update {
            std::fs::create_dir_all(&dir).expect("snapshot dir");
            std::fs::write(&path, &got).expect("write snapshot");
            continue;
        }
        match std::fs::read_to_string(&path) {
            Ok(want) if want == got => {}
            Ok(_) => failed.push(format!("{name}: differs")),
            Err(_) => failed.push(format!("{name}: missing")),
        }
    }
    assert!(failed.is_empty(), "snapshots out of date (run with UPDATE_SNAPSHOTS=1 and review): {failed:#?}");
}
