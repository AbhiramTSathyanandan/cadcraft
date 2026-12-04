//! The one table of minimums, maximums and defaults for every crane type.
//!
//! PROVISIONAL: these are sensible engineering ranges, not brochure data. They are to be
//! reviewed and tuned against manufacturer dimension pages. The defaults of the four types the
//! ERP's lift-plan sheet draws (all-terrain, wheeled lattice, crawler lattice, crawler
//! telescopic) follow its class defaults (`recipe/defaults.rs`: carrier length 12, width 2.55,
//! pad 0.6, five axles; track length 9, gauge 7, shoe 1.2), so `default_for` draws the
//! sheet's crane. A field a type does not take is a fixed range (`min == max == def`), so
//! clamping resets it.

use crate::params::{CraneType, JibKind, OutriggerPosition};

/// A range of metres or degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub min: f64,
    pub max: f64,
    pub def: f64,
}

impl Range {
    pub const fn new(min: f64, max: f64, def: f64) -> Range {
        Range { min, max, def }
    }

    /// A field the type does not take: always `v`.
    pub const fn fixed(v: f64) -> Range {
        Range { min: v, max: v, def: v }
    }

    /// `v` made valid: a non-finite value becomes the default, then it is held in range.
    pub fn fix(self, v: f64) -> f64 {
        self.fix_within(v, self.max)
    }

    /// Like [`fix`](Range::fix) with a tighter maximum (never below the minimum).
    pub fn fix_within(self, v: f64, max: f64) -> f64 {
        let hi = max.min(self.max).max(self.min);
        let v = if v.is_finite() { v } else { self.def };
        v.clamp(self.min, hi)
    }
}

/// A range of counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Steps {
    pub min: u32,
    pub max: u32,
    pub def: u32,
}

impl Steps {
    pub const fn new(min: u32, max: u32, def: u32) -> Steps {
        Steps { min, max, def }
    }

    pub const fn fixed(v: u32) -> Steps {
        Steps { min: v, max: v, def: v }
    }

    pub fn fix(self, v: u32) -> u32 {
        v.clamp(self.min, self.max)
    }
}

/// Everything a crane type allows.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub chassis_length: Range,
    pub chassis_width: Range,
    pub axles: Steps,
    pub track_gauge: Range,
    pub track_shoe: Range,
    pub mast_height: Range,
    pub articulation: Range,
    pub boom_length: Range,
    pub boom_angle: Range,
    pub boom_sections: Steps,
    /// Trolley position along the boom; never beyond the boom length.
    pub trolley: Range,
    /// Jib kinds the type takes; empty means no jib. The first is the default kind.
    pub jib_kinds: &'static [JibKind],
    pub jib_length: Range,
    pub jib_offset: Range,
    /// A luffing jib's offset range, wider than a fixed one's.
    pub jib_offset_luffing: Range,
    pub slabs: Steps,
    pub carbody: bool,
    pub counter_jib: Range,
    pub superlift: bool,
    pub superlift_mast: Range,
    pub superlift_radius: Range,
    /// Outrigger positions the type takes; the first is the default.
    pub outriggers: &'static [OutriggerPosition],
    pub pad: Range,
    pub hook_drop: Range,
    /// The hook can drop from the boom tip; towers and mobile towers add the mast height.
    pub mast_adds_tip_height: bool,
    /// The upper works slew. False for a type whose boom is fixed to its carrier (pick-and-carry,
    /// Task 4.6); such a type offers no slew grip.
    pub slews: bool,
    /// Mats may be laid under the tracks (Phase 4 Open question 11): the `mats` switch then
    /// stands for track mats, with no outriggers.
    pub track_mats: bool,
}

use JibKind::{FixedFly, Luffing, SwingAway};
use OutriggerPosition::{Full, Half, Retracted};

const NO_OUTRIGGERS: &[OutriggerPosition] = &[OutriggerPosition::None];
const ALL_OUTRIGGERS: &[OutriggerPosition] = &[Full, Half, Retracted, OutriggerPosition::None];
const LEGS: &[OutriggerPosition] = &[Full, Half, Retracted];

