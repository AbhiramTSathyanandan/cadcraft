//! Browser uploads: File > Open… on the web, through web-sys only. There is no file system to pick
//! a path from, so the picker is a hidden `<input type="file">`; the chosen file (or one dropped on
//! the page) is read in the background and handed to the app on its next frame, which opens it
//! with OPEN `{data, name}` ([`CadApp::open_bytes`]).
//!
//! SHX fonts (text fonts, big fonts, shape files) chosen or dropped with a drawing are the web
//! build's font folder: they are registered with the font table
//! ([`cadcraft_fonts::shx::register`]) under their file name, so the styles and linetypes that
//! name them draw with them, and the drawings are regenerated.

use std::cell::Cell;
use std::rc::Rc;

use cadcraft_ui_egui::CadApp;
use wasm_bindgen::JsCast as _;
use web_sys::js_sys;

/// The hidden file input (one at a time; a cancelled pick leaves it until the next one).
const INPUT_ID: &str = "cadcraft_open_input";
/// What the picker offers: the formats OPEN reads, and the SHX fonts drawings name.
const ACCEPT: &str = ".dxf,.dwg,.pdf,.shx";
// craneye: a site plan underlay is taken into the current drawing: a PDF or a DXF/DWG only.
const ACCEPT_INTO: &str = ".pdf,.dxf,.dwg";
// craneye: what the Import Lift Plan picker takes.
const ACCEPT_PLAN: &str = ".json";

/// Most files taken from one pick.
const MAX_PICKED: u32 = 64;
/// Most bytes being read at once, all files together: a large pick must not exhaust the page's
/// memory (each file is copied once more into the app).
const MAX_READING_BYTES: u64 = 512 << 20;

/// A file read in the browser (name, contents), or why it couldn't be read.
type Upload = Result<(String, Vec<u8>), String>;

/// Files read in the background, waiting for the app's next frame.
#[derive(Clone)]
pub struct Inbox {
    files: Rc<Cell<Vec<Upload>>>,
    // craneye: files picked to go into the current drawing (a site plan underlay), not opened.
    into: Rc<Cell<Vec<Upload>>>,
    /// Bytes of the files being read now.
    reading: Rc<Cell<u64>>,
    ctx: egui::Context,
}

impl Inbox {
    pub fn new(ctx: &egui::Context) -> Self {
        Inbox { files: Rc::default(), into: Rc::default(), reading: Rc::default(), ctx: ctx.clone() }
    }

    /// Show the browser's file picker and return at once. A chosen file arrives through
    /// [`Self::drain`]; cancelling the picker does nothing.
    pub fn pick(&self) {
        if let Err(e) = self.show_picker(false, "") {
            self.push(Err(format!("Open: the browser's file picker is not available ({e})")));
        }
    }

    // craneye: pick a site plan (PDF, DXF or DWG) to bring into the current drawing; it arrives
    // through [`Self::drain`], which imports it and starts the scale by two points.
    pub fn pick_into(&self) {
        if let Err(e) = self.show_picker(true, ACCEPT_INTO) {
            self.push(Err(format!("Site plan underlay: the browser's file picker is not available ({e})")));
        }
    }

    // craneye: pick a lift-plan file (`.json`); it arrives through [`Self::drain`] like a site plan
    // and is drawn by `lift_ui::plan_import::bring_in_bytes`.
    pub fn pick_plan(&self) {
        if let Err(e) = self.show_picker(true, ACCEPT_PLAN) {
            self.push(Err(format!("Import Lift Plan: the browser's file picker is not available ({e})")));
        }
    }

    fn show_picker(&self, into: bool, accept_into: &str) -> Result<(), String> {
        let document = web_sys::window().and_then(|w| w.document()).ok_or("no browser document")?;
        let body = document.body().ok_or("the page has no body")?;
        if let Some(old) = document.get_element_by_id(INPUT_ID) {
            old.remove();
        }
        let input = document
            .create_element("input")
            .map_err(js_error)?
            .dyn_into::<web_sys::HtmlInputElement>()
            .map_err(|_| "could not create a file input".to_string())?;
        input.set_type("file");
        input.set_accept(if into { accept_into } else { ACCEPT });
        // A drawing and the fonts it uses can be chosen together (one site plan at a time).
        input.set_multiple(!into);
        input.set_id(INPUT_ID);
        input.set_attribute("style", "display:none").map_err(js_error)?;
        let (inbox, chosen) = (self.clone(), input.clone());
        // Called once, when files were chosen (browsers don't fire `change` on cancel).
        let on_change = wasm_bindgen::closure::Closure::once_into_js(move || {
            if let Some(files) = chosen.files() {
                for i in 0..files.length().min(MAX_PICKED) {
                    if let Some(file) = files.get(i) {
                        inbox.read(file, into);
                    }
                }
                let skipped: Vec<String> = (MAX_PICKED..files.length()).filter_map(|i| files.get(i)).map(|f| f.name()).collect();
                if !skipped.is_empty() {
                    inbox.push(Err(format!("Open: at most {MAX_PICKED} files at a time; not opened: {}", skipped.join(", "))));
                }
            }
            chosen.remove();
        });
        input.set_onchange(Some(on_change.unchecked_ref()));
        body.append_child(&input).map_err(js_error)?;
        input.click();
        Ok(())
    }

