//! craneye: the Craneye design on top of upstream's theme: chrome with pill controls (dark teal
//! in Dark, light in Light), white rounded cards on a pale workspace in Light, a selected pill
//! with a green dot, and the orange main action. Colours come from [`Tokens`]; upstream panels reach this module
//! through small `craneye:` hooks (listed in CRANEYE-PATCHES.md).

use std::sync::{Arc, OnceLock};

use egui::{Color32, FontFamily, FontId, Rect, Stroke, pos2, vec2};

use crate::theme::{self, Surface, Tokens};

/// A corner radius larger than any control is tall: egui clamps it to half the height, which
/// makes a fully rounded pill.
pub const PILL: u8 = 99;
/// Cards, dialogs and menus (Figma `29:6545`).
pub const CARD: u8 = 12;
/// The family of the semibold weight (headings, titles, the selected tab).
pub const SEMIBOLD: &str = "craneye-semibold";
/// The family of the bold weight (large titles and figures).
pub const BOLD: &str = "craneye-bold";

/// Run `f` with [`Tokens::get`] reading the chrome's palette.
pub fn on_bar<R>(f: impl FnOnce() -> R) -> R {
    theme::with_surface(Surface::Bar, f)
}

/// Run `f` with [`Tokens::get`] reading the selected pill's palette (dark content on white).
pub fn on_pill<R>(f: impl FnOnce() -> R) -> R {
    theme::with_surface(Surface::Pill, f)
}

/// [`on_pill`] when `pill`, else `f` as it is.
pub fn on_pill_if<R>(pill: bool, f: impl FnOnce() -> R) -> R {
    if pill { on_pill(f) } else { f() }
}

/// Run `f` with [`Tokens::get`] reading the cards' palette (popups opened from the chrome).
pub fn on_content<R>(f: impl FnOnce() -> R) -> R {
    theme::with_surface(Surface::Content, f)
}

/// The chrome's palette of the theme in use.
fn bar() -> crate::theme::Craneye {
    Tokens::of(theme::active()).craneye
}

/// Give `ui` (and the widgets in it) the chrome's look: its text on its pills. Popups
/// opened from it keep the cards' look.
pub fn bar_style(ui: &mut egui::Ui) {
    let c = bar();
    let v = ui.visuals_mut();
    v.override_text_color = Some(c.bar_text);
    v.panel_fill = c.bar;
    v.extreme_bg_color = c.bar_control;
    v.faint_bg_color = c.bar_nav;
    v.widgets.noninteractive.fg_stroke.color = c.bar_text;
    v.widgets.noninteractive.bg_stroke.color = c.bar_nav;
    for (w, fill) in [
        (&mut v.widgets.inactive, c.bar_control),
        (&mut v.widgets.hovered, c.bar_control_hover),
        (&mut v.widgets.active, c.bar_control_hover),
        (&mut v.widgets.open, c.bar_control_hover),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.fg_stroke.color = c.bar_text;
        w.bg_stroke = Stroke::NONE;
    }
    v.selection.bg_fill = c.bar_control_hover;
    v.selection.stroke.color = c.bar_text;
}

/// The look of a tab on the chrome (file tabs, layout tabs, Tool Sets tabs): the selected one is
/// a white pill with dark text, `current` adds the green dot of the one current item; a hovered
/// one is a dark-teal pill. Paints the pill into `rect` and returns the text colour and how far
/// the text moves right to clear the dot.
pub fn bar_tab(p: &egui::Painter, rect: Rect, active: bool, hovered: bool, current: bool) -> (Color32, f32) {
    let c = bar();
    let pill = rect.shrink2(vec2(2.0, 3.0));
    if active {
        p.rect_filled(pill, PILL, c.pill);
        if current {
            // The owner's green dot (orange is kept for the logo mark and the main action).
            p.circle_filled(pos2(pill.left() + 9.0, pill.center().y), 2.5, c.pill_accent);
            return (c.pill_text, 8.0);
        }
        return (c.pill_text, 0.0);
    }
    if hovered {
        p.rect_filled(pill, PILL, c.bar_control);
    }
    (c.bar_text_dim, 0.0)
}

