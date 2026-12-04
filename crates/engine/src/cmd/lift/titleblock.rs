//! `lift.titleblock`: the Craneye title block on an A3 or A1 sheet.
//!
//! An ordinary block, `CRANEYE_TITLE_A3` or `CRANEYE_TITLE_A1` (millimetres, base point the
//! paper's lower left, made once per drawing), on layer `LIFT-TITLE`:
//!
//! - a frame with the ISO 5457 margins (20 mm on the left, 10 mm elsewhere);
//! - a 180 mm title box at the frame's lower right: a cell per field with a small fixed caption
//!   and an attribute definition whose prompt is the caption and whose default is EMPTY (no
//!   names, no dates: the people who draw, check and approve type their own);
//! - the Craneye mark ([`super::brand_mark`], 12 mm tall) as a SOLID hatch in #FF5500 and the
//!   word "Craneye" beside it in #0D1214, with one accent line in #0D5065 along the title box's
//!   top edge. Everything else is black or grey, in true colours (no ByBlock), so it prints as
//!   drawn. Orange is the mark's alone.
//!
//! Where it goes: the layout `layout` names (made when missing), else the current layout, else
//! (in Model) `Lift plan A3` / `Lift plan A1`, made when missing. Its page setup is set to the
//! paper, landscape, in millimetres at 1:1 with the layout as the plot area. The sheet's viewport
//! covers the drawing area above the title box, on layer `LIFT-VIEWPORT`, which does not plot (its
//! border would print beside the frame): a viewport already there is kept; a layout's single
//! viewport elsewhere (made for another page) is moved there; otherwise one is added. It shows the
//! model's extents, or the scale a `SCALE` value of "1:N" states.
//! The layout is made current. A layout that already has a Craneye title block is refused, and
//! the refusal names it, so values typed into it are never lost. `values` fill attributes at
//! insert through INSERT's own attribute values; afterwards ATTEDIT and the Attribute Editor edit
//! them unchanged. Values are stored as typed, like any attribute's (ruling 2026-12-03: %%c and
//! \U+ codes show as their symbols, as in any title block), and a value too long for its cell is
//! narrowed (width factor) at insert so it stays in the cell.

use cadcraft_color::{Color, Rgb};
use cadcraft_doc::lift::TEXT_CHAR_W;
use cadcraft_doc::lift::text_literal;
use cadcraft_doc::{Attrib, Block, Common, Entity, EntityKind, HAlign, Handle, Hatch, HatchLoop, Line, Lineweight, LwPolyline, Space, Text, VAlign};
use cadcraft_geom::{Bounds2, PolyVertex, Vec2};
use serde_json::{Map, Value, json};
use std::sync::Arc;

use super::{CommandSpec, bad, brand_mark};
use crate::cmd::find_command;
use crate::{Accept, EngineError, Input, Interactive, Prompt, Result, Session, Step};

const CMD: &str = "lift.titleblock";
/// The layer the title block and its definition are drawn on.
pub(crate) const LAYER: &str = "LIFT-TITLE";
/// The layer of the sheet's viewport: not plotted, so its border does not print beside the frame.
const VIEWPORT_LAYER: &str = "LIFT-VIEWPORT";
/// The accent band along the title box's top edge, mm.
const TB_ACCENT: f64 = 0.8;
/// The block names start with this.
const BLOCK_PREFIX: &str = "CRANEYE_TITLE_";
/// The longest value a field takes, as ATTEDIT.
const MAX_VALUE: usize = 65_536;

/// ISO 5457 frame margins, mm.
pub(super) const TB_LEFT: f64 = 20.0;
pub(super) const TB_MARGIN: f64 = 10.0;
/// The title box, mm.
pub(super) const TB_WIDTH: f64 = 180.0;
pub(super) const TB_HEIGHT: f64 = 60.0;
/// The brand row: the mark's height, and the name's.
const TB_MARK: f64 = 12.0;
const TB_NAME: f64 = 4.5;
/// Captions and the gap from a cell's edge, mm.
const TB_CAPTION: f64 = 1.8;
const TB_PAD: f64 = 1.5;
/// The printer margins the page setup gets, mm: inside the frame's.
const TB_PRINT_MARGIN: f64 = 5.0;

