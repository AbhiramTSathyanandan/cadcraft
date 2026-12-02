//! craneye: the Craneye design on top of upstream's theme: dark chrome with dark-teal pill
//! controls, white rounded cards on a pale workspace, a light selected pill with an orange dot,
//! and the orange main action. Colours come from [`Tokens`]; upstream panels reach this module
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

/// Run `f` with [`Tokens::get`] reading the dark chrome's palette.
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

/// Give `ui` (and the widgets in it) the chrome's look: light text on dark-teal pills. Popups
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
    egui::Frame::new().fill(Tokens::get().craneye.card).corner_radius(CARD).inner_margin(egui::Margin::symmetric(6, 6)).outer_margin(egui::Margin {
        left: 6,
        right: 6,
        top: 0,
        bottom: 6,
    })
}

/// A dialog's confirming button (OK): the green primary pill with `accent_fg` text and no edge.
/// Orange stays for the one main action of a screen (Save), so OK is green, not orange.
pub fn primary(text: impl Into<String>) -> egui::Button<'static> {
    let t = Tokens::get();
    egui::Button::new(egui::RichText::new(text.into()).color(t.accent_fg)).fill(t.accent).stroke(Stroke::NONE)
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

/// Centre on `area` (the drawing area) each floating window that first appeared in this pass and
/// that egui placed itself, at the top left of the screen, because it names no position. Windows
/// that name a position, follow an anchor or were placed before (by the user, or in an earlier
/// run) keep theirs. The window's top never goes above `area`, so it never covers the title bar.
/// egui shows a new window first in an invisible sizing pass, so it never flashes at the corner.
pub fn centre_new_windows(ctx: &egui::Context, area: Rect) {
    let known: Arc<Vec<egui::Id>> = ctx.data(|d| d.get_temp(known_windows_id())).unwrap_or_default();
    let screen = ctx.content_rect();
    let auto = screen.min + vec2(AUTO_INSET, AUTO_INSET);
    let new: Vec<egui::LayerId> =
        ctx.memory(|m| m.areas().visible_layer_ids().into_iter().filter(|l| l.order == egui::Order::Middle && !known.contains(&l.id)).collect());
    for layer in new {
        let Some(mut state) = egui::AreaState::load(ctx, layer.id) else { continue };
        let (Some(at), Some(size)) = (state.pivot_pos, state.size) else { continue };
        // egui's own placement always starts a row at the top inset or a column at the left one.
        if (at.x - auto.x).abs() > 0.5 && (at.y - auto.y).abs() > 0.5 {
            continue;
        }
        let centred = Rect::from_center_size(area.center(), size);
        let top = centred.top().max(area.top()).min((screen.bottom() - size.y).max(area.top()));
        let left = centred.left().max(screen.left());
        state.set_left_top_pos(pos2(left, top));
        ctx.memory_mut(|m| m.areas_mut().set_state(layer, state));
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
    p.rect_filled(rect.shrink2(vec2(4.0, 1.0)), PILL, if hovered { c.bar_control } else { c.bar_nav });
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
