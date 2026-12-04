//! The typed lift plan. Field names are the file's (camelCase); every object keeps its `x-` keys
//! in `extras` so a read-back returns them. Built only from a file [`crate::parse`] has checked.

use std::collections::BTreeMap;

use cadcraft_lift::{CraneType, JibKind, LoadShape, OutriggerPosition, RiggingKind, SiteKind, SuperliftKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `x-` keys, kept as written and never drawn.
pub type Extras = BTreeMap<String, Value>;

/// A figure the engineer supplies: drawn as `text`, exactly as typed. `value`, `unit`, `source`
/// and `suppliedBy` are the engineer's own records; Craneye CAD never computes with them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Figure {
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub value: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplied_by: Option<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

impl Figure {
    /// The text as drawn: control characters (line breaks, tabs), bidirectional overrides and
    /// isolates (U+202A-202E, U+2066-2069) and line and paragraph separators (U+2028, U+2029)
    /// become spaces, so a figure is never drawn broken or reordered. Nothing else changes, not
    /// even leading or trailing spaces.
    pub fn drawn_text(&self) -> String {
        drawn_str(&self.text)
    }
}

/// `s` as drawn: [`Figure::drawn_text`]'s rule for any text of the file (a label, a title).
pub fn drawn_str(s: &str) -> String {
    s.chars().map(|c| if breaks_the_line(c) { ' ' } else { c }).collect()
}

fn breaks_the_line(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}' | '\u{200E}' | '\u{200F}' | '\u{061C}')
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LiftPlan {
    #[serde(rename = "$schema", skip_serializing_if = "Option::is_none")]
    pub schema: Option<String>,
    pub format: String,
    pub version: u32,
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    pub units: Units,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supplied_by: Option<SuppliedBy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<Sheet>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title_block: Option<TitleBlock>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<Site>,
    pub cranes: Vec<Crane>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loads: Vec<Load>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rigging: Vec<Rigging>,
    pub stages: Vec<Stage>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub zones: Vec<Zone>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<Dimension>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lift_data: Option<LiftData>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// Always metres and degrees; the file says so to make the units explicit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Units {
    pub length: String,
    pub angle: String,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SuppliedBy {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub organisation: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub agent_version: Option<String>,
    /// As typed; never read as a date.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub prepared_at: Option<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    LoadChart,
    Brochure,
    Survey,
    Calculation,
    Other,
}

/// A document the engineer used. `file` is text only: Craneye CAD never opens it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: String,
    pub kind: SourceKind,
    pub title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Paper {
    A3,
    A1,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SheetView {
    Elevation,
    Plan,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paper: Option<Paper>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<SheetView>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// The title block's fields, stored as typed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TitleBlock {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub client: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawing_no: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revision: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scale: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sheet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawn_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checked_by: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub approved_by: Option<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Site {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<SiteObject>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// A site object at `at` (site metres, x east, y north), turned by `rotationDeg`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteObject {
    pub id: String,
    pub kind: SiteKind,
    pub at: [f64; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rotation_deg: Option<f64>,
    pub width_m: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub depth_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub height_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Crane {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(rename = "type")]
    pub crane_type: CraneType,
    /// The model the engineer names, drawn as typed. Craneye CAD knows no crane models.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<Figure>,
    pub position: Position,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dims: Option<Dims>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub configuration: Option<Configuration>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// Where the crane's slew centre stands (site metres) and which way its carrier points.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Position {
    pub at: [f64; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pub heading_deg: Option<f64>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// The crane's own dimensions, in metres (degrees for `legAngleDeg`). Each one left out takes
/// the crane type's default shape.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Dims {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carrier_length_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carrier_width_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axles: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub front_body_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rear_body_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body_length_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_length_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_gauge_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track_shoe_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boom_pivot_height_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boom_pivot_offset_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slew_centre_from_front_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tail_swing_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outrigger_spread_long_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outrigger_spread_trans_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leg_reach_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leg_angle_deg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mast_height_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counter_jib_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub superlift_radius_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub superlift_mast_m: Option<f64>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Configuration {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boom: Option<Boom>,
    /// `null` or left out: no jib.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jib: Option<Jib>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub counterweight: Option<Counterweight>,
    /// `null` or left out: no superlift.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub superlift: Option<Superlift>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outriggers: Option<OutriggerConfig>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Figure>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Boom {
    pub length_m: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sections: Option<u32>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Jib {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<JibKind>,
    pub length_m: f64,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Counterweight {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slabs: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carbody: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<Figure>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Superlift {
    pub kind: SuperliftKind,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OutriggerConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<OutriggerPosition>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pad_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mats: Option<bool>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Load {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    pub shape: LoadShape,
    pub length_m: f64,
    pub width_m: f64,
    pub height_m: f64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<Figure>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rigging {
    pub id: String,
    pub crane: String,
    pub load: String,
    pub kind: RiggingKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leg_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spread_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spread_width_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drop_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<Figure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub weight: Option<Figure>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Stage {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub cranes: Vec<StageCrane>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageCrane {
    pub crane: String,
    pub pose: Pose,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load: Option<String>,
    /// Where the engineer expects the load in plan (site metres): checked against the hook,
    /// never moved to it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub load_at: Option<[f64; 2]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub figures: Option<StageFigures>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// A crane's pose in a stage: geometry only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Pose {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub slew_deg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub boom_angle_deg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hook_height_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub jib_offset_deg: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trolley_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub articulation_deg: Option<f64>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// The figures of one crane in one stage, each drawn as typed.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageFigures {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub radius: Option<Figure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub gross_load: Option<Figure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub capacity: Option<Figure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub utilisation: Option<Figure>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub chart_reference: Option<Figure>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ZoneKind {
    Swing,
    Exclusion,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Zone {
    pub crane: String,
    pub kind: ZoneKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub margin_m: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DimensionWhat {
    Radius,
    BoomLength,
    BoomAngle,
    JibAngle,
    HookHeight,
    TailSwing,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Dimension {
    pub crane: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    pub what: DimensionWhat,
    #[serde(flatten)]
    pub extras: Extras,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiftData {
    pub rows: Vec<LiftDataRow>,
    #[serde(flatten)]
    pub extras: Extras,
}

/// One row the engineer adds to the lift data table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LiftDataRow {
    pub label: String,
    pub value: Figure,
    #[serde(flatten)]
    pub extras: Extras,
}
