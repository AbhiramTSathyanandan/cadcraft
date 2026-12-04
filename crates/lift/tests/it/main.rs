//! Snapshot tests: three SVGs per crane type and view: the type's defaults, a second pose (boom
//! up, slewed round) and a third, type-specific working pose; and one per load, rigging and site
//! object kind and view, as placed (loads carry the fixed label `12.5 t`). Compared byte for byte; `UPDATE_SNAPSHOTS=1 cargo test -p
//! cadcraft-lift` rewrites them. A changed snapshot is reviewed by eye before it is accepted.

mod dims;
mod poses;
mod review;
mod svg;

use std::path::PathBuf;

use cadcraft_lift::{
    CraneType, LIFT_VERSION, LiftKind, LiftParams, LoadParams, LoadShape, RiggingKind, RiggingParams, SiteKind, SiteParams, View, build,
};
use poses::{default_pose, second_pose, third_pose};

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
            out.push((format!("{}_{}_pose3", type_name(t), view_name(v)), third_pose(t, v)));
            out.push((format!("{}_{}_pose2", type_name(t), view_name(v)), second_pose(t, v)));
        }
    }
    for v in [View::Elevation, View::Plan] {
        let obj = |kind: LiftKind| LiftParams { version: LIFT_VERSION, view: v, kind };
        for shape in LoadShape::ALL {
            let name = match shape {
                LoadShape::Box => "box",
                LoadShape::VesselHorizontal => "vessel_horizontal",
                LoadShape::VesselVertical => "vessel_vertical",
                LoadShape::Beam => "beam",
                LoadShape::Module => "module",
            };
            // A fixed fixture string, so the text path is covered; nothing reads it.
            let l = LoadParams { label: "12.5 t".into(), ..LoadParams::for_shape(shape) };
            out.push((format!("load_{name}_{}", view_name(v)), obj(LiftKind::Load(l))));
        }
        for kind in RiggingKind::ALL {
            let name = match kind {
                RiggingKind::Sling2Leg => "sling_2_leg",
                RiggingKind::Sling4Leg => "sling_4_leg",
                RiggingKind::Shackle => "shackle",
                RiggingKind::SpreaderBeam => "spreader_beam",
                RiggingKind::LiftingBeam => "lifting_beam",
            };
            out.push((format!("rigging_{name}_{}", view_name(v)), obj(LiftKind::Rigging(RiggingParams { kind, ..RiggingParams::default() }))));
        }
        for kind in SiteKind::ALL {
            let name = match kind {
                SiteKind::Building => "building",
                SiteKind::PipeRack => "pipe_rack",
                SiteKind::Tank => "tank",
                SiteKind::Fence => "fence",
                SiteKind::Road => "road",
                SiteKind::GroundLine => "ground_line",
            };
            out.push((format!("site_{name}_{}", view_name(v)), obj(LiftKind::Site(SiteParams { kind, ..SiteParams::default() }))));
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

/// The second pose shows something the default does not, for every type and view (a pose that
/// clamps back to the default teaches the review sheet nothing).
#[test]
fn second_pose_differs_from_the_default() {
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            assert_ne!(build(&second_pose(t, v)), build(&default_pose(t, v)), "{t:?} {v:?}: pose 2 draws the default");
        }
    }
}

/// The third pose shows something the second does not, for every type and view.
#[test]
fn third_pose_differs_from_the_second() {
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            assert_ne!(build(&third_pose(t, v)), build(&second_pose(t, v)), "{t:?} {v:?}: pose 3 draws pose 2");
        }
    }
}

/// The review sheet: a page per type, a box per view, three poses each, every type's sources, and
/// nothing it would have to fetch.
#[test]
fn review_sheet_has_twenty_boxes_and_three_poses_each() {
    let html = review::sheet();
    assert_eq!(html.matches("<section class=\"page\"").count(), 10, "a page per crane type");
    assert_eq!(html.matches("Reads as the right type").count(), 20, "a box per type and view");
    let close_ups = html.matches("close-up, different scale").count();
    assert_eq!(html.matches("<svg").count() - close_ups, 60, "three poses in each of two views for ten types");
    for t in CraneType::ALL {
        let source = cadcraft_lift::proportion_source(t);
        let shown = source.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        assert!(html.contains(&shown), "{t:?}: its proportion source is missing");
    }
    for banned in ["not drawn", "simple outline", "http"] {
        assert!(!html.contains(banned), "the sheet contains {banned:?}");
    }
    assert!(html.contains("lift engineer"), "titled for the lift engineer");
    assert!(html.contains("size: A3 landscape"), "printed on A3 landscape");
}

/// Each page names the sources of the part families drawn on it, not only its type's; and a tower
/// type's captions call its boom the jib.
#[test]
fn review_sheet_names_each_drawn_parts_sources() {
    let html = review::sheet();
    let pages: Vec<&str> = html.split("<section class=\"page\">").skip(1).collect();
    assert_eq!(pages.len(), 10);
    let page = |name: &str| pages.iter().find(|p| p.contains(&format!("<h2>{name}</h2>"))).copied().unwrap_or_default();
    for (name, keys) in [
        ("All-terrain", &["superlift.guying", "outriggers.box", "hook.block_scale"][..]),
        ("Wheeled lattice boom", &["superlift.wagon", "jib.luffing", "outriggers.box"][..]),
        ("Crawler, telescopic boom", &["jib.swing_away", "outriggers.track_mats"][..]),
        ("Crawler, lattice boom", &["superlift.tray", "jib.luffing", "counterweight.carbody", "outriggers.track_mats", "hook.block_scale"][..]),
        ("Truck-mounted", &["outriggers.front_jack", "outriggers.box"][..]),
        ("Mini crawler (spider)", &["outriggers.legs", "hook.block_scale"][..]),
        ("Pick-and-carry", &["hook.block_scale"][..]),
    ] {
        for k in keys {
            let text = cadcraft_lift::source_text(k).replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
            assert!(page(name).contains(&format!("<li>Part {k}: {text}</li>")), "{name}: the source of {k} is missing");
        }
    }
    assert!(!page("Pick-and-carry").contains("Part outriggers."), "a pick-and-carry has no outriggers");
    for name in ["Tower crane", "Mobile tower crane"] {
        assert!(page(name).contains(": jib ") && !page(name).contains(": boom "), "{name}: its captions call the boom the jib");
    }
    assert!(page("All-terrain").contains(": boom "), "an all-terrain keeps its boom");
    // A machine drawn too small to judge at its column's scale gets a close-up; one already
    // large does not.
    for name in ["All-terrain", "Crawler, lattice boom", "Wheeled lattice boom"] {
        assert_eq!(page(name).matches("close-up, different scale").count(), 1, "{name}: its chassis needs a close-up");
    }
    assert!(!page("Pick-and-carry").contains("close-up"), "the pick-and-carry is large enough");
}
