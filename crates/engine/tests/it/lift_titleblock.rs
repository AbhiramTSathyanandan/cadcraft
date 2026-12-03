//! Craneye title block (`lift.titleblock`): an ISO 5457 frame and a 180 mm title box with the
//! Craneye mark, built as an ordinary block with attributes on an A3 or A1 layout that has a page
//! setup and one viewport. Every field is empty until someone types it, and the existing
//! attribute editor (`attedit`) edits it.

use cadcraft_engine::Session;
use cadcraft_engine::cmd::file::{IoHooks, set_io, set_write_as};
use cadcraft_engine::doc::color::{Color, Rgb};
use cadcraft_engine::doc::{Block, EntityKind, Handle, Insert, Space};
use cadcraft_engine::geom::Vec2;
use cadcraft_engine::render::sheet;
use serde_json::{Value, json};

const TAGS: [&str; 11] = ["PROJECT", "CLIENT", "TITLE", "DRAWING_NO", "REVISION", "SCALE", "SHEET", "DATE", "DRAWN_BY", "CHECKED_BY", "APPROVED_BY"];
const CAPTIONS: [&str; 11] =
    ["Project", "Client", "Title", "Drawing no.", "Revision", "Scale", "Sheet", "Date", "Drawn by", "Checked by", "Approved by"];

fn titleblock(s: &mut Session, p: Value) -> Value {
    s.execute("lift.titleblock", &p).unwrap_or_else(|e| panic!("{p}: {e}"))
}

fn handle(r: &Value) -> Handle {
    r["handle"].as_str().and_then(Handle::parse_hex).unwrap_or_else(|| panic!("no handle in {r}"))
}

fn insert(s: &Session, h: Handle) -> Insert {
    match &s.doc().unwrap().entity(h).expect("the title block").kind {
        EntityKind::Insert(i) => i.clone(),
        k => panic!("not a block reference: {k:?}"),
    }
}

fn block(s: &Session, name: &str) -> Block {
    (**s.doc().unwrap().block(name).unwrap_or_else(|| panic!("no block {name}"))).clone()
}

fn attribute(s: &Session, h: Handle, tag: &str) -> String {
    insert(s, h).attribs.iter().find(|a| a.tag == tag).map(|a| a.text.value.clone()).unwrap_or_else(|| panic!("no {tag}"))
}

/// The closed polylines of a block with their bounds.
fn rects(b: &Block) -> Vec<(Vec2, Vec2)> {
    b.entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::LwPolyline(p) if p.closed => {
                let (mut lo, mut hi) = (Vec2::new(f64::MAX, f64::MAX), Vec2::new(f64::MIN, f64::MIN));
                for v in &p.vertices {
                    lo = Vec2::new(lo.x.min(v.p.x), lo.y.min(v.p.y));
                    hi = Vec2::new(hi.x.max(v.p.x), hi.y.max(v.p.y));
                }
                Some((lo, hi))
            }
            _ => None,
        })
        .collect()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// Every point an entity of the block puts down (vertices, line ends, text and hatch points).
fn points(b: &Block) -> Vec<Vec2> {
    let mut out = Vec::new();
    for e in b.entities.iter() {
        match &e.kind {
            EntityKind::LwPolyline(p) => out.extend(p.vertices.iter().map(|v| v.p)),
            EntityKind::Line(l) => out.extend([l.a.xy(), l.b.xy()]),
            EntityKind::Text(t) => out.push(t.insert.xy()),
            EntityKind::AttDef(a) => out.push(a.text.insert.xy()),
            EntityKind::Hatch(h) => out.extend(h.loops.iter().flat_map(|l| l.vertices.iter().map(|v| v.p))),
            k => panic!("unexpected {k:?} in the title block"),
        }
    }
    out
}

