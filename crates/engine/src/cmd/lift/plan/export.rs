//! `lift.plan.export`: the drawn plan's sheet as PDF and the drawing as DXF.
//!
//! It runs the ordinary `exportpdf` and `export` commands, so everything those enforce (the
//! agent's write folder, the web's delivery as a download) holds here too, and the open drawing
//! keeps its own name: an export is not a save.

use cadcraft_liftplan::DISCLAIMER;
use serde_json::{Value, json};

use super::{EXPORT, plan_id_arg, store};
use crate::cmd::{bad, find_command};
use crate::{Result, Session};

/// The most one output may be on the web, as bytes of the file (base64 text is a third longer).
const CAP_BYTES: usize = 20 * 1024 * 1024;

pub(super) fn run(s: &mut Session, p: &Value) -> Result<Value> {
    let id = plan_id_arg(EXPORT, s, p)?;
    let formats = formats(p)?;
    let name = name(p)?;
    let folder = match p.get("folder") {
        None | Some(Value::Null) => None,
        Some(Value::String(f)) if !f.trim().is_empty() && !f.contains('\0') => Some(f.trim().to_string()),
        Some(_) => return Err(bad(EXPORT, "`folder` must be a folder path")),
    };
    let overwrite = match p.get("overwrite") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(bad(EXPORT, "`overwrite` must be true or false")),
    };

    // craneye: where the paths are not checked (a browser tab has no file to check), a coding agent
    // with no folder gets the bytes in the reply and nothing is written.
    if folder.is_some() && crate::file_access::is_agent() && crate::file_access::current().is_none() {
        return Err(bad(EXPORT, crate::file_access::AGENT_NO_FILES));
    }
    // What to write: (format, sheet, file name, command, params).
    let d = s.doc()?;
    let mut jobs: Vec<(&str, Option<String>, String, &str, Value)> = Vec::new();
    if formats.contains(&"pdf") {
        let main = store::layout_of_role(d, &id, "titleBlock").ok_or_else(|| bad(EXPORT, "the plan has no sheet in this drawing; draw it again"))?;
        jobs.push(("pdf", Some(main.clone()), format!("{name}.pdf"), "exportpdf", json!({ "layout": main })));
        if let Some(data) = store::layout_of_role(d, &id, "dataTitleBlock") {
            jobs.push(("pdf", Some(data.clone()), format!("{name}-lift-data.pdf"), "exportpdf", json!({ "layout": data })));
        }
    }
    if formats.contains(&"dxf") {
        jobs.push(("dxf", None, format!("{name}.dxf"), "export", json!({ "format": "dxf" })));
    }

    // Refuse before writing anything: all outputs or none.
    if let (Some(folder), false) = (&folder, overwrite) {
        let taken: Vec<String> = jobs.iter().map(|j| join(folder, &j.2)).filter(|p| exists(p)).collect();
        if !taken.is_empty() {
            return Err(bad(EXPORT, format!("{} already exists; nothing was written. Give `overwrite: true` to replace it", taken.join(", "))));
        }
    }
    let mut files = Vec::new();
    // Files this call made new: taken away again when a later output fails, so a failed export
    // leaves what it found (a file it replaced cannot be put back, which is why replacing needs
    // `overwrite`).
    let mut made: Vec<String> = Vec::new();
    for (format, sheet, file, command, mut params) in jobs {
        let spec = find_command(command).ok_or_else(|| bad(EXPORT, format!("no command {command}")))?;
        let path = folder.as_deref().map(|f| join(f, &file));
        if let (Some(path), Some(o)) = (&path, params.as_object_mut()) {
            o.insert("path".into(), json!(path));
        }
        let existed = path.as_deref().is_some_and(exists);
        let r = match (spec.run)(s, &params) {
            Ok(r) => r,
            Err(e) => {
                remove_all(&made);
                return Err(e);
            }
        };
        if let (Some(path), false) = (&path, existed) {
            made.push(path.clone());
        }
        let mut entry = json!({ "format": format });
        if let Some(sheet) = sheet {
            entry["sheet"] = json!(sheet);
        }
        match path {
            Some(path) => entry["path"] = json!(path),
            None => {
                let Some(data) = r.get("data").and_then(Value::as_str) else {
                    return Err(bad(EXPORT, format!("{file}: the export gave no data")));
                };
                if data.len() / 4 * 3 > CAP_BYTES {
                    return Err(bad(EXPORT, format!("{file} is larger than {} MiB; give `folder` to write it instead", CAP_BYTES / 1024 / 1024)));
                }
                entry["name"] = json!(file);
                entry["bytes"] = json!(data);
            }
        }
        files.push(entry);
    }
    Ok(json!({ "ok": true, "planId": id, "files": files, "disclaimer": DISCLAIMER }))
}

