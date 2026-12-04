use serde_json::{Value, json};

use crate::{example, minimal, problems, tandem, with, without};
use cadcraft_liftplan::{Problem, parse};

fn codes_at<'a>(p: &'a [Problem], pointer: &str) -> Vec<&'a str> {
    p.iter().filter(|q| q.pointer == pointer).map(|q| q.code).collect()
}

#[test]
fn example_and_minimal_and_tandem_parse() {
    for (name, v) in [("example", example()), ("minimal", minimal()), ("tandem", tandem())] {
        assert!(v.is_object(), "{name} is not JSON");
        let p = problems(&v);
        assert!(p.is_empty(), "{name}: {p:#?}");
    }
    let plan = match parse(cadcraft_liftplan::example_json().as_bytes()) {
        Ok(p) => p,
        Err(e) => panic!("{e:#?}"),
    };
    assert_eq!(plan.cranes.len(), 1);
    assert_eq!(plan.stages.len(), 2);
}

/// Numbers compared as numbers (the file's `0` and the read-back's `0.0` are the same length),
/// and `null` options treated as absent (the read-back leaves them out).
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::Object(x), Value::Object(y)) => {
            let x: Vec<_> = x.iter().filter(|(_, v)| !v.is_null()).collect();
            let y: Vec<_> = y.iter().filter(|(_, v)| !v.is_null()).collect();
            x.len() == y.len() && x.iter().all(|(k, v)| y.iter().any(|(k2, v2)| k == k2 && same(v, v2)))
        }
        (Value::Array(x), Value::Array(y)) => x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q)),
        _ => a == b,
    }
}

#[test]
fn parsed_plan_writes_back_the_file_it_was_read_from() {
    // The typed model and the validator's field lists agree: nothing the validator accepts is
    // dropped by the types, x- keys included.
    for v in [example(), minimal(), tandem()] {
        let plan = match parse(v.to_string().as_bytes()) {
            Ok(p) => p,
            Err(e) => panic!("{e:#?}"),
        };
        let back = serde_json::to_value(&plan).unwrap_or(Value::Null);
        assert!(same(&v, &back), "read-back differs:\n{back:#}\nfrom\n{v:#}");
    }
}

#[test]
fn every_error_is_reported_with_its_pointer() {
    let mut v = example();
    v = with(v, "/cranes/0/type", json!("hovercraft"));
    v = with(v, "/loads/0/widthM", json!("wide"));
    v = with(v, "/rigging/0/load", json!("nothing"));
    v = without(v, "/sources/1/title");
    v = with(v, "/zones/1/kind", json!("danger"));
    v = with(v, "/titleBlock/drawnBy", json!(7));
    let p = problems(&v);
    let expected = ["/cranes/0/type", "/loads/0/widthM", "/rigging/0/load", "/sources/1", "/zones/1/kind", "/titleBlock/drawnBy"];
    assert_eq!(p.len(), expected.len(), "{p:#?}");
    for ptr in expected {
        assert!(!codes_at(&p, ptr).is_empty(), "no problem at {ptr}: {p:#?}");
    }
    // Sorted by pointer, so an agent reads them in file order.
    let ptrs: Vec<&str> = p.iter().map(|q| q.pointer.as_str()).collect();
    let mut sorted = ptrs.clone();
    sorted.sort();
    assert_eq!(ptrs, sorted);
}

#[test]
fn unknown_field_is_an_error_but_x_keys_are_kept() {
    let v = with(example(), "/cranes/0/boomLenght", json!(30));
    let p = problems(&v);
    assert_eq!(codes_at(&p, "/cranes/0/boomLenght"), ["unknown_field"]);
    assert!(p.iter().any(|q| q.message.contains("boomLenght")));

    let v = with(with(example(), "/cranes/0/x-note", json!({"any": [1, 2]})), "/stages/0/cranes/0/figures/radius/x-checked", json!(true));
    let plan = match parse(v.to_string().as_bytes()) {
        Ok(p) => p,
        Err(e) => panic!("{e:#?}"),
    };
    let back = serde_json::to_value(&plan).unwrap_or(Value::Null);
    assert_eq!(back.pointer("/cranes/0/x-note"), Some(&json!({"any": [1, 2]})));
    assert_eq!(back.pointer("/stages/0/cranes/0/figures/radius/x-checked"), Some(&json!(true)));
    assert_eq!(back.pointer("/x-agentRun"), example().pointer("/x-agentRun"));
}