/// A type that takes nothing: every field fixed. Types override what they use.
fn base() -> Limits {
    Limits {
        chassis_length: Range::fixed(0.0),
        chassis_width: Range::fixed(0.0),
        axles: Steps::fixed(0),
        track_gauge: Range::fixed(0.0),
        track_shoe: Range::fixed(0.0),
        mast_height: Range::fixed(0.0),
        articulation: Range::fixed(0.0),
        boom_length: Range::new(5.0, 200.0, 30.0),
        boom_angle: Range::new(0.0, 85.0, 60.0),
        boom_sections: Steps::fixed(1),
        trolley: Range::fixed(0.0),
        jib_kinds: &[],
        jib_length: Range::fixed(0.0),
        jib_offset: Range::fixed(0.0),
        jib_offset_luffing: Range::fixed(0.0),
        slabs: Steps::fixed(0),
        carbody: false,
        counter_jib: Range::fixed(0.0),
        superlift: false,
        superlift_mast: Range::fixed(0.0),
        superlift_radius: Range::fixed(0.0),
        outriggers: NO_OUTRIGGERS,
        pad: Range::fixed(0.0),
        hook_drop: Range::new(0.0, f64::MAX, 4.0),
        mast_adds_tip_height: false,
        slews: true,
        track_mats: false,
    }
}

/// The steepest boom the ERP's lift planner solves (owner ruling 2026-12-03), for the types it
/// maps: all-terrain, crawler telescopic, crawler lattice and wheeled lattice. A pose the ERP sends
/// up to this angle is kept exactly. The other types keep 85° (rough-terrain and truck-mounted
/// telescopic booms, the mini spider), or their own lower luffing limits.
pub const ERP_MAX_BOOM_ANGLE: f64 = 88.0;

