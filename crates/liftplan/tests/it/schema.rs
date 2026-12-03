use std::collections::BTreeSet;

use serde::de::DeserializeOwned;
use serde_json::Value;

use cadcraft_liftplan::validate::{ENUMS, SPECS};

fn schema() -> Value {
    serde_json::from_str(cadcraft_liftplan::schema_json()).unwrap_or(Value::Null)
}

fn names(v: Option<&Value>) -> BTreeSet<&str> {
    match v {
        Some(Value::Object(m)) => m.keys().map(String::as_str).collect(),
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
        _ => BTreeSet::new(),
    }
}

/// Every object the schema describes, by name: the root as `liftPlan`, the rest from `$defs`.
fn schema_objects(s: &Value) -> Vec<(String, &Value)> {
    let mut out = vec![("liftPlan".to_string(), s)];
    if let Some(Value::Object(defs)) = s.get("$defs") {
        out.extend(defs.iter().filter(|(_, d)| d.get("type").and_then(Value::as_str) == Some("object")).map(|(k, d)| (k.clone(), d)));
    }
    out
}

#[test]
fn schema_and_types_agree() {
    let s = schema();
    assert_eq!(s.get("$id").and_then(Value::as_str), Some("https://docs.craneye.com/schemas/lift-plan/v1.json"));
    let objects = schema_objects(&s);
    let spec_names: BTreeSet<&str> = SPECS.iter().map(|o| o.name).collect();
    let schema_names: BTreeSet<&str> = objects.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(spec_names, schema_names, "the schema and the validator describe the same objects");
    for (name, obj) in &objects {
        let Some(spec) = SPECS.iter().find(|o| o.name == name) else { continue };
        let fields: BTreeSet<&str> = spec.fields.iter().map(|f| f.name).collect();
        let required: BTreeSet<&str> = spec.fields.iter().filter(|f| f.required).map(|f| f.name).collect();
        assert_eq!(names(obj.get("properties")), fields, "{name}: properties");
        assert_eq!(names(obj.get("required")), required, "{name}: required");
        assert_eq!(obj.get("additionalProperties"), Some(&Value::Bool(false)), "{name}: unknown fields are errors");
        assert!(obj.pointer("/patternProperties/^x-").is_some(), "{name}: x- keys are allowed");
    }
    let defs = s.get("$defs");
    let schema_enums: BTreeSet<&str> = defs
        .and_then(Value::as_object)
        .map(|m| m.iter().filter(|(_, d)| d.get("enum").is_some()).map(|(k, _)| k.as_str()).collect())
        .unwrap_or_default();
    let spec_enums: BTreeSet<&str> = ENUMS.iter().map(|(n, _)| *n).collect();
    assert_eq!(schema_enums, spec_enums);
    for (name, values) in ENUMS {
        let in_schema = names(defs.and_then(|d| d.get(*name)).and_then(|d| d.get("enum")));
        assert_eq!(in_schema, values.iter().copied().collect::<BTreeSet<_>>(), "enum {name}");
    }
}

fn enum_values(name: &str) -> Vec<&'static str> {
    ENUMS.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_vec()).unwrap_or_default()
}

fn serde_names<T: serde::Serialize>(all: &[T]) -> Vec<String> {
    all.iter().filter_map(|t| serde_json::to_value(t).ok()).filter_map(|v| v.as_str().map(str::to_string)).collect()
}

/// Every value deserialises into `T` and serialises back unchanged.
fn round_trips<T: DeserializeOwned + serde::Serialize>(name: &str) {
    let values = enum_values(name);
    assert!(!values.is_empty(), "{name}");
    for v in values {
        let t: Result<T, _> = serde_json::from_value(Value::from(v));
        let back = t.ok().and_then(|t| serde_json::to_value(t).ok());
        assert_eq!(back, Some(Value::from(v)), "{name}: {v}");
    }
}

#[test]
fn crane_types_are_exactly_the_cad_kinds() {
    use cadcraft_lift::{CraneType, LoadShape, RiggingKind, SiteKind};
    assert_eq!(enum_values("craneType"), serde_names(&CraneType::ALL));
    assert_eq!(enum_values("loadShape"), serde_names(&LoadShape::ALL));
    assert_eq!(enum_values("riggingKind"), serde_names(&RiggingKind::ALL));
    assert_eq!(enum_values("siteKind"), serde_names(&SiteKind::ALL));
    round_trips::<cadcraft_lift::OutriggerPosition>("outriggerPosition");
    round_trips::<cadcraft_lift::JibKind>("jibKind");
    round_trips::<cadcraft_lift::SuperliftKind>("superliftKind");
    round_trips::<cadcraft_liftplan::SourceKind>("sourceKind");
    round_trips::<cadcraft_liftplan::Paper>("paper");
    round_trips::<cadcraft_liftplan::SheetView>("view");
    round_trips::<cadcraft_liftplan::ZoneKind>("zoneKind");
    round_trips::<cadcraft_liftplan::DimensionWhat>("dimensionWhat");
}

