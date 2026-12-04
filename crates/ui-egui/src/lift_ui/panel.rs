//! The Lift section at the top of the Properties palette: when exactly one lift object is
//! selected, its type, what it hangs from, its view, and fields to type its exact pose, size and
//! radius. Every field commits through a command (`lift.set`, `lift.radius`, `lift.detach`), so
//! the automation interface reaches everything this section does.
//!
//! Values are always metres and degrees, whatever the drawing's units (lift parameters are), and
//! the labels carry the unit. A typed value outside the type's range is clamped by the engine; the
//! section says so on the command line and the field shows the clamped value.

use cadcraft_engine::doc::Handle;
use cadcraft_engine::doc::lift::{
    CraneParams, CraneType, DimField, JibKind, LiftKind, LiftParams, OutriggerPosition, RiggingKind, SiteKind, View, clamped_dims, dim_range,
    effective_dims, limits,
};
use egui::{Sense, pos2, vec2};
use serde_json::{Value, json};

use crate::CadApp;
use crate::palettes::{edit_field, prop_row};
use crate::theme::Tokens;

#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Metres,
    Degrees,
    Count,
}

/// One numeric field: its label (with the unit), what it holds, where it goes.
struct Field {
    label: &'static str,
    unit: Unit,
    value: f64,
    decimals: usize,
    /// The `params` path it sets through `lift.set`; empty for the radius (`lift.radius`).
    path: &'static [&'static str],
}

impl Field {
    const fn new(label: &'static str, unit: Unit, value: f64, path: &'static [&'static str]) -> Field {
        Field { label, unit, value, decimals: 1, path }
    }
    /// The label without its unit: "Boom angle" of "Boom angle (°)".
    fn name(&self) -> &'static str {
        self.label.split(" (").next().unwrap_or(self.label)
    }
    fn shown(&self, v: f64) -> String {
        match self.unit {
            Unit::Count => format!("{v:.0}"),
            _ => format!("{v:.*}", self.decimals),
        }
    }
    fn with_unit(&self, v: f64) -> String {
        match self.unit {
            Unit::Degrees => format!("{}°", self.shown(v)),
            Unit::Metres => format!("{} m", self.shown(v)),
            Unit::Count => self.shown(v),
        }
    }
}

/// `text` as a number for `unit`: trimmed, an optional unit suffix removed, finite.
fn parse(text: &str, unit: Unit) -> Option<f64> {
    let t = text.trim();
    let t = match unit {
        Unit::Degrees => t.strip_suffix('°').or_else(|| t.strip_suffix("deg")).or_else(|| t.strip_suffix("DEG")).unwrap_or(t),
        Unit::Metres => t.strip_suffix('m').or_else(|| t.strip_suffix('M')).unwrap_or(t),
        Unit::Count => t,
    };
    let v = t.trim().parse::<f64>().ok().filter(|v| v.is_finite())?;
    if unit == Unit::Count && (v < 0.0 || v.fract() != 0.0) {
        return None;
    }
    Some(v)
}

fn refusal(f: &Field) -> String {
    match f.unit {
        Unit::Metres => crate::tf!("{field}: enter a number of metres.", field = crate::i18n::t(f.name())),
        Unit::Degrees => crate::tf!("{field}: enter a number of degrees.", field = crate::i18n::t(f.name())),
        Unit::Count => crate::tf!("{field}: enter a whole number.", field = crate::i18n::t(f.name())),
    }
}

/// `{a: {b: v}}` for path `[a, b]`.
fn nested(path: &[&str], v: Value) -> Value {
    path.iter().rev().fold(v, |acc, k| json!({ *k: acc }))
}

/// The number at `path` in the saved form of `p`'s kind.
fn at_path(p: &LiftParams, path: &[&str]) -> Option<f64> {
    let mut v = serde_json::to_value(&p.kind).ok()?;
    for k in path {
        v = v.get(*k)?.clone();
    }
    v.as_f64()
}

