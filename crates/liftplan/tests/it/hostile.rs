use serde_json::{Value, json};

use crate::{example, minimal, with};
use cadcraft_liftplan::{MAX_FILE_BYTES, parse};

fn codes(bytes: &[u8]) -> Vec<&'static str> {
    match parse(bytes) {
        Ok(_) => Vec::new(),
        Err(p) => p.iter().map(|q| q.code).collect(),
    }
}

fn nested(depth: usize) -> String {
    format!("{}{}", "[".repeat(depth), "]".repeat(depth))
}

/// Every pointer in `v`, parents before children.
fn pointers(v: &Value, at: String, out: &mut Vec<String>) {
    out.push(at.clone());
    match v {
        Value::Object(m) => m.iter().for_each(|(k, c)| pointers(c, format!("{at}/{}", k.replace('~', "~0").replace('/', "~1")), out)),
        Value::Array(a) => a.iter().enumerate().for_each(|(i, c)| pointers(c, format!("{at}/{i}"), out)),
        _ => {}
    }
}

fn kind(v: &Value) -> u8 {
    match v {
        Value::Null => 0,
        Value::Bool(_) => 1,
        Value::Number(_) => 2,
        Value::String(_) => 3,
        Value::Array(_) => 4,
        Value::Object(_) => 5,
    }
}

#[test]
fn hostile_files_never_panic() {
    for bad in ["", " ", "[]", "null", "7", "\"text\"", "{", "{}", "{\"format\":", "\u{feff}{}", "{\"version\":\"NaN\"}"] {
        assert!(!codes(bad.as_bytes()).is_empty(), "{bad:?} parsed");
    }
    assert!(!codes(&[0xff, 0xfe, 0x00]).is_empty(), "not UTF-8");

    // Size: one byte past the cap is refused before it is read.
    let mut big = example().to_string().into_bytes();
    big.resize(MAX_FILE_BYTES + 1, b' ');
    assert_eq!(codes(&big), ["too_large"]);

    // Depth: 32 levels is read (and found wrong for other reasons), 33 is refused unread.
    assert!(!codes(nested(32).as_bytes()).contains(&"too_deep"));
    assert_eq!(codes(nested(33).as_bytes()), ["too_deep"]);
    // Brackets inside strings do not count.
    let in_text = with(example(), "/notes/0", json!("[".repeat(100)));
    assert!(codes(in_text.to_string().as_bytes()).is_empty());

    // Ten thousand cranes: refused by count, quickly, with few problems.
    let crane = json!({"id": "c", "type": "allTerrain", "position": {"at": [0, 0]}});
    let many = with(minimal(), "/cranes", Value::Array(vec![crane; 10_000]));
    let c = codes(many.to_string().as_bytes());
    assert!(c.contains(&"too_many") && c.len() < 10, "{c:?}");

    // Numbers JSON cannot hold, and numbers spelled as text.
    let huge = example().to_string().replace("\"lengthM\": 36.4", "\"lengthM\": 1e400").replace("\"lengthM\":36.4", "\"lengthM\":1e400");
    assert!(!codes(huge.as_bytes()).is_empty());
    for (ptr, v) in
        [("/cranes/0/configuration/boom/lengthM", json!("NaN")), ("/version", json!("1")), ("/stages/0/cranes/0/pose/radiusM", json!("9.0"))]
    {
        assert!(!codes(with(example(), ptr, v).to_string().as_bytes()).is_empty(), "{ptr}");
    }
}

#[test]
fn wrong_types_at_every_field_are_errors_never_panics() {
    let base = example();
    let mut all = Vec::new();
    pointers(&base, String::new(), &mut all);
    let replacements = [json!(null), json!(true), json!(7), json!(-1e300), json!("s"), json!([]), json!({}), json!([[[{}]]])];
    for ptr in all.iter().filter(|p| !p.is_empty()) {
        let original = base.pointer(ptr).cloned().unwrap_or(Value::Null);
        let free = ptr.split('/').any(|seg| seg.starts_with("x-"));
        for r in &replacements {
            let c = codes(with(base.clone(), ptr, r.clone()).to_string().as_bytes());
            if !free && kind(r) != kind(&original) {
                assert!(!c.is_empty(), "{ptr} = {r} was accepted");
            }
        }
    }
}
