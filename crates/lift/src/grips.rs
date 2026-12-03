//! Lift object grips: where a crane's handles sit, what dragging one to a point does to the
//! parameters, and the boom angle that gives an asked radius.
//!
//! Everything here is arithmetic on [`LiftParams`]: metres and degrees in the lift object's own
//! frame, the one [`anchors`] reports in. Every result is clamped, and no input can make it
//! fail: a cursor at a non-finite position changes nothing.

use cadcraft_geom::Vec2;
use serde::{Deserialize, Serialize};

use crate::limits::limits;
use crate::params::{CraneParams, LiftKind, LiftParams, View};
use crate::recipe::{Pose, anchors, faces_rear};

/// Which handle of a crane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum GripId {
    Slew,
    BoomAngle,
    BoomLength,
    JibOffset,
    HookDrop,
    /// The trolley on a tower or mobile tower jib (serde "trolley").
    Trolley,
}

/// How a grip is drawn, so its kind does not rest on colour alone.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum GripShape {
    Round,
    Square,
    Arrow { dir: Vec2 },
    Turn,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LiftGrip {
    pub id: GripId,
    pub at: Vec2,
    pub shape: GripShape,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragMods {
    /// The boom tip changes the boom angle only, keeping its length.
    pub angle_only: bool,
}

/// The radii a crane can reach by changing its boom angle alone, returned when an asked radius
/// is refused.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    pub min_m: f64,
    pub max_m: f64,
    /// The type's boom angle cannot change, so its radius cannot be set this way.
    pub fixed_angle: bool,
}

impl Reach {
    /// Why `asked_m` was refused, for a crane whose boom is `boom_m` long.
    pub fn message(&self, asked_m: f64, boom_m: f64) -> String {
        if self.fixed_angle {
            return format!("This crane's boom angle is fixed, so its radius stays {:.2} m.", self.min_m);
        }
        format!("A radius of {asked_m:.2} m is out of reach: with a {boom_m:.2} m boom the radius can be {:.2} m to {:.2} m.", self.min_m, self.max_m)
    }
}

/// A slack on the ends of the reach, so a radius computed from the reach itself is not refused
/// for a rounding error.
const REACH_TOL_M: f64 = 1e-9;
/// A cursor this close to the point a direction is measured from gives no direction.
const NO_DIRECTION_M: f64 = 1e-9;

/// The grips of `p`, in the frame [`anchors`] uses. Only cranes have any.
pub fn grips(p: &LiftParams) -> Vec<LiftGrip> {
    let p = p.clone().clamped();
    let LiftKind::Crane(c) = &p.kind else { return Vec::new() };
    let a = anchors(&p);
    let grip = |id, at, shape| LiftGrip { id, at, shape };
    let mut out = match p.view {
        View::Elevation => {
            let tail_x = if faces_rear(c.slew_deg) { a.tail_swing_m } else { -a.tail_swing_m };
            let mut out = vec![
                grip(GripId::Slew, Vec2::new(tail_x, a.boom_pivot.y), GripShape::Turn),
                grip(GripId::BoomAngle, a.boom_pivot.mid(a.boom_tip), GripShape::Round),
                grip(GripId::BoomLength, a.boom_tip, GripShape::Square),
            ];
            if c.jib.is_some() {
                out.push(grip(GripId::JibOffset, a.jib_tip, GripShape::Round));
            }
            out.push(grip(GripId::Trolley, a.hang, GripShape::Arrow { dir: (a.boom_tip - a.boom_pivot).normalized() }));
            out.push(grip(GripId::HookDrop, a.hook, GripShape::Arrow { dir: Vec2::new(0.0, -1.0) }));
            out
        }
        View::Plan => vec![
            grip(GripId::Slew, Vec2::from_angle(c.slew_deg.to_radians()) * -a.tail_swing_m, GripShape::Turn),
            grip(GripId::BoomLength, a.boom_tip, GripShape::Square),
            grip(GripId::Trolley, a.hang, GripShape::Arrow { dir: Vec2::from_angle(c.slew_deg.to_radians()) }),
        ],
    };
    // Only what can move has a grip: no boom-angle grip on a fixed boom, no slew grip on a type
    // that does not slew.
    out.retain(|g| offers(c, g.id));
    out
}

/// Whether the type of `c` lets grip `id` move anything.
fn offers(c: &CraneParams, id: GripId) -> bool {
    let l = limits(c.crane_type);
    match id {
        GripId::BoomAngle => l.boom_angle.min < l.boom_angle.max,
        GripId::Slew => l.slews,
        GripId::Trolley => has_trolley(c),
        _ => true,
    }
}

/// Why `p` has no grip `id` because of its type, for a message: `None` when the type offers the
/// grip (it may still be missing from a view, or a jib offset without a jib).
pub fn missing_grip_reason(p: &LiftParams, id: GripId) -> Option<String> {
    let LiftKind::Crane(c) = &p.kind else { return None };
    if offers(c, id) {
        return None;
    }
    Some(match id {
        GripId::Slew => format!("a {} crane does not slew", type_word(c.crane_type)),
        _ => format!("a {} crane has no {} grip", type_word(c.crane_type), grip_word(id)),
    })
}

/// Whether `c`'s hook hangs from a trolley on its jib (tower and mobile tower).
fn has_trolley(c: &CraneParams) -> bool {
    let t = limits(c.crane_type).trolley;
    t.min < t.max
}

/// Whether `c`'s boom angle cannot change.
fn fixed_angle(c: &CraneParams) -> bool {
    let a = limits(c.crane_type).boom_angle;
    a.min >= a.max
}

/// The trolley position that puts the hook of `c` at horizontal radius `r` (unclamped): the
/// inverse of the hang point on the jib's bottom chord, with the jib at its angle.
fn trolley_for_radius(c: &CraneParams, r: f64) -> f64 {
    let pose = Pose::of(c);
    let (dir, half) = (pose.dir, pose.frame.boom_depth / 2.0);
    (r - pose.frame.pivot.x - half * dir.y) / dir.x
}

