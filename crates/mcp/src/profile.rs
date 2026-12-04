//! What an MCP server calls itself and offers (Craneye's own file).
//!
//! [`Profile::upstream`] is the server as it always was (name `cadcraft`, the drafting tools).
//! [`Profile::craneye`] is Craneye CAD: its name, the instructions that teach the lift-plan
//! workflow, the lift-plan tools, the schema, example and workflow resources and the workflow
//! prompt. Its tool list is `resources/profile.json`, the one file the web relay's list is derived
//! from (the relay drops `open` and every `path` and `overwrite` input, and adds `select_tab`).

use std::sync::OnceLock;

use cadcraft_liftplan::{DISCLAIMER, example_json, schema_json};
use serde_json::{Value, json};

/// The Craneye CAD profile data: name, title, instructions, disclaimer and the tools.
const PROFILE_JSON: &str = include_str!("../resources/profile.json");
/// The long form of the five steps.
const WORKFLOW: &str = include_str!("../resources/workflow.md");

pub const SCHEMA_URI: &str = "craneye://lift-plan/schema";
pub const EXAMPLE_URI: &str = "craneye://lift-plan/example";
pub const WORKFLOW_URI: &str = "craneye://lift-plan/workflow";
pub const DRAWING_URI: &str = "craneye://drawing";
pub const PROMPT: &str = "draw_lift_plan_from_documents";

fn data() -> &'static Value {
    static DATA: OnceLock<Value> = OnceLock::new();
    DATA.get_or_init(|| serde_json::from_str(PROFILE_JSON).unwrap_or(Value::Null))
}

/// Which server this is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profile {
    craneye: bool,
}

impl Profile {
    /// The server as the upstream CADCraft MCP server is (the default of [`crate::Server::new`]).
    pub fn upstream() -> Profile {
        Profile { craneye: false }
    }

    /// Craneye CAD.
    pub fn craneye() -> Profile {
        Profile { craneye: true }
    }

    pub fn is_craneye(&self) -> bool {
        self.craneye
    }

    pub fn name(&self) -> &str {
        if self.craneye { data()["name"].as_str().unwrap_or("craneye-cad") } else { "cadcraft" }
    }

    pub fn title(&self) -> &str {
        if self.craneye { data()["title"].as_str().unwrap_or("Craneye CAD") } else { "CADCraft" }
    }

    /// The instructions of the Craneye profile; `None` for the upstream one.
    pub fn instructions(&self) -> Option<&'static str> {
        self.craneye.then(|| data()["instructions"].as_str().unwrap_or_default())
    }

    /// The `tools/list` payload.
    pub fn tools(&self, has_ui: bool) -> Value {
        if !self.craneye {
            return crate::tools::tool_definitions(has_ui);
        }
        let tools: Vec<Value> = data()["tools"]
            .as_array()
            .into_iter()
            .flatten()
            // Without a window there is nothing to screenshot or inspect.
            .filter(|t| has_ui || !matches!(t["name"].as_str(), Some("screenshot" | "ui_inspect")))
            .cloned()
            .collect();
        json!({ "tools": tools })
    }

    /// Whether the tool `name` is offered.
    pub fn offers(&self, name: &str) -> bool {
        !self.craneye || self.tools(true)["tools"].as_array().is_some_and(|t| t.iter().any(|t| t["name"] == name))
    }

    /// The capabilities announced at `initialize`.
    pub fn capabilities(&self) -> Value {
        if self.craneye {
            json!({"tools": {"listChanged": false}, "resources": {"listChanged": false}, "prompts": {"listChanged": false}})
        } else {
            json!({"tools": {"listChanged": false}, "resources": {"listChanged": false}})
        }
    }

    /// The `resources/list` payload.
    pub fn resources(&self) -> Value {
        if !self.craneye {
            return json!({"resources": [
                {"uri": "cadcraft://drawing", "name": "Active drawing", "mimeType": "application/json"},
                {"uri": "cadcraft://commands", "name": "Command catalog", "mimeType": "application/json"},
            ]});
        }
        json!({"resources": [
            {"uri": SCHEMA_URI, "name": "Lift-plan file schema (version 1)", "mimeType": "application/schema+json"},
            {"uri": EXAMPLE_URI, "name": "A complete lift-plan file", "mimeType": "application/json"},
            {"uri": WORKFLOW_URI, "name": "Drawing a lift plan: the workflow", "mimeType": "text/markdown"},
            {"uri": DRAWING_URI, "name": "Active drawing", "mimeType": "application/json"},
        ]})
    }

    /// The text of a static resource of this profile, with its media type; `None` for any other
    /// (the drawing is read from the backend).
    pub fn static_resource(&self, uri: &str) -> Option<(&'static str, &'static str)> {
        if !self.craneye {
            return None;
        }
        match uri {
            SCHEMA_URI => Some((schema_json(), "application/schema+json")),
            EXAMPLE_URI => Some((example_json(), "application/json")),
            WORKFLOW_URI => Some((WORKFLOW, "text/markdown")),
            _ => None,
        }
    }

    /// The `prompts/list` payload (empty for the upstream profile).
    pub fn prompts(&self) -> Value {
        if !self.craneye {
            return json!({"prompts": []});
        }
        json!({"prompts": [{
            "name": PROMPT,
            "title": "Draw a lift plan from the engineer's documents",
            "description": "Read the engineer's documents, write the lift-plan file, check it, draw it, report every warning and export it.",
            "arguments": [
                {"name": "documents", "description": "What the engineer gave you: the load chart, the dimension page, the weights.", "required": true},
                {"name": "site", "description": "The site survey or a description of the site.", "required": false},
            ],
        }]})
    }

    /// The `prompts/get` payload for `name` with `arguments`.
    pub fn prompt(&self, name: &str, arguments: &Value) -> Option<Value> {
        if !self.craneye || name != PROMPT {
            return None;
        }
        let arg = |k: &str| arguments.get(k).and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
        let documents = arg("documents").unwrap_or("(the engineer's documents)");
        let site = arg("site").map(|s| format!("\n\nThe site: {s}")).unwrap_or_default();
        let text = format!(
            "Draw a crane lift plan in Craneye CAD from these documents: {documents}{site}\n\n\
             Follow the workflow in {WORKFLOW_URI}. Read the documents yourself and copy every figure as they print it; \
             write the lift-plan file by the schema in {SCHEMA_URI}; call validate_lift_plan and fix every error; call \
             draw_lift_plan and tell me every warning in plain words, without changing a figure to make a warning go away; \
             then call export_lift_plan into the folder I chose.\n\n{DISCLAIMER}"
        );
        Some(json!({
            "description": "Draw a lift plan from the engineer's documents",
            "messages": [{"role": "user", "content": {"type": "text", "text": text}}],
        }))
    }
}
