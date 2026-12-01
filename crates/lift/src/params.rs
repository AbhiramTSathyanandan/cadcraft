//! The parameters of lift objects, and the rules that keep them in range.
//!
//! Serialised with camelCase field names and lower-camel variant names, like `ArrayParams`.
//! Unknown fields are ignored and missing fields take the type's default.

use serde::{Deserialize, Serialize};

use crate::limits::limits;

/// The only parameter version this build reads and writes.
pub const LIFT_VERSION: u32 = 1;

/// Longest label a load may carry, in characters.
pub const MAX_LABEL_CHARS: usize = 200;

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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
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

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Outriggers {
    pub position: OutriggerPosition,
    pub pad_m: f64,
    pub mats: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct BoomParams {
    /// Boom, or jib length for towers.
    pub length_m: f64,
    pub angle_deg: f64,
    pub sections: u32,
    /// Tower trolley position, which is the hook radius.
    pub trolley_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct JibParams {
    pub kind: JibKind,
    pub length_m: f64,
    pub offset_deg: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CounterweightParams {
    pub slabs: u32,
    pub carbody: bool,
    /// Tower counter-jib length.
    pub counter_jib_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SuperliftParams {
    pub kind: SuperliftKind,
    pub mast_m: f64,
    pub radius_m: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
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
    pub length_m: f64,
    pub spread_m: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct SiteParams {
    pub kind: SiteKind,
    pub width_m: f64,
    pub height_m: f64,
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
        }
        .clamped()
    }

    /// Every field held to what the crane type allows: non-finite numbers become the default,
    /// out-of-range numbers the nearest limit, and options the type does not take are removed
    /// or reset. Idempotent.
    pub fn clamped(mut self) -> CraneParams {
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
        o.mats = o.mats && o.position != crate::OutriggerPosition::None;

        self.slew_deg = if self.slew_deg.is_finite() { self.slew_deg.rem_euclid(360.0) } else { 0.0 };

        let b = &mut self.boom;
        b.length_m = l.boom_length.fix(b.length_m);
        b.angle_deg = l.boom_angle.fix(b.angle_deg);
        b.sections = l.boom_sections.fix(b.sections);
        b.trolley_m = l.trolley.fix_within(b.trolley_m, b.length_m);

        self.jib = match (self.jib, l.jib_kinds.first()) {
            (Some(j), Some(&first)) => Some(JibParams {
                kind: if l.jib_kinds.contains(&j.kind) { j.kind } else { first },
                length_m: l.jib_length.fix(j.length_m),
                offset_deg: l.jib_offset.fix(j.offset_deg),
            }),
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

        let base = if l.mast_adds_tip_height { self.chassis.mast_height_m } else { 0.0 };
        let tip = base + self.boom.length_m * self.boom.angle_deg.to_radians().sin();
        self.hook_drop_m = l.hook_drop.fix_within(self.hook_drop_m, tip.max(0.0));
        self
    }
}

impl Default for CraneParams {
    fn default() -> CraneParams {
        CraneParams::default_for(CraneType::default())
    }
}

impl Default for ChassisParams {
    fn default() -> ChassisParams {
        CraneParams::default().chassis
    }
}

impl Default for BoomParams {
    fn default() -> BoomParams {
        CraneParams::default().boom
    }
}

impl Default for JibParams {
    fn default() -> JibParams {
        JibParams { kind: JibKind::FixedFly, length_m: 10.0, offset_deg: 0.0 }
    }
}

impl Default for SuperliftParams {
    fn default() -> SuperliftParams {
        SuperliftParams { kind: SuperliftKind::Tray, mast_m: 15.0, radius_m: 12.0 }
    }
}

const MIN_SIZE_M: f64 = 0.1;
const MAX_SIZE_M: f64 = 500.0;

fn size(v: f64, def: f64) -> f64 {
    (if v.is_finite() { v } else { def }).clamp(MIN_SIZE_M, MAX_SIZE_M)
}

impl Default for LoadParams {
    fn default() -> LoadParams {
        LoadParams { shape: LoadShape::Box, width_m: 2.0, height_m: 2.0, length_m: 4.0, label: String::new() }
    }
}

impl LoadParams {
    pub fn clamped(mut self) -> LoadParams {
        let d = LoadParams::default();
        self.width_m = size(self.width_m, d.width_m);
        self.height_m = size(self.height_m, d.height_m);
        self.length_m = size(self.length_m, d.length_m);
        if let Some((end, _)) = self.label.char_indices().nth(MAX_LABEL_CHARS) {
            self.label.truncate(end);
        }
        self
    }
}

impl Default for RiggingParams {
    fn default() -> RiggingParams {
        RiggingParams { kind: RiggingKind::Sling2Leg, length_m: 4.0, spread_m: 2.0 }
    }
}

impl RiggingParams {
    pub fn clamped(mut self) -> RiggingParams {
        let d = RiggingParams::default();
        self.length_m = size(self.length_m, d.length_m);
        self.spread_m = (if self.spread_m.is_finite() { self.spread_m } else { d.spread_m }).clamp(0.0, 50.0);
        self
    }
}

impl Default for SiteParams {
    fn default() -> SiteParams {
        SiteParams { kind: SiteKind::Building, width_m: 10.0, height_m: 6.0 }
    }
}

impl SiteParams {
    pub fn clamped(mut self) -> SiteParams {
        let d = SiteParams::default();
        self.width_m = size(self.width_m, d.width_m);
        self.height_m = size(self.height_m, d.height_m);
        self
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
