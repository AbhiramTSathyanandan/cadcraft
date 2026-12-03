use cadcraft_geom::Vec2;

use super::defaults::{AT, CR};
use super::*;
use crate::params::*;
use crate::prim::{Part, Piece, Prim, Sink};

const MM: f64 = 1e-3;

fn crane(t: CraneType, v: View, edit: impl FnOnce(&mut CraneParams)) -> LiftParams {
    let mut p = LiftParams::default_for(t, v);
    if let LiftKind::Crane(c) = &mut p.kind {
        edit(c);
    }
    p
}

fn count(prims: &[Prim], piece: Piece) -> usize {
    prims.iter().filter(|p| p.piece() == piece).count()
}

fn of_part(prims: &[Prim], part: Part) -> Vec<Prim> {
    prims.iter().filter(|p| p.part() == part).cloned().collect()
}

fn near(a: Vec2, b: Vec2, tol: f64) -> bool {
    a.dist(b) <= tol
}

/// Every vertex, circle edge and arc point a primitive draws.
fn outline(p: &Prim) -> Vec<Vec2> {
    match p {
        Prim::Circle { c, r, .. } => (0..16).map(|i| *c + Vec2::from_angle(f64::from(i) * std::f64::consts::TAU / 16.0) * *r).collect(),
        Prim::Arc { c, r, start, end, .. } => (0..=8).map(|i| *c + Vec2::from_angle(start + (end - start) * f64::from(i) / 8.0) * *r).collect(),
        _ => p.points(),
    }
}

/// The types the shared geometry tests run on: every type, each with its own recipe.
fn drawn() -> Vec<CraneType> {
    CraneType::ALL.to_vec()
}

#[test]
fn boom_tip_matches_trig() {
    for t in drawn() {
        for v in [View::Elevation, View::Plan] {
            for (len, ang) in [(20.0, 0.0), (30.0, 33.0), (45.0, 60.0), (60.0, 85.0), (60.0, crate::limits::limits(t).boom_angle.max)] {
                let p = crane(t, v, |c| {
                    c.boom.length_m = len;
                    c.boom.angle_deg = ang;
                });
                let a = anchors(&p);
                let LiftKind::Crane(c) = &p.clone().clamped().kind else { continue };
                let (l, r) = (c.boom.length_m, c.boom.angle_deg.to_radians());
                let want = match v {
                    View::Elevation => a.boom_pivot + Vec2::new(l * r.cos(), l * r.sin()),
                    View::Plan => a.boom_pivot + Vec2::new(l * r.cos(), 0.0),
                };
                assert!(near(a.boom_tip, want, MM), "{t:?} {v:?} {len} {ang}: tip {:?} want {want:?}", a.boom_tip);
                assert_eq!(a.jib_tip, a.boom_tip, "no jib: the jib tip is the boom tip");

                // The drawn boom starts at the pivot and ends at the tip.
                let boom = of_part(&build(&p), Part::Boom);
                let pts: Vec<Vec2> = boom.iter().flat_map(outline).collect();
                let depth = CR.boom_depth.max(AT.boom_depth);
                assert!(pts.iter().any(|q| near(*q, a.boom_pivot, depth)), "{t:?} {v:?}: boom does not start at the pivot");
                assert!(pts.iter().any(|q| near(*q, a.boom_tip, depth)), "{t:?} {v:?}: boom does not reach the tip");
                // In plan a steep boom is short while what stands behind its foot (the pendants
                // back to the A-frame) is not: there, past the tip means further along the boom.
                let along = (a.boom_tip - a.boom_pivot).normalized();
                let reach = match v {
                    View::Elevation => pts.iter().map(|q| q.dist(a.boom_pivot)).fold(0.0, f64::max),
                    View::Plan => pts.iter().map(|q| (*q - a.boom_pivot).dot(along)).fold(0.0, f64::max),
                };
                assert!(
                    reach <= a.boom_pivot.dist(a.boom_tip) + depth,
                    "{t:?} {v:?} {len} {ang}: boom drawn past its tip: {reach} vs {} + {depth}",
                    a.boom_pivot.dist(a.boom_tip)
                );
            }
        }
    }
}

#[test]
fn jib_tip_is_reported_by_trig_and_carries_the_hook() {
    let p = crane(CraneType::AllTerrain, View::Elevation, |c| {
        c.boom.angle_deg = 60.0;
        c.jib = Some(JibParams { kind: JibKind::FixedFly, length_m: 12.0, offset_deg: 20.0 });
    });
    let a = anchors(&p);
    let want = a.boom_tip + Vec2::from_angle(40f64.to_radians()) * 12.0;
    assert!(near(a.jib_tip, want, MM), "{:?} want {want:?}", a.jib_tip);
    assert!((a.hook.x - a.jib_tip.x).abs() < MM);
    assert!((a.radius_m - a.hook.x.abs()).abs() < MM);
}

#[test]
fn hook_hangs_vertical_below_tip() {
    for t in drawn() {
        for slew in [0.0, 180.0] {
            for ang in (0..=85).step_by(5) {
                let p = crane(t, View::Elevation, |c| {
                    c.boom.angle_deg = f64::from(ang);
                    c.slew_deg = slew;
                });
                let a = anchors(&p);
                let LiftKind::Crane(c) = &p.clone().clamped().kind else { continue };
                // Under the hang point: the tip, or the trolley on a tower jib.
                assert!((a.hook.x - a.hang.x).abs() < MM, "{t:?} {ang}°: hook not under the hang point");
                if crate::limits(t).trolley.min >= crate::limits(t).trolley.max {
                    assert!(near(a.hang, a.boom_tip, MM), "{t:?} {ang}°: the hang point is the tip");
                }
                let want_y = (a.hang.y - c.hook_drop_m).max(0.0);
                assert!((a.hook.y - want_y).abs() < MM, "{t:?} {ang}°: hook at {} want {want_y}", a.hook.y);
                assert!(a.hook.y >= 0.0);
                assert!((a.radius_m - a.hook.x.abs()).abs() < MM);

                let prims = build(&p);
                let hook = of_part(&prims, Part::Hook);
                for q in &hook {
                    for v in q.points() {
                        assert!((v.x - a.hook.x).abs() <= AT.boom_depth, "{t:?} {ang}°: {:?} strays from the hoist line", q.piece());
                        assert!(v.y >= a.hook.y - MM && v.y <= a.hang.y + MM, "{t:?} {ang}°: hook part outside hang..hook");
                    }
                }
                assert!(hook.iter().any(|q| q.piece() == Piece::Hook && (q.min_y() - a.hook.y).abs() < MM), "{t:?}: hook point");
            }
        }
    }
}

#[test]
fn slew_180_mirrors_superstructure_not_chassis() {
    let upper = [Part::Superstructure, Part::Counterweight, Part::Boom, Part::Jib, Part::Hook];
    // A type that does not slew is held at slew 0 (`pick_and_carry_offers_no_slew`).
    for t in drawn().into_iter().filter(|t| crate::limits(*t).slews) {
        let at = |slew: f64| build(&crane(t, View::Elevation, |c| c.slew_deg = slew));
        let front = at(0.0);
        for (slew, mirrored) in [(180.0, true), (90.0, true), (270.0, true), (89.0, false), (271.0, false)] {
            let other = at(slew);
            let fixed = |ps: &[Prim]| ps.iter().filter(|p| !upper.contains(&p.part())).cloned().collect::<Vec<_>>();
            let moved = |ps: &[Prim]| ps.iter().filter(|p| upper.contains(&p.part())).cloned().collect::<Vec<_>>();
            assert_eq!(fixed(&other), fixed(&front), "{t:?} slew {slew}: the chassis moved");
            let want: Vec<Prim> = if mirrored { moved(&front).into_iter().map(Prim::mirrored_x).collect() } else { moved(&front) };
            assert_eq!(moved(&other), want, "{t:?} slew {slew}: upper works mirrored={mirrored} expected");
        }
        let a0 = anchors(&crane(t, View::Elevation, |_| {}));
        let a1 = anchors(&crane(t, View::Elevation, |c| c.slew_deg = 180.0));
        assert!(a0.boom_tip.x * a1.boom_tip.x < 0.0 || a0.boom_tip.x.abs() < MM, "{t:?}: the tip changes side");
    }
}

#[test]
fn plan_slew_rotates_the_upper_works_about_the_slew_centre() {
    for t in drawn().into_iter().filter(|t| crate::limits(*t).slews) {
        let a0 = anchors(&crane(t, View::Plan, |_| {}));
        let a = anchors(&crane(t, View::Plan, |c| c.slew_deg = 90.0));
        assert!(near(a.hook, a0.hook.rotate(std::f64::consts::FRAC_PI_2), MM), "{t:?}");
        assert!((a.radius_m - a0.radius_m).abs() < MM);
        assert!((a.hook.len() - a.radius_m).abs() < MM, "{t:?}: plan radius is the hook's distance from the slew centre");
    }
}

/// Pad centre y of the outrigger pads, furthest out.
fn pad_reach(prims: &[Prim]) -> Option<f64> {
    prims
        .iter()
        .filter(|p| p.piece() == Piece::OutriggerPad)
        .map(|p| {
            let pts = p.points();
            pts.iter().map(|q| q.y).sum::<f64>() / pts.len() as f64
        })
        .map(f64::abs)
        .reduce(f64::max)
}

#[test]
fn plan_outrigger_span_matches_params() {
    use OutriggerPosition as O;
    // Full transverse base and pad count: the truck adds its front jack's pad.
    for (t, or_trans, pads) in
        [(CraneType::AllTerrain, AT.or_trans, 4), (CraneType::WheeledLattice, AT.or_trans, 4), (CraneType::TruckMounted, defaults::TRUCK_OR_TRANS, 5)]
    {
        let span = |pos: O| {
            let p = crane(t, View::Plan, |c| c.outriggers.position = pos);
            let prims = build(&p);
            (pad_reach(&prims), prims)
        };
        let width = |p: &LiftParams| match &p.kind {
            LiftKind::Crane(c) => c.chassis.width_m,
            _ => 0.0,
        };
        let w = width(&LiftParams::default_for(t, View::Plan));
        let (full, prims) = span(O::Full);
        assert_eq!(count(&prims, Piece::OutriggerPad), pads, "{t:?}: {pads} pads");
        assert!((full.unwrap_or(0.0) * 2.0 - or_trans).abs() < MM, "{t:?}: full span is the transverse base");
        let half = span(O::Half).0.unwrap_or(0.0) * 2.0;
        let retracted = span(O::Retracted).0.unwrap_or(0.0) * 2.0;
        // The drawn pads are where `outriggers::span` says.
        for (pos, drawn) in [(O::Full, full.unwrap_or(0.0) * 2.0), (O::Half, half), (O::Retracted, retracted)] {
            let p = crane(t, View::Plan, |c| c.outriggers.position = pos).clamped();
            let LiftKind::Crane(c) = &p.kind else { continue };
            let said = super::outrigger_style(c).map(|s| super::outriggers::span(c, &s));
            assert!(said.is_some_and(|s| (s - drawn).abs() < MM), "{t:?} {pos:?}: span {said:?} vs drawn {drawn}");
        }
        assert!(or_trans > half && half > retracted, "{t:?}: full > half > retracted");
        assert!((retracted - w).abs() < MM, "{t:?}: retracted pads sit at the carrier sides");
        assert!(of_part(&span(O::None).1, Part::Outrigger).is_empty(), "{t:?}: None draws no outriggers");

        // pad size follows the parameter (the largest the type takes)
        let big = crate::limits(t).pad.max;
        let p = crane(t, View::Plan, |c| c.outriggers.pad_m = big);
        let pad = build(&p).into_iter().find(|q| q.piece() == Piece::OutriggerPad).map(|q| {
            let xs: Vec<f64> = q.points().iter().map(|v| v.x).collect();
            xs.iter().copied().fold(f64::MIN, f64::max) - xs.iter().copied().fold(f64::MAX, f64::min)
        });
        assert!((pad.unwrap_or(0.0) - big).abs() < MM, "{t:?}: pad {pad:?}");
    }
    for t in [CraneType::CrawlerLattice, CraneType::CrawlerTelescopic] {
        for v in [View::Plan, View::Elevation] {
            assert!(of_part(&build(&LiftParams::default_for(t, v)), Part::Outrigger).is_empty(), "{t:?}: crawlers have none");
        }
    }
}

#[test]
fn axle_count_draws_that_many_wheels() {
    for t in [CraneType::AllTerrain, CraneType::WheeledLattice] {
        let l = crate::limits(t).axles;
        for n in l.min..=l.max {
            for len in [crate::limits(t).chassis_length.min, 12.0] {
                let e = build(&crane(t, View::Elevation, |c| {
                    c.chassis.axles = n;
                    c.chassis.length_m = len;
                }));
                assert_eq!(count(&e, Piece::Wheel) as u32, n, "{t:?} elevation {n} axles");
                let p = build(&crane(t, View::Plan, |c| c.chassis.axles = n));
                assert_eq!(count(&p, Piece::Wheel) as u32, 2 * n, "{t:?} plan {n} axles");
                // every wheel under the carrier body, none overlapping the next
                let body = e.iter().find(|q| q.piece() == Piece::CarrierBody).map(Prim::points).unwrap_or_default();
                let (x0, x1) = body.iter().fold((f64::MAX, f64::MIN), |(a, b), q| (a.min(q.x), b.max(q.x)));
                let mut xs: Vec<(f64, f64)> = e
                    .iter()
                    .filter_map(|q| match q {
                        Prim::Circle { c, r, piece: Piece::Wheel, .. } => Some((c.x, *r)),
                        _ => None,
                    })
                    .collect();
                xs.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (x, r) in &xs {
                    assert!(*x - r >= x0 - MM && *x + r <= x1 + MM, "{t:?} {n} axles on {len} m: wheel outside the carrier");
                }
                for w in xs.windows(2) {
                    assert!(w[1].0 - w[0].0 >= w[0].1 * 2.0 - MM, "{t:?} {n} axles on {len} m: wheels overlap");
                }
            }
        }
    }
}

#[test]
fn lattice_boom_has_pendant_lines_and_telescopic_has_none() {
    for v in [View::Elevation, View::Plan] {
        for t in [CraneType::CrawlerLattice, CraneType::WheeledLattice] {
            let p = build(&LiftParams::default_for(t, v));
            assert!(count(&p, Piece::Pendant) > 0, "{t:?} {v:?}: pendants");
            assert!(has(&p, Piece::AFrame, Part::Superstructure), "{t:?} {v:?}: mast or A-frame");
            assert!(count(&p, Piece::Chord) >= 2 && count(&p, Piece::Lacing) > 0, "{t:?} {v:?}: chords and lacing");
            assert_eq!(count(&p, Piece::BoomSection), 0, "{t:?} {v:?}");
        }
        for t in [CraneType::AllTerrain, CraneType::CrawlerTelescopic] {
            let p = build(&LiftParams::default_for(t, v));
            assert_eq!(count(&p, Piece::Pendant) + count(&p, Piece::AFrame), 0, "{t:?} {v:?}");
            assert_eq!(count(&p, Piece::Chord) + count(&p, Piece::Lacing), 0, "{t:?} {v:?}");
        }
    }
    // pendants run from the mast top to the boom head
    let p = LiftParams::default_for(CraneType::CrawlerLattice, View::Elevation);
    let a = anchors(&p);
    let prims = build(&p);
    let pend = prims.iter().find(|q| q.piece() == Piece::Pendant).map(Prim::points).unwrap_or_default();
    let apex = prims
        .iter()
        .filter(|q| q.piece() == Piece::AFrame)
        .flat_map(Prim::points)
        .fold(Vec2::new(0.0, f64::MIN), |m, q| if q.y > m.y { q } else { m });
    assert!(pend.iter().any(|q| near(*q, apex, MM)), "pendant from the A-frame apex");
    assert!(pend.iter().any(|q| near(*q, a.boom_tip, CR.boom_depth)), "pendant to the boom head");

    // in plan the pendant hangs from the A-frame's apex cross-member, behind the boom foot
    for t in [CraneType::CrawlerLattice, CraneType::WheeledLattice] {
        let p = LiftParams::default_for(t, View::Plan);
        let prims = build(&p);
        let a = anchors(&p);
        let start = prims.iter().find(|q| q.piece() == Piece::Pendant).map(Prim::points).and_then(|v| v.first().copied());
        let on_frame = |q: Vec2| {
            prims.iter().filter(|r| r.piece() == Piece::AFrame).any(|r| match r {
                Prim::Line { a: e0, b: e1, .. } => (q.dist(*e0) + q.dist(*e1) - e0.dist(*e1)).abs() < MM,
                _ => false,
            })
        };
        assert!(start.is_some_and(on_frame), "{t:?}: plan pendant starts on the A-frame");
        assert!(start.is_some_and(|q| q.x < a.boom_pivot.x), "{t:?}: A-frame behind the boom foot");
    }
}

#[test]
fn telescopic_boom_draws_its_sections_nested_to_the_tip() {
    for t in [CraneType::AllTerrain, CraneType::CrawlerTelescopic] {
        let l = crate::limits(t).boom_sections;
        for n in l.min..=l.max {
            for len in [crate::limits(t).boom_length.min, 40.0] {
                let p = crane(t, View::Elevation, |c| {
                    c.boom.sections = n;
                    c.boom.length_m = len;
                });
                let prims = build(&p);
                assert_eq!(count(&prims, Piece::BoomSection) as u32, n, "{t:?} {n} sections");
                let a = anchors(&p);
                let far = prims.iter().filter(|q| q.piece() == Piece::BoomSection).flat_map(Prim::points);
                let reach = far.map(|q| (q - a.boom_pivot).dot((a.boom_tip - a.boom_pivot).normalized())).fold(f64::MIN, f64::max);
                assert!((reach - a.boom_pivot.dist(a.boom_tip)).abs() < MM, "{t:?} {n} sections on {len} m: reach {reach}");
            }
        }
    }
}

#[test]
fn defaults_match_erp_class_defaults() -> Result<(), String> {
    // Deliberate ruling (Task 2.2 addendum): the source of truth is drawing.ts in the ERP's
    // backend repository, which is not part of this one. Where that repository is not
    // checked out beside this one the comparison cannot run; the test says so and passes.
    let Some(src) = erp_drawing_ts()? else { return Ok(()) };
    for (name, ours) in [("AT", AT.fields().to_vec()), ("CR", CR.fields().to_vec())] {
        let theirs = parse_ts_const(&src, name);
        assert!(!theirs.is_empty(), "const {name} not found in drawing.ts");
        let mut ours_sorted: Vec<_> = ours.iter().map(|(k, _)| *k).collect();
        let mut theirs_sorted: Vec<_> = theirs.iter().map(|(k, _)| k.as_str()).collect();
        ours_sorted.sort_unstable();
        theirs_sorted.sort_unstable();
        assert_eq!(ours_sorted, theirs_sorted, "{name}: field names differ");
        for (k, v) in &theirs {
            let mine = ours.iter().find(|(o, _)| o == k).map(|(_, x)| *x);
            assert_eq!(mine, Some(*v), "{name}.{k}: drawing.ts says {v}");
        }
    }
    Ok(())
}

