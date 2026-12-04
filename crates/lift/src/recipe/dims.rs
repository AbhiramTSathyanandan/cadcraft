//! The engineer's own dimensions: which ones a crane type uses, what each recipe draws with them,
//! and which ones were outside the drawable range and drawn at its limit.
//!
//! A crane without `dims` draws exactly as before: every recipe asks [`given`], which answers
//! `None` and leaves the recipe on its class default. A dimension that stands for a field the
//! crane already has (a carrier length is `chassis.lengthM`) is written into that field by
//! [`settle`] when the crane is clamped, so the two never disagree; the others are read here.

use crate::limits::{dim_range, limits};
use crate::params::{CraneParams, CraneType, DimField};

use super::outriggers::Style;
use super::{Kind, carrier, crawler, kind, mini_spider, mobile_tower, outrigger_style, pick_and_carry, rough_terrain, truck_mounted};

/// The dimensions of `c`, held to what its type uses: not-a-number and unused ones removed (a
/// front body without its rear body is unused: they make the carrier length together), the ones
/// that stand for another field written into it. The values themselves are kept as asked.
pub(crate) fn settle(c: &mut CraneParams) {
    let Some(mut dims) = c.dims.take() else { return };
    let t = c.crane_type;
    for (f, v) in dims.given() {
        if !v.is_finite() || dim_range(t, f).is_none() {
            dims.set(f, None);
        }
    }
    if dims.front_body_m.is_some() != dims.rear_body_m.is_some() {
        dims.front_body_m = None;
        dims.rear_body_m = None;
    }
    if c.superlift.is_none() {
        dims.superlift_radius_m = None;
        dims.superlift_mast_m = None;
    }
    if dims.given().is_empty() {
        return;
    }
    let crawler = matches!(t, CraneType::CrawlerLattice | CraneType::CrawlerTelescopic);
    if let Some(v) = dims.carrier_length_m.or(dims.body_length_m).or(dims.track_length_m.filter(|_| crawler)) {
        c.chassis.length_m = v;
    }
    if let (Some(front), Some(rear)) = (dims.front_body_m, dims.rear_body_m) {
        c.chassis.length_m = front + rear;
    }
    if let Some(v) = dims.carrier_width_m {
        c.chassis.width_m = v;
    }
    if let Some(v) = dims.axles {
        c.chassis.axles = v;
    }
    if let Some(v) = dims.track_gauge_m {
        c.chassis.track_gauge_m = v;
    }
    if let Some(v) = dims.track_shoe_m {
        c.chassis.track_shoe_m = v;
    }
    if let Some(v) = dims.mast_height_m {
        c.chassis.mast_height_m = v;
    }
    if let Some(v) = dims.counter_jib_m {
        c.counterweight.counter_jib_m = v;
    }
    if let Some(s) = c.superlift.as_mut() {
        s.radius_m = dims.superlift_radius_m.unwrap_or(s.radius_m);
        s.mast_m = dims.superlift_mast_m.unwrap_or(s.mast_m);
    }
    c.dims = Some(dims);
}

/// The engineer's value of `f`, held to the type's drawable range; `None` when not given (the
/// recipe then draws its class default) or not used by the type.
pub(crate) fn given(c: &CraneParams, f: DimField) -> Option<f64> {
    let v = c.dims.as_ref()?.get(f).filter(|v| v.is_finite())?;
    Some(dim_range(c.crane_type, f)?.fix(v))
}

/// The outrigger spread along and across, and the spider's leg reach and splay, as drawn.
fn outrigger_dims(c: &CraneParams, f: DimField) -> Option<f64> {
    match (outrigger_style(c)?, f) {
        (Style::Box { stations: [a, b], .. } | Style::BoxWithFrontJack { stations: [a, b], .. }, DimField::OutriggerSpreadLong) => Some(a - b),
        (Style::Box { full_span, .. } | Style::BoxWithFrontJack { full_span, .. }, DimField::OutriggerSpreadTrans) => Some(full_span),
        (Style::SpiderLegs { reach_full, .. }, DimField::LegReach) => Some(reach_full),
        (Style::SpiderLegs { splay_deg, .. }, DimField::LegAngle) => Some(splay_deg),
        _ => None,
    }
}

/// The boom foot pin of `c` (above the ground the machine stands on, before mats or legs lift it).
fn pivot(c: &CraneParams) -> Option<cadcraft_geom::Vec2> {
    Some(match kind(c.crane_type) {
        Kind::Carrier(_) => carrier::pivot(c),
        Kind::Crawler(_) => crawler::pivot(c),
        Kind::TruckMounted => truck_mounted::pivot(c),
        Kind::RoughTerrain => rough_terrain::pivot(c),
        Kind::MiniSpider => mini_spider::pivot(c),
        Kind::PickAndCarry => pick_and_carry::pivot(c),
        Kind::Tower | Kind::MobileTower => return None,
    })
}

