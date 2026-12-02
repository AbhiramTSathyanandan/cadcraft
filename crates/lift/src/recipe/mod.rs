//! Recipes: a lift object's parameters turned into drawn primitives.
//!
//! Each crane type is drawn by its [`Kind`]: the ported types are a chassis recipe (`carrier`,
//! `crawler`) plus a boom recipe (`boom_telescopic`, `boom_lattice`) plus the `hook`, as in the
//! ERP's lift-plan sheet where what the crane stands on and what its boom is made of are
//! independent. The other types have a recipe each (`truck_mounted`, `rough_terrain`,
//! `mini_spider`, `pick_and_carry`, `tower`, `mobile_tower`).
//!
//! Coordinates are metres. Elevation: origin at the slew centre on the ground, +x the chassis
//! front, +y up. Plan: origin at the slew centre, +x the chassis front, +y the crane's left.
//! The upper works (superstructure, counterweight, boom, hook) are built facing +x and then
//! placed: mirrored in elevation when the slew points them backwards, rotated by the slew in
//! plan. The chassis is never moved.

mod boom_lattice;
mod boom_telescopic;
mod carrier;
mod crawler;
pub(crate) mod defaults;
mod hook;
pub(crate) mod jib;
mod loads;
mod mini_spider;
mod mobile_tower;
mod objects;
pub(crate) mod outriggers;
mod pick_and_carry;
mod rough_terrain;
mod superlift;
mod tower;
mod truck_mounted;

use cadcraft_geom::Vec2;

use crate::params::{CraneParams, CraneType, LiftKind, LiftParams, RiggingKind, View};
use crate::prim::{Part, Piece, Prim, Sink};

/// The points a lift object can be dimensioned or attached by, in the object's own view.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchors {
    pub slew_centre: Vec2,
    pub boom_pivot: Vec2,
    pub boom_tip: Vec2,
    /// The boom tip when there is no jib.
    pub jib_tip: Vec2,
    /// Where the hoist line leaves the crane: the jib tip, or a trolley (towers).
    pub hang: Vec2,
    pub hook: Vec2,
    /// Horizontal distance from the slew centre to the hook.
    pub radius_m: f64,
    /// Distance from the slew centre to the rearmost point of the superstructure or
    /// counterweight (what lift plans call tail swing).
    pub tail_swing_m: f64,
    /// The farthest the crane reaches behind the slew centre: the tail swing, or a superlift
    /// tray's or wagon's rear edge when that is farther (Phase 5's exclusion zone).
    pub rear_reach_m: f64,
}

/// The primitives that draw `p`. Total for any input (the parameters are clamped first) and
/// deterministic: the same parameters give the same primitives in the same order.
pub fn build(p: &LiftParams) -> Vec<Prim> {
    let p = p.clone().clamped();
    match &p.kind {
        LiftKind::Crane(c) => build_crane(c, p.view),
        LiftKind::Load(l) => objects::load(l, p.view),
        LiftKind::Rigging(r) => objects::rigging(r, p.view),
        LiftKind::Site(s) => objects::site(s, p.view),
    }
}

/// The anchor points of `p` in its view. Loads, rigging and site objects anchor at their
/// origin.
pub fn anchors(p: &LiftParams) -> Anchors {
    let p = p.clone().clamped();
    let LiftKind::Crane(c) = &p.kind else {
        let o = Vec2::ZERO;
        return Anchors {
            slew_centre: o,
            boom_pivot: o,
            boom_tip: o,
            jib_tip: o,
            hang: o,
            hook: o,
            radius_m: 0.0,
            tail_swing_m: 0.0,
            rear_reach_m: 0.0,
        };
    };
    let pose = Pose::of(c);
    let place = |v: Vec2| -> Vec2 {
        match p.view {
            View::Elevation if faces_rear(c.slew_deg) => Vec2::new(-v.x, v.y),
            View::Elevation => v,
            View::Plan => Vec2::new(v.x, 0.0).rotate(c.slew_deg.to_radians()),
        }
    };
    Anchors {
        slew_centre: Vec2::ZERO,
        boom_pivot: place(pose.frame.pivot),
        boom_tip: place(pose.tip),
        jib_tip: place(pose.jib_tip),
        hang: place(pose.hang),
        hook: place(pose.hook),
        radius_m: pose.hook.x.abs(),
        tail_swing_m: pose.frame.tail,
        rear_reach_m: superlift::rear_edge(c).map_or(pose.frame.tail, |r| r.max(pose.frame.tail)),
    }
}