/// A drafting toggle on the status bar: on, the selected look (a white pill); hovered, a
/// dark-teal pill. Fully rounded, like every control.
pub fn bar_toggle(p: &egui::Painter, rect: Rect, on: bool, hovered: bool) {
    let c = bar();
    if on {
        p.rect_filled(rect, PILL, c.pill);
    } else if hovered {
        p.rect_filled(rect, PILL, c.bar_control);
    }
}

/// The frame of a docked content panel: a white card with an 8 px radius on the workspace, or
/// no frame at all for the chrome panels (`card` false).
pub fn card_frame(card: bool) -> egui::Frame {
    if !card {
        return egui::Frame::NONE;
    }
    // craneye: in Light a 1 px edge in the border colour, so a white card reads on the workspace.
    egui::Frame::new()
        .fill(Tokens::get().craneye.card)
        .stroke(if is_light() { Stroke::new(1.0, Tokens::get().border) } else { Stroke::NONE })
        .corner_radius(CARD)
        .inner_margin(egui::Margin::symmetric(6, 6))
        .outer_margin(egui::Margin { left: 6, right: 6, top: 0, bottom: 6 })
}

/// Whether the Light theme is shown (the separators and header bands below exist only there; Dark
/// keeps its look).
pub fn is_light() -> bool {
    theme::active() == egui::Theme::Light
}

/// The 1 px line between two regions of the chrome and the drawing area: the border colour in
/// Light, nothing in Dark.
pub fn separator(p: &egui::Painter, from: egui::Pos2, to: egui::Pos2) {
    if is_light() {
        p.line_segment([from, to], Stroke::new(1.0, Tokens::of(egui::Theme::Light).border));
    }
}

/// The tint band behind a section header on a card (Layers, Properties): the card a little
/// towards the workspace, in Light only.
pub fn section_band(p: &egui::Painter, rect: Rect) {
    if is_light() {
        let c = Tokens::of(egui::Theme::Light).craneye;
        p.rect_filled(rect, 6.0, theme::blend(c.card, c.workspace, 0.5));
    }
}

/// A filled pill button with no edge at rest ([`primary`], [`main_action`]). egui paints a
/// button's own fill and stroke in every state, so this adds the state back: a 2 px ring in
/// the focus colour around it while it has the keyboard focus, 1 px while hovered or pressed.
pub struct Filled {
    button: egui::Button<'static>,
}

impl egui::Widget for Filled {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let response = ui.add(self.button);
        let width = if response.has_focus() {
            2.0
        } else if response.hovered() || response.is_pointer_button_down_on() {
            1.0
        } else {
            0.0
        };
        if width > 0.0 && ui.is_rect_visible(response.rect) {
            // Outside the fill with a 1 px gap, so the ring reads on the fill colour and on the
            // dialog behind it alike.
            let ring = Stroke::new(width, Tokens::get().craneye.focus_edge);
            ui.painter().rect_stroke(response.rect.expand(1.0), PILL, ring, egui::StrokeKind::Outside);
        }
        response
    }
}

/// A dialog's confirming button (OK): the green primary pill with `accent_fg` text and no edge
/// at rest. Orange stays for the one main action of a screen (Save), so OK is green, not orange.
pub fn primary(text: impl Into<String>) -> Filled {
    let t = Tokens::get();
    Filled { button: egui::Button::new(egui::RichText::new(text.into()).color(t.accent_fg)).fill(t.accent).stroke(Stroke::NONE) }
}

/// The one main action of a dialog (Save, Save As): the orange pill with `cta_fg` text, no edge
/// at rest, at least `size`.
pub fn main_action(text: impl Into<String>, size: egui::Vec2) -> Filled {
    let t = Tokens::get();
    Filled { button: egui::Button::new(egui::RichText::new(text.into()).color(t.craneye.cta_fg)).fill(t.cta).stroke(Stroke::NONE).min_size(size) }
}