#[test]
fn title_block_fits_the_paper() {
    for (paper, w, h) in [("A3", 420.0, 297.0), ("A1", 841.0, 594.0)] {
        let mut s = Session::new();
        let r = titleblock(&mut s, json!({"paper": paper}));
        let layout = r["layout"].as_str().unwrap().to_string();
        assert_eq!(layout, format!("Lift plan {paper}"));
        assert_eq!(r["block"], format!("CRANEYE_TITLE_{paper}"));
        let sh = sheet(s.doc().unwrap(), &layout).unwrap();
        assert!(near(sh.size.x, w) && near(sh.size.y, h), "{paper}: the sheet is {:?}", sh.size);
        assert!(near(sh.unit_mm, 1.0), "paper units are millimetres");
        let ins = insert(&s, handle(&r));
        assert!(ins.insert.xy().len() < 1e-9 && near(ins.scale.x, 1.0) && near(ins.scale.y, 1.0) && near(ins.rotation, 0.0));
        let b = block(&s, &format!("CRANEYE_TITLE_{paper}"));
        assert!(b.base.xy().len() < 1e-9, "the base point is the paper's lower left");
        // The frame is the largest rectangle: ISO 5457 margins, 20 mm left and 10 mm elsewhere.
        let rs = rects(&b);
        let frame = *rs.iter().max_by(|a, b| ((a.1 - a.0).x * (a.1 - a.0).y).total_cmp(&((b.1 - b.0).x * (b.1 - b.0).y))).unwrap();
        assert!(near(frame.0.x, 20.0) && near(frame.0.y, 10.0) && near(frame.1.x, w - 10.0) && near(frame.1.y, h - 10.0), "{paper}: frame {frame:?}");
        // The title box: 180 mm wide, at the frame's lower right.
        let tbox = rs.iter().find(|r| near((r.1 - r.0).x, 180.0)).unwrap_or_else(|| panic!("{paper}: no 180 mm title box in {rs:?}"));
        assert!(near(tbox.1.x, frame.1.x) && near(tbox.0.y, frame.0.y), "{paper}: the title box {tbox:?} is not at the lower right");
        assert!(tbox.1.y < frame.1.y && tbox.0.x > frame.0.x);
        for p in points(&b) {
            assert!(
                p.x >= frame.0.x - 1e-6 && p.x <= frame.1.x + 1e-6 && p.y >= frame.0.y - 1e-6 && p.y <= frame.1.y + 1e-6,
                "{paper}: {p:?} outside the frame"
            );
        }
        // Everything but the frame sits in the title box.
        for p in points(&b).into_iter().filter(|p| p.y < tbox.1.y + 1e-6 && p.x > tbox.0.x - 1e-6) {
            assert!(p.x <= tbox.1.x + 1e-6 && p.y >= tbox.0.y - 1e-6);
        }
        assert!(b.entities.iter().all(|e| e.common.layer == "LIFT-TITLE"), "not on LIFT-TITLE");
        assert_eq!(s.doc().unwrap().entity(handle(&r)).unwrap().common.layer, "LIFT-TITLE");
    }
}