#[test]
fn every_figure_field_says_it_is_drawn_verbatim() {
    let s = schema();
    let figure = s.pointer("/$defs/figure/properties/text/description").and_then(Value::as_str).unwrap_or_default();
    assert!(figure.contains("drawn verbatim") && figure.contains("does not check"), "{figure}");
    // Every property that is a figure points at the figure definition and says so.
    let mut seen = 0;
    for (name, obj) in schema_objects(&s) {
        for (key, prop) in obj.get("properties").and_then(Value::as_object).into_iter().flatten() {
            if prop.get("$ref").and_then(Value::as_str) == Some("#/$defs/figure") {
                seen += 1;
                let d = prop.get("description").and_then(Value::as_str).unwrap_or_default();
                assert!(d.contains("drawn verbatim; Craneye CAD does not check it"), "{name}.{key}: {d}");
            }
        }
    }
    assert!(seen > 5);
}

/// What the schema says about one property, checked against what the validator enforces: the
/// JSON type, the text lengths, the ranges, the list sizes and what a reference points at.
fn agrees(prop: &Value, kind: &cadcraft_liftplan::validate::Kind, at: &str) {
    use cadcraft_liftplan::validate::Kind;
    let get = |k: &str| prop.get(k);
    let num = |k: &str| prop.get(k).and_then(Value::as_f64);
    let reference = get("$ref").and_then(Value::as_str);
    match kind {
        Kind::Any => assert!(get("const").is_some(), "{at}: a fixed value"),
        Kind::Str(n) => {
            if reference != Some("#/$defs/text") {
                assert_eq!(get("type"), Some(&Value::from("string")), "{at}");
                assert_eq!(num("maxLength"), Some(*n as f64), "{at}");
            } else {
                assert_eq!(*n, cadcraft_liftplan::validate::MAX_TEXT, "{at}");
            }
        }
        Kind::Text => {
            assert_eq!(get("type"), Some(&Value::from("string")), "{at}");
            assert_eq!((num("minLength"), num("maxLength")), (Some(1.0), Some(cadcraft_liftplan::validate::MAX_TEXT as f64)), "{at}");
        }
        Kind::Id | Kind::Ref(_) => assert_eq!(reference, Some("#/$defs/id"), "{at}"),
        Kind::Enum(e) => assert_eq!(reference, Some(format!("#/$defs/{e}").as_str()), "{at}"),
        Kind::Unit(u) => assert_eq!(get("const"), Some(&Value::from(*u)), "{at}"),
        Kind::Num(range) => {
            assert_eq!(get("type"), Some(&Value::from("number")), "{at}");
            assert_eq!((num("minimum"), num("maximum")), range.map(|(a, b, _)| (Some(a), Some(b))).unwrap_or((None, None)), "{at}");
        }
        Kind::Size(s) => {
            let r = s.range();
            assert_eq!(get("type"), Some(&Value::from("number")), "{at}");
            assert_eq!((num("minimum"), num("maximum")), (Some(r.min), Some(r.max)), "{at}");
        }
        Kind::Int(a, b) => {
            assert_eq!(get("type"), Some(&Value::from("integer")), "{at}");
            assert_eq!((num("minimum"), num("maximum")), (Some(*a as f64), Some(*b as f64)), "{at}");
        }
        Kind::Bool => assert_eq!(get("type"), Some(&Value::from("boolean")), "{at}"),
        Kind::Point => assert_eq!(reference, Some("#/$defs/point"), "{at}"),
        Kind::Obj(spec) => assert_eq!(reference, Some(format!("#/$defs/{}", spec.name).as_str()), "{at}"),
        Kind::NullOr(spec) => {
            let options = get("oneOf").and_then(Value::as_array).cloned().unwrap_or_default();
            assert!(options.contains(&serde_json::json!({"type": "null"})), "{at}: null allowed");
            assert!(options.contains(&serde_json::json!({"$ref": format!("#/$defs/{}", spec.name)})), "{at}");
        }
        Kind::Arr(item, min, max) => {
            assert_eq!(get("type"), Some(&Value::from("array")), "{at}");
            assert_eq!(num("minItems").unwrap_or(0.0), *min as f64, "{at}");
            assert_eq!(num("maxItems"), Some(*max as f64), "{at}");
            agrees(get("items").unwrap_or(&Value::Null), item, &format!("{at}[]"));
        }
    }
}

#[test]
fn schema_types_and_ranges_agree_with_the_validator() {
    let s = schema();
    for (name, obj) in schema_objects(&s) {
        let Some(spec) = SPECS.iter().find(|o| o.name == name) else { continue };
        for f in spec.fields {
            let prop = obj.pointer(&format!("/properties/{}", f.name.replace('~', "~0").replace('/', "~1"))).cloned().unwrap_or(Value::Null);
            agrees(&prop, &f.kind, &format!("{name}.{}", f.name));
        }
    }
}