/// Where egui puts a window that names no position: 16 px in from the top left of the screen,
/// over the title bar and toolbar.
const AUTO_INSET: f32 = 16.0;

fn known_windows_id() -> egui::Id {
    egui::Id::unique("craneye_known_windows")
}

/// Note the floating windows that already have a place, before this pass shows any (see
/// [`centre_new_windows`]).
pub fn note_windows(ctx: &egui::Context) {
    let known: Arc<Vec<egui::Id>> = Arc::new(ctx.memory(|m| m.layer_ids().filter(|l| l.order == egui::Order::Middle).map(|l| l.id).collect()));
    ctx.data_mut(|d| d.insert_temp(known_windows_id(), known));
}

/// How far each further window opened in the same pass sits below and right of the one before,
/// so two never land exactly on top of each other.
const CASCADE: f32 = 24.0;

/// Centre on `area` (the drawing area) each floating window that first appeared in this pass and
/// that egui placed itself because it names no position: at the top left of the screen, or in
/// egui's next free slot beside or below a window already shown (both coordinates must match one
/// of those slots). Windows that name a position, follow an anchor or were placed before (by the
/// user, or in an earlier run) keep theirs. Each further new window in the same pass is offset by
/// [`CASCADE`]. The window's top never goes above `area`, so it never covers the title bar. egui
/// shows a new window first in an invisible sizing pass, so it never flashes at the corner.
pub fn centre_new_windows(ctx: &egui::Context, area: Rect) {
    let known: Arc<Vec<egui::Id>> = ctx.data(|d| d.get_temp(known_windows_id())).unwrap_or_default();
    let screen = ctx.content_rect();
    let auto = screen.min + vec2(AUTO_INSET, AUTO_INSET);
    // Every floating window shown, back to front, with where it is now.
    let shown: Vec<(egui::LayerId, Rect)> = ctx.memory(|m| {
        m.layer_ids()
            .filter(|l| l.order == egui::Order::Middle && m.areas().is_visible(l))
            .filter_map(|l| m.area_rect(l.id).map(|r| (l, r)))
            .collect()
    });
    let mut moved = 0.0;
    for (layer, _) in shown.iter().filter(|(l, _)| !known.contains(&l.id)) {
        let Some(mut state) = egui::AreaState::load(ctx, layer.id) else { continue };
        let (Some(at), Some(size)) = (state.pivot_pos, state.size) else { continue };
        // egui's slots: the first at the top-left inset, then beside a shown window on the top
        // row, or below one in its column.
        let mut slots = vec![auto];
        for (_, r) in shown.iter().filter(|(l, _)| l != layer) {
            slots.push(pos2(r.right() + AUTO_INSET, auto.y));
            slots.push(pos2(r.left(), r.bottom() + AUTO_INSET));
        }
        if !slots.iter().any(|p| (at.x - p.x).abs() <= 0.5 && (at.y - p.y).abs() <= 0.5) {
            continue;
        }
        let centred = Rect::from_center_size(area.center() + vec2(moved, moved), size);
        let top = centred.top().max(area.top()).min((screen.bottom() - size.y).max(area.top()));
        let left = centred.left().max(screen.left());
        state.set_left_top_pos(pos2(left, top));
        ctx.memory_mut(|m| m.areas_mut().set_state(*layer, state));
        moved += CASCADE;
    }
}

/// The 1 px edge of a field a panel paints itself (a drop-down or value box on a card), the same
/// edge egui's own fields get from the theme.
pub fn field_edge(p: &egui::Painter, rect: Rect, radius: f32) {
    p.rect_stroke(rect, radius, Stroke::new(1.0, Tokens::get().craneye.field_edge), egui::StrokeKind::Inside);
}

