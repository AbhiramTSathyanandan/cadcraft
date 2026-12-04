//! The lift data table on the sheet: what the engineer supplied for each crane in each stage,
//! drawn as lines and TEXT in a block, with who supplied it, the sources, and, always below it,
//! the disclaimer.
//!
//! The figures are the engineer's: each is drawn as its text, exactly as typed (control
//! characters and bidirectional overrides become spaces, `%` and `\` are written as the TEXT
//! codes that draw them as themselves), and nothing here reads a figure's `value` or turns a text
//! into a number. A figure that is missing prints a dash. A text wider than its column wraps to at
//! most three lines and is then cut with an ellipsis, with a warning that says so; the full text
//! stays in the plan's file.
//!
//! The geometry is in millimetres on the sheet, from the table's top-left corner, y downwards.

use cadcraft_color::Color;
use cadcraft_doc::lift::{TEXT_CHAR_W, text_literal};
use cadcraft_doc::{EntityKind, HAlign, Line, LwPolyline, Text, VAlign};
use cadcraft_geom::{PolyVertex, Vec2};
use cadcraft_liftplan::{DISCLAIMER, LiftPlan, drawn_str};
use serde_json::{Value, json};

/// Body text height on the sheet, and header and disclaimer height, mm.
pub(super) const BODY_H: f64 = 2.5;
pub(super) const HEAD_H: f64 = 3.5;
/// Line pitch of wrapped body text, and the clear space inside a cell, mm.
const LINE: f64 = 3.2;
const PAD: f64 = 0.8;
/// Longest a text wraps: lines.
const MAX_LINES: usize = 3;
/// What a missing figure prints.
const DASH: &str = "\u{2014}";
/// Column width caps tried, widest first, mm.
pub(super) const CAPS: [f64; 5] = [140.0, 100.0, 70.0, 50.0, 35.0];

/// One piece of text in a cell and the pointer in the file it comes from.
type Seg = (String, String);

struct RowData {
    label: String,
    cells: Vec<Vec<Seg>>,
    by: String,
}

/// A drawn mark of the table, relative to its top-left corner.
pub(super) enum Mark {
    Line(Vec2, Vec2),
    Rect(Vec2, Vec2),
    Text { at: Vec2, height: f64, value: String },
}

pub(super) struct Laid {
    pub marks: Vec<Mark>,
    pub width: f64,
    pub height: f64,
    pub warnings: Vec<Value>,
}

fn dash(pointer: &str) -> Vec<Seg> {
    vec![(DASH.to_string(), pointer.to_string())]
}

fn some_or_dash(segs: Vec<Seg>, pointer: &str) -> Vec<Seg> {
    if segs.is_empty() { dash(pointer) } else { segs }
}

fn row(label: &str, cells: Vec<Vec<Seg>>, by: String) -> RowData {
    RowData { label: label.into(), cells, by }
}

/// The crane-stage columns: crane index, stage index, entry index in the stage.
fn columns(plan: &LiftPlan) -> Vec<(usize, usize, usize)> {
    let mut v = Vec::new();
    for (ci, c) in plan.cranes.iter().enumerate() {
        for (j, st) in plan.stages.iter().enumerate() {
            if let Some(m) = st.cranes.iter().position(|sc| sc.crane == c.id) {
                v.push((ci, j, m));
            }
        }
    }
    v
}

fn author(plan: &LiftPlan) -> Option<&str> {
    plan.supplied_by.as_ref().and_then(|s| s.name.as_deref())
}