/// Where a load or rigging is held and what it holds, in its own metres and view.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectPoints {
    /// Hangs from here: a load's top centre (elevation) or centre (plan); rigging's top (the hook).
    pub top: Vec2,
    /// What hangs from it hangs here: rigging's pick-point centre; a load's bottom centre
    /// (elevation) or centre (plan).
    pub bottom: Vec2,
    /// Pick points: a load's lugs, rigging's sling ends. Two in elevation, two or four in plan.
    /// May be empty.
    pub picks: Vec<Vec2>,
}

/// The points a load or rigging hangs and is hung by; `None` for cranes and site objects.
pub fn object_points(p: &LiftParams) -> Option<ObjectPoints> {
    let p = p.clone().clamped();
    match (&p.kind, p.view) {
        (LiftKind::Load(l), View::Elevation) => {
            Some(ObjectPoints { top: Vec2::new(0.0, l.height_m), bottom: Vec2::ZERO, picks: loads::picks(l, p.view) })
        }
        (LiftKind::Load(l), View::Plan) => Some(ObjectPoints { top: Vec2::ZERO, bottom: Vec2::ZERO, picks: loads::picks(l, p.view) }),
        (LiftKind::Rigging(r), v) => {
            let half = r.spread_m / 2.0;
            let drop = objects::sling_drop(r);
            let ends = |y: f64| vec![Vec2::new(-half, y), Vec2::new(half, y)];
            Some(match (r.kind, v) {
                (RiggingKind::Sling2Leg | RiggingKind::Sling4Leg, View::Elevation) => {
                    ObjectPoints { top: Vec2::ZERO, bottom: Vec2::new(0.0, -drop), picks: ends(-drop) }
                }
                (RiggingKind::Sling2Leg, View::Plan) => ObjectPoints { top: Vec2::ZERO, bottom: Vec2::ZERO, picks: ends(0.0) },
                (RiggingKind::Sling4Leg, View::Plan) => ObjectPoints {
                    top: Vec2::ZERO,
                    bottom: Vec2::ZERO,
                    picks: [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)].iter().map(|(x, y)| Vec2::new(x * half, y * half)).collect(),
                },
                (RiggingKind::Shackle, View::Elevation) => {
                    ObjectPoints { top: Vec2::ZERO, bottom: Vec2::new(0.0, -objects::shackle_r(r)), picks: Vec::new() }
                }
                (RiggingKind::Shackle, View::Plan) => ObjectPoints { top: Vec2::ZERO, bottom: Vec2::ZERO, picks: Vec::new() },
                (RiggingKind::SpreaderBeam | RiggingKind::LiftingBeam, _) => ObjectPoints { top: Vec2::ZERO, bottom: Vec2::ZERO, picks: ends(0.0) },
            })
        }
        _ => None,
    }
}

/// In elevation the upper works face the chassis rear (−x) when the slew is between 90° and
/// 270° inclusive. No foreshortening is drawn.
pub fn faces_rear(slew_deg: f64) -> bool {
    (90.0..=270.0).contains(&slew_deg)
}

/// How a crane type is drawn: the recipe it dispatches to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Carrier(Boom),
    Crawler(Boom),
    TruckMounted,
    RoughTerrain,
    MiniSpider,
    PickAndCarry,
    Tower,
    MobileTower,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Boom {
    Telescopic,
    Lattice,
    /// A tower jib: constant-depth lattice, carrying a trolley.
    Jib,
}

/// The recipe of `t`.
pub(crate) fn kind(t: CraneType) -> Kind {
    match t {
        CraneType::AllTerrain => Kind::Carrier(Boom::Telescopic),
        CraneType::WheeledLattice => Kind::Carrier(Boom::Lattice),
        CraneType::CrawlerLattice => Kind::Crawler(Boom::Lattice),
        CraneType::CrawlerTelescopic => Kind::Crawler(Boom::Telescopic),
        CraneType::TruckMounted => Kind::TruckMounted,
        CraneType::RoughTerrain => Kind::RoughTerrain,
        CraneType::MiniSpider => Kind::MiniSpider,
        CraneType::PickAndCarry => Kind::PickAndCarry,
        CraneType::Tower => Kind::Tower,
        CraneType::MobileTower => Kind::MobileTower,
    }
}

