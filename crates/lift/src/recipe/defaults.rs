//! The proportions the four ported crane types are drawn with, copied from the ERP's lift-plan
//! sheet so the editor and the sheet draw the same crane.
//!
//! The class-default tables `AT` (wheeled carrier) and `CR` (crawler) are copied verbatim from
//! `backend/apps/api/src/lib/lift-plan-v2/drawing.ts` at `origin/development` (74c6bb3), lines
//! 15-40; `defaults_match_erp_class_defaults` compares them with that file. The remaining
//! numbers come from the code of the same file and from the SVG sheet
//! `erp-webapp/apps/web/src/components/lift-plan-v2/LiftPlanSheet.tsx` (0a87e457); each
//! names its source. Numbers marked "Craneye" have no ERP counterpart (the sheet does not
//! draw that piece) and are our own proportions.
//!
//! All metres. Shapes only: nothing here is a capacity, weight or model figure.

/// `const AT` in drawing.ts: a wheeled carrier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CarrierDefaults {
    /// Boom foot pin, from the slew centre along the boom direction (negative: behind it).
    pub pivot_x: f64,
    /// Boom foot pin height above ground.
    pub pivot_h: f64,
    pub boom_depth: f64,
    pub tyre_r: f64,
    pub deck_h: f64,
    pub carrier_w: f64,
    /// Tail swing: slew centre to the back of the counterweight.
    pub tail: f64,
    pub carrier_l: f64,
    /// Retracted (base section) length of a telescopic boom.
    pub boom_base: f64,
    pub or_front: f64,
    pub or_rear: f64,
    /// Outrigger transverse base, fully extended.
    pub or_trans: f64,
    pub pad: f64,
}

pub const AT: CarrierDefaults = CarrierDefaults {
    pivot_x: -1.4,
    pivot_h: 2.9,
    boom_depth: 0.9,
    tyre_r: 0.68,
    deck_h: 1.7,
    carrier_w: 2.55,
    tail: 4.2,
    carrier_l: 12.0,
    boom_base: 11.0,
    or_front: 4.5,
    or_rear: 3.0,
    or_trans: 7.0,
    pad: 0.6,
};

/// `const CR` in drawing.ts: a crawler.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CrawlerDefaults {
    /// Boom foot pin, in front of the slew centre.
    pub pivot_x: f64,
    pub pivot_h: f64,
    pub boom_depth: f64,
    pub track_h: f64,
    pub track_l: f64,
    pub gauge: f64,
    pub shoe: f64,
    pub tail: f64,
}

pub const CR: CrawlerDefaults =
    CrawlerDefaults { pivot_x: 1.5, pivot_h: 3.2, boom_depth: 2.2, track_h: 1.6, track_l: 9.0, gauge: 7.0, shoe: 1.2, tail: 7.0 };

