//! The engineer's own dimensions (`dims`): a crane without them draws exactly as before, each one
//! moves what it names, and one outside the drawable range is reported, never moved silently.

use cadcraft_geom::Vec2;
use cadcraft_lift::{
    CraneDims, CraneParams, CraneType, DimField, LiftKind, LiftParams, OutriggerPosition, Piece, Prim, SuperliftKind, SuperliftParams, View, anchors,
    build, clamped_dims, dim_limits, effective_dims, limits,
};

use crate::poses::{default_pose, second_pose, third_pose};

fn crane(p: &LiftParams) -> CraneParams {
    match &p.kind {
        LiftKind::Crane(c) => c.clone(),
        _ => panic!("not a crane"),
    }
}

fn with_crane(p: &LiftParams, c: CraneParams) -> LiftParams {
    LiftParams { kind: LiftKind::Crane(c), ..p.clone() }
}

/// The default crane of `t` in view `v`, ready for a dimension: a counterweight where it can
/// carry one, and a superlift where the type takes one (its dimensions need it).
fn base(t: CraneType, v: View) -> CraneParams {
    let mut c = crane(&default_pose(t, v));
    let l = limits(t);
    c.counterweight.slabs = c.counterweight.slabs.max(l.slabs.min.max(1).min(l.slabs.max));
    if l.superlift {
        c.superlift = Some(SuperliftParams { kind: SuperliftKind::Tray, mast_m: l.superlift_mast.def, radius_m: l.superlift_radius.def });
    }
    c.clamped()
}

fn with_dim(c: &CraneParams, f: DimField, v: f64) -> CraneParams {
    let mut c = c.clone();
    let mut d = c.dims.take().unwrap_or_default();
    d.set(f, Some(v));
    // The front and rear body make the carrier length together: one is given with the other.
    match f {
        DimField::FrontBody if d.rear_body_m.is_none() => d.set(DimField::RearBody, drawn(&c, DimField::RearBody)),
        DimField::RearBody if d.front_body_m.is_none() => d.set(DimField::FrontBody, drawn(&c, DimField::FrontBody)),
        _ => {}
    }
    c.dims = Some(d);
    c.clamped()
}

fn drawn(c: &CraneParams, f: DimField) -> Option<f64> {
    effective_dims(c).into_iter().find(|(g, _)| *g == f).map(|(_, v)| v)
}

/// A value of `f` on `c` inside the drawable range and clearly away from what is drawn now.
fn other_value(c: &CraneParams, f: DimField) -> f64 {
    let r = dim_limits(c.crane_type).into_iter().find(|(g, _)| *g == f).map(|(_, r)| r).unwrap_or_else(|| panic!("{f:?}"));
    let now = drawn(c, f).unwrap_or(r.def);
    let up = now + (r.max - now) * 0.4;
    let down = now - (now - r.min) * 0.4;
    // Some dimensions are bounded by the carrier too (the slew centre and the front body lie on
    // it, a spider's tracks inside its body): those go down from what is drawn.
    let bounded =
        matches!(f, DimField::SlewCentreFromFront | DimField::FrontBody) || (f == DimField::TrackGauge && c.crane_type == CraneType::MiniSpider);
    let v = if !bounded && r.max - now >= now - r.min { up } else { down };
    if f == DimField::Axles { v.round().clamp(r.min, r.max) } else { v }
}

fn pieces(prims: &[Prim], piece: Piece) -> Vec<Vec<Vec2>> {
    prims.iter().filter(|p| p.piece() == piece).map(Prim::points).collect()
}

fn centre(pts: &[Vec2]) -> Vec2 {
    pts.iter().fold(Vec2::ZERO, |a, p| a + *p) * (1.0 / pts.len().max(1) as f64)
}