/// The boom recipe of a kind.
fn boom_of(k: Kind) -> Boom {
    match k {
        Kind::Carrier(b) | Kind::Crawler(b) => b,
        Kind::TruckMounted | Kind::RoughTerrain | Kind::MiniSpider | Kind::PickAndCarry => Boom::Telescopic,
        Kind::Tower | Kind::MobileTower => Boom::Jib,
    }
}

/// The outriggers or legs of `c`'s type, when they are drawn by `outriggers.rs`. Only the tests
/// ask by type today (each recipe calls its own style); the review sheet and Properties will.
#[cfg(test)]
pub(crate) fn outrigger_style(c: &CraneParams) -> Option<outriggers::Style> {
    match kind(c.crane_type) {
        Kind::Carrier(_) => Some(carrier::style(c)),
        Kind::TruckMounted => Some(truck_mounted::style(c)),
        Kind::RoughTerrain => Some(rough_terrain::style(c)),
        Kind::MiniSpider => Some(mini_spider::style(c)),
        Kind::MobileTower => Some(mobile_tower::style(c)),
        _ => None,
    }
}

/// Where the hoist line leaves the crane.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Hang {
    JibTip,
    /// A trolley on the jib's bottom chord, `boom.trolley_m` along it from the mast (towers).
    Trolley,
}

/// Height above ground of the hang point of `c` as it is: how far the hook can be lowered.
pub(crate) fn hang_height(c: &CraneParams) -> f64 {
    let y = Pose::of(c).hang.y;
    if y.is_finite() { y.max(0.0) } else { 0.0 }
}

/// What a chassis gives the upper works, facing +x in elevation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    /// Boom foot pin.
    pub pivot: Vec2,
    pub boom_depth: f64,
    /// Retracted (base section) length of a telescopic boom.
    pub boom_base: f64,
    /// Tail swing: the farthest any point of the slewing house or counterweight reaches from
    /// the slew centre in plan (rear corners included), as a positive distance.
    pub tail: f64,
    /// The mast a lattice boom's pendants run from.
    pub aframe: AFrame,
    /// Where the hoist line leaves the crane.
    pub hang: Hang,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct AFrame {
    pub front_foot: Vec2,
    pub back_foot: Vec2,
    pub apex: Vec2,
}

/// The boom posed by the parameters, facing +x in elevation.
pub(crate) struct Pose {
    pub frame: Frame,
    pub dir: Vec2,
    pub tip: Vec2,
    pub jib_tip: Vec2,
    /// Where the hoist line leaves the crane: the jib tip, or the trolley on the boom or jib.
    pub hang: Vec2,
    pub hook: Vec2,
}

impl Pose {
    pub(crate) fn of(c: &CraneParams) -> Pose {
        let frame = match kind(c.crane_type) {
            Kind::Carrier(_) => carrier::frame(c),
            Kind::Crawler(_) => crawler::frame(c),
            Kind::TruckMounted => truck_mounted::frame(c),
            Kind::RoughTerrain => rough_terrain::frame(c),
            Kind::MiniSpider => mini_spider::frame(c),
            Kind::PickAndCarry => pick_and_carry::frame(c),
            Kind::Tower => tower::frame(c),
            Kind::MobileTower => mobile_tower::frame(c),
        };
        let dir = Vec2::from_angle(c.boom.angle_deg.to_radians());
        let tip = frame.pivot + dir * c.boom.length_m;
        let jib_tip = match c.jib {
            Some(j) => tip + Vec2::from_angle((c.boom.angle_deg - j.offset_deg).to_radians()) * j.length_m,
            None => tip,
        };
        let hang = match frame.hang {
            Hang::JibTip => jib_tip,
            // On the bottom chord: half the jib's depth below its centreline.
            Hang::Trolley => frame.pivot + dir * c.boom.trolley_m - dir.perp() * (frame.boom_depth / 2.0),
        };
        let hook = Vec2::new(hang.x, (hang.y - c.hook_drop_m).max(0.0));
        Pose { frame, dir, tip, jib_tip, hang, hook }
    }
}

/// A straight member to draw: `at(t)` is the point `t` metres along it from the foot. In plan
/// `axis` is the horizontal projection of the boom direction, so the same recipe draws both
/// views and every point lands where the projection puts it.
pub(crate) struct Member {
    pub foot: Vec2,
    pub axis: Vec2,
    pub length: f64,
    pub depth: f64,
}