#[test]
fn units_other_than_metres_and_degrees_are_refused() {
    for (ptr, bad) in [("/units/length", "mm"), ("/units/length", "ft"), ("/units/angle", "rad")] {
        let p = problems(&with(example(), ptr, json!(bad)));
        assert_eq!(codes_at(&p, ptr), ["wrong_units"], "{bad}: {p:#?}");
    }
    let p = problems(&without(example(), "/units/angle"));
    assert!(!p.is_empty());
}

#[test]
fn newer_version_is_refused_with_a_clear_message() {
    let p = problems(&with(example(), "/version", json!(2)));
    assert_eq!(codes_at(&p, "/version"), ["unsupported_version"]);
    let m = &p.iter().find(|q| q.pointer == "/version").map(|q| q.message.clone()).unwrap_or_default();
    assert!(m.contains("version 2") && m.contains("version 1"), "{m}");
    // A newer file may use fields this build does not know: only the version is reported.
    let p = problems(&with(with(example(), "/version", json!(2)), "/newThing", json!({})));
    assert_eq!(p.len(), 1, "{p:#?}");

    let p = problems(&with(example(), "/format", json!("something-else")));
    assert_eq!(codes_at(&p, "/format"), ["wrong_format"]);
}

#[test]
fn unknown_reference_ids_are_errors() {
    for (ptr, id) in [
        ("/rigging/0/load", "missing-load"),
        ("/rigging/0/crane", "missing-crane"),
        ("/stages/0/cranes/0/crane", "missing-crane"),
        ("/stages/0/cranes/0/load", "missing-load"),
        ("/loads/0/weight/source", "missing-source"),
        ("/zones/1/stage", "missing-stage"),
        ("/dimensions/0/crane", "missing-crane"),
    ] {
        let p = problems(&with(example(), ptr, json!(id)));
        assert_eq!(codes_at(&p, ptr), ["unknown_reference"], "{ptr}: {p:#?}");
        assert!(p.iter().any(|q| q.message.contains(id)), "{ptr}: message does not name {id}");
    }
}

#[test]
fn duplicate_ids_are_errors() {
    let mut v = example();
    let crane = v.pointer("/cranes/0").cloned().unwrap_or(Value::Null);
    if let Some(Value::Array(a)) = v.pointer_mut("/cranes") {
        a.push(crane);
    }
    let p = problems(&v);
    assert_eq!(codes_at(&p, "/cranes/1/id"), ["duplicate_id"], "{p:#?}");

    let p = problems(&with(example(), "/sources/1/id", json!("chart-c1")));
    assert_eq!(codes_at(&p, "/sources/1/id"), ["duplicate_id"]);

    // Ids are short, plain words.
    for bad in ["", "-lead", "has space", "x".repeat(65).as_str()] {
        let p = problems(&with(example(), "/loads/0/id", json!(bad)));
        assert!(codes_at(&p, "/loads/0/id").contains(&"bad_id"), "{bad:?}: {p:#?}");
    }
}

#[test]
fn out_of_range_geometry_names_the_limit() {
    let p = problems(&with(example(), "/cranes/0/configuration/boom/lengthM", json!(300)));
    let q: Vec<&Problem> = p.iter().filter(|q| q.pointer == "/cranes/0/configuration/boom/lengthM").collect();
    assert_eq!(q.len(), 1, "{p:#?}");
    assert_eq!(q[0].code, "out_of_drawable_range");
    let (lo, hi) = (
        cadcraft_lift::limits(cadcraft_lift::CraneType::AllTerrain).boom_length.min,
        cadcraft_lift::limits(cadcraft_lift::CraneType::AllTerrain).boom_length.max,
    );
    assert!(q[0].message.contains(&format!("{lo}")) && q[0].message.contains(&format!("{hi}")), "{}", q[0].message);
    assert!(q[0].message.contains("lengthM"), "names the field as the file spells it: {}", q[0].message);

    // A load or site size out of range too, and a pose angle past the type's steepest.
    for (ptr, v) in [("/loads/0/widthM", json!(0)), ("/site/objects/0/widthM", json!(10_000)), ("/stages/1/cranes/0/pose/boomAngleDeg", json!(89.5))]
    {
        let p = problems(&with(example(), ptr, v));
        assert_eq!(codes_at(&p, ptr), ["out_of_drawable_range"], "{ptr}: {p:#?}");
    }
}

