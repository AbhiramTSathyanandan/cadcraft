//! What a drawn lift plan is checked for: geometry only, never a figure.
//!
//! A [`Check`] is a warning (never a silent fix): the drawing keeps the engineer's numbers and the
//! check says where they do not agree with each other, with the numbers stated and drawn. The
//! tolerances are Craneye's own and provisional: lengths 0.05 m or 0.5 %, angles 0.2 degrees.
//!
//! The drawing engine measures what it drew and calls these; the functions here are plain
//! arithmetic on lengths, angles and positions the file gives as numbers. No check reads a load,
//! weight, capacity or utilisation figure.

use cadcraft_lift::limits;
use serde::Serialize;
use serde_json::{Value, json};

use crate::LiftPlan;

/// Lengths agree within this many metres or [`LENGTH_TOLERANCE_REL`] of the stated one, whichever
/// is larger (provisional).
pub const LENGTH_TOLERANCE_M: f64 = 0.05;
pub const LENGTH_TOLERANCE_REL: f64 = 0.005;
/// Angles agree within this many degrees (provisional).
pub const ANGLE_TOLERANCE_DEG: f64 = 0.2;

/// The codes of the geometry checks.
pub const CODES: &[&str] = &[
    "radius_mismatch",
    "hook_height_unreachable",
    "load_not_under_hook",
    "tandem_hooks_not_over_picks",
    "rigging_legs_too_short",
    "boom_clashes_with_site_object",
    "load_clashes_with_site_object",
    "load_below_ground",
    "slew_ignored_on_non_slewing_type",
    "outrigger_station_over_wheel",
];

/// What kind of notice a check is: about the geometry the engineer gave, or about how the sheet
/// shows it (its scale, where the table went, text cut to a column).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Geometry,
    Sheet,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Check {
    pub code: &'static str,
    pub kind: Kind,
    /// Always "warning": nothing here stops a drawing.
    pub severity: &'static str,
    /// RFC 6901 pointer of the place in the file.
    pub pointer: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub crane: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    /// Where it is, in site metres.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<[f64; 2]>,
    pub message: String,
    /// The number the file states and the number the drawing has (metres or degrees).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stated: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub drawn: Option<f64>,
}

impl Check {
    pub fn new(code: &'static str, pointer: impl Into<String>, message: impl Into<String>) -> Check {
        Check {
            code,
            kind: Kind::Geometry,
            severity: "warning",
            pointer: pointer.into(),
            crane: None,
            stage: None,
            at: None,
            message: message.into(),
            stated: None,
            drawn: None,
        }
    }

    pub fn sheet(mut self) -> Check {
        self.kind = Kind::Sheet;
        self
    }

    pub fn of(mut self, crane: &str, stage: &str) -> Check {
        self.crane = Some(crane.to_string());
        self.stage = Some(stage.to_string());
        self
    }

    pub fn at(mut self, at: [f64; 2]) -> Check {
        self.at = Some(at);
        self
    }

    pub fn numbers(mut self, stated: f64, drawn: f64) -> Check {
        self.stated = Some(stated);
        self.drawn = Some(drawn);
        self
    }