impl Member {
    pub fn at(&self, t: f64, off: f64) -> Vec2 {
        self.foot + self.axis * t + self.axis.normalized().perp() * off
    }

    /// A rectangle of `depth` centred on the member from `t0` to `t1`.
    pub fn band(&self, t0: f64, t1: f64, depth: f64) -> Vec<Vec2> {
        let h = depth / 2.0;
        vec![self.at(t0, h), self.at(t1, h), self.at(t1, -h), self.at(t0, -h)]
    }
}

fn build_crane(c: &CraneParams, view: View) -> Vec<Prim> {
    let pose = Pose::of(c);
    let k = kind(c.crane_type);
    let boom = boom_of(k);
    let mut base = Sink::new(Part::Chassis);
    let mut up = Sink::new(Part::Superstructure);
    match view {
        View::Elevation => {
            match k {
                Kind::Carrier(_) => {
                    carrier::chassis_elevation(c, &mut base);
                    carrier::upper_elevation(c, &mut up);
                }
                Kind::Crawler(_) => {
                    crawler::chassis_elevation(c, &mut base);
                    crawler::upper_elevation(c, &mut up);
                }
                Kind::TruckMounted => {
                    truck_mounted::chassis_elevation(c, &mut base);
                    truck_mounted::upper_elevation(c, &mut up);
                }
                Kind::RoughTerrain => {
                    rough_terrain::chassis_elevation(c, &mut base);
                    rough_terrain::upper_elevation(c, &mut up);
                }
                Kind::MiniSpider => {
                    mini_spider::chassis_elevation(c, &mut base);
                    mini_spider::upper_elevation(c, &mut up);
                }
                Kind::PickAndCarry => {
                    pick_and_carry::chassis_elevation(c, &mut base);
                    pick_and_carry::upper_elevation(c, &mut up);
                }
                Kind::Tower => {
                    tower::chassis_elevation(c, &mut base);
                    tower::upper_elevation(c, &mut up);
                }
                Kind::MobileTower => {
                    mobile_tower::chassis_elevation(c, &mut base);
                    mobile_tower::upper_elevation(c, &mut up);
                }
            }
            let m = Member { foot: pose.frame.pivot, axis: pose.dir, length: c.boom.length_m, depth: pose.frame.boom_depth };
            boom_elevation(c, boom, &pose, &m, &mut up);
            jib::elevation(c, &pose, &mut up);
            let house_base = match k {
                Kind::Carrier(_) => carrier::house_base(),
                Kind::Crawler(_) => crawler::house_base(c),
                _ => 0.0,
            };
            superlift::elevation(c, &pose, house_base, &mut up);
            if pose.frame.hang == Hang::Trolley {
                tower::trolley_elevation(pose.hang, &mut up);
            }
            hook::elevation(pose.hang, pose.hook, defaults::hook_scale(c.crane_type), &mut up);
            let mirror = faces_rear(c.slew_deg);
            base.prims.extend(up.prims.into_iter().map(|p| if mirror { p.mirrored_x() } else { p }));
        }
        View::Plan => {
            match k {
                Kind::Carrier(_) => {
                    carrier::chassis_plan(c, &mut base);
                    carrier::upper_plan(c, &mut up);
                }
                Kind::Crawler(_) => {
                    crawler::chassis_plan(c, &mut base);
                    crawler::upper_plan(c, &mut up);
                }
                Kind::TruckMounted => {
                    truck_mounted::chassis_plan(c, &mut base);
                    truck_mounted::upper_plan(c, &mut up);
                }
                Kind::RoughTerrain => {
                    rough_terrain::chassis_plan(c, &mut base);
                    rough_terrain::upper_plan(c, &mut up);
                }
                Kind::MiniSpider => {
                    mini_spider::chassis_plan(c, &mut base);
                    mini_spider::upper_plan(&mut up);
                }
                Kind::PickAndCarry => {
                    pick_and_carry::chassis_plan(c, &mut base);
                    pick_and_carry::upper_plan(c, &mut up);
                }
                Kind::Tower => {
                    tower::chassis_plan(c, &mut base);
                    tower::upper_plan(c, &mut up);
                }
                Kind::MobileTower => {
                    mobile_tower::chassis_plan(c, &mut base);
                    mobile_tower::upper_plan(c, &mut up);
                }
            }
            let m = Member {
                foot: Vec2::new(pose.frame.pivot.x, 0.0),
                axis: Vec2::new(pose.dir.x, 0.0),
                length: c.boom.length_m,
                depth: pose.frame.boom_depth * defaults::PLAN_BOOM_W,
            };
            boom_plan(c, boom, &pose, &m, &mut up);
            jib::plan(c, &pose, &mut up);
            superlift::plan(c, &pose, &mut up);
            if pose.frame.hang == Hang::Trolley {
                tower::trolley_plan(pose.hang.x, &mut up);
            }
            hook::plan(Vec2::new(pose.hook.x, 0.0), defaults::hook_scale(c.crane_type), &mut up);
            let a = c.slew_deg.to_radians();
            base.prims.extend(up.prims.into_iter().map(|p| p.rotated(a)));
        }
    }
    base.prims
}