#[test]
fn options_a_type_does_not_take_are_refused_by_name() {
    // A crawler lattice has no outriggers; an all-terrain has no carbody counterweight; a
    // rough-terrain no superlift.
    let mut v = with(tandem(), "/cranes/0/configuration/outriggers", json!({"position": "full"}));
    v = with(v, "/cranes/1/configuration/counterweight", json!({"carbody": true}));
    let p = problems(&v);
    assert_eq!(codes_at(&p, "/cranes/0/configuration/outriggers/position"), ["not_used_by_type"], "{p:#?}");
    assert_eq!(codes_at(&p, "/cranes/1/configuration/counterweight/carbody"), ["not_used_by_type"], "{p:#?}");
    let v = with(with(example(), "/cranes/0/type", json!("roughTerrain")), "/cranes/0/configuration/superlift", json!({"kind": "tray"}));
    let p = problems(&v);
    assert!(codes_at(&p, "/cranes/0/configuration/superlift").contains(&"not_used_by_type"), "{p:#?}");
}

#[test]
fn non_slewing_type_with_slew_is_refused() {
    let mut v = with(minimal(), "/cranes/0/type", json!("pickAndCarry"));
    v = with(v, "/stages/0/cranes/0/pose", json!({"slewDeg": 30, "boomAngleDeg": 30}));
    let p = problems(&v);
    assert_eq!(codes_at(&p, "/stages/0/cranes/0/pose/slewDeg"), ["slew_on_non_slewing_type"], "{p:#?}");
    // Zero, or no slew at all, is fine.
    let v = with(v, "/stages/0/cranes/0/pose", json!({"slewDeg": 0, "boomAngleDeg": 30}));
    assert!(problems(&v).is_empty());
    let v = with(v, "/stages/0/cranes/0/pose", json!({"boomAngleDeg": 30}));
    assert!(problems(&v).is_empty());
    // A slewing type must say where it is slewed.
    let p = problems(&with(minimal(), "/stages/0/cranes/0/pose", json!({"boomAngleDeg": 60})));
    assert!(codes_at(&p, "/stages/0/cranes/0/pose").contains(&"missing_field"), "{p:#?}");
}

#[test]
fn pose_needs_an_angle_or_a_radius() {
    let p = problems(&with(minimal(), "/stages/0/cranes/0/pose", json!({"slewDeg": 0})));
    assert_eq!(codes_at(&p, "/stages/0/cranes/0/pose"), ["pose_needs_angle_or_radius"], "{p:#?}");
    for pose in
        [json!({"slewDeg": 0, "radiusM": 10}), json!({"slewDeg": 0, "boomAngleDeg": 50}), json!({"slewDeg": 0, "boomAngleDeg": 50, "radiusM": 12})]
    {
        assert!(problems(&with(minimal(), "/stages/0/cranes/0/pose", pose.clone())).is_empty(), "{pose}");
    }
    // A tower's hook hangs from its trolley: the trolley or a radius.
    let tower = with(minimal(), "/cranes/0/type", json!("tower"));
    let p = problems(&with(tower.clone(), "/stages/0/cranes/0/pose", json!({"slewDeg": 0})));
    assert_eq!(codes_at(&p, "/stages/0/cranes/0/pose"), ["pose_needs_angle_or_radius"], "{p:#?}");
    assert!(problems(&with(tower.clone(), "/stages/0/cranes/0/pose", json!({"slewDeg": 0, "trolleyM": 20}))).is_empty());
    let p = problems(&with(tower, "/stages/0/cranes/0/pose", json!({"slewDeg": 0, "trolleyM": 20, "boomAngleDeg": 10})));
    assert_eq!(codes_at(&p, "/stages/0/cranes/0/pose/boomAngleDeg"), ["not_used_by_type"], "{p:#?}");
}

