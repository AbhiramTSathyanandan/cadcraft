//! Checking a lift-plan file: every problem, each with its pointer.
//!
//! Order: the size and nesting caps on the raw bytes, then JSON, then `format` and `version`
//! (a newer file is refused on its version alone), then the collection counts, then one walk
//! over the file driven by [`SPECS`] (fields, types, ids, references, enums, static ranges),
//! then the rules that depend on the crane type (`checks` below). [`SPECS`] and [`ENUMS`] are
//! public so a test can hold the JSON Schema to them.

use std::collections::{BTreeMap, BTreeSet};

use cadcraft_lift::{CraneType, JibKind, Range, Steps, limits, object_limits};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::pointer::{child, index, order};
use crate::{FORMAT, VERSION};

/// The largest file read, in bytes.
pub const MAX_FILE_BYTES: usize = 2 * 1024 * 1024;
/// The deepest nesting of objects and arrays read.
pub const MAX_DEPTH: usize = 32;
/// Cranes, loads, site objects and stages together, and any one list.
pub const MAX_OBJECTS: usize = 200;
/// The most problems reported for one file.
pub const MAX_PROBLEMS: usize = 200;
/// The longest text, in characters, except notes.
pub const MAX_TEXT: usize = 200;
/// The longest note, in characters.
pub const MAX_NOTE: usize = 2_000;
/// Site coordinates stay within this many metres of the origin.
pub const MAX_SITE_M: f64 = 100_000.0;

/// One thing wrong with a file: a stable `code`, the RFC 6901 `pointer` of the place, and a
/// message that names the field the way the file spells it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Problem {
    pub code: &'static str,
    pub pointer: String,
    pub message: String,
}

impl Problem {
    pub fn new(code: &'static str, pointer: impl Into<String>, message: impl Into<String>) -> Problem {
        Problem { code, pointer: pointer.into(), message: message.into() }
    }
}

/// The collections whose members have ids.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Coll {
    Sources,
    SiteObjects,
    Cranes,
    Loads,
    Rigging,
    Stages,
}

impl Coll {
    const ALL: [(Coll, &'static [&'static str]); 6] = [
        (Coll::Sources, &["sources"]),
        (Coll::SiteObjects, &["site", "objects"]),
        (Coll::Cranes, &["cranes"]),
        (Coll::Loads, &["loads"]),
        (Coll::Rigging, &["rigging"]),
        (Coll::Stages, &["stages"]),
    ];

    fn word(self) -> &'static str {
        match self {
            Coll::Sources => "source",
            Coll::SiteObjects => "site object",
            Coll::Cranes => "crane",
            Coll::Loads => "load",
            Coll::Rigging => "rigging",
            Coll::Stages => "stage",
        }
    }
}

/// A size whose range is in `cadcraft_lift::object_limits`.
#[derive(Clone, Copy, Debug)]
pub enum Size {
    LoadWidth,
    LoadHeight,
    LoadLength,
    RiggingLength,
    RiggingSpread,
    RiggingDrop,
    SiteWidth,
    SiteHeight,
    SiteDepth,
}

impl Size {
    /// The drawable range of this size.
    pub fn range(self) -> Range {
        let l = object_limits();
        match self {
            Size::LoadWidth => l.load_width,
            Size::LoadHeight => l.load_height,
            Size::LoadLength => l.load_length,
            Size::RiggingLength => l.rigging_length,
            Size::RiggingSpread => l.rigging_spread,
            Size::RiggingDrop => l.rigging_drop,
            Size::SiteWidth => l.site_width,
            Size::SiteHeight => l.site_height,
            Size::SiteDepth => l.site_depth,
        }
    }
}