fn boom_elevation(c: &CraneParams, boom: Boom, pose: &Pose, m: &Member, s: &mut Sink) {
    match boom {
        // A tower jib has no head sheave or foot pin: it runs out from the slewing unit.
        Boom::Jib => return tower::jib(m, s),
        Boom::Telescopic => boom_telescopic::draw(m, c.boom.sections, pose.frame.boom_base, s),
        Boom::Lattice => {
            boom_lattice::aframe(&pose.frame.aframe, s);
            boom_lattice::draw(m, s);
            boom_lattice::pendants(pose.frame.aframe.apex, m, s);
        }
    }
    let head = defaults::HEAD_R * defaults::hook_scale(c.crane_type);
    s.part(Part::Boom).circle(Piece::BoomHead, m.at(m.length, 0.0), head).circle(Piece::FootPin, m.foot, defaults::FOOT_R);
}

fn boom_plan(c: &CraneParams, boom: Boom, pose: &Pose, m: &Member, s: &mut Sink) {
    match boom {
        Boom::Jib => tower::jib(m, s),
        Boom::Telescopic => boom_telescopic::draw(m, c.boom.sections, pose.frame.boom_base, s),
        Boom::Lattice => {
            boom_lattice::aframe_plan(&pose.frame.aframe, s);
            boom_lattice::draw(m, s);
            boom_lattice::pendants(Vec2::new(pose.frame.aframe.apex.x, 0.0), m, s);
        }
    }
}

/// A stack of `n` counterweight slabs, `depth` deep from `x_rear`, standing on `base`. The
/// sheet's block (`full_h` tall) is `per_block` slabs; more slabs grow the stack up to twice
/// that, by thinning the slabs.
pub(crate) fn slabs_elevation(s: &mut Sink, n: u32, per_block: u32, x_rear: f64, depth: f64, base: f64, full_h: f64) {
    if n == 0 {
        return;
    }
    let th = (full_h / f64::from(per_block.max(1))).min(2.0 * full_h / f64::from(n));
    s.part(Part::Counterweight);
    for i in 0..n {
        let y = base + th * f64::from(i);
        s.rect(Piece::Slab, x_rear, y, x_rear + depth, y + th);
    }
}

/// The tail swing of a house whose rear edge is at `house_rear` (negative x) and `half_w` either
/// side in plan, with a counterweight swinging on `cw_radius` when there is one: the farther of
/// the house's rear corner and the counterweight's arc.
pub(crate) fn tail_swing(house_rear: f64, half_w: f64, cw_radius: Option<f64>) -> f64 {
    let corner = house_rear.hypot(half_w);
    cw_radius.map_or(corner, |r| r.max(corner))
}

/// The counterweight in plan: from `front` back to its arc of radius `tail`, `half_w` either side.
pub(crate) fn counterweight_plan(s: &mut Sink, front: f64, tail: f64, half_w: f64) {
    let half_w = half_w.min(tail * 0.95);
    let phi = (half_w / tail).asin();
    let back = -(tail * phi.cos());
    let pts = vec![Vec2::new(back, half_w), Vec2::new(front, half_w), Vec2::new(front, -half_w), Vec2::new(back, -half_w)];
    s.part(Part::Counterweight).poly(Piece::Slab, pts, false).arc(
        Piece::Slab,
        Vec2::ZERO,
        tail,
        std::f64::consts::PI - phi,
        std::f64::consts::PI + phi,
    );
}

#[cfg(test)]
mod tests;
