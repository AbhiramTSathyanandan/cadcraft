//! What the editor needs from eframe's `CreationContext`, captured when the window opens so the
//! editor can be built later, once the sign-in gate allows. Craneye's own file.

/// Owned copies of what the app creator used to read from `cc`.
pub(crate) struct EditorSeed {
    pub ctx: egui::Context,
    pub render_state: Option<eframe::egui_wgpu::RenderState>,
    pub started: crate::renderer::Started,
    /// The stored strings under `options::PROFILE_KEY`, `PREFS_KEY` and `autosave::PREFS_KEY`.
    pub profile: Option<String>,
    pub prefs: Option<String>,
    pub autosave_prefs: Option<String>,
    #[cfg(target_os = "macos")]
    pub window: Option<std::sync::Arc<winit::window::Window>>,
    /// Native Wayland answers clipboard requests asynchronously.
    pub late_clipboard: bool,
}

impl EditorSeed {
    pub(crate) fn capture(cc: &eframe::CreationContext<'_>, started: &crate::renderer::Started) -> EditorSeed {
        let stored = |key: &str| cc.storage.and_then(|s| s.get_string(key));
        #[cfg(all(unix, not(target_os = "macos")))]
        let late_clipboard = {
            use eframe::egui_wgpu::wgpu::rwh::{HasDisplayHandle, RawDisplayHandle};
            cc.display_handle().is_ok_and(|display| matches!(display.as_raw(), RawDisplayHandle::Wayland(_)))
        };
        #[cfg(any(not(unix), target_os = "macos"))]
        let late_clipboard = false;
        EditorSeed {
            ctx: cc.egui_ctx.clone(),
            render_state: cc.wgpu_render_state.clone(),
            started: started.clone(),
            profile: stored(cadcraft_ui_egui::options::PROFILE_KEY),
            prefs: stored(cadcraft_ui_egui::PREFS_KEY),
            autosave_prefs: stored(cadcraft_ui_egui::autosave::PREFS_KEY),
            #[cfg(target_os = "macos")]
            window: cc.winit_window().cloned(),
            late_clipboard,
        }
    }
}
