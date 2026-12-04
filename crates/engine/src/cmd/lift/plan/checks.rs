//! The geometry checks of a drawn lift plan: what the drawing has against what the file says and
//! against itself. Every check is a warning that names the numbers; none moves anything.
//!
//! The measuring is done here on the drawn objects (their anchors, outlines and positions); the
//! comparing is `cadcraft_liftplan::checks`. A figure is never read: the inputs are lengths,
//! angles and positions the file gives as numbers and what the drawing made of them.

use cadcraft_doc::lift::{LiftKind, LiftParams, Piece, Prim, SiteKind, View, anchors, build, object_limits, object_points, short_legs};
use cadcraft_geom::Vec2;
use cadcraft_liftplan::SiteObject;
use cadcraft_liftplan::checks::check_model;
use cadcraft_liftplan::checks::{Check, Footprint, LENGTH_TOLERANCE_M, LENGTH_TOLERANCE_REL, Member, clearance_over, lengths_differ};
use serde_json::Value;

use super::super::WorldFrame;
use super::draw::{Ctx, R, fail};

/// Half the width of an outrigger jack, metres: a jack this close to a tyre's edge touches it.
const JACK_HALF_W: f64 = 0.18;

/// The box a site object takes: its footprint and height; `None` for flat things (a road, a
/// ground line) that nothing can clash with.
fn site_box(o: &SiteObject) -> Option<(Footprint, f64)> {
    let across = match o.kind {
        SiteKind::Road | SiteKind::GroundLine => return None,
        SiteKind::Fence => 0.3,
        SiteKind::Tank => o.width_m,
        _ => o.depth_m.or(o.height_m).unwrap_or(object_limits().site_height.def),
    };
    let height = o.height_m.unwrap_or(object_limits().site_height.def);
    Some((Footprint { centre: o.at, along_m: o.width_m, across_m: across, rotation_deg: o.rotation_deg.unwrap_or(0.0) }, height))
}

fn rotated(v: Vec2, deg: f64) -> Vec2 {
    v.rotate(deg.to_radians())
}