/// A resting navigation pill on the chrome behind a row such as a Tool Sets group header.
pub fn nav_pill(p: &egui::Painter, rect: Rect, hovered: bool) {
    let c = bar();
    // craneye: in Light the resting pill is a grey, so a hovered one steps darker, not lighter.
    let hover = if is_light() { c.bar_control_hover } else { c.bar_control };
    p.rect_filled(rect.shrink2(vec2(4.0, 1.0)), PILL, if hovered { hover } else { c.bar_nav });
}

/// A sidebar of the chrome: the dark background with the glow of the design's sidebar in its
/// last sixth.
pub fn sidebar(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, 0.0, bar().bar);
    let glow_rect = Rect::from_min_max(pos2(rect.left(), rect.bottom() - rect.height() / 6.0), rect.max);
    glow(p, glow_rect);
}

/// The design's header glow: the chrome fading down into dark teal across `rect`.
pub fn glow(p: &egui::Painter, rect: Rect) {
    let c = bar();
    let mut mesh = egui::Mesh::default();
    let i = mesh.vertices.len() as u32;
    for (pos, color) in [(rect.left_top(), c.bar), (rect.right_top(), c.bar), (rect.right_bottom(), c.bar_glow), (rect.left_bottom(), c.bar_glow)] {
        mesh.colored_vertex(pos, color);
    }
    mesh.add_triangle(i, i + 1, i + 2);
    mesh.add_triangle(i, i + 2, i + 3);
    p.add(egui::Shape::mesh(mesh));
}

/// A segmented control's track on a card (`All | My`, `Drafting | Modeling` on cards).
pub fn segment_track(p: &egui::Painter, rect: Rect) {
    p.rect_filled(rect, PILL, Tokens::get().craneye.secondary);
}

/// One segment on [`segment_track`]: the active one a white pill with dark text, the others teal
/// text on the track. Returns the text colour.
pub fn segment(p: &egui::Painter, rect: Rect, active: bool) -> Color32 {
    let t = Tokens::get();
    if active {
        p.rect_filled(rect.shrink(2.0), PILL, t.craneye.card);
        t.text
    } else {
        t.craneye.segment_text
    }
}

/// `family` at `size` if `ctx` has it, else the regular interface face. The weights exist only
/// once [`install_weights`] has run and egui has started a pass with them (a context that never
/// installs the interface fonts, such as a unit test's, never has them); egui panics on a family
/// it does not know.
fn weight(ctx: &egui::Context, family: &str, size: f32) -> FontId {
    let family = FontFamily::Name(family.into());
    if ctx.fonts(|f| f.definitions().families.contains_key(&family)) { FontId::new(size, family) } else { FontId::proportional(size) }
}

/// The semibold weight at `size` (headings, titles, the selected tab).
pub fn semibold(ctx: &egui::Context, size: f32) -> FontId {
    weight(ctx, SEMIBOLD, size)
}

/// The bold weight at `size` (large titles).
pub fn bold(ctx: &egui::Context, size: f32) -> FontId {
    weight(ctx, BOLD, size)
}

/// Give egui's Heading style (dialog and panel titles) the semibold weight, at the size it has,
/// once the weight is available. Run every frame; it changes the style only once.
pub fn sync_heading(ctx: &egui::Context) {
    for theme in [egui::Theme::Dark, egui::Theme::Light] {
        let now = ctx.style_of(theme).text_styles.get(&egui::TextStyle::Heading).cloned();
        let want = semibold(ctx, now.as_ref().map_or(18.0, |f| f.size));
        if now.as_ref() != Some(&want) {
            ctx.style_mut_of(theme, |s| {
                s.text_styles.insert(egui::TextStyle::Heading, want);
            });
        }
    }
}

/// Register the semibold and bold weights (static instances of the interface typeface) as their
/// own families, each followed by the Proportional family's faces for the glyphs it lacks.
pub fn install_weights(fonts: &mut egui::FontDefinitions) {
    let fallback = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    for (family, name, bytes) in [(SEMIBOLD, "craneye-sans-semibold", crate::typeface::SEMIBOLD), (BOLD, "craneye-sans-bold", crate::typeface::BOLD)]
    {
        fonts.font_data.insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
        let mut faces = vec![name.to_string()];
        faces.extend(fallback.iter().filter(|f| f.as_str() != crate::typeface::ZALANDO_SANS_NAME).cloned());
        fonts.families.insert(FontFamily::Name(family.into()), faces);
    }
}

