//! Tests of the lift-plan file format: parsing, every validation rule, the JSON Schema agreeing
//! with the validator, figures kept as typed, and hostile files.

mod checks;
mod hostile;
mod parse;
mod schema;
mod source_scan;

use serde_json::Value;

pub fn example() -> Value {
    serde_json::from_str(cadcraft_liftplan::example_json()).unwrap_or(Value::Null)
}

pub fn minimal() -> Value {
    serde_json::from_str(include_str!("../../examples/minimal.json")).unwrap_or(Value::Null)
}

pub fn tandem() -> Value {
    serde_json::from_str(include_str!("../../examples/tandem.json")).unwrap_or(Value::Null)
}

/// The problems of `v`, or none when it parses.
pub fn problems(v: &Value) -> Vec<cadcraft_liftplan::Problem> {
    match cadcraft_liftplan::parse(v.to_string().as_bytes()) {
        Ok(_) => Vec::new(),
        Err(p) => p,
    }
}

/// `v` with the value at `pointer` replaced (or inserted, for a new object key).
pub fn with(mut v: Value, pointer: &str, new: Value) -> Value {
    let (parent, key) = match pointer.rfind('/') {
        Some(i) => (&pointer[..i], &pointer[i + 1..]),
        None => return v,
    };
    match v.pointer_mut(parent) {
        Some(Value::Object(m)) => {
            m.insert(key.replace("~1", "/").replace("~0", "~"), new);
        }
        Some(Value::Array(a)) => {
            if let Some(slot) = key.parse::<usize>().ok().and_then(|i| a.get_mut(i)) {
                *slot = new;
            }
        }
        _ => {}
    }
    v
}

/// `v` without the key at `pointer`.
pub fn without(mut v: Value, pointer: &str) -> Value {
    if let Some(i) = pointer.rfind('/')
        && let Some(Value::Object(m)) = v.pointer_mut(&pointer[..i])
    {
        m.remove(&pointer[i + 1..]);
    }
    v
}