fn span(pts: impl Iterator<Item = f64> + Clone) -> f64 {
    pts.clone().fold(f64::NEG_INFINITY, f64::max) - pts.fold(f64::INFINITY, f64::min)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

#[test]
fn cranes_without_dims_draw_exactly_as_before() {
    // `dims` left out, given empty, or holding only dimensions the type does not use: the same
    // primitives, the same anchors (the snapshots compare the saved drawings byte for byte).
    for t in CraneType::ALL {
        let unused: Vec<DimField> = DimField::ALL.into_iter().filter(|f| !dim_limits(t).iter().any(|(g, _)| g == f)).collect();
        for v in [View::Elevation, View::Plan] {
            for p in [default_pose(t, v), second_pose(t, v), third_pose(t, v)] {
                let before = build(&p);
                let mut empty = crane(&p);
                empty.dims = Some(Box::default());
                let mut foreign = crane(&p);
                let mut d = CraneDims::default();
                for f in &unused {
                    d.set(*f, Some(3.0));
                }
                foreign.dims = Some(Box::new(d));
                for c in [empty, foreign] {
                    let q = with_crane(&p, c);
                    assert_eq!(build(&q), before, "{t:?} {v:?}");
                    assert_eq!(anchors(&q), anchors(&p), "{t:?} {v:?}");
                    assert_eq!(crane(&q.clamped()).dims, None, "{t:?}: nothing the type uses was kept");
                }
            }
        }
    }
}

#[test]
fn every_dim_a_type_uses_changes_its_drawing() {
    let mut tried = 0;
    for t in CraneType::ALL {
        for (f, _) in dim_limits(t) {
            let b = base(t, View::Elevation);
            let v = other_value(&b, f);
            let changed = with_dim(&b, f, v);
            assert!(near(drawn(&changed, f).unwrap_or(f64::NAN), v), "{t:?} {f:?}: asked {v}, drawn {:?}", drawn(&changed, f));
            assert!(clamped_dims(&changed).is_empty(), "{t:?} {f:?}: {:?}", clamped_dims(&changed));
            let differs = [View::Elevation, View::Plan].into_iter().any(|view| {
                let p = LiftParams::default_for(t, view);
                let b = base(t, view);
                build(&with_crane(&p, b.clone())) != build(&with_crane(&p, with_dim(&b, f, v)))
            });
            assert!(differs, "{t:?}: {} = {v} changes nothing drawn", f.name());
            tried += 1;
        }
    }
    assert!(tried > 60, "{tried}");
}

#[test]
fn each_dim_moves_what_it_names() {
    for t in CraneType::ALL {
        let uses = |f: DimField| dim_limits(t).iter().any(|(g, _)| *g == f);
        let el = |c: &CraneParams| with_crane(&LiftParams::default_for(t, View::Elevation), c.clone());
        let pl = |c: &CraneParams| with_crane(&LiftParams::default_for(t, View::Plan), c.clone());
        let b = base(t, View::Elevation);
        for (f, delta_of) in [(DimField::BoomPivotHeight, 1usize), (DimField::BoomPivotOffset, 0)] {
            if !uses(f) {
                continue;
            }
            let v = other_value(&b, f);
            let (a0, a1) = (anchors(&el(&b)).boom_pivot, anchors(&el(&with_dim(&b, f, v))).boom_pivot);
            let moved = if delta_of == 1 { a1.y - a0.y } else { a1.x - a0.x };
            assert!(near(moved, v - drawn(&b, f).unwrap_or(0.0)), "{t:?} {f:?}: pivot moved {moved}");
        }
        if uses(DimField::TailSwing) {
            let v = other_value(&b, DimField::TailSwing).max(drawn(&b, DimField::TailSwing).unwrap_or(0.0));
            assert!(near(anchors(&el(&with_dim(&b, DimField::TailSwing, v))).tail_swing_m, v), "{t:?}: tail swing");
        }
        for (f, across) in [(DimField::OutriggerSpreadTrans, true), (DimField::OutriggerSpreadLong, false)] {
            if !uses(f) {
                continue;
            }
            let mut c = b.clone();
            c.outriggers.position = OutriggerPosition::Full;
            let v = other_value(&c, f).max(c.chassis.width_m + 0.5);
            let prims = build(&pl(&with_dim(&c, f, v)));
            // The pads either side of the carrier (a truck's front jack pad is on the centreline).
            let pads: Vec<Vec2> = pieces(&prims, Piece::OutriggerPad).iter().map(|p| centre(p)).filter(|p| p.y.abs() > 0.1).collect();
            assert_eq!(pads.len(), 4, "{t:?}");
            let got = if across { span(pads.iter().map(|p| p.y)) } else { span(pads.iter().map(|p| p.x)) };
            assert!(near(got, v), "{t:?} {f:?}: pads {got} apart, asked {v}");
        }
        if uses(DimField::SlewCentreFromFront) {
            let v = other_value(&b, DimField::SlewCentreFromFront);
            let prims = build(&pl(&with_dim(&b, DimField::SlewCentreFromFront, v)));
            let front = pieces(&prims, Piece::CarrierBody).iter().flatten().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
            assert!(near(front, v), "{t:?}: the front is {front} from the slew centre, asked {v}");
        }
        if uses(DimField::TrackLength) {
            let v = other_value(&b, DimField::TrackLength);
            let prims = build(&pl(&with_dim(&b, DimField::TrackLength, v)));
            let tracks = pieces(&prims, Piece::Track);
            assert!(!tracks.is_empty() && tracks.iter().all(|p| near(span(p.iter().map(|q| q.x)), v)), "{t:?}: track length");
        }
        if uses(DimField::MastHeight) {
            let v = other_value(&b, DimField::MastHeight);
            let moved = anchors(&el(&with_dim(&b, DimField::MastHeight, v))).boom_pivot.y - anchors(&el(&b)).boom_pivot.y;
            assert!(near(moved, v - b.chassis.mast_height_m), "{t:?}: the jib rises with the mast");
        }
        if uses(DimField::LegReach) {
            let v = other_value(&b, DimField::LegReach);
            let prims = build(&pl(&with_dim(&b, DimField::LegReach, v)));
            let pads = pieces(&prims, Piece::OutriggerPad);
            assert!(pads.len() == 4 && pads.iter().all(|p| near(centre(p).len(), v)), "{t:?}: leg pads {v} from the slew centre");
        }
        if uses(DimField::SuperliftRadius) {
            let v = other_value(&b, DimField::SuperliftRadius);
            let moved = anchors(&el(&with_dim(&b, DimField::SuperliftRadius, v))).rear_reach_m - anchors(&el(&b)).rear_reach_m;
            assert!(near(moved, v - drawn(&b, DimField::SuperliftRadius).unwrap_or(0.0)), "{t:?}: superlift radius");
        }
    }
}

#[test]
fn dims_out_of_range_are_reported_not_silently_clamped() {
    for t in CraneType::ALL {
        for (f, r) in dim_limits(t) {
            let b = base(t, View::Elevation);
            for asked in [r.max + 1.0, r.min - 1.0] {
                if f == DimField::Axles && asked < 0.0 {
                    continue;
                }
                let c = with_dim(&b, f, asked);
                let report = clamped_dims(&c);
                let entry = report.iter().find(|d| d.field == f);
                let Some(e) = entry else { panic!("{t:?} {f:?} {asked}: not reported ({report:?})") };
                assert!(near(e.asked, asked) && e.drawn.is_finite() && !near(e.drawn, asked), "{t:?} {f:?}: {e:?}");
                // What was asked is kept, so the report survives a save and a later look.
                assert_eq!(c.dims.as_ref().and_then(|d| d.get(f)).map(|v| near(v, asked)), Some(true), "{t:?} {f:?}");
                assert_eq!(c.clone().clamped(), c, "{t:?} {f:?}: clamping twice changes the crane");
            }
        }
    }
}

#[test]
fn hostile_dims_never_panic() {
    for t in CraneType::ALL {
        for f in DimField::ALL {
            for v in [f64::NAN, f64::INFINITY, -f64::INFINITY, 1e308, -1e308, 0.0, -0.0, f64::MIN_POSITIVE] {
                let mut c = crane(&second_pose(t, View::Elevation));
                c.superlift = Some(SuperliftParams { kind: SuperliftKind::Wagon, mast_m: 1e308, radius_m: -1e308 });
                let mut d = CraneDims::default();
                d.set(f, Some(v));
                d.front_body_m = Some(v);
                d.rear_body_m = Some(v);
                c.dims = Some(Box::new(d));
                for view in [View::Elevation, View::Plan] {
                    let p = with_crane(&LiftParams::default_for(t, view), c.clone());
                    let prims = build(&p);
                    assert!(prims.iter().all(|q| q.points().iter().all(|pt| pt.is_finite())), "{t:?} {f:?} {v}");
                    let a = anchors(&p);
                    assert!(a.radius_m.is_finite() && a.tail_swing_m.is_finite(), "{t:?} {f:?} {v}");
                    assert!(effective_dims(&c).iter().all(|(_, x)| x.is_finite()), "{t:?} {f:?} {v}");
                    let _ = clamped_dims(&c);
                }
            }
        }
    }
}