const ORANGE: Color = Color::True(Rgb(0xFF, 0x55, 0x00));
const GREEN: Color = Color::True(Rgb(0x0D, 0x50, 0x65));
const INK: Color = Color::True(Rgb(0x0D, 0x12, 0x14));
const GREY: Color = Color::True(Rgb(0x5C, 0x63, 0x66));

/// One field: its tag, caption (the prompt too), cell in the title box (x, y, width, height from
/// the box's lower left, mm) and value height.
struct Field {
    tag: &'static str,
    caption: &'static str,
    cell: [f64; 4],
    height: f64,
}

/// The fields in the order the Attribute Editor lists them (Open question 7).
const FIELDS: [Field; 11] = [
    Field { tag: "PROJECT", caption: "Project", cell: [60.0, 44.0, 120.0, 16.0], height: 3.5 },
    Field { tag: "CLIENT", caption: "Client", cell: [0.0, 34.0, 90.0, 10.0], height: 3.0 },
    Field { tag: "TITLE", caption: "Title", cell: [0.0, 20.0, 180.0, 14.0], height: 4.0 },
    Field { tag: "DRAWING_NO", caption: "Drawing no.", cell: [90.0, 34.0, 60.0, 10.0], height: 3.0 },
    Field { tag: "REVISION", caption: "Revision", cell: [150.0, 34.0, 30.0, 10.0], height: 3.0 },
    Field { tag: "SCALE", caption: "Scale", cell: [0.0, 10.0, 45.0, 10.0], height: 3.0 },
    Field { tag: "SHEET", caption: "Sheet", cell: [45.0, 10.0, 45.0, 10.0], height: 3.0 },
    Field { tag: "DATE", caption: "Date", cell: [90.0, 10.0, 90.0, 10.0], height: 3.0 },
    Field { tag: "DRAWN_BY", caption: "Drawn by", cell: [0.0, 0.0, 60.0, 10.0], height: 3.0 },
    Field { tag: "CHECKED_BY", caption: "Checked by", cell: [60.0, 0.0, 60.0, 10.0], height: 3.0 },
    Field { tag: "APPROVED_BY", caption: "Approved by", cell: [120.0, 0.0, 60.0, 10.0], height: 3.0 },
];

/// The brand cell (mark and name), from the box's lower left.
const BRAND_CELL: [f64; 4] = [0.0, 44.0, 60.0, 16.0];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Paper {
    A3,
    A1,
}

impl Paper {
    fn word(self) -> &'static str {
        match self {
            Paper::A3 => "A3",
            Paper::A1 => "A1",
        }
    }
    /// Landscape width and height, mm.
    fn size(self) -> (f64, f64) {
        match self {
            Paper::A3 => (420.0, 297.0),
            Paper::A1 => (841.0, 594.0),
        }
    }
}

pub(super) fn specs() -> Vec<CommandSpec> {
    vec![
        CommandSpec::new(CMD, "Title Block", run).params(
            "{paper?: \"A3\"|\"A1\" (default A3), layout?: name (default the current layout, or in Model \"Lift plan A3\"/\"Lift plan A1\"; made \
             when missing), values?: {TAG: text}} → {handle, layout, block}. The Craneye title block (fields PROJECT, CLIENT, TITLE, \
             DRAWING_NO, REVISION, SCALE, SHEET, DATE, DRAWN_BY, CHECKED_BY, APPROVED_BY, all empty unless given) on layer LIFT-TITLE; the \
             layout's page setup becomes the paper, landscape, mm, 1:1, and a layout without a viewport gets one; the layout is made \
             current. A layout that already has one is refused. Values are stored as typed, like any attribute's (%%c, %%d and \\U+ codes \
             show as their symbols); a value too long for its cell is narrowed to fit. A SCALE value \"1:N\" sets the new viewport to that \
             scale (→ viewportScale, paper mm per drawing unit); otherwise it shows the model's extents. Edit the fields with ATTEDIT or \
             the Attribute Editor",
        ),
        CommandSpec::new("lift.titleblock.a3", "Title block A3", |s, _| make(s, Paper::A3, None, &Map::new()))
            .params("→ {handle, layout, block}: lift.titleblock {paper: \"A3\"}")
            .interactive(|_| Ok(Box::new(TitleM(Paper::A3)))),
        CommandSpec::new("lift.titleblock.a1", "Title block A1", |s, _| make(s, Paper::A1, None, &Map::new()))
            .params("→ {handle, layout, block}: lift.titleblock {paper: \"A1\"}")
            .interactive(|_| Ok(Box::new(TitleM(Paper::A1)))),
    ]
}