/// The limits of `t`.
pub fn limits(t: CraneType) -> Limits {
    let b = base();
    let jib = Range::new(4.0, 100.0, 10.0);
    let offset = Range::new(0.0, 60.0, 0.0);
    // A luffing jib luffs further (Phase 4: 0° to 75°, provisional).
    let luffing = Range::new(0.0, 75.0, 15.0);
    match t {
        CraneType::AllTerrain => Limits {
            chassis_length: Range::new(6.0, 20.0, 12.0),
            chassis_width: Range::new(2.2, 3.2, 2.55),
            axles: Steps::new(2, 9, 5),
            boom_length: Range::new(8.0, 120.0, 40.0),
            boom_sections: Steps::new(1, 9, 5),
            jib_kinds: &[FixedFly, SwingAway, Luffing],
            jib_length: Range::new(5.0, 80.0, 12.0),
            jib_offset: offset,
            jib_offset_luffing: luffing,
            slabs: Steps::new(0, 20, 4),
            superlift: true,
            // An all-terrain superlift is boom guying (Phase 4 ruling 3): the mast is the guying
            // struts' length, and it has no ground radius.
            superlift_mast: Range::new(4.0, 15.0, 8.0),
            superlift_radius: Range::fixed(0.0),
            outriggers: ALL_OUTRIGGERS,
            pad: Range::new(0.4, 1.5, 0.6),
            boom_angle: Range::new(0.0, ERP_MAX_BOOM_ANGLE, 60.0),
            ..b
        },
        CraneType::RoughTerrain => Limits {
            // Grove RT540E class (published): carrier length and width are the defaults.
            chassis_length: Range::new(6.0, 14.0, crate::recipe::defaults::RT_LEN),
            chassis_width: Range::new(2.4, 3.5, crate::recipe::defaults::RT_W),
            axles: Steps::fixed(2),
            boom_length: Range::new(6.0, 70.0, 30.0),
            boom_sections: Steps::new(2, 7, 4),
            jib_kinds: &[SwingAway],
            jib_length: Range::new(4.0, 30.0, 8.0),
            jib_offset: offset,
            slabs: Steps::fixed(1),
            outriggers: ALL_OUTRIGGERS,
            pad: Range::new(0.4, 1.2, 0.7),
            ..b
        },
        CraneType::TruckMounted => Limits {
            // LTF 1060-4.1 brochure p. 2: the truck's length and width are the defaults.
            chassis_length: Range::new(7.0, 14.0, crate::recipe::defaults::TRUCK_LEN),
            chassis_width: Range::new(2.3, 2.6, crate::recipe::defaults::TRUCK_W),
            axles: Steps::new(2, 5, 4),
            boom_length: Range::new(8.0, 70.0, 29.1),
            boom_sections: Steps::new(2, 7, 4),
            jib_kinds: &[SwingAway],
            jib_length: Range::new(4.0, 25.0, 7.0),
            jib_offset: offset,
            slabs: Steps::new(0, 2, 1),
            outriggers: ALL_OUTRIGGERS,
            pad: Range::new(0.3, 1.0, 0.6),
            ..b
        },
        CraneType::CrawlerLattice => Limits {
            track_mats: true,
            chassis_length: Range::new(4.0, 20.0, 9.0),
            track_gauge: Range::new(3.0, 12.0, 7.0),
            track_shoe: Range::new(0.6, 2.5, 1.2),
            boom_length: Range::new(10.0, 200.0, 60.0),
            boom_angle: Range::new(0.0, ERP_MAX_BOOM_ANGLE, 75.0),
            jib_kinds: &[FixedFly, Luffing],
            jib_length: jib,
            jib_offset: offset,
            jib_offset_luffing: luffing,
            slabs: Steps::new(0, 30, 6),
            carbody: true,
            superlift: true,
            superlift_mast: Range::new(8.0, 60.0, 20.0),
            superlift_radius: Range::new(4.0, 40.0, 15.0),
            ..b
        },
        CraneType::CrawlerTelescopic => Limits {
            track_mats: true,
            chassis_length: Range::new(3.0, 12.0, 9.0),
            track_gauge: Range::new(2.0, 8.0, 7.0),
            track_shoe: Range::new(0.5, 1.5, 1.2),
            boom_length: Range::new(6.0, 60.0, 25.0),
            boom_sections: Steps::new(2, 8, 4),
            boom_angle: Range::new(0.0, ERP_MAX_BOOM_ANGLE, 60.0),
            jib_kinds: &[SwingAway],
            jib_length: Range::new(4.0, 25.0, 7.0),
            jib_offset: offset,
            slabs: Steps::new(0, 10, 2),
            ..b
        },
        CraneType::WheeledLattice => Limits {
            chassis_length: Range::new(6.0, 20.0, 12.0),
            chassis_width: Range::new(2.5, 4.0, 2.55),
            axles: Steps::new(4, 9, 5),
            boom_length: Range::new(10.0, 150.0, 50.0),
            boom_angle: Range::new(0.0, ERP_MAX_BOOM_ANGLE, 70.0),
            jib_kinds: &[FixedFly, Luffing],
            jib_length: jib,
            jib_offset: offset,
            jib_offset_luffing: luffing,
            slabs: Steps::new(0, 20, 4),
            superlift: true,
            superlift_mast: Range::new(6.0, 50.0, 18.0),
            superlift_radius: Range::new(4.0, 35.0, 14.0),
            outriggers: ALL_OUTRIGGERS,
            pad: Range::new(0.4, 1.5, 0.6),
            ..b
        },
        CraneType::Tower => Limits {
            // Potain MDT 178 class (research note): cross frame 5.0 m (estimated); the trolley
            // from the mast face to short of the jib tip (`clamped` holds it on the jib).
            chassis_width: Range::new(2.0, 12.0, crate::recipe::defaults::TOWER_FRAME_W),
            mast_height: Range::new(5.0, 250.0, 40.0),
            boom_length: Range::new(10.0, 100.0, 50.0),
            boom_angle: Range::fixed(0.0),
            trolley: Range::new(crate::recipe::defaults::TOWER_MAST_W / 2.0 + crate::recipe::defaults::TROLLEY_CLEAR, 100.0, 20.0),
            slabs: Steps::new(0, 16, 4),
            counter_jib: Range::new(5.0, 40.0, 15.0),
            hook_drop: Range::new(0.0, f64::MAX, 8.0),
            mast_adds_tip_height: true,
            ..b
        },
        CraneType::MobileTower => Limits {
            // Liebherr MK 88-4.1 class (research note): carrier length and width and the 45 m
            // jib published, the 28 m mast estimated; the hook hangs from a trolley on the jib
            // (Phase 4 ruling), measured along the jib from the mast, short of its tip.
            chassis_length: Range::new(8.0, 16.0, crate::recipe::defaults::MT_LEN),
            chassis_width: Range::new(2.4, 3.0, crate::recipe::defaults::MT_W),
            axles: Steps::new(3, 6, 4),
            mast_height: Range::new(8.0, 60.0, 28.0),
            boom_length: Range::new(8.0, 50.0, 45.0),
            boom_angle: Range::new(0.0, 30.0, 0.0),
            trolley: Range::new(2.0, 50.0, 15.0),
            slabs: Steps::new(0, 8, 2),
            outriggers: ALL_OUTRIGGERS,
            pad: Range::new(0.4, 1.2, 0.7),
            hook_drop: Range::new(0.0, f64::MAX, 8.0),
            mast_adds_tip_height: true,
            ..b
        },
        CraneType::MiniSpider => Limits {
            // `mats` on the spider means mats under the leg pads only: on its legs its tracks are
            // lifted clear, so no track mats. Maeda MC285C-3 (published): body length and width.
            track_mats: false,
            chassis_length: Range::new(1.5, 4.0, crate::recipe::defaults::SPIDER_LEN),
            chassis_width: Range::new(0.6, 2.0, crate::recipe::defaults::SPIDER_W),
            track_gauge: Range::new(0.4, 1.6, crate::recipe::defaults::SPIDER_GAUGE),
            track_shoe: Range::new(0.1, 0.5, 0.2),
            boom_length: Range::new(2.0, 20.0, 8.0),
            boom_angle: Range::new(0.0, 85.0, 45.0),
            // Five sections (estimated): three 2.4 m sections cannot reach the 8 m default.
            boom_sections: Steps::new(1, 6, 5),
            jib_kinds: &[FixedFly],
            jib_length: Range::new(1.0, 6.0, 2.0),
            jib_offset: offset,
            outriggers: LEGS,
            pad: Range::new(0.1, 0.6, 0.3),
            ..b
        },
        CraneType::PickAndCarry => Limits {
            // Terex Franna AT-15 (published): carrier length and width. The boom is fixed to the
            // rear body: no slew.
            chassis_length: Range::new(5.0, 13.0, crate::recipe::defaults::PNC_LEN),
            chassis_width: Range::new(2.0, 3.0, crate::recipe::defaults::PNC_W),
            axles: Steps::fixed(2),
            slews: false,
            articulation: Range::new(-40.0, 40.0, 0.0),
            boom_length: Range::new(3.0, 25.0, 10.0),
            boom_angle: Range::new(0.0, 60.0, 30.0),
            boom_sections: Steps::new(1, 5, 3),
            slabs: Steps::fixed(1),
            ..b
        },
    }
}