/// What a field holds.
#[derive(Debug)]
pub enum Kind {
    /// Checked before the walk (`format`, `version`).
    Any,
    /// Text up to this many characters.
    Str(usize),
    /// A figure's text: 1 to [`MAX_TEXT`] characters.
    Text,
    Id,
    Ref(Coll),
    /// One of the values of the [`ENUMS`] entry of this name.
    Enum(&'static str),
    /// Exactly this unit word.
    Unit(&'static str),
    /// A number, with a range (min, max, unit) when the range does not depend on the crane type.
    Num(Option<(f64, f64, &'static str)>),
    Size(Size),
    /// A whole number in this range.
    Int(u64, u64),
    Bool,
    /// `[x, y]` in site metres.
    Point,
    Obj(&'static Spec),
    /// An object, or `null` for "none".
    NullOr(&'static Spec),
    /// A list of at least `min` and at most `max` items.
    Arr(&'static Kind, usize, usize),
}

#[derive(Debug)]
pub struct Field {
    pub name: &'static str,
    pub required: bool,
    pub kind: Kind,
}

/// An object of the format, by its name in the schema's `$defs` (`liftPlan` is the root).
#[derive(Debug)]
pub struct Spec {
    pub name: &'static str,
    pub fields: &'static [Field],
}

const fn req(name: &'static str, kind: Kind) -> Field {
    Field { name, required: true, kind }
}

const fn opt(name: &'static str, kind: Kind) -> Field {
    Field { name, required: false, kind }
}

const TEXT: Kind = Kind::Str(MAX_TEXT);
const ANGLE: Kind = Kind::Num(Some((-360.0, 360.0, "deg")));
const NUMBER: Kind = Kind::Num(None);
const LENGTH: Kind = Kind::Num(Some((0.0, 1_000.0, "m")));
const FIGURE_KIND: Kind = Kind::Obj(&FIGURE);
const MANY: usize = MAX_OBJECTS;

/// The values of every enum of the format, by its name in the schema's `$defs`.
pub const ENUMS: &[(&str, &[&str])] = &[
    (
        "craneType",
        &[
            "allTerrain",
            "roughTerrain",
            "truckMounted",
            "crawlerLattice",
            "crawlerTelescopic",
            "wheeledLattice",
            "tower",
            "mobileTower",
            "miniSpider",
            "pickAndCarry",
        ],
    ),
    ("loadShape", &["box", "vesselHorizontal", "vesselVertical", "beam", "module"]),
    ("riggingKind", &["sling2Leg", "sling4Leg", "shackle", "spreaderBeam", "liftingBeam"]),
    ("siteKind", &["building", "pipeRack", "tank", "fence", "road", "groundLine"]),
    ("outriggerPosition", &["none", "retracted", "half", "full"]),
    ("jibKind", &["fixedFly", "luffing", "swingAway"]),
    ("superliftKind", &["tray", "wagon"]),
    ("sourceKind", &["loadChart", "brochure", "survey", "calculation", "other"]),
    ("paper", &["A3", "A1"]),
    ("view", &["elevation", "plan"]),
    ("zoneKind", &["swing", "exclusion"]),
    ("dimensionWhat", &["radius", "boomLength", "boomAngle", "jibAngle", "hookHeight", "tailSwing"]),
];

pub static FIGURE: Spec = Spec {
    name: "figure",
    fields: &[
        req("text", Kind::Text),
        opt("value", NUMBER),
        opt("unit", Kind::Str(16)),
        opt("source", Kind::Ref(Coll::Sources)),
        opt("suppliedBy", TEXT),
    ],
};

pub static UNITS: Spec = Spec { name: "units", fields: &[req("length", Kind::Unit("m")), req("angle", Kind::Unit("deg"))] };

pub static SUPPLIED_BY: Spec = Spec {
    name: "suppliedBy",
    fields: &[
        opt("name", TEXT),
        opt("organisation", TEXT),
        opt("role", TEXT),
        opt("agent", TEXT),
        opt("agentVersion", TEXT),
        opt("preparedAt", TEXT),
    ],
};

pub static SOURCE: Spec = Spec {
    name: "source",
    fields: &[req("id", Kind::Id), req("kind", Kind::Enum("sourceKind")), req("title", TEXT), opt("reference", TEXT), opt("file", TEXT)],
};

pub static SHEET: Spec = Spec { name: "sheet", fields: &[opt("paper", Kind::Enum("paper")), opt("views", Kind::Arr(&Kind::Enum("view"), 1, 2))] };

pub static TITLE_BLOCK: Spec = Spec {
    name: "titleBlock",
    fields: &[
        opt("project", TEXT),
        opt("client", TEXT),
        opt("title", TEXT),
        opt("drawingNo", TEXT),
        opt("revision", TEXT),
        opt("scale", TEXT),
        opt("sheet", TEXT),
        opt("date", TEXT),
        opt("drawnBy", TEXT),
        opt("checkedBy", TEXT),
        opt("approvedBy", TEXT),
    ],
};

pub static SITE_OBJECT: Spec = Spec {
    name: "siteObject",
    fields: &[
        req("id", Kind::Id),
        req("kind", Kind::Enum("siteKind")),
        req("at", Kind::Point),
        opt("rotationDeg", ANGLE),
        req("widthM", Kind::Size(Size::SiteWidth)),
        opt("depthM", Kind::Size(Size::SiteDepth)),
        opt("heightM", Kind::Size(Size::SiteHeight)),
        opt("label", TEXT),
    ],
};

pub static SITE: Spec = Spec { name: "site", fields: &[opt("objects", Kind::Arr(&Kind::Obj(&SITE_OBJECT), 0, MANY))] };

pub static POSITION: Spec = Spec { name: "position", fields: &[req("at", Kind::Point), opt("headingDeg", ANGLE)] };

/// The crane's own dimensions. Every name is in `cadcraft_lift`'s dimension table; the ranges
/// here are only "a drawable length", the crane type's own ranges are checked after the walk.
pub static DIMS: Spec = Spec {
    name: "dims",
    fields: &[
        opt("carrierLengthM", LENGTH),
        opt("carrierWidthM", LENGTH),
        opt("axles", Kind::Int(0, 20)),
        opt("frontBodyM", LENGTH),
        opt("rearBodyM", LENGTH),
        opt("bodyLengthM", LENGTH),
        opt("trackLengthM", LENGTH),
        opt("trackGaugeM", LENGTH),
        opt("trackShoeM", LENGTH),
        opt("boomPivotHeightM", LENGTH),
        opt("boomPivotOffsetM", Kind::Num(Some((-1_000.0, 1_000.0, "m")))),
        opt("slewCentreFromFrontM", LENGTH),
        opt("tailSwingM", LENGTH),
        opt("outriggerSpreadLongM", LENGTH),
        opt("outriggerSpreadTransM", LENGTH),
        opt("legReachM", LENGTH),
        opt("legAngleDeg", ANGLE),
        opt("mastHeightM", LENGTH),
        opt("counterJibM", LENGTH),
        opt("superliftRadiusM", LENGTH),
        opt("superliftMastM", LENGTH),
    ],
};

pub static BOOM: Spec = Spec { name: "boom", fields: &[req("lengthM", NUMBER), opt("sections", Kind::Int(1, 20))] };

pub static JIB: Spec = Spec { name: "jib", fields: &[opt("kind", Kind::Enum("jibKind")), req("lengthM", NUMBER)] };

pub static COUNTERWEIGHT: Spec =
    Spec { name: "counterweight", fields: &[opt("slabs", Kind::Int(0, 100)), opt("carbody", Kind::Bool), opt("weight", FIGURE_KIND)] };

pub static SUPERLIFT: Spec = Spec { name: "superlift", fields: &[req("kind", Kind::Enum("superliftKind"))] };

pub static OUTRIGGERS: Spec =
    Spec { name: "outriggers", fields: &[opt("position", Kind::Enum("outriggerPosition")), opt("padM", NUMBER), opt("mats", Kind::Bool)] };

pub static CONFIGURATION: Spec = Spec {
    name: "configuration",
    fields: &[
        opt("boom", Kind::Obj(&BOOM)),
        opt("jib", Kind::NullOr(&JIB)),
        opt("counterweight", Kind::Obj(&COUNTERWEIGHT)),
        opt("superlift", Kind::NullOr(&SUPERLIFT)),
        opt("outriggers", Kind::Obj(&OUTRIGGERS)),
        opt("description", FIGURE_KIND),
    ],
};

pub static CRANE: Spec = Spec {
    name: "crane",
    fields: &[
        req("id", Kind::Id),
        opt("label", TEXT),
        req("type", Kind::Enum("craneType")),
        opt("model", FIGURE_KIND),
        req("position", Kind::Obj(&POSITION)),
        opt("dims", Kind::Obj(&DIMS)),
        opt("configuration", Kind::Obj(&CONFIGURATION)),
    ],
};

pub static LOAD: Spec = Spec {
    name: "load",
    fields: &[
        req("id", Kind::Id),
        opt("label", TEXT),
        req("shape", Kind::Enum("loadShape")),
        req("lengthM", Kind::Size(Size::LoadLength)),
        req("widthM", Kind::Size(Size::LoadWidth)),
        req("heightM", Kind::Size(Size::LoadHeight)),
        opt("weight", FIGURE_KIND),
    ],
};

pub static RIGGING: Spec = Spec {
    name: "rigging",
    fields: &[
        req("id", Kind::Id),
        req("crane", Kind::Ref(Coll::Cranes)),
        req("load", Kind::Ref(Coll::Loads)),
        req("kind", Kind::Enum("riggingKind")),
        opt("legM", Kind::Size(Size::RiggingLength)),
        opt("spreadM", Kind::Size(Size::RiggingSpread)),
        opt("spreadWidthM", Kind::Size(Size::RiggingSpread)),
        opt("dropM", Kind::Size(Size::RiggingDrop)),
        opt("description", FIGURE_KIND),
        opt("weight", FIGURE_KIND),
    ],
};

pub static POSE: Spec = Spec {
    name: "pose",
    fields: &[
        opt("slewDeg", ANGLE),
        opt("boomAngleDeg", NUMBER),
        opt("radiusM", LENGTH),
        opt("hookHeightM", LENGTH),
        opt("jibOffsetDeg", NUMBER),
        opt("trolleyM", NUMBER),
        opt("articulationDeg", NUMBER),
    ],
};

pub static STAGE_FIGURES: Spec = Spec {
    name: "stageFigures",
    fields: &[
        opt("radius", FIGURE_KIND),
        opt("grossLoad", FIGURE_KIND),
        opt("capacity", FIGURE_KIND),
        opt("utilisation", FIGURE_KIND),
        opt("chartReference", FIGURE_KIND),
    ],
};

pub static STAGE_CRANE: Spec = Spec {
    name: "stageCrane",
    fields: &[
        req("crane", Kind::Ref(Coll::Cranes)),
        req("pose", Kind::Obj(&POSE)),
        opt("load", Kind::Ref(Coll::Loads)),
        opt("loadAt", Kind::Point),
        opt("figures", Kind::Obj(&STAGE_FIGURES)),
    ],
};

pub static STAGE: Spec =
    Spec { name: "stage", fields: &[req("id", Kind::Id), opt("name", TEXT), req("cranes", Kind::Arr(&Kind::Obj(&STAGE_CRANE), 1, MANY))] };

pub static ZONE: Spec = Spec {
    name: "zone",
    fields: &[
        req("crane", Kind::Ref(Coll::Cranes)),
        req("kind", Kind::Enum("zoneKind")),
        opt("marginM", Kind::Num(Some((0.0, 1_000.0, "m")))),
        opt("stage", Kind::Ref(Coll::Stages)),
    ],
};

pub static DIMENSION: Spec = Spec {
    name: "dimension",
    fields: &[req("crane", Kind::Ref(Coll::Cranes)), opt("stage", Kind::Ref(Coll::Stages)), req("what", Kind::Enum("dimensionWhat"))],
};

pub static LIFT_DATA_ROW: Spec = Spec { name: "liftDataRow", fields: &[req("label", TEXT), req("value", FIGURE_KIND)] };

pub static LIFT_DATA: Spec = Spec { name: "liftData", fields: &[req("rows", Kind::Arr(&Kind::Obj(&LIFT_DATA_ROW), 0, MANY))] };

pub static LIFT_PLAN: Spec = Spec {
    name: "liftPlan",
    fields: &[
        opt("$schema", TEXT),
        req("format", Kind::Any),
        req("version", Kind::Any),
        req("id", Kind::Id),
        opt("revision", TEXT),
        req("units", Kind::Obj(&UNITS)),
        opt("suppliedBy", Kind::Obj(&SUPPLIED_BY)),
        opt("sources", Kind::Arr(&Kind::Obj(&SOURCE), 0, MANY)),
        opt("sheet", Kind::Obj(&SHEET)),
        opt("titleBlock", Kind::Obj(&TITLE_BLOCK)),
        opt("site", Kind::Obj(&SITE)),
        req("cranes", Kind::Arr(&Kind::Obj(&CRANE), 1, MANY)),
        opt("loads", Kind::Arr(&Kind::Obj(&LOAD), 0, MANY)),
        opt("rigging", Kind::Arr(&Kind::Obj(&RIGGING), 0, MANY)),
        req("stages", Kind::Arr(&Kind::Obj(&STAGE), 1, MANY)),
        opt("zones", Kind::Arr(&Kind::Obj(&ZONE), 0, MANY)),
        opt("dimensions", Kind::Arr(&Kind::Obj(&DIMENSION), 0, MANY)),
        opt("liftData", Kind::Obj(&LIFT_DATA)),
        opt("notes", Kind::Arr(&Kind::Str(MAX_NOTE), 0, MANY)),
    ],
};

/// Every object of the format.
pub static SPECS: &[&Spec] = &[
    &LIFT_PLAN,
    &FIGURE,
    &UNITS,
    &SUPPLIED_BY,
    &SOURCE,
    &SHEET,
    &TITLE_BLOCK,
    &SITE,
    &SITE_OBJECT,
    &CRANE,
    &POSITION,
    &DIMS,
    &CONFIGURATION,
    &BOOM,
    &JIB,
    &COUNTERWEIGHT,
    &SUPERLIFT,
    &OUTRIGGERS,
    &LOAD,
    &RIGGING,
    &STAGE,
    &STAGE_CRANE,
    &POSE,
    &STAGE_FIGURES,
    &ZONE,
    &DIMENSION,
    &LIFT_DATA,
    &LIFT_DATA_ROW,
];

/// The checked file as JSON, or every problem.
pub(crate) fn check(bytes: &[u8]) -> Result<Value, Vec<Problem>> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(vec![Problem::new(
            "too_large",
            "",
            format!("the file is {} bytes; a lift-plan file may be at most {MAX_FILE_BYTES} bytes", bytes.len()),
        )]);
    }
    if !depth_within(bytes, MAX_DEPTH) {
        return Err(vec![Problem::new("too_deep", "", format!("the file nests objects and lists more than {MAX_DEPTH} levels deep"))]);
    }
    let value: Value = serde_json::from_slice(bytes).map_err(|e| vec![Problem::new("not_json", "", format!("the file is not JSON: {e}"))])?;
    let Some(root) = value.as_object() else {
        return Err(vec![Problem::new("wrong_type", "", format!("a lift-plan file is a JSON object; this one is {}", type_word(&value)))]);
    };
    let early = header(root);
    if !early.is_empty() {
        return Err(early);
    }
    let counts = counts(root);
    if !counts.is_empty() {
        return Err(counts);
    }
    let mut w = Walker { problems: Vec::new(), ids: collect_ids(root) };
    w.problems.append(&mut duplicate_ids(root));
    w.object(&value, "", &LIFT_PLAN, "");
    checks::run(&mut w, root);
    let mut problems = w.problems;
    if problems.is_empty() {
        let mut value = value;
        integers(&mut value, &Kind::Obj(&LIFT_PLAN));
        if let Some(v) = value.get_mut("version") {
            *v = Value::from(VERSION);
        }
        return Ok(value);
    }
    problems.sort_by(|a, b| order(&a.pointer, &b.pointer));
    problems.truncate(MAX_PROBLEMS);
    Err(problems)
}

/// No object or list opens more than `max` levels deep. Brackets inside strings do not count.
fn depth_within(bytes: &[u8], max: usize) -> bool {
    let (mut depth, mut in_string, mut escaped) = (0usize, false, false);
    for &b in bytes {
        if in_string {
            match (escaped, b) {
                (true, _) => escaped = false,
                (false, b'\\') => escaped = true,
                (false, b'"') => in_string = false,
                _ => {}
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth += 1;
                if depth > max {
                    return false;
                }
            }
            b'}' | b']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    true
}

/// `format` and `version`: a file that is not a lift plan, or is a newer one, is refused on
/// that alone (a newer file may use fields this build does not know).
fn header(root: &Map<String, Value>) -> Vec<Problem> {
    let mut out = Vec::new();
    match root.get("format").and_then(Value::as_str) {
        Some(FORMAT) => {}
        Some(other) => out.push(Problem::new("wrong_format", "/format", format!("`format` must be \"{FORMAT}\"; this file says \"{other}\""))),
        None => out.push(Problem::new(
            "wrong_format",
            "/format",
            format!("`format` must be \"{FORMAT}\": this does not look like a Craneye lift-plan file"),
        )),
    }
    match root.get("version") {
        Some(v) => match whole_number(v) {
            Some(n) if n == u64::from(VERSION) => {}
            Some(n) => out.push(Problem::new(
                "unsupported_version",
                "/version",
                format!("this file is version {n}; this Craneye CAD reads version {VERSION}"),
            )),
            None => out.push(Problem::new("wrong_type", "/version", format!("`version` must be the whole number {VERSION}; got {}", type_word(v)))),
        },
        None => out.push(Problem::new("missing_field", "/version", format!("`version` is required (this Craneye CAD reads version {VERSION})"))),
    }
    out
}

fn list_at<'a>(root: &'a Map<String, Value>, path: &[&str]) -> Option<&'a Vec<Value>> {
    let (last, parents) = path.split_last()?;
    let mut m = root;
    for p in parents {
        m = m.get(*p)?.as_object()?;
    }
    m.get(*last)?.as_array()
}

fn path_pointer(path: &[&str]) -> String {
    path.iter().fold(String::new(), |p, k| child(&p, k))
}

/// The counts, before anything is read item by item: a file over a cap is refused on its
/// counts alone.
fn counts(root: &Map<String, Value>) -> Vec<Problem> {
    let mut out = Vec::new();
    let mut total = 0usize;
    for (coll, path) in Coll::ALL {
        let n = list_at(root, path).map_or(0, Vec::len);
        if n > MAX_OBJECTS {
            out.push(Problem::new(
                "too_many",
                path_pointer(path),
                format!("{n} {} entries; a lift-plan file may have at most {MAX_OBJECTS}", coll.word()),
            ));
        }
        if matches!(coll, Coll::Cranes | Coll::Loads | Coll::SiteObjects | Coll::Stages) {
            total = total.saturating_add(n);
        }
    }
    for key in ["zones", "dimensions", "notes"] {
        let n = root.get(key).and_then(Value::as_array).map_or(0, Vec::len);
        if n > MAX_OBJECTS {
            out.push(Problem::new("too_many", child("", key), format!("{n} entries in `{key}`; at most {MAX_OBJECTS}")));
        }
    }
    if total > MAX_OBJECTS {
        out.push(Problem::new(
            "too_many",
            "",
            format!("{total} cranes, loads, site objects and stages together; a lift-plan file may have at most {MAX_OBJECTS}"),
        ));
    }
    out
}

fn members<'a>(root: &'a Map<String, Value>, path: &[&str]) -> impl Iterator<Item = (usize, &'a str)> {
    list_at(root, path).into_iter().flatten().enumerate().filter_map(|(i, v)| v.get("id").and_then(Value::as_str).map(|id| (i, id)))
}

fn collect_ids(root: &Map<String, Value>) -> BTreeMap<Coll, BTreeSet<String>> {
    Coll::ALL.iter().map(|(coll, path)| (*coll, members(root, path).map(|(_, id)| id.to_string()).collect())).collect()
}

fn duplicate_ids(root: &Map<String, Value>) -> Vec<Problem> {
    let mut out = Vec::new();
    for (coll, path) in Coll::ALL {
        let mut seen = BTreeSet::new();
        for (i, id) in members(root, path) {
            if !seen.insert(id) {
                let at = child(&index(&path_pointer(path), i), "id");
                out.push(Problem::new(
                    "duplicate_id",
                    at,
                    format!("`id` \"{id}\" is used by an earlier {}; ids are unique within a list", coll.word()),
                ));
            }
        }
    }
    out
}

/// The JSON type of `v`, in words.
pub(crate) fn type_word(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

/// `v` as a whole number 0 or more: an integer, or a number with no fraction (`4.0`, as JSON
/// Schema's "integer" allows). `None` for anything else.
pub(crate) fn whole_number(v: &Value) -> Option<u64> {
    v.as_u64().or_else(|| v.as_f64().filter(|x| x.is_finite() && *x >= 0.0 && x.fract() == 0.0 && *x <= u64::MAX as f64).map(|x| x as u64))
}

/// Whole numbers written with a zero fraction (`4.0`) rewritten as integers, so the typed model
/// reads them. Only the fields the validator checked as whole numbers are touched.
fn integers(v: &mut Value, kind: &Kind) {
    match (kind, v) {
        (Kind::Int(..), v) => {
            if let Some(n) = whole_number(v) {
                *v = Value::from(n);
            }
        }
        (Kind::Obj(spec) | Kind::NullOr(spec), Value::Object(m)) => {
            for f in spec.fields {
                if let Some(x) = m.get_mut(f.name) {
                    integers(x, &f.kind);
                }
            }
        }
        (Kind::Arr(item, ..), Value::Array(a)) => a.iter_mut().for_each(|x| integers(x, item)),
        _ => {}
    }
}

fn valid_id(s: &str) -> bool {
    let mut chars = s.chars();
    let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphanumeric());
    first_ok && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

pub(crate) struct Walker {
    pub(crate) problems: Vec<Problem>,
    pub(crate) ids: BTreeMap<Coll, BTreeSet<String>>,
}

impl Walker {
    pub(crate) fn push(&mut self, code: &'static str, pointer: &str, message: String) {
        self.problems.push(Problem::new(code, pointer, message));
    }

    fn wrong_type(&mut self, at: &str, name: &str, want: &str, got: &Value) {
        self.push("wrong_type", at, format!("`{name}` must be {want}; got {}", type_word(got)));
    }

    /// `v` must be an object of `spec`: no unknown fields (`x-` keys aside), every required one.
    fn object(&mut self, v: &Value, at: &str, spec: &Spec, name: &str) {
        let Some(map) = v.as_object() else {
            return self.wrong_type(at, if name.is_empty() { spec.name } else { name }, "an object", v);
        };
        for (key, value) in map {
            if key.starts_with("x-") {
                continue;
            }
            match spec.fields.iter().find(|f| f.name == key) {
                Some(f) => self.value(value, &child(at, key), f.name, &f.kind),
                None => {
                    let known: Vec<&str> = spec.fields.iter().map(|f| f.name).collect();
                    self.push("unknown_field", &child(at, key), format!("unknown field `{key}` in {}; it takes {}", spec.name, known.join(", ")));
                }
            }
        }
        for f in spec.fields.iter().filter(|f| f.required && !map.contains_key(f.name)) {
            self.push("missing_field", at, format!("`{}` is required in {}", f.name, spec.name));
        }
    }

    fn value(&mut self, v: &Value, at: &str, name: &str, kind: &Kind) {
        match kind {
            Kind::Any => {}
            Kind::Str(max) => self.text(v, at, name, 0, *max),
            Kind::Text => self.text(v, at, name, 1, MAX_TEXT),
            Kind::Id => self.id(v, at, name),
            Kind::Ref(coll) => self.reference(v, at, name, *coll),
            Kind::Enum(e) => self.enumeration(v, at, name, e),
            Kind::Unit(u) => self.unit(v, at, name, u),
            Kind::Num(range) => self.number(v, at, name, *range),
            Kind::Size(s) => {
                let r = s.range();
                self.number(v, at, name, Some((r.min, r.max, "m")));
            }
            Kind::Int(min, max) => self.whole(v, at, name, *min, *max),
            Kind::Bool => {
                if !v.is_boolean() {
                    self.wrong_type(at, name, "true or false", v);
                }
            }
            Kind::Point => self.point(v, at, name),
            Kind::Obj(spec) => self.object(v, at, spec, name),
            Kind::NullOr(spec) => {
                if !v.is_null() {
                    self.object(v, at, spec, name);
                }
            }
            Kind::Arr(item, min, max) => self.list(v, at, name, item, *min, *max),
        }
    }

    fn text(&mut self, v: &Value, at: &str, name: &str, min: usize, max: usize) {
        let Some(s) = v.as_str() else { return self.wrong_type(at, name, "text", v) };
        let n = s.chars().count();
        if n < min {
            self.push("empty_text", at, format!("`{name}` must not be empty"));
        } else if n > max {
            self.push("too_long", at, format!("`{name}` is {n} characters; at most {max}"));
        }
    }

    fn id(&mut self, v: &Value, at: &str, name: &str) {
        let Some(s) = v.as_str() else { return self.wrong_type(at, name, "an id (text)", v) };
        if !valid_id(s) {
            self.push(
                "bad_id",
                at,
                format!("`{name}` \"{s}\" is not an id: 1 to 64 letters, digits, '.', '_' or '-', starting with a letter or digit"),
            );
        }
    }

    fn reference(&mut self, v: &Value, at: &str, name: &str, coll: Coll) {
        let Some(s) = v.as_str() else { return self.wrong_type(at, name, "an id (text)", v) };
        if !self.ids.get(&coll).is_some_and(|ids| ids.contains(s)) {
            self.push("unknown_reference", at, format!("`{name}` names {} \"{s}\", which this file does not define", coll.word()));
        }
    }

    fn enumeration(&mut self, v: &Value, at: &str, name: &str, e: &str) {
        let values = ENUMS.iter().find(|(n, _)| *n == e).map(|(_, v)| *v).unwrap_or_default();
        let Some(s) = v.as_str() else { return self.wrong_type(at, name, "text", v) };
        if !values.contains(&s) {
            self.push("unknown_value", at, format!("`{name}` must be one of {}; got \"{s}\"", values.join(", ")));
        }
    }

    fn unit(&mut self, v: &Value, at: &str, name: &str, unit: &str) {
        if v.as_str() != Some(unit) {
            self.push(
                "wrong_units",
                at,
                format!(
                    "`{name}` must be \"{unit}\": a lift-plan file gives lengths in metres and angles in degrees, and Craneye CAD converts nothing"
                ),
            );
        }
    }

    fn number(&mut self, v: &Value, at: &str, name: &str, range: Option<(f64, f64, &str)>) {
        let Some(x) = v.as_f64().filter(|x| x.is_finite()) else { return self.wrong_type(at, name, "a number", v) };
        if let Some((min, max, unit)) = range
            && !(min..=max).contains(&x)
        {
            self.push("out_of_drawable_range", at, format!("`{name}` {x} {unit} is outside the drawable range: {min} to {max} {unit}"));
        }
    }

    fn whole(&mut self, v: &Value, at: &str, name: &str, min: u64, max: u64) {
        if !v.is_number() {
            return self.wrong_type(at, name, "a whole number", v);
        }
        match whole_number(v) {
            Some(n) if (min..=max).contains(&n) => {}
            Some(n) => self.push("out_of_drawable_range", at, format!("`{name}` {n} is outside the drawable range: {min} to {max}")),
            None => self.push("not_a_whole_number", at, format!("`{name}` must be a whole number, 0 or more")),
        }
    }

    fn point(&mut self, v: &Value, at: &str, name: &str) {
        let xy: Vec<f64> = v.as_array().map(|a| a.iter().filter_map(Value::as_f64).collect()).unwrap_or_default();
        if xy.len() != 2 || v.as_array().map(Vec::len) != Some(2) {
            return self.wrong_type(at, name, "a point [x, y] in site metres", v);
        }
        if xy.iter().any(|c| c.abs() > MAX_SITE_M) {
            self.push("out_of_drawable_range", at, format!("`{name}` is more than {MAX_SITE_M} m from the site origin"));
        }
    }

    fn list(&mut self, v: &Value, at: &str, name: &str, item: &Kind, min: usize, max: usize) {
        let Some(a) = v.as_array() else { return self.wrong_type(at, name, "a list", v) };
        if a.len() > max {
            return self.push("too_many", at, format!("`{name}` has {} entries; at most {max}", a.len()));
        }
        if a.len() < min {
            self.push("too_few", at, format!("`{name}` needs at least {min} {}", if min == 1 { "entry" } else { "entries" }));
        }
        for (i, x) in a.iter().enumerate() {
            self.value(x, &index(at, i), &format!("{name}[{i}]"), item);
        }
    }
}

/// The rules that depend on the crane type and on how the parts of the file refer to each other.
mod checks {
    use super::{BTreeMap, BTreeSet, CraneType, JibKind, Map, Range, Steps, Value, Walker, child, index, limits};
    use cadcraft_lift::{DimField, dim_limits, dim_range};

    /// What the later checks need to know about one crane.
    struct CraneInfo {
        t: CraneType,
        /// The jib it is configured with: `None` without one.
        jib: Option<JibKind>,
    }

    pub(super) fn run(w: &mut Walker, root: &Map<String, Value>) {
        let cranes = cranes(w, root);
        let stages = stages(w, root, &cranes);
        let first = root.get("stages").and_then(Value::as_array).and_then(|a| a.first()).and_then(|s| s.get("id")).and_then(Value::as_str);
        for key in ["zones", "dimensions"] {
            for (i, item) in root.get(key).and_then(Value::as_array).into_iter().flatten().enumerate() {
                in_stage(w, &index(&child("", key), i), item, &stages, first);
                needs_option(w, &index(&child("", key), i), item, &cranes);
            }
        }
        let views = root.get("sheet").and_then(|s| s.get("views")).and_then(Value::as_array);
        let mut seen = BTreeSet::new();
        for (i, v) in views.into_iter().flatten().enumerate() {
            if let Some(s) = v.as_str()
                && !seen.insert(s)
            {
                w.push("duplicate_value", &index("/sheet/views", i), format!("`views` names \"{s}\" twice"));
            }
        }
    }

    pub(super) fn type_name(t: CraneType) -> String {
        serde_json::to_value(t).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
    }

    fn crane_type(v: &Value) -> Option<CraneType> {
        v.get("type").and_then(|t| serde_json::from_value(t.clone()).ok())
    }

    fn cranes(w: &mut Walker, root: &Map<String, Value>) -> BTreeMap<String, CraneInfo> {
        let mut out = BTreeMap::new();
        for (i, c) in root.get("cranes").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let (Some(id), Some(t)) = (c.get("id").and_then(Value::as_str), crane_type(c)) else { continue };
            let at = index("/cranes", i);
            let cfg = c.get("configuration").and_then(Value::as_object);
            let jib = cfg.and_then(|m| m.get("jib")).and_then(Value::as_object).map(|j| {
                j.get("kind")
                    .and_then(|k| serde_json::from_value(k.clone()).ok())
                    .or_else(|| limits(t).jib_kinds.first().copied())
                    .unwrap_or_default()
            });
            if let Some(cfg) = cfg {
                configuration(w, &child(&at, "configuration"), cfg, t);
            }
            if let Some(d) = c.get("dims").and_then(Value::as_object) {
                let superlift = cfg.and_then(|m| m.get("superlift")).is_some_and(Value::is_object);
                dims(w, &child(&at, "dims"), d, t, superlift);
            }
            out.entry(id.to_string()).or_insert(CraneInfo { t, jib });
        }
        out
    }

    /// `v` within the type's range `r`; a field the type does not take (a fixed range) may only
    /// hold that fixed value.
    fn range(w: &mut Walker, at: &str, field: &str, v: f64, r: Range, t: CraneType, unit: &str) {
        let name = type_name(t);
        if r.min == r.max {
            if v != r.min {
                w.push("not_used_by_type", at, format!("`{field}` is not used by a {name} crane"));
            }
        } else if !(r.min..=r.max).contains(&v) {
            w.push(
                "out_of_drawable_range",
                at,
                format!("`{field}` {v} {unit} is outside the drawable range for a {name} crane: {} to {} {unit}", r.min, r.max),
            );
        }
    }

    fn steps(w: &mut Walker, at: &str, field: &str, v: u64, s: Steps, t: CraneType) {
        let name = type_name(t);
        if !(u64::from(s.min)..=u64::from(s.max)).contains(&v) {
            let msg = if s.min == s.max {
                format!("`{field}` must be {} on a {name} crane", s.min)
            } else {
                format!("`{field}` {v} is outside the drawable range for a {name} crane: {} to {}", s.min, s.max)
            };
            w.push("out_of_drawable_range", at, msg);
        }
    }

    fn num(m: &Map<String, Value>, key: &str) -> Option<f64> {
        m.get(key).and_then(Value::as_f64)
    }

    fn configuration(w: &mut Walker, at: &str, cfg: &Map<String, Value>, t: CraneType) {
        let l = limits(t);
        let name = type_name(t);
        if let Some(b) = cfg.get("boom").and_then(Value::as_object) {
            let at = child(at, "boom");
            if let Some(v) = num(b, "lengthM") {
                range(w, &child(&at, "lengthM"), "lengthM", v, l.boom_length, t, "m");
            }
            if let Some(v) = b.get("sections").and_then(Value::as_u64) {
                steps(w, &child(&at, "sections"), "sections", v, l.boom_sections, t);
            }
        }
        if let Some(j) = cfg.get("jib").and_then(Value::as_object) {
            jib(w, &child(at, "jib"), j, t);
        }
        if let Some(c) = cfg.get("counterweight").and_then(Value::as_object) {
            let at = child(at, "counterweight");
            if let Some(v) = c.get("slabs").and_then(Value::as_u64) {
                steps(w, &child(&at, "slabs"), "slabs", v, l.slabs, t);
            }
            if c.get("carbody") == Some(&Value::Bool(true)) && !l.carbody {
                w.push("not_used_by_type", &child(&at, "carbody"), format!("a {name} crane has no carbody counterweight"));
            }
        }
        if cfg.get("superlift").is_some_and(Value::is_object) && !l.superlift {
            w.push("not_used_by_type", &child(at, "superlift"), format!("a {name} crane takes no superlift"));
        }
        if let Some(o) = cfg.get("outriggers").and_then(Value::as_object) {
            outriggers(w, &child(at, "outriggers"), o, t);
        }
    }

    /// The engineer's dimensions: each one the type uses, within its drawable range; a front body
    /// with its rear body (together they are the carrier length); superlift sizes with a superlift.
    fn dims(w: &mut Walker, at: &str, d: &Map<String, Value>, t: CraneType, superlift: bool) {
        let name = type_name(t);
        for (key, v) in d {
            let Some(f) = DimField::from_name(key) else { continue };
            let here = child(at, key);
            let Some(r) = dim_range(t, f) else {
                let uses: Vec<&str> = dim_limits(t).iter().map(|(g, _)| g.name()).collect();
                w.push("not_used_by_type", &here, format!("`{key}` is not used by a {name} crane; it uses {}", uses.join(", ")));
                continue;
            };
            if let Some(x) = v.as_f64() {
                range(w, &here, key, x, r, t, f.unit());
            }
            if matches!(f, DimField::SuperliftRadius | DimField::SuperliftMast) && !superlift {
                w.push("needs_option", &here, format!("`{key}` needs a superlift in the crane's configuration"));
            }
        }
        let pair = dim_range(t, DimField::FrontBody).is_some();
        if pair && d.contains_key("frontBodyM") != d.contains_key("rearBodyM") {
            w.push("missing_field", at, "`frontBodyM` and `rearBodyM` are given together: together they are the carrier's length".to_string());
        }
    }

    fn jib(w: &mut Walker, at: &str, j: &Map<String, Value>, t: CraneType) {
        let l = limits(t);
        let name = type_name(t);
        if l.jib_kinds.is_empty() {
            return w.push("not_used_by_type", at, format!("a {name} crane takes no jib"));
        }
        let kind: Option<JibKind> = j.get("kind").and_then(|k| serde_json::from_value(k.clone()).ok());
        if let Some(k) = kind
            && !l.jib_kinds.contains(&k)
        {
            let takes: Vec<String> =
                l.jib_kinds.iter().filter_map(|k| serde_json::to_value(k).ok()).filter_map(|v| v.as_str().map(str::to_string)).collect();
            w.push("not_used_by_type", &child(at, "kind"), format!("a {name} crane takes these jibs: {}", takes.join(", ")));
        }
        if let Some(v) = num(j, "lengthM") {
            range(w, &child(at, "lengthM"), "lengthM", v, l.jib_length, t, "m");
        }
    }

    fn outriggers(w: &mut Walker, at: &str, o: &Map<String, Value>, t: CraneType) {
        let l = limits(t);
        let name = type_name(t);
        let position: Option<cadcraft_lift::OutriggerPosition> = o.get("position").and_then(|p| serde_json::from_value(p.clone()).ok());
        if let Some(p) = position
            && !l.outriggers.contains(&p)
        {
            let takes: Vec<String> =
                l.outriggers.iter().filter_map(|k| serde_json::to_value(k).ok()).filter_map(|v| v.as_str().map(str::to_string)).collect();
            w.push("not_used_by_type", &child(at, "position"), format!("a {name} crane's outrigger positions are: {}", takes.join(", ")));
        }
        if let Some(v) = num(o, "padM") {
            range(w, &child(at, "padM"), "padM", v, l.pad, t, "m");
        }
    }

    /// Every stage's crane ids, checking each pose on the way.
    fn stages(w: &mut Walker, root: &Map<String, Value>, cranes: &BTreeMap<String, CraneInfo>) -> BTreeMap<String, BTreeSet<String>> {
        let mut out = BTreeMap::new();
        for (i, s) in root.get("stages").and_then(Value::as_array).into_iter().flatten().enumerate() {
            let mut ids = BTreeSet::new();
            for (j, sc) in s.get("cranes").and_then(Value::as_array).into_iter().flatten().enumerate() {
                let at = index(&child(&index("/stages", i), "cranes"), j);
                let Some(crane) = sc.get("crane").and_then(Value::as_str) else { continue };
                if !ids.insert(crane.to_string()) {
                    w.push("crane_twice_in_stage", &child(&at, "crane"), format!("crane \"{crane}\" has two poses in this stage"));
                }
                if let (Some(info), Some(pose)) = (cranes.get(crane), sc.get("pose").and_then(Value::as_object)) {
                    self::pose(w, &child(&at, "pose"), pose, info);
                }
            }
            if let Some(id) = s.get("id").and_then(Value::as_str) {
                out.entry(id.to_string()).or_insert(ids);
            }
        }
        out
    }

    fn pose(w: &mut Walker, at: &str, p: &Map<String, Value>, info: &CraneInfo) {
        let t = info.t;
        let l = limits(t);
        let name = type_name(t);
        if l.slews && !p.contains_key("slewDeg") {
            w.push("missing_field", at, format!("`slewDeg` is required for a {name} crane"));
        }
        if !l.slews && num(p, "slewDeg").is_some_and(|v| v != 0.0) {
            w.push("slew_on_non_slewing_type", &child(at, "slewDeg"), format!("a {name} crane does not slew: leave `slewDeg` out or give 0"));
        }
        let on_trolley = l.trolley.min != l.trolley.max;
        let (need, given) = if on_trolley {
            ("`trolleyM` or `radiusM`", ["trolleyM", "radiusM"])
        } else {
            ("`boomAngleDeg` or `radiusM`", ["boomAngleDeg", "radiusM"])
        };
        if !given.iter().any(|k| p.contains_key(*k)) {
            w.push("pose_needs_angle_or_radius", at, format!("a {name} crane's pose needs {need}"));
        }
        if let Some(v) = num(p, "boomAngleDeg") {
            range(w, &child(at, "boomAngleDeg"), "boomAngleDeg", v, l.boom_angle, t, "deg");
        }
        if let Some(v) = num(p, "trolleyM") {
            range(w, &child(at, "trolleyM"), "trolleyM", v, l.trolley, t, "m");
        }
        if let Some(v) = num(p, "articulationDeg") {
            range(w, &child(at, "articulationDeg"), "articulationDeg", v, l.articulation, t, "deg");
        }
        if let Some(v) = num(p, "jibOffsetDeg") {
            match info.jib {
                None => w.push("not_used_by_type", &child(at, "jibOffsetDeg"), "the crane's configuration has no jib".to_string()),
                Some(k) => {
                    let r = if k == JibKind::Luffing { l.jib_offset_luffing } else { l.jib_offset };
                    range(w, &child(at, "jibOffsetDeg"), "jibOffsetDeg", v, r, t, "deg");
                }
            }
        }
    }

    /// A zone or dimension names a crane that has a pose in its stage (or in the first stage,
    /// when it names none).
    fn in_stage(w: &mut Walker, at: &str, item: &Value, stages: &BTreeMap<String, BTreeSet<String>>, first: Option<&str>) {
        let Some(crane) = item.get("crane").and_then(Value::as_str) else { return };
        let named = item.get("stage").and_then(Value::as_str);
        let Some(stage) = named.or(first) else { return };
        let Some(ids) = stages.get(stage) else { return };
        if !w.ids.get(&super::Coll::Cranes).is_some_and(|c| c.contains(crane)) || ids.contains(crane) {
            return;
        }
        let which =
            if named.is_some() { format!("stage \"{stage}\"") } else { format!("the first stage, \"{stage}\" (used when no `stage` is named)") };
        w.push("crane_not_in_stage", &child(at, "crane"), format!("crane \"{crane}\" has no pose in {which}"));
    }

    /// A swing zone needs a crane that slews; a jib angle needs a jib.
    fn needs_option(w: &mut Walker, at: &str, item: &Value, cranes: &BTreeMap<String, CraneInfo>) {
        let Some(info) = item.get("crane").and_then(Value::as_str).and_then(|c| cranes.get(c)) else { return };
        let name = type_name(info.t);
        if item.get("kind").and_then(Value::as_str) == Some("swing") && !limits(info.t).slews {
            w.push("not_used_by_type", &child(at, "kind"), format!("a {name} crane does not slew, so it has no swing zone"));
        }
        if item.get("what").and_then(Value::as_str) == Some("jibAngle") && info.jib.is_none() {
            w.push("not_used_by_type", &child(at, "what"), "the crane's configuration has no jib to dimension".to_string());
        }
    }
}