/// The crane's rows: pose, size and counterweight, each only where the type's range is open.
fn crane_fields(c: &CraneParams, view: View, radius: f64) -> (Vec<Field>, Vec<Field>, Vec<Field>) {
    let l = limits(c.crane_type);
    let open = |r: cadcraft_engine::doc::lift::Range| r.min < r.max;
    // A tower or mobile tower's boom is its jib.
    let mast = open(l.mast_height);
    let mut pose = Vec::new();
    if open(l.boom_angle) {
        let label = if mast { "Jib angle (°)" } else { "Boom angle (°)" };
        pose.push(Field::new(label, Unit::Degrees, c.boom.angle_deg, &["boom", "angleDeg"]));
    }
    let label = if mast { "Jib length (m)" } else { "Boom length (m)" };
    pose.push(Field::new(label, Unit::Metres, c.boom.length_m, &["boom", "lengthM"]));
    if open(l.trolley) {
        pose.push(Field::new("Trolley (m)", Unit::Metres, c.boom.trolley_m, &["boom", "trolleyM"]));
    }
    if let Some(j) = c.jib {
        pose.push(Field::new("Jib length (m)", Unit::Metres, j.length_m, &["jib", "lengthM"]));
        pose.push(Field::new("Jib offset (°)", Unit::Degrees, j.offset_deg, &["jib", "offsetDeg"]));
    }
    if l.slews {
        pose.push(Field::new("Slew (°)", Unit::Degrees, c.slew_deg, &["slewDeg"]));
    }
    if open(l.articulation) {
        pose.push(Field::new("Articulation (°)", Unit::Degrees, c.chassis.articulation_deg, &["chassis", "articulationDeg"]));
    }
    if view == View::Elevation {
        pose.push(Field::new("Hook drop (m)", Unit::Metres, c.hook_drop_m, &["hookDropM"]));
    }
    pose.push(Field { decimals: 2, ..Field::new("Radius (m)", Unit::Metres, radius, &[]) });
    let crawler = open(l.track_gauge);
    let mut size = Vec::new();
    if open(l.chassis_length) {
        let label = match c.crane_type {
            // A spider's length is its body's; its tracks are shorter (Dimensions).
            CraneType::MiniSpider => "Body length (m)",
            _ if crawler => "Track length (m)",
            _ => "Carrier length (m)",
        };
        size.push(Field::new(label, Unit::Metres, c.chassis.length_m, &["chassis", "lengthM"]));
    }
    if open(l.chassis_width) {
        // A tower's width is its cross frame's.
        let label = if mast && !open(l.chassis_length) { "Base width (m)" } else { "Width (m)" };
        size.push(Field::new(label, Unit::Metres, c.chassis.width_m, &["chassis", "widthM"]));
    }
    if mast {
        size.push(Field::new("Mast height (m)", Unit::Metres, c.chassis.mast_height_m, &["chassis", "mastHeightM"]));
    }
    if open(l.counter_jib) {
        size.push(Field::new("Counter-jib (m)", Unit::Metres, c.counterweight.counter_jib_m, &["counterweight", "counterJibM"]));
    }
    if open(l.pad) {
        size.push(Field::new("Pad (m)", Unit::Metres, c.outriggers.pad_m, &["outriggers", "padM"]));
    }
    if l.axles.min < l.axles.max {
        size.push(Field::new("Axles", Unit::Count, f64::from(c.chassis.axles), &["chassis", "axles"]));
    }
    if crawler {
        size.push(Field::new("Track gauge (m)", Unit::Metres, c.chassis.track_gauge_m, &["chassis", "trackGaugeM"]));
    }
    if open(l.track_shoe) {
        size.push(Field::new("Track shoe (m)", Unit::Metres, c.chassis.track_shoe_m, &["chassis", "trackShoeM"]));
    }
    let mut weight = Vec::new();
    if l.slabs.min < l.slabs.max {
        weight.push(Field::new("Slabs", Unit::Count, f64::from(c.counterweight.slabs), &["counterweight", "slabs"]));
    }
    if let Some(s) = c.superlift {
        weight.push(Field::new("Superlift mast (m)", Unit::Metres, s.mast_m, &["superlift", "mastM"]));
        if open(l.superlift_radius) {
            weight.push(Field::new("Superlift radius (m)", Unit::Metres, s.radius_m, &["superlift", "radiusM"]));
        }
    }
    (pose, size, weight)
}

fn jib_name(k: JibKind) -> &'static str {
    match k {
        JibKind::FixedFly => "Fixed fly",
        JibKind::Luffing => "Luffing",
        JibKind::SwingAway => "Swing-away",
    }
}