#[cfg(test)]
impl CarrierDefaults {
    /// Every field under its name in drawing.ts, for the comparison test.
    pub fn fields(&self) -> [(&'static str, f64); 13] {
        [
            ("pivotX", self.pivot_x),
            ("pivotH", self.pivot_h),
            ("boomDepth", self.boom_depth),
            ("tyreR", self.tyre_r),
            ("deckH", self.deck_h),
            ("carrierW", self.carrier_w),
            ("tail", self.tail),
            ("carrierL", self.carrier_l),
            ("boomBase", self.boom_base),
            ("orFront", self.or_front),
            ("orRear", self.or_rear),
            ("orTrans", self.or_trans),
            ("pad", self.pad),
        ]
    }
}

#[cfg(test)]
impl CrawlerDefaults {
    /// Every field under its name in drawing.ts, for the comparison test.
    pub fn fields(&self) -> [(&'static str, f64); 8] {
        [
            ("pivotX", self.pivot_x),
            ("pivotH", self.pivot_h),
            ("boomDepth", self.boom_depth),
            ("trackH", self.track_h),
            ("trackL", self.track_l),
            ("gauge", self.gauge),
            ("shoe", self.shoe),
            ("tail", self.tail),
        ]
    }
}

// ── carrier, from the code of drawing.ts ──

/// Slew centre from the carrier front, as a share of the carrier length (drawing.ts line 143).
pub const SLEW_FROM_FRONT: f64 = 0.66;
/// First axle from the front and the axle pitch when none are measured (drawing.ts line 115).
pub const AXLE_FIRST: f64 = 2.4;
pub const AXLE_PITCH: f64 = 1.8;
/// Craneye: the last axle stays at least this far from the carrier's rear end, so a long axle
/// count on a short carrier closes the pitch up instead of running off the back.
pub const AXLE_REAR_MARGIN: f64 = 1.0;

// ── carrier, from CarrierBase in LiftPlanSheet.tsx (lines 701-766) ──

/// Wheels lifted off the ground when the crane stands on its outriggers.
pub const WHEEL_LIFT: f64 = 0.15;
/// Body underside: tyre radius times this above the wheel lift.
pub const BODY_UNDER_TYRE: f64 = 0.9;
pub const HUB_RATIO: f64 = 0.45;
/// Superstructure top above the deck (`ssH = deckH + 1.1`).
pub const CARRIER_HOUSE_H: f64 = 1.1;
/// House front, from the slew centre (`x = -2.2 + 3.4`).
pub const CARRIER_HOUSE_FRONT: f64 = 1.2;
/// Counterweight block: depth and height at the default slab count.
pub const CARRIER_CW_DEPTH: f64 = 1.4;
pub const CARRIER_CW_H: f64 = 1.5;
/// Craneye: the sheet's block is one piece; we split it into the all-terrain's default four slabs.
pub const CARRIER_CW_SLABS: u32 = 4;
/// Crane cab on the superstructure: x from, x to, height.
pub const CRANE_CAB_X0: f64 = -0.2;
pub const CRANE_CAB_X1: f64 = 1.1;
pub const CRANE_CAB_H: f64 = 1.6;
/// Driver cab at the carrier front: length, roof height, nose rake.
pub const DRIVER_CAB_L: f64 = 2.1;
pub const DRIVER_CAB_H: f64 = 1.55;
pub const DRIVER_CAB_NOSE_H: f64 = 1.25;
pub const DRIVER_CAB_RAKE: f64 = 0.4;
/// Outrigger jack half-width, pad thickness, mat thickness and overhang.
pub const JACK_HALF_W: f64 = 0.18;
pub const PAD_T: f64 = 0.12;
pub const MAT_T: f64 = 0.06;
pub const MAT_OVERHANG: f64 = 0.3;
/// Craneye: a retracted jack stops this far above the ground.
pub const JACK_STOWED_CLEARANCE: f64 = 0.45;

// ── crawler, from CrawlerBase in LiftPlanSheet.tsx (lines 768-828) ──

/// Idler and sprocket radius, as a share of the track height.
pub const TRACK_WHEEL_RATIO: f64 = 0.38;
/// Carbody half length and height (`x = -2.5 .. 2.5`, `ssH = H + 1.0`).
pub const CARBODY_HALF_L: f64 = 2.5;
pub const CARBODY_H: f64 = 1.0;
/// House height and front.
pub const CRAWLER_HOUSE_H: f64 = 1.6;
pub const CRAWLER_HOUSE_FRONT: f64 = 2.0;
/// Craneye: the sheet draws no crawler cab; ours stands at the house front, this long and tall,
/// with a raked windscreen.
pub const CRAWLER_CAB_L: f64 = 1.3;
pub const CRAWLER_CAB_H: f64 = 2.1;
pub const CRAWLER_CAB_RAKE: f64 = 0.45;
/// Counterweight stack depth and height at the default slab count.
pub const CRAWLER_CW_DEPTH: f64 = 2.4;
pub const CRAWLER_CW_H: f64 = 4.0;
/// Craneye: split into the crawler lattice's default six slabs.
pub const CRAWLER_CW_SLABS: u32 = 6;
/// A-frame apex: back from the slew centre as a share of the tail, and height above the house
/// base (`-tail * 0.55`, `ssH + 8`).
pub const AFRAME_BACK: f64 = 0.55;
pub const CRAWLER_AFRAME_H: f64 = 8.0;
/// Front A-frame leg foot (`x = -0.5`).
pub const CRAWLER_AFRAME_FOOT: f64 = -0.5;

// ── carrier lattice rig: the sheet draws no mast on a wheeled crane ──

/// Craneye: A-frame apex height above the carrier house base, and front leg foot. The foot stands
/// behind the boom's foot (pivot x -1.4 less half the 0.9 m boom depth, and a margin), so the front
/// leg stays clear of the boom at every angle up to 88° (it crossed the boom from about 80° when it
/// stood at -0.9, ahead of the pivot).
pub const CARRIER_AFRAME_H: f64 = 4.6;
pub const CARRIER_AFRAME_FOOT: f64 = -2.0;

// ── plan view, from Plan in LiftPlanSheet.tsx (lines 955-1100) ──

/// House front and half-width in plan (`HOUSE_FRONT_M`, `±1.4`).
pub const PLAN_HOUSE_FRONT: f64 = 1.6;
pub const PLAN_HOUSE_HALF_W: f64 = 1.4;
/// Boom width in plan as a share of its depth.
pub const PLAN_BOOM_W: f64 = 0.8;
/// Craneye: crane cab in plan, beside the boom on the left.
pub const PLAN_CAB_Y0: f64 = 0.55;
/// Craneye: wheel width in plan, as a share of the tyre radius.
pub const PLAN_TYRE_W: f64 = 0.75;
/// Craneye: half the spread of the A-frame legs in plan (the sheet draws no plan mast).
pub const PLAN_AFRAME_HALF_W: f64 = 1.0;
/// Craneye: outrigger beam half-width in plan.
pub const PLAN_BEAM_HALF_W: f64 = 0.18;

// ── booms, from BoomMembers / LatticeMember and sheet-geometry.ts ──

/// Base section starts this far behind the foot pin (`telescopeSections`).
pub const TELE_BUTT: f64 = -0.6;
/// Each telescope this much slimmer than the one it slides in.
pub const TELE_SLIM: f64 = 0.09;
/// Overlap of a telescope inside the previous one, as a share of the base length, and the
/// longest a telescope may be, as a share of the base.
pub const TELE_OVERLAP: f64 = 0.35;
pub const TELE_MAX: f64 = 0.95;
/// The least overlap of a section in the one before it, when the boom is longer than its
/// sections can reach (Craneye).
pub const TELE_MIN_OVERLAP: f64 = 0.3;
/// Craneye: with more than one section, the base never exceeds this share of the boom, so a
/// short boom still shows its telescopes.
pub const TELE_BASE_SHARE: f64 = 0.6;
/// Lattice taper length at the butt and head, and the depth there as a share of full depth.
pub const LATTICE_TAPER: f64 = 2.0;
pub const LATTICE_END_DEPTH: f64 = 0.4;
/// Chord points along a lattice member, and the lacing pitch (`max(depth, len / 24)`).
pub const LATTICE_STEPS: usize = 48;
pub const LATTICE_PITCH_DIV: f64 = 24.0;
/// Boom head sheave and foot pin radii.
pub const HEAD_R: f64 = 0.32;
pub const FOOT_R: f64 = 0.18;

// ── hook, from Elevation in LiftPlanSheet.tsx (lines 388-403) ──

/// Hook block width and height; its top stands this far above the hook point.
pub const BLOCK_W: f64 = 0.7;
pub const BLOCK_H: f64 = 1.0;
pub const BLOCK_TOP: f64 = 1.5;
/// Hoist falls: count, spread between them, and how far below the tip they start.
pub const FALLS: usize = 4;
pub const FALL_SPREAD: f64 = 0.12;
pub const FALL_DROP: f64 = 0.2;
/// The lowest a jib tip may come (the hook block's height, so the block still hangs above the
/// ground): the jib ground rule (Task 4.7).
pub const MIN_HANG_Y: f64 = BLOCK_TOP + FALL_DROP;

/// The lowest a jib tip may come on type `t`: the hook block's height at the type's hook scale
/// (the ERP sheet's 1.7 m on the four ported types).
pub(crate) fn min_hang_y(t: crate::params::CraneType) -> f64 {
    MIN_HANG_Y * hook_scale(t)
}

// ── jibs (Task 4.7) ──
//
// The fixed fly's construction is the ERP sheet's (`LiftPlanSheet.tsx` `BoomMembers`, the
// `hasJib` group): jib depth `max(0.6, boom depth × 0.5)`, a strut from the boom head to
// `(head.x − 1.2·cos(boom angle), head.y + 2.4)` and a stay from its top to the jib tip. The
// swing-away hinge and the luffing jib's mast and pendants are Craneye's.

/// Jib depth: the least, and the share of the boom's depth (the ERP sheet's).
pub const JIB_MIN_DEPTH: f64 = 0.6;
pub const JIB_DEPTH_SHARE: f64 = 0.5;
/// The fly jib's strut top: this far back along the ground and up from the boom head (the ERP
/// sheet's).
pub const JIB_STRUT_BACK: f64 = 1.2;
pub const JIB_STRUT_UP: f64 = 2.4;
/// A swing-away jib's hinge radius, and the length under which it has no strut (Craneye).
pub const JIB_HINGE_R: f64 = 0.25;
pub const JIB_SHORT_M: f64 = 10.0;
/// A luffing jib's mast: its struts' height off the boom and their spread along it, and where its
/// back stay meets the boom, as a share of the boom from the foot (Craneye).
pub const JIB_MAST_H: f64 = 4.0;
pub const JIB_MAST_SPREAD: f64 = 1.2;
pub const JIB_BACKSTAY_AT: f64 = 0.6;

// ── superlift and carbody ballast (Task 4.8) ──

/// The superlift tray: length along the boom line and height (the ERP sheet's 3.2 × 1.2 m), and
/// its width in plan (Craneye).
pub const SUPERLIFT_TRAY_L: f64 = 3.2;
pub const SUPERLIFT_TRAY_H: f64 = 1.2;
pub const SUPERLIFT_TRAY_W: f64 = 3.0;
/// The superlift mast's foot behind and above the boom foot, and how far back it leans: its top
/// towards `x = −SUPERLIFT_MAST_LEAN × radius` (the ERP sheet's).
pub const SUPERLIFT_MAST_FOOT_X: f64 = -1.2;
pub const SUPERLIFT_MAST_FOOT_UP: f64 = 1.6;
pub const SUPERLIFT_MAST_LEAN: f64 = 0.45;
/// The wagon: wheel radius and axle half-spacing (Craneye).
pub const WAGON_WHEEL_R: f64 = 0.4;
pub const WAGON_AXLE_HALF: f64 = 1.0;
/// All-terrain boom guying: the frame stands off the base section at this share of the boom
/// (0.35, provisional; the plan's suggested source is the LTM 1750-9.1 superlift page, not read),
/// its two struts this far apart along the boom, the back stay meets the boom this far up from the
/// foot, and the frame's half width in plan (Craneye).
pub const GUY_AT_SHARE: f64 = 0.35;
pub const GUY_SPREAD: f64 = 1.0;
pub const GUY_FOOT_AT: f64 = 1.5;
pub const GUY_PLAN_HALF_W: f64 = 1.5;
/// Carbody ballast blocks: length along the carbody and inset from the tracks in plan (Craneye;
/// the plan's suggested source, the LR 1400-2 central ballast page, was not read).
pub const CARBODY_W_L: f64 = 1.0;
pub const CARBODY_W_INSET: f64 = 0.3;
/// Craneye: the hook's throat radius.
pub const HOOK_R: f64 = 0.2;

// ── truck-mounted, from the Liebherr LTF 1060-4.1 brochure, page 2 ("Maße · Dimensions") ──
//
// Read off the dimensioned side elevation and plan of that page (millimetres there, metres here).
// Proportions only; the drawing is our own. "Craneye" marks a number the page does not give.

pub const TRUCK_DOC: &str = "Liebherr LTF 1060-4.1 brochure";
/// Truck length, front bumper to rear end (9255).
pub const TRUCK_LEN: f64 = 9.255;
/// Truck width (2550).
pub const TRUCK_W: f64 = 2.55;
/// Slew centre from the front bumper: 1460 + 4700 to axle 3, plus 675 to the tandem bogie centre
/// (the elevation's dash-dot line), less the 500 from the bogie centre forward to the slew axis
/// (the elevation's solid line; the plan's arcs and the 4205 / 2750 run from it): 6335, so 175
/// behind axle 3. Rear overhang behind the slew centre: 9255 - 6335 = 2920. (Review round 2
/// re-read page 2 at 300 dpi; round 1's 6835 took the bogie centre for the slew axis.)
pub const TRUCK_SLEW_FROM_FRONT: f64 = 6.335;
/// Axles from the front bumper: the front pair at 1460 and 1460 + 1940; the rear group starting
/// at 1460 + 1940 + 2760 = 6160 (axle 3, 175 ahead of the slew centre), pitched 1350.
pub const TRUCK_AXLE_1: f64 = 1.460;
pub const TRUCK_AXLE_FRONT_PITCH: f64 = 1.940;
pub const TRUCK_AXLE_REAR_1: f64 = 6.160;
pub const TRUCK_AXLE_REAR_PITCH: f64 = 1.350;
/// Craneye: a road-truck tyre radius (the page gives no tyre size).
pub const TRUCK_TYRE_R: f64 = 0.54;
/// Frame top height at the rear (1066); Craneye: the frame rail depth.
pub const TRUCK_FRAME_TOP: f64 = 1.066;
pub const TRUCK_FRAME_DEPTH: f64 = 0.3;
/// Top of the crane subframe, where the superstructure turns (1939).
pub const TRUCK_DECK: f64 = 1.939;
/// Driver cab roof height (2895); Craneye: cab length and the bumper (the page shows the cab but
/// does not dimension its length; about 2.2 m on the drawing).
pub const TRUCK_CAB_H: f64 = 2.895;
pub const TRUCK_CAB_L: f64 = 2.2;
/// Craneye: the cab never takes more than this share of the truck length.
pub const TRUCK_CAB_SHARE: f64 = 0.24;
pub const TRUCK_BUMPER_L: f64 = 0.25;
pub const TRUCK_BUMPER_Y0: f64 = 0.45;
/// Boom foot pin behind the slew centre: the 2500 runs from the slew axis to the pin.
pub const TRUCK_PIVOT_X: f64 = -2.5;
/// Boom foot height: the overall height (3965) less half the boom depth.
pub const TRUCK_PIVOT_H: f64 = 3.515;
/// Retracted boom, foot to head (10160).
pub const TRUCK_BOOM_BASE: f64 = 10.16;
/// Craneye: boom depth as the all-terrain's.
pub const TRUCK_BOOM_DEPTH: f64 = 0.9;
/// Counterweight back behind the slew centre and tail swing radius (3500 from the slew axis in
/// elevation, the plan's R = 3500 arc: the same figure), counterweight depth (550); Craneye: the
/// house front ahead of the slew centre (0.5; the page's 500 is the slew axis to the bogie
/// centre, not the house), counterweight and house heights (under the 3727 top).
pub const TRUCK_TAIL: f64 = 3.5;
pub const TRUCK_CW_DEPTH: f64 = 0.55;
pub const TRUCK_CW_H: f64 = 1.2;
pub const TRUCK_CW_SLABS: u32 = 2;
pub const TRUCK_HOUSE_FRONT: f64 = 0.5;
pub const TRUCK_HOUSE_TOP: f64 = 3.3;
/// Craneye: house half-width in plan, and the crane cab (beside the boom, ahead of the slew
/// centre).
pub const TRUCK_HOUSE_HALF_W: f64 = 1.2;
pub const TRUCK_CRANE_CAB_X0: f64 = 0.2;
pub const TRUCK_CRANE_CAB_X1: f64 = 1.9;
pub const TRUCK_CRANE_CAB_H: f64 = 1.6;
/// Outrigger stations from the slew centre, pads fully out: 4205 ahead and 2750 behind (the full
/// pad base 4205 + 2750 = 6955 along, with 6810 across; the page's 3786 + 1988 = 5774 is a shorter
/// extension's base). Transverse base fully out (6810 front, 6840 rear; the front figure).
pub const TRUCK_OR_FRONT: f64 = 4.205;
pub const TRUCK_OR_REAR: f64 = 2.75;
pub const TRUCK_OR_TRANS: f64 = 6.81;
/// The beams swing out diagonally (page 2's plan): their roots on the chassis sides about 3.3 m
/// ahead of and 1.0 m behind the slew centre (read off the drawing, not dimensioned).
pub const TRUCK_OR_ROOT_FRONT: f64 = 3.3;
pub const TRUCK_OR_ROOT_REAR: f64 = 1.0;
/// Craneye: the front support jack under the bumper, this far behind the front.
pub const TRUCK_FRONT_JACK: f64 = 0.35;

// ── rough-terrain, from published dimension figures of the Grove RT540E class ──
//
// From `research-proportions.md` (web pages read on 2026-12-02, nothing downloaded): "published"
// figures were printed on a manufacturer, dealer or spec-database page (fleetfile.com type 635 and
// titanww.com for the RT540E); "estimated" figures are ours. Proportions only.

/// Carrier length (7098, published: fleetfile RT540E).
pub const RT_LEN: f64 = 7.098;
/// Width (2.484 m fleetfile, 2.606 m Titan: published, the sources disagree; the middle taken).
pub const RT_W: f64 = 2.55;
/// Wheelbase (3660, published: Titan, Bigge chart sheet), centred on the slew centre (estimated).
pub const RT_WHEELBASE: f64 = 3.66;
/// Tyre radius: estimated for the published 20.5R25 tyre size (no page gives its diameter; the
/// research note's 1.35 m would make it smaller than the all-terrain's, so 1.5 m across is taken).
pub const RT_TYRE_R: f64 = 0.75;
/// Tyre width in plan (0.52, estimated for 20.5R25).
pub const RT_TYRE_W: f64 = 0.52;
/// Deck height, just above the tyres (estimated).
pub const RT_DECK: f64 = 1.55;
/// Boom foot behind the slew centre (1.2, estimated) and its height: the travel height (3.24,
/// published: constructionequipmentguide RT540E) less half the boom depth.
pub const RT_PIVOT_X: f64 = -1.2;
pub const RT_PIVOT_H: f64 = 2.79;
/// Retracted boom (9.8, published: fleetfile RT540E); boom depth as the all-terrain's (Craneye).
pub const RT_BOOM_BASE: f64 = 9.8;
pub const RT_BOOM_DEPTH: f64 = 0.9;
/// Tail swing (3.9, estimated for the RT540E class; Tadano GR-500XL publishes 4.12), the fixed
/// counterweight block's depth and height, the house front and top (estimated).
pub const RT_TAIL: f64 = 3.9;
pub const RT_CW_DEPTH: f64 = 1.0;
pub const RT_CW_H: f64 = 1.1;
pub const RT_HOUSE_FRONT: f64 = 0.8;
pub const RT_HOUSE_TOP: f64 = 2.5;
pub const RT_HOUSE_HALF_W: f64 = 1.3;
/// The one cab, on the superstructure beside the boom, ahead of the slew centre (estimated).
pub const RT_CAB_X0: f64 = 0.3;
pub const RT_CAB_X1: f64 = 1.9;
pub const RT_CAB_H: f64 = 1.5;
/// Outriggers: transverse base fully out (6147, published: fleetfile, Titan); longitudinal
/// station spacing (5.4, estimated: 0.88 of the transverse base, the research note's ratio).
pub const RT_OR_TRANS: f64 = 6.147;
pub const RT_OR_LONG: f64 = 5.4;

// ── mini crawler (spider), from published figures of the Maeda MC285C-3 ──
//
// From `research-proportions.md` (manufacturer pages read on 2026-12-02, nothing downloaded):
// "published" figures were printed on maeda-minicranes.com (MC285C-3) or jekko-cranes.com; the
// rest are ours. Proportions only.

/// Stowed body length, width and height (2.80 x 0.75 x 1.47, published: MC285C-3).
pub const SPIDER_LEN: f64 = 2.8;
pub const SPIDER_W: f64 = 0.75;
pub const SPIDER_H: f64 = 1.47;
/// Track gauge centre to centre (0.55) and shoe (0.2): estimated from the published 975 x 200 mm
/// track figure read as length x width, two tracks inside the 0.75 m body.
pub const SPIDER_GAUGE: f64 = 0.55;
/// Track length as a share of the body (estimated) and track height (estimated).
pub const SPIDER_TRACK_SHARE: f64 = 0.75;
pub const SPIDER_TRACK_H: f64 = 0.35;
/// Top of the body, where the legs hinge (estimated).
pub const SPIDER_DECK: f64 = 0.85;
/// How far the legs lift the tracks clear of the ground when they are down (estimated).
pub const SPIDER_LIFT: f64 = 0.1;
/// The turret on the body: rear and front edge, half width, top (estimated).
pub const SPIDER_TURRET_REAR: f64 = -0.9;
pub const SPIDER_TURRET_FRONT: f64 = 0.5;
pub const SPIDER_TURRET_HALF_W: f64 = 0.3;
pub const SPIDER_TURRET_TOP: f64 = 1.2;
/// Boom foot: at the turret rear, high enough that the stowed boom's top is the published stowed
/// height (1.47 less half the boom depth).
pub const SPIDER_PIVOT_X: f64 = -0.8;
pub const SPIDER_BOOM_DEPTH: f64 = 0.3;
pub const SPIDER_PIVOT_H: f64 = SPIDER_H - SPIDER_BOOM_DEPTH / 2.0;
/// Retracted boom (2.4, estimated: it stows along the 2.8 m body).
pub const SPIDER_BOOM_BASE: f64 = 2.4;
/// Leg hinges: this far in from each body end, at the body sides (estimated).
pub const SPIDER_HINGE_IN: f64 = 0.15;
/// Leg splay off the body axis and full reach of a pad from the slew centre: chosen so the pads
/// fully out are 4.78 m apart across the machine, the published MC285C-3 lateral span (4.782),
/// and about as far apart along it (published front 4.718: the footprint is near square).
pub const SPIDER_SPLAY_DEG: f64 = 60.0;
pub const SPIDER_REACH: f64 = 3.40;

// ── pick-and-carry, from published figures of the Terex Franna AT-15 ──
//
// From `research-proportions.md` (web pages read on 2026-12-02, nothing downloaded): "published"
// figures were printed on a rating manual excerpt (olympuscranes.com) or a hire company's spec page
// (universalcranes.com); the rest are ours. Proportions only.

/// Carrier length (5.925, published: AT-15 rating manual). The 9.0 m overall length includes the
/// boom head ahead of the front body.
pub const PNC_LEN: f64 = 5.925;
/// Width (2.455 to 2.50 m published across three sources; 2.47 taken).
pub const PNC_W: f64 = 2.47;
/// Wheelbase (3.80, published), the articulation joint at its middle (estimated).
pub const PNC_WHEELBASE: f64 = 3.8;
/// The joint to the front end: half the wheelbase plus a 0.9 m front overhang (estimated), so the
/// front body is about 0.47 of the carrier, near the plan's 0.45.
pub const PNC_JOINT_TO_FRONT: f64 = 2.8;
/// Tyre radius (11.00-20 tyres, about 1.05 m across: estimated).
pub const PNC_TYRE_R: f64 = 0.525;
/// Gap either side of the joint between the two bodies (Craneye).
pub const PNC_JOINT_GAP: f64 = 0.2;
/// Joint pin height and radius (Craneye).
pub const PNC_JOINT_H: f64 = 0.8;
pub const PNC_JOINT_R: f64 = 0.25;
/// Body bottoms and decks: the front body low, the rear (engine) body higher (estimated).
pub const PNC_BODY_Y0: f64 = 0.45;
pub const PNC_FRONT_DECK: f64 = 1.3;
pub const PNC_REAR_DECK: f64 = 1.6;
/// Driver cab: length and roof (estimated; the roof under the stowed boom).
pub const PNC_CAB_L: f64 = 1.6;
pub const PNC_CAB_TOP: f64 = 2.25;
/// Counterweight block on the rear body's tail (estimated).
pub const PNC_CW_DEPTH: f64 = 0.6;
pub const PNC_CW_H: f64 = 0.6;
/// The block's inset from the body sides in plan (Craneye).
pub const PNC_CW_INSET: f64 = 0.1;
/// Boom foot on the rear body, behind the joint (estimated), at the published 2.95 m travel height
/// less half the boom depth; the boom post's half width (Craneye).
pub const PNC_PIVOT_X: f64 = -2.0;
pub const PNC_BOOM_DEPTH: f64 = 0.6;
pub const PNC_PIVOT_H: f64 = 2.95 - PNC_BOOM_DEPTH / 2.0;
pub const PNC_POST_HALF: f64 = 0.3;
/// Retracted boom (5.65, published: AT-15).
pub const PNC_BOOM_BASE: f64 = 5.65;

// ── tower crane, flat-top: Potain MDT 178 class ──
//
// From `research-proportions.md` (pages read on 2026-12-02, nothing downloaded): "published"
// figures were printed on a manufacturer page or its product-guide excerpt (manitowoc.com,
// rmscranes.com); the rest are ours. Proportions only.

/// Mast section width (1.6 m K400 section, published: Potain MDT 178; the 2.0 m K600 section is
/// the heavier option).
pub const TOWER_MAST_W: f64 = 1.6;
/// Jib depth, chord to chord (estimated), and its width in plan (estimated).
pub const TOWER_JIB_DEPTH: f64 = 1.4;
/// Cross frame: beam height, foot size and foot thickness (estimated; the frame's width, 5.0 m by
/// default, is the research note's estimate of about 3.1 mast widths).
pub const TOWER_FRAME_H: f64 = 0.6;
pub const TOWER_FOOT: f64 = 0.9;
pub const TOWER_FOOT_T: f64 = 0.2;
pub const TOWER_FRAME_W: f64 = 5.0;
/// Slewing unit at the mast top: height and half length (and half width in plan); the operator
/// cab beside it (estimated).
pub const TOWER_SLEW_H: f64 = 2.0;
pub const TOWER_SLEW_HALF: f64 = 1.0;
pub const TOWER_CAB_L: f64 = 1.6;
pub const TOWER_CAB_H: f64 = 2.2;
pub const TOWER_CAB_W: f64 = 1.2;
/// Counter-jib depth and half width (estimated). Its default reach is 0.3 of the 50 m default jib
/// (15 m): the one counter-jib figure found, 17.6 m on a 60 m MDT 178 jib, is a third-party
/// listing, unconfirmed (ratio 0.29).
pub const TOWER_CJ_DEPTH: f64 = 1.0;
pub const TOWER_CJ_HALF_W: f64 = 1.0;
/// Ballast blocks on the counter-jib's end: the stack's length along it, its width across, the
/// height of one stack and the slabs in it (estimated: the research note's 3.0 x 1.0 x 0.3 m
/// blocks, six to a stack).
pub const TOWER_BALLAST_L: f64 = 2.0;
pub const TOWER_BALLAST_W: f64 = 3.0;
pub const TOWER_BALLAST_H: f64 = 1.8;
pub const TOWER_BALLAST_PER_STACK: u32 = 6;
/// The trolley: length, width and height (estimated: 1.2 x 1.0 x 0.8 m), how close it comes to
/// the mast face and to the jib tip (Craneye).
pub const TROLLEY_L: f64 = 1.2;
pub const TROLLEY_W: f64 = 1.0;
pub const TROLLEY_H: f64 = 0.8;
pub const TROLLEY_CLEAR: f64 = 1.7;
pub const TROLLEY_TIP_CLEAR: f64 = 1.5;

// ── mobile tower crane: Liebherr MK 88-4.1 class ──
//
// From `research-proportions.md` (pages read on 2026-12-02, nothing downloaded): "published"
// figures were printed on liebherr.com or fleetfile.com (MK 88-4.1; MK 140 for comparison); the
// rest are ours. Proportions only.

/// Carrier length (15.94, published: MK 88-4.1).
pub const MT_LEN: f64 = 15.94;
/// Width (2.75, published).
pub const MT_W: f64 = 2.75;
/// Slew centre from the front: the turntable at the rear third (estimated).
pub const MT_SLEW_FROM_FRONT: f64 = 10.5;
/// Axles from the front: a steering pair at 1.6 and 3.4, the rear pair from 8.1 pitched 1.5, so
/// the first-to-last span is the research note's 8.0 (estimated; the axle count, 4, is published).
pub const MT_AXLE_1: f64 = 1.6;
pub const MT_AXLE_FRONT_PITCH: f64 = 1.8;
pub const MT_AXLE_REAR_1: f64 = 8.1;
pub const MT_AXLE_REAR_PITCH: f64 = 1.5;
/// Tyre radius, frame top and depth, deck, cab length and roof (estimated).
pub const MT_TYRE_R: f64 = 0.55;
pub const MT_FRAME_TOP: f64 = 1.1;
pub const MT_FRAME_DEPTH: f64 = 0.3;
pub const MT_DECK: f64 = 1.9;
pub const MT_CAB_L: f64 = 2.4;
pub const MT_CAB_H: f64 = 3.0;
/// Outrigger base fully out: 7.3 m along by 7.0 m across (published: MK 88-4.1).
pub const MT_OR_LONG: f64 = 7.3;
pub const MT_OR_TRANS: f64 = 7.0;
/// Turntable: rear and front edge, half width and height above the deck (estimated).
pub const MT_HOUSE_REAR: f64 = -3.0;
pub const MT_HOUSE_FRONT: f64 = 1.5;
pub const MT_HOUSE_HALF_W: f64 = 1.3;
pub const MT_HOUSE_H: f64 = 0.9;
/// Ballast on the turntable's rear: depth, the height of one block and the slabs in it (estimated).
pub const MT_CW_DEPTH: f64 = 1.4;
pub const MT_CW_H: f64 = 1.2;
pub const MT_CW_PER_BLOCK: u32 = 2;
/// Mast section width, the hinge's radius, and the jib's depth (estimated; the MK 88 mast
/// section is not published).
pub const MT_MAST_W: f64 = 1.2;
pub const MT_HINGE_R: f64 = 0.3;
pub const MT_JIB_DEPTH: f64 = 1.0;

// ── the hook block and tip sheave, by class ──

/// How big the hook block, its falls and the boom-head sheave are drawn on each type, against the
/// ERP sheet's (1.0, kept for the four ported types). Craneye estimates by class, so a 3 t spider
/// does not carry a 60 t crane's block; the review sheet shows them as provisional.
pub(crate) fn hook_scale(t: crate::params::CraneType) -> f64 {
    use crate::params::CraneType as T;
    match t {
        T::AllTerrain | T::WheeledLattice | T::CrawlerLattice | T::CrawlerTelescopic => 1.0,
        T::RoughTerrain => 0.85,
        T::Tower => 0.8,
        T::TruckMounted => 0.75,
        T::MobileTower => 0.7,
        T::PickAndCarry => 0.6,
        T::MiniSpider => 0.35,
    }
}

// ── a load's label ──

/// Tallest a load's label is drawn: 2.5 mm on an A3 sheet at 1:200.
pub(crate) const LABEL_MAX_H: f64 = 0.5;
/// Shortest a label longer than [`LABEL_FIT_CHARS`] shrinks to (1 mm at 1:200); a label that
/// long may run past a small load rather than become unreadable.
pub(crate) const LABEL_MIN_H: f64 = 0.2;
/// Labels up to this many characters always fit inside the load's face.
pub(crate) const LABEL_FIT_CHARS: usize = 24;
/// Share of the face's width and height a label may take.
pub(crate) const LABEL_FILL: f64 = 0.8;

// ── loads (Craneye's own proportions, as fractions of the load's own sizes) ──

/// Lugs of a box sit this share of the length (and, in plan, of the width) in from its ends.
pub(crate) const LOAD_LUG_INSET: f64 = 0.1;
/// A lug's radius, as a share of the load's smallest size, and its largest radius (metres).
pub(crate) const LOAD_LUG_R: f64 = 0.05;
pub(crate) const LOAD_LUG_R_MAX: f64 = 0.15;
/// A horizontal vessel's saddles stand this share of the length in from each end.
pub(crate) const LOAD_SADDLE_AT: f64 = 0.2;
/// How much of a horizontal vessel's overall height its saddles lift the shell off the ground.
pub(crate) const LOAD_SADDLE_H: f64 = 0.15;
/// A saddle's width at its foot, as a share of the length.
pub(crate) const LOAD_SADDLE_W: f64 = 0.1;
/// A 2:1 elliptical head is a quarter of the diameter deep.
pub(crate) const LOAD_HEAD_DEPTH: f64 = 0.25;
/// A vertical vessel's skirt, as a share of its overall height.
pub(crate) const LOAD_SKIRT_H: f64 = 0.15;
/// The circle drawn for a vertical vessel's top head in plan, as a share of its radius.
pub(crate) const LOAD_HEAD_PLAN: f64 = 0.8;
/// A beam's flange thickness, as a share of its height.
pub(crate) const LOAD_FLANGE_T: f64 = 0.1;
/// A beam's lugs stand at this share of the length from each end.
pub(crate) const LOAD_BEAM_PICK: f64 = 0.2;
/// A module's frame has this many bays along its length.
pub(crate) const LOAD_MODULE_BAYS: u32 = 4;
/// The unbraced panel across a module's mid-height, between two girts, where its label goes:
/// a share of its height.
pub(crate) const LOAD_MODULE_PANEL: f64 = 0.4;
/// A vertical vessel is placed this many diameters tall (its overall height).
pub(crate) const LOAD_VERTICAL_H_PER_D: f64 = 3.0;

// ── rigging (Craneye's own proportions, metres; shapes only, no capacities) ──

/// The master link the hook holds: its width and height.
pub(crate) const RIG_LINK_W: f64 = 0.12;
pub(crate) const RIG_LINK_H: f64 = 0.2;
/// A shackle at a sling's or drop sling's end: its height (pin to the top of the bow).
pub(crate) const RIG_PICK_SHACKLE_H: f64 = 0.15;
/// A shackle's width, as a share of its height.
pub(crate) const RIG_SHACKLE_W: f64 = 0.6;
/// A shackle placed on its own is sized by its length within these.
pub(crate) const RIG_SHACKLE_MIN: f64 = 0.05;
pub(crate) const RIG_SHACKLE_MAX: f64 = 0.5;
/// A beam's depth in elevation and its width in plan.
pub(crate) const RIG_BEAM_DEPTH: f64 = 0.3;
pub(crate) const RIG_BEAM_W: f64 = 0.3;
/// The lug a lifting beam hangs by, and the hooks under its ends: their radius.
pub(crate) const RIG_TOP_LUG_R: f64 = 0.08;
pub(crate) const RIG_BEAM_HOOK_R: f64 = 0.08;
/// The angle between a sling leg and the horizontal that `lift.rig` gives a leg when no length
/// is asked for (geometry only).
pub const RIG_DEFAULT_LEG_ANGLE_DEG: f64 = 60.0;
/// A lifting beam's link from the hook when `lift.rig` is not given one, and as the tool places it.
pub(crate) const RIG_LINK_DEF: f64 = 1.0;

// ── site objects (Craneye's own proportions, metres) ──

/// A building's storey height: a floor line at each.
pub(crate) const SITE_FLOOR_H: f64 = 3.5;
/// A building's parapet: the roof is this far below the building's height (its top).
pub(crate) const SITE_PARAPET_H: f64 = 0.6;
/// A building's wall thickness, its inner wall line in plan.
pub(crate) const SITE_WALL_T: f64 = 0.3;
/// The longest a pipe rack's bay is: a portal bent at least this often along it.
pub(crate) const SITE_BENT_SPACING: f64 = 6.0;
/// A pipe rack's tier spacing.
pub(crate) const SITE_TIER_H: f64 = 2.5;
/// A tank's cone roof: its rise per metre of radius.
pub(crate) const SITE_ROOF_SLOPE: f64 = 0.2;
/// The size of a tank's roof centre mark in plan.
pub(crate) const SITE_CENTRE_MARK: f64 = 0.5;
/// The longest a fence's bay is.
pub(crate) const SITE_POST_SPACING: f64 = 2.5;
/// A fence's bottom rail, as a share of its height.
pub(crate) const SITE_RAIL_LOW: f64 = 0.15;
/// A fence post's tick across the fence line in plan.
pub(crate) const SITE_POST_TICK: f64 = 0.3;
/// A road's pavement in elevation.
pub(crate) const SITE_ROAD_T: f64 = 0.3;
/// A road centre line's dashes and the gaps between them.
pub(crate) const SITE_DASH: f64 = 3.0;
pub(crate) const SITE_DASH_GAP: f64 = 3.0;
/// The hatch ticks under a ground line: how often, and how far down.
pub(crate) const SITE_HATCH_SPACING: f64 = 0.5;
pub(crate) const SITE_HATCH_LEN: f64 = 0.35;

// ── where each type's and each part's proportions come from ──

/// Where a set of proportions comes from, printed on the lift engineer's review sheet so the
/// engineer knows which shapes rest on a source and which on our estimate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// The ERP's own drawing code: file and lines.
    Erp(&'static str),
    /// A manufacturer's published brochure: its title and the page read (proportions only).
    Brochure { document: &'static str, page: &'static str },
    /// Craneye's own estimate: what is assumed and why. Replaced when a source arrives.
    Provisional(&'static str),
}

const PORTED_FROM_ERP: &str = "drawing.ts:15-40 + LiftPlanSheet.tsx CarrierBase/CrawlerBase";

/// One entry per crane type (its snake_case name) and per drawn part family (`jib.*`,
/// `superlift.*`, `outriggers.*`). Each type and part task replaces its entries.
pub const PROVENANCE: &[(&str, Source)] = &[
    ("all_terrain", Source::Erp(PORTED_FROM_ERP)),
    ("wheeled_lattice", Source::Erp(PORTED_FROM_ERP)),
    ("crawler_lattice", Source::Erp(PORTED_FROM_ERP)),
    ("crawler_telescopic", Source::Erp(PORTED_FROM_ERP)),
    (
        "rough_terrain",
        Source::Provisional(
            "Grove RT540E class from published web figures (fleetfile.com type 635, titanww.com, constructionequipmentguide.com): \
             carrier length 7.098, width 2.48-2.61, wheelbase 3.66, travel height 3.24, outrigger base 6.147 across, retracted \
             boom 9.8 m - published; tyre size, deck height, boom foot, tail swing 3.9, cab, house, outrigger stations 5.4 apart - \
             estimated. No brochure page read; replace when a rough-terrain brochure arrives",
        ),
    ),
    ("truck_mounted", Source::Brochure { document: TRUCK_DOC, page: "2 (Maße · Dimensions)" }),
    (
        "tower",
        Source::Provisional(
            "Potain MDT 178 class flat-top from published web figures (manitowoc.com, rmscranes.com product-guide excerpt): \
             mast section 1.6 m (2.0 m option), jib 25 to 60 m, freestanding height up to 53.6 m - published; counter-jib 15 m \
             (a third-party 17.6 m on a 60 m jib, unconfirmed; the 40 m bound provisional), cross frame 5.0 m, slewing unit, cab, jib depth, trolley and \
             ballast blocks - estimated. No brochure page read; replace when a tower crane brochure arrives",
        ),
    ),
    (
        "mobile_tower",
        Source::Provisional(
            "Liebherr MK 88-4.1 class from published web figures (liebherr.com, fleetfile.com): carrier 15.94 x 2.75, \
             4 axles, outrigger base 7.3 x 7.0, jib 45 m - published; mast height 28 m (scaled from the MK 140's 35.8), \
             axle positions, slew centre at the rear third, turntable, ballast, mast section, hinge and jib depth - \
             estimated. No brochure page read; replace when a mobile tower brochure arrives",
        ),
    ),
    (
        "mini_spider",
        Source::Provisional(
            "Maeda MC285C-3 from published web figures (maeda-minicranes.com): body 2.80 x 0.75 x 1.47 stowed, leg \
             span 4.78 across - published; track size from a 975 x 200 mm figure (ambiguous), track height, body, \
             turret, boom foot, retracted boom 2.4, leg hinges and the 60 deg splay - estimated; the boom's 20 m upper \
             bound - provisional (class upper bound not sourced; the cited Unic URW-295 publishes 8.65 m). No brochure \
             page read; replace when a spider brochure arrives",
        ),
    ),
    (
        "pick_and_carry",
        Source::Provisional(
            "Terex Franna AT-15 from published web figures (olympuscranes.com rating manual excerpt, universalcranes.com): \
             carrier length 5.925, width 2.46-2.50, wheelbase 3.80, travel height 2.95, retracted boom 5.65, articulation \
             +/-40 deg - published; joint at mid-wheelbase, front overhang, tyre size, body heights, cab, counterweight \
             block, boom foot position - estimated; the boom's 25 m upper bound - provisional (class upper bound not sourced; \
             the AT-15 publishes 13.85 m). No brochure page read; replace when a pick-and-carry brochure arrives",
        ),
    ),
    (
        "jib.fixed_fly",
        Source::Erp(
            "LiftPlanSheet.tsx BoomMembers: lattice jib, strut and stay (ported in Phase 4). On the spider, rough-terrain and \
             truck-mounted it is drawn at the class's scale (the jib's 0.6 m depth floor, strut and stay times the hook-block factor), which the ERP \
             sheet never drew: that scaling is Craneye's estimate",
        ),
    ),
    (
        "jib.luffing",
        Source::Provisional(
            "Craneye: lattice jib with a two-strut mast at the boom head, a pendant to the jib head and a back stay down the boom; offset 0-75 provisional",
        ),
    ),
    ("jib.swing_away", Source::Provisional("Craneye: the fixed fly's construction plus a folding hinge at the boom head; no strut under 10 m")),
    ("superlift.tray", Source::Erp("LiftPlanSheet.tsx CrawlerBase: superlift mast, pendant, tie and 3.2 x 1.2 m tray (ported in Phase 4)")),
    ("superlift.wagon", Source::Provisional("Craneye: the ERP sheet's tray on two axles with a guide bar back to the house")),
    (
        "superlift.guying",
        Source::Provisional(
            "Craneye: all-terrain boom guying (Phase 4 ruling 3), a two-strut frame at 0.35 of the boom with stays to the head and the foot region",
        ),
    ),
    ("counterweight.carbody", Source::Provisional("Craneye: a ballast block on either end of the lattice crawler's carbody")),
    ("outriggers.box", Source::Erp("LiftPlanSheet.tsx CarrierBase (carrier outriggers, ported in Phase 2)")),
    (
        "outriggers.front_jack",
        Source::Provisional("Craneye: a single centreline jack drawn as the side jacks are; its station comes with the truck-mounted recipe"),
    ),
    ("outriggers.legs", Source::Provisional("Craneye: four legs from the body corners at a fixed splay, Half midway between folded and full reach")),
    ("outriggers.track_mats", Source::Provisional("Craneye: one mat per track, the track length plus the pad-mat overhang at each end")),
    (
        "dims",
        Source::Provisional(
            "Craneye: drawable range of each engineer's dimension (`dim_limits`), wide enough for the class and narrow enough to \
             draw; not a catalogue of cranes. A dimension that stands for a size the type already has takes that size's range",
        ),
    ),
    ("label", Source::Provisional("Craneye: legible at 1:200 on A3")),
    ("rigging.sling", Source::Provisional("Craneye: a master link at the hook, straight legs to the picks, a shackle (bow and pin) on each pick")),
    ("rigging.shackle", Source::Provisional("Craneye: a bow and pin, its height its length between 0.05 m and 0.5 m, its width 0.6 of that")),
    (
        "rigging.spreader_beam",
        Source::Provisional(
            "Craneye: two top slings from the master link to the ends of a 0.3 m deep beam, a vertical drop sling with a shackle under each end",
        ),
    ),
    (
        "rigging.lifting_beam",
        Source::Provisional(
            "Craneye: one link from the master link to a lug at the beam's centre, a hook and a drop sling with a shackle under each end",
        ),
    ),
    (
        "site.building",
        Source::Provisional(
            "Craneye: the height is the top of a 0.6 m parapet, the roof under it; a floor line every 3.5 m; a 0.3 m wall line inside the plan outline",
        ),
    ),
    ("site.pipe_rack", Source::Provisional("Craneye: portal bents at most 6 m apart, tier beams every 2.5 m up to the top")),
    ("site.tank", Source::Provisional("Craneye: a shell under a cone roof rising 0.2 m per metre of radius; a centre mark in plan")),
    ("site.fence", Source::Provisional("Craneye: posts at most 2.5 m apart, a top rail and a bottom rail at 15 % of the height")),
    (
        "site.road",
        Source::Provisional("Craneye: a 0.3 m pavement in elevation; edges its depth apart and a dashed centre line (3 m dashes, 3 m gaps) in plan"),
    ),
    ("site.ground_line", Source::Provisional("Craneye: the line with 45° hatch ticks under it every 0.5 m")),
    ("load.box", Source::Provisional("Craneye: the outline with a lug a tenth of the length in from each end (each corner in plan)")),
    (
        "load.vessel_horizontal",
        Source::Provisional("Craneye: a shell with round heads on two saddles a fifth of the length in from each end, lifting it 15 % of its height"),
    ),
    (
        "load.vessel_vertical",
        Source::Provisional(
            "Craneye: a 2:1 elliptical top head (a quarter of the diameter deep) on a shell, a skirt 15 % of the height to the ground \
             (the bottom head is behind it and not drawn); placed three diameters tall",
        ),
    ),
    (
        "load.beam",
        Source::Provisional("Craneye: an I-beam from the side, flanges a tenth of its height, lugs at a fifth and four fifths of its length"),
    ),
    (
        "load.module",
        Source::Provisional(
            "Craneye: a frame of four bays, a column at each end and quarter point, braced above and below an open panel 40 % of \
             its height at mid-height, where the label goes (in plan, the middle frame line is left out for it); lugs a tenth of the length in from each end",
        ),
    ),
    (
        "hook.block_scale",
        Source::Provisional(
            "Craneye: the hook block, its falls and the boom-head sheave at the ERP sheet's size for the four ported types, \
             smaller by class for the others (rough-terrain 0.85, tower 0.8, truck 0.75, mobile tower 0.7, pick-and-carry \
             0.6, spider 0.35). The same factor scales a jib's 0.6 m depth floor, its strut and stay, and the hook-height rule \
             (the lowest a jib tip may come: the hook block's height, 1.7 m on the four ported types)",
        ),
    ),
];

/// The PROVENANCE key of a crane type: its snake_case name (`all_terrain`).
fn type_key(t: crate::params::CraneType) -> String {
    let mut out = String::new();
    for (i, ch) in format!("{t:?}").chars().enumerate() {
        if ch.is_ascii_uppercase() && i > 0 {
            out.push('_');
        }
        out.push(ch.to_ascii_lowercase());
    }
    out
}

/// Where the proportions of crane type `t` come from, in words, for the review sheet.
pub fn proportion_source(t: crate::params::CraneType) -> String {
    source_text(&type_key(t))
}

/// Where the proportions under PROVENANCE key `key` (a type or a part family) come from, in words.
pub fn source_text(key: &str) -> String {
    match PROVENANCE.iter().find(|(k, _)| *k == key).map(|(_, s)| *s) {
        Some(Source::Erp(at)) => format!("ERP drawing code: {at}"),
        Some(Source::Brochure { document, page }) => format!("Brochure: {document}, page {page}"),
        Some(Source::Provisional(why)) => format!("Provisional: {why}"),
        None => "Provisional: no source recorded".to_string(),
    }
}