/// What the table says, row by row. Every figure's text goes in whole; nothing is added to it.
fn rows(plan: &LiftPlan, cols: &[(usize, usize, usize)]) -> (Vec<Vec<Seg>>, Vec<RowData>) {
    let mut head = Vec::new();
    for &(ci, j, m) in cols {
        let (Some(c), Some(st)) = (plan.cranes.get(ci), plan.stages.get(j)) else { continue };
        let ptr = format!("/stages/{j}/cranes/{m}");
        let name = c.label.clone().unwrap_or_else(|| c.id.clone());
        let stage = st.name.clone().unwrap_or_else(|| st.id.clone());
        let mut h = vec![(format!("{name} \u{b7} {stage}"), ptr.clone())];
        if let Some(model) = &c.model {
            h.push((model.text.clone(), format!("/cranes/{ci}/model/text")));
        }
        head.push(h);
    }
    let by_default = author(plan).map_or_else(|| DASH.to_string(), str::to_string);
    let mut out: Vec<RowData> = Vec::new();
    // One row from a figure of each crane-stage entry.
    let from_entry = |label: &str, pick: &dyn Fn(usize, usize, usize) -> Vec<Seg>| -> RowData {
        let mut by = None;
        let cells = cols
            .iter()
            .map(|&(ci, j, m)| {
                let segs = pick(ci, j, m);
                let p = format!("/stages/{j}/cranes/{m}");
                if by.is_none() {
                    by = figure_by(plan, ci, j, m, label);
                }
                some_or_dash(segs, &p)
            })
            .collect();
        row(label, cells, by.unwrap_or_else(|| by_default.clone()))
    };
    let fig = |key: &'static str| {
        move |_ci: usize, j: usize, m: usize| -> Vec<Seg> {
            let f = plan.stages.get(j).and_then(|s| s.cranes.get(m)).and_then(|sc| sc.figures.as_ref());
            let f = f.and_then(|f| match key {
                "radius" => f.radius.as_ref(),
                "grossLoad" => f.gross_load.as_ref(),
                "capacity" => f.capacity.as_ref(),
                "utilisation" => f.utilisation.as_ref(),
                _ => f.chart_reference.as_ref(),
            });
            f.map(|f| vec![(f.text.clone(), format!("/stages/{j}/cranes/{m}/figures/{key}/text"))]).unwrap_or_default()
        }
    };
    out.push(from_entry("Configuration", &|ci, _, _| {
        plan.cranes
            .get(ci)
            .and_then(|c| c.configuration.as_ref())
            .and_then(|g| g.description.as_ref())
            .map(|d| vec![(d.text.clone(), format!("/cranes/{ci}/configuration/description/text"))])
            .unwrap_or_default()
    }));
    // Only when the file gives one: a counterweight is not a figure every plan has.
    let weights: Vec<Option<Vec<Seg>>> = cols
        .iter()
        .map(|&(ci, _, _)| {
            plan.cranes
                .get(ci)
                .and_then(|c| c.configuration.as_ref())
                .and_then(|g| g.counterweight.as_ref())
                .and_then(|w| w.weight.as_ref())
                .map(|w| vec![(w.text.clone(), format!("/cranes/{ci}/configuration/counterweight/weight/text"))])
        })
        .collect();
    if weights.iter().any(Option::is_some) {
        let cells =
            weights.into_iter().enumerate().map(|(i, w)| w.unwrap_or_else(|| dash(&format!("/cranes/{}", cols.get(i).map_or(0, |c| c.0))))).collect();
        out.push(row("Counterweight", cells, by_default.clone()));
    }
    out.push(from_entry("Load", &|_, j, m| {
        let load = plan.stages.get(j).and_then(|s| s.cranes.get(m)).and_then(|sc| sc.load.as_deref());
        let Some((li, l)) = load.and_then(|id| plan.loads.iter().enumerate().find(|(_, l)| l.id == id)) else { return Vec::new() };
        let mut v = Vec::new();
        if let Some(label) = &l.label {
            v.push((label.clone(), format!("/loads/{li}/label")));
        }
        if let Some(w) = &l.weight {
            v.push((w.text.clone(), format!("/loads/{li}/weight/text")));
        }
        v
    }));
    out.push(from_entry("Rigging", &|ci, j, m| {
        let load = plan.stages.get(j).and_then(|s| s.cranes.get(m)).and_then(|sc| sc.load.as_deref());
        let crane = plan.cranes.get(ci).map(|c| c.id.as_str());
        let Some((ri, r)) = plan.rigging.iter().enumerate().find(|(_, r)| Some(r.crane.as_str()) == crane && Some(r.load.as_str()) == load) else {
            return Vec::new();
        };
        let mut v = Vec::new();
        if let Some(d) = &r.description {
            v.push((d.text.clone(), format!("/rigging/{ri}/description/text")));
        }
        if let Some(w) = &r.weight {
            v.push((w.text.clone(), format!("/rigging/{ri}/weight/text")));
        }
        v
    }));
    out.push(from_entry("Gross load", &fig("grossLoad")));
    out.push(from_entry("Radius", &fig("radius")));
    out.push(from_entry("Capacity at radius", &fig("capacity")));
    out.push(from_entry("Utilisation", &fig("utilisation")));
    out.push(from_entry("Chart reference", &fig("chartReference")));
    // The engineer's own rows: the figure in the first column, the other columns empty.
    for (i, r) in plan.lift_data.iter().flat_map(|l| l.rows.iter()).enumerate() {
        let mut cells = vec![Vec::new(); cols.len()];
        if let Some(first) = cells.first_mut() {
            *first = vec![(r.value.text.clone(), format!("/liftData/rows/{i}/value/text"))];
        }
        let by = r.value.supplied_by.clone().unwrap_or_else(|| by_default.clone());
        out.push(RowData { label: r.label.clone(), cells, by });
    }
    for (i, s) in plan.sources.iter().enumerate() {
        let text = match &s.reference {
            Some(r) => format!("{} \u{2014} {r}", s.title),
            None => s.title.clone(),
        };
        let mut cells = vec![Vec::new(); cols.len()];
        if let Some(first) = cells.first_mut() {
            *first = vec![(text, format!("/sources/{i}/title"))];
        }
        out.push(RowData { label: "Source".into(), cells, by: String::new() });
    }
    (head, out)
}