/// A check box row: the label on the left as every row has, the box named by it and showing its
/// state. True when it was clicked.
fn check_row(ui: &mut egui::Ui, label: &'static str, on: bool) -> bool {
    let mut clicked = false;
    prop_row(ui, label, |ui| {
        let mut v = on;
        let resp = ui.checkbox(&mut v, "");
        let name = crate::i18n::t(label).to_string();
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name.clone()));
        clicked = resp.clicked();
    });
    clicked
}

fn object_fields(p: &LiftParams) -> Vec<Field> {
    match &p.kind {
        LiftKind::Load(l) => vec![
            Field::new("Width (m)", Unit::Metres, l.width_m, &["widthM"]),
            Field::new("Height (m)", Unit::Metres, l.height_m, &["heightM"]),
            Field::new("Length (m)", Unit::Metres, l.length_m, &["lengthM"]),
        ],
        LiftKind::Rigging(r) => {
            // What `length` measures depends on the kind; the spread across only where a plan
            // draws it (a four-leg sling), the drop only where it is drawn (a beam in elevation).
            let length = match r.kind {
                RiggingKind::Sling2Leg | RiggingKind::Sling4Leg => "Leg (m)",
                RiggingKind::SpreaderBeam => "Top slings (m)",
                RiggingKind::LiftingBeam => "Link (m)",
                RiggingKind::Shackle => "Size (m)",
            };
            let mut rows = vec![Field::new(length, Unit::Metres, r.length_m, &["lengthM"])];
            if r.kind != RiggingKind::Shackle {
                rows.push(Field::new("Spread (m)", Unit::Metres, r.spread_m, &["spreadM"]));
            }
            if r.kind == RiggingKind::Sling4Leg && p.view == View::Plan {
                rows.push(Field::new("Spread width (m)", Unit::Metres, r.spread_width(), &["spreadWidthM"]));
            }
            if matches!(r.kind, RiggingKind::SpreaderBeam | RiggingKind::LiftingBeam) && p.view == View::Elevation {
                rows.push(Field::new("Drop (m)", Unit::Metres, r.drop(), &["dropM"]));
            }
            rows
        }
        LiftKind::Site(s) => {
            // What `width` measures depends on the kind; a plan extent across only where the plan
            // draws one (a building, a pipe rack, a road).
            let along = match s.kind {
                SiteKind::Tank => "Diameter (m)",
                SiteKind::Fence | SiteKind::Road | SiteKind::GroundLine => "Length (m)",
                SiteKind::Building | SiteKind::PipeRack => "Width (m)",
            };
            let mut rows =
                vec![Field::new(along, Unit::Metres, s.width_m, &["widthM"]), Field::new("Height (m)", Unit::Metres, s.height_m, &["heightM"])];
            if p.view == View::Plan && matches!(s.kind, SiteKind::Building | SiteKind::PipeRack | SiteKind::Road) {
                rows.push(Field::new("Depth (m)", Unit::Metres, s.depth(), &["depthM"]));
            }
            rows
        }
        LiftKind::Crane(_) => Vec::new(),
    }
}

/// The type as the tool that places it names it.
fn type_name(p: &LiftParams) -> String {
    let camel = |v: Value| v.as_str().map(str::to_string).unwrap_or_default();
    let words = |s: String| {
        let mut out = String::new();
        for (i, ch) in s.chars().enumerate() {
            if ch.is_ascii_uppercase() && i > 0 {
                out.push(' ');
            }
            out.push(ch.to_ascii_lowercase());
        }
        out
    };
    let snake = |s: String| words(s).replace(' ', "_");
    let label = |id: String| cadcraft_engine::find_command(&id).map(|c| crate::i18n::t(c.label).to_string());
    match &p.kind {
        LiftKind::Crane(c) => {
            let t = camel(serde_json::to_value(c.crane_type).unwrap_or_default());
            label(format!("lift.place.{}", snake(t))).unwrap_or_else(|| crate::tl!("Crane").to_string())
        }
        LiftKind::Load(l) => crate::tf!("Load: {shape}", shape = words(camel(serde_json::to_value(l.shape).unwrap_or_default()))),
        LiftKind::Rigging(r) => crate::tf!("Rigging: {kind}", kind = words(camel(serde_json::to_value(r.kind).unwrap_or_default()))),
        LiftKind::Site(s) => crate::tf!("Site: {kind}", kind = words(camel(serde_json::to_value(s.kind).unwrap_or_default()))),
    }
}