    pub fn to_json(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// The codes of the notices about the sheet itself.
pub const SHEET_CODES: &[&str] = &[
    "scale_changed_to_fit",
    "scale_too_small_to_read",
    "table_on_second_sheet",
    "table_overflows_sheet",
    "figure_text_shortened_on_sheet",
    "layout_not_deleted",
    "zone_needs_plan",
    "dimension_needs_view",
];

/// Two lengths that should agree do not: the difference is more than the larger of
/// [`LENGTH_TOLERANCE_M`] and [`LENGTH_TOLERANCE_REL`] of the stated one.
pub fn lengths_differ(stated: f64, drawn: f64) -> bool {
    (stated - drawn).abs() > LENGTH_TOLERANCE_M.max(LENGTH_TOLERANCE_REL * stated.abs())
}

/// Two angles that should agree do not (degrees; the difference folded into 0..=180).
pub fn angles_differ(stated: f64, drawn: f64) -> bool {
    let d = (stated - drawn).rem_euclid(360.0);
    d.min(360.0 - d) > ANGLE_TOLERANCE_DEG
}

/// A rectangle in site metres: its centre, its size along and across, and its turn
/// (degrees anticlockwise from east).
#[derive(Clone, Copy, Debug)]
pub struct Footprint {
    pub centre: [f64; 2],
    pub along_m: f64,
    pub across_m: f64,
    pub rotation_deg: f64,
}

impl Footprint {
    /// Whether the point is on or inside the rectangle.
    pub fn contains(&self, p: [f64; 2]) -> bool {
        let (s, c) = self.rotation_deg.to_radians().sin_cos();
        let (dx, dy) = (p[0] - self.centre[0], p[1] - self.centre[1]);
        let (x, y) = (dx * c + dy * s, -dx * s + dy * c);
        x.abs() <= self.along_m / 2.0 && y.abs() <= self.across_m / 2.0
    }

    /// Whether two rectangles overlap: some sample point of one (a grid over it, edges and
    /// corners included) is inside the other.
    pub fn overlaps(&self, other: &Footprint) -> bool {
        let grid = |f: &Footprint| -> Vec<[f64; 2]> {
            let (s, c) = f.rotation_deg.to_radians().sin_cos();
            let n = 12;
            let mut v = Vec::with_capacity((n + 1) * (n + 1));
            for i in 0..=n {
                for j in 0..=n {
                    let x = (i as f64 / n as f64 - 0.5) * f.along_m;
                    let y = (j as f64 / n as f64 - 0.5) * f.across_m;
                    v.push([f.centre[0] + x * c - y * s, f.centre[1] + x * s + y * c]);
                }
            }
            v
        };
        grid(self).into_iter().any(|p| other.contains(p)) || grid(other).into_iter().any(|p| self.contains(p))
    }
}

/// A straight member given by two points in site metres and the heights above the ground at each
/// end (a boom or a jib seen from above and from the side).
#[derive(Clone, Copy, Debug)]
pub struct Member {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub from_height_m: f64,
    pub to_height_m: f64,
}

/// How a member passes a building-like box of `height_m` standing on `footprint`: `None` when it
/// does not enter the footprint; else the least vertical clearance over the box along the part
/// inside it, with where that is (negative: it passes through the box).
pub fn clearance_over(m: &Member, footprint: &Footprint, height_m: f64) -> Option<(f64, [f64; 2])> {
    const STEPS: usize = 400;
    let mut best: Option<(f64, [f64; 2])> = None;
    for i in 0..=STEPS {
        let t = i as f64 / STEPS as f64;
        let p = [m.from[0] + (m.to[0] - m.from[0]) * t, m.from[1] + (m.to[1] - m.from[1]) * t];
        if !footprint.contains(p) {
            continue;
        }
        let z = m.from_height_m + (m.to_height_m - m.from_height_m) * t;
        let clearance = z - height_m;
        if best.is_none_or(|(c, _)| clearance < c) {
            best = Some((clearance, p));
        }
    }
    best
}

/// Checks that need only the model of the file, not a drawing.
pub fn check_model(plan: &LiftPlan) -> Vec<Check> {
    let mut out = Vec::new();
    for (j, st) in plan.stages.iter().enumerate() {
        for (m, sc) in st.cranes.iter().enumerate() {
            let Some(c) = plan.cranes.iter().find(|c| c.id == sc.crane) else { continue };
            // A type that does not slew keeps its boom straight ahead: a slew in the file would be
            // ignored by the drawing. The file refuses it on reading; this guards a model built
            // some other way.
            if !limits(c.crane_type).slews && sc.pose.slew_deg.is_some_and(|v| v != 0.0) {
                let at = c.position.at;
                out.push(
                    Check::new(
                        "slew_ignored_on_non_slewing_type",
                        format!("/stages/{j}/cranes/{m}/pose/slewDeg"),
                        "this crane type does not slew, so the slew in the pose is ignored and the boom is drawn straight ahead",
                    )
                    .of(&c.id, &st.id)
                    .at(at),
                );
            }
        }
    }
    out
}

/// The notice list as JSON (what a draw returns as `warnings` and `lift.plan.checks` as `checks`).
pub fn to_json(checks: &[Check]) -> Value {
    Value::Array(checks.iter().map(Check::to_json).collect())
}

/// The checks back from the JSON form (for the ones that were stored with a drawing).
pub fn from_json(v: &Value) -> Vec<Check> {
    let Some(a) = v.as_array() else { return Vec::new() };
    a.iter()
        .filter_map(|x| {
            let code = x.get("code").and_then(Value::as_str)?;
            let known: &'static str = CODES.iter().chain(SHEET_CODES.iter()).copied().find(|c| *c == code)?;
            let mut c = Check::new(known, x.get("pointer").and_then(Value::as_str)?, x.get("message").and_then(Value::as_str)?);
            if x.get("kind").and_then(Value::as_str) == Some("sheet") {
                c.kind = Kind::Sheet;
            }
            c.crane = x.get("crane").and_then(Value::as_str).map(str::to_string);
            c.stage = x.get("stage").and_then(Value::as_str).map(str::to_string);
            c.at = x.get("at").and_then(|p| Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?]));
            c.stated = x.get("stated").and_then(Value::as_f64);
            c.drawn = x.get("drawn").and_then(Value::as_f64);
            Some(c)
        })
        .collect()
}

/// `json!` of one check, for callers that build notices by hand.
pub fn notice(code: &str, pointer: &str, message: &str) -> Value {
    json!({ "code": code, "kind": "sheet", "severity": "warning", "pointer": pointer, "message": message })
}