/// Who supplied the figures of a row when a figure says so: the first `suppliedBy` among the
/// row's figures.
fn figure_by(plan: &LiftPlan, _ci: usize, j: usize, m: usize, label: &str) -> Option<String> {
    let sc = plan.stages.get(j).and_then(|s| s.cranes.get(m))?;
    let f = sc.figures.as_ref()?;
    let fig = match label {
        "Gross load" => f.gross_load.as_ref(),
        "Radius" => f.radius.as_ref(),
        "Capacity at radius" => f.capacity.as_ref(),
        "Utilisation" => f.utilisation.as_ref(),
        "Chart reference" => f.chart_reference.as_ref(),
        _ => None,
    }?;
    fig.supplied_by.clone()
}

/// `text` wrapped at `max_chars` characters a line: at spaces where it can, inside a word when it
/// must. More than [`MAX_LINES`] lines are cut, the last ending in an ellipsis; the flag says so.
fn wrap(text: &str, max_chars: usize) -> (Vec<String>, bool) {
    let max_chars = max_chars.max(4);
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut n = 0usize;
    for word in text.split(' ') {
        let w = word.chars().count();
        let sep = usize::from(n > 0);
        if n > 0 && n + sep + w > max_chars {
            lines.push(std::mem::take(&mut cur));
            n = 0;
        }
        let mut chars = word.chars().peekable();
        let mut left = w;
        if n > 0 {
            cur.push(' ');
            n += 1;
        }
        while left > 0 {
            let room = max_chars - n;
            if left > room && n > 0 {
                lines.push(std::mem::take(&mut cur));
                n = 0;
                continue;
            }
            let take = left.min(max_chars - n);
            cur.extend(chars.by_ref().take(take));
            n += take;
            left -= take;
            if left > 0 {
                lines.push(std::mem::take(&mut cur));
                n = 0;
            }
        }
    }
    lines.push(cur);
    if lines.len() <= MAX_LINES {
        return (lines, false);
    }
    lines.truncate(MAX_LINES);
    if let Some(last) = lines.last_mut() {
        let keep: String = last.chars().take(max_chars.saturating_sub(1)).collect();
        *last = format!("{}\u{2026}", keep.trim_end());
    }
    (lines, true)
}

fn chars_per_line(width: f64, height: f64) -> usize {
    (((width - 2.0 * PAD) / (TEXT_CHAR_W * height) + 1e-6).floor().max(1.0)) as usize
}

fn width_of(segs: &[Seg], height: f64) -> f64 {
    segs.iter().map(|(t, _)| drawn_str(t).chars().count() as f64 * TEXT_CHAR_W * height).fold(0.0, f64::max) + 2.0 * PAD
}

