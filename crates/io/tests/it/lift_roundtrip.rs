//! A Craneye CAD lift object (a block reference to an anonymous lift block whose parameters are
//! kept on the block) keeps its parameters through a DXF save and reopen, so a crane stays
//! adjustable. Other readers see an ordinary block; when one strips or damages the parameters,
//! the drawing still opens and the object is a plain block that draws as before.

use cadcraft_doc::lift::{CraneType, LiftKind, LiftParams, View};
use cadcraft_doc::{Drawing, EntityKind, Handle};
use cadcraft_geom::Vec3;
use cadcraft_io::{read_dxf, write_dxf};

const LIST: &str = "\n1000\nLIFT\n1002\n{\n";

fn crane() -> LiftParams {
    let mut p = LiftParams::default_for(CraneType::CrawlerLattice, View::Elevation);
    if let LiftKind::Crane(c) = &mut p.kind {
        c.boom.angle_deg = 55.0;
        c.slew_deg = 180.0;
    }
    p.clamped()
}

/// A metric drawing with a crane, and the crane's reference.
fn drawing() -> (Drawing, Handle) {
    let mut d = Drawing::new_metric();
    let h = d.place_lift(crane(), Vec3::new(12_000.0, 3_000.0, 0.0), 0.3);
    (d, h)
}

/// The only block reference in model space.
fn reference(d: &Drawing) -> Handle {
    let mut it = d.model.iter().filter(|e| matches!(e.kind, EntityKind::Insert(_)));
    let h = it.next().unwrap().handle;
    assert!(it.next().is_none());
    h
}

/// The number of entities in the block a reference refers to.
fn drawn(d: &Drawing, h: Handle) -> usize {
    let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!("not a block reference") };
    d.block(&i.block).unwrap().entities.len()
}

/// `text` with the body of the LIFT list replaced by `body`.
fn with_body(text: &str, body: &str) -> String {
    let start = text.find(LIST).unwrap() + LIST.len();
    let end = start + text[start..].find("1002\n}\n").unwrap();
    format!("{}{}{}", &text[..start], body, &text[end..])
}

/// JSON as `1000` strings of at most 200 characters.
fn body_of(json: &str) -> String {
    json.chars().collect::<Vec<_>>().chunks(200).map(|c| format!("1000\n{}\n", c.iter().collect::<String>())).collect()
}

fn lift_notes(d: &Drawing) -> Vec<&String> {
    d.read_notes.iter().filter(|n| n.to_ascii_lowercase().contains("lift")).collect()
}

#[test]
fn dxf_round_trip_keeps_params() {
    let (d, h) = drawing();
    let n = drawn(&d, h);
    let text = write_dxf(&d).replace("\r\n", "\n");
    // Kept as CADCraft xdata on the block record, beside where an array keeps its own.
    assert!(text.contains(&format!("\n1001\nCADCRAFT{LIST}")), "lift xdata missing");
    let back = read_dxf(text.as_bytes()).unwrap();
    let r = reference(&back);
    assert_eq!(back.lift_of(r), Some(&crane()));
    assert_eq!(drawn(&back, r), n);
    assert!(lift_notes(&back).is_empty(), "{:?}", back.read_notes);
    // Still adjustable after reopening, and a second round trip keeps the edit.
    let mut back = back;
    let mut longer = crane();
    if let LiftKind::Crane(c) = &mut longer.kind {
        c.boom.length_m += 6.0;
    }
    back.set_lift(r, longer.clone()).unwrap();
    let again = read_dxf(write_dxf(&back).as_bytes()).unwrap();
    assert_eq!(again.lift_of(reference(&again)), Some(&longer.clamped()));

    // Parameters a file holds out of range are read clamped.
    let mut wild = crane();
    if let LiftKind::Crane(c) = &mut wild.kind {
        c.boom.angle_deg = 400.0;
    }
    let edited = with_body(&text, &body_of(&serde_json::to_string(&wild).unwrap()));
    let back = read_dxf(edited.as_bytes()).unwrap();
    assert_eq!(back.lift_of(reference(&back)), Some(&wild.clamped()));
}