/// The hook radius of `c` with its trolley at `t`.
fn radius_at_trolley(c: &CraneParams, t: f64) -> f64 {
    let mut c = c.clone();
    c.boom.trolley_m = t;
    Pose::of(&c).hook.x.abs()
}

/// The jib length that puts the tip of `c` at horizontal distance `r` from the slew centre.
fn length_for_tip_radius(c: &CraneParams, r: f64) -> f64 {
    let pose = Pose::of(c);
    (r - pose.frame.pivot.x) / pose.dir.x
}

/// How a crane type is named in a message.
fn type_word(t: crate::params::CraneType) -> &'static str {
    use crate::params::CraneType as T;
    match t {
        T::AllTerrain => "all-terrain",
        T::RoughTerrain => "rough-terrain",
        T::TruckMounted => "truck-mounted",
        T::CrawlerLattice => "lattice-boom crawler",
        T::CrawlerTelescopic => "telescopic crawler",
        T::WheeledLattice => "wheeled lattice-boom",
        T::Tower => "tower",
        T::MobileTower => "mobile tower",
        T::MiniSpider => "mini crawler (spider)",
        T::PickAndCarry => "pick-and-carry",
    }
}

/// How a grip is named in a message.
fn grip_word(id: GripId) -> &'static str {
    match id {
        GripId::Slew => "slew",
        GripId::BoomAngle => "boom angle",
        GripId::BoomLength => "boom tip",
        GripId::JibOffset => "jib offset",
        GripId::HookDrop => "hook drop",
        GripId::Trolley => "trolley",
    }
}

/// The parameters after grip `id` is dragged to `to`. Always clamped; a grip the object or the
/// view does not have, and a cursor that is not a finite point, change nothing.
pub fn drag(p: &LiftParams, id: GripId, to: Vec2, mods: DragMods) -> LiftParams {
    let mut p = p.clone().clamped();
    if !to.is_finite() {
        return p;
    }
    let view = p.view;
    if let LiftKind::Crane(c) = &mut p.kind
        && offers(c, id)
    {
        match view {
            View::Elevation => drag_elevation(c, id, to, mods),
            View::Plan => drag_plan(c, id, to),
        }
    }
    p.clamped()
}

/// The direction of `d` in degrees, in (−180, 180]; `None` when `d` is too short to have one.
fn direction_deg(d: Vec2) -> Option<f64> {
    let len = d.x.hypot(d.y);
    (len > NO_DIRECTION_M).then(|| d.y.atan2(d.x).to_degrees())
}

/// `deg` folded into (−180, 180], so a clamp takes the nearer limit.
fn fold_deg(deg: f64) -> f64 {
    let r = deg.rem_euclid(360.0);
    if r > 180.0 { r - 360.0 } else { r }
}

fn drag_elevation(c: &mut CraneParams, id: GripId, to: Vec2, mods: DragMods) {
    if id == GripId::Slew {
        // The tail follows the cursor (Phase 4 ruling 2): tail on the left is the boom facing +x.
        c.slew_deg = if to.x < 0.0 { 0.0 } else { 180.0 };
        return;
    }
    // Everything else is measured with the upper works facing +x.
    let to = if faces_rear(c.slew_deg) { Vec2::new(-to.x, to.y) } else { to };
    let pose = Pose::of(c);
    match id {
        GripId::Slew => {}
        // A jib that does not luff: the tip sets the length along it, wherever the cursor is
        // above or below.
        GripId::BoomLength if fixed_angle(c) => {
            let len = (to - pose.frame.pivot).dot(pose.dir);
            c.boom.length_m = if len.is_finite() { len } else { f64::MAX };
        }
        GripId::BoomAngle | GripId::BoomLength => {
            let d = to - pose.frame.pivot;
            if let Some(angle) = direction_deg(d) {
                c.boom.angle_deg = angle;
            }
            if id == GripId::BoomLength && !mods.angle_only {
                // A distance too large for a float is still "as long as the boom goes".
                let len = d.x.hypot(d.y);
                c.boom.length_m = if len.is_finite() { len } else { f64::MAX };
            }
        }
        GripId::JibOffset => {
            if let (Some(j), Some(dir)) = (c.jib.as_mut(), direction_deg(to - pose.tip)) {
                j.offset_deg = fold_deg(c.boom.angle_deg - dir);
            }
        }
        GripId::HookDrop => {
            let drop = pose.hang.y - to.y;
            if drop.is_finite() {
                c.hook_drop_m = drop;
            }
        }
        // Along the jib from the mast: the cursor's projection onto the jib.
        GripId::Trolley => {
            let t = (to - pose.frame.pivot).dot(pose.dir);
            c.boom.trolley_m = if t.is_finite() { t } else { f64::MAX };
        }
    }
}

fn drag_plan(c: &mut CraneParams, id: GripId, to: Vec2) {
    let Some(bearing) = direction_deg(to) else { return };
    match id {
        GripId::Slew => c.slew_deg = bearing + 180.0,
        GripId::Trolley => {
            c.slew_deg = bearing;
            c.boom.trolley_m = trolley_for_radius(c, to.x.hypot(to.y));
        }
        // A trolley crane's jib tip sets the jib's reach; its hook follows the trolley.
        GripId::BoomLength if has_trolley(c) => {
            c.slew_deg = bearing;
            c.boom.length_m = length_for_tip_radius(c, to.x.hypot(to.y));
        }
        GripId::BoomLength => {
            // The bearing follows the cursor, unless the boom cannot slew: then only the radius
            // (the cursor's distance from the slew centre, or the joint) changes.
            if limits(c.crane_type).slews {
                c.slew_deg = bearing;
            }
            // A radius out of reach keeps the boom angle; the slew still follows the cursor.
            if let Ok(angle) = angle_for_radius(c, to.x.hypot(to.y)) {
                c.boom.angle_deg = angle;
            }
        }
        GripId::BoomAngle | GripId::JibOffset | GripId::HookDrop => {}
    }
}