/// The tool buttons: make the sheet at once and say where; nothing is asked.
struct TitleM(Paper);

impl Interactive for TitleM {
    fn name(&self) -> &'static str {
        "LIFTTITLEBLOCK"
    }
    fn begin(&mut self, s: &mut Session) -> Result<Step> {
        match make(s, self.0, None, &Map::new()) {
            Ok(r) => {
                let layout = r["layout"].as_str().unwrap_or_default().to_string();
                s.echo(format!("Craneye title block {} on \"{layout}\". Double-click it to fill in the fields.", self.0.word()));
                Ok(Step::Done)
            }
            Err(EngineError::BadParams { msg, .. }) => {
                s.echo(msg);
                Ok(Step::Cancel)
            }
            Err(e) => Err(e),
        }
    }
    fn prompt(&self, _s: &Session) -> Prompt {
        Prompt::new("Title block", Accept::POINT)
    }
    fn input(&mut self, _s: &mut Session, _i: Input) -> Result<Step> {
        Ok(Step::Done)
    }
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let p = p.as_object().ok_or_else(|| bad(CMD, "the parameters must be an object"))?;
    let paper = match p.get("paper") {
        None | Some(Value::Null) => Paper::A3,
        Some(Value::String(v)) if v.trim().eq_ignore_ascii_case("A3") => Paper::A3,
        Some(Value::String(v)) if v.trim().eq_ignore_ascii_case("A1") => Paper::A1,
        Some(v) => return Err(bad(CMD, format!("`paper` must be \"A3\" or \"A1\", got {v}"))),
    };
    let layout = match p.get("layout") {
        None | Some(Value::Null) => None,
        Some(Value::String(n)) => {
            let n = n.trim();
            if n.is_empty() || n.chars().any(char::is_control) || n.len() > 255 {
                return Err(bad(CMD, "`layout` must be a layout name"));
            }
            if n.eq_ignore_ascii_case("Model") {
                return Err(bad(CMD, "a title block goes on a layout, not in Model"));
            }
            Some(n.to_string())
        }
        Some(v) => return Err(bad(CMD, format!("`layout` must be a layout name, got {v}"))),
    };
    let values = values_arg(p.get("values"))?;
    make(s, paper, layout, &values)
}

/// `values` checked: known tags (any case) to text no longer than [`MAX_VALUE`], control
/// characters turned into spaces.
fn values_arg(v: Option<&Value>) -> Result<Map<String, Value>> {
    let mut out = Map::new();
    let o = match v {
        None | Some(Value::Null) => return Ok(out),
        Some(Value::Object(o)) => o,
        Some(_) => return Err(bad(CMD, "`values` must be an object {TAG: text}")),
    };
    for (k, v) in o {
        let tag = FIELDS
            .iter()
            .find(|f| f.tag.eq_ignore_ascii_case(k.trim()))
            .map(|f| f.tag)
            .ok_or_else(|| bad(CMD, format!("no field `{k}`; the fields are {}", FIELDS.map(|f| f.tag).join(", "))))?;
        let text = v.as_str().ok_or_else(|| bad(CMD, format!("the value for {tag} must be text")))?;
        if text.len() > MAX_VALUE {
            return Err(bad(CMD, format!("the value for {tag} is longer than {MAX_VALUE} bytes")));
        }
        let clean: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        out.insert(tag.to_string(), Value::String(clean));
    }
    Ok(out)
}

fn make(s: &mut Session, paper: Paper, layout: Option<String>, values: &Map<String, Value>) -> Result<Value> {
    let name = match layout {
        Some(n) => n,
        None => match s.layout_space() {
            Space::Paper(n) => n,
            Space::Model => format!("Lift plan {}", paper.word()),
        },
    };
    // A layout's name in its own spelling, when it exists.
    let existing = s.doc()?.layouts.iter().find(|l| l.name.eq_ignore_ascii_case(&name)).map(|l| l.name.clone());
    if let Some(n) = &existing
        && let Some(h) = title_block_on(s, n)?
    {
        return Err(bad(
            CMD,
            format!("the layout \"{n}\" already has a Craneye title block ({}); edit its fields with ATTEDIT or the Attribute Editor", h.hex()),
        ));
    }
    let before = s.state()?.doc.clone();
    let made = build(s, paper, existing, &name, values);
    if made.is_err() {
        s.state_mut()?.doc = before;
    }
    made
}