fn outrigger_name(o: OutriggerPosition) -> &'static str {
    match o {
        OutriggerPosition::None => "None",
        OutriggerPosition::Retracted => "Retracted",
        OutriggerPosition::Half => "Half",
        OutriggerPosition::Full => "Full",
    }
}

/// A group band like Properties' own ("General", "Geometry"), exposed as a label.
fn band(ui: &mut egui::Ui, title: &str) {
    let t = Tokens::get();
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, crate::i18n::t(title)));
    ui.painter().rect_filled(r.shrink2(vec2(6.0, 1.0)), 2.0, t.chrome_dark);
    ui.painter().text(pos2(r.left() + 12.0, r.center().y), egui::Align2::LEFT_CENTER, crate::i18n::t(title), crate::theme::small(), t.text_dim);
}

/// What a field or control asked for, carried out after the rows are drawn.
enum Act {
    Number(usize, String),
    Dim(DimField, String),
    Run(&'static str, Value),
}

/// The engineer's dimensions that have a field of their own in Size or Counterweight (a carrier
/// length is the chassis length): those rows edit them, so Dimensions lists the others.
fn has_size_row(t: CraneType, f: DimField) -> bool {
    match f {
        DimField::TrackLength => t != CraneType::MiniSpider,
        DimField::CarrierLength
        | DimField::CarrierWidth
        | DimField::Axles
        | DimField::BodyLength
        | DimField::TrackGauge
        | DimField::TrackShoe
        | DimField::MastHeight
        | DimField::CounterJib
        | DimField::SuperliftRadius
        | DimField::SuperliftMast => true,
        _ => false,
    }
}

fn dim_unit(f: DimField) -> Unit {
    match f.unit() {
        "deg" => Unit::Degrees,
        "" => Unit::Count,
        _ => Unit::Metres,
    }
}

/// The Dimensions section: the crane's own dimensions that have no other row, each editable
/// (`lift.set {dims}`), and every dimension drawn at another value than asked, in the warning
/// colour with the reason (never moved silently).
fn dimensions(ui: &mut egui::Ui, h: Handle, c: &CraneParams, base: egui::Id) -> Option<Act> {
    let mut act = None;
    let clamped = clamped_dims(c);
    let header = egui::CollapsingHeader::new(crate::tl!("Dimensions")).id_salt(("lift-dims", h)).default_open(!clamped.is_empty());
    header.show(ui, |ui| {
        for (f, v) in effective_dims(c) {
            let field = Field { decimals: 2, ..Field::new(f.label(), dim_unit(f), v, &[]) };
            if !has_size_row(c.crane_type, f) {
                prop_row(ui, f.label(), |ui| {
                    let id = base.with(("lift-dim", h, f.name()));
                    if let Some(text) = edit_field(ui, id, field.shown(v)) {
                        act = Some(Act::Dim(f, text));
                    }
                });
            }
            if let Some(d) = clamped.iter().find(|d| d.field == f) {
                let why = match dim_range(c.crane_type, f) {
                    Some(r) if !(r.min..=r.max).contains(&d.asked) => crate::tf!(
                        "{field} {asked}: outside the drawable range, drawn at {value}",
                        field = crate::i18n::t(field.name()),
                        asked = field.with_unit(d.asked),
                        value = field.with_unit(d.drawn)
                    ),
                    _ => crate::tf!(
                        "{field} {asked}: further than the crane's own size allows, drawn at {value}",
                        field = crate::i18n::t(field.name()),
                        asked = field.with_unit(d.asked),
                        value = field.with_unit(d.drawn)
                    ),
                };
                ui.colored_label(Tokens::get().warn, why);
            }
        }
    });
    act
}

/// Draw the Lift section when exactly one selected object is a lift object.
pub(crate) fn section(app: &mut CadApp, ui: &mut egui::Ui, sel: &[Handle]) {
    let [h] = sel else { return };
    let h = *h;
    let Some(p) = app.session.doc().ok().and_then(|d| d.lift_of(h)).cloned() else { return };
    let Ok(info) = app.session.execute("lift.inspect", &json!({ "handle": h.hex() })) else { return };
    let radius = info["anchors"]["radiusM"].as_f64().unwrap_or(0.0);
    let attached = info["attachedTo"].as_str().map(str::to_string);

    let (fields, size, weight, outriggers) = match &p.kind {
        LiftKind::Crane(c) => {
            let (pose, size, weight) = crane_fields(c, p.view, radius);
            let l = limits(c.crane_type);
            let o = (l.outriggers.len() > 1).then_some((c.outriggers.position, l.outriggers));
            (pose, size, weight, o)
        }
        _ => (object_fields(&p), Vec::new(), Vec::new(), None),
    };
    let crane = match &p.kind {
        LiftKind::Crane(c) => Some(c.clone()),
        _ => None,
    };
    let mut act: Option<Act> = None;
    // Field ids from the section's own scope, so a field keeps its typed text across frames.
    let base = ui.scope_id();

    band(ui, "Lift object");
    prop_row(ui, "Type", |ui| {
        ui.label(type_name(&p));
    });
    if let Some(crane) = &attached {
        prop_row(ui, "Hangs from", |ui| {
            ui.label(crate::tf!("crane {h}", h = crane));
            if ui.button(crate::tl!("Detach")).clicked() {
                act = Some(Act::Run("lift.detach", json!({ "handle": h.hex() })));
            }
        });
    }
    prop_row(ui, "View", |ui| {
        for (view, name, word) in [(View::Elevation, "Elevation", "elevation"), (View::Plan, "Plan", "plan")] {
            let on = p.view == view;
            let resp = ui.selectable_label(on, crate::i18n::t(name));
            let full = crate::tf!("{view} view", view = crate::i18n::t(name));
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, full.clone()));
            if resp.clicked() && !on {
                act = Some(Act::Run("lift.set", json!({ "handle": h.hex(), "params": { "view": word } })));
            }
        }
    });
    let all: Vec<&Field> = fields.iter().chain(size.iter()).chain(weight.iter()).collect();
    // The Mats box closes the size rows, before the counterweight's.
    let mats_at = fields.len() + size.len();
    // The outrigger position, with the pad and mats it goes with.
    let outriggers_row = |ui: &mut egui::Ui| -> Option<Act> {
        let (now, choices) = outriggers?;
        let mut out = None;
        prop_row(ui, "Outriggers", |ui| {
            egui::ComboBox::from_id_salt(("lift-outriggers", h)).selected_text(crate::i18n::t(outrigger_name(now))).show_ui(ui, |ui| {
                for o in choices {
                    if ui.selectable_label(*o == now, crate::i18n::t(outrigger_name(*o))).clicked() && *o != now {
                        let v = serde_json::to_value(o).unwrap_or(Value::Null);
                        out = Some(Act::Run("lift.set", json!({ "handle": h.hex(), "params": { "outriggers": { "position": v } } })));
                    }
                }
            });
        });
        out
    };
    let mats_row = |ui: &mut egui::Ui| -> Option<Act> {
        let c = crane.as_ref()?;
        let l = limits(c.crane_type);
        // Mats under the pads, or under the tracks of a type that takes track mats.
        let pads = l.outriggers.iter().any(|o| *o != OutriggerPosition::None);
        ((pads || l.track_mats) && check_row(ui, "Mats", c.outriggers.mats))
            .then(|| Act::Run("lift.set", json!({ "handle": h.hex(), "params": { "outriggers": { "mats": !c.outriggers.mats } } })))
    };
    for (i, f) in all.iter().enumerate() {
        if i == fields.len() && !size.is_empty() {
            band(ui, "Size");
        }
        if i == mats_at {
            if let Some(a) = outriggers_row(ui) {
                act = Some(a);
            }
            if let Some(a) = mats_row(ui) {
                act = Some(a);
            }
            if !weight.is_empty() {
                band(ui, "Counterweight");
            }
        }
        prop_row(ui, f.label, |ui| {
            let id = base.with(("lift-field", h, f.label));
            if let Some(text) = edit_field(ui, id, f.shown(f.value)) {
                act = Some(Act::Number(i, text));
            }
        });
        // The jib's kind, after its length and offset, when the type takes more than one.
        if f.path == ["jib", "offsetDeg"]
            && let Some(c) = &crane
            && let Some(j) = c.jib
            && limits(c.crane_type).jib_kinds.len() > 1
        {
            prop_row(ui, "Jib kind", |ui| {
                egui::ComboBox::from_id_salt(("lift-jib-kind", h)).selected_text(crate::i18n::t(jib_name(j.kind))).show_ui(ui, |ui| {
                    for k in limits(c.crane_type).jib_kinds {
                        if ui.selectable_label(*k == j.kind, crate::i18n::t(jib_name(*k))).clicked() && *k != j.kind {
                            let v = serde_json::to_value(k).unwrap_or(Value::Null);
                            act = Some(Act::Run("lift.set", json!({ "handle": h.hex(), "params": { "jib": { "kind": v } } })));
                        }
                    }
                });
            });
        }
    }
    if all.len() == mats_at {
        if let Some(a) = outriggers_row(ui) {
            act = Some(a);
        }
        if let Some(a) = mats_row(ui) {
            act = Some(a);
        }
    }
    if let Some(c) = &crane
        && limits(c.crane_type).carbody
        && check_row(ui, "Carbody ballast", c.counterweight.carbody)
    {
        act = Some(Act::Run("lift.set", json!({ "handle": h.hex(), "params": { "counterweight": { "carbody": !c.counterweight.carbody } } })));
    }
    if let Some(c) = &crane
        && let Some(a) = dimensions(ui, h, c, base)
    {
        act = Some(a);
    }
    if let LiftKind::Load(l) = &p.kind {
        prop_row(ui, "Label", |ui| {
            let id = base.with(("lift-label", h));
            if let Some(text) = edit_field(ui, id, l.label.clone()) {
                act = Some(Act::Run("lift.set", json!({ "handle": h.hex(), "params": { "label": text } })));
            }
        });
    }
    ui.add_space(4.0);

    match act {
        None => {}
        Some(Act::Run(cmd, params)) => {
            let _ = app.run(cmd, params);
        }
        Some(Act::Dim(f, text)) => {
            let field = Field::new(f.label(), dim_unit(f), 0.0, &[]);
            match parse(&text, field.unit) {
                Some(v) => {
                    let mut dims = serde_json::Map::new();
                    dims.insert(f.name().to_string(), json!(v));
                    // A front body goes with its rear body (together they are the carrier
                    // length): the half not typed keeps what is drawn now.
                    let other = match f {
                        DimField::FrontBody => Some(DimField::RearBody),
                        DimField::RearBody => Some(DimField::FrontBody),
                        _ => None,
                    };
                    if let (Some(o), Some(c)) = (other, &crane)
                        && c.dims.as_ref().and_then(|d| d.get(o)).is_none()
                        && let Some((_, drawn)) = effective_dims(c).into_iter().find(|(g, _)| *g == o)
                    {
                        dims.insert(o.name().to_string(), json!(drawn));
                    }
                    let _ = app.run("lift.set", json!({ "handle": h.hex(), "params": { "dims": dims } }));
                }
                None => app.session.echo(refusal(&field)),
            }
        }
        Some(Act::Number(i, text)) => {
            let Some(f) = all.get(i) else { return };
            let Some(v) = parse(&text, f.unit) else {
                app.session.echo(refusal(f));
                return;
            };
            let ok = if f.path.is_empty() {
                app.run("lift.radius", json!({ "handle": h.hex(), "radiusM": v })).is_ok()
            } else {
                // A count goes as a whole number (`parse` refused negatives and fractions); one past
                // what a count holds is still "as many as the type takes", and is clamped.
                let value = if f.unit == Unit::Count { json!(v.min(f64::from(u32::MAX)) as u64) } else { json!(v) };
                app.run("lift.set", json!({ "handle": h.hex(), "params": nested(f.path, value) })).is_ok()
            };
            // A value the engine clamped: say what it became.
            if ok
                && !f.path.is_empty()
                && let Some(now) = app.session.doc().ok().and_then(|d| d.lift_of(h)).and_then(|p| at_path(p, f.path))
                && (now - v).abs() > 1e-9
            {
                app.session.echo(crate::tf!("{field} limited to {value}", field = crate::i18n::t(f.name()), value = f.with_unit(now)));
            }
        }
    }
}
