//! The published JSON Schema and the worked example, embedded so the app and its agent tools
//! hand out exactly the files in this crate.

/// `schema/lift-plan-v1.schema.json` (JSON Schema draft 2020-12).
pub fn schema_json() -> &'static str {
    include_str!("../schema/lift-plan-v1.schema.json")
}

/// `examples/example.json`: a complete plan with invented figures for an "example crane".
pub fn example_json() -> &'static str {
    include_str!("../examples/example.json")
}