#[test]
fn zones_and_dimensions_name_a_crane_in_their_stage() {
    // The tailing crane is not in the upend stage; without a stage the first stage is used.
    let v = with(tandem(), "/dimensions", json!([{"crane": "tail", "stage": "upend", "what": "radius"}, {"crane": "tail", "what": "radius"}]));
    let p = problems(&v);
    assert_eq!(codes_at(&p, "/dimensions/0/crane"), ["crane_not_in_stage"], "{p:#?}");
    assert!(codes_at(&p, "/dimensions/1/crane").is_empty(), "{p:#?}");
    let v = with(tandem(), "/zones", json!([{"crane": "tail", "kind": "swing", "stage": "upend"}]));
    assert_eq!(codes_at(&problems(&v), "/zones/0/crane"), ["crane_not_in_stage"]);
}

#[test]
fn figure_text_is_kept_exactly() {
    for text in [
        "وزن ١٨٫٦ طن",
        "approx. 40 t 🏗️",
        "1e400",
        "NaN",
        "  padded  ",
        "line\nbreak",
        "-0",
        "18,6 t",
        "31.0\u{202E} t",
        "a\u{2066}b\u{2069}c\u{202A}d",
        "x\u{2028}y\u{2029}z",
        "a\u{200e}b\u{200f}c\u{61c}d",
    ] {
        let v = with(example(), "/loads/0/weight/text", json!(text));
        let plan = match parse(v.to_string().as_bytes()) {
            Ok(p) => p,
            Err(e) => panic!("{text:?}: {e:#?}"),
        };
        let fig = plan.loads.first().and_then(|l| l.weight.as_ref());
        assert_eq!(fig.map(|f| f.text.as_str()), Some(text), "kept for read-back as typed");
        let drawn = fig.map(|f| f.drawn_text()).unwrap_or_default();
        // Nothing that breaks or reorders the line survives: control characters, bidi overrides and
        // isolates, line and paragraph separators all draw as spaces.
        let reorders = |c: char| {
            c.is_control()
                || matches!(c, '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{2028}' | '\u{2029}' | '\u{200E}' | '\u{200F}' | '\u{061C}')
        };
        assert!(!drawn.chars().any(reorders), "{drawn:?}");
        assert_eq!(drawn.chars().count(), text.chars().count(), "only control characters change: {drawn:?}");
    }
    // Empty and over-long text are refused.
    let p = problems(&with(example(), "/loads/0/weight/text", json!("")));
    assert_eq!(codes_at(&p, "/loads/0/weight/text"), ["empty_text"]);
    let p = problems(&with(example(), "/loads/0/weight/text", json!("t".repeat(201))));
    assert_eq!(codes_at(&p, "/loads/0/weight/text"), ["too_long"]);
    let p = problems(&with(example(), "/notes/0", json!("n".repeat(2000))));
    assert!(p.is_empty(), "notes may run to 2,000 characters");
    let p = problems(&with(example(), "/notes/0", json!("n".repeat(2001))));
    assert_eq!(codes_at(&p, "/notes/0"), ["too_long"]);
}

#[test]
fn errors_are_capped() {
    let crane = json!({"id": "c", "type": "nope", "position": {"at": [0, 0]}, "bad1": 1, "bad2": 2});
    let cranes: Vec<Value> = (0..150).map(|i| with(crane.clone(), "/id", json!(format!("c{i}")))).collect();
    let p = problems(&with(minimal(), "/cranes", Value::Array(cranes)));
    assert_eq!(p.len(), cadcraft_liftplan::MAX_PROBLEMS, "more than the cap were found, the cap is reported");
}