/// The table laid out with no column wider than `cap` mm.
pub(super) fn lay_out(plan: &LiftPlan, cap: f64) -> Laid {
    let cols = columns(plan);
    let (head, rows) = rows(plan, &cols);
    // Column widths: the widest text in each, held to the cap, and at least a readable minimum.
    let item_w = rows
        .iter()
        .map(|r| width_of(&[(r.label.clone(), String::new())], BODY_H))
        .fold(width_of(&[("Item".into(), String::new())], HEAD_H), f64::max)
        .min(cap);
    let by_w = rows
        .iter()
        .map(|r| width_of(&[(r.by.clone(), String::new())], BODY_H))
        .fold(width_of(&[("Supplied by".into(), String::new())], HEAD_H), f64::max)
        .min(cap);
    let mut widths = vec![item_w];
    for (i, h) in head.iter().enumerate() {
        let body = rows.iter().map(|r| r.cells.get(i).map_or(0.0, |c| width_of(c, BODY_H))).fold(0.0, f64::max);
        widths.push(body.max(width_of(h, HEAD_H)).clamp(18.0, cap));
    }
    widths.push(by_w);
    let width: f64 = widths.iter().sum();

    let mut warnings = Vec::new();
    let shorten = |segs: &[Seg], w: f64, h: f64, warnings: &mut Vec<Value>| -> Vec<(String, f64)> {
        let mut lines = Vec::new();
        for (text, pointer) in segs {
            let (ls, cut) = wrap(&text_for_wrap(text), chars_per_line(w, h));
            if cut && !pointer.is_empty() {
                warnings.push(json!({
                    "code": "figure_text_shortened_on_sheet",
                    "pointer": pointer,
                    "message": "this text is longer than its column on the sheet and is cut there with an ellipsis; the whole text stays in the plan's file",
                }));
            }
            lines.extend(ls.into_iter().map(|l| (l, h)));
        }
        lines
    };

    let mut marks = Vec::new();
    let mut y = 0.0;
    // The header row.
    let mut cells: Vec<Vec<(String, f64)>> = vec![shorten(&[("Item".into(), String::new())], widths[0], HEAD_H, &mut warnings)];
    for (i, h) in head.iter().enumerate() {
        cells.push(shorten(h, widths.get(i + 1).copied().unwrap_or(18.0), HEAD_H, &mut warnings));
    }
    cells.push(shorten(&[("Supplied by".into(), String::new())], by_w, HEAD_H, &mut warnings));
    let head_h = cells.iter().map(|c| c.len()).max().unwrap_or(1) as f64 * (HEAD_H * 1.25) + 2.0 * PAD;
    let mut body_cells: Vec<(f64, Vec<Vec<(String, f64)>>)> = Vec::new();
    for r in &rows {
        let mut rc = vec![shorten(&[(r.label.clone(), String::new())], widths[0], BODY_H, &mut warnings)];
        for (i, c) in r.cells.iter().enumerate() {
            rc.push(shorten(c, widths.get(i + 1).copied().unwrap_or(18.0), BODY_H, &mut warnings));
        }
        rc.push(shorten(&[(r.by.clone(), String::new())], by_w, BODY_H, &mut warnings));
        let h = rc.iter().map(|c| c.len()).max().unwrap_or(1) as f64 * LINE + 2.0 * PAD;
        body_cells.push((h, rc));
    }
    let table_h = head_h + body_cells.iter().map(|b| b.0).sum::<f64>();

    // Text of a row: each line's top at the row's top plus the padding.
    let put = |marks: &mut Vec<Mark>, lines: &[(String, f64)], x: f64, top: f64, pitch: f64| {
        for (i, (t, h)) in lines.iter().enumerate() {
            marks.push(Mark::Text { at: Vec2::new(x + PAD, -(top + PAD + pitch * i as f64)), height: *h, value: text_literal(&drawn_str(t)) });
        }
    };
    let mut x = 0.0;
    for (i, c) in cells.iter().enumerate() {
        put(&mut marks, c, x, y, HEAD_H * 1.25);
        x += widths.get(i).copied().unwrap_or(0.0);
    }
    y += head_h;
    marks.push(Mark::Line(Vec2::new(0.0, -y), Vec2::new(width, -y)));
    for (h, rc) in &body_cells {
        let mut x = 0.0;
        for (i, c) in rc.iter().enumerate() {
            put(&mut marks, c, x, y, LINE);
            x += widths.get(i).copied().unwrap_or(0.0);
        }
        y += h;
        marks.push(Mark::Line(Vec2::new(0.0, -y), Vec2::new(width, -y)));
    }
    marks.push(Mark::Rect(Vec2::new(0.0, -y), Vec2::new(width, 0.0)));
    let mut x = 0.0;
    for w in widths.iter().take(widths.len().saturating_sub(1)) {
        x += w;
        marks.push(Mark::Line(Vec2::new(x, 0.0), Vec2::new(x, -y)));
    }

    // Below the table: the disclaimer, always whole, and who prepared the plan.
    let mut total_h = table_h;
    let disclaimer_w = DISCLAIMER.chars().count() as f64 * TEXT_CHAR_W * HEAD_H + 2.0 * PAD;
    let mut width_all = width.max(disclaimer_w);
    let gap = 2.0;
    total_h += gap;
    let box_h = HEAD_H + 2.0 * PAD;
    marks.push(Mark::Rect(Vec2::new(0.0, -total_h), Vec2::new(disclaimer_w, -(total_h + box_h))));
    marks.push(Mark::Text { at: Vec2::new(PAD, -(total_h + PAD)), height: HEAD_H, value: text_literal(DISCLAIMER) });
    total_h += box_h;
    if let Some(prepared) = prepared_by(plan) {
        let (ls, _) = wrap(&text_for_wrap(&prepared), chars_per_line(width_all, BODY_H));
        total_h += 1.0;
        for l in ls {
            marks.push(Mark::Text { at: Vec2::new(PAD, -total_h), height: BODY_H, value: text_literal(&drawn_str(&l)) });
            total_h += LINE;
        }
    }
    width_all = width_all.max(width);
    Laid { marks, width: width_all, height: total_h, warnings }
}