/// The parameters after `value` is typed at grip `id`'s prompt: degrees for the angles, metres
/// for the hook drop and the boom length, and in plan the radius for the boom tip. The result
/// is clamped. Refused: a number that is not finite, an object that is not a crane, a jib
/// offset without a jib, and a radius out of reach.
pub fn set_value(p: &LiftParams, id: GripId, value: f64) -> Result<LiftParams, String> {
    if !value.is_finite() {
        return Err("Requires a number.".to_string());
    }
    let mut p = p.clone().clamped();
    let view = p.view;
    let LiftKind::Crane(c) = &mut p.kind else {
        return Err("Only a crane has grips.".to_string());
    };
    if !offers(c, id) {
        return Err(format!("A {} crane has no {} grip.", type_word(c.crane_type), grip_word(id)));
    }
    match id {
        GripId::Slew => c.slew_deg = value,
        GripId::BoomAngle => c.boom.angle_deg = value,
        GripId::BoomLength => match view {
            View::Elevation => c.boom.length_m = value,
            View::Plan if has_trolley(c) => c.boom.length_m = length_for_tip_radius(c, value),
            View::Plan => c.boom.angle_deg = angle_for_radius(c, value).map_err(|r| r.message(value, c.boom.length_m))?,
        },
        GripId::JibOffset => match c.jib.as_mut() {
            Some(j) => j.offset_deg = value,
            None => return Err("This crane has no jib.".to_string()),
        },
        GripId::HookDrop => c.hook_drop_m = value,
        GripId::Trolley => c.boom.trolley_m = value,
    }
    Ok(p.clamped())
}

/// The parameters with the hook at horizontal radius `r`: moves the trolley on a trolley crane
/// (tower, mobile tower), keeping its jib as it is; solves the boom angle on the others. Refused
/// with the reachable range when `r` is out of it.
pub fn set_radius(p: &LiftParams, r: f64) -> Result<LiftParams, Reach> {
    let mut p = p.clone().clamped();
    if let LiftKind::Crane(c) = &mut p.kind {
        if has_trolley(c) {
            let range = limits(c.crane_type).trolley;
            let lo = range.min;
            let hi = range.fix_within(f64::MAX, c.boom.length_m - crate::recipe::defaults::TROLLEY_TIP_CLEAR);
            let t = trolley_for_radius(c, r);
            let (r_lo, r_hi) = (radius_at_trolley(c, lo), radius_at_trolley(c, hi));
            if !(t.is_finite() && r.is_finite() && t >= lo - REACH_TOL_M && t <= hi + REACH_TOL_M) {
                return Err(Reach { min_m: r_lo.min(r_hi), max_m: r_lo.max(r_hi), fixed_angle: false });
            }
            c.boom.trolley_m = t.clamp(lo, hi);
        } else {
            c.boom.angle_deg = angle_for_radius(c, r)?;
        }
    }
    Ok(p.clamped())
}

/// The hook radius of a crane: the horizontal distance from the slew centre to the hook.
/// `None` for anything that is not a crane.
pub fn radius_m(p: &LiftParams) -> Option<f64> {
    matches!(p.kind, LiftKind::Crane(_)).then(|| anchors(p).radius_m)
}

/// The hook radius `c` would have with its boom at `angle_deg`.
fn radius_at(c: &CraneParams, angle_deg: f64) -> f64 {
    let mut c = c.clone();
    c.boom.angle_deg = angle_deg;
    // Clamped, so the jib ground rule (a low boom luffs its jib up) is in the answer.
    Pose::of(&c.clamped()).hook.x.abs()
}

/// The least and greatest hook radius `c` has over the boom angles `min_deg..=max_deg`, and the
/// angles that give them. With a jib the greatest radius lies a little above horizontal, not at
/// an end of the range, so the ends alone understate it: scan in 1° steps, then refine each
/// extreme between its neighbouring samples.
fn reach_over(c: &CraneParams, min_deg: f64, max_deg: f64) -> (Reach, f64, f64) {
    let (mut lo_at, mut hi_at) = (min_deg, min_deg);
    let (mut lo_r, mut hi_r) = (radius_at(c, min_deg), radius_at(c, min_deg));
    let mut angle = min_deg;
    while angle < max_deg {
        angle = (angle + 1.0).min(max_deg);
        let r = radius_at(c, angle);
        if r < lo_r {
            (lo_r, lo_at) = (r, angle);
        }
        if r > hi_r {
            (hi_r, hi_at) = (r, angle);
        }
    }
    // Golden-section search for the extreme between the samples either side of `at`.
    let refine = |at: f64, sign: f64| {
        let (mut a, mut b) = ((at - 1.0).max(min_deg), (at + 1.0).min(max_deg));
        for _ in 0..80 {
            let (m1, m2) = (a + (b - a) / 3.0, b - (b - a) / 3.0);
            if sign * radius_at(c, m1) < sign * radius_at(c, m2) {
                a = m1;
            } else {
                b = m2;
            }
        }
        let best = (a + b) / 2.0;
        if sign * radius_at(c, best) >= sign * radius_at(c, at) { best } else { at }
    };
    let (lo_at, hi_at) = (refine(lo_at, -1.0), refine(hi_at, 1.0));
    let reach = Reach { min_m: radius_at(c, lo_at), max_m: radius_at(c, hi_at), fixed_angle: false };
    (reach, lo_at, hi_at)
}