/// The Craneye title block already on layout `name`.
fn title_block_on(s: &Session, name: &str) -> Result<Option<Handle>> {
    let d = s.doc()?;
    let l = d.layout(name).ok_or_else(|| bad(CMD, format!("no layout \"{name}\"")))?;
    Ok(l.entities.iter().find_map(|e| match &e.kind {
        EntityKind::Insert(i) if i.block.to_ascii_uppercase().starts_with(BLOCK_PREFIX) => Some(e.handle),
        _ => None,
    }))
}

fn command(s: &mut Session, id: &str, p: Value) -> Result<Value> {
    let c = find_command(id).ok_or_else(|| EngineError::UnknownCommand(id.into()))?;
    (c.run)(s, &p)
}

fn build(s: &mut Session, paper: Paper, existing: Option<String>, name: &str, values: &Map<String, Value>) -> Result<Value> {
    let name = match existing {
        Some(n) => n,
        None => command(s, "layout.new", json!({ "name": name, "viewport": false }))?["name"].as_str().unwrap_or(name).to_string(),
    };
    let m = TB_PRINT_MARGIN;
    command(
        s,
        "pagesetup",
        json!({
            "layout": name, "paper": paper.word(), "landscape": true, "paperUnits": "mm", "margins": [m, m, m, m],
            "plotArea": "layout", "scale": 1, "scaleToFit": false,
        }),
    )?;
    let viewport_scale = place_viewport(s, paper, &name, values)?;
    command(s, "layout.set", json!({ "name": name }))?;
    let block = ensure_block(s, paper)?;
    let ins = crate::cmd::blocks::insert(s, &block, Vec2::ZERO, 1.0, 0.0, values)?;
    s.doc_mut()?.ensure_layer(LAYER);
    s.doc_mut()?.modify_entity(ins, |e| {
        e.common.layer = LAYER.into();
        e.common.color = INK;
        if let EntityKind::Insert(i) = &mut e.kind {
            for a in &mut i.attribs {
                squeeze(a);
            }
        }
    })?;
    // Show the whole sheet, frame and title box at once, with a little room around the paper.
    let (w, h) = paper.size();
    let m = 0.03 * w.max(h);
    command(s, "zoom", json!({ "mode": "window", "p1": [-m, -m], "p2": [w + m, h + m] }))?;
    let mut r = json!({ "handle": ins.hex(), "layout": name, "block": block });
    if let Some(v) = viewport_scale {
        r["viewportScale"] = json!(v);
    }
    Ok(r)
}

/// Narrow a value too long for its cell (a smaller width factor), as a load's label is fitted, so
/// it stays in the cell. Values edited later keep the width factor they were given here.
fn squeeze(a: &mut Attrib) {
    let Some(f) = FIELDS.iter().find(|f| f.tag == a.tag) else { return };
    let room = f.cell[2] - 2.0 * TB_PAD;
    let chars = a.text.value.chars().count() as f64;
    let need = chars * a.text.height * TEXT_CHAR_W;
    if need > room && need.is_finite() && room > 0.0 {
        a.text.width_factor = (room / need).max(1e-3);
    }
}

/// The scale a `SCALE` value states as "1:N" (or "1 : N"), in paper millimetres per drawing unit
/// for a drawing of `per_metre` units per metre; `None` for any other text.
fn stated_scale(value: &str, per_metre: f64) -> Option<f64> {
    let (a, b) = value.split_once(':')?;
    let (a, n) = (a.trim().parse::<f64>().ok()?, b.trim().parse::<f64>().ok()?);
    let s = 1000.0 * a / (n * per_metre);
    (a > 0.0 && n > 0.0 && s.is_finite() && s > 0.0).then_some(s)
}

