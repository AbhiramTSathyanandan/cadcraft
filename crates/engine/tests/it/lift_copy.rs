//! Craneye CAD lift objects: COPY (and the other commands that copy through the same path) gives
//! a copied crane a block of its own, so editing one copy never changes another; UNDO takes the
//! copy back in one step.

use cadcraft_engine::Session;
use cadcraft_engine::doc::lift::{CraneType, LiftKind, LiftParams, View};
use cadcraft_engine::doc::{EntityKind, Handle};
use cadcraft_engine::geom::Vec3;
use serde_json::json;

fn block_of(s: &Session, h: Handle) -> String {
    match &s.doc().unwrap().entity(h).unwrap().kind {
        EntityKind::Insert(i) => i.block.clone(),
        k => panic!("not a block reference: {k:?}"),
    }
}

#[test]
fn copy_command_gives_a_lift_object_its_own_block() {
    let mut s = Session::new();
    let crane = LiftParams::default_for(CraneType::AllTerrain, View::Elevation).clamped();
    let a = s.doc_mut().unwrap().place_lift(crane.clone(), Vec3::ZERO, 0.0);
    s.execute("copy", &json!({"handles": [a.hex()], "delta": [50_000, 0]})).unwrap();
    let b = s.doc().unwrap().model.iter().map(|e| e.handle).find(|h| *h != a).expect("a copy");
    assert_ne!(block_of(&s, a), block_of(&s, b), "the copy shares the original's block");
    assert_eq!(s.doc().unwrap().lift_of(b), Some(&crane));
    let mut longer = crane.clone();
    if let LiftKind::Crane(c) = &mut longer.kind {
        c.boom.length_m += 8.0;
    }
    let before = block_of(&s, b);
    s.doc_mut().unwrap().set_lift(b, longer).unwrap();
    assert_eq!(block_of(&s, b), before, "an edit regenerates the copy's own block in place");
    assert_eq!(s.doc().unwrap().lift_of(a), Some(&crane));
    // Undo takes the copy back in one step.
    s.undo().unwrap();
    assert!(s.doc().unwrap().entity(b).is_none());
    assert_eq!(s.doc().unwrap().lift_of(a), Some(&crane));
}

/// Every other way to copy a reference also gives the copy a block of its own.
#[test]
fn grip_and_array_copies_give_a_lift_object_its_own_block() {
    let crane = LiftParams::default_for(CraneType::AllTerrain, View::Elevation).clamped();
    let copies = |p: serde_json::Value, cmd: &str| {
        let mut s = Session::new();
        let a = s.doc_mut().unwrap().place_lift(crane.clone(), Vec3::ZERO, 0.0);
        let mut p = p;
        p["handles"] = json!([a.hex()]);
        if let Some(g) = p.get_mut("grips") {
            *g = json!([[a.hex(), 0]]);
        }
        s.execute(cmd, &p).unwrap_or_else(|e| panic!("{cmd}: {e}"));
        let made: Vec<Handle> = s.doc().unwrap().model.iter().map(|e| e.handle).filter(|h| *h != a).collect();
        assert!(!made.is_empty(), "{cmd}: no copy");
        let mut blocks: Vec<String> = made.iter().map(|h| block_of(&s, *h)).collect();
        blocks.push(block_of(&s, a));
        let n = blocks.len();
        blocks.sort();
        blocks.dedup();
        assert_eq!(blocks.len(), n, "{cmd}: copies share a lift block");
        for h in made {
            assert_eq!(s.doc().unwrap().lift_of(h), Some(&crane), "{cmd}");
        }
    };
    // Stretch-mode grip copy (the insertion grip of a block reference moves it).
    copies(json!({"grips": [], "delta": [40_000, 0], "copy": true}), "grip.stretch");
    // A grip rotate with Copy (the same path as move, scale and mirror), and a non-associative
    // array.
    copies(json!({"base": [0, 0], "angle": 90, "copy": true}), "grip.rotate");
    copies(json!({"rows": 1, "cols": 3, "rowSpacing": 1, "colSpacing": 40_000, "associative": false}), "arrayrect");
}

/// Paste merges the clipboard's blocks into the drawing, and an anonymous block whose name is
/// taken gets a fresh one: a crane pasted into its own drawing (twice) is independent too.
#[test]
fn pasted_lift_object_gets_its_own_block() {
    let mut s = Session::new();
    let crane = LiftParams::default_for(CraneType::AllTerrain, View::Elevation).clamped();
    let a = s.doc_mut().unwrap().place_lift(crane.clone(), Vec3::ZERO, 0.0);
    s.execute("copyclip", &json!({"handles": [a.hex()]})).unwrap();
    let mut blocks = vec![block_of(&s, a)];
    for x in [50_000, 100_000] {
        let r = s.execute("pasteclip", &json!({"at": [x, 0]})).unwrap();
        let h = Handle::parse_hex(r["handles"][0].as_str().unwrap()).unwrap();
        assert_eq!(s.doc().unwrap().lift_of(h), Some(&crane));
        blocks.push(block_of(&s, h));
    }
    let n = blocks.len();
    blocks.sort();
    blocks.dedup();
    assert_eq!(blocks.len(), n, "pasted cranes share a lift block");
}
