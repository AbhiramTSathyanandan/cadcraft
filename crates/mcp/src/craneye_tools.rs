//! The lift-plan tools of the Craneye profile (Craneye's own file).
//!
//! Each one is a request to the app (`engine.execute` of a `lift.plan.*` command, or
//! `agent.hello`): this crate reads no file itself, a `path` goes to the app, which holds it to the
//! folders the person chose. Every result starts with the disclaimer line and lists the errors or
//! warnings before anything else.

use cadcraft_liftplan::{DISCLAIMER, schema_json};
use serde_json::{Value, json};

use crate::backend::Backend;
use crate::profile::Profile;
use crate::tools::{check_args_for, err_text, text};

/// Whether `name` is one of the tools this module serves.
pub(crate) fn serves(name: &str) -> bool {
    matches!(name, "craneye_status" | "lift_plan_schema" | "validate_lift_plan" | "draw_lift_plan" | "read_lift_plan" | "export_lift_plan")
}

/// A lift-plan tool result: the disclaimer first, then what went wrong or needs saying, then the
/// reply itself.
fn lift_result(r: Result<Value, String>) -> Value {
    let mut content = vec![json!({"type": "text", "text": DISCLAIMER})];
    match r {
        Err(e) => {
            content.push(json!({"type": "text", "text": e}));
            json!({"content": content, "isError": true})
        }
        Ok(v) => {
            if let Some(lines) = notices(&v) {
                content.push(json!({"type": "text", "text": lines}));
            }
            content.push(json!({"type": "text", "text": serde_json::to_string_pretty(&v).unwrap_or_default()}));
            // The app answers a refused plan as `{ok: false, errors}`: a failed tool, with the errors.
            if v["ok"] == json!(false) { json!({"content": content, "isError": true}) } else { json!({"content": content}) }
        }
    }
}

/// The errors, then the warnings of a reply, one line each, `None` when there are none.
fn notices(v: &Value) -> Option<String> {
    let list = |key: &str, title: &str, label: fn(&Value) -> String| -> Option<String> {
        let items = v[key].as_array().filter(|a| !a.is_empty())?;
        let lines: Vec<String> = items.iter().map(|i| format!("- {}", label(i))).collect();
        Some(format!("{title} ({}):\n{}", items.len(), lines.join("\n")))
    };
    let at = |i: &Value| format!("{}: {}", i["pointer"].as_str().unwrap_or("/"), i["message"].as_str().unwrap_or_default());
    let warn = |i: &Value| {
        format!(
            "{} at {}: {}",
            i["code"].as_str().unwrap_or("warning"),
            i["pointer"].as_str().unwrap_or("/"),
            i["message"].as_str().unwrap_or_default()
        )
    };
    let parts: Vec<String> = [list("errors", "Errors", at), list("warnings", "Warnings", warn)].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join("\n\n"))
}

fn execute(b: &mut dyn Backend, command: &str, params: Value) -> Result<Value, String> {
    b.call("engine.execute", json!({"command": command, "params": params}))
}

/// The properties of `a` named in `keys`, as the params of a command.
fn pick(a: &Value, keys: &[&str]) -> Value {
    let mut o = serde_json::Map::new();
    for k in keys {
        if let Some(v) = a.get(*k).filter(|v| !v.is_null()) {
            o.insert((*k).to_string(), v.clone());
        }
    }
    Value::Object(o)
}

/// Run a tool of this module. `Err` is a protocol error (arguments that don't fit the schema).
pub(crate) fn call(b: &mut dyn Backend, name: &str, args: &Value) -> Result<Value, String> {
    let a = check_args_for(&Profile::craneye().tools(true), name, args)?;
    Ok(match name {
        "craneye_status" => match b.call("agent.hello", json!({})) {
            Ok(v) => text(&v),
            Err(e) => err_text(&e),
        },
        "lift_plan_schema" => json!({"content": [{"type": "text", "text": DISCLAIMER}, {"type": "text", "text": schema_json()}]}),
        "validate_lift_plan" => lift_result(execute(b, "lift.plan.validate", pick(&a, &["plan", "path"]))),
        "draw_lift_plan" => lift_result(execute(b, "lift.plan.draw", pick(&a, &["plan", "path", "replace"]))),
        "read_lift_plan" => lift_result(execute(b, "lift.plan.read", pick(&a, &["planId"]))),
        "export_lift_plan" => {
            let mut params = pick(&a, &["planId", "formats", "name", "overwrite"]);
            // Into the folder the person chose for the agent, when the app has one; where files
            // cannot be reached the files come back in the reply.
            let folder = b.call("agent.hello", json!({})).ok().and_then(|h| h["folders"]["write"].as_str().map(str::to_string));
            if let (Some(folder), Some(o)) = (folder, params.as_object_mut()) {
                o.insert("folder".into(), json!(folder));
            }
            lift_result(execute(b, "lift.plan.export", params))
        }
        other => return Err(format!("unknown tool `{other}`")),
    })
}