#[test]
fn dxf_with_params_stripped_opens_as_plain_block() {
    let (d, h) = drawing();
    let n = drawn(&d, h);
    let text = write_dxf(&d).replace("\r\n", "\n");
    // Another program dropped CADCraft's xdata from the block record.
    let at = text.find(&format!("\n1001\nCADCRAFT{LIST}")).expect("lift xdata missing");
    let end = at + text[at..].find("1002\n}\n").unwrap() + "1002\n}\n".len();
    let stripped = format!("{}\n{}", &text[..at], &text[end..]);
    assert!(!stripped.contains(LIST));
    let back = read_dxf(stripped.as_bytes()).unwrap();
    let r = reference(&back);
    assert!(back.lift_of(r).is_none());
    // It still draws: the block's geometry is all there.
    assert_eq!(drawn(&back, r), n);
    // Nothing was damaged, so nothing to tell.
    assert!(lift_notes(&back).is_empty(), "{:?}", back.read_notes);
    let mut back = back;
    assert!(back.set_lift(r, crane()).is_err());
}

#[test]
fn dxf_with_corrupt_params_opens_as_plain_block_with_warning() {
    let (d, h) = drawing();
    let n = drawn(&d, h);
    let text = write_dxf(&d).replace("\r\n", "\n");
    let good = serde_json::to_string(&crane()).unwrap();
    let cut = &good[..good.len() / 2];
    for bad in [
        body_of(cut),
        "1000\nnot json at all\n".to_string(),
        body_of(&good.replacen("\"version\":1", "\"version\":2", 1)),
        body_of(&good.replacen("\"version\":1,", "", 1)),
        body_of("{\"version\":1,\"view\":\"elevation\"}"),
        body_of(&good.replacen("\"version\":1", "\"version\":1e999", 1)),
        body_of("[]"),
        String::new(),
    ] {
        let hostile = with_body(&text, &bad);
        let back = read_dxf(hostile.as_bytes()).unwrap_or_else(|e| panic!("{bad}: {e}"));
        let r = reference(&back);
        assert!(back.lift_of(r).is_none(), "{bad}");
        assert_eq!(drawn(&back, r), n, "{bad}");
        assert_eq!(lift_notes(&back).len(), 1, "{bad}: {:?}", back.read_notes);
    }
}

const GEOM: &str = "\n1000\nLIFTGEOM\n1002\n{\n";

/// The body of the list opened by `head` in `text` (up to its `1002 }`).
fn body(text: &str, head: &str) -> String {
    let start = text.find(head).unwrap_or_else(|| panic!("no {head:?} list")) + head.len();
    let end = start + text[start..].find("1002\n}\n").unwrap();
    text[start..end].to_string()
}

/// `text` with the body of the list opened by `head` replaced by `with`.
fn replace_body(text: &str, head: &str, with: &str) -> String {
    let start = text.find(head).unwrap() + head.len();
    let end = start + text[start..].find("1002\n}\n").unwrap();
    format!("{}{}{}", &text[..start], with, &text[end..])
}

/// The crane's drawing with its lift block's entities edited in memory.
fn edited(edit: fn(&mut cadcraft_doc::EntityStore)) -> (Drawing, usize) {
    let (mut d, h) = drawing();
    let EntityKind::Insert(i) = &d.entity(h).unwrap().kind else { panic!() };
    let name = i.block.clone();
    let mut b = (**d.block(&name).unwrap()).clone();
    edit(&mut b.entities);
    let n = b.entities.len();
    d.blocks.insert(name, std::sync::Arc::new(b));
    (d, n)
}

type Edit = fn(&mut cadcraft_doc::EntityStore);

fn drop_first(st: &mut cadcraft_doc::EntityStore) {
    let h = st.iter().next().unwrap().handle;
    st.remove(h);
}