/// Give the sheet its viewport over the drawing area (inside the frame, above the title box), on
/// the non-plotting viewport layer, showing the model's extents, or at the scale the `SCALE` value
/// states (1:N). A layout that already has a viewport inside that area keeps its viewports as they
/// are; one with a single viewport elsewhere (made for another page) has it moved there; otherwise
/// a viewport is added. Returns the scale the viewport was set to, paper mm per drawing unit.
fn place_viewport(s: &mut Session, paper: Paper, name: &str, values: &Map<String, Value>) -> Result<Option<f64>> {
    let (w, h) = paper.size();
    let gap = 2.0;
    let area = Bounds2::new(Vec2::new(TB_LEFT + gap, TB_MARGIN + TB_HEIGHT + gap), Vec2::new(w - TB_MARGIN - gap, h - TB_MARGIN - gap));
    let d = s.doc()?;
    let l = d.layout(name).ok_or_else(|| bad(CMD, format!("no layout \"{name}\"")))?;
    let vps: Vec<(Handle, Bounds2)> = l
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(v) => {
                let half = Vec2::new(v.width / 2.0, v.height / 2.0);
                Some((e.handle, Bounds2::new(v.center.xy() - half, v.center.xy() + half)))
            }
            _ => None,
        })
        .collect();
    let within =
        |r: &Bounds2| r.min.x >= area.min.x - 1e-6 && r.min.y >= area.min.y - 1e-6 && r.max.x <= area.max.x + 1e-6 && r.max.y <= area.max.y + 1e-6;
    if vps.iter().any(|(_, r)| within(r)) {
        return Ok(None);
    }
    let target = match vps.as_slice() {
        [(h, _)] => *h,
        _ => {
            let r = command(s, "mview", json!({ "layout": name, "p1": [area.min.x, area.min.y], "p2": [area.max.x, area.max.y] }))?;
            r["viewports"]
                .get(0)
                .and_then(Value::as_str)
                .and_then(Handle::parse_hex)
                .ok_or_else(|| EngineError::Other("mview made no viewport".into()))?
        }
    };
    let d = s.doc()?;
    let mut ext = d.extents(&Space::Model);
    if ext.is_empty() {
        ext = Bounds2::new(Vec2::ZERO, Vec2::new(12.0, 9.0));
    }
    let per_metre = cadcraft_doc::lift::metres_scale(d.header.i64("INSUNITS", 0));
    let scale = values.get("SCALE").and_then(Value::as_str).and_then(|v| stated_scale(v, per_metre));
    let (vw, vh) = (area.width(), area.height());
    let view_height = match scale {
        Some(sc) => vh / sc,
        None => (ext.height().max(ext.width() * vh / vw) * 1.02).max(1e-9),
    };
    let centre = if ext.center().is_finite() { ext.center() } else { Vec2::ZERO };
    let d = s.doc_mut()?;
    if d.ensure_layer(VIEWPORT_LAYER)
        && let Some(l) = d.layer_mut(VIEWPORT_LAYER)
    {
        l.plot = false;
    }
    d.modify_entity(target, |e| {
        e.common.layer = VIEWPORT_LAYER.into();
        if let EntityKind::Viewport(v) = &mut e.kind {
            v.center = area.center().to3(0.0);
            v.width = vw;
            v.height = vh;
            v.view_center = centre;
            v.view_height = view_height;
        }
    })?;
    Ok(scale)
}

/// The block definition for `paper`, made when the drawing has none (an existing one, perhaps
/// edited, is kept). Returns its name as the drawing spells it.
fn ensure_block(s: &mut Session, paper: Paper) -> Result<String> {
    let want = format!("{BLOCK_PREFIX}{}", paper.word());
    if let Some(n) = s.doc()?.blocks.keys().find(|k| k.eq_ignore_ascii_case(&want)) {
        return Ok(n.clone());
    }
    let d = s.doc_mut()?;
    d.ensure_layer(LAYER);
    let mut b = Block::new(&want);
    b.description = "Craneye title block".into();
    for (color, kind) in geometry(paper) {
        let common = Common { layer: LAYER.into(), color, linetype: "ByLayer".into(), lineweight: Lineweight::ByLayer, ..Common::default() };
        b.entities.push(Entity { handle: d.new_handle(), common, kind });
    }
    d.blocks.insert(want.clone(), Arc::new(b));
    Ok(want)
}

fn rect(lo: Vec2, hi: Vec2) -> EntityKind {
    let vs = [lo, Vec2::new(hi.x, lo.y), hi, Vec2::new(lo.x, hi.y)];
    EntityKind::LwPolyline(LwPolyline { vertices: vs.map(PolyVertex::new).to_vec(), closed: true, const_width: 0.0, elevation: 0.0, plinegen: false })
}