#[test]
fn type_defaults_draw_the_erp_class_default_crane() {
    // limits.rs holds the defaults; the four ported types must start from the ERP's class
    // default crane, or `default_for` draws a different machine from the lift-plan sheet.
    for t in [CraneType::AllTerrain, CraneType::WheeledLattice] {
        let LiftKind::Crane(c) = LiftParams::default_for(t, View::Elevation).kind else { continue };
        assert_eq!((c.chassis.length_m, c.chassis.width_m, c.outriggers.pad_m), (AT.carrier_l, AT.carrier_w, AT.pad), "{t:?}");
        assert_eq!(c.chassis.axles, 5, "{t:?}: drawing.ts draws five axles when none are measured");
    }
    for t in [CraneType::CrawlerLattice, CraneType::CrawlerTelescopic] {
        let LiftKind::Crane(c) = LiftParams::default_for(t, View::Elevation).kind else { continue };
        assert_eq!((c.chassis.length_m, c.chassis.track_gauge_m, c.chassis.track_shoe_m), (CR.track_l, CR.gauge, CR.shoe), "{t:?}");
    }
}

/// `backend` beside this repository's main checkout. The main checkout is found from git's
/// common directory, so a linked worktree (at any depth) and the main checkout resolve to the
/// same place.
fn default_backend() -> Option<std::path::PathBuf> {
    let out = std::process::Command::new("git")
        .args(["-C", env!("CARGO_MANIFEST_DIR"), "rev-parse", "--path-format=absolute", "--git-common-dir"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let common = std::path::PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    Some(common.parent()?.parent()?.join("backend"))
}

fn erp_drawing_ts() -> Result<Option<String>, String> {
    let backend = match std::env::var_os("CRANEYE_ERP_BACKEND") {
        Some(b) => std::path::PathBuf::from(b),
        None => match default_backend() {
            Some(b) => b,
            None => {
                println!(
                    "defaults_match_erp_class_defaults skipped: this checkout's git directory was not found, so there is no default backend path; set CRANEYE_ERP_BACKEND"
                );
                return Ok(None);
            }
        },
    };
    if !backend.join(".git").exists() {
        println!(
            "defaults_match_erp_class_defaults skipped: looked for the ERP backend repository at {} and found none (set CRANEYE_ERP_BACKEND to point elsewhere)",
            backend.display()
        );
        return Ok(None);
    }
    // The repository is there, so from here on a failure is a real one (the file moved, or
    // git is missing), not a reason to skip.
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(&backend)
        .args(["show", "origin/development:apps/api/src/lib/lift-plan-v2/drawing.ts"])
        .output();
    let out = match out {
        Ok(o) if o.status.success() => o.stdout,
        Ok(o) => return Err(format!("git show drawing.ts failed in {}: {}", backend.display(), String::from_utf8_lossy(&o.stderr))),
        Err(e) => return Err(format!("could not run git in {}: {e}", backend.display())),
    };
    Ok(Some(String::from_utf8_lossy(&out).into_owned()))
}

/// The numeric fields of `const NAME = { key: number, ... }` in a TypeScript source.
fn parse_ts_const(src: &str, name: &str) -> Vec<(String, f64)> {
    let Some(start) = src.find(&format!("const {name} = {{")) else { return Vec::new() };
    let body = &src[start..];
    let body = &body[body.find('{').unwrap_or(0) + 1..body.find('}').unwrap_or(body.len())];
    body.split([',', '\n'])
        .filter_map(|kv| {
            let (k, v) = kv.split_once(':')?;
            Some((k.trim().to_string(), v.trim().parse::<f64>().ok()?))
        })
        .collect()
}

fn has(prims: &[Prim], piece: Piece, part: Part) -> bool {
    prims.iter().any(|p| p.piece() == piece && p.part() == part)
}

#[test]
fn must_show_all_terrain() {
    let e = build(&LiftParams::default_for(CraneType::AllTerrain, View::Elevation));
    for (piece, part) in [
        (Piece::CarrierBody, Part::Chassis),
        (Piece::DriverCab, Part::Chassis),
        (Piece::Wheel, Part::Chassis),
        (Piece::House, Part::Superstructure),
        (Piece::CraneCab, Part::Superstructure),
        (Piece::BoomSection, Part::Boom),
        (Piece::OutriggerJack, Part::Outrigger),
        (Piece::OutriggerPad, Part::Outrigger),
        (Piece::Slab, Part::Counterweight),
        (Piece::HookBlock, Part::Hook),
        (Piece::HoistLine, Part::Hook),
    ] {
        assert!(has(&e, piece, part), "all-terrain elevation lacks {piece:?}");
    }
    // driver cab at the front, crane cab on the superstructure above the deck
    let cab_x = e.iter().filter(|p| p.piece() == Piece::DriverCab).flat_map(Prim::points).map(|v| v.x).fold(f64::MIN, f64::max);
    let body_x = e.iter().filter(|p| p.piece() == Piece::CarrierBody).flat_map(Prim::points).map(|v| v.x).fold(f64::MIN, f64::max);
    assert!((cab_x - body_x).abs() < MM, "driver cab at the carrier front");
    let p = build(&LiftParams::default_for(CraneType::AllTerrain, View::Plan));
    assert_eq!(count(&p, Piece::OutriggerBeam), 4);
    assert_eq!(count(&p, Piece::OutriggerPad), 4);
}

#[test]
fn must_show_wheeled_lattice() {
    let e = build(&LiftParams::default_for(CraneType::WheeledLattice, View::Elevation));
    for (piece, part) in [
        (Piece::CarrierBody, Part::Chassis),
        (Piece::Wheel, Part::Chassis),
        (Piece::OutriggerPad, Part::Outrigger),
        (Piece::Chord, Part::Boom),
        (Piece::Lacing, Part::Boom),
        (Piece::AFrame, Part::Superstructure),
        (Piece::Pendant, Part::Boom),
        (Piece::HookBlock, Part::Hook),
    ] {
        assert!(has(&e, piece, part), "wheeled lattice elevation lacks {piece:?}");
    }
}

#[test]
fn must_show_crawler_lattice() {
    let e = build(&LiftParams::default_for(CraneType::CrawlerLattice, View::Elevation));
    assert_eq!(count(&e, Piece::Track), 4, "one track outline: two runs and two ends");
    assert_eq!(count(&e, Piece::TrackWheel), 2, "idler and sprocket");
    for (piece, part) in [
        (Piece::Carbody, Part::Chassis),
        (Piece::Chord, Part::Boom),
        (Piece::Pendant, Part::Boom),
        (Piece::AFrame, Part::Superstructure),
        (Piece::Slab, Part::Counterweight),
    ] {
        assert!(has(&e, piece, part), "crawler lattice elevation lacks {piece:?}");
    }
    let p = build(&LiftParams::default_for(CraneType::CrawlerLattice, View::Plan));
    assert_eq!(count(&p, Piece::Track), 2, "two tracks in plan");
    let ys: Vec<f64> = p
        .iter()
        .filter(|q| q.piece() == Piece::Track)
        .map(|q| {
            let pts = q.points();
            pts.iter().map(|v| v.y).sum::<f64>() / pts.len() as f64
        })
        .collect();
    assert!((ys.iter().copied().fold(f64::MIN, f64::max) - ys.iter().copied().fold(f64::MAX, f64::min) - CR.gauge).abs() < MM);
    // counterweight at the rear: behind the slew centre when facing front
    let cw = of_part(&e, Part::Counterweight);
    assert!(cw.iter().flat_map(Prim::points).all(|v| v.x < 0.0));
}

#[test]
fn must_show_crawler_telescopic() {
    for v in [View::Elevation, View::Plan] {
        let e = build(&LiftParams::default_for(CraneType::CrawlerTelescopic, v));
        assert!(count(&e, Piece::Track) > 0, "{v:?}");
        assert!(count(&e, Piece::BoomSection) > 0, "{v:?}");
        assert_eq!(count(&e, Piece::Pendant) + count(&e, Piece::AFrame), 0, "{v:?}");
        assert!(of_part(&e, Part::Outrigger).is_empty(), "{v:?}");
    }
}

#[test]
fn nothing_is_drawn_below_ground_in_elevation() {
    for t in CraneType::ALL {
        for slew in [0.0, 180.0] {
            for ang in [0.0, 30.0, 85.0, crate::limits::limits(t).boom_angle.max] {
                for pos in [OutriggerPosition::Full, OutriggerPosition::Retracted, OutriggerPosition::None] {
                    let p = crane(t, View::Elevation, |c| {
                        c.slew_deg = slew;
                        c.boom.angle_deg = ang;
                        c.outriggers.position = pos;
                        c.outriggers.mats = true;
                        c.hook_drop_m = 1e6;
                    });
                    for q in build(&p) {
                        assert!(q.min_y() >= -MM, "{t:?} {slew} {ang} {pos:?}: {:?} below ground ({})", q.piece(), q.min_y());
                    }
                }
            }
        }
    }
}

#[test]
fn wheels_touch_the_ground_only_off_outriggers() {
    use OutriggerPosition as O;
    for (t, pos, on_ground) in [CraneType::AllTerrain, CraneType::TruckMounted, CraneType::RoughTerrain]
        .into_iter()
        .flat_map(|t| [(t, O::Full, false), (t, O::Half, false), (t, O::Retracted, true), (t, O::None, true)])
    {
        let e = build(&crane(t, View::Elevation, |c| c.outriggers.position = pos));
        let low = e.iter().filter(|q| q.piece() == Piece::Wheel).map(Prim::min_y).fold(f64::MAX, f64::min);
        assert_eq!(low.abs() < MM, on_ground, "{t:?} {pos:?}: wheel bottom at {low}");
        if !on_ground {
            let pads = e.iter().filter(|q| q.piece() == Piece::OutriggerPad).map(Prim::min_y).fold(f64::MAX, f64::min);
            assert!(pads.abs() < MM, "{pos:?}: pads stand on the ground");
        }
    }
}

#[test]
fn tail_swing_reaches_the_back_of_the_counterweight() {
    // The tail swing is a clearance: it must be the farthest point of the slewing upper works
    // (house corners included), never less, whatever the slab count or slew.
    for t in CraneType::ALL {
        let def = crate::limits(t).slabs.def;
        for slabs in [0, 1, def] {
            for slew in [0.0, 135.0] {
                let p = crane(t, View::Plan, |c| {
                    c.counterweight.slabs = slabs;
                    c.slew_deg = slew;
                });
                let a = anchors(&p);
                let far = build(&p)
                    .iter()
                    .filter(|q| matches!(q.part(), Part::Superstructure | Part::Counterweight))
                    .flat_map(outline)
                    .map(Vec2::len)
                    .fold(0.0, f64::max);
                assert!((far - a.tail_swing_m).abs() < MM, "{t:?} {slabs} slabs slew {slew}: farthest {far} vs tail {}", a.tail_swing_m);
            }
        }
        let none = anchors(&crane(t, View::Plan, |c| c.counterweight.slabs = 0));
        let full = anchors(&LiftParams::default_for(t, View::Plan));
        assert!(none.tail_swing_m <= full.tail_swing_m, "{t:?}: removing slabs never lengthens the tail");
    }
}

#[test]
fn build_is_total_and_deterministic_for_every_kind() {
    let wild = |t: CraneType, v: View| {
        crane(t, v, |c| {
            c.chassis.length_m = f64::NAN;
            c.chassis.width_m = 1e9;
            c.chassis.axles = 40;
            c.boom.length_m = f64::INFINITY;
            c.boom.angle_deg = -50.0;
            c.boom.sections = 99;
            c.slew_deg = -1e20;
            c.counterweight.slabs = 99;
            c.jib = Some(JibParams { kind: JibKind::Luffing, length_m: 1e9, offset_deg: 1e9 });
            c.hook_drop_m = f64::NAN;
        })
    };
    let mut all: Vec<LiftParams> = Vec::new();
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            all.push(LiftParams::default_for(t, v));
            all.push(wild(t, v));
        }
    }
    for v in [View::Elevation, View::Plan] {
        for shape in [LoadShape::Box, LoadShape::VesselHorizontal, LoadShape::VesselVertical, LoadShape::Beam, LoadShape::Module] {
            all.push(LiftParams {
                version: LIFT_VERSION,
                view: v,
                kind: LiftKind::Load(LoadParams { shape, width_m: f64::NAN, ..LoadParams::default() }),
            });
        }
        for kind in [RiggingKind::Sling2Leg, RiggingKind::Sling4Leg, RiggingKind::Shackle, RiggingKind::SpreaderBeam, RiggingKind::LiftingBeam] {
            all.push(LiftParams {
                version: LIFT_VERSION,
                view: v,
                kind: LiftKind::Rigging(RiggingParams { kind, length_m: 0.1, spread_m: 50.0, ..RiggingParams::default() }),
            });
        }
        for kind in [SiteKind::Building, SiteKind::PipeRack, SiteKind::Tank, SiteKind::Fence, SiteKind::Road, SiteKind::GroundLine] {
            all.push(LiftParams { version: LIFT_VERSION, view: v, kind: LiftKind::Site(SiteParams { kind, ..SiteParams::default() }) });
        }
    }
    for p in &all {
        let prims = build(p);
        assert!(!prims.is_empty(), "{p:?} draws nothing");
        assert_eq!(prims, build(p), "{p:?} not deterministic");
        for q in &prims {
            assert!(outline(q).iter().all(|v| v.x.is_finite() && v.y.is_finite()), "{p:?}: non-finite {q:?}");
        }
        let a = anchors(p);
        assert!(a.radius_m.is_finite() && a.tail_swing_m.is_finite());
    }
}

/// A jib of the type's first kind, when the type takes one.
fn with_jib(c: &mut CraneParams) {
    let l = crate::limits(c.crane_type);
    if let Some(&kind) = l.jib_kinds.first() {
        c.jib = Some(JibParams { kind, length_m: l.jib_length.def, offset_deg: l.jib_offset.def });
    }
}

#[test]
fn hook_can_reach_the_ground() {
    for t in CraneType::ALL {
        for slew in [0.0, 180.0] {
            for jib in [false, true] {
                let p = crane(t, View::Elevation, |c| {
                    c.slew_deg = slew;
                    if jib {
                        with_jib(c);
                    }
                    c.hook_drop_m = f64::MAX;
                });
                let hook = anchors(&p).hook;
                assert!(hook.y.abs() < 1e-9, "{t:?} slew {slew} jib {jib}: the lowest hook is {} above the ground", hook.y);
            }
        }
    }
}

#[test]
fn hang_point_is_the_jib_tip_until_a_type_says_otherwise() {
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            for jib in [false, true] {
                let p = crane(t, v, |c| {
                    if jib {
                        with_jib(c);
                    }
                });
                let a = anchors(&p);
                let trolley = crate::limits(t).trolley;
                if trolley.min < trolley.max {
                    // A trolley type says otherwise: the hang point is on the jib, between the
                    // mast and the tip, and below the jib's centreline.
                    let along = (a.hang - a.boom_pivot).len();
                    assert!(along > 0.0 && along < (a.boom_tip - a.boom_pivot).len(), "{t:?} {v:?}: the trolley is on the jib");
                    assert!(v == View::Plan || a.hang.y < a.boom_pivot.y, "{t:?}: the trolley runs under the jib");
                } else {
                    assert!(near(a.hang, a.jib_tip, 1e-12), "{t:?} {v:?} jib {jib}: hang {:?} jib tip {:?}", a.hang, a.jib_tip);
                }
            }
        }
    }
}

#[test]
fn radius_is_the_horizontal_distance_to_the_hook() {
    let poses: [&dyn Fn(&mut CraneParams); 3] = [
        &|_| {},
        &|c| {
            c.boom.angle_deg = 30.0;
            c.slew_deg = 180.0;
        },
        &|c| {
            with_jib(c);
            c.slew_deg = 135.0;
        },
    ];
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            for (i, pose) in poses.iter().enumerate() {
                let p = crane(t, v, |c| pose(c));
                let a = anchors(&p);
                let horizontal = match v {
                    View::Elevation => (a.hook.x - a.slew_centre.x).abs(),
                    View::Plan => a.hook.dist(a.slew_centre),
                };
                assert!((a.radius_m - horizontal).abs() < 1e-9, "{t:?} {v:?} pose {i}: radius {} vs {horizontal}", a.radius_m);
            }
        }
    }
}

/// `p` with one numeric field of its crane set to `x`, by index; `None` past the last field.
fn set_field(c: &mut CraneParams, i: usize, x: f64) -> bool {
    let slot: &mut f64 = match i {
        0 => &mut c.chassis.length_m,
        1 => &mut c.chassis.width_m,
        2 => &mut c.chassis.track_gauge_m,
        3 => &mut c.chassis.track_shoe_m,
        4 => &mut c.chassis.mast_height_m,
        5 => &mut c.chassis.articulation_deg,
        6 => &mut c.outriggers.pad_m,
        7 => &mut c.slew_deg,
        8 => &mut c.boom.length_m,
        9 => &mut c.boom.angle_deg,
        10 => &mut c.boom.trolley_m,
        11 => &mut c.counterweight.counter_jib_m,
        12 => &mut c.hook_drop_m,
        _ => return false,
    };
    *slot = x;
    true
}

#[test]
fn every_type_draws_something_finite_for_hostile_params() {
    let hostile = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e9, -1e9, 0.0];
    let check = |p: &LiftParams, why: &str| {
        let prims = build(p);
        assert!(!prims.is_empty(), "{why}: nothing drawn");
        for q in &prims {
            let pts = outline(q);
            assert!(pts.iter().all(|v| v.x.is_finite() && v.y.is_finite()), "{why}: non-finite {q:?}");
            if p.view == View::Elevation {
                assert!(pts.iter().all(|v| v.y >= -1e-9), "{why}: {q:?} below the ground");
            }
        }
        let a = anchors(p);
        assert!(a.radius_m.is_finite() && a.tail_swing_m.is_finite() && a.hang.is_finite(), "{why}: anchors");
    };
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            let mut i = 0;
            loop {
                let mut done = false;
                for x in hostile {
                    let p = crane(t, v, |c| done = !set_field(c, i, x));
                    if done {
                        break;
                    }
                    check(&p, &format!("{t:?} {v:?} field {i} = {x}"));
                }
                if done {
                    break;
                }
                i += 1;
            }
            for axles in [0, 1, u32::MAX] {
                check(&crane(t, v, |c| c.chassis.axles = axles), &format!("{t:?} {v:?} axles {axles}"));
            }
            for n in [0, u32::MAX] {
                check(&crane(t, v, |c| c.boom.sections = n), &format!("{t:?} {v:?} sections {n}"));
                check(&crane(t, v, |c| c.counterweight.slabs = n), &format!("{t:?} {v:?} slabs {n}"));
            }
            for position in [OutriggerPosition::None, OutriggerPosition::Retracted, OutriggerPosition::Half, OutriggerPosition::Full] {
                for mats in [false, true] {
                    check(
                        &crane(t, v, |c| {
                            c.outriggers.position = position;
                            c.outriggers.mats = mats;
                        }),
                        &format!("{t:?} {v:?} outriggers {position:?} mats {mats}"),
                    );
                }
            }
            for carbody in [false, true] {
                check(&crane(t, v, |c| c.counterweight.carbody = carbody), &format!("{t:?} {v:?} carbody {carbody}"));
            }
            for kind in [SuperliftKind::Tray, SuperliftKind::Wagon] {
                check(
                    &crane(t, v, |c| c.superlift = Some(SuperliftParams { kind, mast_m: f64::NAN, radius_m: 1e9 })),
                    &format!("{t:?} {v:?} superlift {kind:?}"),
                );
            }
            // Jibs: finite and drawn. (Whether a long jib low down stays above the ground is
            // Task 4.7's `jib_tip_never_below_ground`; here only the jib's own hostile numbers.)
            for kind in [JibKind::FixedFly, JibKind::Luffing, JibKind::SwingAway] {
                for (len, off) in [(f64::NAN, f64::NAN), (1e9, 1e9), (-1e9, -1e9), (0.0, 0.0)] {
                    let p = crane(t, v, |c| c.jib = Some(JibParams { kind, length_m: len, offset_deg: off }));
                    let prims = build(&p);
                    assert!(!prims.is_empty(), "{t:?} {v:?} jib {kind:?}");
                    assert!(prims.iter().flat_map(outline).all(|q| q.x.is_finite() && q.y.is_finite()), "{t:?} {v:?} jib {kind:?}");
                }
            }
        }
    }
}