/// The tail swing as the engineer's dimension means it: the counterweight's radius behind the
/// slew centre, or, with no counterweight block of its own, the house's rear corner.
fn tail(c: &CraneParams) -> Option<f64> {
    Some(match kind(c.crane_type) {
        Kind::Carrier(_) => carrier::tail_radius(c),
        Kind::Crawler(_) => crawler::tail_radius(c),
        Kind::TruckMounted => truck_mounted::tail_radius(c),
        Kind::RoughTerrain => rough_terrain::tail_radius(c),
        Kind::MiniSpider => mini_spider::frame(c).tail,
        Kind::MobileTower => mobile_tower::frame(c).tail,
        Kind::PickAndCarry | Kind::Tower => return None,
    })
}

fn slew_from_front(c: &CraneParams) -> Option<f64> {
    Some(match kind(c.crane_type) {
        Kind::Carrier(_) => carrier::slew_from_front(c),
        Kind::TruckMounted => truck_mounted::slew_from_front(c),
        Kind::RoughTerrain => rough_terrain::slew_from_front(c),
        Kind::MobileTower => mobile_tower::slew_from_front(c),
        _ => return None,
    })
}

/// What `c` (clamped) draws for `f`.
fn drawn(c: &CraneParams, f: DimField) -> Option<f64> {
    let crawler = matches!(kind(c.crane_type), Kind::Crawler(_));
    match f {
        DimField::CarrierLength | DimField::BodyLength => Some(c.chassis.length_m),
        DimField::TrackLength if crawler => Some(c.chassis.length_m),
        DimField::TrackLength => Some(mini_spider::track_len(c)),
        DimField::CarrierWidth => Some(c.chassis.width_m),
        DimField::Axles => Some(f64::from(c.chassis.axles)),
        DimField::FrontBody => Some(pick_and_carry::front_body(c)),
        DimField::RearBody => Some(c.chassis.length_m - pick_and_carry::front_body(c)),
        // A spider's tracks stay inside its body: the gauge drawn may be less than asked.
        DimField::TrackGauge if c.crane_type == CraneType::MiniSpider => Some(mini_spider::track_y(c) * 2.0),
        DimField::TrackGauge => Some(c.chassis.track_gauge_m),
        DimField::TrackShoe => Some(c.chassis.track_shoe_m),
        DimField::BoomPivotHeight => pivot(c).map(|p| p.y),
        DimField::BoomPivotOffset => pivot(c).map(|p| p.x),
        DimField::SlewCentreFromFront => slew_from_front(c),
        DimField::TailSwing => tail(c),
        DimField::OutriggerSpreadLong | DimField::OutriggerSpreadTrans | DimField::LegReach | DimField::LegAngle => outrigger_dims(c, f),
        DimField::MastHeight => Some(c.chassis.mast_height_m),
        DimField::CounterJib => Some(c.counterweight.counter_jib_m),
        DimField::SuperliftRadius => Some(c.superlift.map_or(limits(c.crane_type).superlift_radius.def, |s| s.radius_m)),
        DimField::SuperliftMast => Some(c.superlift.map_or(limits(c.crane_type).superlift_mast.def, |s| s.mast_m)),
    }
}

/// Every dimension `c`'s type uses, with the value drawn: the engineer's where given (held to
/// the drawable range), the type's default shape otherwise.
pub fn effective_dims(c: &CraneParams) -> Vec<(DimField, f64)> {
    let c = c.clone().clamped();
    crate::limits::dim_limits(c.crane_type).into_iter().filter_map(|(f, _)| drawn(&c, f).map(|v| (f, v))).collect()
}

/// A dimension the engineer gave that is drawn at another value: outside the drawable range, or
/// further than the carrier it stands on allows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClampedDim {
    pub field: DimField,
    pub asked: f64,
    pub drawn: f64,
}

/// The dimensions of `c` that are not drawn as asked. Nothing is moved silently: this is what
/// `lift.inspect`, `lift.set` and Properties report.
pub fn clamped_dims(c: &CraneParams) -> Vec<ClampedDim> {
    let c = c.clone().clamped();
    let Some(dims) = c.dims.as_deref() else { return Vec::new() };
    dims.given()
        .into_iter()
        .filter_map(|(f, asked)| drawn(&c, f).map(|drawn| ClampedDim { field: f, asked, drawn }))
        .filter(|d| (d.asked - d.drawn).abs() > 1e-9)
        .collect()
}

/// The dimensions in `dims` that type `t` does not use, by field: for a refusal that names them.
pub fn dims_not_used(t: CraneType, dims: &crate::params::CraneDims) -> Vec<DimField> {
    dims.given().into_iter().map(|(f, _)| f).filter(|f| dim_range(t, *f).is_none()).collect()
}