#[test]
fn the_sheet_layout_is_made_with_page_setup_and_a_viewport() {
    let mut s = Session::new();
    s.execute("line", &json!({"points": [[-5000, -2000], [60000, 25000]]})).unwrap();
    let r = titleblock(&mut s, json!({}));
    let layout = r["layout"].as_str().unwrap().to_string();
    assert_eq!(layout, "Lift plan A3");
    assert_eq!(s.layout_space(), Space::Paper(layout.clone()), "the sheet is made current");
    let d = s.doc().unwrap();
    let l = d.layout(&layout).unwrap();
    assert!(l.page.paper.contains("A3") && l.page.landscape, "{:?}", l.page);
    let sh = sheet(d, &layout).unwrap();
    let vps: Vec<_> = l
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(v) => Some(v.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(vps.len(), 1, "one viewport");
    let v = &vps[0];
    let (lo, hi) =
        (Vec2::new(v.center.x - v.width / 2.0, v.center.y - v.height / 2.0), Vec2::new(v.center.x + v.width / 2.0, v.center.y + v.height / 2.0));
    assert!(
        lo.x >= 20.0 - 1e-6 && lo.y >= 10.0 - 1e-6 && hi.x <= sh.size.x - 10.0 + 1e-6 && hi.y <= sh.size.y - 10.0 + 1e-6,
        "viewport {lo:?}..{hi:?} not inside the frame"
    );
    assert!(v.width > 300.0 && v.height > 150.0, "the viewport fills the drawing area: {} x {}", v.width, v.height);
    // Its view contains the model extents.
    let half = Vec2::new(v.view_height * v.width / v.height / 2.0, v.view_height / 2.0);
    let (vlo, vhi) = (v.view_center - half, v.view_center + half);
    assert!(vlo.x <= -5000.0 && vlo.y <= -2000.0 && vhi.x >= 60000.0 && vhi.y >= 25000.0, "the view {vlo:?}..{vhi:?} misses the model");
    // The title block is drawn on that layout.
    assert!(l.entities.iter().any(|e| e.handle == handle(&r)));
}

#[test]
fn title_block_on_the_current_layout_and_a_named_one() {
    let mut s = Session::new();
    s.execute("layout.new", &json!({"name": "Sheet 7"})).unwrap();
    s.execute("layout.set", &json!({"name": "Sheet 7"})).unwrap();
    let r = titleblock(&mut s, json!({"paper": "A1"}));
    assert_eq!(r["layout"], "Sheet 7", "the current layout is used");
    let sh = sheet(s.doc().unwrap(), "Sheet 7").unwrap();
    assert!(near(sh.size.x, 841.0) && near(sh.size.y, 594.0), "its page setup is set to A1 landscape: {:?}", sh.size);
    let vps = s.doc().unwrap().layout("Sheet 7").unwrap().entities.iter().filter(|e| matches!(e.kind, EntityKind::Viewport(_))).count();
    assert_eq!(vps, 1, "a layout that already has a viewport keeps it and gets no second one");
    s.execute("layout.set", &json!({"name": "Model"})).unwrap();
    let r = titleblock(&mut s, json!({"layout": "Site sheet"}));
    assert_eq!(r["layout"], "Site sheet", "a named layout is used or made");
    assert!(s.doc().unwrap().layout("Site sheet").is_some());
}

#[test]
fn title_block_attributes_are_editable_with_the_existing_attribute_editor() {
    let mut s = Session::new();
    let h = handle(&titleblock(&mut s, json!({})));
    let tags: Vec<String> = insert(&s, h).attribs.iter().map(|a| a.tag.clone()).collect();
    assert_eq!(tags, TAGS.to_vec(), "the eleven fields in order");
    // The prompts the Attribute Editor shows are the captions.
    let b = block(&s, "CRANEYE_TITLE_A3");
    let prompts: Vec<String> = b
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::AttDef(a) => Some(a.prompt.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(prompts, CAPTIONS.to_vec());
    let r = s.execute("attedit", &json!({"handle": h.hex(), "values": {"PROJECT": "Pier 4", "drawn_by": "x"}})).unwrap();
    assert_eq!(r["changed"], 2, "{r}");
    for tag in TAGS {
        let want = match tag {
            "PROJECT" => "Pier 4",
            "DRAWN_BY" => "x",
            _ => "",
        };
        assert_eq!(attribute(&s, h, tag), want, "{tag}");
    }
    s.undo().unwrap();
    assert!(TAGS.iter().all(|t| attribute(&s, h, t).is_empty()), "one undo puts both back");
    // `values` fill them at insert, through INSERT's own attribute values.
    let mut s = Session::new();
    let h = handle(&titleblock(&mut s, json!({"values": {"title": "Lift of the pump skid", "REVISION": "A"}})));
    assert_eq!(attribute(&s, h, "TITLE"), "Lift of the pump skid");
    assert_eq!(attribute(&s, h, "REVISION"), "A");
    assert_eq!(attribute(&s, h, "PROJECT"), "");
}

#[test]
fn no_personal_names_in_the_title_block() {
    for paper in ["A3", "A1"] {
        let mut s = Session::new();
        let h = handle(&titleblock(&mut s, json!({"paper": paper})));
        let b = block(&s, &format!("CRANEYE_TITLE_{paper}"));
        let mut captions = Vec::new();
        for e in b.entities.iter() {
            match &e.kind {
                EntityKind::AttDef(a) => assert_eq!(a.text.value, "", "{}: a default value", a.tag),
                EntityKind::Text(t) => captions.push(t.value.clone()),
                _ => {}
            }
        }
        for c in &captions {
            assert!(CAPTIONS.contains(&c.as_str()) || c == "Craneye", "{paper}: fixed text {c:?} is not a caption");
        }
        for c in CAPTIONS {
            assert!(captions.iter().any(|t| t == c), "{paper}: no caption {c}");
        }
        assert!(insert(&s, h).attribs.iter().all(|a| a.text.value.is_empty()), "{paper}: a filled field");
    }
}

#[test]
fn mark_is_brand_orange_and_the_name_is_one_word() {
    let mut s = Session::new();
    titleblock(&mut s, json!({}));
    let b = block(&s, "CRANEYE_TITLE_A3");
    let orange = Color::True(Rgb(0xFF, 0x55, 0x00));
    let marks: Vec<_> = b
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Hatch(h) => Some((h.clone(), e.common.color)),
            _ => None,
        })
        .collect();
    assert_eq!(marks.len(), 1, "one hatch: the mark");
    let (mark, colour) = &marks[0];
    assert!(mark.solid && colour == &orange, "the mark is a SOLID hatch in #FF5500: {colour:?}");
    assert_eq!(mark.loops.len(), 3, "the three outlines of the hexagon C");
    let ys: Vec<f64> = mark.loops.iter().flat_map(|l| l.vertices.iter().map(|v| v.p.y)).collect();
    let tall = ys.iter().copied().fold(f64::MIN, f64::max) - ys.iter().copied().fold(f64::MAX, f64::min);
    assert!(near(tall, 12.0), "the mark is 12 mm tall: {tall}");
    // Orange is only on the mark.
    assert!(b.entities.iter().filter(|e| !matches!(e.kind, EntityKind::Hatch(_))).all(|e| e.common.color != orange));
    let name: Vec<_> = b.entities.iter().filter(|e| matches!(&e.kind, EntityKind::Text(t) if t.value == "Craneye")).collect();
    assert_eq!(name.len(), 1, "the word Craneye beside the mark");
    assert_eq!(name[0].common.color, Color::True(Rgb(0x0D, 0x12, 0x14)));
    let green = Color::True(Rgb(0x0D, 0x50, 0x65));
    assert_eq!(b.entities.iter().filter(|e| e.common.color == green).count(), 1, "one accent line in #0D5065");
    for e in b.entities.iter() {
        assert!(matches!(e.common.color, Color::True(_)), "{:?} is not a true colour, so it may not print as drawn", e.common.color);
        let text = match &e.kind {
            EntityKind::Text(t) => t.value.clone(),
            EntityKind::AttDef(a) => format!("{} {}", a.prompt, a.text.value),
            _ => String::new(),
        };
        assert!(!text.to_ascii_lowercase().contains("crane eye"), "{text}");
    }
}