    /// Read the files dropped on the page this frame (eframe hands them over unread on the web).
    /// The list is taken, not cloned: a later pass or hidden tick must not read the same drop.
    pub fn take_dropped(&self, ctx: &egui::Context) {
        for f in ctx.input_mut(|i| std::mem::take(&mut i.raw.dropped_files)) {
            if let Some(file) = f.web_file() {
                self.read(file.clone(), false);
            }
        }
    }

    /// Read `file` in the background; it arrives through [`Self::drain`]. A file too large to
    /// open is refused before it is read.
    fn read(&self, file: web_sys::File, into: bool) {
        let name = file.name();
        // `File.size` is a whole number of bytes; anything else counts as too large.
        let size = file.size();
        let len = if size.is_finite() && size >= 0.0 { size as u64 } else { u64::MAX };
        // craneye: a site plan's failures name the underlay, and go to the underlay queue.
        let (what, done): (&str, fn(&Inbox, Upload)) = if into { ("Site plan underlay", Inbox::push_into) } else { ("Open", Inbox::push) };
        // craneye: a lift plan is a few kilobytes; a larger `.json` is refused before it is read.
        if into && name.to_ascii_lowercase().ends_with(".json") && len > cadcraft_ui_egui::lift_ui::plan_import::MAX_BYTES as u64 {
            return done(self, Err(cadcraft_ui_egui::lift_ui::plan_import::too_large(&name)));
        }
        if let Some(e) = CadApp::open_size_error(&name, len) {
            return done(self, Err(if into { e.replacen("Open", what, 1) } else { e }));
        }
        let reading = self.reading.get();
        if reading.saturating_add(len) > MAX_READING_BYTES {
            return done(self, Err(format!("{what}: {name} was not read: the files being read together are too large; open it on its own")));
        }
        self.reading.set(reading.saturating_add(len));
        let inbox = self.clone();
        wasm_bindgen_futures::spawn_local(async move {
            let r = match wasm_bindgen_futures::JsFuture::from(file.array_buffer()).await {
                Ok(buf) => Ok((name, js_sys::Uint8Array::new(&buf).to_vec())),
                Err(e) => Err(format!("{what}: could not read {name}: {}", js_error(e))),
            };
            inbox.reading.set(inbox.reading.get().saturating_sub(len));
            done(&inbox, r);
        });
    }

    /// A file read elsewhere (sent by the page embedding CADCraft): opened on the next frame like
    /// a picked file, or refused when too large to open.
    pub fn receive(&self, name: String, bytes: Vec<u8>) {
        match CadApp::open_size_error(&name, bytes.len() as u64) {
            Some(e) => self.push(Err(e)),
            None => self.push(Ok((name, bytes))),
        }
    }

    /// A file from elsewhere refused before it was read (`error` says why).
    pub fn refuse(&self, error: String) {
        self.push(Err(error));
    }

    fn push_into(&self, upload: Upload) {
        let mut files = self.into.take();
        files.push(upload);
        self.into.set(files);
        self.ctx.request_repaint();
    }

    fn push(&self, upload: Upload) {
        let mut files = self.files.take();
        files.push(upload);
        self.files.set(files);
        self.ctx.request_repaint();
    }

    /// Open what arrived since the last frame (or report why it couldn't be read). Fonts are
    /// registered first, so drawings opened with them draw with them.
    pub fn drain(&self, app: &mut CadApp) {
        let (fonts, files): (Vec<Upload>, Vec<Upload>) = self.files.take().into_iter().partition(|u| u.as_ref().is_ok_and(|(n, _)| is_shx(n)));
        let mut registered = false;
        for (name, bytes) in fonts.into_iter().flatten() {
            match cadcraft_fonts::shx::register(&name, &bytes) {
                Ok(()) => registered = true,
                Err(e) => app.open_failed(format!("{name}: {e}")),
            }
        }
        if registered {
            let _ = app.run("regenall", serde_json::json!({}));
        }
        for upload in files {
            match upload {
                Ok((name, bytes)) => app.open_bytes(&name, &bytes),
                Err(e) => app.open_failed(e),
            }
        }
        // craneye: a site plan goes into the current drawing, then is scaled by two points.
        for upload in self.into.take() {
            // craneye: a `.json` file is a lift plan; anything else is a site plan underlay.
            let r = upload.and_then(|(name, bytes)| {
                if name.to_ascii_lowercase().ends_with(".json") {
                    cadcraft_ui_egui::lift_ui::plan_import::bring_in_bytes(app, &name, &bytes)
                } else {
                    cadcraft_ui_egui::lift_ui::underlay::bring_in_bytes(app, &name, &bytes)
                }
            });
            if let Err(e) = r {
                app.session.echo(e);
            }
        }
    }
}

/// Whether `name` is an SHX font or shape file.
fn is_shx(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".shx")
}

fn js_error(e: wasm_bindgen::JsValue) -> String {
    e.as_string().unwrap_or_else(|| format!("{e:?}"))
}