#[test]
fn dims_follow_the_crane_type() {
    // A dimension the type does not use is refused by name; one outside its drawable range names
    // the range; a superlift size needs a superlift; the front and rear body come together.
    let p = problems(&with(example(), "/cranes/0/dims/trackGaugeM", json!(7.0)));
    assert_eq!(codes_at(&p, "/cranes/0/dims/trackGaugeM"), ["not_used_by_type"], "{p:#?}");
    assert!(p.iter().any(|q| q.message.contains("trackGaugeM")));

    let r = cadcraft_lift::dim_range(cadcraft_lift::CraneType::AllTerrain, cadcraft_lift::DimField::BoomPivotHeight);
    let Some(r) = r else { panic!("an all-terrain has a boom pivot height") };
    let p = problems(&with(example(), "/cranes/0/dims/boomPivotHeightM", json!(r.max * 10.0)));
    let q: Vec<&Problem> = p.iter().filter(|q| q.pointer == "/cranes/0/dims/boomPivotHeightM").collect();
    assert_eq!(q.iter().map(|q| q.code).collect::<Vec<_>>(), ["out_of_drawable_range"], "{p:#?}");
    assert!(q[0].message.contains(&format!("{}", r.min)) && q[0].message.contains(&format!("{}", r.max)), "{}", q[0].message);

    let p = problems(&with(tandem(), "/cranes/0/dims/superliftRadiusM", json!(15.0)));
    assert_eq!(codes_at(&p, "/cranes/0/dims/superliftRadiusM"), ["needs_option"], "{p:#?}");
    let v = with(with(tandem(), "/cranes/0/configuration/superlift", json!({"kind": "tray"})), "/cranes/0/dims/superliftRadiusM", json!(15.0));
    assert!(problems(&v).is_empty());

    let pnc = with(minimal(), "/cranes/0", json!({"id": "c1", "type": "pickAndCarry", "position": {"at": [0, 0]}, "dims": {"frontBodyM": 3.0}}));
    let pnc = with(pnc, "/stages/0/cranes/0/pose", json!({"boomAngleDeg": 30}));
    assert_eq!(codes_at(&problems(&pnc), "/cranes/0/dims"), ["missing_field"]);
    assert!(problems(&with(pnc, "/cranes/0/dims/rearBodyM", json!(3.5))).is_empty());
}

#[test]
fn file_dims_are_the_cad_dims() {
    let names: Vec<&str> = cadcraft_liftplan::validate::DIMS.fields.iter().map(|f| f.name).collect();
    let cad: Vec<&str> = cadcraft_lift::DimField::ALL.iter().map(|f| f.name()).collect();
    assert_eq!(names, cad);
}

#[test]
fn whole_numbers_may_be_written_with_a_zero_fraction() {
    // The published schema says "integer", which JSON Schema meets with 4.0 too.
    let v =
        with(with(with(example(), "/version", json!(1.0)), "/cranes/0/dims/axles", json!(5.0)), "/cranes/0/configuration/boom/sections", json!(5.0));
    let plan = match parse(v.to_string().as_bytes()) {
        Ok(p) => p,
        Err(e) => panic!("{e:#?}"),
    };
    let c = &plan.cranes[0];
    assert_eq!(c.dims.as_ref().and_then(|d| d.axles), Some(5));
    assert_eq!(c.configuration.as_ref().and_then(|g| g.boom.as_ref()).and_then(|b| b.sections), Some(5));
    let p = problems(&with(example(), "/cranes/0/dims/axles", json!(4.5)));
    assert_eq!(codes_at(&p, "/cranes/0/dims/axles"), ["not_a_whole_number"]);
    let p = problems(&with(example(), "/version", json!(1.5)));
    assert!(!codes_at(&p, "/version").is_empty());
}

#[test]
fn a_list_item_of_the_wrong_type_names_its_list() {
    let p = problems(&with(example(), "/cranes/0", json!(5)));
    let m = p.iter().find(|q| q.pointer == "/cranes/0").map(|q| q.message.clone()).unwrap_or_default();
    assert!(m.contains("cranes[0]"), "{m}");
}

#[test]
fn a_body_length_on_the_wrong_type_is_one_problem() {
    let p = problems(&with(example(), "/cranes/0/dims/frontBodyM", json!(3.0)));
    assert_eq!(p.len(), 1, "{p:#?}");
    assert_eq!(codes_at(&p, "/cranes/0/dims/frontBodyM"), ["not_used_by_type"]);
}