#[test]
fn a_second_title_block_on_a_layout_is_refused() {
    let mut s = Session::new();
    let first = handle(&titleblock(&mut s, json!({})));
    s.execute("attedit", &json!({"handle": first.hex(), "values": {"PROJECT": "Pier 4"}})).unwrap();
    for p in [json!({}), json!({"paper": "A1"}), json!({"layout": "Lift plan A3"})] {
        let e = s.execute("lift.titleblock", &p).expect_err("a second title block");
        assert!(e.to_string().contains(&first.hex()), "the refusal names the first: {e}");
    }
    s.execute("layout.set", &json!({"name": "Model"})).unwrap();
    let e = s.execute("lift.titleblock", &json!({})).expect_err("Lift plan A3 already has one");
    assert!(e.to_string().contains(&first.hex()), "{e}");
    assert_eq!(attribute(&s, first, "PROJECT"), "Pier 4", "the typed value is kept");
    // The block definition is made once per drawing.
    titleblock(&mut s, json!({"layout": "Second sheet"}));
    let n = s.doc().unwrap().blocks.keys().filter(|k| k.to_ascii_uppercase().starts_with("CRANEYE_TITLE")).count();
    assert_eq!(n, 1);
}

fn real_io() {
    set_io(IoHooks {
        read: |b, name| cadcraft_io::read(b, name).map_err(|e| e.to_string()),
        write: |d, name| cadcraft_io::write(d, name).map_err(|e| e.to_string()),
        plot: Some(|d, space, opts| cadcraft_io::plotter::plot(d, space, opts).map_err(|e| e.to_string())),
    });
    set_write_as(|d, name, o| {
        cadcraft_io::write_with(d, name, &cadcraft_io::SaveOptions { version: o.version, binary: o.binary }).map_err(|e| e.to_string())
    });
}