/// The boom angle, in degrees, that puts the hook of `c` at `radius_m` with its boom length,
/// jib and chassis as they are. Refused with the reach when the type's boom angle is fixed or
/// the radius lies outside what the type's angle range gives.
pub fn angle_for_radius(c: &CraneParams, radius_m: f64) -> Result<f64, Reach> {
    let c = c.clone().clamped();
    let range = limits(c.crane_type).boom_angle;
    if range.min >= range.max {
        let now = radius_at(&c, range.min);
        return Err(Reach { min_m: now, max_m: now, fixed_angle: true });
    }
    let (reach, at_min, at_max) = reach_over(&c, range.min, range.max);
    if !radius_m.is_finite() || radius_m < reach.min_m - REACH_TOL_M || radius_m > reach.max_m + REACH_TOL_M {
        return Err(reach);
    }
    let want = radius_m.clamp(reach.min_m, reach.max_m);
    // A radius at an end of the reach sits at a turning point the 1° scan below can step over.
    for angle in [at_min, at_max] {
        if (radius_at(&c, angle) - want).abs() <= REACH_TOL_M {
            return Ok(angle);
        }
    }
    let miss = |angle: f64| radius_at(&c, angle) - want;

    // Scan in 1° steps, and through the turning points, for two angles the radius lies between:
    // with a jib the radius need not fall steadily as the boom rises, so the whole range is not
    // a bracket by itself.
    let mut stops = vec![range.min, at_min, at_max, range.max];
    let mut a = range.min + 1.0;
    while a < range.max {
        stops.push(a);
        a += 1.0;
    }
    stops.sort_by(f64::total_cmp);
    stops.dedup();
    let mut bracket = None;
    for pair in stops.windows(2) {
        let (lo, hi) = (pair[0], pair[1]);
        let (f_lo, f_hi) = (miss(lo), miss(hi));
        if f_lo == 0.0 {
            return Ok(lo);
        }
        if f_hi == 0.0 {
            return Ok(hi);
        }
        if (f_lo < 0.0) != (f_hi < 0.0) {
            bracket = Some((lo, hi, f_lo < 0.0));
            break;
        }
    }
    let Some((mut lo, mut hi, lo_is_short)) = bracket else { return Err(reach) };
    for _ in 0..60 {
        let mid = (lo + hi) / 2.0;
        if (miss(mid) < 0.0) == lo_is_short {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Ok((lo + hi) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build;
    use crate::params::*;

    const MM: f64 = 1e-3;

    fn crane(p: &LiftParams) -> &CraneParams {
        match &p.kind {
            LiftKind::Crane(c) => c,
            other => panic!("not a crane: {other:?}"),
        }
    }

    fn with(t: CraneType, v: View, edit: impl FnOnce(&mut CraneParams)) -> LiftParams {
        let mut p = LiftParams::default_for(t, v);
        if let LiftKind::Crane(c) = &mut p.kind {
            edit(c);
        }
        p.clamped()
    }

    /// A jib of the type's default kind and length, when the type takes one.
    fn add_jib(c: &mut CraneParams) {
        let l = limits(c.crane_type);
        if let Some(&kind) = l.jib_kinds.first() {
            c.jib = Some(JibParams { kind, length_m: l.jib_length.def, offset_deg: 15.0 });
        }
    }

    fn grip(p: &LiftParams, id: GripId) -> Option<LiftGrip> {
        grips(p).into_iter().find(|g| g.id == id)
    }

    /// Difference between two directions in degrees, folded into [0, 180].
    fn angle_gap(a: f64, b: f64) -> f64 {
        let d = (a - b).rem_euclid(360.0);
        d.min(360.0 - d)
    }

    fn all_finite(c: &CraneParams) -> bool {
        let mut v = vec![
            c.chassis.length_m,
            c.chassis.width_m,
            c.chassis.track_gauge_m,
            c.chassis.track_shoe_m,
            c.chassis.mast_height_m,
            c.chassis.articulation_deg,
            c.outriggers.pad_m,
            c.slew_deg,
            c.boom.length_m,
            c.boom.angle_deg,
            c.boom.trolley_m,
            c.counterweight.counter_jib_m,
            c.hook_drop_m,
        ];
        if let Some(j) = c.jib {
            v.extend([j.length_m, j.offset_deg]);
        }
        v.iter().all(|x| x.is_finite())
    }

    /// The reach of a crane, read from the refusal of a radius nobody can reach.
    fn reach_of(c: &CraneParams) -> Reach {
        match angle_for_radius(c, 1e9) {
            Err(r) => r,
            Ok(a) => panic!("a 1e9 m radius was reached at {a}°"),
        }
    }

    #[test]
    fn drag_boom_tip_sets_angle_and_length() {
        for slew in [0.0, 180.0] {
            let p = with(CraneType::AllTerrain, View::Elevation, |c| c.slew_deg = slew);
            let a = anchors(&p);
            // 50° up, towards whichever side the boom faces.
            let dir = if faces_rear(slew) { 130f64 } else { 50f64 };
            let to = a.boom_pivot + Vec2::from_angle(dir.to_radians()) * 40.0;
            let q = drag(&p, GripId::BoomLength, to, DragMods::default());
            let b = anchors(&q);
            assert!(b.boom_tip.dist(to) < MM, "slew {slew}: tip {:?} vs cursor {to:?}", b.boom_tip);
            assert_eq!(faces_rear(crane(&q).slew_deg), faces_rear(slew), "dragging the tip does not slew");
        }
    }

    #[test]
    fn drag_boom_angle_sets_the_angle_and_keeps_the_length() {
        for slew in [0.0, 180.0] {
            let p = with(CraneType::AllTerrain, View::Elevation, |c| c.slew_deg = slew);
            let a = anchors(&p);
            let dir = if faces_rear(slew) { 125f64 } else { 55f64 };
            let to = a.boom_pivot + Vec2::from_angle(dir.to_radians()) * 23.0;
            let q = drag(&p, GripId::BoomAngle, to, DragMods::default());
            assert!((crane(&q).boom.angle_deg - 55.0).abs() < 1e-6, "slew {slew}: angle {}", crane(&q).boom.angle_deg);
            assert_eq!(crane(&q).boom.length_m, crane(&p).boom.length_m, "slew {slew}: the angle grip does not resize the boom");
        }
    }

    #[test]
    fn drag_jib_offset_measures_below_the_boom_line() {
        for slew in [0.0, 180.0] {
            let p = with(CraneType::AllTerrain, View::Elevation, |c| {
                c.slew_deg = slew;
                add_jib(c);
            });
            let a = anchors(&p);
            let boom = crane(&p).boom.angle_deg;
            // A point 20° below the line of the boom, on the side the boom faces.
            let below = (boom - 20.0).to_radians();
            let d = Vec2::new(below.cos() * if faces_rear(slew) { -1.0 } else { 1.0 }, below.sin());
            let q = drag(&p, GripId::JibOffset, a.boom_tip + d * 9.0, DragMods::default());
            let offset = crane(&q).jib.map_or(f64::NAN, |j| j.offset_deg);
            assert!((offset - 20.0).abs() < 1e-9, "slew {slew}: offset {offset}");
            assert_eq!(crane(&q).boom, crane(&p).boom, "slew {slew}: the jib grip leaves the boom alone");
        }
    }

    #[test]
    fn drag_plan_boom_tip_slews_and_sets_the_radius() {
        for jib in [false, true] {
            let p = with(CraneType::AllTerrain, View::Plan, |c| {
                if jib {
                    add_jib(c);
                }
            });
            let reach = reach_of(crane(&p));
            let radius = (reach.min_m + reach.max_m) / 2.0;
            let to = Vec2::from_angle(40f64.to_radians()) * radius;
            let q = drag(&p, GripId::BoomLength, to, DragMods::default());
            let hook = anchors(&q).hook;
            assert!(hook.dist(to) < MM, "jib {jib}: hook {hook:?} vs cursor {to:?}");
            assert_eq!(crane(&q).boom.length_m, crane(&p).boom.length_m, "jib {jib}");
        }
    }

    #[test]
    fn drag_hook_drop_puts_the_hook_at_the_cursor() {
        let p = with(CraneType::AllTerrain, View::Elevation, add_jib);
        let a = anchors(&p);
        assert!(crane(&p).jib.is_some());
        let to = Vec2::new(a.hook.x, a.jib_tip.y - 3.0);
        let q = drag(&p, GripId::HookDrop, to, DragMods::default());
        let hook = anchors(&q).hook;
        assert!((hook.y - to.y).abs() < 1e-9, "hook at {} vs cursor {}", hook.y, to.y);
    }

    #[test]
    fn reach_is_the_true_extreme_over_the_angle_range() {
        // Against a 0.01° scan: the reach is the true greatest and least radius, wherever over the
        // range they fall. (Before the jib ground rule, Task 4.7, this crane's greatest radius lay
        // a little above horizontal; with a low boom's jib now luffed up to the hook block's
        // height, it can fall at the range's end instead, so the test no longer assumes where.)
        let p = with(CraneType::AllTerrain, View::Elevation, add_jib);
        let c = crane(&p);
        let range = limits(c.crane_type).boom_angle;
        let ends = radius_at(c, range.min).max(radius_at(c, range.max));
        let reach = reach_of(c);
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        let n = ((range.max - range.min) / 0.01).round() as u32;
        for i in 0..=n {
            let r = radius_at(c, range.min + (range.max - range.min) * f64::from(i) / f64::from(n));
            (lo, hi) = (lo.min(r), hi.max(r));
        }
        assert!(reach.max_m >= hi - 1e-6 && reach.max_m <= hi + 1e-3, "greatest radius {} vs the scan's {hi}", reach.max_m);
        assert!(reach.min_m <= lo + 1e-6 && reach.min_m >= lo - 1e-3, "least radius {} vs the scan's {lo}", reach.min_m);
        assert!(reach.max_m >= ends);
        // An interior extreme, so the refinement between the 1° samples is exercised: a mobile
        // tower's hook hangs below the trolley, half the jib's depth below its axis, so with the
        // trolley near the mast the radius peaks at about 13.5° of luff, between whole degrees.
        let mt = with(CraneType::MobileTower, View::Elevation, |c| c.boom.trolley_m = 2.083);
        let m = crane(&mt);
        let r = limits(m.crane_type).boom_angle;
        let m_ends = radius_at(m, r.min).max(radius_at(m, r.max));
        let n = ((r.max - r.min) / 0.01).round() as u32;
        let peak = (0..=n).map(|i| radius_at(m, r.min + (r.max - r.min) * f64::from(i) / f64::from(n))).fold(f64::MIN, f64::max);
        assert!(peak > m_ends + 0.05, "the peak {peak} lies inside the range, above the ends' {m_ends}");
        let found = reach_of(m).max_m;
        assert!(found >= peak - 1e-6, "the reach {found} misses the interior peak {peak}");
        let asked = (reach.min_m + reach.max_m) / 2.0;
        let angle = angle_for_radius(c, asked).unwrap_or_else(|e| panic!("{asked} m refused: {e:?}"));
        assert!((radius_at(c, angle) - asked).abs() < MM, "asked {asked}, got {}", radius_at(c, angle));
        let top = angle_for_radius(c, reach.max_m).unwrap_or_else(|e| panic!("the greatest radius refused: {e:?}"));
        assert!((radius_at(c, top) - reach.max_m).abs() < MM);
        assert!(angle_for_radius(c, reach.max_m + 0.01).is_err());
        let hostile = angle_for_radius(c, f64::NAN);
        assert!(hostile.is_err());
    }

    #[test]
    fn drag_with_modifier_changes_angle_only() {
        for slew in [0.0, 180.0] {
            let p = with(CraneType::AllTerrain, View::Elevation, |c| c.slew_deg = slew);
            let a = anchors(&p);
            let dir = if faces_rear(slew) { 130f64 } else { 50f64 };
            let to = a.boom_pivot + Vec2::from_angle(dir.to_radians()) * 70.0;
            let q = drag(&p, GripId::BoomLength, to, DragMods { angle_only: true });
            assert_eq!(crane(&q).boom.length_m, crane(&p).boom.length_m);
            assert!((crane(&q).boom.angle_deg - 50.0).abs() < 1e-6);
            let b = anchors(&q);
            let (tip, ray) = (b.boom_tip - b.boom_pivot, to - b.boom_pivot);
            assert!(tip.cross(ray).abs() < MM * ray.len() && tip.dot(ray) > 0.0, "the tip lies on the ray pivot→cursor");
        }
    }

    #[test]
    fn drag_is_clamped() {
        let ids = [GripId::Slew, GripId::BoomAngle, GripId::BoomLength, GripId::JibOffset, GripId::HookDrop];
        for t in CraneType::ALL {
            for v in [View::Elevation, View::Plan] {
                for slew in [0.0, 180.0] {
                    let p = with(t, v, |c| {
                        c.slew_deg = slew;
                        add_jib(c);
                    });
                    let a = anchors(&p);
                    let targets = [
                        a.boom_pivot - Vec2::new(30.0, 0.0),
                        a.boom_pivot + Vec2::new(30.0, 0.0),
                        a.boom_pivot - Vec2::new(0.0, 30.0),
                        Vec2::new(1e6, 1e6),
                        Vec2::new(-1e6, 1e6),
                        a.boom_pivot,
                        a.boom_tip,
                        Vec2::ZERO,
                        Vec2::new(f64::NAN, 3.0),
                        Vec2::new(4.0, f64::INFINITY),
                        Vec2::new(f64::NEG_INFINITY, f64::NAN),
                        Vec2::new(f64::MAX, f64::MIN),
                    ];
                    for id in ids {
                        for to in targets {
                            for angle_only in [false, true] {
                                let q = drag(&p, id, to, DragMods { angle_only });
                                let why = format!("{t:?} {v:?} slew {slew} {id:?} to {to:?} angle_only {angle_only}");
                                assert_eq!(q, q.clone().clamped(), "{why}");
                                assert!(all_finite(crane(&q)), "{why}");
                                assert!(!build(&q).is_empty(), "{why}");
                                let r = limits(t).boom_angle;
                                let ang = crane(&q).boom.angle_deg;
                                assert!(ang >= r.min && ang <= r.max, "{why}");
                            }
                        }
                    }
                }
            }
            let p = with(t, View::Elevation, add_jib);
            let a = anchors(&p);
            let up = drag(&p, GripId::HookDrop, a.jib_tip + Vec2::new(0.0, 10.0), DragMods::default());
            assert_eq!(crane(&up).hook_drop_m, 0.0, "{t:?}: dragged above the tip");
            // Dragged below the ground, the hook stops on it (Phase 4, Open question 2).
            let down = drag(&p, GripId::HookDrop, Vec2::new(a.hook.x, -50.0), DragMods::default());
            let lowest = with(t, View::Elevation, |c| {
                add_jib(c);
                c.hook_drop_m = f64::MAX;
            });
            assert_eq!(crane(&down).hook_drop_m, crane(&lowest).hook_drop_m, "{t:?}: dragged below ground");
            assert!(anchors(&down).hook.y.abs() < 1e-9, "{t:?}: dragged below ground, the hook stops at {}", anchors(&down).hook.y);
        }
    }

    #[test]
    fn every_crane_grip_sits_on_its_anchor() {
        for t in CraneType::ALL {
            for (v, slews) in [(View::Elevation, [0.0, 180.0]), (View::Plan, [0.0, 135.0])] {
                for slew in slews {
                    for jib in [false, true] {
                        let p = with(t, v, |c| {
                            c.slew_deg = slew;
                            if jib {
                                add_jib(c);
                            }
                        });
                        let a = anchors(&p);
                        let has_jib = crane(&p).jib.is_some();
                        let why = format!("{t:?} {v:?} slew {slew} jib {has_jib}");
                        let gs = grips(&p);
                        let at = |id| gs.iter().find(|g| g.id == id).map(|g| g.at);
                        let on = |id, want: Vec2| match at(id) {
                            Some(got) => assert!(got.dist(want) < MM, "{why} {id:?}: {got:?} vs {want:?}"),
                            None => panic!("{why}: no {id:?} grip"),
                        };
                        on(GripId::BoomLength, a.boom_tip);
                        if has_trolley(crane(&p)) {
                            on(GripId::Trolley, a.hang);
                        } else {
                            assert!(at(GripId::Trolley).is_none(), "{why}: a trolley grip without a trolley");
                        }
                        let Some(slew_at) = at(GripId::Slew) else {
                            // Only a type that does not slew goes without (pick-and-carry); its
                            // other grips are still where they belong.
                            assert!(!limits(t).slews, "{why}: no slew grip");
                            if v == View::Elevation {
                                on(GripId::HookDrop, a.hook);
                            }
                            continue;
                        };
                        assert!(limits(t).slews, "{why}: a slew grip on a type that does not slew");
                        assert!((slew_at.len() - a.tail_swing_m).abs() < MM || v == View::Elevation, "{why}");
                        match v {
                            View::Elevation => {
                                on(GripId::HookDrop, a.hook);
                                let open = limits(t).boom_angle.min < limits(t).boom_angle.max;
                                assert_eq!(at(GripId::BoomAngle).is_some(), open, "{why}");
                                if open {
                                    on(GripId::BoomAngle, a.boom_pivot.mid(a.boom_tip));
                                }
                                assert_eq!(at(GripId::JibOffset).is_some(), has_jib, "{why}");
                                if has_jib {
                                    on(GripId::JibOffset, a.jib_tip);
                                    // On the drawn jib's tip, not only on its anchor.
                                    let drawn = build(&p)
                                        .iter()
                                        .filter(|q| q.piece() == crate::Piece::JibChord)
                                        .flat_map(crate::Prim::points)
                                        .any(|q| q.dist(a.jib_tip) < 1.0);
                                    assert!(drawn, "{why}: the jib is drawn to its tip");
                                }
                                assert!((slew_at.y - a.boom_pivot.y).abs() < MM, "{why}");
                                assert!((slew_at.x.abs() - a.tail_swing_m).abs() < MM, "{why}");
                                // The tail is on the side away from the boom.
                                assert!(slew_at.x * (a.boom_tip.x - a.boom_pivot.x) < 0.0, "{why}");
                            }
                            View::Plan => {
                                assert!(at(GripId::BoomAngle).is_none() && at(GripId::HookDrop).is_none(), "{why}");
                                assert!(angle_gap(slew_at.angle().to_degrees(), slew + 180.0) < 1e-6, "{why}");
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn plan_slew_grip_turns_the_boom_towards_the_cursor() {
        let p = LiftParams::default_for(CraneType::CrawlerLattice, View::Plan);
        for bearing in [30.0f64, 200.0, -75.0] {
            let to = Vec2::from_angle(bearing.to_radians()) * 12.0;
            let q = drag(&p, GripId::Slew, to, DragMods::default());
            let tail = grip(&q, GripId::Slew).map(|g| g.at).unwrap_or(Vec2::ZERO);
            assert!(angle_gap(tail.angle().to_degrees(), bearing) < 1e-6, "the tail follows the cursor to {bearing}°");
            let tip = anchors(&q).boom_tip;
            assert!(angle_gap(tip.angle().to_degrees(), bearing + 180.0) < 1e-6, "the boom points away from it");
        }
    }

    #[test]
    fn elevation_slew_grip_tail_follows_the_cursor() {
        // Phase 4 ruling 2: in both views the tail follows the cursor. In elevation there are two
        // positions: tail on the left (boom facing +x) or tail on the right (boom to the rear).
        for slew in [0.0, 180.0] {
            let p = with(CraneType::AllTerrain, View::Elevation, |c| c.slew_deg = slew);
            for x in [-5.0, 5.0] {
                let q = drag(&p, GripId::Slew, Vec2::new(x, 2.0), DragMods::default());
                let tail = grip(&q, GripId::Slew).map_or(f64::NAN, |g| g.at.x);
                assert!(tail * x > 0.0, "slew {slew}: cursor at x {x}, tail at x {tail}");
                assert_eq!(faces_rear(crane(&q).slew_deg), x > 0.0, "slew {slew}: cursor at x {x}");
            }
        }
    }

    #[test]
    fn fixed_angle_types_offer_no_boom_angle_grip() {
        let mut found = false;
        for t in CraneType::ALL {
            let r = limits(t).boom_angle;
            for v in [View::Elevation, View::Plan] {
                let p = LiftParams::default_for(t, v);
                let has = grip(&p, GripId::BoomAngle).is_some();
                if r.min >= r.max {
                    found = true;
                    assert!(!has, "{t:?} {v:?}: a boom-angle grip on a fixed boom");
                    assert_eq!(drag(&p, GripId::BoomAngle, Vec2::new(3.0, 9.0), DragMods::default()), p.clone().clamped(), "{t:?}");
                    let e = set_value(&p, GripId::BoomAngle, 20.0).err().unwrap_or_default();
                    assert!(e.contains("boom angle"), "{t:?}: {e:?}");
                }
            }
        }
        assert!(found, "the tower has a fixed boom angle");
    }

    #[test]
    fn angle_for_radius_round_trips() {
        let mut tried = 0;
        for t in CraneType::ALL {
            let r = limits(t).boom_angle;
            if r.min >= r.max {
                continue;
            }
            for jib in [false, true] {
                let p = with(t, View::Elevation, |c| {
                    if jib {
                        add_jib(c);
                    }
                });
                let c = crane(&p);
                let reach = reach_of(c);
                assert!(!reach.fixed_angle && reach.min_m < reach.max_m, "{t:?}: {reach:?}");
                for i in 0..=6 {
                    let asked = reach.min_m + (reach.max_m - reach.min_m) * f64::from(i) / 6.0;
                    let angle = match angle_for_radius(c, asked) {
                        Ok(a) => a,
                        Err(e) => panic!("{t:?} jib {jib}: {asked} m refused: {e:?}"),
                    };
                    assert!(angle >= r.min && angle <= r.max, "{t:?}: {angle}° outside the type's range");
                    let mut q = p.clone();
                    if let LiftKind::Crane(c) = &mut q.kind {
                        c.boom.angle_deg = angle;
                    }
                    let got = radius_m(&q).unwrap_or(f64::NAN);
                    assert!((got - asked).abs() < MM, "{t:?} jib {jib}: asked {asked}, got {got}");
                    tried += 1;
                }
            }
        }
        assert!(tried > 0);
    }

    #[test]
    fn radius_out_of_reach_is_an_error_naming_the_range() {
        // An 80 m boom: at the steepest angle (88°) its hook still stands off the slew centre, so
        // there is a radius below the reach to ask for (a shorter boom brings it over the centre).
        let p = with(CraneType::AllTerrain, View::Elevation, |c| c.boom.length_m = 80.0);
        let c = crane(&p);
        let reach = reach_of(c);
        assert!(reach.min_m > 0.0);
        for asked in [reach.max_m + 5.0, reach.min_m * 0.5] {
            let Err(e) = angle_for_radius(c, asked) else { panic!("{asked} m was accepted") };
            let msg = e.message(asked, c.boom.length_m);
            for n in [asked, e.min_m, e.max_m] {
                assert!(msg.contains(&format!("{n:.2}")), "{msg:?} does not name {n:.2}");
            }
        }
    }

    #[test]
    fn fixed_angle_types_refuse_a_radius() {
        let mut found = false;
        for t in CraneType::ALL {
            let r = limits(t).boom_angle;
            if r.min < r.max {
                continue;
            }
            found = true;
            let p = LiftParams::default_for(t, View::Elevation);
            let now = radius_m(&p).unwrap_or(f64::NAN);
            match angle_for_radius(crane(&p), now) {
                Err(e) => {
                    assert!(e.fixed_angle, "{t:?}");
                    assert!(!e.message(now, crane(&p).boom.length_m).is_empty());
                }
                Ok(a) => panic!("{t:?}: a fixed boom angle solved to {a}"),
            }
        }
        assert!(found, "some type has a fixed boom angle");
    }

    #[test]
    fn set_value_takes_metres_and_degrees_and_refuses_non_finite() {
        let p = LiftParams::default_for(CraneType::AllTerrain, View::Elevation);
        let q = set_value(&p, GripId::BoomAngle, 42.0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(crane(&q).boom.angle_deg, 42.0);
        let q = set_value(&p, GripId::BoomLength, 55.0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(crane(&q).boom.length_m, 55.0, "in elevation the tip value is the boom length");
        let q = set_value(&p, GripId::HookDrop, 7.5).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(crane(&q).hook_drop_m, 7.5);
        let q = set_value(&p, GripId::Slew, 135.0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(crane(&q).slew_deg, 135.0);
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            for id in [GripId::Slew, GripId::BoomAngle, GripId::BoomLength, GripId::JibOffset, GripId::HookDrop] {
                assert!(set_value(&p, id, bad).is_err(), "{id:?} {bad}");
            }
        }
        assert!(set_value(&p, GripId::JibOffset, 10.0).is_err(), "no jib, no jib offset");

        // In plan the tip value is the radius.
        let plan = LiftParams::default_for(CraneType::AllTerrain, View::Plan);
        let reach = reach_of(crane(&plan));
        let asked = (reach.min_m + reach.max_m) / 2.0;
        let q = set_value(&plan, GripId::BoomLength, asked).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(crane(&q).boom.length_m, crane(&plan).boom.length_m);
        assert!((radius_m(&q).unwrap_or(f64::NAN) - asked).abs() < MM);
        let far = reach.max_m + 10.0;
        let msg = set_value(&plan, GripId::BoomLength, far).err().unwrap_or_default();
        assert!(msg.contains(&format!("{far:.2}")), "{msg:?}");
    }

    #[test]
    fn non_cranes_have_no_grips() {
        let kinds = [LiftKind::Load(LoadParams::default()), LiftKind::Rigging(RiggingParams::default()), LiftKind::Site(SiteParams::default())];
        for kind in kinds {
            for view in [View::Elevation, View::Plan] {
                let p = LiftParams { version: LIFT_VERSION, view, kind: kind.clone() };
                assert!(grips(&p).is_empty());
                assert_eq!(radius_m(&p), None);
                assert_eq!(drag(&p, GripId::BoomLength, Vec2::new(3.0, 4.0), DragMods::default()), p.clone().clamped());
                assert!(set_value(&p, GripId::BoomAngle, 30.0).is_err());
            }
        }
    }

    // ---------- Task 4.3: the trolley ----------

    #[test]
    fn tower_trolley_grip_moves_the_hook() {
        for v in [View::Elevation, View::Plan] {
            let p = with(CraneType::Tower, v, |_| {});
            let g = grip(&p, GripId::Trolley).unwrap_or_else(|| panic!("{v:?}: no trolley grip"));
            assert!(g.at.dist(anchors(&p).hang) < MM || v == View::Plan, "{v:?}: the grip is at the trolley");
            let to = if v == View::Elevation { Vec2::new(31.5, g.at.y + 2.0) } else { Vec2::new(0.0, 31.5) };
            let q = drag(&p, GripId::Trolley, to, DragMods::default());
            let a = anchors(&q);
            assert!((a.radius_m - 31.5).abs() < MM, "{v:?}: the hook is at 31.5 m, not {}", a.radius_m);
            if v == View::Elevation {
                assert!((a.hook.x - 31.5).abs() < MM, "the hook is under the cursor");
            } else {
                assert!((crane(&q).slew_deg - 90.0).abs() < 1e-6, "plan: the slew follows the cursor");
            }
            // Beyond the tip and inside the mast: clamped onto the jib.
            let far = drag(&p, GripId::Trolley, Vec2::new(1e4, 0.0), DragMods::default());
            assert!(crane(&far).boom.trolley_m < crane(&far).boom.length_m, "{v:?}: clamped short of the tip");
            let near = drag(&p, GripId::Trolley, Vec2::new(0.1, 0.0), DragMods::default());
            assert!(crane(&near).boom.trolley_m >= limits(CraneType::Tower).trolley.min, "{v:?}: clamped clear of the mast");
        }
        // A type without a trolley has no trolley grip.
        assert!(grip(&with(CraneType::AllTerrain, View::Elevation, |_| {}), GripId::Trolley).is_none());
    }

    #[test]
    fn tower_offers_no_boom_angle_grip_and_its_tip_sets_the_jib_length() {
        let p = with(CraneType::Tower, View::Elevation, |_| {});
        assert!(grip(&p, GripId::BoomAngle).is_none(), "a flat-top jib does not luff");
        let tip = grip(&p, GripId::BoomLength).map(|g| g.at).unwrap_or_default();
        let q = drag(&p, GripId::BoomLength, Vec2::new(42.0, tip.y + 5.0), DragMods::default());
        assert!((crane(&q).boom.length_m - 42.0).abs() < MM, "the jib length is the horizontal distance: {}", crane(&q).boom.length_m);
        assert_eq!(crane(&q).boom.angle_deg, 0.0);
        let plan = with(CraneType::Tower, View::Plan, |_| {});
        let q = drag(&plan, GripId::BoomLength, Vec2::new(-42.0, 0.0), DragMods::default());
        assert!((crane(&q).boom.length_m - 42.0).abs() < MM && (crane(&q).slew_deg - 180.0).abs() < 1e-6, "plan: bearing and length");
    }

    #[test]
    fn set_radius_moves_the_trolley_on_a_tower_and_solves_the_angle_elsewhere() {
        let tower = with(CraneType::Tower, View::Elevation, |_| {});
        let q = set_radius(&tower, 27.0).unwrap_or_else(|r| panic!("{r:?}"));
        assert!((crane(&q).boom.trolley_m - 27.0).abs() < MM && (anchors(&q).radius_m - 27.0).abs() < MM);
        assert_eq!(crane(&q).boom.angle_deg, crane(&tower).boom.angle_deg, "the jib does not luff");
        let r = set_radius(&tower, 1e4).unwrap_err();
        assert!(!r.fixed_angle && r.max_m < crane(&tower).boom.length_m && r.min_m > 0.0, "{r:?}");
        let at = with(CraneType::AllTerrain, View::Elevation, |_| {});
        let q = set_radius(&at, 20.0).unwrap_or_else(|r| panic!("{r:?}"));
        assert!((anchors(&q).radius_m - 20.0).abs() < MM);
        assert_eq!(crane(&q).boom.trolley_m, crane(&at).boom.trolley_m);
        // angle_for_radius still refuses a fixed jib with the fixed-angle reach.
        assert!(angle_for_radius(crane(&tower), 27.0).is_err_and(|r| r.fixed_angle));
    }
}