#[test]
fn every_type_and_part_family_names_where_its_proportions_come_from() {
    use super::defaults::{PROVENANCE, Source};
    let nonempty = |s: &str| !s.trim().is_empty();
    for (key, source) in PROVENANCE {
        assert!(nonempty(key), "an entry without a name");
        match source {
            Source::Erp(at) | Source::Provisional(at) => assert!(nonempty(at), "{key}: empty source"),
            Source::Brochure { document, page } => assert!(nonempty(document) && nonempty(page), "{key}: a brochure needs a document and a page"),
        }
    }
    // Every type, and every part family a crane can carry, has an entry.
    for t in CraneType::ALL {
        let s = crate::proportion_source(t);
        assert!(nonempty(&s), "{t:?} has no proportion source");
    }
    for family in ["jib", "superlift", "outriggers"] {
        assert!(PROVENANCE.iter().any(|(k, _)| k.starts_with(&format!("{family}."))), "no entry for {family}");
    }
    let keys: Vec<&str> = PROVENANCE.iter().map(|(k, _)| *k).collect();
    let mut unique = keys.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), keys.len(), "an entry is listed twice");
}

// ---------- Task 4.9: outriggers, legs and tracks ----------

/// The types whose outriggers or legs are drawn by `outriggers.rs`.
fn with_outriggers() -> Vec<CraneType> {
    CraneType::ALL
        .into_iter()
        .filter(|t| {
            let c = CraneParams::default_for(*t);
            super::outrigger_style(&c).is_some()
        })
        .collect()
}

/// Pad centres of a build, in the order drawn.
fn pad_centres(prims: &[Prim]) -> Vec<Vec2> {
    prims
        .iter()
        .filter(|p| p.piece() == Piece::OutriggerPad)
        .map(|p| {
            let pts = p.points();
            pts.iter().fold(Vec2::ZERO, |a, q| a + *q) * (1.0 / pts.len().max(1) as f64)
        })
        .collect()
}

#[test]
fn half_is_between_retracted_and_full() {
    use OutriggerPosition as O;
    let types = with_outriggers();
    assert!(!types.is_empty());
    for t in types {
        let at = |pos: O| {
            let p = crane(t, View::Plan, |c| c.outriggers.position = pos).clamped();
            let LiftKind::Crane(c) = p.kind.clone() else { return (0.0_f64, 0.0_f64) };
            let style = super::outrigger_style(&c);
            let span = style.map_or(f64::NAN, |s| super::outriggers::span(&c, &s));
            let pads = pad_centres(&build(&p));
            // Box styles measure pad to pad across the machine; legs, a pad's distance from the
            // slew centre.
            let drawn = if matches!(style, Some(super::outriggers::Style::SpiderLegs { .. })) {
                pads.iter().map(|q| q.len()).fold(0.0, f64::max)
            } else {
                pads.iter().map(|q| q.y.abs()).fold(0.0, f64::max) * 2.0
            };
            (span, drawn)
        };
        let (full, half, retracted) = (at(O::Full), at(O::Half), at(O::Retracted));
        assert!(retracted.0 < half.0 && half.0 < full.0, "{t:?}: {retracted:?} {half:?} {full:?}");
        assert!(((retracted.0 + full.0) / 2.0 - half.0).abs() < MM, "{t:?}: half is not the midpoint");
        for (span, drawn) in [full, half, retracted] {
            assert!((span - drawn).abs() < MM, "{t:?}: span {span} vs drawn pads {drawn}");
        }
    }
}