/// Text to wrap: as drawn (control characters already spaces).
fn text_for_wrap(t: &str) -> String {
    drawn_str(t)
}

/// "Prepared by A. Engineer, Example Lifting LLC with an agent on 2026-12-04", from what the
/// file's `suppliedBy` gives; `None` when it gives nothing.
fn prepared_by(plan: &LiftPlan) -> Option<String> {
    let s = plan.supplied_by.as_ref()?;
    let who: Vec<&str> = [s.name.as_deref(), s.organisation.as_deref()].into_iter().flatten().collect();
    let mut out = String::from("Prepared by");
    if !who.is_empty() {
        out.push(' ');
        out.push_str(&who.join(", "));
    }
    if let Some(a) = &s.agent {
        out.push_str(" with ");
        out.push_str(a);
        if let Some(v) = &s.agent_version {
            out.push(' ');
            out.push_str(v);
        }
    }
    if let Some(t) = &s.prepared_at {
        out.push_str(" on ");
        out.push_str(t);
    }
    (out != "Prepared by").then_some(out)
}

fn ink() -> Color {
    Color::Index(7)
}

/// The marks as block entities, the table's top-left corner at `at` on the sheet (mm).
pub(super) fn entities(marks: &[Mark], at: Vec2) -> Vec<(Color, EntityKind)> {
    marks
        .iter()
        .map(|m| match m {
            Mark::Line(a, b) => (ink(), EntityKind::Line(Line { a: (*a + at).to3(0.0), b: (*b + at).to3(0.0) })),
            Mark::Rect(lo, hi) => {
                let (lo, hi) = (*lo + at, *hi + at);
                let vs = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
                (
                    ink(),
                    EntityKind::LwPolyline(LwPolyline {
                        vertices: vs.map(PolyVertex::new).to_vec(),
                        closed: true,
                        const_width: 0.0,
                        elevation: 0.0,
                        plinegen: false,
                    }),
                )
            }
            Mark::Text { at: p, height, value } => {
                let p = *p + at;
                (
                    ink(),
                    EntityKind::Text(Text {
                        insert: p.to3(0.0),
                        align_pt: Some(p.to3(0.0)),
                        height: *height,
                        value: value.clone(),
                        rotation: 0.0,
                        width_factor: 1.0,
                        oblique: 0.0,
                        style: "Standard".into(),
                        halign: HAlign::Left,
                        valign: VAlign::Top,
                        backwards: false,
                        upside_down: false,
                    }),
                )
            }
        })
        .collect()
}

/// The note on the main sheet when the table is on another: the disclaimer, whole, and where the
/// table went.
pub(super) fn note(sheet_name: &str) -> (Vec<Mark>, f64, f64) {
    let w = DISCLAIMER.chars().count() as f64 * TEXT_CHAR_W * HEAD_H + 2.0 * PAD;
    let box_h = HEAD_H + 2.0 * PAD;
    let line = format!("Lift data: see sheet \"{sheet_name}\"");
    let marks = vec![
        Mark::Rect(Vec2::new(0.0, -0.0), Vec2::new(w, -box_h)),
        Mark::Text { at: Vec2::new(PAD, -PAD), height: HEAD_H, value: text_literal(DISCLAIMER) },
        Mark::Text { at: Vec2::new(PAD, -(box_h + 1.0)), height: BODY_H, value: text_literal(&line) },
    ];
    (marks, w, box_h + 1.0 + LINE)
}