impl Ctx<'_> {
    fn metres(&self, p: [f64; 2]) -> [f64; 2] {
        [p[0] / self.k, p[1] / self.k]
    }

    fn handle_in(&self, list: &[Value], stage: &str, view: &str, crane: Option<&str>, load: &str) -> Option<cadcraft_doc::Handle> {
        list.iter()
            .find(|e| e["stage"] == stage && e["view"] == view && e["load"] == load && crane.is_none_or(|c| e["crane"] == c))
            .and_then(|e| e["handle"].as_str())
            .and_then(cadcraft_doc::Handle::parse_hex)
    }

    /// Every geometry check of the plan as drawn.
    pub(super) fn geometry_checks(&mut self) -> R<()> {
        let plan = self.plan;
        let mut found: Vec<Check> = check_model(plan);
        let boxes: Vec<(usize, (Footprint, f64))> =
            plan.site.iter().flat_map(|s| s.objects.iter().enumerate()).filter_map(|(i, o)| site_box(o).map(|b| (i, b))).collect();
        let mut wheel_done: Vec<String> = Vec::new();
        for (j, stage) in plan.stages.iter().enumerate() {
            for (m, sc) in stage.cranes.iter().enumerate() {
                let Some(crane) = plan.cranes.iter().find(|c| c.id == sc.crane) else { continue };
                let ptr = format!("/stages/{j}/cranes/{m}");
                let pair = self.cranes.get(&crane.id).and_then(|s| s.get(&stage.id)).copied();
                let (elev, planh) = pair.unwrap_or((None, None));
                let d = self.s.doc().map_err(|e| fail("draw_failed", &ptr, e))?;
                let pos = crane.position.at;
                let heading = crane.position.heading_deg.unwrap_or(0.0);
                let site = |v: Vec2| -> [f64; 2] {
                    let r = rotated(v, heading);
                    [pos[0] + r.x, pos[1] + r.y]
                };
                // The boom and jib against the site objects.
                let drawn_crane = planh.filter(|_| elev.or(planh).is_some()).and_then(|h| d.lift_of(h).cloned());
                {
                    if let Some(pp) = drawn_crane {
                        let mut ep = pp.clone();
                        ep.view = View::Elevation;
                        let (pa, ea) = (anchors(&pp), anchors(&ep));
                        let boom =
                            Member { from: site(pa.boom_pivot), to: site(pa.boom_tip), from_height_m: ea.boom_pivot.y, to_height_m: ea.boom_tip.y };
                        let jib = Member { from: site(pa.boom_tip), to: site(pa.jib_tip), from_height_m: ea.boom_tip.y, to_height_m: ea.jib_tip.y };
                        for (i, (fp, height)) in &boxes {
                            for (what, member) in [("boom", boom), ("jib", jib)] {
                                if let Some((clearance, at)) = clearance_over(&member, fp, *height)
                                    && clearance < 0.0
                                {
                                    let name = plan.site.as_ref().and_then(|s| s.objects.get(*i)).map(|o| o.id.clone()).unwrap_or_default();
                                    found.push(
                                        Check::new(
                                            "boom_clashes_with_site_object",
                                            format!("/site/objects/{i}"),
                                            format!(
                                                "the {what} of crane \"{}\" in stage \"{}\" passes through site object \"{name}\": over it the {what} is {:.2} m below the top of the object ({:.2} m high)",
                                                crane.id, stage.id, -clearance, height
                                            ),
                                        )
                                        .of(&crane.id, &stage.id)
                                        .at(at)
                                        .numbers(*height, height + clearance),
                                    );
                                    break;
                                }
                            }
                        }
                    }
                }
                // The load: under the hook it was meant for, clear of the site, above the ground.
                if let Some(load_id) = sc.load.as_deref() {
                    let plan_load = self.handle_in(&self.loads, &stage.id, "plan", None, load_id);
                    let elev_load = self.handle_in(&self.loads, &stage.id, "elevation", Some(&crane.id), load_id);
                    let load_file = plan.loads.iter().find(|l| l.id == load_id);
                    if let (Some(at), Some(h)) = (sc.load_at, planh) {
                        let hook = self.hook_world(h, &ptr)?;
                        let hook = self.metres(hook);
                        let dist = ((hook[0] - at[0]).powi(2) + (hook[1] - at[1]).powi(2)).sqrt();
                        if lengths_differ(0.0, dist) {
                            found.push(
                                Check::new(
                                    "load_not_under_hook",
                                    format!("{ptr}/loadAt"),
                                    format!("the load is expected at ({:.2}, {:.2}) m but crane \"{}\" holds it {dist:.2} m from there; it is drawn on the hook", at[0], at[1], crane.id),
                                )
                                .of(&crane.id, &stage.id)
                                .at(at)
                                .numbers(0.0, dist),
                            );
                        }
                    }
                    let d = self.s.doc().map_err(|e| fail("draw_failed", &ptr, e))?;
                    let bottom = elev_load.and_then(|h| WorldFrame::of(d, h)).map(|f| f.origin.y / self.k);
                    if let Some(z) = bottom
                        && z < -LENGTH_TOLERANCE_M
                    {
                        found.push(
                            Check::new(
                                "load_below_ground",
                                format!("{ptr}/pose"),
                                format!("the load hangs {:.2} m below the ground in crane \"{}\"'s stage \"{}\"", -z, crane.id, stage.id),
                            )
                            .of(&crane.id, &stage.id)
                            .at(pos)
                            .numbers(0.0, z),
                        );
                    }
                    if let (Some(h), Some(l)) = (plan_load, load_file)
                        && let Some(f) = WorldFrame::of(d, h)
                    {
                        let centre = self.metres([f.origin.x, f.origin.y]);
                        let fp = Footprint { centre, along_m: l.length_m, across_m: l.width_m, rotation_deg: f.rotation.to_degrees() };
                        for (i, (sfp, height)) in &boxes {
                            let low = bottom.unwrap_or(0.0);
                            if fp.overlaps(sfp) && low < *height {
                                found.push(
                                    Check::new(
                                        "load_clashes_with_site_object",
                                        format!("/site/objects/{i}"),
                                        format!("the load \"{load_id}\" held by crane \"{}\" in stage \"{}\" is over site object {i}: its underside is {low:.2} m up and the object is {height:.2} m high", crane.id, stage.id),
                                    )
                                    .of(&crane.id, &stage.id)
                                    .at(centre)
                                    .numbers(*height, low),
                                );
                            }
                        }
                    }
                }
                // Outrigger pads over a wheel (once per crane).
                if !wheel_done.contains(&crane.id) {
                    let d = self.s.doc().map_err(|e| fail("draw_failed", &ptr, e))?;
                    if let Some(p) = elev.or(planh).and_then(|h| d.lift_of(h)).cloned() {
                        wheel_done.push(crane.id.clone());
                        if let Some(c) = pad_over_wheel(&p) {
                            let ci = plan.cranes.iter().position(|x| x.id == crane.id).unwrap_or(0);
                            found.push(
                                Check::new(
                                    "outrigger_station_over_wheel",
                                    format!("/cranes/{ci}/dims"),
                                    format!(
                                        "crane \"{}\": an outrigger pad stands {:.2} m along from the slew centre, over a wheel at {:.2} m; the outriggers are drawn where the dimensions put them",
                                        crane.id, c.0, c.1
                                    ),
                                )
                                .at(pos)
                                .numbers(c.1, c.0),
                            );
                        }
                    }
                }
            }
        }
        // Tandem: every further crane holding a load should have its hook over a pick point.
        for (j, stage) in plan.stages.iter().enumerate() {
            let mut seen: Vec<&str> = Vec::new();
            for (m, sc) in stage.cranes.iter().enumerate() {
                let Some(load_id) = sc.load.as_deref() else { continue };
                if !seen.contains(&load_id) {
                    seen.push(load_id);
                    continue;
                }
                let ptr = format!("/stages/{j}/cranes/{m}");
                let Some(crane) = plan.cranes.iter().find(|c| c.id == sc.crane) else { continue };
                let (Some(load_h), Some(crane_h)) = (
                    self.handle_in(&self.loads, &stage.id, "plan", None, load_id),
                    self.cranes.get(&crane.id).and_then(|s| s.get(&stage.id)).and_then(|(_, p)| *p),
                ) else {
                    continue;
                };
                let d = self.s.doc().map_err(|e| fail("draw_failed", &ptr, e))?;
                let Some(lp) = d.lift_of(load_h).cloned() else { continue };
                let (Some(frame), Some(points)) = (WorldFrame::of(d, load_h), object_points(&lp)) else { continue };
                let radius = d.lift_of(crane_h).map_or(0.0, |p| anchors(p).radius_m);
                let hook = {
                    let hk = self.hook_world(crane_h, &ptr)?;
                    self.metres(hk)
                };
                let picks: Vec<[f64; 2]> = points
                    .picks
                    .iter()
                    .map(|q| {
                        let w = frame.to_world(*q);
                        self.metres([w.x, w.y])
                    })
                    .collect();
                let nearest = picks.iter().map(|p| ((hook[0] - p[0]).powi(2) + (hook[1] - p[1]).powi(2)).sqrt()).fold(f64::INFINITY, f64::min);
                if nearest.is_finite() && nearest > LENGTH_TOLERANCE_M.max(LENGTH_TOLERANCE_REL * radius) {
                    found.push(
                        Check::new(
                            "tandem_hooks_not_over_picks",
                            format!("{ptr}/pose"),
                            format!("crane \"{}\"'s hook is {nearest:.2} m from the nearest pick point of load \"{load_id}\" in stage \"{}\"; its rigging hangs from its own hook and is not moved to the load", crane.id, stage.id),
                        )
                        .of(&crane.id, &stage.id)
                        .at(hook)
                        .numbers(0.0, nearest),
                    );
                }
            }
        }
        // Rigging whose legs cannot reach the picks, once per rigging of the file.
        let mut reported: Vec<usize> = Vec::new();
        for r in &self.rigging {
            let (Some(h), Some(c), Some(l)) =
                (r["handle"].as_str().and_then(cadcraft_doc::Handle::parse_hex), r["crane"].as_str(), r["load"].as_str())
            else {
                continue;
            };
            let Some(ri) = plan.rigging.iter().position(|x| x.crane == c && x.load == l) else { continue };
            if reported.contains(&ri) {
                continue;
            }
            let Ok(d) = self.s.doc() else { continue };
            if let Some(LiftParams { kind: LiftKind::Rigging(rp), view, .. }) = d.lift_of(h)
                && let Some((leg, reach)) = short_legs(rp, *view)
            {
                reported.push(ri);
                found.push(
                    Check::new("rigging_legs_too_short", format!("/rigging/{ri}"), format!("the legs of rigging \"{}\" are {leg:.2} m and must reach {reach:.2} m out to the picks; they are drawn flat, longer than they are", plan.rigging.get(ri).map_or("", |x| x.id.as_str())))
                        .numbers(reach, leg),
                );
            }
        }
        self.checks.extend(found);
        Ok(())
    }
}

/// The first outrigger pad of crane `p` (elevation) standing over a wheel: (the pad's x, the
/// wheel's x); `None` when none does or the crane has no pads on the ground.
fn pad_over_wheel(p: &LiftParams) -> Option<(f64, f64)> {
    let mut e = p.clone();
    e.view = View::Elevation;
    let prims = build(&e);
    let wheels: Vec<(f64, f64)> = prims
        .iter()
        .filter_map(|q| match q {
            Prim::Circle { c, r, piece: Piece::Wheel, .. } => Some((c.x, *r)),
            _ => None,
        })
        .collect();
    for q in &prims {
        if let Prim::Polyline { pts, piece: Piece::OutriggerPad, .. } = q {
            let n = pts.len().max(1) as f64;
            let x = pts.iter().map(|v| v.x).sum::<f64>() / n;
            if let Some(w) = wheels.iter().find(|(wx, r)| (x - wx).abs() < r + JACK_HALF_W) {
                return Some((x, w.0));
            }
        }
    }
    None
}