#[test]
fn retracted_pads_clear_the_ground() {
    use OutriggerPosition as O;
    for t in with_outriggers() {
        for mats in [false, true] {
            for pos in [O::Retracted, O::Half, O::Full] {
                let p = crane(t, View::Elevation, |c| {
                    c.outriggers.position = pos;
                    c.outriggers.mats = mats;
                });
                let lows: Vec<f64> = build(&p).iter().filter(|q| q.piece() == Piece::OutriggerPad).map(Prim::min_y).collect();
                assert!(!lows.is_empty(), "{t:?} {pos:?}: no pads");
                for y in lows {
                    match pos {
                        O::Retracted => assert!(y > 0.0, "{t:?}: a retracted pad touches the ground"),
                        _ => {
                            let ground = if mats { defaults::MAT_T } else { 0.0 };
                            assert!((y - ground).abs() < 1e-9, "{t:?} {pos:?} mats {mats}: pad at {y}, ground at {ground}");
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn mats_only_under_deployed_pads() {
    use OutriggerPosition as O;
    for t in with_outriggers() {
        for v in [View::Elevation, View::Plan] {
            for pos in [O::Retracted, O::Half, O::Full] {
                for mats in [false, true] {
                    let p = crane(t, v, |c| {
                        c.outriggers.position = pos;
                        c.outriggers.mats = mats;
                    });
                    let prims = build(&p);
                    let grounded = if pos == O::Retracted { 0 } else { count(&prims, Piece::OutriggerPad) };
                    let want = if mats { grounded } else { 0 };
                    assert_eq!(count(&prims, Piece::Mat), want, "{t:?} {v:?} {pos:?} mats {mats}");
                }
            }
        }
    }
}

/// The corners of a rectangle polyline: (min, max).
fn extent(p: &Prim) -> (Vec2, Vec2) {
    let pts = outline(p);
    let lo = pts.iter().fold(Vec2::new(f64::MAX, f64::MAX), |a, q| Vec2::new(a.x.min(q.x), a.y.min(q.y)));
    let hi = pts.iter().fold(Vec2::new(f64::MIN, f64::MIN), |a, q| Vec2::new(a.x.max(q.x), a.y.max(q.y)));
    (lo, hi)
}

#[test]
fn crawler_mats_lie_under_the_tracks() {
    for t in [CraneType::CrawlerLattice, CraneType::CrawlerTelescopic] {
        let plan = build(&crane(t, View::Plan, |c| c.outriggers.mats = true));
        let mats: Vec<(Vec2, Vec2)> = plan.iter().filter(|q| q.piece() == Piece::Mat).map(extent).collect();
        let tracks: Vec<(Vec2, Vec2)> = plan.iter().filter(|q| q.piece() == Piece::Track).map(extent).collect();
        assert_eq!(mats.len(), 2, "{t:?}: one mat under each track");
        for (tlo, thi) in &tracks {
            assert!(
                mats.iter().any(|(lo, hi)| lo.x < tlo.x && lo.y < tlo.y && hi.x > thi.x && hi.y > thi.y),
                "{t:?}: no mat holds the track {tlo:?}..{thi:?}"
            );
        }
        let elev = build(&crane(t, View::Elevation, |c| c.outriggers.mats = true));
        let mat: Vec<(Vec2, Vec2)> = elev.iter().filter(|q| q.piece() == Piece::Mat).map(extent).collect();
        assert_eq!(mat.len(), 1, "{t:?}: the near track's mat");
        let (lo, hi) = mat[0];
        assert!(lo.y.abs() < 1e-9 && (hi.y - defaults::MAT_T).abs() < 1e-9, "{t:?}: mat from {} to {}", lo.y, hi.y);
        let track_low = elev.iter().filter(|q| q.piece() == Piece::Track).map(Prim::min_y).fold(f64::MAX, f64::min);
        assert!((track_low - defaults::MAT_T).abs() < 1e-9, "{t:?}: the track rests on the mat, not at {track_low}");
        let track_x = elev.iter().filter(|q| q.piece() == Piece::Track).flat_map(outline).map(|q| q.x);
        let (tx0, tx1) = track_x.fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)));
        assert!(lo.x < tx0 && hi.x > tx1, "{t:?}: the mat is longer than the track");
        // Without mats nothing moves.
        let bare = build(&crane(t, View::Elevation, |c| c.outriggers.mats = false));
        assert_eq!(count(&bare, Piece::Mat), 0);
        assert!(bare.iter().filter(|q| q.piece() == Piece::Track).map(Prim::min_y).fold(f64::MAX, f64::min).abs() < 1e-9);
    }
}

#[test]
fn style_box_with_front_jack_adds_one_centre_jack() {
    use super::outriggers::{self, Style};
    use OutriggerPosition as O;
    let mut c = CraneParams::default_for(CraneType::AllTerrain);
    let boxed = Style::Box { stations: [3.0, -3.0], full_span: 7.0 };
    let jacked = Style::BoxWithFrontJack { stations: [3.0, -3.0], roots: [3.0, -3.0], full_span: 7.0, front_jack_x: 5.0, front_jack_top: 0.8 };
    for pos in [O::Retracted, O::Half, O::Full] {
        c.outriggers.position = pos;
        c.outriggers.mats = true;
        for (elevation, name) in [(true, "elevation"), (false, "plan")] {
            let draw = |st: &Style| {
                let mut s = Sink::new(Part::Outrigger);
                if elevation {
                    outriggers::elevation(&c, st, 1.7, &mut s);
                } else {
                    outriggers::plan(&c, st, 1.25, &mut s);
                }
                s.prims
            };
            let (a, b) = (draw(&boxed), draw(&jacked));
            assert_eq!(count(&a, Piece::FrontJack), 0, "{pos:?} {name}");
            assert_eq!(count(&b, Piece::FrontJack), 1, "{pos:?} {name}: one front jack");
            assert_eq!(count(&b, Piece::OutriggerPad), count(&a, Piece::OutriggerPad) + 1, "{pos:?} {name}: the jack has its pad");
            let jack = b.iter().find(|q| q.piece() == Piece::FrontJack).map(extent);
            let (lo, hi) = jack.unwrap_or_default();
            assert!(lo.x < 5.0 && hi.x > 5.0, "{pos:?} {name}: the jack is at its station");
            if !elevation {
                assert!(lo.y < 0.0 && hi.y > 0.0, "{pos:?}: the jack is on the centreline");
            }
        }
        assert!((outriggers::span(&c, &boxed) - outriggers::span(&c, &jacked)).abs() < 1e-12, "the front jack does not widen the base");
    }
}

#[test]
fn spider_legs_reach_grows_with_position() {
    use super::outriggers::{self, Style};
    use OutriggerPosition as O;
    let corners = [Vec2::new(1.0, 0.5), Vec2::new(1.0, -0.5), Vec2::new(-1.0, 0.5), Vec2::new(-1.0, -0.5)];
    let legs = Style::SpiderLegs { corners, splay_deg: 35.0, reach_full: 4.0 };
    let mut c = CraneParams::default_for(CraneType::MiniSpider);
    let mut reaches = Vec::new();
    for pos in [O::Retracted, O::Half, O::Full] {
        c.outriggers.position = pos;
        c.outriggers.mats = true;
        reaches.push(outriggers::span(&c, &legs));
        // Plan: four legs, four pads, each pad that far from the slew centre.
        let mut s = Sink::new(Part::Outrigger);
        outriggers::plan(&c, &legs, 0.5, &mut s);
        assert_eq!(count(&s.prims, Piece::Leg), 4, "{pos:?}");
        let pads = pad_centres(&s.prims);
        assert_eq!(pads.len(), 4, "{pos:?}");
        for q in &pads {
            assert!((q.len() - outriggers::span(&c, &legs)).abs() < MM, "{pos:?}: pad at {} from the centre", q.len());
        }
        assert_eq!(count(&s.prims, Piece::Mat), if pos == O::Retracted { 0 } else { 4 }, "{pos:?}: mats only under deployed pads");
        // Elevation: the two near legs, down from their hinges to their pads.
        let mut e = Sink::new(Part::Outrigger);
        outriggers::elevation(&c, &legs, 0.8, &mut e);
        assert_eq!(count(&e.prims, Piece::Leg), 2, "{pos:?}");
        let low = e.prims.iter().filter(|q| q.piece() == Piece::OutriggerPad).map(Prim::min_y).fold(f64::MAX, f64::min);
        if pos == O::Retracted {
            assert!(low > 0.0, "a retracted leg's pad is off the ground");
        } else {
            assert!((low - defaults::MAT_T).abs() < 1e-9, "{pos:?}: the pad stands on its mat");
        }
    }
    assert!(reaches[0] < reaches[1] && reaches[1] < reaches[2], "{reaches:?}");
    assert!((reaches[2] - 4.0).abs() < 1e-9 && ((reaches[0] + reaches[2]) / 2.0 - reaches[1]).abs() < 1e-9, "{reaches:?}");
}

// ---------- Task 4.2: truck-mounted ----------

/// The x range a set of primitives covers.
fn x_range(prims: &[Prim]) -> (f64, f64) {
    prims.iter().flat_map(outline).map(|q| q.x).fold((f64::MAX, f64::MIN), |(a, b), x| (a.min(x), b.max(x)))
}

fn pieces(prims: &[Prim], piece: Piece) -> Vec<Prim> {
    prims.iter().filter(|q| q.piece() == piece).cloned().collect()
}

#[test]
fn must_show_truck_mounted() {
    let t = CraneType::TruckMounted;
    let p = LiftParams::default_for(t, View::Elevation);
    let e = build(&p);
    let LiftKind::Crane(c) = &p.clone().clamped().kind else { panic!("not a crane") };
    // A commercial truck with its own cab, at the front.
    let (rear, front) = x_range(&pieces(&e, Piece::CarrierBody));
    let len = front - rear;
    let cab = pieces(&e, Piece::DriverCab);
    assert!(!cab.is_empty() && cab.iter().all(|q| q.part() == Part::Chassis), "a driver cab on the chassis");
    let (cab0, cab1) = x_range(&cab);
    assert!(cab0 >= front - 0.25 * len - MM && cab1 <= front + MM, "the cab is in the front quarter: {cab0}..{cab1} of {rear}..{front}");
    // The crane on the rear deck.
    assert!(pieces(&e, Piece::CraneCab).iter().any(|q| q.part() == Part::Superstructure), "a crane cab on the superstructure");
    assert!(count(&e, Piece::BoomSection) > 0, "a telescopic boom");
    assert!((rear + front) / 2.0 > 0.0, "the slew centre is behind the chassis middle (the crane on the rear deck)");
    assert_eq!(count(&e, Piece::Wheel), c.chassis.axles as usize, "one wheel per axle");
    // At boom angle 0, slew 0, the boom lies over the cab.
    let flat = build(&crane(t, View::Elevation, |c| c.boom.angle_deg = 0.0));
    let boom = of_part(&flat, Part::Boom);
    let (b0, b1) = x_range(&boom);
    assert!(b0 <= cab0 && b1 >= cab1, "the boom covers the cab: boom {b0}..{b1}, cab {cab0}..{cab1}");
    let roof = pieces(&flat, Piece::DriverCab).iter().flat_map(outline).map(|q| q.y).fold(f64::MIN, f64::max);
    let low = boom.iter().map(Prim::min_y).fold(f64::MAX, f64::min);
    assert!(low > roof, "the boom lies above the cab roof: boom bottom {low}, roof {roof}");
    // Plan at Full: four outrigger pads and the front jack's.
    let plan = build(&crane(t, View::Plan, |c| c.outriggers.position = OutriggerPosition::Full));
    assert_eq!(count(&plan, Piece::OutriggerPad), 5, "four pads and the front jack pad");
    assert_eq!(count(&plan, Piece::FrontJack), 1);
}

#[test]
fn truck_axles_draw_that_many_wheels() {
    for n in 2..=5 {
        for v in [View::Elevation, View::Plan] {
            let p = crane(CraneType::TruckMounted, v, |c| c.chassis.axles = n);
            let wheels = count(&build(&p), Piece::Wheel);
            let want = if v == View::Elevation { n as usize } else { 2 * n as usize };
            assert_eq!(wheels, want, "{n} axles, {v:?}");
        }
    }
}

#[test]
fn truck_crane_sits_behind_the_cab() {
    let l = crate::limits(CraneType::TruckMounted).chassis_length;
    let mut len = l.min;
    while len <= l.max + 1e-9 {
        for axles in 2..=5 {
            let e = build(&crane(CraneType::TruckMounted, View::Elevation, |c| {
                c.chassis.length_m = len;
                c.chassis.axles = axles;
            }));
            assert!(count(&e, Piece::House) > 0 && count(&e, Piece::DriverCab) > 0 && count(&e, Piece::CraneCab) > 0, "length {len}");
            let (h0, h1) = x_range(&pieces(&e, Piece::House));
            let (c0, _) = x_range(&pieces(&e, Piece::DriverCab));
            assert!(h1 < c0, "length {len}, {axles} axles: the house {h0}..{h1} overlaps the cab from {c0}");
            let (_, cc1) = x_range(&pieces(&e, Piece::CraneCab));
            assert!(cc1 < c0, "length {len}: the crane cab reaches the driver cab");
        }
        len += 0.5;
    }
}

// ---------- Task 4.1: rough-terrain ----------

/// The radius of the first wheel drawn in elevation.
fn wheel_r(prims: &[Prim]) -> f64 {
    prims
        .iter()
        .find_map(|q| match q {
            Prim::Circle { r, piece: Piece::Wheel, .. } => Some(*r),
            _ => None,
        })
        .unwrap_or(0.0)
}

#[test]
fn must_show_rough_terrain() {
    let t = CraneType::RoughTerrain;
    let p = LiftParams::default_for(t, View::Elevation);
    let e = build(&p);
    let LiftKind::Crane(c) = &p.clone().clamped().kind else { panic!("not a crane") };
    // A short two-axle chassis on large tyres.
    assert_eq!(count(&e, Piece::Wheel), 2, "two axles");
    let at = build(&LiftParams::default_for(CraneType::AllTerrain, View::Elevation));
    let at_len = crate::limits(CraneType::AllTerrain).chassis_length.def;
    assert!(wheel_r(&e) / c.chassis.length_m > wheel_r(&at) / at_len, "large tyres for the chassis");
    // No driver cab; one cab, on the superstructure.
    assert_eq!(count(&e, Piece::DriverCab), 0, "no driver cab");
    let cabs = pieces(&e, Piece::CraneCab);
    assert_eq!(cabs.len(), 1, "one cab");
    assert!(cabs.iter().all(|q| q.part() == Part::Superstructure), "the cab turns with the crane");
    assert!(count(&e, Piece::BoomSection) > 0, "a telescopic boom");
    // At boom angle 0, slew 0, the boom rests over the front: its tip beyond the chassis front and
    // the boom passing above the front tyre.
    let flat = build(&crane(t, View::Elevation, |c| c.boom.angle_deg = 0.0));
    let a = anchors(&crane(t, View::Elevation, |c| c.boom.angle_deg = 0.0));
    let (_, front) = x_range(&pieces(&flat, Piece::CarrierBody));
    assert!(a.boom_tip.x > front, "the boom tip {} is beyond the chassis front {front}", a.boom_tip.x);
    let front_tyre = flat
        .iter()
        .filter_map(|q| match q {
            Prim::Circle { c, r, piece: Piece::Wheel, .. } => Some((c.x, c.y + r)),
            _ => None,
        })
        .fold((f64::MIN, 0.0), |a, b| if b.0 > a.0 { b } else { a });
    let boom = of_part(&flat, Part::Boom);
    let (b0, b1) = x_range(&boom);
    assert!(b0 < front_tyre.0 && b1 > front_tyre.0, "the boom passes over the front tyre");
    let low = boom.iter().map(Prim::min_y).fold(f64::MAX, f64::min);
    assert!(low > front_tyre.1, "the boom passes above the front tyre: bottom {low}, tyre top {}", front_tyre.1);
    // Plan at Full: four pads.
    let plan = build(&crane(t, View::Plan, |c| c.outriggers.position = OutriggerPosition::Full));
    assert_eq!(count(&plan, Piece::OutriggerPad), 4);
    // The slew centre between the axles.
    let xs: Vec<f64> = e.iter().filter_map(|q| if let Prim::Circle { c, piece: Piece::Wheel, .. } = q { Some(c.x) } else { None }).collect();
    assert!(xs.iter().any(|x| *x < 0.0) && xs.iter().any(|x| *x > 0.0), "the slew centre lies between the axles: {xs:?}");
}

#[test]
fn rough_terrain_wheels_are_larger_than_all_terrain_wheels() {
    let rt = wheel_r(&build(&LiftParams::default_for(CraneType::RoughTerrain, View::Elevation)));
    let at = wheel_r(&build(&LiftParams::default_for(CraneType::AllTerrain, View::Elevation)));
    assert!(rt > at, "rough-terrain tyre {rt} vs all-terrain {at}");
}

// ---------- Task 4.5: mini crawler (spider) ----------

/// The body rectangle of a spider in plan: the extent of its `Carbody`.
fn spider_body(plan: &[Prim]) -> (Vec2, Vec2) {
    plan.iter().filter(|q| q.piece() == Piece::Carbody).map(extent).next().unwrap_or_default()
}

#[test]
fn must_show_mini_spider() {
    let t = CraneType::MiniSpider;
    let plan = build(&crane(t, View::Plan, |c| c.outriggers.position = OutriggerPosition::Full));
    let (lo, hi) = spider_body(&plan);
    assert!(hi.x > lo.x && hi.y > lo.y, "a body in plan");
    assert_eq!(count(&plan, Piece::Leg), 4, "four legs");
    let pads = pad_centres(&plan);
    assert_eq!(pads.len(), 4, "four pads");
    for q in &pads {
        assert!(q.x.abs() > hi.x.max(-lo.x) && q.y.abs() > hi.y.max(-lo.y), "long legs: the pad {q:?} is outside the body {lo:?}..{hi:?}");
    }
    let width = hi.y - lo.y;
    let foot = pads.iter().map(|q| q.y).fold(f64::MIN, f64::max) - pads.iter().map(|q| q.y).fold(f64::MAX, f64::min);
    assert!(foot >= 2.0 * width, "the pad footprint {foot} is at least twice the body width {width}");
    let tracks: Vec<(Vec2, Vec2)> = plan.iter().filter(|q| q.piece() == Piece::Track).map(extent).collect();
    assert_eq!(tracks.len(), 2, "two tracks");
    for (tlo, thi) in tracks {
        assert!(tlo.y >= lo.y - 1e-9 && thi.y <= hi.y + 1e-9, "the track {tlo:?}..{thi:?} is inside the body width");
    }
    let e = build(&LiftParams::default_for(t, View::Elevation));
    assert!(count(&e, Piece::BoomSection) > 0, "a telescopic boom");
    assert!(count(&e, Piece::Track) > 0, "tracks in elevation");
    assert_eq!(count(&e, Piece::CraneCab) + count(&e, Piece::DriverCab), 0, "no cab: remote operation");
}

#[test]
fn spider_legs_fold_in_when_retracted() {
    let t = CraneType::MiniSpider;
    let plan = build(&crane(t, View::Plan, |c| c.outriggers.position = OutriggerPosition::Retracted));
    let (lo, hi) = spider_body(&plan);
    let pads = pad_centres(&plan);
    assert_eq!(pads.len(), 4);
    for q in pads {
        assert!(q.x >= lo.x - 0.2 && q.x <= hi.x + 0.2 && q.y >= lo.y - 0.2 && q.y <= hi.y + 0.2, "a folded pad {q:?} is beside the body");
    }
    let e = build(&crane(t, View::Elevation, |c| c.outriggers.position = OutriggerPosition::Retracted));
    let low = e.iter().filter(|q| q.piece() == Piece::OutriggerPad).map(Prim::min_y).fold(f64::MAX, f64::min);
    assert!(low > 0.0, "folded pads are off the ground: {low}");
}

#[test]
fn spider_boom_is_short_against_its_legs() {
    // The default boom against the farthest pad at Full, both from the slew centre. (The plan's
    // "< 5 x body length" does not tell the two apart: the all-terrain's 40 m boom is 3.3 x its
    // 12 m carrier.)
    let ratio = |t: CraneType| {
        let p = crane(t, View::Plan, |c| c.outriggers.position = OutriggerPosition::Full);
        let LiftKind::Crane(c) = &p.kind else { return f64::NAN };
        let reach = pad_centres(&build(&p)).iter().map(|q| q.len()).fold(0.0, f64::max);
        c.boom.length_m / reach
    };
    let (spider, at) = (ratio(CraneType::MiniSpider), ratio(CraneType::AllTerrain));
    assert!(spider < 3.0, "the spider's boom is short against its legs: {spider}");
    assert!(at > 3.0, "the relation tells a spider from an all-terrain: {at}");
}

#[test]
fn telescopic_sections_overlap_even_beyond_their_reach() {
    // A 2.4 m base cannot reach 20 m in three sections; the boom is still drawn whole.
    for (length, n) in [(20.0, 3), (8.0, 3), (8.0, 5), (40.0, 5)] {
        let s = super::boom_telescopic::sections(length, n, 2.4);
        for w in s.windows(2) {
            let (a, b) = (w[0], w[1]);
            assert!(b.0 < a.1, "{length} m in {n}: section {b:?} starts after {a:?} ends");
        }
        assert!((s.last().map_or(0.0, |q| q.1) - length).abs() < 1e-9);
    }
}

// ---------- Task 4.6: pick-and-carry ----------

#[test]
fn must_show_pick_and_carry() {
    let t = CraneType::PickAndCarry;
    let e = build(&LiftParams::default_for(t, View::Elevation));
    for piece in [Piece::FrontBody, Piece::RearBody, Piece::Articulation, Piece::BoomSection] {
        assert!(count(&e, piece) > 0, "{piece:?}");
    }
    // The driver cab sits on the front body.
    let (f0, f1) = x_range(&pieces(&e, Piece::FrontBody));
    let (c0, c1) = x_range(&pieces(&e, Piece::DriverCab));
    assert!(c0 >= f0 - MM && c1 <= f1 + MM, "the cab {c0}..{c1} is on the front body {f0}..{f1}");
    // No outriggers, whatever is asked for.
    for pos in [OutriggerPosition::Full, OutriggerPosition::Half, OutriggerPosition::Retracted, OutriggerPosition::None] {
        for v in [View::Elevation, View::Plan] {
            let p = build(&crane(t, v, |c| c.outriggers.position = pos));
            assert!(of_part(&p, Part::Outrigger).is_empty(), "{pos:?} {v:?}: no outriggers");
        }
    }
    // At boom angle 0 the boom lies over the cab and clears its roof.
    let flat = build(&crane(t, View::Elevation, |c| c.boom.angle_deg = 0.0));
    let boom = of_part(&flat, Part::Boom);
    let (b0, b1) = x_range(&boom);
    let cab = pieces(&flat, Piece::DriverCab);
    let (c0, c1) = x_range(&cab);
    assert!(b0 <= c0 && b1 >= c1, "the boom {b0}..{b1} covers the cab {c0}..{c1}");
    let roof = cab.iter().flat_map(Prim::points).map(|q| q.y).fold(f64::MIN, f64::max);
    let low = boom.iter().map(Prim::min_y).fold(f64::MAX, f64::min);
    assert!(low > roof, "the boom's underside {low} clears the cab roof {roof}");
    // The load is carried in front: the default hook is ahead of the front body.
    let a = anchors(&LiftParams::default_for(t, View::Elevation));
    assert!(a.hook.x > f1, "the hook {} is ahead of the front body's end {f1}", a.hook.x);
}

/// The direction of the long side of a rectangle polyline.
fn long_axis_deg(p: &Prim) -> f64 {
    let pts = p.points();
    let (a, b, c) = (pts[0], pts[1], pts[2]);
    let (u, v) = (b - a, c - b);
    let d = if u.len() >= v.len() { u } else { v };
    d.y.atan2(d.x).to_degrees().rem_euclid(180.0)
}

#[test]
fn articulation_turns_the_front_body_not_the_boom() {
    let t = CraneType::PickAndCarry;
    let straight = build(&LiftParams::default_for(t, View::Plan));
    let bent = build(&crane(t, View::Plan, |c| c.chassis.articulation_deg = 30.0));
    let front = |ps: &[Prim]| ps.iter().find(|q| q.piece() == Piece::FrontBody).map(long_axis_deg).unwrap_or(f64::NAN);
    let rear = |ps: &[Prim]| ps.iter().find(|q| q.piece() == Piece::RearBody).map(long_axis_deg).unwrap_or(f64::NAN);
    assert!((front(&straight) - 0.0).abs() < 1e-6 || (front(&straight) - 180.0).abs() < 1e-6);
    assert!((front(&bent) - 30.0).abs() < 1e-6, "the front body turns 30 deg: {}", front(&bent));
    assert!((rear(&bent) - rear(&straight)).abs() < 1e-9, "the rear body stays");
    // The front body turns about the joint: its points keep their distance from it.
    let pts = |ps: &[Prim]| ps.iter().filter(|q| q.piece() == Piece::FrontBody).flat_map(Prim::points).collect::<Vec<_>>();
    for (a, b) in pts(&straight).into_iter().zip(pts(&bent)) {
        assert!((a.len() - b.len()).abs() < 1e-9, "turned about the joint");
        assert!(near(a.rotate(30_f64.to_radians()), b, 1e-9));
    }
    // The boom stays on the rear body's axis.
    assert_eq!(of_part(&bent, Part::Boom), of_part(&straight, Part::Boom), "the boom does not turn");
    let a0 = anchors(&LiftParams::default_for(t, View::Plan));
    let a1 = anchors(&crane(t, View::Plan, |c| c.chassis.articulation_deg = 30.0));
    assert!(near(a0.hook, a1.hook, 1e-9));
}

#[test]
fn pick_and_carry_offers_no_slew() {
    let t = CraneType::PickAndCarry;
    for v in [View::Elevation, View::Plan] {
        let p = LiftParams::default_for(t, v);
        assert!(crate::grips::grips(&p).iter().all(|g| g.id != crate::GripId::Slew), "{v:?}: no slew grip");
        let turned = crane(t, v, |c| c.slew_deg = 123.0).clamped();
        let LiftKind::Crane(c) = &turned.kind else { panic!("not a crane") };
        assert_eq!(c.slew_deg, 0.0, "{v:?}: a pick-and-carry does not slew");
    }
    // A plan drag of the boom tip sets the radius, keeping the bearing.
    let p = LiftParams::default_for(t, View::Plan);
    let r0 = anchors(&p).radius_m;
    let dragged = crate::grips::drag(&p, crate::GripId::BoomLength, Vec2::new(0.0, r0 + 1.0), crate::DragMods::default());
    let LiftKind::Crane(c) = &dragged.kind else { panic!("not a crane") };
    assert_eq!(c.slew_deg, 0.0, "the bearing is fixed");
    assert!((anchors(&dragged).radius_m - (r0 + 1.0)).abs() < 1e-6, "the radius follows the cursor's distance");
}

// ---------- Task 4.2 fix round 1: what LTF 1060-4.1 page 2 says ----------

#[test]
fn truck_slew_centre_and_outriggers_follow_the_brochure() {
    // LTF 1060-4.1 page 2, as the review's second reading settles it: the slew axis is the
    // elevation's solid line, 0.18 m behind axle 3 (the dash-dot 675 behind axle 3 is the tandem
    // bogie centre); 3500 and 2500 run from the slew axis.
    let t = CraneType::TruckMounted;
    let e = build(&crane(t, View::Elevation, |c| c.chassis.axles = 4));
    let mut xs: Vec<f64> = e.iter().filter_map(|q| if let Prim::Circle { c, piece: Piece::Wheel, .. } = q { Some(c.x) } else { None }).collect();
    xs.sort_by(|a, b| b.total_cmp(a));
    assert_eq!(xs.len(), 4);
    let (a3, a4) = (xs[2], xs[3]);
    assert!(a3 > 0.0 && a4 < 0.0, "axles 3 and 4 either side of the slew centre: {a3}, {a4}");
    assert!((a3 - 0.175).abs() < 0.02, "the slew centre is 0.18 m behind axle 3, not {a3}");
    let (rear, _) = x_range(&pieces(&e, Piece::CarrierBody));
    assert!((2.8..=3.0).contains(&-rear), "the rear overhang behind the slew centre is {}, about 2.92", -rear);
    // The boom foot pin 2.5 m behind the slew centre; the counterweight's back on the 3.5 m
    // radius, in elevation as in plan.
    let a = anchors(&LiftParams::default_for(t, View::Elevation));
    assert!((a.boom_pivot.x + 2.5).abs() < MM, "boom foot at {}", a.boom_pivot.x);
    let (cw0, _) = x_range(&pieces(&e, Piece::Slab));
    assert!((cw0 + defaults::TRUCK_TAIL).abs() < MM, "the counterweight's back at {cw0}");
    // Full pads 4.205 ahead and 2.75 behind the slew centre (6.955 along), 6.81 across, on
    // diagonal beams whose roots are on the chassis, the front roots behind the driver cab.
    let plan = build(&crane(t, View::Plan, |c| c.outriggers.position = OutriggerPosition::Full));
    let pads: Vec<Vec2> = pad_centres(&plan).into_iter().filter(|q| q.y.abs() > MM).collect();
    assert_eq!(pads.len(), 4);
    let px: Vec<f64> = pads.iter().map(|q| q.x).collect();
    let (p0, p1) = (px.iter().copied().fold(f64::MAX, f64::min), px.iter().copied().fold(f64::MIN, f64::max));
    assert!((p1 - 4.205).abs() < MM && (p0 + 2.75).abs() < MM, "pads at {p1} and {p0}");
    assert!(pads.iter().all(|q| (q.y.abs() - 6.81 / 2.0).abs() < MM), "6.81 across: {pads:?}");
    let (body0, body1) = x_range(&pieces(&plan, Piece::CarrierBody));
    let (cab0, _) = x_range(&pieces(&plan, Piece::DriverCab));
    let beams = pieces(&plan, Piece::OutriggerBeam);
    assert_eq!(beams.len(), 4);
    for b in &beams {
        // The inner end: the beam's two points nearest the centreline.
        let mut pts = b.points();
        pts.sort_by(|p, q| p.y.abs().total_cmp(&q.y.abs()));
        let root = (pts[0] + pts[1]) * 0.5;
        let outer = (pts[pts.len() - 1] + pts[pts.len() - 2]) * 0.5;
        assert!(root.x > body0 && root.x < body1, "a beam's root {root:?} is on the chassis {body0}..{body1}");
        if outer.x > 0.0 {
            assert!(root.x < cab0, "a front root {root:?} is behind the driver cab {cab0}");
        }
        assert!((outer.x - root.x).abs() > 0.5, "the beam {root:?} -> {outer:?} runs diagonally");
    }
    // The front jack stays under the bumper, below the driver cab, in every position.
    for pos in [OutriggerPosition::Full, OutriggerPosition::Half, OutriggerPosition::Retracted] {
        let e = build(&crane(t, View::Elevation, |c| c.outriggers.position = pos));
        let cab_floor = pieces(&e, Piece::DriverCab).iter().flat_map(Prim::points).map(|q| q.y).fold(f64::MAX, f64::min);
        let jack_top = pieces(&e, Piece::FrontJack).iter().flat_map(Prim::points).map(|q| q.y).fold(f64::MIN, f64::max);
        assert!(jack_top < cab_floor, "{pos:?}: the front jack {jack_top} reaches into the cab {cab_floor}");
    }
}

// ---------- Task 4.3: tower (flat-top) ----------

/// The x values a set of primitives' points take, rounded to the millimetre.
fn xs_mm(prims: &[Prim]) -> std::collections::BTreeSet<i64> {
    prims.iter().flat_map(Prim::points).map(|q| (q.x * 1000.0).round() as i64).collect()
}

#[test]
fn must_show_tower() {
    let t = CraneType::Tower;
    let p = LiftParams::default_for(t, View::Elevation);
    let LiftKind::Crane(c) = &p.clone().clamped().kind else { panic!("not a crane") };
    let e = build(&p);
    // A vertical lattice mast: every chord point at one of two x values.
    let mast = pieces(&e, Piece::Mast);
    assert!(!mast.is_empty() && count(&e, Piece::MastLacing) > 0, "a lattice mast");
    assert_eq!(xs_mm(&mast).len(), 2, "the mast chords are vertical: {:?}", xs_mm(&mast));
    // A horizontal jib: its chords at the jib's top and bottom only.
    let chords = pieces(&e, Piece::Chord);
    assert!(!chords.is_empty());
    let ys: Vec<f64> = chords.iter().flat_map(Prim::points).map(|q| q.y).collect();
    let (lo, hi) = (ys.iter().copied().fold(f64::MAX, f64::min), ys.iter().copied().fold(f64::MIN, f64::max));
    assert!(hi - lo <= defaults::TOWER_JIB_DEPTH + MM, "a horizontal jib: chords span {lo}..{hi}");
    let (j0, j1) = x_range(&chords);
    assert!(j1 > 0.0 && j0 > -MM, "the jib runs forward from the mast: {j0}..{j1}");
    // The counter-jib on the other side, with ballast on it.
    let (cj0, cj1) = x_range(&pieces(&e, Piece::CounterJib));
    assert!(cj1 <= MM && cj0 < 0.0, "the counter-jib behind the mast: {cj0}..{cj1}");
    let slabs = pieces(&e, Piece::Slab);
    assert!(!slabs.is_empty(), "ballast");
    let (s0, s1) = x_range(&slabs);
    assert!(s0 >= cj0 - MM && s1 <= cj1 + MM, "the ballast is on the counter-jib: {s0}..{s1}");
    // The cross frame on the ground, the trolley on the jib.
    assert!(pieces(&e, Piece::CrossFrame).iter().map(Prim::min_y).fold(f64::MAX, f64::min).abs() < MM, "the frame stands on the ground");
    let (t0, t1) = x_range(&pieces(&e, Piece::Trolley));
    assert!(t0 > 0.0 && t1 < j1, "the trolley is between the mast and the jib tip: {t0}..{t1}");
    assert!(((t0 + t1) / 2.0 - c.boom.trolley_m).abs() < MM, "the trolley is at its position");
    assert!(count(&e, Piece::SlewingUnit) > 0 && count(&e, Piece::CraneCab) > 0, "slewing unit and cab at the mast top");
    // Plan: the cross frame with four feet.
    let plan = build(&LiftParams::default_for(t, View::Plan));
    let feet = plan.iter().filter(|q| q.piece() == Piece::CrossFrame && matches!(q, Prim::Polyline { closed: true, .. })).count();
    assert_eq!(feet, 4, "four feet");
}

#[test]
fn tower_hook_hangs_below_the_trolley() {
    let t = CraneType::Tower;
    let l = crate::limits(t);
    for v in [View::Elevation, View::Plan] {
        for slew in [0.0, 180.0] {
            for trolley in [l.trolley.min, 10.0, 25.0, 45.0, 1e6] {
                let p = crane(t, v, |c| {
                    c.slew_deg = slew;
                    c.boom.trolley_m = trolley;
                })
                .clamped();
                let LiftKind::Crane(c) = &p.kind else { panic!("not a crane") };
                let a = anchors(&p);
                assert!((a.hook.x - a.hang.x).abs() < MM && (a.hook.y - a.hang.y).abs() < MM || v == View::Elevation, "{v:?}: plan hook at the hang");
                assert!((a.hook.x - a.hang.x).abs() < MM, "{v:?} slew {slew} trolley {trolley}: hook below the trolley");
                assert!((a.radius_m - c.boom.trolley_m).abs() < MM, "radius {} is the trolley {}", a.radius_m, c.boom.trolley_m);
                if v == View::Elevation {
                    let side = if slew == 0.0 { 1.0 } else { -1.0 };
                    assert!((a.hook.x - side * c.boom.trolley_m).abs() < MM, "slew {slew}: hook at {}", a.hook.x);
                    assert!(a.hook.y < a.hang.y || c.hook_drop_m == 0.0, "the hook hangs below the trolley");
                }
            }
        }
    }
}

#[test]
fn tower_trolley_stays_on_the_jib() {
    let t = CraneType::Tower;
    // A trolley out at 45 m on a jib shortened to 30 m is pulled in, short of the tip.
    let p = crane(t, View::Elevation, |c| {
        c.boom.trolley_m = 45.0;
        c.boom.length_m = 30.0;
    })
    .clamped();
    let LiftKind::Crane(c) = &p.kind else { panic!("not a crane") };
    assert!(c.boom.trolley_m < 30.0, "trolley {} on a 30 m jib", c.boom.trolley_m);
    // And never inside the mast.
    let p = crane(t, View::Elevation, |c| c.boom.trolley_m = 0.0).clamped();
    let LiftKind::Crane(c) = &p.kind else { panic!("not a crane") };
    assert!(c.boom.trolley_m > defaults::TOWER_MAST_W / 2.0, "trolley {} clears the mast", c.boom.trolley_m);
}

// ---------- Task 4.4: mobile tower; no placeholder left ----------

#[test]
fn must_show_mobile_tower() {
    let t = CraneType::MobileTower;
    let p = LiftParams::default_for(t, View::Elevation);
    let LiftKind::Crane(c) = &p.clone().clamped().kind else { panic!("not a crane") };
    let e = build(&p);
    assert!(count(&e, Piece::CarrierBody) > 0 && count(&e, Piece::DriverCab) > 0, "a truck carrier with its cab");
    assert_eq!(count(&e, Piece::Wheel) as u32, c.chassis.axles, "a wheel per axle");
    // A vertical mast that folds at a hinge between its foot and top.
    let mast = pieces(&e, Piece::Mast);
    assert_eq!(xs_mm(&mast).len(), 2, "the mast chords are vertical");
    let ys: Vec<f64> = mast.iter().flat_map(Prim::points).map(|q| q.y).collect();
    let (m0, m1) = (ys.iter().copied().fold(f64::MAX, f64::min), ys.iter().copied().fold(f64::MIN, f64::max));
    let hinge = pieces(&e, Piece::MastHinge);
    assert!(!hinge.is_empty(), "a mast hinge");
    for h in &hinge {
        for q in h.points() {
            assert!(q.y > m0 && q.y < m1, "the hinge {q:?} is between the mast's foot {m0} and top {m1}");
        }
    }
    // The jib's foot at the mast top, along the jib angle, with the trolley on it.
    let a = anchors(&p);
    assert!(
        (a.boom_pivot.y - m1).abs() <= defaults::MT_JIB_DEPTH / 2.0 + MM && a.boom_pivot.x.abs() < MM,
        "the jib foot {:?} is at the mast top {m1}",
        a.boom_pivot
    );
    for ang in [0.0, 15.0, 30.0] {
        let p = crane(t, View::Elevation, |c| c.boom.angle_deg = ang);
        let a = anchors(&p);
        let d = (a.boom_tip - a.boom_pivot).normalized();
        assert!((d.y.atan2(d.x).to_degrees() - ang).abs() < 1e-6, "jib direction at {ang}");
        let (t0, t1) = x_range(&pieces(&build(&p), Piece::Trolley));
        assert!(t0 > a.boom_pivot.x && t1 < a.boom_tip.x, "the trolley is on the jib at {ang}");
    }
    let plan = build(&crane(t, View::Plan, |c| c.outriggers.position = OutriggerPosition::Full));
    assert_eq!(count(&plan, Piece::OutriggerPad), 4, "four pads at Full");
}

#[test]
fn mast_height_sets_the_jib_pivot() {
    let t = CraneType::MobileTower;
    let at = |h: f64| anchors(&crane(t, View::Elevation, |c| c.chassis.mast_height_m = h)).boom_pivot.y;
    let (low, high) = (at(15.0), at(35.0));
    assert!((high - low - 20.0).abs() < MM, "20 m more mast raises the jib pivot 20 m: {low} -> {high}");
}

#[test]
fn mobile_tower_hook_hangs_below_the_trolley_at_any_jib_angle() {
    let t = CraneType::MobileTower;
    for slew in [0.0, 180.0] {
        for ang in [0.0, 10.0, 20.0, 30.0] {
            for trolley in [3.0, 15.0, 1e6] {
                let p = crane(t, View::Elevation, |c| {
                    c.slew_deg = slew;
                    c.boom.angle_deg = ang;
                    c.boom.trolley_m = trolley;
                })
                .clamped();
                let LiftKind::Crane(c) = &p.kind else { panic!("not a crane") };
                let a = anchors(&p);
                assert!((a.hook.x - a.hang.x).abs() < MM, "slew {slew} {ang}: the hook hangs below the trolley");
                // The trolley is `trolley_m` along the jib, on its bottom chord.
                let along = (a.hang - a.boom_pivot).len();
                let want = c.boom.trolley_m.hypot(defaults::MT_JIB_DEPTH / 2.0);
                assert!((along - want).abs() < MM, "{ang}: the trolley {along} m from the jib foot, want {want}");
                assert!(c.boom.trolley_m < c.boom.length_m, "the trolley stays on the jib");
            }
        }
    }
}

#[test]
fn no_crane_type_is_a_placeholder_any_more() {
    for t in CraneType::ALL {
        for v in [View::Elevation, View::Plan] {
            let prims = build(&LiftParams::default_for(t, v));
            // `Outline` is now only the loads' and site objects' piece; a crane never draws it.
            assert!(prims.iter().all(|q| q.piece() != Piece::Outline), "{t:?} {v:?} still draws the placeholder outline");
        }
    }
}

// ---------- Review follow-up P3: the hook block in proportion to the machine ----------

/// The height of the hook block drawn in elevation.
fn block_height(t: CraneType) -> f64 {
    let e = build(&LiftParams::default_for(t, View::Elevation));
    pieces(&e, Piece::HookBlock)
        .first()
        .map(|q| {
            let (lo, hi) = extent(q);
            hi.y - lo.y
        })
        .unwrap_or(0.0)
}

#[test]
fn hook_block_is_in_proportion_to_the_machine() {
    // A 3 t spider's block was as tall as its 1.47 m stowed body; it is now well under half of it,
    // and smaller than a pick-and-carry's, which is smaller than an all-terrain's.
    let (spider, pnc, at) = (block_height(CraneType::MiniSpider), block_height(CraneType::PickAndCarry), block_height(CraneType::AllTerrain));
    assert!(spider > 0.0 && spider < 0.5 * defaults::SPIDER_H, "spider block {spider}");
    assert!(spider < pnc && pnc < at, "blocks: spider {spider}, pick-and-carry {pnc}, all-terrain {at}");
    // The four ported types keep the ERP sheet's block.
    for t in [CraneType::AllTerrain, CraneType::WheeledLattice, CraneType::CrawlerLattice, CraneType::CrawlerTelescopic] {
        assert!((block_height(t) - defaults::BLOCK_H).abs() < MM, "{t:?}");
    }
}

// ---------- Task 4.7: jibs ----------

/// The offset range of jib `kind` on type `t`.
fn offset_range(t: CraneType, kind: JibKind) -> crate::Range {
    let l = crate::limits(t);
    if kind == JibKind::Luffing { l.jib_offset_luffing } else { l.jib_offset }
}

/// Every (type, jib kind) pair a type takes.
fn jib_pairs() -> Vec<(CraneType, JibKind)> {
    CraneType::ALL.into_iter().flat_map(|t| crate::limits(t).jib_kinds.iter().map(move |k| (t, *k))).collect()
}

fn with_kind(t: CraneType, v: View, kind: JibKind, offset: f64, angle: f64) -> LiftParams {
    crane(t, v, |c| {
        let l = crate::limits(t);
        c.boom.angle_deg = angle;
        c.jib = Some(JibParams { kind, length_m: l.jib_length.def, offset_deg: offset });
    })
}

#[test]
fn jib_tip_matches_trig() {
    for (t, kind) in jib_pairs() {
        let r = offset_range(t, kind);
        for offset in [r.min, (r.min + r.max) / 2.0, r.max] {
            for angle in [0.0, 45.0, 85.0, crate::limits::limits(t).boom_angle.max] {
                let p = with_kind(t, View::Elevation, kind, offset, angle).clamped();
                let LiftKind::Crane(c) = &p.kind else { panic!("not a crane") };
                let Some(j) = c.jib else { panic!("{t:?}: the jib was dropped") };
                let a = anchors(&p);
                let want = a.boom_tip + Vec2::from_angle((c.boom.angle_deg - j.offset_deg).to_radians()) * j.length_m;
                assert!(near(a.jib_tip, want, MM), "{t:?} {kind:?} {offset} {angle}: tip {:?} want {want:?}", a.jib_tip);
                if (j.offset_deg - offset).abs() > 1e-9 {
                    // The ground rule moved it: the tip is held at the lowest it may come.
                    let floor = a.boom_tip.y.min(defaults::min_hang_y(t));
                    assert!((a.jib_tip.y - floor).abs() < MM || j.offset_deg == r.min, "{t:?} {kind:?} {offset} {angle}: tip at {}", a.jib_tip.y);
                }
            }
        }
    }
}

#[test]
fn jib_tip_never_below_ground() {
    for (t, kind) in jib_pairs() {
        let r = offset_range(t, kind);
        for angle in (0..=85).step_by(5) {
            let mut offset = r.min;
            while offset <= r.max {
                let p = with_kind(t, View::Elevation, kind, offset, f64::from(angle));
                let a = anchors(&p);
                assert!(a.jib_tip.y >= -1e-9, "{t:?} {kind:?} {angle} {offset}: jib tip at {}", a.jib_tip.y);
                let low = build(&p).iter().map(Prim::min_y).fold(f64::MAX, f64::min);
                assert!(low >= -MM, "{t:?} {kind:?} {angle} {offset}: drawn down to {low}");
                offset += 5.0;
            }
        }
    }
}

#[test]
fn luffing_jib_has_its_own_pendants() {
    for (t, kind) in jib_pairs() {
        let p = with_kind(t, View::Elevation, kind, offset_range(t, kind).def.max(10.0), 60.0);
        let e = build(&p);
        let pendants = pieces(&e, Piece::JibPendant);
        if kind == JibKind::Luffing {
            assert!(pendants.len() >= 2, "{t:?}: a luffing jib has its own pendants");
            let tip = anchors(&p).jib_tip;
            assert!(pendants.iter().flat_map(Prim::points).any(|q| near(q, tip, MM)), "{t:?}: a pendant ends at the jib head");
        } else {
            assert!(pendants.is_empty(), "{t:?} {kind:?}: no jib pendants");
        }
    }
}

#[test]
fn fixed_fly_jib_has_a_strut_and_stay_like_the_erp_sheet() {
    for t in [CraneType::CrawlerLattice, CraneType::AllTerrain] {
        let angle = 60.0;
        let p = with_kind(t, View::Elevation, JibKind::FixedFly, 10.0, angle);
        let e = build(&p);
        let a = anchors(&p);
        let head = a.boom_tip;
        let top = Vec2::new(head.x - 1.2 * angle.to_radians().cos(), head.y + 2.4);
        let strut = pieces(&e, Piece::JibStrut);
        assert!(
            strut.iter().any(|q| {
                let pts = q.points();
                pts.iter().any(|v| near(*v, head, MM)) && pts.iter().any(|v| near(*v, top, MM))
            }),
            "{t:?}: the strut"
        );
        let stay = pieces(&e, Piece::JibStay);
        assert!(
            stay.iter().any(|q| {
                let pts = q.points();
                pts.iter().any(|v| near(*v, top, MM)) && pts.iter().any(|v| near(*v, a.jib_tip, MM))
            }),
            "{t:?}: the stay"
        );
        let chords = pieces(&e, Piece::JibChord);
        assert_eq!(chords.len(), 2, "{t:?}: two jib chords");
    }
}

#[test]
fn swing_away_jib_has_a_hinge() {
    for (t, kind) in jib_pairs() {
        let p = with_kind(t, View::Elevation, kind, 10.0, 45.0);
        let e = build(&p);
        let hinges = pieces(&e, Piece::JibHinge);
        if kind == JibKind::SwingAway {
            let head = anchors(&p).boom_tip;
            assert!(hinges.iter().any(|q| q.points().iter().any(|v| v.dist(head) < 1.0)), "{t:?}: a hinge at the boom head");
        } else {
            assert!(hinges.is_empty(), "{t:?} {kind:?}: no hinge");
        }
    }
}

#[test]
fn jib_drawn_in_plan_along_the_boom() {
    for (t, kind) in jib_pairs() {
        let p = with_kind(t, View::Plan, kind, 10.0, 30.0);
        let a = anchors(&p);
        let chords = pieces(&build(&p), Piece::JibChord);
        assert!(!chords.is_empty(), "{t:?} {kind:?}: the jib in plan");
        let (lo, hi) = (a.boom_tip.x.min(a.jib_tip.x), a.boom_tip.x.max(a.jib_tip.x));
        for q in chords.iter().flat_map(Prim::points) {
            assert!(q.x >= lo - MM && q.x <= hi + MM && q.y.abs() < 1.0, "{t:?} {kind:?}: {q:?} off the boom axis between {lo} and {hi}");
        }
    }
}

// ---------- Task 4.8: counterweights, carbody ballast and superlift ----------

#[test]
fn slab_count_draws_that_many_slabs() {
    for t in CraneType::ALL {
        let r = crate::limits(t).slabs;
        if r.min >= r.max {
            continue;
        }
        for n in r.min..=r.max {
            let e = build(&crane(t, View::Elevation, |c| c.counterweight.slabs = n));
            assert_eq!(count(&e, Piece::Slab) as u32, n, "{t:?}: {n} slabs");
        }
    }
}

/// The centre of the superlift tray or wagon body.
fn tray_centre(prims: &[Prim]) -> Option<Vec2> {
    prims.iter().find(|q| matches!(q.piece(), Piece::SuperliftTray | Piece::SuperliftWagon)).map(|q| {
        let (lo, hi) = extent(q);
        (lo + hi) * 0.5
    })
}

fn with_superlift(t: CraneType, v: View, kind: SuperliftKind, radius: f64, edit: impl FnOnce(&mut CraneParams)) -> LiftParams {
    crane(t, v, |c| {
        let l = crate::limits(t);
        c.superlift = Some(SuperliftParams { kind, mast_m: l.superlift_mast.def, radius_m: radius });
        edit(c);
    })
}

#[test]
fn superlift_radius_places_tray() {
    for t in [CraneType::CrawlerLattice, CraneType::WheeledLattice] {
        let r = crate::limits(t).superlift_radius;
        for kind in [SuperliftKind::Tray, SuperliftKind::Wagon] {
            for radius in [r.min, (r.min + r.max) / 2.0, r.max] {
                for slew in [0.0, 180.0] {
                    let e = build(&with_superlift(t, View::Elevation, kind, radius, |c| c.slew_deg = slew));
                    let at = tray_centre(&e).unwrap_or_else(|| panic!("{t:?} {kind:?}: no tray"));
                    let want = if slew == 0.0 { -radius } else { radius };
                    assert!((at.x - want).abs() < MM, "{t:?} {kind:?} {radius} slew {slew}: tray at {}", at.x);
                    for slew in [0.0, 90.0, 225.0] {
                        let p = build(&with_superlift(t, View::Plan, kind, radius, |c| c.slew_deg = slew));
                        let at = tray_centre(&p).unwrap_or_default();
                        let want = Vec2::from_angle(f64::to_radians(slew)) * -radius;
                        assert!(near(at, want, MM), "{t:?} {kind:?} plan slew {slew}: tray at {at:?}, want {want:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn types_without_superlift_refuse_it() {
    for t in CraneType::ALL.into_iter().filter(|t| !crate::limits(*t).superlift) {
        let p = with_superlift(t, View::Elevation, SuperliftKind::Tray, 10.0, |_| {}).clamped();
        let LiftKind::Crane(c) = &p.kind else { panic!("not a crane") };
        assert!(c.superlift.is_none(), "{t:?} kept a superlift");
        assert_eq!(count(&build(&p), Piece::SuperliftTray), 0);
    }
}

#[test]
fn carbody_ballast_drawn_only_when_set() {
    for t in CraneType::ALL {
        for on in [false, true] {
            for v in [View::Elevation, View::Plan] {
                let p = crane(t, v, |c| c.counterweight.carbody = on);
                let n = count(&build(&p), Piece::CarbodyWeight);
                let want = on && crate::limits(t).carbody;
                assert_eq!(n > 0, want, "{t:?} {v:?} carbody {on}: {n} blocks");
                if want {
                    assert_eq!(n, 2, "{t:?} {v:?}: a block either side");
                }
            }
        }
    }
}

#[test]
fn all_terrain_superlift_is_boom_guying() {
    let t = CraneType::AllTerrain;
    for kind in [SuperliftKind::Tray, SuperliftKind::Wagon] {
        let p = with_superlift(t, View::Elevation, kind, 12.0, |_| {});
        let e = build(&p);
        assert_eq!(count(&e, Piece::SuperliftTray) + count(&e, Piece::SuperliftWagon), 0, "no ground tray");
        assert!(count(&e, Piece::GuyingFrame) >= 2, "a guying frame of two struts");
        let tip = anchors(&p).boom_tip;
        let pendants = pieces(&e, Piece::SuperliftPendant);
        assert!(pendants.iter().flat_map(Prim::points).any(|q| near(q, tip, MM)), "a pendant to the boom head");
        assert!(pendants.len() >= 2, "pendants to the head and to the foot region");
    }
}

#[test]
fn wagon_has_wheels_and_a_guide_bar() {
    for t in [CraneType::CrawlerLattice, CraneType::WheeledLattice] {
        let e = build(&with_superlift(t, View::Elevation, SuperliftKind::Wagon, 15.0, |_| {}));
        let sl = of_part(&e, Part::Superlift);
        assert!(sl.iter().filter(|q| q.piece() == Piece::Wheel).count() >= 2, "{t:?}: the wagon's wheels");
        assert_eq!(sl.iter().filter(|q| q.piece() == Piece::WagonBar).count(), 1, "{t:?}: the guide bar");
        let tray = build(&with_superlift(t, View::Elevation, SuperliftKind::Tray, 15.0, |_| {}));
        assert_eq!(count(&tray, Piece::WagonBar), 0, "{t:?}: a tray has no guide bar");
    }
}

#[test]
fn rear_reach_includes_the_superlift() {
    for t in [CraneType::CrawlerLattice, CraneType::WheeledLattice] {
        let r = crate::limits(t).superlift_radius.max;
        let p = with_superlift(t, View::Plan, SuperliftKind::Tray, r, |_| {});
        let a = anchors(&p);
        let rear = tray_centre(&build(&p)).map_or(0.0, |q| q.len()) + defaults::SUPERLIFT_TRAY_L / 2.0;
        assert!((a.rear_reach_m - rear.max(a.tail_swing_m)).abs() < MM, "{t:?}: rear reach {} vs tray rear {rear}", a.rear_reach_m);
        assert!(a.rear_reach_m > a.tail_swing_m, "{t:?}: the tray reaches past the tail");
        let bare = anchors(&LiftParams::default_for(t, View::Plan));
        assert!((bare.rear_reach_m - bare.tail_swing_m).abs() < MM, "{t:?}: without a superlift, the tail");
    }
}

#[test]
fn tail_swing_ignores_the_superlift() {
    for t in [CraneType::CrawlerLattice, CraneType::WheeledLattice, CraneType::AllTerrain] {
        let bare = anchors(&LiftParams::default_for(t, View::Plan));
        let with = anchors(&with_superlift(t, View::Plan, SuperliftKind::Wagon, crate::limits(t).superlift_radius.max, |_| {}));
        assert!((with.tail_swing_m - bare.tail_swing_m).abs() < MM, "{t:?}: tail swing moved");
    }
}

// ---------- Task 4.7 fix round 1: the jib rig in proportion to the machine ----------

#[test]
fn jib_rig_is_in_proportion_to_the_machine() {
    // The spider's 2 m fly jib: no deeper than its 0.3 m boom, and its strut no taller than the
    // 1.47 m machine (at the ERP sheet's size it was a 0.6 m box under a 2.4 m strut).
    let p = with_kind(CraneType::MiniSpider, View::Elevation, JibKind::FixedFly, 10.0, 45.0);
    let e = build(&p);
    let a = anchors(&p);
    let chords: Vec<Prim> = pieces(&e, Piece::JibChord);
    let depth = chords
        .iter()
        .map(|q| {
            let pts = q.points();
            pts.first().copied().unwrap_or_default()
        })
        .collect::<Vec<_>>();
    let jib_depth = depth.first().zip(depth.get(1)).map_or(0.0, |(u, v)| u.dist(*v));
    assert!(jib_depth <= defaults::SPIDER_BOOM_DEPTH + MM, "the spider's jib is {jib_depth} m deep");
    let strut_top = pieces(&e, Piece::JibStrut).iter().flat_map(Prim::points).map(|q| q.y).fold(f64::MIN, f64::max);
    assert!(strut_top - a.boom_tip.y <= defaults::SPIDER_H, "the strut stands {} m above the boom head", strut_top - a.boom_tip.y);
    // The hook block's height the ground rule holds a jib tip at follows the class too.
    assert!(defaults::min_hang_y(CraneType::MiniSpider) < defaults::SPIDER_H);
    for t in [CraneType::AllTerrain, CraneType::WheeledLattice, CraneType::CrawlerLattice, CraneType::CrawlerTelescopic] {
        assert_eq!(defaults::min_hang_y(t), defaults::MIN_HANG_Y, "{t:?} keeps the ERP sheet's size");
    }
}

// ---------- Task 5.0: a load's label, object points ----------

fn load(shape: LoadShape, v: View, label: &str) -> LiftParams {
    LiftParams { version: LIFT_VERSION, view: v, kind: LiftKind::Load(LoadParams { shape, label: label.into(), ..LoadParams::default() }) }
}

fn texts(prims: &[Prim]) -> Vec<String> {
    prims.iter().filter_map(|p| if let Prim::Text { text, .. } = p { Some(text.clone()) } else { None }).collect()
}

/// Every object kind in both views, at its defaults (loads unlabelled).
fn every_object() -> Vec<LiftParams> {
    let mut out = Vec::new();
    for v in [View::Elevation, View::Plan] {
        let obj = |kind: LiftKind| LiftParams { version: LIFT_VERSION, view: v, kind };
        out.extend(LoadShape::ALL.map(|shape| obj(LiftKind::Load(LoadParams { shape, ..LoadParams::default() }))));
        out.extend(RiggingKind::ALL.map(|kind| obj(LiftKind::Rigging(RiggingParams { kind, ..RiggingParams::default() }))));
        out.extend(SiteKind::ALL.map(|kind| obj(LiftKind::Site(SiteParams { kind, ..SiteParams::default() }))));
    }
    out
}

#[test]
fn empty_label_draws_no_text() {
    for shape in LoadShape::ALL {
        for v in [View::Elevation, View::Plan] {
            for label in ["", "   ", "\n\t"] {
                assert!(texts(&build(&load(shape, v, label))).is_empty(), "{shape:?} {v:?} {label:?}");
            }
        }
    }
    // Nothing but a load carries text.
    for p in every_object().into_iter().filter(|p| !matches!(p.kind, LiftKind::Load(_))) {
        assert!(texts(&build(&p)).is_empty(), "{p:?}");
    }
}

#[test]
fn label_text_is_the_label() {
    let prims = build(&load(LoadShape::Box, View::Elevation, "12.5 t"));
    assert_eq!(texts(&prims), vec!["12.5 t".to_string()]);
    assert_eq!(count(&prims, Piece::Label), 1);
}

#[test]
fn label_control_characters_become_spaces() {
    assert_eq!(texts(&build(&load(LoadShape::Box, View::Plan, "a\nb\tc"))), vec!["a b c".to_string()]);
    assert_eq!(texts(&build(&load(LoadShape::Box, View::Plan, "\r\n  x y \u{7}"))), vec!["x y".to_string()]);
}

#[test]
fn label_fits_the_load_face() {
    for shape in LoadShape::ALL {
        for v in [View::Elevation, View::Plan] {
            for n in [1, 12, 24] {
                let label: String = "W".repeat(n);
                let prims = build(&load(shape, v, &label));
                let (lo, hi) = prims
                    .iter()
                    .filter(|p| !matches!(p, Prim::Text { .. }))
                    .map(extent)
                    .fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), (l, h)| {
                        (Vec2::new(a.x.min(l.x), a.y.min(l.y)), Vec2::new(b.x.max(h.x), b.y.max(h.y)))
                    });
                let boxes: Vec<(Vec2, Vec2)> = prims.iter().filter_map(Prim::text_box).collect();
                assert_eq!(boxes.len(), 1, "{shape:?} {v:?} {n}");
                let (tl, th) = boxes[0];
                // Inside the face meant for it…
                let LiftKind::Load(l) = &load(shape, v, &label).clamped().kind else { panic!("not a load") };
                let (c, fw, fh) = super::loads::label_face(l, v);
                assert!(
                    tl.x >= c.x - fw / 2.0 - 1e-9 && th.x <= c.x + fw / 2.0 + 1e-9 && tl.y >= c.y - fh / 2.0 - 1e-9 && th.y <= c.y + fh / 2.0 + 1e-9,
                    "{shape:?} {v:?} {n}: {tl:?}..{th:?} outside its face"
                );
                // …and that face inside the drawing.
                let (fl, fhi) = (c - Vec2::new(fw / 2.0, fh / 2.0), c + Vec2::new(fw / 2.0, fh / 2.0));
                assert!(
                    fl.x >= lo.x - 1e-9 && fl.y >= lo.y - 1e-9 && fhi.x <= hi.x + 1e-9 && fhi.y <= hi.y + 1e-9,
                    "{shape:?} {v:?}: the face is outside the load"
                );
                assert!(
                    tl.x >= lo.x - 1e-9 && tl.y >= lo.y - 1e-9 && th.x <= hi.x + 1e-9 && th.y <= hi.y + 1e-9,
                    "{shape:?} {v:?} {n}: {tl:?}..{th:?} outside {lo:?}..{hi:?}"
                );
            }
        }
    }
}

#[test]
fn a_longer_label_is_never_taller() {
    let height = |label: &str| {
        build(&load(LoadShape::Box, View::Elevation, label)).iter().find_map(|p| if let Prim::Text { height, .. } = p { Some(*height) } else { None })
    };
    let mut last = f64::MAX;
    for n in [1, 6, 12, 24, 25, 60, 200] {
        let h = height(&"x".repeat(n)).unwrap_or(0.0);
        assert!(h > 0.0 && h <= last + 1e-12, "{n} characters: {h} after {last}");
        last = h;
    }
}

#[test]
fn object_points_exist_for_loads_and_rigging_only() {
    for p in every_object() {
        let pts = object_points(&p);
        match p.kind {
            LiftKind::Load(_) | LiftKind::Rigging(_) => {
                let o = pts.unwrap_or_else(|| panic!("{p:?}: no points"));
                assert!(o.top.is_finite() && o.bottom.is_finite() && o.picks.iter().all(|q| q.is_finite()), "{p:?}");
                // What hangs from it hangs no higher than where it is held.
                assert!(o.bottom.y <= o.top.y + 1e-9, "{p:?}");
            }
            _ => assert!(pts.is_none(), "{p:?}"),
        }
    }
    for t in CraneType::ALL {
        assert!(object_points(&LiftParams::default_for(t, View::Elevation)).is_none(), "{t:?}");
    }
    // A load hangs from the top centre of its body in elevation (its lugs stand above it).
    let e = object_points(&load(LoadShape::Box, View::Elevation, "")).unwrap_or_else(|| panic!("no points"));
    let body = build(&load(LoadShape::Box, View::Elevation, ""));
    let top = body.iter().filter(|q| q.piece() != Piece::Lug).flat_map(outline).map(|q| q.y).fold(f64::MIN, f64::max);
    assert!((e.top.y - top).abs() < 1e-9 && e.top.x.abs() < 1e-9);
}

#[test]
fn every_object_draws_something_finite_for_hostile_params() {
    let hostile = [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 1e9, -1e9, 0.0];
    let labels = [
        "x".repeat(10_000),
        (0u8..32).map(char::from).collect::<String>(),
        "١٢٫٥ طن".to_string(),
        "🏗️ 12 t 🚧".to_string(),
        "1e400".to_string(),
        "NaN".to_string(),
    ];
    let check = |p: &LiftParams, why: &str| {
        let prims = build(p);
        assert!(!prims.is_empty(), "{why}: nothing drawn");
        for q in &prims {
            let mut pts = outline(q);
            if let Some((lo, hi)) = q.text_box() {
                pts.extend([lo, hi]);
            }
            assert!(pts.iter().all(|v| v.x.is_finite() && v.y.is_finite()), "{why}: non-finite {q:?}");
            // Rigging hangs below its hook, and a ground line's hatch marks the ground under it.
            if p.view == View::Elevation && !matches!(p.kind, LiftKind::Rigging(_)) && q.piece() != Piece::GroundHatch {
                assert!(pts.iter().all(|v| v.y >= -1e-9), "{why}: {q:?} below the ground");
            }
        }
        if let Some(o) = object_points(p) {
            assert!(o.top.is_finite() && o.bottom.is_finite() && o.picks.iter().all(|v| v.is_finite()), "{why}: points");
        }
    };
    for v in [View::Elevation, View::Plan] {
        for x in hostile {
            for shape in LoadShape::ALL {
                for field in 0..3 {
                    let mut l = LoadParams { shape, ..LoadParams::default() };
                    match field {
                        0 => l.width_m = x,
                        1 => l.height_m = x,
                        _ => l.length_m = x,
                    }
                    for label in &labels {
                        l.label = label.clone();
                        check(
                            &LiftParams { version: LIFT_VERSION, view: v, kind: LiftKind::Load(l.clone()) },
                            &format!("{shape:?} {v:?} field {field} = {x}"),
                        );
                    }
                }
            }
            for kind in RiggingKind::ALL {
                for r in [
                    RiggingParams { kind, length_m: x, ..RiggingParams::default() },
                    RiggingParams { kind, spread_m: x, ..RiggingParams::default() },
                    RiggingParams { kind, spread_width_m: Some(x), ..RiggingParams::default() },
                    RiggingParams { kind, drop_m: Some(x), ..RiggingParams::default() },
                ] {
                    check(&LiftParams { version: LIFT_VERSION, view: v, kind: LiftKind::Rigging(r) }, &format!("{kind:?} {v:?} {x}"));
                }
            }
            for kind in SiteKind::ALL {
                for o in [
                    SiteParams { kind, width_m: x, ..SiteParams::default() },
                    SiteParams { kind, height_m: x, ..SiteParams::default() },
                    SiteParams { kind, depth_m: Some(x), ..SiteParams::default() },
                ] {
                    check(&LiftParams { version: LIFT_VERSION, view: v, kind: LiftKind::Site(o) }, &format!("{kind:?} {v:?} {x}"));
                }
            }
        }
    }
}

// ---------- Task 5.1: loads ----------

fn sized(shape: LoadShape, v: View, (len, w, h): (f64, f64, f64), label: &str) -> LiftParams {
    LiftParams {
        version: LIFT_VERSION,
        view: v,
        kind: LiftKind::Load(LoadParams { shape, length_m: len, width_m: w, height_m: h, label: label.into() }),
    }
}

/// Sizes every load test runs on: the defaults, long and low, short and tall, wide.
const LOAD_SIZES: [(f64, f64, f64); 4] = [(4.0, 2.0, 2.0), (12.0, 3.0, 1.5), (2.0, 2.0, 9.0), (6.0, 8.0, 3.0)];

#[test]
fn must_show_vessel_horizontal() {
    for size in LOAD_SIZES {
        let e = build(&sized(LoadShape::VesselHorizontal, View::Elevation, size, ""));
        let heads = pieces(&e, Piece::Head);
        assert_eq!(heads.len(), 2, "{size:?}: two heads");
        let right = heads.iter().filter(|q| outline(q).iter().all(|v| v.x >= -MM)).count();
        let left = heads.iter().filter(|q| outline(q).iter().all(|v| v.x <= MM)).count();
        assert_eq!((left, right), (1, 1), "{size:?}: the heads are not at opposite ends");
        let saddles = pieces(&e, Piece::Saddle);
        assert_eq!(saddles.len(), 2, "{size:?}: two saddles");
        for sd in &saddles {
            assert!(sd.min_y().abs() < MM, "{size:?}: a saddle does not reach the ground");
        }
        // The saddles carry the shell: their tops meet its underside, and it is off the ground.
        let shell_low = pieces(&e, Piece::Shell).iter().map(Prim::min_y).fold(f64::MAX, f64::min);
        assert!(shell_low > MM, "{size:?}: the shell sits on the ground");
        for sd in &saddles {
            let top = sd.points().iter().map(|q| q.y).fold(f64::MIN, f64::max);
            assert!(top <= shell_low + size.2 && top > MM, "{size:?}: saddle top {top}");
        }
        let p = build(&sized(LoadShape::VesselHorizontal, View::Plan, size, ""));
        assert_eq!(count(&p, Piece::Head), 2);
        assert_eq!(count(&p, Piece::Saddle), 0, "no saddles drawn from above");
    }
}

#[test]
fn must_show_vessel_vertical() {
    for size in LOAD_SIZES {
        let e = build(&sized(LoadShape::VesselVertical, View::Elevation, size, ""));
        let skirt = pieces(&e, Piece::Skirt);
        assert_eq!(skirt.len(), 1, "{size:?}: a skirt");
        assert!(skirt[0].min_y().abs() < MM, "{size:?}: the skirt does not reach the ground");
        let shell = pieces(&e, Piece::Shell);
        let shell_top = shell.iter().flat_map(Prim::points).map(|q| q.y).fold(f64::MIN, f64::max);
        let shell_low = shell.iter().map(Prim::min_y).fold(f64::MAX, f64::min);
        // The bottom head is behind the skirt: only the top head shows, above the shell.
        let heads = pieces(&e, Piece::Head);
        assert_eq!(heads.len(), 1, "{size:?}: the top head only");
        assert!(heads.iter().all(|q| q.min_y() >= shell_top - MM), "{size:?}: the head is not above the shell");
        // Shell and skirt read as one body: nothing runs across it between the ground and the
        // top tangent line.
        for q in e.iter().filter(|q| matches!(q.piece(), Piece::Shell | Piece::Skirt)) {
            let mut pts = q.points();
            if let (Prim::Polyline { closed: true, .. }, Some(f)) = (q, pts.first().copied()) {
                pts.push(f);
            }
            for seg in pts.windows(2) {
                let across = (seg[0].y - seg[1].y).abs() < 1e-12 && (seg[0].x - seg[1].x).abs() > MM;
                assert!(!across || seg[0].y < MM || seg[0].y > shell_top - MM, "{size:?}: a line across the body at {}", seg[0].y);
            }
        }
        assert!(shell_low > MM, "{size:?}: the shell starts on the ground");
        // The overall height is the height asked for.
        let top = e.iter().filter(|q| q.piece() != Piece::Lug).flat_map(outline).map(|q| q.y).fold(f64::MIN, f64::max);
        assert!((top - size.2).abs() < MM, "{size:?}: overall height {top}");
        let p = build(&sized(LoadShape::VesselVertical, View::Plan, size, ""));
        let rs: Vec<f64> =
            p.iter().filter_map(|q| if let Prim::Circle { r, piece: Piece::Shell | Piece::Head, .. } = q { Some(*r) } else { None }).collect();
        assert_eq!(rs.len(), 2, "{size:?}: the shell and its head in plan");
        assert!(rs[1] < rs[0], "{size:?}: the head circle is inside the shell");
    }
}

#[test]
fn must_show_beam() {
    for size in LOAD_SIZES {
        let e = build(&sized(LoadShape::Beam, View::Elevation, size, ""));
        let (lo, hi) = (
            pieces(&e, Piece::Outline).iter().map(Prim::min_y).fold(f64::MAX, f64::min),
            pieces(&e, Piece::Outline).iter().flat_map(Prim::points).map(|q| q.y).fold(f64::MIN, f64::max),
        );
        let flanges = pieces(&e, Piece::Flange);
        assert_eq!(flanges.len(), 2, "{size:?}: two flange lines");
        for f in &flanges {
            let Prim::Line { a, b, .. } = f else { panic!("{size:?}: a flange is not a line") };
            assert!((a.y - b.y).abs() < 1e-12, "{size:?}: a flange is not parallel to the outline");
            assert!(a.y > lo && a.y < hi, "{size:?}: a flange is outside the outline");
        }
        let p = build(&sized(LoadShape::Beam, View::Plan, size, ""));
        assert_eq!(count(&p, Piece::Web), 1, "{size:?}: the web in plan");
    }
}

#[test]
fn must_show_module() {
    for size in LOAD_SIZES {
        let e = build(&sized(LoadShape::Module, View::Elevation, size, ""));
        let mut columns: Vec<f64> = pieces(&e, Piece::FrameMember)
            .iter()
            .filter_map(|q| if let Prim::Line { a, b, .. } = q { ((a.x - b.x).abs() < 1e-12).then_some(a.x) } else { None })
            .collect();
        columns.sort_by(f64::total_cmp);
        columns.dedup_by(|a, b| (*a - *b).abs() < MM);
        assert!(columns.len() >= 3, "{size:?}: {} columns", columns.len());
        assert!((columns[0] + size.0 / 2.0).abs() < MM && (columns[columns.len() - 1] - size.0 / 2.0).abs() < MM, "{size:?}: no column at an end");
        let braces = pieces(&e, Piece::Brace);
        for bay in columns.windows(2) {
            let mid = (bay[0] + bay[1]) / 2.0;
            let braced = braces.iter().any(|q| {
                let (l, h) = x_range(std::slice::from_ref(q));
                l <= mid && h >= mid && h - l <= bay[1] - bay[0] + MM
            });
            assert!(braced, "{size:?}: the bay {bay:?} has no brace");
        }
    }
}

#[test]
fn must_show_box() {
    for size in LOAD_SIZES {
        for v in [View::Elevation, View::Plan] {
            let prims = build(&sized(LoadShape::Box, v, size, ""));
            assert_eq!(count(&prims, Piece::Outline), 1, "{size:?} {v:?}: the outline");
            let want = if v == View::Elevation { 2 } else { 4 };
            assert_eq!(count(&prims, Piece::Lug), want, "{size:?} {v:?}: lugs");
        }
    }
}

/// The top surface of an elevation load at `x`: the highest point of its drawing (lugs and text
/// left out) above `x`.
fn top_surface(prims: &[Prim], x: f64) -> f64 {
    let mut top = f64::MIN;
    for q in prims.iter().filter(|q| !matches!(q.piece(), Piece::Lug | Piece::Label)) {
        let pts = match q {
            Prim::Line { a, b, .. } => vec![*a, *b],
            Prim::Polyline { pts, closed, .. } => {
                let mut p = pts.clone();
                if *closed && let Some(f) = pts.first() {
                    p.push(*f);
                }
                p
            }
            Prim::Circle { .. } | Prim::Arc { .. } => {
                let o = outline(q);
                let mut fine = Vec::new();
                if let Prim::Arc { c, r, start, end, .. } = q {
                    fine.extend((0..=256).map(|i| *c + Vec2::from_angle(start + (end - start) * f64::from(i) / 256.0) * *r));
                } else {
                    fine.extend(o);
                }
                fine
            }
            Prim::Text { .. } => Vec::new(),
        };
        for seg in pts.windows(2) {
            let (a, b) = (seg[0], seg[1]);
            let (lo, hi) = (a.x.min(b.x), a.x.max(b.x));
            if x >= lo - 1e-9 && x <= hi + 1e-9 {
                let y = if (b.x - a.x).abs() < 1e-12 { a.y.max(b.y) } else { a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x) };
                top = top.max(y);
            }
        }
    }
    top
}

#[test]
fn pick_points_are_on_the_load_top() {
    for shape in LoadShape::ALL {
        for size in LOAD_SIZES {
            let e = sized(shape, View::Elevation, size, "");
            let picks = object_points(&e).map(|o| o.picks).unwrap_or_default();
            assert_eq!(picks.len(), 2, "{shape:?} {size:?}: two picks in elevation");
            let prims = build(&e);
            for p in &picks {
                let top = top_surface(&prims, p.x);
                assert!((p.y - top).abs() < MM, "{shape:?} {size:?}: pick {p:?} is not on the top ({top})");
            }
            let pl = sized(shape, View::Plan, size, "");
            let picks = object_points(&pl).map(|o| o.picks).unwrap_or_default();
            assert!(picks.len() == 2 || picks.len() == 4, "{shape:?} {size:?}: {} picks in plan", picks.len());
            let (lo, hi) = svg_bounds(&build(&pl));
            for p in &picks {
                assert!(p.x >= lo.x - MM && p.x <= hi.x + MM && p.y >= lo.y - MM && p.y <= hi.y + MM, "{shape:?} {size:?}: {p:?} outside");
            }
        }
    }
}

/// The box around every drawn primitive except lugs and text.
fn svg_bounds(prims: &[Prim]) -> (Vec2, Vec2) {
    prims
        .iter()
        .filter(|q| !matches!(q.piece(), Piece::Lug | Piece::Label))
        .map(extent)
        .fold((Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN)), |(a, b), (l, h)| {
            (Vec2::new(a.x.min(l.x), a.y.min(l.y)), Vec2::new(b.x.max(h.x), b.y.max(h.y)))
        })
}

#[test]
fn lugs_sit_on_the_pick_points() {
    for shape in LoadShape::ALL {
        for v in [View::Elevation, View::Plan] {
            for size in LOAD_SIZES {
                let p = sized(shape, v, size, "");
                let picks = object_points(&p).map(|o| o.picks).unwrap_or_default();
                let lugs: Vec<Vec2> = pieces(&build(&p), Piece::Lug).iter().flat_map(Prim::points).collect();
                assert_eq!(lugs.len(), picks.len(), "{shape:?} {v:?} {size:?}");
                for q in &picks {
                    assert!(lugs.iter().any(|l| near(*l, *q, 1e-9)), "{shape:?} {v:?} {size:?}: no lug at {q:?}");
                }
                if v == View::Elevation {
                    // A lug stands on the load: nothing of it below its pick point.
                    for l in pieces(&build(&p), Piece::Lug) {
                        assert!(outline(&l).iter().all(|q| q.y >= l.points()[0].y - 1e-9), "{shape:?} {size:?}: a lug hangs down");
                    }
                }
            }
        }
    }
}

#[test]
fn label_is_drawn_verbatim() {
    for label in ["12.5 t", "approx. 40 t incl. rigging", "١٢٫٥ ط", "1e400", "NaN", "-0", "40 000 kg"] {
        for shape in LoadShape::ALL {
            for v in [View::Elevation, View::Plan] {
                assert_eq!(texts(&build(&load(shape, v, label))), vec![label.to_string()], "{shape:?} {v:?}");
            }
        }
    }
}

#[test]
fn label_changes_only_the_text() {
    let arabic = "ط".repeat(200);
    for shape in LoadShape::ALL {
        for v in [View::Elevation, View::Plan] {
            let base = build(&load(shape, v, ""));
            let base_points = object_points(&load(shape, v, ""));
            let text_of = |label: &str| build(&load(shape, v, label)).into_iter().find(|q| matches!(q, Prim::Text { .. }));
            let place = |q: Option<Prim>| if let Some(Prim::Text { at, height, .. }) = q { Some((at, height)) } else { None };
            // Labels of one length are drawn in one place at one height, whatever they say.
            let three = place(text_of("abc"));
            assert!(three.is_some());
            for same in ["1 t", "9 t", "NaN", "1e4", "%%c", "١٢٣"] {
                assert_eq!(place(text_of(same)), three, "{shape:?} {v:?} {same:?}: placed by what it says");
            }
            assert_eq!(place(text_of("999 t")), place(text_of("abcde")), "{shape:?} {v:?}: placed by what it says");
            for label in ["1 t", "999 t", "NaN", "1e400", arabic.as_str()] {
                let with = build(&load(shape, v, label));
                let shapes: Vec<Prim> = with.iter().filter(|q| !matches!(q, Prim::Text { .. })).cloned().collect();
                assert_eq!(shapes, base, "{shape:?} {v:?} {label:?}: the label changed the drawing");
                assert_eq!(with.len(), base.len() + 1, "{shape:?} {v:?} {label:?}: one text added");
                assert_eq!(object_points(&load(shape, v, label)), base_points, "{shape:?} {v:?} {label:?}: the label moved a point");
            }
        }
    }
}

#[test]
fn resizing_moves_the_pick_points_with_the_load() {
    for shape in LoadShape::ALL {
        for v in [View::Elevation, View::Plan] {
            let picks = |size| object_points(&sized(shape, v, size, "")).map(|o| o.picks).unwrap_or_default();
            let spread = |ps: &[Vec2]| ps.iter().map(|q| q.x.abs()).fold(0.0, f64::max);
            let (short, long) = (picks((4.0, 2.0, 2.0)), picks((8.0, 2.0, 2.0)));
            assert_eq!(short.len(), long.len());
            assert!(spread(&long) > spread(&short) || shape == LoadShape::VesselVertical, "{shape:?} {v:?}: a longer load keeps its picks");
            if v == View::Elevation {
                let tall = picks((4.0, 2.0, 5.0));
                assert!(tall.iter().zip(&short).all(|(t, s)| t.y > s.y), "{shape:?}: a taller load keeps its picks low");
            }
            if shape == LoadShape::VesselVertical {
                let wide = picks((4.0, 4.0, 2.0));
                assert!(spread(&wide) > spread(&short), "{shape:?} {v:?}: a wider vessel keeps its picks");
            }
        }
    }
}

/// Whether the segment a-b enters the open box lo..hi.
fn crosses(a: Vec2, b: Vec2, lo: Vec2, hi: Vec2) -> bool {
    (0..=400).any(|i| {
        let q = a + (b - a) * (f64::from(i) / 400.0);
        q.x > lo.x + 1e-9 && q.x < hi.x - 1e-9 && q.y > lo.y + 1e-9 && q.y < hi.y - 1e-9
    })
}

#[test]
fn module_label_is_clear_of_members() {
    for size in LOAD_SIZES {
        for v in [View::Elevation, View::Plan] {
            let prims = build(&sized(LoadShape::Module, v, size, "123456789012"));
            let Some((lo, hi)) = prims.iter().find_map(Prim::text_box) else { panic!("{size:?}: no label") };
            for q in prims.iter().filter(|q| matches!(q.piece(), Piece::FrameMember | Piece::Brace)) {
                let mut pts = q.points();
                if let (Prim::Polyline { closed: true, .. }, Some(f)) = (q, pts.first().copied()) {
                    pts.push(f);
                }
                for seg in pts.windows(2) {
                    assert!(!crosses(seg[0], seg[1], lo, hi), "{size:?} {v:?}: {q:?} runs through the label");
                }
            }
        }
    }
}

#[test]
fn lugs_stand_inside_the_footprint_in_plan() {
    for shape in [LoadShape::Box, LoadShape::Module] {
        for size in LOAD_SIZES {
            let prims = build(&sized(shape, View::Plan, size, ""));
            let (lo, hi) = svg_bounds(&prims);
            for l in pieces(&prims, Piece::Lug) {
                assert!(outline(&l).iter().all(|q| q.x > lo.x && q.x < hi.x && q.y > lo.y && q.y < hi.y), "{shape:?} {size:?}: a lug hangs outside");
            }
        }
    }
}

#[test]
fn a_vertical_vessel_starts_tall() {
    let tall = LoadParams::for_shape(LoadShape::VesselVertical);
    assert!(tall.height_m >= 2.5 * tall.width_m, "{tall:?}: a vertical vessel starts squat");
    assert_eq!(tall.clone().clamped(), tall, "the tall default is out of range");
    for shape in LoadShape::ALL.into_iter().filter(|s| *s != LoadShape::VesselVertical) {
        assert_eq!(LoadParams::for_shape(shape), LoadParams { shape, ..LoadParams::default() }, "{shape:?}");
    }
}

// ---------- Task 5.2: rigging ----------

fn rig(kind: RiggingKind, v: View, edit: impl FnOnce(&mut RiggingParams)) -> LiftParams {
    let mut r = RiggingParams { kind, ..RiggingParams::default() };
    edit(&mut r);
    LiftParams { version: LIFT_VERSION, view: v, kind: LiftKind::Rigging(r) }
}

fn picks_of(p: &LiftParams) -> Vec<Vec2> {
    object_points(p).map(|o| o.picks).unwrap_or_default()
}

fn line_ends(q: &Prim) -> Option<(Vec2, Vec2)> {
    if let Prim::Line { a, b, .. } = q { Some((*a, *b)) } else { None }
}

const RIG_SIZES: [(f64, f64); 4] = [(4.0, 2.0), (6.0, 5.0), (2.0, 3.9), (10.0, 0.5)];

#[test]
fn must_show_sling_2_leg() {
    for (len, spread) in RIG_SIZES {
        for v in [View::Elevation, View::Plan] {
            let p = rig(RiggingKind::Sling2Leg, v, |r| {
                r.length_m = len;
                r.spread_m = spread;
            });
            let prims = build(&p);
            let link = pieces(&prims, Piece::MasterLink);
            assert_eq!(link.len(), 1, "{len} {spread} {v:?}: a master link");
            assert!(link.iter().flat_map(outline).all(|q| q.len() < 0.5), "{v:?}: the master link is not at the hook");
            // The hook holds the link by its top in elevation; seen from above it is round the hook.
            let pts: Vec<Vec2> = link.iter().flat_map(outline).collect();
            let held = match v {
                View::Elevation => pts.iter().any(|q| q.len() < MM),
                View::Plan => (pts.iter().fold(Vec2::ZERO, |a, q| a + *q) * (1.0 / pts.len().max(1) as f64)).len() < MM,
            };
            assert!(held, "{v:?}: the hook does not hold the master link");
            let picks = picks_of(&p);
            assert_eq!(picks.len(), 2, "{v:?}: two picks");
            let slings: Vec<(Vec2, Vec2)> = pieces(&prims, Piece::Sling).iter().filter_map(line_ends).collect();
            assert_eq!(slings.len(), 2, "{v:?}: two legs");
            for pk in &picks {
                // A leg comes down to the shackle on the pick, and the shackle's pin is on the pick.
                assert!(slings.iter().any(|(_, b)| (b.x - pk.x).abs() < MM && b.y >= pk.y - MM && b.y - pk.y < 0.5), "{v:?}: no leg to {pk:?}");
                assert!(
                    prims.iter().any(|q| q.piece() == Piece::Shackle
                        && x_range(std::slice::from_ref(q)).0 <= pk.x
                        && x_range(std::slice::from_ref(q)).1 >= pk.x),
                    "{v:?}: no shackle at {pk:?}"
                );
                if v == View::Elevation {
                    let pins: Vec<(Vec2, Vec2)> = pieces(&prims, Piece::ShacklePin).iter().filter_map(line_ends).collect();
                    assert!(pins.iter().any(|(a, b)| near((*a + *b) * 0.5, *pk, MM)), "{v:?}: no shackle pin on {pk:?}");
                }
            }
        }
    }
}

#[test]
fn four_leg_plan_reaches_four_corners() {
    let p = rig(RiggingKind::Sling4Leg, View::Plan, |r| {
        r.spread_m = 3.0;
        r.spread_width_m = Some(1.5);
    });
    let mut picks: Vec<(i64, i64)> = picks_of(&p).iter().map(|q| ((q.x * 1000.0).round() as i64, (q.y * 1000.0).round() as i64)).collect();
    picks.sort_unstable();
    assert_eq!(picks, vec![(-1500, -750), (-1500, 750), (1500, -750), (1500, 750)]);
    let legs: Vec<(Vec2, Vec2)> = pieces(&build(&p), Piece::Sling).iter().filter_map(line_ends).collect();
    assert_eq!(legs.len(), 4);
    for pk in picks_of(&p) {
        assert!(legs.iter().any(|(a, b)| a.len() < 0.5 && near(*b, pk, MM)), "no leg from the hook to {pk:?}");
    }
    // In elevation a four-leg sling shows its near pair.
    assert_eq!(picks_of(&rig(RiggingKind::Sling4Leg, View::Elevation, |_| {})).len(), 2);
    assert_eq!(count(&build(&rig(RiggingKind::Sling4Leg, View::Elevation, |_| {})), Piece::Sling), 2);
}

#[test]
fn spreader_beam_has_top_slings_beam_and_drops() {
    for (len, spread) in RIG_SIZES {
        let p = rig(RiggingKind::SpreaderBeam, View::Elevation, |r| {
            r.length_m = len;
            r.spread_m = spread;
            r.drop_m = Some(1.7);
        });
        let prims = build(&p);
        let beam = pieces(&prims, Piece::SpreaderBeam);
        assert_eq!(beam.len(), 1, "{len} {spread}: the beam");
        let (bl, bh) = x_range(&beam);
        let beam_low = beam.iter().map(Prim::min_y).fold(f64::MAX, f64::min);
        let tops: Vec<(Vec2, Vec2)> = pieces(&prims, Piece::Sling).iter().filter_map(line_ends).collect();
        assert_eq!(tops.len(), 2, "two top slings");
        for end in [bl, bh] {
            assert!(tops.iter().any(|(a, b)| a.len() < 0.5 && (b.x - end).abs() < MM), "{len} {spread}: no top sling to the beam end {end}");
        }
        assert_eq!(count(&prims, Piece::DropSling), 2);
        let picks = picks_of(&p);
        assert_eq!(picks.len(), 2);
        for pk in &picks {
            assert!((pk.x - bl).abs() < MM || (pk.x - bh).abs() < MM, "{pk:?} is not under a beam end");
            assert!((beam_low - pk.y - 1.7).abs() < MM, "{len} {spread}: {pk:?} is not 1.7 m under the beam ({beam_low})");
        }
    }
}

#[test]
fn lifting_beam_has_one_top_link() {
    for (len, spread) in RIG_SIZES {
        let p = rig(RiggingKind::LiftingBeam, View::Elevation, |r| {
            r.length_m = len;
            r.spread_m = spread;
        });
        let prims = build(&p);
        let links: Vec<(Vec2, Vec2)> = pieces(&prims, Piece::Sling).iter().filter_map(line_ends).collect();
        assert_eq!(links.len(), 1, "{len} {spread}: one link");
        let beam = pieces(&prims, Piece::LiftingBeam);
        assert_eq!(beam.len(), 1);
        let beam_top = beam.iter().flat_map(Prim::points).map(|q| q.y).fold(f64::MIN, f64::max);
        let (a, b) = links[0];
        assert!(
            a.len() < 0.5 && b.x.abs() < MM && (b.y - beam_top).abs() < 0.5,
            "{len} {spread}: the link {a:?}→{b:?} does not reach the beam centre"
        );
        assert_eq!(count(&prims, Piece::TopLug), 1);
        assert_eq!(count(&prims, Piece::BeamHook), 2);
        assert_eq!(count(&prims, Piece::DropSling), 2);
    }
}

#[test]
fn rigging_picks_match_its_spread() {
    for kind in [RiggingKind::Sling2Leg, RiggingKind::Sling4Leg, RiggingKind::SpreaderBeam, RiggingKind::LiftingBeam] {
        for v in [View::Elevation, View::Plan] {
            for (len, spread) in RIG_SIZES {
                let p = rig(kind, v, |r| {
                    r.length_m = len;
                    r.spread_m = spread;
                });
                let picks = picks_of(&p);
                let (lo, hi) = picks.iter().fold((f64::MAX, f64::MIN), |(l, h), q| (l.min(q.x), h.max(q.x)));
                assert!((hi - lo - spread).abs() < MM, "{kind:?} {v:?} {len} {spread}: picks {picks:?}");
                // What hangs from it hangs from the centre of its picks; it hangs from its top.
                let o = object_points(&p).unwrap_or_else(|| panic!("no points"));
                let mean = picks.iter().fold(Vec2::ZERO, |a, q| a + *q) * (1.0 / picks.len() as f64);
                assert!(near(o.bottom, mean, 1e-9) && o.top.len() < 1e-12, "{kind:?} {v:?}: {o:?}");
                // Every pick is below the hook in elevation.
                if v == View::Elevation {
                    assert!(picks.iter().all(|q| q.y < 0.0), "{kind:?}: a pick above the hook");
                }
            }
        }
    }
}

#[test]
fn rigging_saved_without_new_fields_redraws_as_before() {
    let old: RiggingParams = serde_json::from_str(r#"{"kind":"sling4Leg","lengthM":4.0,"spreadM":2.5}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!((old.spread_width_m, old.drop_m), (None, None));
    let p = LiftParams { version: LIFT_VERSION, view: View::Plan, kind: LiftKind::Rigging(old) };
    let picks = picks_of(&p);
    let (xs, ys) = picks.iter().fold((0.0f64, 0.0f64), |(x, y), q| (x.max(q.x.abs()), y.max(q.y.abs())));
    assert!((xs - ys).abs() < 1e-9 && (xs - 1.25).abs() < 1e-9, "a Phase 3 four-leg sling is square in plan: {picks:?}");
}

#[test]
fn shackle_is_a_bow_and_pin_sized_by_its_length() {
    let h = |len: f64| {
        let prims = build(&rig(RiggingKind::Shackle, View::Elevation, |r| r.length_m = len));
        assert!(count(&prims, Piece::Shackle) >= 1 && count(&prims, Piece::ShacklePin) == 1, "{len}: bow and pin");
        let top = prims.iter().flat_map(outline).map(|q| q.y).fold(f64::MIN, f64::max);
        let low = prims.iter().flat_map(outline).map(|q| q.y).fold(f64::MAX, f64::min);
        assert!(top.abs() < 1e-9, "{len}: the hook does not hold its bow");
        top - low
    };
    assert!(h(0.2) > h(0.1), "a longer shackle is not larger");
    assert!(h(500.0) <= 1.0, "a shackle grows without bound");
}

#[test]
fn rigging_for_picks_meets_the_load_picks() {
    let key = |ps: &[Vec2], c: Vec2| {
        let mut k: Vec<(i64, i64)> = ps.iter().map(|q| (((q.x - c.x) * 1000.0).round() as i64, ((q.y - c.y) * 1000.0).round() as i64)).collect();
        k.sort_unstable();
        k
    };
    for shape in LoadShape::ALL {
        for size in LOAD_SIZES {
            for (kind, v) in [
                (RiggingKind::Sling2Leg, View::Elevation),
                (RiggingKind::Sling4Leg, View::Elevation),
                (RiggingKind::SpreaderBeam, View::Elevation),
                (RiggingKind::LiftingBeam, View::Elevation),
                (RiggingKind::Sling4Leg, View::Plan),
            ] {
                let load = sized(shape, v, size, "");
                let lp = picks_of(&load);
                if v == View::Plan && lp.len() != 4 {
                    continue;
                }
                let r = crate::rigging_for_picks(kind, v, &lp, None).unwrap_or_else(|| panic!("{shape:?} {kind:?}: no rigging"));
                let rp = LiftParams { version: LIFT_VERSION, view: v, kind: LiftKind::Rigging(r) };
                let o = object_points(&rp).unwrap_or_else(|| panic!("no points"));
                let lc = lp.iter().fold(Vec2::ZERO, |a, q| a + *q) * (1.0 / lp.len() as f64);
                assert_eq!(key(&o.picks, o.bottom), key(&lp, lc), "{shape:?} {size:?} {kind:?} {v:?}: the rigging's picks miss the load's");
                // Slings left to their default stand at the default angle to the horizontal.
                if matches!(kind, RiggingKind::Sling2Leg | RiggingKind::Sling4Leg) && v == View::Elevation && r.spread_m > 0.2 {
                    let legs: Vec<(Vec2, Vec2)> = pieces(&build(&rp), Piece::Sling).iter().filter_map(line_ends).collect();
                    for (a, b) in legs {
                        let angle = ((a.y - b.y).abs()).atan2((a.x - b.x).abs()).to_degrees();
                        assert!((angle - crate::RIG_DEFAULT_LEG_ANGLE_DEG).abs() < 0.01, "{shape:?} {kind:?}: a leg at {angle}°");
                    }
                }
            }
        }
    }
    assert!(crate::rigging_for_picks(RiggingKind::Shackle, View::Elevation, &[Vec2::ZERO], None).is_none());
    assert!(crate::rigging_for_picks(RiggingKind::Sling2Leg, View::Elevation, &[], None).is_none());
    assert!(crate::rigging_for_picks(RiggingKind::Sling2Leg, View::Elevation, &[Vec2::new(f64::NAN, 0.0)], None).is_none());
}

// ---------- Task 5.3: site objects ----------

fn site_obj(kind: SiteKind, v: View, (w, h): (f64, f64), depth: Option<f64>) -> LiftParams {
    LiftParams { version: LIFT_VERSION, view: v, kind: LiftKind::Site(SiteParams { kind, width_m: w, height_m: h, depth_m: depth }) }
}

fn lines(prims: &[Prim], piece: Piece) -> Vec<(Vec2, Vec2)> {
    pieces(prims, piece).iter().filter_map(line_ends).collect()
}

#[test]
fn must_show_building() {
    use super::defaults::{SITE_FLOOR_H, SITE_PARAPET_H};
    for (w, h) in [(10.0, 6.0), (30.0, 10.0), (8.0, 20.5)] {
        let e = build(&site_obj(SiteKind::Building, View::Elevation, (w, h), None));
        // The height is the building's top, parapet included.
        let top = e.iter().flat_map(outline).map(|q| q.y).fold(f64::MIN, f64::max);
        assert!((top - h).abs() < 1e-9, "{w} {h}: the building's top is at {top}");
        let roof = lines(&e, Piece::Roof);
        assert_eq!(roof.len(), 1, "{w} {h}: the roof line under the parapet");
        let roof_y = roof[0].0.y;
        assert!(roof_y < h && roof_y > h - 1.0, "{w} {h}: no parapet above the roof ({roof_y})");
        let floors = lines(&e, Piece::Floor);
        assert!(floors.iter().all(|(a, b)| (a.y - b.y).abs() < 1e-12 && a.y > 0.0 && a.y < roof_y), "{w} {h}: a floor line above the roof");
        assert_eq!(floors.len(), ((h - SITE_PARAPET_H) / SITE_FLOOR_H).floor() as usize, "{w} {h}: floors");
        let p = build(&site_obj(SiteKind::Building, View::Plan, (w, h), Some(12.0)));
        let (ol, oh) = svg_bounds(&pieces(&p, Piece::Outline));
        let (wl, wh) = svg_bounds(&pieces(&p, Piece::Wall));
        assert!(wl.x > ol.x && wl.y > ol.y && wh.x < oh.x && wh.y < oh.y, "{w} {h}: the inner wall line is not inside the outline");
    }
}

#[test]
fn must_show_pipe_rack() {
    let count = |w: f64| lines(&build(&site_obj(SiteKind::PipeRack, View::Elevation, (w, 8.0), None)), Piece::Bent).len();
    assert!(count(40.0) > count(10.0), "more bents on a longer rack");
    assert!(count(10.0) >= 2, "a rack stands on a bent at each end");
    for (w, h) in [(10.0, 8.0), (40.0, 12.5), (6.0, 3.0)] {
        let e = build(&site_obj(SiteKind::PipeRack, View::Elevation, (w, h), None));
        let tiers = lines(&e, Piece::Tier);
        assert!(!tiers.is_empty(), "{w} {h}: no tiers");
        assert!(tiers.iter().all(|(a, b)| a.y <= h + 1e-9 && b.y <= h + 1e-9 && a.y > 0.0), "{w} {h}: a tier above the rack");
        let p = build(&site_obj(SiteKind::PipeRack, View::Plan, (w, h), Some(5.0)));
        assert_eq!(lines(&p, Piece::Bent).len(), lines(&e, Piece::Bent).len(), "{w} {h}: the bents in plan are the bents in elevation");
        let edges = lines(&p, Piece::Outline);
        assert_eq!(edges.len(), 2);
        assert!(((edges[0].0.y - edges[1].0.y).abs() - 5.0).abs() < MM, "the rack's edges are not its depth apart");
    }
}

#[test]
fn must_show_tank() {
    for (w, h) in [(10.0, 6.0), (30.0, 15.0)] {
        let e = build(&site_obj(SiteKind::Tank, View::Elevation, (w, h), None));
        let shell_top = pieces(&e, Piece::Wall).iter().flat_map(Prim::points).map(|q| q.y).fold(f64::MIN, f64::max);
        let roof = pieces(&e, Piece::Roof);
        assert!(!roof.is_empty() && roof.iter().all(|q| q.min_y() >= shell_top - MM), "{w}: the roof is not on the shell");
        assert!(roof.iter().flat_map(Prim::points).any(|q| q.y > shell_top + MM), "{w}: the roof is flat");
        let p = build(&site_obj(SiteKind::Tank, View::Plan, (w, h), None));
        assert!(p.iter().any(|q| matches!(q, Prim::Circle { r, .. } if (*r - w / 2.0).abs() < MM)), "{w}: the tank's circle");
        assert!(!pieces(&p, Piece::Roof).is_empty(), "{w}: the roof's centre mark");
    }
}

#[test]
fn must_show_fence() {
    use super::defaults::SITE_POST_SPACING;
    for w in [10.0, 7.3, 2.0, 50.0] {
        let e = build(&site_obj(SiteKind::Fence, View::Elevation, (w, 2.0), None));
        let mut xs: Vec<f64> = lines(&e, Piece::Post).iter().map(|(a, _)| a.x).collect();
        xs.sort_by(f64::total_cmp);
        assert!(xs.len() >= 2, "{w}: posts");
        assert!((xs[0] + w / 2.0).abs() < MM && (xs[xs.len() - 1] - w / 2.0).abs() < MM, "{w}: no post at an end");
        let gaps: Vec<f64> = xs.windows(2).map(|p| p[1] - p[0]).collect();
        assert!(gaps.iter().all(|g| (g - gaps[0]).abs() < MM && *g <= SITE_POST_SPACING + MM), "{w}: posts not even: {gaps:?}");
        assert_eq!(lines(&e, Piece::Rail).len(), 2, "{w}: a top and a bottom rail");
        let p = build(&site_obj(SiteKind::Fence, View::Plan, (w, 2.0), None));
        assert_eq!(lines(&p, Piece::Post).len(), xs.len(), "{w}: a tick at each post in plan");
    }
}

#[test]
fn must_show_road() {
    let e1 = build(&site_obj(SiteKind::Road, View::Elevation, (40.0, 2.0), None));
    let e2 = build(&site_obj(SiteKind::Road, View::Elevation, (40.0, 9.0), None));
    assert_eq!(e1, e2, "a road's height changes its elevation");
    for depth in [7.0, 12.0] {
        let p = build(&site_obj(SiteKind::Road, View::Plan, (40.0, 2.0), Some(depth)));
        let edges = lines(&p, Piece::RoadEdge);
        assert_eq!(edges.len(), 2);
        for (a, b) in &edges {
            assert!((a.y - b.y).abs() < 1e-12, "an edge is not straight along the road");
        }
        assert!(((edges[0].0.y - edges[1].0.y).abs() - depth).abs() < MM, "the edges are not the depth apart");
        let centre = lines(&p, Piece::CentreLine);
        assert!(centre.len() > 1, "the centre line is not dashed");
        let (lo, hi) = (edges[0].0.y.min(edges[1].0.y), edges[0].0.y.max(edges[1].0.y));
        assert!(centre.iter().all(|(a, b)| a.y > lo && a.y < hi && b.y > lo && b.y < hi), "the centre line is not between the edges");
    }
}

#[test]
fn must_show_ground_line() {
    for v in [View::Elevation, View::Plan] {
        for w in [10.0, 3.0] {
            let p = build(&site_obj(SiteKind::GroundLine, v, (w, 2.0), None));
            let hatch = lines(&p, Piece::GroundHatch);
            assert!(!hatch.is_empty(), "{v:?} {w}: no hatch");
            for (a, b) in hatch {
                assert!(a.y <= 1e-9 && b.y <= 1e-9 && a.y.min(b.y) < 0.0, "{v:?} {w}: hatch above the line");
                assert!(
                    a.x >= -w / 2.0 - 1e-9 && b.x >= -w / 2.0 - 1e-9 && a.x <= w / 2.0 + 1e-9 && b.x <= w / 2.0 + 1e-9,
                    "{v:?} {w}: hatch past the ends"
                );
            }
        }
    }
}

fn across(p: &LiftParams) -> f64 {
    let (lo, hi) = svg_bounds(&build(p));
    hi.y - lo.y
}

#[test]
fn plan_footprint_uses_depth() {
    for kind in [SiteKind::Building, SiteKind::PipeRack, SiteKind::Road] {
        let p = site_obj(kind, View::Plan, (30.0, 12.0), Some(20.0));
        assert!((across(&p) - 20.0).abs() < 0.5, "{kind:?}: plan extent {}", across(&p));
    }
}

#[test]
fn site_saved_without_depth_redraws_as_before() {
    let old: SiteParams = serde_json::from_str(r#"{"kind":"building","widthM":30.0,"heightM":12.0}"#).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(old.depth_m, None);
    let p = LiftParams { version: LIFT_VERSION, view: View::Plan, kind: LiftKind::Site(old) };
    assert!((across(&p) - 12.0).abs() < 1e-9, "a Phase 3 building's plan depth is its height: {}", across(&p));
}

#[test]
fn a_lifting_beam_starts_with_a_short_link() {
    let beam = RiggingParams::for_kind(RiggingKind::LiftingBeam);
    let sling = RiggingParams::for_kind(RiggingKind::Sling2Leg);
    assert!(beam.length_m < sling.length_m, "a lifting beam's link is as long as a sling's legs");
    assert_eq!(beam.clamped(), beam);
    for kind in RiggingKind::ALL.into_iter().filter(|k| *k != RiggingKind::LiftingBeam) {
        assert_eq!(RiggingParams::for_kind(kind), RiggingParams { kind, ..RiggingParams::default() }, "{kind:?}");
    }
}

#[test]
fn a_leg_shorter_than_its_reach_is_reported() {
    let short = RiggingParams { length_m: 0.5, spread_m: 4.0, ..RiggingParams::default() };
    assert!(crate::short_legs(&short, View::Elevation).is_some());
    let ok = RiggingParams { length_m: 3.0, spread_m: 4.0, ..RiggingParams::default() };
    assert!(crate::short_legs(&ok, View::Elevation).is_none());
    // Only the elevation draws a leg's drop, so only there is a short leg drawn flat: a plan
    // draws every leg from the hook to its pick whatever its length, and says nothing.
    for kind in [RiggingKind::Sling2Leg, RiggingKind::Sling4Leg, RiggingKind::SpreaderBeam] {
        assert!(crate::short_legs(&RiggingParams { kind, ..short }, View::Plan).is_none(), "{kind:?}: a plan reported a short leg");
        assert!(crate::short_legs(&RiggingParams { kind, ..short }, View::Elevation).is_some(), "{kind:?}");
    }
    for kind in [RiggingKind::Shackle, RiggingKind::LiftingBeam] {
        assert!(crate::short_legs(&RiggingParams { kind, ..short }, View::Elevation).is_none(), "{kind:?} has no legs to report");
    }
}

/// The straight segments a primitive draws (a polyline's edges, closing it when closed).
fn segments(p: &Prim) -> Vec<(Vec2, Vec2)> {
    match p {
        Prim::Line { a, b, .. } => vec![(*a, *b)],
        Prim::Polyline { pts, closed, .. } => {
            let mut s: Vec<(Vec2, Vec2)> = pts.windows(2).map(|w| (w[0], w[1])).collect();
            if *closed && pts.len() > 2 {
                s.push((pts[pts.len() - 1], pts[0]));
            }
            s
        }
        _ => Vec::new(),
    }
}

/// Where segments `a`–`b` and `c`–`d` cross (strictly inside both).
fn crossing(a: Vec2, b: Vec2, c: Vec2, d: Vec2) -> Option<Vec2> {
    let (r, s) = (b - a, d - c);
    let den = r.x * s.y - r.y * s.x;
    if den.abs() < 1e-12 {
        return None;
    }
    let q = c - a;
    let (u, v) = ((q.x * s.y - q.y * s.x) / den, (q.x * r.y - q.y * r.x) / den);
    (u > 1e-9 && u < 1.0 - 1e-9 && v > 1e-9 && v < 1.0 - 1e-9).then(|| a + r * u)
}

/// At every angle up to its steepest (88° for the types the ERP solves) a boom does not draw
/// through what stands in its own plane: beyond its foot, no boom line crosses a line of the
/// A-frame, nor (from 45° up) an edge of the house or the counterweight. (The operator's cab and the
/// carrier's driver cab sit beside the boom, so in elevation the boom passes in front of them at
/// every angle, as in any side view.)
/// The length of boom from its pivot that sits in the house, metres.
const FOOT_M: f64 = 1.5;

#[test]
fn a_boom_at_its_steepest_does_not_cross_its_own_crane() {
    use Piece::*;
    for t in CraneType::ALL {
        let max = crate::limits::limits(t).boom_angle.max;
        let mut angles: Vec<f64> = (0..).map(|i| f64::from(i) * 10.0).take_while(|a| *a < max).collect();
        angles.push(max);
        for ang in angles {
            for slew in [0.0, 180.0] {
                let p = crane(t, View::Elevation, |c| {
                    c.slew_deg = slew;
                    c.boom.angle_deg = ang;
                })
                .clamped();
                let a = anchors(&p);
                let prims = build(&p);
                let bodies: Vec<(Piece, (Vec2, Vec2))> = prims
                    .iter()
                    // The A-frame at every angle; the house and the counterweight once the boom is up
                    // (a boom lowered to the horizontal rests over the house front, as it does on the
                    // real crane).
                    .filter(|q| q.piece() == AFrame || (ang >= 45.0 && matches!(q.piece(), House | Slab | CarbodyWeight)))
                    .flat_map(|q| segments(q).into_iter().map(move |s| (q.piece(), s)))
                    .collect();
                for q in prims.iter().filter(|q| matches!(q.piece(), BoomSection | Chord | Lacing | BoomHead)) {
                    for (b0, b1) in segments(q) {
                        for (piece, (c0, c1)) in &bodies {
                            if let Some(x) = crossing(b0, b1, *c0, *c1) {
                                // The foot is pinned in the house by design (its first 1.5 m); beyond it
                                // the boom stands clear.
                                assert!(
                                    x.dist(a.boom_pivot) <= FOOT_M,
                                    "{t:?} at {ang}° slew {slew}: the boom ({:?}) crosses the {piece:?} at {x:?} (foot {:?})",
                                    q.piece(),
                                    a.boom_pivot
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
