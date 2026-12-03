//! Site ▸ Site plan underlay (`lift.underlay {kind?: pdf|dxf|image|xref}`, a UI command): bring a
//! site plan in under the lift plan, then scale it by two points (`lift.underlay.scale`).
//!
//! On the desktop a file is picked and brought in by its type: a PDF's vectors with PDFIMPORT, a
//! DXF or DWG drawing's objects with IMPORT (or attached with XATTACH for `kind: xref`), an image
//! attached with IMAGEATTACH. On the web there is no file system, so an image or a reference
//! (which the saved drawing only points to) would be lost when the drawing is saved to the plan:
//! the web takes a PDF or a DXF/DWG into the current drawing ([`Services::pick_into`]) and refuses
//! the other two with the reason.

use cadcraft_engine::doc::Handle;
use serde_json::{Value, json};

use crate::{CadApp, Pick};

/// The UI command, and its two desktop forms the Site tools also offer (an image, a reference).
pub const UNDERLAY: &str = "lift.underlay";
pub const UNDERLAY_IMAGE: &str = "lift.underlay.image";
pub const UNDERLAY_XREF: &str = "lift.underlay.xref";

/// Why the web refuses an image or a reference (Open question 6).
pub const WEB_REFUSAL: &str =
    "On the web an underlay must be a PDF or a DXF/DWG: an image or a reference would not be kept when the drawing is saved to the plan.";

/// What kind of site plan is brought in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pdf,
    Dxf,
    Image,
    Xref,
}

impl Kind {
    fn parse(v: &Value) -> Result<Option<Kind>, String> {
        match v {
            Value::Null => Ok(None),
            Value::String(k) => match k.trim().to_ascii_lowercase().as_str() {
                "pdf" => Ok(Some(Kind::Pdf)),
                "dxf" | "dwg" => Ok(Some(Kind::Dxf)),
                "image" => Ok(Some(Kind::Image)),
                "xref" => Ok(Some(Kind::Xref)),
                _ => Err(format!("{UNDERLAY}: `kind` must be pdf, dxf, image or xref, got \"{k}\"")),
            },
            v => Err(format!("{UNDERLAY}: `kind` must be pdf, dxf, image or xref, got {v}")),
        }
    }
}

/// The lower-case extension of a file name.
fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default()
}

/// The command that brings file `name` in on the web, where it must end up inside the drawing:
/// `pdfimport` for a PDF, `import` for a DXF or DWG; anything else is refused with the reason.
pub fn web_command(name: &str) -> Result<&'static str, String> {
    match extension(name).as_str() {
        "pdf" => Ok("pdfimport"),
        "dxf" | "dwg" => Ok("import"),
        _ => Err(WEB_REFUSAL.into()),
    }
}

/// The command that brings file `name` in on the desktop: by `kind` when given, else by type.
pub fn desktop_command(name: &str, kind: Option<Kind>) -> Result<&'static str, String> {
    let ext = extension(name);
    let kind = match kind {
        Some(k) => k,
        None => match ext.as_str() {
            "pdf" => Kind::Pdf,
            "dxf" | "dwg" => Kind::Dxf,
            "png" | "jpg" | "jpeg" | "bmp" | "tif" | "tiff" | "gif" | "webp" => Kind::Image,
            _ => return Err(format!("{UNDERLAY}: a site plan must be a PDF, a DXF or DWG drawing, or an image; got \"{name}\"")),
        },
    };
    Ok(match kind {
        Kind::Pdf => "pdfimport",
        Kind::Dxf => "import",
        Kind::Image => "imageattach",
        Kind::Xref => "xattach",
    })
}

/// Route `lift.underlay`; `None` for any other id.
pub fn route(app: &mut CadApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    let kind = match id {
        UNDERLAY => match Kind::parse(params.get("kind").unwrap_or(&Value::Null)) {
            Ok(k) => k,
            Err(e) => return Some(Err(e)),
        },
        UNDERLAY_IMAGE => Some(Kind::Image),
        UNDERLAY_XREF => Some(Kind::Xref),
        _ => return None,
    };
    if app.services.no_file_system {
        if matches!(kind, Some(Kind::Image | Kind::Xref)) {
            // Said on the command line too: a button's error is not shown otherwise.
            app.session.echo(WEB_REFUSAL);
            return Some(Err(WEB_REFUSAL.into()));
        }
        return Some(match &app.services.pick_into {
            Some(pick) => {
                pick();
                Ok(json!({ "picking": true }))
            }
            None => Err(format!("{UNDERLAY}: this build cannot pick a file")),
        });
    }
    let r = app.pick_then(Pick::Open, move |app, path| {
        let cmd = desktop_command(&path, kind)?;
        let r = app.run(cmd, json!({ "path": path })).map_err(|e| e.to_string())?;
        scale_next(app, &r);
        Ok(r)
    });
    Some(r.unwrap_or_else(|| Err(format!("{UNDERLAY}: this build has no file dialog"))))
}

/// Bring file `name` (its contents) into the current drawing on the web, then scale it.
pub fn bring_in_bytes(app: &mut CadApp, name: &str, bytes: &[u8]) -> Result<Value, String> {
    let cmd = web_command(name)?;
    let data = cadcraft_engine::cmd::file::base64_encode(bytes);
    let r = app.run(cmd, json!({ "data": data, "name": name })).map_err(|e| e.to_string())?;
    scale_next(app, &r);
    Ok(r)
}

/// Show the objects a command brought in (`handles`, or its one `handle`), so the two points can
/// be picked on them, then start `lift.underlay.scale` on them; when it brought none in, say so.
pub fn scale_next(app: &mut CadApp, result: &Value) {
    let mut hs: Vec<Handle> =
        result["handles"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().and_then(Handle::parse_hex)).collect()).unwrap_or_default();
    if let Some(h) = result["handle"].as_str().and_then(Handle::parse_hex) {
        hs.push(h);
    }
    if hs.is_empty() {
        app.session.echo("Nothing was brought in to scale.".to_string());
        return;
    }
    let hexes: Vec<String> = hs.iter().map(|h| h.hex()).collect();
    if let Err(e) = app.run("zoom.object", json!({ "handles": hexes })) {
        app.session.echo(format!("Site plan underlay: {e}"));
    }
    app.session.set_selection(hs);
    app.start("lift.underlay.scale");
}
