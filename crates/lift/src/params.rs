//! The parameters of lift objects, and the rules that keep them in range.
//!
//! Serialised with camelCase field names and lower-camel variant names, like `ArrayParams`.
//! Unknown fields are ignored and missing fields take the type's default.

use serde::{Deserialize, Serialize};

use crate::limits::{MAX_LABEL_CHARS, limits, object_limits};

/// The only parameter version this build reads and writes.
pub const LIFT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CraneType {
    #[default]
    AllTerrain,
    RoughTerrain,
    TruckMounted,
    CrawlerLattice,
    CrawlerTelescopic,
    WheeledLattice,
    Tower,
    MobileTower,
    MiniSpider,
    PickAndCarry,
}

impl CraneType {
    pub const ALL: [CraneType; 10] = [
        CraneType::AllTerrain,
        CraneType::RoughTerrain,
        CraneType::TruckMounted,
        CraneType::CrawlerLattice,
        CraneType::CrawlerTelescopic,
        CraneType::WheeledLattice,
        CraneType::Tower,
        CraneType::MobileTower,
        CraneType::MiniSpider,
        CraneType::PickAndCarry,
    ];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum View {
    #[default]
    Elevation,
    Plan,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OutriggerPosition {
    #[default]
    None,
    Retracted,
    Half,
    Full,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum JibKind {
    #[default]
    FixedFly,
    Luffing,
    SwingAway,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SuperliftKind {
    #[default]
    Tray,
    Wagon,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LoadShape {
    #[default]
    Box,
    VesselHorizontal,
    VesselVertical,
    Beam,
    Module,
}

impl LoadShape {
    pub const ALL: [LoadShape; 5] = [LoadShape::Box, LoadShape::VesselHorizontal, LoadShape::VesselVertical, LoadShape::Beam, LoadShape::Module];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RiggingKind {
    #[default]
    Sling2Leg,
    Sling4Leg,
    Shackle,
    SpreaderBeam,
    LiftingBeam,
}

impl RiggingKind {
    pub const ALL: [RiggingKind; 5] =
        [RiggingKind::Sling2Leg, RiggingKind::Sling4Leg, RiggingKind::Shackle, RiggingKind::SpreaderBeam, RiggingKind::LiftingBeam];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SiteKind {
    #[default]
    Building,
    PipeRack,
    Tank,
    Fence,
    Road,
    GroundLine,
}

impl SiteKind {
    pub const ALL: [SiteKind; 6] = [SiteKind::Building, SiteKind::PipeRack, SiteKind::Tank, SiteKind::Fence, SiteKind::Road, SiteKind::GroundLine];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChassisParams {
    /// Carrier or track length; the total length for a pick-and-carry.
    pub length_m: f64,
    pub width_m: f64,
    pub axles: u32,
    pub track_gauge_m: f64,
    pub track_shoe_m: f64,
    /// Towers and mobile towers.
    pub mast_height_m: f64,
    /// Pick-and-carry articulation.
    pub articulation_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Outriggers {
    pub position: OutriggerPosition,
    pub pad_m: f64,
    pub mats: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BoomParams {
    /// Boom, or jib length for towers.
    pub length_m: f64,
    pub angle_deg: f64,
    pub sections: u32,
    /// Tower trolley position, which is the hook radius.
    pub trolley_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JibParams {
    pub kind: JibKind,
    pub length_m: f64,
    pub offset_deg: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CounterweightParams {
    pub slabs: u32,
    pub carbody: bool,
    /// Tower counter-jib length.
    pub counter_jib_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuperliftParams {
    pub kind: SuperliftKind,
    pub mast_m: f64,
    pub radius_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", from = "RawCraneParams")]
pub struct CraneParams {
    pub crane_type: CraneType,
    pub chassis: ChassisParams,
    pub outriggers: Outriggers,
    pub slew_deg: f64,
    pub boom: BoomParams,
    pub jib: Option<JibParams>,
    pub counterweight: CounterweightParams,
    pub superlift: Option<SuperliftParams>,
    pub hook_drop_m: f64,
    /// The engineer's own dimensions, each one given replacing the type's default shape. `None`
    /// (as every crane saved before them): the type's defaults, drawn exactly as before.
    /// Boxed: a crane without them stays as small as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dims: Option<Box<CraneDims>>,
}

/// What a crane's JSON may say. Anything it leaves out takes the default of the crane type it
/// names, so the type is read first and the rest filled from `default_for(type)`.
#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawCraneParams {
    crane_type: CraneType,
    chassis: Option<RawChassis>,
    outriggers: Option<RawOutriggers>,
    slew_deg: Option<f64>,
    boom: Option<RawBoom>,
    jib: Option<RawJib>,
    counterweight: Option<RawCounterweight>,
    superlift: Option<RawSuperlift>,
    hook_drop_m: Option<f64>,
    dims: Option<Box<CraneDims>>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawChassis {
    length_m: Option<f64>,
    width_m: Option<f64>,
    axles: Option<u32>,
    track_gauge_m: Option<f64>,
    track_shoe_m: Option<f64>,
    mast_height_m: Option<f64>,
    articulation_deg: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawOutriggers {
    position: Option<OutriggerPosition>,
    pad_m: Option<f64>,
    mats: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawBoom {
    length_m: Option<f64>,
    angle_deg: Option<f64>,
    sections: Option<u32>,
    trolley_m: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawJib {
    kind: Option<JibKind>,
    length_m: Option<f64>,
    offset_deg: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawCounterweight {
    slabs: Option<u32>,
    carbody: Option<bool>,
    counter_jib_m: Option<f64>,
}

#[derive(Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct RawSuperlift {
    kind: Option<SuperliftKind>,
    mast_m: Option<f64>,
    radius_m: Option<f64>,
}

impl From<RawCraneParams> for CraneParams {
    fn from(r: RawCraneParams) -> CraneParams {
        let t = r.crane_type;
        let d = CraneParams::default_for(t);
        let l = limits(t);
        let c = r.chassis.unwrap_or_default();
        let o = r.outriggers.unwrap_or_default();
        let b = r.boom.unwrap_or_default();
        let w = r.counterweight.unwrap_or_default();
        CraneParams {
            crane_type: t,
            chassis: ChassisParams {
                length_m: c.length_m.unwrap_or(d.chassis.length_m),
                width_m: c.width_m.unwrap_or(d.chassis.width_m),
                axles: c.axles.unwrap_or(d.chassis.axles),
                track_gauge_m: c.track_gauge_m.unwrap_or(d.chassis.track_gauge_m),
                track_shoe_m: c.track_shoe_m.unwrap_or(d.chassis.track_shoe_m),
                mast_height_m: c.mast_height_m.unwrap_or(d.chassis.mast_height_m),
                articulation_deg: c.articulation_deg.unwrap_or(d.chassis.articulation_deg),
            },
            outriggers: Outriggers {
                position: o.position.unwrap_or(d.outriggers.position),
                pad_m: o.pad_m.unwrap_or(d.outriggers.pad_m),
                mats: o.mats.unwrap_or(d.outriggers.mats),
            },
            slew_deg: r.slew_deg.unwrap_or(d.slew_deg),
            boom: BoomParams {
                length_m: b.length_m.unwrap_or(d.boom.length_m),
                angle_deg: b.angle_deg.unwrap_or(d.boom.angle_deg),
                sections: b.sections.unwrap_or(d.boom.sections),
                trolley_m: b.trolley_m.unwrap_or(d.boom.trolley_m),
            },
            jib: r.jib.map(|j| JibParams {
                kind: j.kind.or_else(|| l.jib_kinds.first().copied()).unwrap_or_default(),
                length_m: j.length_m.unwrap_or(l.jib_length.def),
                offset_deg: j.offset_deg.unwrap_or(l.jib_offset.def),
            }),
            counterweight: CounterweightParams {
                slabs: w.slabs.unwrap_or(d.counterweight.slabs),
                carbody: w.carbody.unwrap_or(d.counterweight.carbody),
                counter_jib_m: w.counter_jib_m.unwrap_or(d.counterweight.counter_jib_m),
            },
            superlift: r.superlift.map(|s| SuperliftParams {
                kind: s.kind.unwrap_or_default(),
                mast_m: s.mast_m.unwrap_or(l.superlift_mast.def),
                radius_m: s.radius_m.unwrap_or(l.superlift_radius.def),
            }),
            hook_drop_m: r.hook_drop_m.unwrap_or(d.hook_drop_m),
            dims: r.dims,
        }
    }
}

/// A load. The label is free text; nothing is ever computed from it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct LoadParams {
    pub shape: LoadShape,
    pub width_m: f64,
    pub height_m: f64,
    pub length_m: f64,
    pub label: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RiggingParams {
    pub kind: RiggingKind,
    /// A sling's leg; a spreader beam's top slings; a lifting beam's link to the hook; a
    /// shackle's size.
    pub length_m: f64,
    /// Between the picks along the load (the beam's length for a beam).
    pub spread_m: f64,
    /// A four-leg sling's picks across the load, in plan. `None` (as Phase 3 saved it): the same
    /// as `spread_m`.
    pub spread_width_m: Option<f64>,
    /// A beam's drop slings, beam to pick. `None` (as Phase 3 saved it): the default drop.
    pub drop_m: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteParams {
    pub kind: SiteKind,
    /// Along x: a building's or rack's width, a fence's, road's or ground line's length, a
    /// tank's diameter.
    pub width_m: f64,
    pub height_m: f64,
    /// The plan extent across (y). `None` (as Phase 3 saved it): the height, as Phase 3 drew it.
    pub depth_m: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum LiftKind {
    Crane(CraneParams),
    Load(LoadParams),
    Rigging(RiggingParams),
    Site(SiteParams),
}

/// The wire form: the version is checked before the rest is trusted.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLiftParams {
    version: u32,
    view: View,
    kind: LiftKind,
}

impl TryFrom<RawLiftParams> for LiftParams {
    type Error = String;

    fn try_from(raw: RawLiftParams) -> Result<LiftParams, String> {
        if raw.version != LIFT_VERSION {
            return Err(format!("unsupported lift parameter version {} (this build reads {LIFT_VERSION})", raw.version));
        }
        Ok(LiftParams { version: raw.version, view: raw.view, kind: raw.kind })
    }
}

/// Serialising writes the numbers as they are: a NaN becomes `null`, which does not read back.
/// Call [`LiftParams::clamped`] before saving.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", try_from = "RawLiftParams")]
pub struct LiftParams {
    pub version: u32,
    pub view: View,
    pub kind: LiftKind,
}

impl CraneParams {
    /// The default crane of a type: every field at its table default, then clamped.
    pub fn default_for(t: CraneType) -> CraneParams {
        let l = limits(t);
        CraneParams {
            crane_type: t,
            chassis: ChassisParams {
                length_m: l.chassis_length.def,
                width_m: l.chassis_width.def,
                axles: l.axles.def,
                track_gauge_m: l.track_gauge.def,
                track_shoe_m: l.track_shoe.def,
                mast_height_m: l.mast_height.def,
                articulation_deg: l.articulation.def,
            },
            outriggers: Outriggers { position: l.outriggers.first().copied().unwrap_or_default(), pad_m: l.pad.def, mats: false },
            slew_deg: 0.0,
            boom: BoomParams { length_m: l.boom_length.def, angle_deg: l.boom_angle.def, sections: l.boom_sections.def, trolley_m: l.trolley.def },
            jib: None,
            counterweight: CounterweightParams { slabs: l.slabs.def, carbody: false, counter_jib_m: l.counter_jib.def },
            superlift: None,
            hook_drop_m: l.hook_drop.def,
            dims: None,
        }
        .clamped()
    }

    /// Every field held to what the crane type allows: non-finite numbers become the default,
    /// out-of-range numbers the nearest limit, and options the type does not take are removed
    /// or reset. Idempotent.
    ///
    /// The engineer's dimensions (`dims`) are kept as asked, so what was asked can still be
    /// reported ([`crate::clamped_dims`]); the ones the type does not use, or that are not
    /// numbers, are removed. Those that stand for another field (a carrier length is
    /// `chassis.lengthM`) are written into it first, so it is clamped with the rest.
    pub fn clamped(mut self) -> CraneParams {
        crate::recipe::dims::settle(&mut self);
        let l = limits(self.crane_type);
        let c = &mut self.chassis;
        c.length_m = l.chassis_length.fix(c.length_m);
        c.width_m = l.chassis_width.fix(c.width_m);
        c.axles = l.axles.fix(c.axles);
        c.track_gauge_m = l.track_gauge.fix(c.track_gauge_m);
        c.track_shoe_m = l.track_shoe.fix(c.track_shoe_m);
        c.mast_height_m = l.mast_height.fix(c.mast_height_m);
        c.articulation_deg = l.articulation.fix(c.articulation_deg);

        let o = &mut self.outriggers;
        if !l.outriggers.contains(&o.position) {
            o.position = l.outriggers.first().copied().unwrap_or_default();
        }
        o.pad_m = l.pad.fix(o.pad_m);
        // Mats go under deployed pads, or under the tracks of a type that takes track mats.
        o.mats = o.mats && (o.position != crate::OutriggerPosition::None || l.track_mats);

        // Slew is an angle that wraps, not a value that can be out of range: it is folded into
        // [0, 360). `rem_euclid` of a tiny negative rounds up to exactly 360, so that maps to 0.
        let slew = if self.slew_deg.is_finite() { self.slew_deg.rem_euclid(360.0) } else { 0.0 };
        // A type that does not slew keeps its boom straight ahead.
        self.slew_deg = if slew >= 360.0 || !l.slews { 0.0 } else { slew };

        let b = &mut self.boom;
        b.length_m = l.boom_length.fix(b.length_m);
        b.angle_deg = l.boom_angle.fix(b.angle_deg);
        b.sections = l.boom_sections.fix(b.sections);
        // The trolley stays on the jib, short of its tip.
        b.trolley_m = l.trolley.fix_within(b.trolley_m, b.length_m - crate::recipe::defaults::TROLLEY_TIP_CLEAR);

        self.jib = match (self.jib, l.jib_kinds.first()) {
            (Some(j), Some(&first)) => {
                let kind = if l.jib_kinds.contains(&j.kind) { j.kind } else { first };
                let offset = if kind == JibKind::Luffing { l.jib_offset_luffing } else { l.jib_offset };
                Some(JibParams { kind, length_m: l.jib_length.fix(j.length_m), offset_deg: offset.fix(j.offset_deg) })
            }
            _ => None,
        };

        let w = &mut self.counterweight;
        w.slabs = l.slabs.fix(w.slabs);
        w.carbody = w.carbody && l.carbody;
        w.counter_jib_m = l.counter_jib.fix(w.counter_jib_m);

        self.superlift = match self.superlift {
            Some(s) if l.superlift => {
                Some(SuperliftParams { kind: s.kind, mast_m: l.superlift_mast.fix(s.mast_m), radius_m: l.superlift_radius.fix(s.radius_m) })
            }
            _ => None,
        };

        // The jib tip never comes below the hook block's height (Task 4.7): a jib that would point
        // lower is luffed up to it.
        let lowest = crate::recipe::jib::ground_offset(&self);
        if let (Some(j), Some(offset)) = (self.jib.as_mut(), lowest) {
            j.offset_deg = offset;
        }

        // Last, from every other field as clamped above: the hook may be lowered to the ground and
        // no further (Phase 4, Open question 2), so the drop is held to the hang point's height.
        let hang = crate::recipe::hang_height(&self);
        self.hook_drop_m = l.hook_drop.fix_within(self.hook_drop_m, hang);
        self
    }
}

impl Default for CraneParams {
    fn default() -> CraneParams {
        CraneParams::default_for(CraneType::default())
    }
}

impl Default for LoadParams {
    fn default() -> LoadParams {
        let l = object_limits();
        LoadParams {
            shape: LoadShape::Box,
            width_m: l.load_width.def,
            height_m: l.load_height.def,
            length_m: l.load_length.def,
            label: String::new(),
        }
    }
}

impl LoadParams {
    /// The load a placement of `shape` starts from: the common defaults, except that a vertical
    /// vessel stands [`LOAD_VERTICAL_H_PER_D`](crate::recipe::defaults) diameters tall.
    pub fn for_shape(shape: LoadShape) -> LoadParams {
        let d = LoadParams::default();
        match shape {
            LoadShape::VesselVertical => LoadParams { shape, height_m: d.width_m * crate::recipe::defaults::LOAD_VERTICAL_H_PER_D, ..d }.clamped(),
            _ => LoadParams { shape, ..d },
        }
    }

    pub fn clamped(mut self) -> LoadParams {
        let l = object_limits();
        self.width_m = l.load_width.fix(self.width_m);
        self.height_m = l.load_height.fix(self.height_m);
        self.length_m = l.load_length.fix(self.length_m);
        if let Some((end, _)) = self.label.char_indices().nth(MAX_LABEL_CHARS) {
            self.label.truncate(end);
        }
        // A label is one line of text: control characters (line breaks, tabs) become spaces and
        // the ends are trimmed. Nothing else about the text changes.
        if self.label.chars().any(char::is_control) || self.label.trim() != self.label {
            let spaced: String = self.label.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
            self.label = spaced.trim().to_string();
        }
        self
    }
}

impl Default for RiggingParams {
    fn default() -> RiggingParams {
        let l = object_limits();
        RiggingParams {
            kind: RiggingKind::Sling2Leg,
            length_m: l.rigging_length.def,
            spread_m: l.rigging_spread.def,
            spread_width_m: None,
            drop_m: None,
        }
    }
}

impl RiggingParams {
    /// The rigging a placement of `kind` starts from: the common defaults, except that a lifting
    /// beam's length (its link to the hook) starts short.
    pub fn for_kind(kind: RiggingKind) -> RiggingParams {
        let d = RiggingParams::default();
        match kind {
            RiggingKind::LiftingBeam => RiggingParams { kind, length_m: crate::recipe::defaults::RIG_LINK_DEF, ..d }.clamped(),
            _ => RiggingParams { kind, ..d },
        }
    }

    pub fn clamped(mut self) -> RiggingParams {
        let l = object_limits();
        self.length_m = l.rigging_length.fix(self.length_m);
        self.spread_m = l.rigging_spread.fix(self.spread_m);
        self.spread_width_m = self.spread_width_m.map(|v| l.rigging_spread.fix(v));
        self.drop_m = self.drop_m.map(|v| l.rigging_drop.fix(v));
        self
    }

    /// The spread across the load in plan (`spread_width_m`, or `spread_m` when unset).
    pub fn spread_width(&self) -> f64 {
        self.spread_width_m.unwrap_or(self.spread_m)
    }

    /// A beam's drop (`drop_m`, or the default when unset).
    pub fn drop(&self) -> f64 {
        self.drop_m.unwrap_or(object_limits().rigging_drop.def)
    }
}

impl Default for SiteParams {
    fn default() -> SiteParams {
        let l = object_limits();
        SiteParams { kind: SiteKind::Building, width_m: l.site_width.def, height_m: l.site_height.def, depth_m: None }
    }
}

impl SiteParams {
    pub fn clamped(mut self) -> SiteParams {
        let l = object_limits();
        self.width_m = l.site_width.fix(self.width_m);
        self.height_m = l.site_height.fix(self.height_m);
        self.depth_m = self.depth_m.map(|v| l.site_depth.fix(v));
        self
    }

    /// The plan extent across (`depth_m`, or the height when unset).
    pub fn depth(&self) -> f64 {
        self.depth_m.unwrap_or(self.height_m)
    }
}

impl LiftParams {
    /// Every number held in range; see [`CraneParams::clamped`]. Idempotent.
    pub fn clamped(self) -> LiftParams {
        let kind = match self.kind {
            LiftKind::Crane(c) => LiftKind::Crane(c.clamped()),
            LiftKind::Load(l) => LiftKind::Load(l.clamped()),
            LiftKind::Rigging(r) => LiftKind::Rigging(r.clamped()),
            LiftKind::Site(s) => LiftKind::Site(s.clamped()),
        };
        LiftParams { version: LIFT_VERSION, view: self.view, kind }
    }

    /// The default crane of type `t`, drawn in view `v`.
    pub fn default_for(t: CraneType, v: View) -> LiftParams {
        LiftParams { version: LIFT_VERSION, view: v, kind: LiftKind::Crane(CraneParams::default_for(t)) }
    }
}

/// One of the engineer's own dimensions, by its name in a lift-plan file and in `lift.set`'s
/// `dims`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DimField {
    CarrierLength,
    CarrierWidth,
    Axles,
    FrontBody,
    RearBody,
    BodyLength,
    TrackLength,
    TrackGauge,
    TrackShoe,
    BoomPivotHeight,
    BoomPivotOffset,
    SlewCentreFromFront,
    TailSwing,
    OutriggerSpreadLong,
    OutriggerSpreadTrans,
    LegReach,
    LegAngle,
    MastHeight,
    CounterJib,
    SuperliftRadius,
    SuperliftMast,
}

impl DimField {
    pub const ALL: [DimField; 21] = [
        DimField::CarrierLength,
        DimField::CarrierWidth,
        DimField::Axles,
        DimField::FrontBody,
        DimField::RearBody,
        DimField::BodyLength,
        DimField::TrackLength,
        DimField::TrackGauge,
        DimField::TrackShoe,
        DimField::BoomPivotHeight,
        DimField::BoomPivotOffset,
        DimField::SlewCentreFromFront,
        DimField::TailSwing,
        DimField::OutriggerSpreadLong,
        DimField::OutriggerSpreadTrans,
        DimField::LegReach,
        DimField::LegAngle,
        DimField::MastHeight,
        DimField::CounterJib,
        DimField::SuperliftRadius,
        DimField::SuperliftMast,
    ];

    /// The name a file and `lift.set` give it (`carrierLengthM`).
    pub fn name(self) -> &'static str {
        match self {
            DimField::CarrierLength => "carrierLengthM",
            DimField::CarrierWidth => "carrierWidthM",
            DimField::Axles => "axles",
            DimField::FrontBody => "frontBodyM",
            DimField::RearBody => "rearBodyM",
            DimField::BodyLength => "bodyLengthM",
            DimField::TrackLength => "trackLengthM",
            DimField::TrackGauge => "trackGaugeM",
            DimField::TrackShoe => "trackShoeM",
            DimField::BoomPivotHeight => "boomPivotHeightM",
            DimField::BoomPivotOffset => "boomPivotOffsetM",
            DimField::SlewCentreFromFront => "slewCentreFromFrontM",
            DimField::TailSwing => "tailSwingM",
            DimField::OutriggerSpreadLong => "outriggerSpreadLongM",
            DimField::OutriggerSpreadTrans => "outriggerSpreadTransM",
            DimField::LegReach => "legReachM",
            DimField::LegAngle => "legAngleDeg",
            DimField::MastHeight => "mastHeightM",
            DimField::CounterJib => "counterJibM",
            DimField::SuperliftRadius => "superliftRadiusM",
            DimField::SuperliftMast => "superliftMastM",
        }
    }

    /// The field named `name`, spelled exactly.
    pub fn from_name(name: &str) -> Option<DimField> {
        DimField::ALL.into_iter().find(|f| f.name() == name)
    }

    /// What it is, in words, with its unit: the label Properties shows.
    pub fn label(self) -> &'static str {
        match self {
            DimField::CarrierLength => "Carrier length (m)",
            DimField::CarrierWidth => "Carrier width (m)",
            DimField::Axles => "Axles",
            DimField::FrontBody => "Front body (m)",
            DimField::RearBody => "Rear body (m)",
            DimField::BodyLength => "Body length (m)",
            DimField::TrackLength => "Track length (m)",
            DimField::TrackGauge => "Track gauge (m)",
            DimField::TrackShoe => "Track shoe (m)",
            DimField::BoomPivotHeight => "Boom pivot height (m)",
            DimField::BoomPivotOffset => "Boom pivot offset (m)",
            DimField::SlewCentreFromFront => "Slew centre from front (m)",
            DimField::TailSwing => "Tail swing (m)",
            DimField::OutriggerSpreadLong => "Outrigger spread along (m)",
            DimField::OutriggerSpreadTrans => "Outrigger spread across (m)",
            DimField::LegReach => "Leg reach (m)",
            DimField::LegAngle => "Leg angle (°)",
            DimField::MastHeight => "Mast height (m)",
            DimField::CounterJib => "Counter-jib (m)",
            DimField::SuperliftRadius => "Superlift radius (m)",
            DimField::SuperliftMast => "Superlift mast (m)",
        }
    }

    /// The unit word of the field's figures ("m", "deg", or "" for a count).
    pub fn unit(self) -> &'static str {
        match self {
            DimField::Axles => "",
            DimField::LegAngle => "deg",
            _ => "m",
        }
    }
}

/// The engineer's own dimensions of a crane, each optional (metres; degrees for `legAngleDeg`).
/// Written out in full, unset ones as `null`, so `lift.set` can give any one of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct CraneDims {
    pub carrier_length_m: Option<f64>,
    pub carrier_width_m: Option<f64>,
    pub axles: Option<u32>,
    pub front_body_m: Option<f64>,
    pub rear_body_m: Option<f64>,
    pub body_length_m: Option<f64>,
    pub track_length_m: Option<f64>,
    pub track_gauge_m: Option<f64>,
    pub track_shoe_m: Option<f64>,
    pub boom_pivot_height_m: Option<f64>,
    pub boom_pivot_offset_m: Option<f64>,
    pub slew_centre_from_front_m: Option<f64>,
    pub tail_swing_m: Option<f64>,
    pub outrigger_spread_long_m: Option<f64>,
    pub outrigger_spread_trans_m: Option<f64>,
    pub leg_reach_m: Option<f64>,
    pub leg_angle_deg: Option<f64>,
    pub mast_height_m: Option<f64>,
    pub counter_jib_m: Option<f64>,
    pub superlift_radius_m: Option<f64>,
    pub superlift_mast_m: Option<f64>,
}

impl CraneDims {
    /// The value of `f` as given.
    pub fn get(&self, f: DimField) -> Option<f64> {
        match f {
            DimField::CarrierLength => self.carrier_length_m,
            DimField::CarrierWidth => self.carrier_width_m,
            DimField::Axles => self.axles.map(f64::from),
            DimField::FrontBody => self.front_body_m,
            DimField::RearBody => self.rear_body_m,
            DimField::BodyLength => self.body_length_m,
            DimField::TrackLength => self.track_length_m,
            DimField::TrackGauge => self.track_gauge_m,
            DimField::TrackShoe => self.track_shoe_m,
            DimField::BoomPivotHeight => self.boom_pivot_height_m,
            DimField::BoomPivotOffset => self.boom_pivot_offset_m,
            DimField::SlewCentreFromFront => self.slew_centre_from_front_m,
            DimField::TailSwing => self.tail_swing_m,
            DimField::OutriggerSpreadLong => self.outrigger_spread_long_m,
            DimField::OutriggerSpreadTrans => self.outrigger_spread_trans_m,
            DimField::LegReach => self.leg_reach_m,
            DimField::LegAngle => self.leg_angle_deg,
            DimField::MastHeight => self.mast_height_m,
            DimField::CounterJib => self.counter_jib_m,
            DimField::SuperliftRadius => self.superlift_radius_m,
            DimField::SuperliftMast => self.superlift_mast_m,
        }
    }

    /// `f` set to `v` (`None` clears it). A count is held to what a count holds.
    pub fn set(&mut self, f: DimField, v: Option<f64>) {
        let slot = match f {
            DimField::Axles => {
                self.axles = v.filter(|x| x.is_finite()).map(|x| x.clamp(0.0, f64::from(u32::MAX)) as u32);
                return;
            }
            DimField::CarrierLength => &mut self.carrier_length_m,
            DimField::CarrierWidth => &mut self.carrier_width_m,
            DimField::FrontBody => &mut self.front_body_m,
            DimField::RearBody => &mut self.rear_body_m,
            DimField::BodyLength => &mut self.body_length_m,
            DimField::TrackLength => &mut self.track_length_m,
            DimField::TrackGauge => &mut self.track_gauge_m,
            DimField::TrackShoe => &mut self.track_shoe_m,
            DimField::BoomPivotHeight => &mut self.boom_pivot_height_m,
            DimField::BoomPivotOffset => &mut self.boom_pivot_offset_m,
            DimField::SlewCentreFromFront => &mut self.slew_centre_from_front_m,
            DimField::TailSwing => &mut self.tail_swing_m,
            DimField::OutriggerSpreadLong => &mut self.outrigger_spread_long_m,
            DimField::OutriggerSpreadTrans => &mut self.outrigger_spread_trans_m,
            DimField::LegReach => &mut self.leg_reach_m,
            DimField::LegAngle => &mut self.leg_angle_deg,
            DimField::MastHeight => &mut self.mast_height_m,
            DimField::CounterJib => &mut self.counter_jib_m,
            DimField::SuperliftRadius => &mut self.superlift_radius_m,
            DimField::SuperliftMast => &mut self.superlift_mast_m,
        };
        *slot = v;
    }

    /// Every field given, in [`DimField::ALL`] order.
    pub fn given(&self) -> Vec<(DimField, f64)> {
        DimField::ALL.into_iter().filter_map(|f| self.get(f).map(|v| (f, v))).collect()
    }
}