fn line(a: Vec2, b: Vec2) -> EntityKind {
    EntityKind::Line(Line { a: a.to3(0.0), b: b.to3(0.0) })
}

fn text(at: Vec2, height: f64, value: &str, halign: HAlign, valign: VAlign) -> Text {
    let left = halign == HAlign::Left && valign == VAlign::Baseline;
    Text {
        insert: at.to3(0.0),
        align_pt: if left { None } else { Some(at.to3(0.0)) },
        height,
        value: value.into(),
        rotation: 0.0,
        width_factor: 1.0,
        oblique: 0.0,
        style: "Standard".into(),
        halign,
        valign,
        backwards: false,
        upside_down: false,
    }
}

/// The block's entities with their colours, in millimetres from the paper's lower left.
fn geometry(paper: Paper) -> Vec<(Color, EntityKind)> {
    let (w, h) = paper.size();
    let mut out = Vec::new();
    out.push((INK, rect(Vec2::new(TB_LEFT, TB_MARGIN), Vec2::new(w - TB_MARGIN, h - TB_MARGIN))));
    let o = Vec2::new(w - TB_MARGIN - TB_WIDTH, TB_MARGIN);
    let at = |x: f64, y: f64| Vec2::new(o.x + x, o.y + y);
    out.push((INK, rect(o, at(TB_WIDTH, TB_HEIGHT))));
    // Cell dividers: rows across the box, then the columns within each row.
    for y in [10.0, 20.0, 34.0, 44.0] {
        out.push((INK, line(at(0.0, y), at(TB_WIDTH, y))));
    }
    for (x, y0, y1) in
        [(60.0, 0.0, 10.0), (120.0, 0.0, 10.0), (45.0, 10.0, 20.0), (90.0, 10.0, 20.0), (90.0, 34.0, 44.0), (150.0, 34.0, 44.0), (60.0, 44.0, 60.0)]
    {
        out.push((INK, line(at(x, y0), at(x, y1))));
    }
    // The accent: a band along the top edge, inside the box, so it prints whatever the lineweights.
    let y = TB_HEIGHT - TB_ACCENT / 2.0;
    out.push((
        GREEN,
        EntityKind::LwPolyline(LwPolyline {
            vertices: vec![PolyVertex::new(at(0.0, y)), PolyVertex::new(at(TB_WIDTH, y))],
            closed: false,
            const_width: TB_ACCENT,
            elevation: 0.0,
            plinegen: false,
        }),
    ));
    // The mark and the name.
    let [bx, by, _, bh] = BRAND_CELL;
    let mark_at = at(bx + 3.0, by + (bh - TB_MARK) / 2.0);
    let loops = brand_mark::outlines(mark_at, TB_MARK)
        .into_iter()
        .map(|vs| HatchLoop { vertices: vs.into_iter().map(PolyVertex::new).collect(), outer: true, boundary_flags: None, sources: Vec::new() })
        .collect();
    out.push((
        ORANGE,
        EntityKind::Hatch(Hatch {
            pattern: "SOLID".into(),
            solid: true,
            loops,
            scale: 1.0,
            angle: 0.0,
            associative: false,
            style: 0,
            elevation: 0.0,
            gradient: None,
            origin: Vec2::ZERO,
            background: None,
            pattern_lines: Vec::new(),
        }),
    ));
    let name_at = at(bx + 3.0 + brand_mark::width(TB_MARK) + 3.0, by + bh / 2.0);
    out.push((INK, EntityKind::Text(text(name_at, TB_NAME, "Craneye", HAlign::Left, VAlign::Middle))));
    // Each field: its caption at the cell's top left, its attribute definition along the bottom.
    for f in &FIELDS {
        let [x, y, _, ch] = f.cell;
        let caption = text(at(x + TB_PAD, y + ch - TB_PAD), TB_CAPTION, &text_literal(f.caption), HAlign::Left, VAlign::Top);
        out.push((GREY, EntityKind::Text(caption)));
        let value = text(at(x + TB_PAD, y + 2.0), f.height, "", HAlign::Left, VAlign::Baseline);
        out.push((
            INK,
            EntityKind::AttDef(Attrib {
                tag: f.tag.into(),
                text: value,
                invisible: false,
                constant: false,
                prompt: f.caption.into(),
                props: Default::default(),
                multiline: None,
                modes: Default::default(),
            }),
        ));
    }
    out
}
