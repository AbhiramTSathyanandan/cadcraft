//! Snapshot tests: one SVG per crane type and view at the type's defaults, and a second pose
//! for the four ported types. Compared byte for byte; `UPDATE_SNAPSHOTS=1 cargo test -p
//! cadcraft-lift` rewrites them. A changed snapshot is reviewed by eye before it is accepted.

mod svg;

use std::path::PathBuf;

use cadcraft_lift::{CraneType, LiftKind, LiftParams, OutriggerPosition, View, build};

const PORTED: [CraneType; 4] = [CraneType::AllTerrain, CraneType::WheeledLattice, CraneType::CrawlerLattice, CraneType::CrawlerTelescopic];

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

/// Boom angle 30°, slew 180°, outriggers half out where the type has them.
fn second_pose(t: CraneType, v: View) -> LiftParams {
    let mut p = LiftParams::default_for(t, v);
    if let LiftKind::Crane(c) = &mut p.kind {
        c.boom.angle_deg = 30.0;
        c.slew_deg = 180.0;
        if cadcraft_lift::limits(t).outriggers.contains(&OutriggerPosition::Half) {
            c.outriggers.position = OutriggerPosition::Half;
        }
    }
    p
}

fn cases() -> Vec<(String, LiftParams)> {
    let mut out = Vec::new();
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            out.push((format!("{}_{}", type_name(t), view_name(v)), LiftParams::default_for(t, v)));
            if PORTED.contains(&t) {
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