#[test]
fn title_block_survives_dxf_round_trip() {
    let mut s = Session::new();
    let h = handle(&titleblock(&mut s, json!({"values": {"PROJECT": "Pier 4", "DATE": "2026-12-03"}})));
    let before = insert(&s, h).attribs.iter().map(|a| (a.tag.clone(), a.text.value.clone())).collect::<Vec<_>>();
    let colours = |s: &Session| block(s, "CRANEYE_TITLE_A3").entities.iter().map(|e| e.common.color).collect::<Vec<_>>();
    let c0 = colours(&s);
    real_io();
    let data = s.execute("document.bytes", &json!({"format": "dxf"})).unwrap()["data"].as_str().unwrap().to_string();
    s.execute("open", &json!({"data": data, "name": "sheet.dxf"})).unwrap();
    let d = s.doc().unwrap();
    let l = d.layout("Lift plan A3").expect("the sheet layout");
    let ins = l
        .entities
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Insert(i) if i.block.eq_ignore_ascii_case("CRANEYE_TITLE_A3") => Some(i.clone()),
            _ => None,
        })
        .expect("the title block");
    let after = ins.attribs.iter().map(|a| (a.tag.clone(), a.text.value.clone())).collect::<Vec<_>>();
    assert_eq!(after, before);
    assert_eq!(colours(&s), c0, "true colours");
    assert!(l.page.paper.contains("A3") && l.page.landscape);
}

fn no_panic(s: &mut Session, p: &Value) {
    if let Err(e @ cadcraft_engine::EngineError::Internal(..)) = s.execute("lift.titleblock", p) {
        panic!("lift.titleblock panicked: {e}\n  on {p}")
    }
}

#[test]
fn hostile_titleblock_params_never_panic() {
    let mut s = Session::new();
    for p in [
        json!({"paper": "A0"}),
        json!({"paper": 42}),
        json!({"paper": null, "layout": 7}),
        json!({"values": [1, 2]}),
        json!({"values": "PROJECT"}),
        json!({"values": {"PROJECT": 4}}),
        json!({"values": {"NOT_A_FIELD": "x"}}),
        json!({"layout": "Model"}),
        json!({"layout": ""}),
        json!({"layout": "a\u{0}b"}),
        json!(null),
        json!([]),
    ] {
        no_panic(&mut s, &p);
        assert!(s.execute("lift.titleblock", &p).is_err(), "{p} was accepted");
    }
    let long = "x".repeat(70_000);
    let e = s.execute("lift.titleblock", &json!({"values": {"PROJECT": long}})).expect_err("a 70,000-character value");
    assert!(e.to_string().contains("65536"), "{e}");
    assert!(s.doc().unwrap().layouts.iter().all(|l| !l.name.starts_with("Lift plan")), "a refused call leaves no sheet behind");
    // Control characters in a value become spaces.
    let h = handle(&titleblock(&mut s, json!({"values": {"TITLE": "a\nb\tc"}})));
    assert_eq!(attribute(&s, h, "TITLE"), "a b c");
}