/// `c` as `#rrggbb` (or `#rrggbbaa` when translucent).
fn hex(c: Color32) -> String {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("#{r:02x}{g:02x}{b:02x}{a:02x}") }
}

/// The framework's colours for one mode, from that theme's tokens: the dock's bands, tabs,
/// splitters and the framework's dialogs follow the cards and the workspace.
fn craft_mode(t: &Tokens) -> String {
    let c = t.craneye;
    let pairs = [
        ("surface.background", c.workspace),
        ("surface.canvas", c.workspace),
        ("surface.chrome", c.workspace),
        // The dock's own fill shows around the cards `card_frame` draws.
        ("surface.panel", c.workspace),
        ("surface.raised", c.card),
        ("surface.sunken", t.field),
        ("surface.control", c.secondary),
        ("text.normal", t.text),
        ("text.muted", t.text_dim),
        ("text.faint", t.text_faint),
        ("text.on_accent", t.accent_fg),
        ("line.border", t.border),
        ("line.divider", t.border),
        ("line.control_edge", t.craneye.field_edge),
        ("accent.solid", t.accent),
        ("accent.text", t.accent),
        ("accent.soft", t.select_bg),
        ("state.hover", t.control_hover),
        ("state.pressed", t.toggle_on),
        ("state.selected", t.select_bg),
    ];
    pairs.iter().map(|(k, v)| format!("\"{k}\": \"{}\"", hex(*v))).collect::<Vec<_>>().join(",\n")
}

/// The theme the framework (the dock, its tabs and the framework dialogs) draws with: the
/// Craneye colours in both modes, pill buttons and 8 px cards. `None` if it does not parse, which
/// keeps the framework's default theme.
pub fn craft_theme() -> Option<Arc<craft_theme::ThemeDef>> {
    static THEME: OnceLock<Option<Arc<craft_theme::ThemeDef>>> = OnceLock::new();
    THEME
        .get_or_init(|| {
            let (l, d) = (Tokens::LIGHT, Tokens::DARK);
            let json = format!(
                r##"{{
  "schema": "craft-design-theme",
  "schema_version": 1,
  "id": "craneye.cad",
  "name": "Craneye",
  "version": 1,
  "variants": "both",
  "contrast_intent": "standard",
  "seeds": {{
    "accent": "{accent}",
    "neutral": "{neutral}",
    "status": {{ "bad": "#d64545", "good": "#2f9e5b", "info": "{accent}", "warn": "{warn}" }}
  }},
  "shape": {{ "button_radius": 999.0, "radius_offset": {{ "control": 4.0, "surface": 4.0, "window": 2.0 }} }},
  "light": {{
{light}
  }},
  "dark": {{
{dark}
  }}
}}"##,
                accent = hex(l.accent),
                neutral = hex(d.craneye.card),
                warn = hex(d.warn),
                light = craft_mode(&l),
                dark = craft_mode(&d),
            );
            match craft_theme::format::parse(json.as_bytes()) {
                Ok(file) => Some(Arc::new(file.theme)),
                Err(errors) => {
                    log::warn!("Craneye framework theme: {}", errors.0.iter().map(ToString::to_string).collect::<Vec<_>>().join("; "));
                    None
                }
            }
        })
        .clone()
}

