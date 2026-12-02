//! The Lift section at the top of the Properties palette: when exactly one lift object is
//! selected, its type, what it hangs from, its view, and fields to type its exact pose, size and
//! radius. Every field commits through a command (`lift.set`, `lift.radius`, `lift.detach`), so
//! the automation interface reaches everything this section does.
//!
//! Values are always metres and degrees, whatever the drawing's units (lift parameters are), and
//! the labels carry the unit. A typed value outside the type's range is clamped by the engine; the
//! section says so on the command line and the field shows the clamped value.

use cadcraft_engine::doc::Handle;
use cadcraft_engine::doc::lift::{CraneParams, LiftKind, LiftParams, OutriggerPosition, View, limits};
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

fn crane_fields(c: &CraneParams, view: View, radius: f64) -> (Vec<Field>, Vec<Field>) {
    let l = limits(c.crane_type);
    let open = |r: cadcraft_engine::doc::lift::Range| r.min < r.max;
    let mut pose = Vec::new();
    if open(l.boom_angle) {
        pose.push(Field::new("Boom angle (°)", Unit::Degrees, c.boom.angle_deg, &["boom", "angleDeg"]));
    }
    pose.push(Field::new("Boom length (m)", Unit::Metres, c.boom.length_m, &["boom", "lengthM"]));
    if let Some(j) = c.jib {
        pose.push(Field::new("Jib offset (°)", Unit::Degrees, j.offset_deg, &["jib", "offsetDeg"]));
    }
    pose.push(Field::new("Slew (°)", Unit::Degrees, c.slew_deg, &["slewDeg"]));
    if view == View::Elevation {
        pose.push(Field::new("Hook drop (m)", Unit::Metres, c.hook_drop_m, &["hookDropM"]));
    }
    pose.push(Field { decimals: 2, ..Field::new("Radius (m)", Unit::Metres, radius, &[]) });
    let crawler = open(l.track_gauge);
    let mut size = Vec::new();
    if open(l.chassis_length) {
        let label = if crawler { "Track length (m)" } else { "Carrier length (m)" };
        size.push(Field::new(label, Unit::Metres, c.chassis.length_m, &["chassis", "lengthM"]));
    }
    if open(l.chassis_width) {
        size.push(Field::new("Width (m)", Unit::Metres, c.chassis.width_m, &["chassis", "widthM"]));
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
    (pose, size)
}

fn object_fields(p: &LiftParams) -> Vec<Field> {
    match &p.kind {
        LiftKind::Load(l) => vec![
            Field::new("Width (m)", Unit::Metres, l.width_m, &["widthM"]),
            Field::new("Height (m)", Unit::Metres, l.height_m, &["heightM"]),
            Field::new("Length (m)", Unit::Metres, l.length_m, &["lengthM"]),
        ],
        LiftKind::Rigging(r) => {
            vec![Field::new("Length (m)", Unit::Metres, r.length_m, &["lengthM"]), Field::new("Spread (m)", Unit::Metres, r.spread_m, &["spreadM"])]
        }
        LiftKind::Site(s) => {
            vec![Field::new("Width (m)", Unit::Metres, s.width_m, &["widthM"]), Field::new("Height (m)", Unit::Metres, s.height_m, &["heightM"])]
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
    Run(&'static str, Value),
}

/// Draw the Lift section when exactly one selected object is a lift object.
pub(crate) fn section(app: &mut CadApp, ui: &mut egui::Ui, sel: &[Handle]) {
    let [h] = sel else { return };
    let h = *h;
    let Some(p) = app.session.doc().ok().and_then(|d| d.lift_of(h)).cloned() else { return };
    let Ok(info) = app.session.execute("lift.inspect", &json!({ "handle": h.hex() })) else { return };
    let radius = info["anchors"]["radiusM"].as_f64().unwrap_or(0.0);
    let attached = info["attachedTo"].as_str().map(str::to_string);

    let (fields, size, outriggers) = match &p.kind {
        LiftKind::Crane(c) => {
            let (pose, size) = crane_fields(c, p.view, radius);
            let l = limits(c.crane_type);
            let o = (l.outriggers.len() > 1).then_some((c.outriggers.position, l.outriggers));
            (pose, size, o)
        }
        _ => (object_fields(&p), Vec::new(), None),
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
    let all: Vec<&Field> = fields.iter().chain(size.iter()).collect();
    for (i, f) in all.iter().enumerate() {
        if i == fields.len() && !size.is_empty() {
            band(ui, "Size");
        }
        prop_row(ui, f.label, |ui| {
            let id = base.with(("lift-field", h, f.label));
            if let Some(text) = edit_field(ui, id, f.shown(f.value)) {
                act = Some(Act::Number(i, text));
            }
        });
    }
    if let Some((now, choices)) = outriggers {
        prop_row(ui, "Outriggers", |ui| {
            egui::ComboBox::from_id_salt(("lift-outriggers", h)).selected_text(crate::i18n::t(outrigger_name(now))).show_ui(ui, |ui| {
                for o in choices {
                    if ui.selectable_label(*o == now, crate::i18n::t(outrigger_name(*o))).clicked() && *o != now {
                        let v = serde_json::to_value(o).unwrap_or(Value::Null);
                        act = Some(Act::Run("lift.set", json!({ "handle": h.hex(), "params": { "outriggers": { "position": v } } })));
                    }
                }
            });
        });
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
        Some(Act::Number(i, text)) => {
            let Some(f) = all.get(i) else { return };
            let Some(v) = parse(&text, f.unit) else {
                app.session.echo(refusal(f));
                return;
            };
            let ok = if f.path.is_empty() {
                app.run("lift.radius", json!({ "handle": h.hex(), "radiusM": v })).is_ok()
            } else {
                app.run("lift.set", json!({ "handle": h.hex(), "params": nested(f.path, json!(v)) })).is_ok()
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