/// Longest label a load may carry, in characters.
pub const MAX_LABEL_CHARS: usize = 200;

/// Limits of the loads, rigging and site objects (same provisional status as the crane table).
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectLimits {
    pub load_width: Range,
    pub load_height: Range,
    pub load_length: Range,
    pub rigging_length: Range,
    pub rigging_spread: Range,
    /// A beam's drop slings.
    pub rigging_drop: Range,
    pub site_width: Range,
    pub site_height: Range,
    /// A site object's plan extent across.
    pub site_depth: Range,
}

pub fn object_limits() -> ObjectLimits {
    let size = |def| Range::new(0.1, 500.0, def);
    ObjectLimits {
        load_width: size(2.0),
        load_height: size(2.0),
        load_length: size(4.0),
        rigging_length: size(4.0),
        rigging_spread: Range::new(0.0, 50.0, 2.0),
        rigging_drop: Range::new(0.1, 50.0, 1.0),
        site_width: size(10.0),
        site_height: size(6.0),
        site_depth: size(6.0),
    }
}

/// The drawable range of each of the engineer's own dimensions a crane type uses
/// ([`crate::DimField`]); a dimension the type does not use is not listed. PROVISIONAL, like
/// the table above: these are the ranges Craneye CAD can draw, not a catalogue of cranes. A
/// dimension that stands for one of the fields above (a carrier length is the chassis length)
/// has that field's range, so the two can never disagree. Each default is the class constant the
/// recipe draws with (`recipe/defaults.rs`), for reference: a recipe never falls back to it.
pub fn dim_limits(t: CraneType) -> Vec<(crate::DimField, Range)> {
    use crate::DimField as F;
    use crate::recipe::defaults as d;
    let l = limits(t);
    let steps = |s: Steps| Range::new(f64::from(s.min), f64::from(s.max), f64::from(s.def));
    let carrier = |slew: Range, tail: Range, long: Range, trans: Range| {
        vec![
            (F::CarrierLength, l.chassis_length),
            (F::CarrierWidth, l.chassis_width),
            (F::SlewCentreFromFront, slew),
            (F::TailSwing, tail),
            (F::OutriggerSpreadLong, long),
            (F::OutriggerSpreadTrans, trans),
        ]
    };
    let pivot = |h: Range, x: Range| vec![(F::BoomPivotHeight, h), (F::BoomPivotOffset, x)];
    let tracks = vec![(F::TrackLength, l.chassis_length), (F::TrackGauge, l.track_gauge), (F::TrackShoe, l.track_shoe)];
    let mut out = match t {
        CraneType::AllTerrain | CraneType::WheeledLattice => {
            let mut v = carrier(
                Range::new(2.0, 18.0, l.chassis_length.def * d::SLEW_FROM_FRONT),
                Range::new(2.0, 10.0, d::AT.tail),
                Range::new(3.0, 15.0, d::AT.or_front + d::AT.or_rear),
                Range::new(2.5, 12.0, d::AT.or_trans),
            );
            v.push((F::Axles, steps(l.axles)));
            v.extend(pivot(Range::new(1.5, 6.0, d::AT.pivot_h), Range::new(-4.0, 4.0, d::AT.pivot_x)));
            v
        }
        CraneType::RoughTerrain => {
            let mut v = carrier(
                Range::new(1.0, 13.0, d::RT_LEN / 2.0),
                Range::new(2.0, 8.0, d::RT_TAIL),
                Range::new(2.0, 12.0, d::RT_OR_LONG),
                Range::new(2.5, 10.0, d::RT_OR_TRANS),
            );
            v.extend(pivot(Range::new(1.5, 5.0, d::RT_PIVOT_H), Range::new(-4.0, 2.0, d::RT_PIVOT_X)));
            v
        }
        CraneType::TruckMounted => {
            let mut v = carrier(
                Range::new(2.0, 14.0, d::TRUCK_SLEW_FROM_FRONT),
                Range::new(1.5, 8.0, d::TRUCK_TAIL),
                Range::new(3.0, 12.0, d::TRUCK_OR_FRONT + d::TRUCK_OR_REAR),
                Range::new(2.5, 10.0, d::TRUCK_OR_TRANS),
            );
            v.push((F::Axles, steps(l.axles)));
            v.extend(pivot(Range::new(2.0, 6.0, d::TRUCK_PIVOT_H), Range::new(-5.0, 2.0, d::TRUCK_PIVOT_X)));
            v
        }
        CraneType::MobileTower => {
            let mut v = carrier(
                Range::new(2.0, 16.0, d::MT_SLEW_FROM_FRONT),
                Range::new(1.5, 8.0, d::MT_HOUSE_REAR.hypot(d::MT_HOUSE_HALF_W)),
                Range::new(3.0, 14.0, d::MT_OR_LONG),
                Range::new(2.5, 12.0, d::MT_OR_TRANS),
            );
            v.push((F::Axles, steps(l.axles)));
            v.push((F::MastHeight, l.mast_height));
            v
        }
        CraneType::CrawlerLattice | CraneType::CrawlerTelescopic => {
            let mut v = tracks;
            v.push((F::TailSwing, Range::new(3.0, 20.0, d::CR.tail)));
            v.extend(pivot(Range::new(1.5, 8.0, d::CR.pivot_h), Range::new(-3.0, 5.0, d::CR.pivot_x)));
            v
        }
        CraneType::MiniSpider => {
            let mut v = vec![(F::BodyLength, l.chassis_length), (F::CarrierWidth, l.chassis_width)];
            v.extend([
                (F::TrackLength, Range::new(0.5, 4.0, d::SPIDER_LEN * d::SPIDER_TRACK_SHARE)),
                (F::TrackGauge, l.track_gauge),
                (F::TrackShoe, l.track_shoe),
            ]);
            v.push((F::TailSwing, Range::new(0.6, 3.0, d::SPIDER_TURRET_REAR.hypot(d::SPIDER_TURRET_HALF_W))));
            v.extend([(F::LegReach, Range::new(1.0, 8.0, d::SPIDER_REACH)), (F::LegAngle, Range::new(20.0, 85.0, d::SPIDER_SPLAY_DEG))]);
            v.extend(pivot(Range::new(0.5, 3.0, d::SPIDER_PIVOT_H), Range::new(-2.0, 1.0, d::SPIDER_PIVOT_X)));
            v
        }
        CraneType::PickAndCarry => {
            let mut v = vec![
                (F::FrontBody, Range::new(1.0, 8.0, d::PNC_JOINT_TO_FRONT)),
                (F::RearBody, Range::new(1.0, 10.0, d::PNC_LEN - d::PNC_JOINT_TO_FRONT)),
                (F::CarrierWidth, l.chassis_width),
            ];
            v.extend(pivot(Range::new(1.0, 5.0, d::PNC_PIVOT_H), Range::new(-5.0, 0.0, d::PNC_PIVOT_X)));
            v
        }
        CraneType::Tower => vec![(F::MastHeight, l.mast_height), (F::CounterJib, l.counter_jib)],
    };
    if l.superlift && l.superlift_mast.min < l.superlift_mast.max {
        out.push((F::SuperliftMast, l.superlift_mast));
    }
    if l.superlift && l.superlift_radius.min < l.superlift_radius.max {
        out.push((F::SuperliftRadius, l.superlift_radius));
    }
    out.sort_by_key(|(f, _)| *f);
    out
}

/// The drawable range of dimension `f` on type `t`; `None` when the type does not use it.
pub fn dim_range(t: CraneType, f: crate::DimField) -> Option<Range> {
    dim_limits(t).into_iter().find(|(g, _)| *g == f).map(|(_, r)| r)
}