#[cfg(test)]
mod tests {
    /// What `make`'s widget paints after a few frames, focused by the keyboard or not.
    fn painted<W: egui::Widget>(make: impl Fn() -> W, focused: bool, theme: egui::Theme) -> Vec<String> {
        let ctx = egui::Context::default();
        crate::theme::apply(&ctx, theme, false);
        let mut shapes = Vec::new();
        for frame in 0..3 {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let r = ui.add(make());
                if focused && frame == 0 {
                    r.request_focus();
                }
            });
            out.textures_delta.clear();
            shapes = out.shapes.iter().map(|s| format!("{:?}", s.shape)).collect();
        }
        shapes
    }

    /// The edgeless filled buttons still show the keyboard where it is (rule 21): a focused OK
    /// and a focused Save paint something an unfocused one does not.
    #[test]
    fn focus_shows_on_the_filled_buttons() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ok = || super::primary("OK");
            assert_ne!(painted(ok, true, theme), painted(ok, false, theme), "{theme:?}: a focused OK looks unfocused");
            let save = || super::main_action("Save", egui::vec2(84.0, 22.0));
            assert_ne!(painted(save, true, theme), painted(save, false, theme), "{theme:?}: a focused Save looks unfocused");
        }
    }

    /// Two dialogs opened in the same pass are both centred but never on the same spot; one that
    /// names its own position keeps it.
    #[test]
    fn dialogs_opened_together_are_centred_apart() {
        let ctx = egui::Context::default();
        let screen = egui::Rect::from_min_size(egui::pos2(0.0, 0.0), egui::vec2(1200.0, 800.0));
        let area = egui::Rect::from_min_max(egui::pos2(200.0, 100.0), egui::pos2(1000.0, 780.0));
        let named = egui::pos2(300.0, 50.0);
        for _ in 0..3 {
            let raw = egui::RawInput { screen_rect: Some(screen), ..Default::default() };
            let mut out = ctx.run_ui(raw, |ui| {
                let ctx = ui.ctx().clone();
                super::note_windows(&ctx);
                for title in ["First", "Second"] {
                    egui::Window::new(title).id(egui::Id::unique(title)).show(&ctx, |ui| ui.label("A dialog with some text in it"));
                }
                egui::Window::new("Named").id(egui::Id::unique("Named")).default_pos(named).show(&ctx, |ui| ui.label("Here"));
                super::centre_new_windows(&ctx, area);
            });
            out.textures_delta.clear();
        }
        let rect = |title: &str| ctx.memory(|m| m.area_rect(egui::Id::unique(title))).unwrap_or(egui::Rect::NOTHING);
        let (first, second) = (rect("First"), rect("Second"));
        for r in [first, second] {
            assert!(area.contains(r.center()) && r.top() >= area.top(), "{r:?} is not centred in {area:?}");
            assert!((r.center().x - area.center().x).abs() < 60.0, "{r:?} is far from the centre of {area:?}");
        }
        assert!(first.min.distance(second.min) >= 20.0, "{first:?} and {second:?} sit on the same spot");
        assert!(rect("Named").min.distance(named) < 1.0, "a window that names its position was moved: {:?}", rect("Named"));
    }

    #[test]
    fn the_framework_theme_parses() {
        assert!(super::craft_theme().is_some());
    }

    /// The dot that marks the current drawing tab and tool set is green, not the orange kept for
    /// the logo mark and the main action, and it shows on the white pill it sits on (3:1 for a
    /// non-text mark).
    #[test]
    fn the_current_tab_marker_is_green_not_the_main_action_orange() {
        use crate::theme::{Tokens, luminance};
        let ctx = egui::Context::default();
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(120.0, 24.0));
        let mut out = ctx.run_ui(Default::default(), |ui| {
            super::bar_tab(ui.painter(), rect, true, false, true);
        });
        out.textures_delta.clear();
        let dots: Vec<egui::Color32> = out
            .shapes
            .iter()
            .filter_map(|s| match &s.shape {
                egui::Shape::Circle(c) => Some(c.fill),
                _ => None,
            })
            .collect();
        assert_eq!(dots.len(), 1, "one marker on the current tab");
        let t = Tokens::get();
        assert_ne!(dots[0], t.cta, "the marker is not the main-action orange");
        let (a, b) = (luminance(dots[0]), luminance(t.craneye.pill));
        let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
        assert!(ratio >= 3.0, "marker on the white pill {ratio:.2}");
    }
}