#[test]
fn dxf_with_edited_geometry_opens_as_plain_block_with_warning() {
    // Another program changed the lift block's geometry after CADCraft saved it, keeping
    // CADCraft's xdata: the saved fingerprint no longer matches, so the edit is kept and the
    // object opens as a plain block (a later parameter edit would otherwise silently throw that
    // geometry away).
    let edits: [(&str, Edit); 3] = [
        ("an entity removed", drop_first),
        ("an entity added", |st| {
            let e = (**st.iter().next().unwrap()).clone();
            st.push(cadcraft_doc::Entity { handle: Handle(0xFFFF_0000), ..e });
        }),
        ("a line turned into a circle", |st| {
            let h = st.iter().find(|e| matches!(e.kind, EntityKind::Line(_))).unwrap().handle;
            st.modify(h, |e| e.kind = EntityKind::Circle(cadcraft_doc::Circle { center: Vec3::ZERO, radius: 1.0 }));
        }),
    ];
    let saved = write_dxf(&drawing().0).replace("\r\n", "\n");
    for (what, edit) in edits {
        let (d, n) = edited(edit);
        // The edited geometry with the fingerprint CADCraft wrote for the geometry it saved.
        let text = replace_body(&write_dxf(&d).replace("\r\n", "\n"), GEOM, &body(&saved, GEOM));
        assert!(text.contains(LIST), "{what}: lift xdata missing");
        let back = read_dxf(text.as_bytes()).unwrap();
        let r = reference(&back);
        assert!(back.lift_of(r).is_none(), "{what}");
        assert_eq!(drawn(&back, r), n, "{what}: the edited geometry was not kept");
        assert_eq!(lift_notes(&back).len(), 1, "{what}: {:?}", back.read_notes);
    }
    // The geometry as saved still reads as a lift object.
    let back = read_dxf(saved.as_bytes()).unwrap();
    assert!(back.lift_of(reference(&back)).is_some());
}

#[test]
fn lift_saved_by_an_older_recipe_stays_adjustable() {
    // A crane saved by a build whose recipe drew it differently: its geometry is not what this
    // build's recipe draws, but it is exactly what was saved, so it is still a lift object, keeps
    // the file's geometry, and the next edit redraws it with this build's recipe.
    let (d, n) = edited(drop_first);
    let text = write_dxf(&d).replace("\r\n", "\n");
    let back = read_dxf(text.as_bytes()).unwrap();
    let r = reference(&back);
    assert_eq!(back.lift_of(r), Some(&crane()));
    assert_eq!(drawn(&back, r), n, "the file's geometry was not kept");
    assert!(lift_notes(&back).is_empty(), "{:?}", back.read_notes);
    let mut back = back;
    back.set_lift(r, crane()).unwrap();
    assert_eq!(drawn(&back, r), n + 1, "the edit did not redraw with this build's recipe");
    assert_eq!(back.lift_of(r), Some(&crane()));
}

#[test]
fn lift_record_without_a_fingerprint_is_accepted() {
    // Written before fingerprints existed, or by a tool that kept only the parameters: the
    // parameters are trusted without a geometry check, even over geometry this build would not
    // draw.
    let (d, h) = drawing();
    let n = drawn(&d, h);
    let saved = write_dxf(&d).replace("\r\n", "\n");
    let at = saved.find(GEOM).expect("no fingerprint written");
    let end = at + saved[at..].find("1002\n}\n").unwrap() + "1002\n}\n".len();
    let bare = format!("{}\n{}", &saved[..at], &saved[end..]);
    assert!(bare.contains(LIST) && !bare.contains("LIFTGEOM"));
    let back = read_dxf(bare.as_bytes()).unwrap();
    let r = reference(&back);
    assert_eq!(back.lift_of(r), Some(&crane()));
    assert_eq!(drawn(&back, r), n);
    assert!(lift_notes(&back).is_empty(), "{:?}", back.read_notes);
    // The same without a fingerprint over edited geometry: still accepted.
    let (d, n) = edited(drop_first);
    let text = write_dxf(&d).replace("\r\n", "\n");
    let at = text.find(GEOM).unwrap();
    let end = at + text[at..].find("1002\n}\n").unwrap() + "1002\n}\n".len();
    let back = read_dxf(format!("{}\n{}", &text[..at], &text[end..]).as_bytes()).unwrap();
    let r = reference(&back);
    assert_eq!(back.lift_of(r), Some(&crane()));
    assert_eq!(drawn(&back, r), n);
}