/// The viewports of a layout as (lower left, upper right, view centre, view height, width, height).
fn viewports(s: &Session, layout: &str) -> Vec<(Vec2, Vec2, Vec2, f64, f64, f64)> {
    s.doc()
        .unwrap()
        .layout(layout)
        .unwrap()
        .entities
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Viewport(v) => {
                let half = Vec2::new(v.width / 2.0, v.height / 2.0);
                Some((v.center.xy() - half, v.center.xy() + half, v.view_center, v.view_height, v.width, v.height))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_viewport_made_for_another_page_is_moved_into_the_drawing_area() {
    let mut s = Session::new();
    s.execute("line", &json!({"points": [[-5000, -2000], [60000, 25000]]})).unwrap();
    // A layout made with its own viewport, for the page it had before the title block.
    s.execute("layout.new", &json!({"name": "Sheet 7"})).unwrap();
    s.execute("layout.set", &json!({"name": "Sheet 7"})).unwrap();
    let r = titleblock(&mut s, json!({"paper": "A1"}));
    let b = block(&s, "CRANEYE_TITLE_A1");
    let tbox = rects(&b).into_iter().find(|r| near((r.1 - r.0).x, 180.0)).unwrap();
    let vps = viewports(&s, "Sheet 7");
    assert_eq!(vps.len(), 1, "the layout's viewport is reused, not doubled");
    let (lo, hi, c, vh, w, h) = vps[0];
    assert!(lo.x >= 20.0 && lo.y >= tbox.1.y && hi.x <= 841.0 - 10.0 && hi.y <= 594.0 - 10.0, "{lo:?}..{hi:?} is not in the drawing area ({r})");
    assert!(w > 700.0 && h > 400.0, "the viewport fills the drawing area: {w} x {h}");
    let half = Vec2::new(vh * w / h / 2.0, vh / 2.0);
    assert!(c.x - half.x <= -5000.0 && c.y - half.y <= -2000.0 && c.x + half.x >= 60000.0 && c.y + half.y >= 25000.0, "the view misses the model");
}

#[test]
fn a_one_to_n_scale_value_sets_the_viewport_scale() {
    for (insunits, per_metre) in [(4, 1000.0), (6, 1.0)] {
        let mut s = Session::new();
        s.execute("setvar", &json!({"name": "INSUNITS", "value": insunits})).unwrap();
        s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
        let r = titleblock(&mut s, json!({"values": {"SCALE": "1:200"}}));
        let (_, _, _, vh, _, h) = viewports(&s, "Lift plan A3")[0];
        // 1:200 — a paper millimetre is 200 real millimetres.
        let want = 1000.0 / (200.0 * per_metre);
        assert!((h / vh - want).abs() < 1e-9 * want, "INSUNITS {insunits}: viewport scale {} is not 1:200 ({want})", h / vh);
        assert!((r["viewportScale"].as_f64().unwrap() - want).abs() < 1e-9 * want);
        // Any other text leaves the viewport showing the model's extents.
        let mut s = Session::new();
        s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
        let r = titleblock(&mut s, json!({"values": {"SCALE": "NTS"}}));
        assert!(r.get("viewportScale").is_none());
    }
}

#[test]
fn values_are_stored_as_typed() {
    let mut s = Session::new();
    let typed = r"%%c 100% C:\x \U+00B0";
    let h = handle(&titleblock(&mut s, json!({"values": {"PROJECT": typed}})));
    assert_eq!(attribute(&s, h, "PROJECT"), typed, "a title block value is an ordinary attribute value");
}

#[test]
fn a_long_value_is_narrowed_to_its_cell() {
    let mut s = Session::new();
    let long = "Lift of the forty-tonne pump skid over the existing pipe rack at Pier 4, east side";
    let h = handle(&titleblock(&mut s, json!({"values": {"TITLE": long, "REVISION": "A"}})));
    let ins = insert(&s, h);
    let t = &ins.attribs.iter().find(|a| a.tag == "TITLE").unwrap().text;
    let width = long.chars().count() as f64 * t.height * cadcraft_engine::doc::lift::TEXT_CHAR_W * t.width_factor;
    assert!(t.width_factor < 1.0 && width <= 180.0, "the title runs {width} mm in a 180 mm cell");
    let r = &ins.attribs.iter().find(|a| a.tag == "REVISION").unwrap().text;
    assert_eq!(r.width_factor, 1.0, "a value that fits keeps its width");
}

#[test]
fn a_title_block_is_one_undo_step() {
    let mut s = Session::new();
    s.execute("line", &json!({"points": [[0, 0], [10, 0]]})).unwrap();
    let before = (s.doc().unwrap().layouts.len(), s.doc().unwrap().blocks.len(), s.layout_space());
    titleblock(&mut s, json!({"values": {"PROJECT": "Pier 4"}}));
    s.undo().unwrap();
    let after = (s.doc().unwrap().layouts.len(), s.doc().unwrap().blocks.len(), s.layout_space());
    assert_eq!(after, before, "one undo takes back the sheet, its block and the switch to it");
    assert!(s.doc().unwrap().layout("Lift plan A3").is_none());
}

#[test]
fn the_sheet_is_shown_whole() {
    let mut s = Session::new();
    s.execute("line", &json!({"points": [[0, 0], [50000, 20000]]})).unwrap();
    s.execute("zoom", &json!({"mode": "extents"})).unwrap();
    titleblock(&mut s, json!({}));
    let v = s.execute("view.get", &json!({})).unwrap();
    let (cx, cy, h) = (v["center"][0].as_f64().unwrap(), v["center"][1].as_f64().unwrap(), v["height"].as_f64().unwrap());
    let aspect = v["viewportPx"][0].as_f64().unwrap_or(1.0) / v["viewportPx"][1].as_f64().unwrap_or(1.0).max(1.0);
    let w = h * aspect;
    // The whole sheet (420 x 297 mm) is in view, and fills it (not a speck in it).
    assert!(
        cx - w / 2.0 <= 0.0 && cx + w / 2.0 >= 420.0 && cy - h / 2.0 <= 0.0 && cy + h / 2.0 >= 297.0,
        "the view ({cx}, {cy}) {w} x {h} misses the sheet"
    );
    assert!(h < 297.0 * 2.0 || w < 420.0 * 2.0, "the sheet is small in the view: {w} x {h}");
}