fn formats(p: &Value) -> Result<Vec<&'static str>> {
    let Some(v) = p.get("formats").filter(|v| !v.is_null()) else { return Ok(vec!["pdf", "dxf"]) };
    let list = v.as_array().ok_or_else(|| bad(EXPORT, "`formats` must be a list: \"pdf\", \"dxf\" or both"))?;
    let mut out: Vec<&'static str> = Vec::new();
    for f in list {
        let f = match f.as_str() {
            Some("pdf") => "pdf",
            Some("dxf") => "dxf",
            _ => return Err(bad(EXPORT, "`formats` may hold \"pdf\" and \"dxf\" only")),
        };
        if !out.contains(&f) {
            out.push(f);
        }
    }
    if out.is_empty() {
        return Err(bad(EXPORT, "`formats` is empty: give \"pdf\", \"dxf\" or both"));
    }
    Ok(out)
}

/// Whether `n` (as it stands, trimmed) is a plain name for the outputs: no folder, no leading or
/// trailing dot, no direction marks, none of the characters a file name cannot hold, and not a
/// reserved device name.
pub(crate) fn name_ok(n: &str) -> bool {
    let stem = n.split('.').next().unwrap_or(n).trim_end().to_ascii_uppercase();
    let device = matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((stem.starts_with("COM") || stem.starts_with("LPT")) && stem.len() == 4 && stem.ends_with(|c: char| c.is_ascii_digit() && c != '0'));
    let odd = |c: char| c.is_control() || is_direction_mark(c) || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|');
    !(n.is_empty() || n.chars().count() > 100 || n.starts_with('.') || n.ends_with(['.', ' ']) || device || n.chars().any(odd))
}

/// A plain name for the outputs: no folder, no extension to guess at.
fn name(p: &Value) -> Result<String> {
    let n = p.get("name").and_then(Value::as_str).ok_or_else(|| bad(EXPORT, "`name` is required: the name of the output files, without a folder"))?;
    let n = n.trim();
    if !name_ok(n) {
        return Err(bad(
            EXPORT,
            "`name` must be a plain file name of up to 100 characters: no folders, no leading or trailing dot, no direction marks, none of / \\ : * ? \" < > |, and not a reserved device name (CON, NUL, PRN, AUX, COM1, LPT1 ...)",
        ));
    }
    Ok(n.to_string())
}

fn join(folder: &str, file: &str) -> String {
    std::path::Path::new(folder).join(file).to_string_lossy().into_owned()
}

/// Whether a file is already there; the web has no file system, and outside the automation
/// roots the answer is no (the write that follows is refused anyway).
fn exists(path: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        crate::file_access::check_write(path).is_ok() && std::path::Path::new(path).exists()
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = path;
        false
    }
}

/// Characters that change the way text reads or are invisible in a name: the bidi controls and
/// isolates, the line and paragraph separators, zero-width and byte-order marks.
fn is_direction_mark(c: char) -> bool {
    matches!(c, '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2028}' | '\u{2029}' | '\u{2060}'..='\u{2064}' | '\u{2066}'..='\u{2069}' | '\u{061C}' | '\u{FEFF}')
}

/// Takes away files this export made, when a later output failed.
fn remove_all(paths: &[String]) {
    #[cfg(not(target_arch = "wasm32"))]
    for p in paths {
        let _ = std::fs::remove_file(p);
    }
    #[cfg(target_arch = "wasm32")]
    let _ = paths;
}
