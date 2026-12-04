//! Design tokens. Colours were measured from the reference look (dark slate chrome, near-black
//! navy model space) and are CADCraft's own values; every widget reads them from here.
//!
//! Two palettes: [`Tokens::DARK`] (the original look) and [`Tokens::LIGHT`]. The interface theme
//! changes the chrome (title and tool bar, menus, palettes, tabs, command line, status bar,
//! dialogs); craneye: Light also has a light drawing area (Dark keeps the dark one), and a
//! drawing-area colour the user sets wins in both. [`Tokens::get`] returns the palette of the theme in use, which
//! [`CadApp::logic`](crate::CadApp::logic) resolves once per frame from the user's [`ThemePref`].

use std::cell::Cell;

use egui::{Color32, FontFamily, FontId, Theme, Visuals};
use serde::{Deserialize, Serialize};

/// The interface theme the user chose.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePref {
    /// Follow the operating system's light/dark appearance, live.
    System,
    /// craneye: the Craneye light design (light chrome, white cards, a light drawing area) and the
    /// default; upstream defaults to Dark.
    #[default]
    Light,
    Dark,
}

/// The theme `System` uses when the OS (or browser) reports no appearance.
pub const SYSTEM_FALLBACK: Theme = Theme::Dark;

impl ThemePref {
    pub const ALL: [ThemePref; 3] = [ThemePref::System, ThemePref::Light, ThemePref::Dark];

    pub fn as_str(self) -> &'static str {
        match self {
            ThemePref::System => "system",
            ThemePref::Light => "light",
            ThemePref::Dark => "dark",
        }
    }

    pub fn parse(s: &str) -> Option<ThemePref> {
        ThemePref::ALL.into_iter().find(|t| t.as_str().eq_ignore_ascii_case(s.trim()))
    }

    /// The theme to show, given what the OS reports (`ctx.system_theme()`).
    pub fn resolve(self, system: Option<Theme>) -> Theme {
        match self {
            ThemePref::System => system.unwrap_or(SYSTEM_FALLBACK),
            ThemePref::Light => Theme::Light,
            ThemePref::Dark => Theme::Dark,
        }
    }
}

thread_local! {
    /// The theme in use on the UI thread (set by [`set_active`] each frame).
    static ACTIVE: Cell<Theme> = const { Cell::new(Theme::Dark) };
}

/// The theme [`Tokens::get`] returns colours for.
pub fn active() -> Theme {
    ACTIVE.with(Cell::get)
}

pub fn set_active(theme: Theme) {
    ACTIVE.with(|a| a.set(theme));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tokens {
    pub chrome: Color32,
    pub chrome_dark: Color32,
    pub panel: Color32,
    pub tab_active: Color32,
    pub control: Color32,
    pub control_hover: Color32,
    pub border: Color32,
    pub canvas: Color32,
    pub grid_minor: Color32,
    pub grid_major: Color32,
    pub axis_x: Color32,
    pub axis_y: Color32,
    pub text: Color32,
    pub text_dim: Color32,
    pub text_faint: Color32,
    pub icon: Color32,
    pub icon_accent: Color32,
    pub icon_point: Color32,
    pub accent: Color32,
    pub selection: Color32,
    pub hover: Color32,
    pub grip: Color32,
    pub grip_hot: Color32,
    /// Grips of dynamic block references (AutoCAD's GRIPDYNCOLOR).
    pub grip_dyn: Color32,
    pub snap: Color32,
    /// COMPARE: objects only in this drawing, only in the other one, and the areas of change.
    pub compare_this: Color32,
    pub compare_other: Color32,
    pub compare_area: Color32,
    pub window_stroke: Color32,
    pub crossing_stroke: Color32,
    pub cmd_bg: Color32,
    pub toggle_on: Color32,
    /// Text fields and other inset (extreme) backgrounds.
    pub field: Color32,
    /// Selected text and selected list rows.
    pub select_bg: Color32,
    /// Lines and labels drawn straight onto the drawing area (UCS icon, viewport label, rubber
    /// bands): they follow the model-space background, not the interface theme.
    pub canvas_ink: Color32,
    /// The command-line history lines behind the input bar.
    pub cmd_history: Color32,
    pub cmd_border: Color32,
    /// Command-line keywords (`[Undo/Close]`) and their hover background.
    pub cmd_keyword: Color32,
    pub cmd_keyword_hover: Color32,
    /// The command-line AutoComplete list: background and the highlighted first row.
    pub list_bg: Color32,
    pub list_row: Color32,
    /// Transient warnings (status bar messages).
    pub warn: Color32,
    /// The drawing-area crosshair cursor and its pick box.
    pub crosshair: Color32,
    /// The sheet of paper on a layout tab.
    pub paper: Color32,
    // craneye: Craneye's orange, for the brand mark and at most one main action per dialog.
    pub cta: Color32,
    // craneye: text and icons drawn on top of an `accent` fill.
    pub accent_fg: Color32,
    // craneye: the Craneye design's roles (see `crate::skin`). `bar*` is the chrome (title and
    // tool bar, menu bar, tabs, status bar, Tool Sets): dark teal in Dark, light in Light.
    pub craneye: Craneye,
}

/// craneye: the roles of the Craneye design that upstream's tokens have no field for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Craneye {
    /// The chrome's background.
    pub bar: Color32,
    /// The glow the chrome fades into (the bottom of the design's sidebar, the header band).
    pub bar_glow: Color32,
    /// A resting control on the chrome (header field, icon button, command line).
    pub bar_control: Color32,
    /// A resting navigation pill on the chrome (an unselected tab or tool group).
    pub bar_nav: Color32,
    pub bar_control_hover: Color32,
    pub bar_text: Color32,
    pub bar_text_dim: Color32,
    /// Accent lines and icon details on the chrome.
    pub bar_accent: Color32,
    /// The selected group on the chrome: a light pill with a vertical gradient, top to bottom.
    pub pill_top: Color32,
    pub pill_bottom: Color32,
    /// The selected item inside it: a white pill with dark text and an orange dot.
    pub pill: Color32,
    pub pill_text: Color32,
    /// Accent lines and icon details on a pill.
    pub pill_accent: Color32,
    /// The workspace behind the cards (the design's page colour).
    pub workspace: Color32,
    /// Cards: docked palettes, dialogs, menus.
    pub card: Color32,
    /// A secondary button or segmented-control track on a card, and its text.
    pub secondary: Color32,
    pub secondary_text: Color32,
    /// The text of an unselected segment of a segmented control.
    pub segment_text: Color32,
    /// Text on the `cta` (main action) fill.
    pub cta_fg: Color32,
    /// Text on a pressed control (`toggle_on`); `accent_fg` is text on an `accent` fill.
    pub pressed_fg: Color32,
    /// Option keywords on the command line, which is a chrome control.
    pub bar_keyword: Color32,
    /// The 1 px edge of an input field (text field, number field, drop-down) on a card: at least
    /// 3:1 against the card and the workspace, so the field's boundary is visible.
    pub field_edge: Color32,
    /// The edge of the focused field; also the colour of selected text on `select_bg`.
    pub focus_edge: Color32,
}

impl Tokens {
    pub const DARK: Tokens = Tokens {
        chrome: Color32::from_rgb(0x12, 0x1b, 0x1f),
        chrome_dark: Color32::from_rgb(0x0d, 0x12, 0x14),
        panel: Color32::from_rgb(0x12, 0x1b, 0x1f), // craneye: the card
        tab_active: Color32::from_rgb(0x22, 0x3a, 0x44),
        control: Color32::from_rgb(0x22, 0x3a, 0x44),
        control_hover: Color32::from_rgb(0x3d, 0x73, 0x84),
        border: Color32::from_rgb(0x22, 0x3a, 0x44),
        canvas: Color32::from_rgb(0x22, 0x28, 0x2f),
        grid_minor: Color32::from_rgb(0x29, 0x30, 0x3a),
        grid_major: Color32::from_rgb(0x31, 0x39, 0x45),
        axis_x: Color32::from_rgb(0x56, 0x28, 0x29),
        axis_y: Color32::from_rgb(0x28, 0x4a, 0x2e),
        text: Color32::from_rgb(0xf5, 0xf5, 0xf5),
        text_dim: Color32::from_rgb(0x9e, 0xa2, 0xa4),   // craneye: neutral (ERP #9BA3A5 is tinted)
        text_faint: Color32::from_rgb(0x81, 0x85, 0x87), // craneye: neutral (ERP #7C8486 is tinted)
        icon: Color32::from_rgb(0xf5, 0xf5, 0xf5),
        icon_accent: Color32::from_rgb(0x86, 0xa7, 0xb2),
        icon_point: Color32::from_rgb(0x86, 0xa7, 0xb2),
        accent: Color32::from_rgb(0x86, 0xa7, 0xb2),
        selection: Color32::from_rgb(0x4a, 0x8f, 0xff),
        hover: Color32::from_rgb(0x9c, 0xc6, 0xff),
        grip: Color32::from_rgb(0x2f, 0x6b, 0xff),
        grip_hot: Color32::from_rgb(0xff, 0x3b, 0x3b),
        grip_dyn: Color32::from_rgb(0x26, 0xc6, 0xe8),
        snap: Color32::from_rgb(0x2f, 0xd0, 0x62),
        compare_this: Color32::from_rgb(0x4c, 0xd9, 0x7b),
        compare_other: Color32::from_rgb(0xff, 0x5c, 0x5c),
        compare_area: Color32::from_rgb(0xff, 0xb4, 0x3c),
        window_stroke: Color32::from_rgb(0x6f, 0xa8, 0xff),
        crossing_stroke: Color32::from_rgb(0x7f, 0xe0, 0x7f),
        cmd_bg: Color32::from_rgba_unmultiplied_const(0x12, 0x1b, 0x1f, 240),
        toggle_on: Color32::from_rgb(0x3d, 0x73, 0x84),
        field: Color32::from_rgb(0x0d, 0x12, 0x14),
        select_bg: Color32::from_rgb(0x2f, 0x5f, 0x6e), // craneye: darker than edge2 #3D7384 so the focus colour reads on it
        canvas_ink: Color32::from_rgb(0xa3, 0xaa, 0xb4),
        cmd_history: Color32::from_rgba_unmultiplied_const(0x0d, 0x12, 0x14, 170),
        cmd_border: Color32::from_rgb(0x3d, 0x73, 0x84),
        cmd_keyword: Color32::from_rgb(0x86, 0xa7, 0xb2),
        cmd_keyword_hover: Color32::from_rgb(0x22, 0x3a, 0x44),
        list_bg: Color32::from_rgb(0x17, 0x24, 0x2a),
        list_row: Color32::from_rgb(0x22, 0x3a, 0x44),
        warn: Color32::from_rgb(0xf5, 0xb4, 0x3c),
        crosshair: Color32::from_rgb(0xe8, 0xe8, 0xe8),
        paper: Color32::WHITE,
        cta: Color32::from_rgb(0xff, 0x55, 0x00),
        accent_fg: Color32::from_rgb(0x0d, 0x12, 0x14), // craneye: dark text on the light #86A7B2 accent
        // craneye: values from the Figma file Fmyt03DWVeMcOhihcow7es (node ids in the comments);
        // "derived" ones are not in the file (see task-1.3-report.md).
        craneye: Craneye {
            bar: Color32::from_rgb(0x0d, 0x12, 0x14),               // 29:5476
            bar_glow: Color32::from_rgb(0x0d, 0x50, 0x65),          // 29:5476 gradient end, 29:4414
            bar_control: Color32::from_rgb(0x0f, 0x45, 0x53),       // 29:5954
            bar_nav: Color32::from_rgb(0x05, 0x22, 0x29),           // 29:2018 rgba(0,44,54,0.62) over the chrome
            bar_control_hover: Color32::from_rgb(0x17, 0x55, 0x65), // derived: a step lighter than bar_control; #C4C4C4 on it is 4.8:1
            bar_text: Color32::WHITE,                               // 29:2020
            bar_text_dim: Color32::from_rgb(0xc4, 0xc4, 0xc4),      // brand grey 9:282 (neutral; Figma's #A5C3CA is tinted)
            bar_accent: Color32::from_rgb(0x86, 0xa7, 0xb2),        // brand green tint 9:287 (the green step readable on the chrome)
            pill_top: Color32::from_rgb(0xf4, 0xfb, 0xff),          // I29:5476;29:4686
            pill_bottom: Color32::from_rgb(0x9e, 0xc7, 0xd3),       // I29:5476;29:4686
            pill: Color32::WHITE,                                   // 29:4059
            pill_text: Color32::from_rgb(0x0b, 0x26, 0x2c),         // 29:4061
            pill_accent: Color32::from_rgb(0x0d, 0x50, 0x65),       // brand green (interactive), not Figma's link teal
            workspace: Color32::from_rgb(0x0d, 0x12, 0x14),
            card: Color32::from_rgb(0x12, 0x1b, 0x1f),
            secondary: Color32::from_rgb(0x22, 0x3a, 0x44),
            secondary_text: Color32::from_rgb(0xf5, 0xf5, 0xf5),
            segment_text: Color32::from_rgb(0x9e, 0xa2, 0xa4),
            cta_fg: Color32::from_rgb(0x0d, 0x12, 0x14), // derived: white on #FF5500 is 3.2:1
            pressed_fg: Color32::from_rgb(0xf5, 0xf5, 0xf5),
            bar_keyword: Color32::from_rgb(0xcf, 0xdc, 0xe0), // brand green tint 9:289; #86A7B2 is 4.1:1 on bar_control
            field_edge: Color32::from_rgb(0x5e, 0x7a, 0x83),  // derived: grey-green, 3.8:1 on the dark card
            focus_edge: Color32::from_rgb(0xcf, 0xdc, 0xe0),  // brand green tint 9:289 (#86A7B2 is 2:1 as selected text)
        },
    };

    /// White cards with dark text (craneye: under light chrome, `craneye.bar*`), and a light drawing
    /// area: white model space with the grid, axes, crosshair and drawn-on lines of
    /// [`Tokens::with_model_background`] for it. Selection, grips, snap markers, selection windows
    /// and paper are [`Tokens::DARK`]'s.
    pub const LIGHT: Tokens = Tokens {
        // craneye: the Craneye light design (Figma Fmyt03DWVeMcOhihcow7es light frames, owner
        // ruling 2026-12-03): light chrome, white cards on a pale workspace, a light drawing area.
        // Green #0D5065 is the interactive colour and secondary text is a neutral grey (owner
        // rulings over Figma's #0A86A1 links and #5E777C captions).
        // craneye: the drawing area is a light grey (#E4E9EC) so it reads against the white cards
        // (1.22:1 to white; the ink on it is 6.7:1), and its grid is stronger than on white: minor
        // lines 9% and major 20% towards black (`with_model_background`).
        canvas: Color32::from_rgb(0xe4, 0xe9, 0xec),
        grid_minor: Color32::from_rgb(0xcf, 0xd4, 0xd7),
        grid_major: Color32::from_rgb(0xb6, 0xba, 0xbd),
        axis_x: Color32::from_rgb(0xde, 0xb2, 0xb4),
        axis_y: Color32::from_rgb(0xae, 0xd8, 0xb8),
        // craneye: upstream's selection, hover, grip, snap and compare colours are made for a dark
        // drawing area (the snap green is 1.7:1 on this grey); these are the same hues darkened to
        // 3:1 or more on it.
        selection: Color32::from_rgb(0x2b, 0x6b, 0xe0),
        hover: Color32::from_rgb(0x3f, 0x7b, 0xe0),
        grip: Color32::from_rgb(0x1f, 0x4f, 0xd8),
        grip_hot: Color32::from_rgb(0xd4, 0x2a, 0x2a),
        grip_dyn: Color32::from_rgb(0x0b, 0x7f, 0x99),
        snap: Color32::from_rgb(0x19, 0x8a, 0x40),
        compare_this: Color32::from_rgb(0x19, 0x8a, 0x40),
        compare_other: Color32::from_rgb(0xd4, 0x2a, 0x2a),
        compare_area: Color32::from_rgb(0xa8, 0x64, 0x00),
        window_stroke: Color32::from_rgb(0x2b, 0x6b, 0xe0),
        crossing_stroke: Color32::from_rgb(0x2a, 0x8a, 0x2a),
        canvas_ink: Color32::from_rgb(0x47, 0x50, 0x5c),
        crosshair: Color32::from_rgb(0x20, 0x20, 0x20),
        chrome: Color32::WHITE,
        chrome_dark: Color32::from_rgb(0xe9, 0xf1, 0xf4), // 29:4414
        panel: Color32::WHITE,                            // 49:3889
        tab_active: Color32::WHITE,
        control: Color32::from_rgb(0xeb, 0xf0, 0xf1),       // 49:2658
        control_hover: Color32::from_rgb(0xdc, 0xe8, 0xec), // derived: one step darker than control
        // craneye: the card and panel edge, 1.8:1 on white and 1.3:1 on the workspace (the brand
        // tint #CFDCE0 was 1.2:1, so cards had no visible edge).
        border: Color32::from_rgb(0xb4, 0xc6, 0xcc),
        text: Color32::from_rgb(0x0d, 0x12, 0x14),
        text_dim: Color32::from_rgb(0x5e, 0x62, 0x64),   // derived: neutral (ERP #5B6366 is tinted)
        text_faint: Color32::from_rgb(0x6a, 0x6d, 0x6f), // derived: neutral, 4.5:1 on the workspace
        icon: Color32::from_rgb(0x0d, 0x12, 0x14),
        icon_accent: Color32::from_rgb(0x0d, 0x50, 0x65),
        icon_point: Color32::from_rgb(0x0d, 0x50, 0x65),
        accent: Color32::from_rgb(0x0d, 0x50, 0x65),
        cmd_bg: Color32::from_rgba_unmultiplied_const(0xff, 0xff, 0xff, 240),
        toggle_on: Color32::from_rgb(0x9e, 0xc7, 0xd3), // the selected group's fill, I29:5476;29:4686
        field: Color32::from_rgb(0xf2, 0xf6, 0xf7),     // derived: between card and control
        select_bg: Color32::from_rgb(0xcd, 0xe6, 0xee), // derived: light tint of pill_bottom
        cmd_history: Color32::from_rgba_unmultiplied_const(0xe9, 0xf1, 0xf4, 220),
        cmd_border: Color32::from_rgb(0x86, 0xa7, 0xb2),
        cmd_keyword: Color32::from_rgb(0x0d, 0x50, 0x65),
        cmd_keyword_hover: Color32::from_rgb(0xdc, 0xe8, 0xec),
        list_bg: Color32::WHITE,
        list_row: Color32::from_rgb(0xeb, 0xf0, 0xf1),
        warn: Color32::from_rgb(0x96, 0x5f, 0x00), // craneye: ERP amber (180,115,10) is 3.9:1 on this panel; same hue, darker
        accent_fg: Color32::WHITE,                 // white on the green accent
        craneye: Craneye {
            // craneye: darker than Figma's #E9F1F4 (29:4414, 1.14:1 to the white cards) so the cards
            // and the drawing area stand out: 1.32:1 to white, text_dim on it 4.7:1.
            workspace: Color32::from_rgb(0xd8, 0xe2, 0xe7),
            card: Color32::WHITE,                                // 49:3889
            secondary: Color32::from_rgb(0xeb, 0xf0, 0xf1),      // 49:2658
            secondary_text: Color32::from_rgb(0x0d, 0x50, 0x65), // 29:4432
            segment_text: Color32::from_rgb(0x0d, 0x50, 0x65),   // derived: Figma's #417E92 is 3.9:1 on the track
            pressed_fg: Color32::from_rgb(0x0d, 0x12, 0x14),
            field_edge: Color32::from_rgb(0x5f, 0x77, 0x7d), // derived: grey-green between brand #86A7B2 and #3D7384, 3.6:1 on the workspace
            focus_edge: Color32::from_rgb(0x0d, 0x50, 0x65), // the accent green
            // The light chrome: white bars with dark text and icons, green details, the selected
            // item a light grey pill (derived from the light frames' sidebar and brand greys).
            bar: Color32::WHITE,
            bar_glow: Color32::from_rgb(0xf5, 0xf5, 0xf5), // brand grey #F5F5F5
            bar_control: Color32::from_rgb(0xf2, 0xf4, 0xf5),
            bar_nav: Color32::from_rgb(0xee, 0xf2, 0xf4), // craneye: a visible resting pill (white vanished on the white chrome)
            bar_control_hover: Color32::from_rgb(0xe6, 0xeb, 0xec),
            bar_text: Color32::from_rgb(0x0d, 0x12, 0x14),
            bar_text_dim: Color32::from_rgb(0x5e, 0x62, 0x64),
            bar_accent: Color32::from_rgb(0x0d, 0x50, 0x65),
            pill_top: Color32::from_rgb(0xf2, 0xf5, 0xf6),
            pill_bottom: Color32::from_rgb(0xe3, 0xe9, 0xeb),
            pill: Color32::from_rgb(0xe8, 0xed, 0xee),
            pill_text: Color32::from_rgb(0x0d, 0x12, 0x14),
            pill_accent: Color32::from_rgb(0x0d, 0x50, 0x65),
            bar_keyword: Color32::from_rgb(0x0d, 0x50, 0x65),
            ..Tokens::DARK.craneye
        },
        ..Tokens::DARK
    };

    /// The palette of `theme`.
    pub fn of(theme: Theme) -> Tokens {
        match theme {
            Theme::Dark => Tokens::DARK,
            Theme::Light => Tokens::LIGHT,
        }
    }

    /// The palette of the theme in use, with the user's drawing-area colours ([`set_canvas`]).
    pub fn get() -> Tokens {
        // craneye: as seen from the surface being painted (`with_surface`).
        CANVAS.with(Cell::get).over(Tokens::of(active())).on(SURFACE.with(Cell::get))
    }

    /// These tokens with `bg` as the model-space background: the grid, axes, crosshair and the
    /// lines drawn on the drawing area are recomputed to stay visible on it.
    pub fn with_model_background(self, bg: Color32) -> Tokens {
        let light = luminance(bg) > 0.5;
        let ink = if light { Color32::BLACK } else { Color32::WHITE };
        // craneye: a light ground takes a stronger grid (9% / 20%) than upstream's 5% / 11%, which
        // vanished on grey.
        let (minor, major) = if light { (0.09, 0.20) } else { (0.05, 0.11) };
        Tokens {
            canvas: bg,
            grid_minor: mix(bg, ink, minor),
            grid_major: mix(bg, ink, major),
            axis_x: mix(bg, Color32::from_rgb(0xd0, 0x30, 0x30), 0.3),
            axis_y: mix(bg, Color32::from_rgb(0x30, 0xb0, 0x40), 0.3),
            canvas_ink: if light { Color32::from_rgb(0x47, 0x50, 0x5c) } else { Tokens::DARK.canvas_ink },
            crosshair: crosshair_color(bg),
            ..self
        }
    }
}

/// craneye: the surface something is painted on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Surface {
    #[default]
    Content,
    Bar,
    Pill,
}

thread_local! {
    /// craneye: the surface the UI thread is painting on (set by [`with_surface`]).
    static SURFACE: Cell<Surface> = const { Cell::new(Surface::Content) };
}

/// craneye: run `f` with [`Tokens::get`] reading the palette of `surface`, then restore the
/// previous one.
pub fn with_surface<R>(surface: Surface, f: impl FnOnce() -> R) -> R {
    /// Puts the previous surface back when dropped, also when `f` panics (the frame guard in
    /// `fault.rs` catches panics, and the next frame must not paint with the chrome palette).
    struct Restore(Surface);
    impl Drop for Restore {
        fn drop(&mut self) {
            SURFACE.with(|s| s.set(self.0));
        }
    }
    let _restore = Restore(SURFACE.with(|s| s.replace(surface)));
    f()
}

impl Tokens {
    /// craneye: these tokens as seen by code painting on `surface`: the chrome (`bar*`) and the
    /// selected pill of this palette; the drawing-area colours never change.
    pub fn on(self, surface: Surface) -> Tokens {
        let c = self.craneye;
        match surface {
            Surface::Content => self,
            Surface::Bar => Tokens {
                chrome: c.bar,
                chrome_dark: c.bar,
                panel: c.bar,
                tab_active: c.pill,
                control: c.bar_control,
                control_hover: c.bar_control_hover,
                border: c.bar_nav,
                text: c.bar_text,
                text_dim: c.bar_text_dim,
                text_faint: c.bar_text_dim,
                icon: c.bar_text,
                icon_accent: c.bar_accent,
                icon_point: c.bar_accent,
                accent: c.bar_accent,
                // A pressed control on the chrome takes the selected group's look.
                toggle_on: c.pill_bottom,
                field: c.bar_control,
                select_bg: c.bar_control_hover,
                cmd_bg: c.bar_control,
                cmd_history: Color32::from_rgba_unmultiplied(c.bar.r(), c.bar.g(), c.bar.b(), 220),
                cmd_border: c.bar_control_hover,
                cmd_keyword: c.bar_keyword,
                cmd_keyword_hover: c.bar_control_hover,
                list_bg: c.bar,
                list_row: c.bar_control,
                // The amber that reads on this chrome: Dark's on dark chrome, Light's on light.
                warn: if luminance(c.bar) > 0.5 { Tokens::LIGHT.warn } else { Tokens::DARK.warn },
                // Text on the `bar_accent` fill: dark on Dark's light accent, white on Light's green.
                accent_fg: if luminance(c.bar_accent) > 0.5 { c.pill_text } else { Color32::WHITE },
                craneye: Craneye { pressed_fg: c.pill_text, ..c },
                ..self
            },
            Surface::Pill => {
                let l = Tokens::LIGHT;
                Tokens {
                    chrome: c.pill,
                    chrome_dark: c.pill,
                    panel: c.pill,
                    tab_active: c.pill,
                    control: l.control,
                    control_hover: l.control_hover,
                    border: Color32::from_rgb(0xcf, 0xdc, 0xe0), // craneye: the brand tint; the card edge (`LIGHT.border`) is darker
                    text: c.pill_text,
                    text_dim: l.text_dim,
                    text_faint: l.text_faint,
                    icon: c.pill_text,
                    icon_accent: c.pill_accent,
                    icon_point: c.pill_accent,
                    accent: c.pill_accent,
                    toggle_on: l.toggle_on,
                    field: l.field,
                    select_bg: l.select_bg,
                    warn: l.warn,
                    accent_fg: l.accent_fg,
                    craneye: Craneye { pressed_fg: l.craneye.pressed_fg, ..c },
                    ..self
                }
            }
        }
    }
}

/// The thin crosshair and pickbox contrast with the surface under their centre.
pub(crate) fn crosshair_color(background: Color32) -> Color32 {
    if luminance(background) > 0.5 { Color32::from_rgb(0x20, 0x20, 0x20) } else { Tokens::DARK.crosshair }
}

/// The user's drawing-area preferences (Options ▸ Display and Drafting); `None` keeps the theme's
/// colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Canvas {
    pub model: Option<Color32>,
    pub paper: Option<Color32>,
    /// The side of an object snap marker, in points.
    pub snap_marker: f32,
    /// The colour selected objects are highlighted in.
    pub selection: Option<Color32>,
}

/// The default object snap marker size.
pub const SNAP_MARKER: f32 = 11.0;

impl Default for Canvas {
    fn default() -> Self {
        Canvas { model: None, paper: None, snap_marker: SNAP_MARKER, selection: None }
    }
}

impl Canvas {
    fn over(self, t: Tokens) -> Tokens {
        let t = match self.model {
            Some(bg) => t.with_model_background(bg),
            None => t,
        };
        Tokens { paper: self.paper.unwrap_or(t.paper), selection: self.selection.unwrap_or(t.selection), ..t }
    }
}

thread_local! {
    /// The drawing-area preferences in use on the UI thread (set by [`set_canvas`] each frame).
    static CANVAS: Cell<Canvas> = Cell::new(Canvas::default());
}

pub fn set_canvas(c: Canvas) {
    CANVAS.with(|v| v.set(c));
}

/// Half the side of an object snap marker, in points.
pub fn snap_marker_half() -> f32 {
    CANVAS.with(Cell::get).snap_marker / 2.0
}

/// craneye: the area around the sheet on a layout: upstream's grey in Dark, a light grey in Light
/// (owner ruling 2026-12-03: Light is light all over).
pub fn paper_surround() -> Color32 {
    if active() == Theme::Light { Color32::from_rgb(0xd5, 0xd9, 0xde) } else { Color32::from_rgb(0x50, 0x57, 0x63) }
}

/// craneye: text drawn on `bg` in canvas ink: the light canvas ink on a dark ground, the dark one
/// on a light ground (the viewport label over a layout's surround).
pub fn ink_on(bg: Color32) -> Color32 {
    if luminance(bg) > 0.5 { Color32::from_rgb(0x47, 0x50, 0x5c) } else { Tokens::DARK.canvas_ink }
}

/// Relative luminance of `c` (0 black … 1 white).
pub fn luminance(c: Color32) -> f32 {
    (0.299 * f32::from(c.r()) + 0.587 * f32::from(c.g()) + 0.114 * f32::from(c.b())) / 255.0
}

/// `a` moved the fraction `f` towards `b`.
pub fn blend(a: Color32, b: Color32, f: f32) -> Color32 {
    mix(a, b, f)
}

/// `a` moved the fraction `f` towards `b`.
fn mix(a: Color32, b: Color32, f: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * f).round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

pub fn small() -> FontId {
    FontId::new(11.5, FontFamily::Proportional)
}
pub fn body() -> FontId {
    FontId::new(12.5, FontFamily::Proportional)
}
pub fn mono() -> FontId {
    FontId::new(12.0, FontFamily::Monospace)
}

/// Load a system UI font at run time when one is installed (not bundled), else keep egui's
/// bundled bounded Latin/icon faces (`default_fonts` + `monochrome_emoji_fonts`, enabled in the
/// workspace manifest for native and web); then CJK fonts after the Latin ones, so Latin text
/// keeps its look, in every interface
/// language: file, layout and layer names can be Japanese or Chinese whatever the interface
/// shows (#513). In a Chinese interface (`language` "zh…") the Chinese font comes first, else a
/// Japanese one, so names take their own glyph forms; in an Arabic interface an installed
/// Arabic font follows, and in a Tamil one an installed Tamil font ([`tamil_font`]). The
/// embedded Georgian face loads in every language, so the language picker can show ქართული. A
/// font embedded from craft-fonts comes
/// last, for systems without any (and the web build, which has no system fonts). A Korean
/// interface adds a Hangul font only when the CJK font found doesn't cover Hangul
/// ([`korean_font`]).
pub fn install_fonts(ctx: &egui::Context, language: &str) {
    crate::mtext_editor::install_diameter_glyph(ctx);
    let mut fonts = egui::FontDefinitions::default();
    let mut added: Vec<(String, std::sync::Arc<egui::FontData>)> = Vec::new();
    #[cfg(not(target_arch = "wasm32"))]
    let chinese = language.starts_with("zh");
    #[cfg(not(target_arch = "wasm32"))]
    {
        for path in installed(system_ui_candidates()) {
            // A Vietnamese interface takes the first one with its letters.
            if language == "vi" && vietnamese_font() != Some(path.as_path()) {
                continue;
            }
            // craneye: the file's bytes are shared between contexts (`shared_font`), not read again for each.
            if let Some(bytes) = shared_font(&path) {
                fonts.font_data.insert("system-ui".into(), std::sync::Arc::new(egui::FontData::from_blob(bytes, 0)));
                if let Some(f) = fonts.families.get_mut(&FontFamily::Proportional) {
                    f.insert(0, "system-ui".into());
                }
                // Keep Hack first in Monospace, then use the system face for glyphs Hack lacks.
                if let Some(f) = fonts.families.get_mut(&FontFamily::Monospace) {
                    let at = f.iter().position(|name| name == "Hack").map_or(0, |i| i + 1);
                    f.insert(at, "system-ui".into());
                }
                break;
            }
        }
        let mut paths: Vec<&std::path::Path> = Vec::new();
        if !chinese {
            paths.extend(japanese_font());
        }
        paths.extend(cjk_font());
        paths.dedup();
        added.extend(
            paths
                .into_iter()
                .filter_map(shared_font) // craneye: shared, not read again for each context
                .enumerate()
                .map(|(i, bytes)| (format!("system-cjk-{i}"), std::sync::Arc::new(egui::FontData::from_blob(bytes, 0)))),
        );
        // العربية: an installed Arabic face after the Latin ones (egui's bundled faces carry no
        // Arabic glyphs), for the Arabic interface.
        if language == "ar"
            && let Some(bytes) = arabic_font().and_then(shared_font)
        // craneye: shared
        {
            added.push(("system-arabic".into(), std::sync::Arc::new(egui::FontData::from_blob(bytes, 0))));
        }
        // தமிழ்: likewise an installed Tamil face, for the Tamil interface.
        if language == "ta"
            && let Some(bytes) = tamil_font().and_then(shared_font)
        // craneye: shared
        {
            added.push(("system-tamil".into(), std::sync::Arc::new(egui::FontData::from_blob(bytes, 0))));
        }
    }
    let embedded: Vec<_> = cadcraft_fonts::CRAFT_FONTS.iter().collect();
    added.extend(
        embedded_ui_faces(&embedded, language)
            .into_iter()
            .map(|f| (format!("craft-{}", f.stem()), std::sync::Arc::new(egui::FontData::from_static(f.bytes)))),
    );
    // Korean: Noto Sans CJK and most CJK fonts above already cover Hangul; else a Hangul font.
    if language == "ko"
        && !cjk_covers_hangul()
        && let Some(face) = korean_font()
    {
        // craneye: the face's own bytes, shared instead of copied for each context.
        let data = egui::FontData::from_blob(face.bytes.clone(), face.index);
        added.push(("korean-ui".into(), std::sync::Arc::new(data)));
    }
    for (name, data) in added {
        fonts.font_data.insert(name.clone(), data);
        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            if let Some(f) = fonts.families.get_mut(&family) {
                f.push(name.clone());
            }
        }
    }
    // `default_fonts` supplies Ubuntu-Light (Proportional) and Hack (Monospace). Hack also
    // carries the modifier symbols (⇧) that proportional shortcut labels use; keep it as a
    // bounded late fallback when Ubuntu-Light lacks one. The monochrome emoji face (enabled by
    // `monochrome_emoji_fonts`) supplies ⌘ in both families.
    if fonts.font_data.contains_key("Hack")
        && let Some(f) = fonts.families.get_mut(&FontFamily::Proportional)
        && !f.iter().any(|name| name == "Hack")
    {
        f.push("Hack".into());
    }
    // craneye: Zalando Sans leads the interface (Proportional) family; every other face stays
    // behind it as the fallback for glyphs it lacks (scripts, modifier symbols). Monospace
    // (the command line and coordinates) keeps upstream's face.
    fonts
        .font_data
        .insert(crate::typeface::ZALANDO_SANS_NAME.into(), std::sync::Arc::new(egui::FontData::from_static(crate::typeface::ZALANDO_SANS)));
    if let Some(f) = fonts.families.get_mut(&FontFamily::Proportional) {
        f.insert(0, crate::typeface::ZALANDO_SANS_NAME.into());
    }
    crate::skin::install_weights(&mut fonts); // craneye: semibold and bold for titles
    craft_ui::fonts::load(ctx, fonts);
}

/// The system interface fonts [`install_fonts`] looks for, in order; it loads the first installed
/// one ahead of egui's bundled faces.
#[cfg(not(target_arch = "wasm32"))]
fn system_ui_candidates() -> &'static [&'static str] {
    if cfg!(target_os = "macos") {
        &["/System/Library/Fonts/SFNS.ttf", "/System/Library/Fonts/Helvetica.ttc", "/Library/Fonts/Arial.ttf"]
    } else if cfg!(windows) {
        &["C:\\Windows\\Fonts\\segoeui.ttf", "C:\\Windows\\Fonts\\arial.ttf"]
    } else {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
        ]
    }
}

/// The first of the `installed` interface fonts (see [`installed`]: the candidates' own paths,
/// then the same files found elsewhere) that, for the Vietnamese interface, has the Vietnamese
/// letters: the system interface font [`install_fonts`] loads ahead of egui's faces.
#[cfg(not(target_arch = "wasm32"))]
fn ui_font_choice(
    installed: impl IntoIterator<Item = std::path::PathBuf>,
    vietnamese: bool,
    has_vietnamese: impl Fn(&std::path::Path) -> bool,
) -> Option<std::path::PathBuf> {
    installed.into_iter().find(|p| !vietnamese || has_vietnamese(p))
}

/// Whether `face` has every letter Vietnamese adds to Latin: the tone-marked vowels of Latin
/// Extended Additional (U+1EA0–U+1EF9), and ơ, ư, đ.
#[cfg(not(target_arch = "wasm32"))]
fn covers_vietnamese(face: &cadcraft_fonts::ttf::Face) -> bool {
    ('\u{1ea0}'..='\u{1ef9}').chain(['ơ', 'Ơ', 'ư', 'Ư', 'đ', 'Đ']).all(|c| face.has_glyph(c))
}

/// The system interface font the Vietnamese interface takes: the first installed one of
/// [`system_ui_candidates`] (where [`install_fonts`] looks, its usual path or elsewhere) whose first face (the one egui uses) has every Vietnamese letter.
/// Segoe UI, Arial, SF, DejaVu Sans and Noto Sans do; egui's bundled faces stop at Latin
/// Extended-A, so without one the interface stays English (as the web build does). Checked once.
pub fn vietnamese_font() -> Option<&'static std::path::Path> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static FOUND: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
        FOUND
            .get_or_init(|| {
                let has_vietnamese = |p: &std::path::Path| {
                    read_capped(p, MAX_UI_FONT_BYTES)
                        .and_then(|bytes| cadcraft_fonts::ttf::faces(&std::sync::Arc::new(bytes)).into_iter().next())
                        .is_some_and(|face| covers_vietnamese(&face))
                };
                ui_font_choice(installed(system_ui_candidates()), true, has_vietnamese)
            })
            .as_deref()
    }
    #[cfg(target_arch = "wasm32")]
    None
}

/// Whether the interface in `language` shows the Vietnamese letters (Tiếng Việt in the language
/// picker): the Vietnamese interface with [`vietnamese_font`], any other when the system interface
/// font it loads is that one.
pub fn shows_vietnamese(language: &str) -> bool {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let loaded = || ui_font_choice(installed(system_ui_candidates()), false, |_| true);
        vietnamese_font().is_some_and(|v| language == "vi" || loaded().is_some_and(|p| p == v))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = language;
        false
    }
}

/// The faces `build.rs` embedded from craft-fonts that the interface loads, in order: every CJK
/// face, because file, layout and layer names can be Japanese or Chinese whatever the interface
/// shows (#513), with the interface's own face leading. A sans-serif face reads best, and a
/// Chinese interface takes the face with its own glyphs ahead of a Japanese one — a Japanese face
/// shares most ideographs but lacks the simplified-only ones (图 园 测), which would be tofu.
/// The Georgian face follows in every language (egui's bundled faces carry no Georgian glyphs, and
/// the picker names the language ქართული); العربية adds its Arabic face after those, and தமிழ்
/// its Tamil face.
fn embedded_ui_faces<'a>(faces: &[&'a cadcraft_fonts::CraftFont], language: &str) -> Vec<&'a cadcraft_fonts::CraftFont> {
    let cjk = |f: &&cadcraft_fonts::CraftFont| f.style == "Regular" && f.scripts.iter().any(|s| matches!(*s, "Jpan" | "Hans" | "Hant"));
    let mut out: Vec<_> = faces.iter().copied().filter(cjk).collect();
    out.sort_by_key(|f| !f.family.contains("Gothic") && !f.family.contains("Sans"));
    if language.starts_with("zh") {
        out.sort_by_key(|f| !f.scripts.contains(&"Hans"));
    }
    out.extend(faces.iter().copied().filter(|f| f.style == "Regular" && f.scripts.contains(&"Geor")));
    if language == "ar" {
        out.extend(faces.iter().copied().filter(|f| f.style == "Regular" && f.scripts.contains(&"Arab")));
    }
    if language == "ta" {
        out.extend(faces.iter().copied().filter(|f| f.style == "Regular" && f.scripts.contains(&"Taml")));
    }
    out
}

/// Largest interface font file read or embedded face copied (CJK collections are 15–60 MB).
const MAX_UI_FONT_BYTES: u64 = 96 * 1024 * 1024;

/// Whether `path` is a font file [`read_capped`] can take: it opens and holds 1 byte to
/// [`MAX_UI_FONT_BYTES`]. The font finders keep the first candidate that passes, so an empty,
/// oversized or unreadable one doesn't hide the readable ones after it.
#[cfg(not(target_arch = "wasm32"))]
fn openable(path: &std::path::Path) -> bool {
    std::fs::File::open(path).and_then(|f| f.metadata()).is_ok_and(|m| m.is_file() && m.len() > 0 && m.len() <= MAX_UI_FONT_BYTES)
}

/// The first of `candidates` ([`installed`]) that is [`openable`].
#[cfg(not(target_arch = "wasm32"))]
fn first_font(candidates: &[&str]) -> Option<std::path::PathBuf> {
    installed(candidates).find(|p| openable(p))
}

#[cfg(not(target_arch = "wasm32"))]
fn read_capped(path: &std::path::Path, max: u64) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len == 0 || len > max {
        return None;
    }
    // Enforce the cap during the read too, even if the file grows after metadata was read.
    let mut bytes = Vec::new();
    file.take(max.saturating_add(1)).read_to_end(&mut bytes).ok()?;
    (!bytes.is_empty() && bytes.len() as u64 <= max).then_some(bytes)
}

/// craneye: the bytes of the system font file at `path` ([`read_capped`]), one copy for every
/// egui context that shows it. Upstream read the file again for each `install_fonts` call, so every
/// context held its own copy of every system font (about 70 MB with the macOS CJK faces), and the
/// tests that make a context per case ran the machine out of memory: craft-ui's runtime keeps an
/// installed context alive after its first pass. The copy is dropped with the last context using it.
#[cfg(not(target_arch = "wasm32"))]
fn shared_font(path: &std::path::Path) -> Option<std::sync::Arc<Vec<u8>>> {
    type Read = Vec<(std::path::PathBuf, std::sync::Weak<Vec<u8>>)>;
    static READ: std::sync::Mutex<Read> = std::sync::Mutex::new(Vec::new());
    let mut read = READ.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    read.retain(|(_, bytes)| bytes.strong_count() > 0);
    if let Some(bytes) = read.iter().find(|(p, _)| p == path).and_then(|(_, bytes)| bytes.upgrade()) {
        return Some(bytes);
    }
    let bytes = std::sync::Arc::new(read_capped(path, MAX_UI_FONT_BYTES)?);
    read.push((path.to_path_buf(), std::sync::Arc::downgrade(&bytes)));
    Some(bytes)
}

/// The files among `candidates` this system has: those at their absolute paths (where the OS or
/// common packages put fonts), then the files with the same stems wherever the system keeps its
/// fonts (NixOS, Guix and Flatpak keep them outside /usr/share/fonts; the fonts crate looks where
/// fontconfig does, #674).
#[cfg(not(target_arch = "wasm32"))]
fn installed<'a>(candidates: &'a [&'a str]) -> impl Iterator<Item = std::path::PathBuf> + 'a {
    // The usual places first: the font database is only asked when a caller needs more than they
    // hold, because its first use walks every font directory on the machine.
    let direct = candidates.iter().map(std::path::PathBuf::from).filter(|p| p.is_file());
    let mut seen: Vec<std::path::PathBuf> = Vec::new();
    let by_stem =
        candidates.iter().filter_map(|c| std::path::Path::new(c).file_stem()?.to_str()).filter_map(cadcraft_fonts::ttf::installed_font_path).filter(
            move |p| {
                !candidates.iter().any(|c| std::path::Path::new(c) == p) && !seen.contains(p) && {
                    seen.push(p.clone());
                    true
                }
            },
        );
    direct.chain(by_stem)
}

/// An installed font with Chinese characters, for the Chinese interface; fonts are never bundled
/// (only looked for where the OS or common packages put them). Checked once.
pub fn cjk_font() -> Option<&'static std::path::Path> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static FOUND: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
        FOUND
            .get_or_init(|| {
                let candidates: &[&str] = if cfg!(target_os = "macos") {
                    &["/System/Library/Fonts/PingFang.ttc", "/System/Library/Fonts/STHeiti Light.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"]
                } else if cfg!(windows) {
                    &["C:\\Windows\\Fonts\\msyh.ttc", "C:\\Windows\\Fonts\\msyh.ttf", "C:\\Windows\\Fonts\\simsun.ttc"]
                } else {
                    &[
                        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
                        "/usr/share/fonts/opentype/noto/NotoSansCJKsc-Regular.otf",
                        "/usr/local/share/fonts/noto/NotoSansCJK-Regular.ttc",
                        "/usr/share/fonts/truetype/wqy/wqy-microhei.ttc",
                        "/usr/share/fonts/wqy-microhei/wqy-microhei.ttc",
                        "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
                        "/usr/share/fonts/truetype/droid/DroidSansFallbackFull.ttf",
                    ]
                };
                first_font(candidates)
            })
            .as_deref()
    }
    #[cfg(target_arch = "wasm32")]
    None
}

/// An installed font with Arabic glyphs, for the العربية interface; fonts are never bundled
/// (only looked for where the OS or common packages put them). Checked once.
pub fn arabic_font() -> Option<&'static std::path::Path> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static FOUND: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
        FOUND
            .get_or_init(|| {
                let candidates: &[&str] = if cfg!(target_os = "macos") {
                    &[
                        "/System/Library/Fonts/GeezaPro.ttc",
                        "/System/Library/Fonts/Supplemental/Geeza Pro.ttf",
                        "/System/Library/Fonts/Supplemental/Al Nile.ttc",
                        "/System/Library/Fonts/Supplemental/Baghdad.ttf",
                    ]
                } else if cfg!(windows) {
                    &[
                        "C:\\Windows\\Fonts\\segoeui.ttf",
                        "C:\\Windows\\Fonts\\tahoma.ttf",
                        "C:\\Windows\\Fonts\\trado.ttf",
                        "C:\\Windows\\Fonts\\arabtype.ttf",
                        "C:\\Windows\\Fonts\\arial.ttf",
                    ]
                } else {
                    &[
                        "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
                        "/usr/share/fonts/noto/NotoSansArabic-Regular.ttf",
                        "/usr/share/fonts/opentype/noto/NotoSansArabic-Regular.ttf",
                        "/usr/share/fonts/truetype/noto/NotoNaskhArabic-Regular.ttf",
                        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                        "/usr/share/fonts/TTF/DejaVuSans.ttf",
                        "/usr/share/fonts/truetype/amiri/Amiri-Regular.ttf",
                        "/usr/share/fonts/truetype/kacst/KacstOne.ttf",
                    ]
                };
                first_font(candidates)
            })
            .as_deref()
    }
    #[cfg(target_arch = "wasm32")]
    None
}

/// The Tamil letters the Tamil interface shows: its catalog and its own name.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn tamil_letters() -> &'static std::collections::BTreeSet<char> {
    static LETTERS: std::sync::OnceLock<std::collections::BTreeSet<char>> = std::sync::OnceLock::new();
    LETTERS.get_or_init(|| {
        include_str!("i18n/ta.tsv")
            .lines()
            .filter(|line| !line.starts_with('#'))
            .filter_map(|line| line.split('\t').nth(2))
            .flat_map(str::chars)
            .chain("தமிழ்".chars())
            .filter(|c| ('\u{0b80}'..='\u{0bff}').contains(c))
            .collect()
    })
}

/// Whether `face` has every Tamil letter the Tamil interface shows (rejects malformed fonts and
/// faces without Tamil).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn covers_tamil(face: &cadcraft_fonts::ttf::Face) -> bool {
    tamil_letters().iter().all(|c| face.has_glyph(*c))
}

/// An installed font with the Tamil letters, for the தமிழ் interface; fonts are never bundled
/// (only looked for where the OS or common packages put them). The file's first face, the one
/// egui uses, must have every Tamil letter the interface shows. Checked once.
pub fn tamil_font() -> Option<&'static std::path::Path> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static FOUND: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
        FOUND
            .get_or_init(|| {
                let candidates: &[&str] = if cfg!(target_os = "macos") {
                    &[
                        "/System/Library/Fonts/Supplemental/Tamil Sangam MN.ttc",
                        "/System/Library/Fonts/Tamil Sangam MN.ttc",
                        "/System/Library/Fonts/Supplemental/Tamil MN.ttc",
                        "/System/Library/Fonts/Supplemental/InaiMathi-MN.ttc",
                    ]
                } else if cfg!(windows) {
                    &[
                        "C:\\Windows\\Fonts\\Nirmala.ttc",
                        "C:\\Windows\\Fonts\\Nirmala.ttf",
                        "C:\\Windows\\Fonts\\latha.ttf",
                        "C:\\Windows\\Fonts\\vijaya.ttf",
                    ]
                } else {
                    &[
                        "/usr/share/fonts/truetype/noto/NotoSansTamil-Regular.ttf",
                        "/usr/share/fonts/noto/NotoSansTamil-Regular.ttf",
                        "/usr/share/fonts/google-noto/NotoSansTamil-Regular.ttf",
                        "/usr/share/fonts/google-noto-vf/NotoSansTamil[wght].ttf",
                        "/usr/share/fonts/truetype/noto/NotoSansTamilUI-Regular.ttf",
                        "/usr/share/fonts/truetype/lohit-tamil/Lohit-Tamil.ttf",
                        "/usr/share/fonts/lohit-tamil/Lohit-Tamil.ttf",
                        "/usr/share/fonts/truetype/samyak-fonts/Samyak-Tamil.ttf",
                    ]
                };
                let covers = |p: &std::path::Path| {
                    read_capped(p, MAX_UI_FONT_BYTES)
                        .and_then(|bytes| cadcraft_fonts::ttf::faces(&std::sync::Arc::new(bytes)).into_iter().next())
                        .is_some_and(|face| covers_tamil(&face))
                };
                candidates.iter().map(std::path::PathBuf::from).find(|p| covers(p))
            })
            .as_deref()
    }
    #[cfg(target_arch = "wasm32")]
    None
}

/// Whether the interface in `language` shows the Tamil letters (தமிழ் in the language picker): only
/// the Tamil interface loads a Tamil font, so only it does.
pub fn shows_tamil(language: &str) -> bool {
    language == "ta" && can_show("ta")
}

/// An installed Japanese font, for Japanese names in a non-Chinese interface. Checked once.
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
fn japanese_font() -> Option<&'static std::path::Path> {
    #[cfg(not(target_arch = "wasm32"))]
    {
        static FOUND: std::sync::OnceLock<Option<std::path::PathBuf>> = std::sync::OnceLock::new();
        FOUND
            .get_or_init(|| {
                let candidates: &[&str] = if cfg!(target_os = "macos") {
                    &["/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", "/System/Library/Fonts/Hiragino Sans GB.ttc"]
                } else if cfg!(windows) {
                    &["C:\\Windows\\Fonts\\YuGothR.ttc", "C:\\Windows\\Fonts\\meiryo.ttc", "C:\\Windows\\Fonts\\msgothic.ttc"]
                } else {
                    &[
                        "/usr/share/fonts/opentype/ipafont-gothic/ipagp.ttf",
                        "/usr/share/fonts/truetype/fonts-japanese-gothic.ttf",
                        "/usr/share/fonts/ipa-pgothic/ipagp.ttf",
                        "/usr/share/fonts/vl-gothic/VL-PGothic-Regular.ttf",
                    ]
                };
                first_font(candidates)
            })
            .as_deref()
    }
    #[cfg(target_arch = "wasm32")]
    None
}

/// The Hangul letters the Korean interface shows: its catalog and its own name.
fn hangul_letters() -> &'static std::collections::BTreeSet<char> {
    static LETTERS: std::sync::OnceLock<std::collections::BTreeSet<char>> = std::sync::OnceLock::new();
    LETTERS.get_or_init(|| {
        include_str!("i18n/ko.tsv")
            .lines()
            .filter_map(|line| line.split('\t').nth(2))
            .flat_map(str::chars)
            .chain("한국어".chars())
            .filter(|c| matches!(c, '\u{1100}'..='\u{11ff}' | '\u{3130}'..='\u{318f}' | '\u{a960}'..='\u{a97f}' | '\u{ac00}'..='\u{d7ff}'))
            .collect()
    })
}

/// Whether `face` has every Hangul letter the Korean interface shows (rejects malformed fonts
/// and Chinese- or Japanese-only faces).
fn covers_hangul(face: &cadcraft_fonts::ttf::Face) -> bool {
    hangul_letters().iter().all(|c| face.has_glyph(*c))
}

/// The first face of a font file (the one egui uses) when it covers the Korean interface.
fn korean_face(bytes: std::sync::Arc<Vec<u8>>) -> Option<cadcraft_fonts::ttf::Face> {
    cadcraft_fonts::ttf::faces(&bytes).into_iter().find(covers_hangul)
}

/// Whether the CJK fonts [`install_fonts`] loads in every language already show Hangul (Noto Sans
/// CJK, Microsoft YaHei, PingFang do). Only asked about Korean, so other interfaces never read the
/// font twice. Checked once.
pub fn cjk_covers_hangul() -> bool {
    static COVERS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *COVERS.get_or_init(|| {
        #[cfg(not(target_arch = "wasm32"))]
        {
            // egui uses a collection's first face, and each letter from the first font with it.
            let first_covers = |p: &std::path::Path| {
                read_capped(p, MAX_UI_FONT_BYTES)
                    .and_then(|bytes| cadcraft_fonts::ttf::faces(&std::sync::Arc::new(bytes)).into_iter().next())
                    .is_some_and(|face| covers_hangul(&face))
            };
            if cjk_font().is_some_and(first_covers) {
                return true;
            }
        }
        cadcraft_fonts::CRAFT_FONTS
            .iter()
            .filter(|f| f.style == "Regular" && f.scripts.iter().any(|s| matches!(*s, "Jpan" | "Hans" | "Hant")))
            .any(|f| cadcraft_fonts::ttf::faces(&std::sync::Arc::new(f.bytes.to_vec())).first().is_some_and(covers_hangul))
    })
}

/// A Hangul font for the Korean interface when the CJK fonts don't cover it: a Korean face from
/// the optional craft-fonts input, else one installed where the OS or common packages put it.
/// Nothing is bundled or downloaded; without one the interface stays English. Only looked for
/// when Korean is asked about. Checked once; collections are scanned with the fonts crate's
/// face-count cap and reads are capped.
pub fn korean_font() -> Option<&'static cadcraft_fonts::ttf::Face> {
    static FOUND: std::sync::OnceLock<Option<cadcraft_fonts::ttf::Face>> = std::sync::OnceLock::new();
    FOUND
        .get_or_init(|| {
            for font in cadcraft_fonts::CRAFT_FONTS.iter().filter(|f| f.scripts.iter().any(|s| matches!(*s, "Hang" | "Kore"))) {
                if font.bytes.len() as u64 > MAX_UI_FONT_BYTES {
                    continue;
                }
                if let Some(face) = korean_face(std::sync::Arc::new(font.bytes.to_vec())) {
                    return Some(face);
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let candidates: &[&str] = if cfg!(target_os = "macos") {
                    &[
                        "/System/Library/Fonts/AppleSDGothicNeo.ttc",
                        "/System/Library/Fonts/Supplemental/AppleGothic.ttf",
                        "/Library/Fonts/NanumGothic.ttf",
                    ]
                } else if cfg!(windows) {
                    &["C:\\Windows\\Fonts\\malgun.ttf", "C:\\Windows\\Fonts\\gulim.ttc"]
                } else {
                    &[
                        "/usr/share/fonts/truetype/nanum/NanumGothic.ttf",
                        "/usr/share/fonts/nanum/NanumGothic.ttf",
                        "/usr/share/fonts/opentype/noto/NotoSansCJKkr-Regular.otf",
                        "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                        "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
                        "/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc",
                        "/usr/local/share/fonts/nanum/NanumGothic.ttf",
                        "/usr/local/share/fonts/noto/NotoSansCJK-Regular.ttc",
                    ]
                };
                for path in installed(candidates) {
                    if let Some(face) = read_capped(&path, MAX_UI_FONT_BYTES).and_then(|bytes| korean_face(std::sync::Arc::new(bytes))) {
                        return Some(face);
                    }
                }
            }
            None
        })
        .as_ref()
}

/// Whether the interface in `language` shows Hangul (the Korean name in the language picker):
/// in every language when the CJK fonts cover it, in a Korean interface with [`korean_font`].
pub fn shows_hangul(language: &str) -> bool {
    cjk_covers_hangul() || (language == "ko" && korean_font().is_some())
}

/// Whether the interface can show `language` without missing-glyph boxes: Chinese needs a font
/// with its glyphs (installed, or the CJK face this build embedded from craft-fonts), Korean a
/// font with Hangul, العربية an installed Arabic font or the embedded Arabic face, Tiếng Việt a
/// system interface font with its tone-marked letters ([`vietnamese_font`]), ქართული the
/// embedded Georgian face, தமிழ் an installed Tamil font ([`tamil_font`]) or the embedded Tamil face.
pub fn can_show(language: &str) -> bool {
    match language {
        "ko" => shows_hangul("ko"),
        "vi" => vietnamese_font().is_some(),
        "ar" => arabic_font().is_some() || embedded_script("Arab"),
        "ka" => embedded_script("Geor"),
        "ta" => tamil_font().is_some() || embedded_script("Taml"),
        l if l.starts_with("zh") => cjk_font().is_some() || embedded_script("Hans") || embedded_script("Hant"),
        _ => true,
    }
}

/// Whether a face this build embedded from craft-fonts carries `script` (ISO 15924). The web
/// build has no system fonts, so there the interface rides on the embedded faces alone; the
/// Korean gate already asks this way ([`korean_font`]) and Arabic and Chinese match it. Only a
/// build made with `CRAFT_FONTS_DIR` embeds any (`build.rs`), so the rest is unchanged.
fn embedded_script(script: &str) -> bool {
    any_script(cadcraft_fonts::CRAFT_FONTS, script)
}

/// Whether any face of `faces` carries `script` (ISO 15924), the question [`embedded_script`]
/// asks of the table this build embedded.
fn any_script(faces: &[cadcraft_fonts::CraftFont], script: &str) -> bool {
    faces.iter().any(|f| f.style == "Regular" && f.scripts.contains(&script))
}

/// egui's visuals for `theme`, from its tokens.
fn visuals(theme: Theme) -> Visuals {
    let t = Tokens::of(theme);
    let mut v = match theme {
        Theme::Dark => Visuals::dark(),
        Theme::Light => Visuals::light(),
    };
    v.panel_fill = t.craneye.workspace; // craneye: behind the docked cards (`skin::card_frame`); was `t.panel`
    v.window_fill = t.chrome;
    v.extreme_bg_color = t.field;
    v.faint_bg_color = t.chrome_dark;
    v.override_text_color = Some(t.text);
    v.hyperlink_color = t.accent; // craneye: links are the brand green, never egui's default blue
    v.widgets.noninteractive.bg_fill = t.panel;
    v.widgets.noninteractive.fg_stroke.color = t.text;
    v.widgets.noninteractive.bg_stroke.color = t.border;
    v.widgets.noninteractive.corner_radius = egui::CornerRadius::same(crate::skin::CARD); // craneye: cards
    v.widgets.inactive.bg_fill = t.control;
    v.widgets.inactive.weak_bg_fill = t.control;
    v.widgets.inactive.fg_stroke.color = t.text;
    v.widgets.hovered.bg_fill = t.control_hover;
    v.widgets.hovered.weak_bg_fill = t.control_hover;
    // craneye: a pressed widget keeps the light text on a fill, so it takes `toggle_on` (the dark
    // theme's `accent` is a light step meant for lines and text).
    v.widgets.active.bg_fill = t.toggle_on;
    v.widgets.active.weak_bg_fill = t.toggle_on;
    v.widgets.active.fg_stroke.color = t.craneye.pressed_fg; // craneye: text on the pressed fill
    v.selection.bg_fill = t.select_bg;
    v.selection.stroke = egui::Stroke::new(1.0, t.craneye.focus_edge); // craneye: focused field edge, selected text
    // craneye: in Dark a black shadow vanishes over the dark canvas and chrome, so floating
    // windows, menus and popups take the controls' 1 px edge there, 3:1 or more over the canvas,
    // the chrome and their own fill (was `t.border` in both themes).
    v.window_stroke = egui::Stroke::new(1.0, if theme == Theme::Dark { t.craneye.field_edge } else { t.border });
    let shadow = Color32::from_black_alpha(if theme == Theme::Dark { 90 } else { 40 });
    v.popup_shadow = egui::epaint::Shadow { offset: [0, 4], blur: 12, spread: 0, color: shadow };
    // craneye: pill controls with no hard outline, 8 px cards, dialogs and menus.
    // craneye: a 1 px edge on controls that cards draw with egui's frame (fields, drop-downs, the
    // framed buttons beside them), green while hovered or pressed; the chrome clears it
    // (`skin::bar_style`).
    for (w, edge) in [
        (&mut v.widgets.inactive, t.craneye.field_edge),
        (&mut v.widgets.hovered, t.accent),
        (&mut v.widgets.active, t.accent),
        (&mut v.widgets.open, t.accent),
    ] {
        w.corner_radius = egui::CornerRadius::same(crate::skin::PILL);
        w.bg_stroke = egui::Stroke::new(1.0, edge);
    }
    v.window_shadow = egui::epaint::Shadow { offset: [0, 8], blur: 24, spread: 0, color: shadow };
    v.window_corner_radius = egui::CornerRadius::same(crate::skin::CARD);
    v.menu_corner_radius = egui::CornerRadius::same(crate::skin::CARD);
    v
}

/// Install the styles of both themes and show `theme` (egui's own widgets, popups and menus
/// follow it; our own painting follows [`Tokens::get`]). `follow_system` is true for the
/// [`ThemePref::System`] choice, whose `theme` was resolved from the OS report.
pub fn apply(ctx: &egui::Context, theme: Theme, follow_system: bool) {
    set_active(theme);
    ctx.set_visuals_of(Theme::Dark, visuals(Theme::Dark));
    ctx.set_visuals_of(Theme::Light, visuals(Theme::Light));
    // A System choice keeps egui's own System preference: a concrete Light/Dark would pin the native
    // window appearance (winit then stops reporting OS changes) and the app would never follow again.
    ctx.set_theme(if follow_system { egui::ThemePreference::System } else { egui::ThemePreference::from(theme) });
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(6.0, 4.0);
        s.spacing.button_padding = egui::vec2(10.0, 3.0); // craneye: pills need room at the ends (was 6)
        s.spacing.interact_size.y = 20.0;
        s.text_styles.insert(egui::TextStyle::Body, body());
        s.text_styles.insert(egui::TextStyle::Button, body());
        s.text_styles.insert(egui::TextStyle::Small, small());
        s.text_styles.insert(egui::TextStyle::Monospace, mono());
    });
}

#[cfg(test)]
mod tests {
    // craneye: WCAG relative luminance and contrast ratio.
    fn lin(c: u8) -> f64 {
        let c = f64::from(c) / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    }
    fn contrast(a: egui::Color32, b: egui::Color32) -> f64 {
        let l = |c: egui::Color32| 0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b());
        let (hi, lo) = (l(a).max(l(b)), l(a).min(l(b)));
        (hi + 0.05) / (lo + 0.05)
    }
    /// FNV-1a of `s`: a short fingerprint of a palette's Debug text.
    fn fnv(s: &str) -> u64 {
        s.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
    }
    fn hue(c: egui::Color32) -> f64 {
        let (r, g, b) = (f64::from(c.r()), f64::from(c.g()), f64::from(c.b()));
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let d = max - min;
        if d == 0.0 {
            return 0.0;
        }
        let h = if max == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if max == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h * 60.0
    }

    /// Every palette a surface of either theme paints with: the content (cards), the chrome
    /// and the selected pill on it.
    fn views() -> Vec<(String, super::Tokens)> {
        use super::{Surface, Tokens};
        let mut out = Vec::new();
        for (name, t) in [("light", Tokens::LIGHT), ("dark", Tokens::DARK)] {
            for (surface, s) in [("cards", Surface::Content), ("chrome", Surface::Bar), ("pill", Surface::Pill)] {
                out.push((format!("{name} {surface}"), t.on(s)));
            }
        }
        out
    }

    // craneye: links are the brand green (the theme's accent), never egui's default blue, and read
    // on the cards and the sign-in panel.
    #[test]
    fn links_are_the_green_accent() {
        for theme in [super::Theme::Light, super::Theme::Dark] {
            let (v, t) = (super::visuals(theme), super::Tokens::of(theme));
            assert_eq!(v.hyperlink_color, t.accent, "{theme:?}");
            assert!(contrast(v.hyperlink_color, t.panel) >= 4.5, "{theme:?}: {:.2}", contrast(v.hyperlink_color, t.panel));
        }
    }

    #[test]
    fn accent_is_craneye_green() {
        use super::Tokens;
        use egui::Color32;
        // Green means interactive (owner ruling over the design's #0A86A1 link teal); the dark
        // theme takes the lighter step: #0D5065 on a dark panel is below 3:1.
        assert_eq!(Tokens::LIGHT.accent, Color32::from_rgb(0x0d, 0x50, 0x65));
        assert_eq!(Tokens::DARK.accent, Color32::from_rgb(0x86, 0xa7, 0xb2));
        for (name, t) in views() {
            assert!(contrast(t.accent, t.panel) >= 3.0, "{name}: accent is a control colour");
            assert!(contrast(t.icon_accent, t.panel) >= 3.0, "{name}: icon detail");
            assert!(contrast(t.icon, t.panel) >= 3.0, "{name}: icon");
        }
        for (name, t) in views() {
            assert!(contrast(t.accent_fg, t.accent) >= 4.5, "{name}: text on an accent fill {:.2}", contrast(t.accent_fg, t.accent));
            assert!(
                contrast(t.craneye.pressed_fg, t.toggle_on) >= 4.5,
                "{name}: text on a pressed fill {:.2}",
                contrast(t.craneye.pressed_fg, t.toggle_on)
            );
        }
    }

    /// Secondary and tertiary text are neutral greys on every surface: a tinted grey reads as a
    /// link next to the green (owner ruling over the design's #5E777C and #A5C3CA).
    #[test]
    fn muted_text_is_neutral_grey() {
        for (name, t) in views() {
            for (what, c) in [("dim", t.text_dim), ("faint", t.text_faint)] {
                let spread = c.r().max(c.g()).max(c.b()) - c.r().min(c.g()).min(c.b());
                assert!(spread <= 6, "{name} {what} text {c:?} is tinted");
            }
        }
    }

    #[test]
    fn main_action_is_orange_and_warning_is_not() {
        use egui::Color32;
        for (name, t) in views() {
            assert_eq!(t.cta, Color32::from_rgb(0xff, 0x55, 0x00), "{name}");
            // Dark text on the orange (owner decision; white is 3.2:1).
            assert_eq!(t.craneye.cta_fg, Color32::from_rgb(0x0d, 0x12, 0x14), "{name}");
            assert!(contrast(t.craneye.cta_fg, t.cta) >= 4.5, "{name}: text on the main action");
            assert_ne!(t.warn, t.cta, "{name}");
            let h = hue(t.warn);
            assert!((30.0..=50.0).contains(&h), "{name}: warning is amber, hue {h}");
        }
    }

    /// Light is light all over (owner ruling 2026-12-03, the Figma light frames): light chrome
    /// with dark text and the green accent, white cards on a pale workspace, and a light drawing
    /// area. Dark keeps its dark chrome and dark cards.
    #[test]
    fn light_theme_is_light_all_over() {
        use super::{Surface, Tokens, luminance};
        let t = Tokens::LIGHT;
        let c = t.craneye;
        let bar = t.on(Surface::Bar);
        for (what, col) in [("chrome", c.bar), ("chrome as painted", bar.chrome), ("chrome panel", bar.panel), ("card", c.card)] {
            assert!(luminance(col) > 0.85, "{what} {}", luminance(col));
        }
        assert!(luminance(bar.text) < 0.15 && luminance(bar.icon) < 0.15, "chrome text and icons are dark");
        assert_eq!(bar.accent, egui::Color32::from_rgb(0x0d, 0x50, 0x65), "green is the chrome's interactive colour");
        // The selected item is a light grey pill on the light chrome, not a white one on white.
        assert!(luminance(c.pill) < luminance(c.bar) && luminance(c.pill) > 0.75, "pill {}", luminance(c.pill));
        let w = luminance(c.workspace);
        assert!(w > 0.80 && w < luminance(c.card), "workspace {w}");
        assert_eq!(t.panel, c.card, "the cards are what the docked palettes and dialogs paint");
        assert!(luminance(t.canvas) > 0.85, "the drawing area is light");
        let d = Tokens::DARK.craneye;
        assert!(luminance(d.bar) < 0.10 && luminance(d.card) < 0.2, "Dark keeps dark chrome and dark cards");
        assert!(luminance(Tokens::DARK.canvas) < 0.3, "Dark keeps its dark drawing area");
    }

    #[test]
    // craneye: floating windows and menus keep a visible edge over what is under them in Dark.
    fn floating_edges_stand_out_in_dark() {
        use super::{Theme, Tokens, visuals};
        let t = Tokens::DARK;
        let edge = visuals(Theme::Dark).window_stroke.color;
        for (what, under) in [("canvas", t.canvas), ("chrome", t.craneye.bar), ("window", t.chrome)] {
            assert!(contrast(edge, under) >= 3.0, "edge on the {what}: {:.2}", contrast(edge, under));
        }
    }

    #[test]
    fn text_contrast_meets_4_5() {
        use super::{Surface, Tokens};
        for (name, t) in views() {
            for bg in [t.panel, t.chrome, t.chrome_dark] {
                assert!(contrast(t.text, bg) >= 4.5, "{name} text {}", contrast(t.text, bg));
            }
            assert!(contrast(t.text_dim, t.panel) >= 4.5, "{name} dim text");
            assert!(contrast(t.warn, t.panel) >= 4.5, "{name} warning text");
            assert!(contrast(t.text, t.select_bg) >= 4.5, "{name} selected text");
        }
        for (name, t) in [("light", Tokens::LIGHT), ("dark", Tokens::DARK)] {
            let c = t.craneye;
            let pairs = [
                ("chrome text on chrome", c.bar_text, c.bar),
                ("chrome text on a chrome control", c.bar_text, c.bar_control),
                ("chrome text on a nav pill", c.bar_text, c.bar_nav),
                ("chrome text on a hovered control", c.bar_text, c.bar_control_hover),
                ("secondary chrome text on chrome", c.bar_text_dim, c.bar),
                ("secondary chrome text on a chrome control", c.bar_text_dim, c.bar_control),
                ("card text on card", t.text, c.card),
                ("secondary text on card", t.text_dim, c.card),
                ("faint text on card", t.text_faint, c.card),
                ("text on the workspace", t.text_dim, c.workspace),
                ("selected-pill text on the pill", c.pill_text, c.pill),
                ("selected-pill text on the group", c.pill_text, c.pill_bottom),
                ("cta text on cta", c.cta_fg, t.cta),
                ("secondary button text", c.secondary_text, c.secondary),
                ("unselected segment text", c.segment_text, c.secondary),
            ];
            for (what, fg, bg) in pairs {
                assert!(contrast(fg, bg) >= 4.5, "{name}: {what} {:.2}", contrast(fg, bg));
            }
            // The pill view is the one drawn on the white selected pill.
            assert_eq!(t.on(Surface::Pill).text, c.pill_text);
            // The command line is drawn on the chrome: its option keywords on the bar and on their
            // hover fill, and the autocomplete rows on the hover fill.
            // A field's edge shows against the card and the workspace behind it (3:1, a control
            // boundary), resting and focused.
            for (what, edge) in [("field edge", c.field_edge), ("focused field edge", c.focus_edge)] {
                for (bg_name, bg) in [("card", c.card), ("workspace", c.workspace)] {
                    assert!(contrast(edge, bg) >= 3.0, "{name}: {what} on the {bg_name} {:.2}", contrast(edge, bg));
                }
            }
            // The focus colour is also egui's selected-text colour, drawn on the selection fill.
            assert!(contrast(c.focus_edge, t.select_bg) >= 4.5, "{name}: selected text {:.2}", contrast(c.focus_edge, t.select_bg));
            let b = t.on(Surface::Bar);
            let bar_pairs = [
                ("command keyword on the command line", b.cmd_keyword, b.cmd_bg),
                ("hovered command keyword", b.cmd_keyword, b.cmd_keyword_hover),
                ("autocomplete text on a hovered row", b.text, b.cmd_keyword_hover),
                ("autocomplete label on a hovered row", b.text_faint, b.cmd_keyword_hover),
                ("secondary chrome text on a hovered control", c.bar_text_dim, c.bar_control_hover),
            ];
            for (what, fg, bg) in bar_pairs {
                assert!(contrast(fg, bg) >= 4.5, "{name}: {what} {:.2}", contrast(fg, bg));
            }
        }
    }

    /// Light has regions you can tell apart (owner report 2026-12-04: "too white everywhere"): the
    /// drawing area is a grey that differs from the white cards, the workspace behind the cards is
    /// darker than them, the grid's major lines are stronger than its minor ones and both show on
    /// the canvas, and the card edge shows on the workspace and on the card.
    #[test]
    fn light_regions_are_distinguishable() {
        use super::Tokens;
        let t = Tokens::LIGHT;
        let c = t.craneye;
        assert!(contrast(t.canvas, c.card) >= 1.15, "canvas vs card {:.2}", contrast(t.canvas, c.card));
        assert!(contrast(c.workspace, c.card) >= 1.25, "workspace vs card {:.2}", contrast(c.workspace, c.card));
        assert!(contrast(t.grid_minor, t.canvas) >= 1.15, "minor grid {:.2}", contrast(t.grid_minor, t.canvas));
        assert!(contrast(t.grid_major, t.canvas) >= 1.45, "major grid {:.2}", contrast(t.grid_major, t.canvas));
        assert!(contrast(t.grid_major, t.canvas) > contrast(t.grid_minor, t.canvas) + 0.2, "major clearly stronger than minor");
        for (what, bg) in [("card", c.card), ("workspace", c.workspace), ("canvas", t.canvas)] {
            assert!(contrast(t.border, bg) >= 1.3, "border on the {what} {:.2}", contrast(t.border, bg));
        }
        // The resting pill on the light chrome shows against the chrome, and its text reads.
        assert!(contrast(c.bar_nav, c.bar) >= 1.05, "nav pill {:.2}", contrast(c.bar_nav, c.bar));
        assert!(contrast(c.bar_text, c.bar_nav) >= 4.5 && contrast(c.bar_text_dim, c.bar_nav) >= 4.5);
        // The section-header band is darker than the card and its text reads on it.
        let band = super::blend(c.card, c.workspace, 0.5);
        assert!(contrast(band, c.card) >= 1.1 && contrast(t.text, band) >= 4.5);
        // A user's own light canvas gets the same stronger grid.
        let made = Tokens::DARK.with_model_background(t.canvas);
        assert!(contrast(made.grid_major, made.canvas) > contrast(made.grid_minor, made.canvas));
    }

    /// A panic while painting on the chrome (the frame guard catches it) leaves the content
    /// palette in place for the next frame.
    #[test]
    fn a_panic_inside_with_surface_restores_the_surface() {
        use super::{Surface, Tokens, with_surface};
        let before = Tokens::get();
        let caught = std::panic::catch_unwind(|| with_surface(Surface::Bar, || panic!("painting failed")));
        assert!(caught.is_err());
        assert_eq!(Tokens::get(), before, "the chrome palette must not stick after a panic");
    }

    /// The Dark theme is exactly as it was before the Light theme went fully light (owner ruling
    /// 2026-12-03): its palette, its chrome and the selected pill on it, by fingerprint.
    #[test]
    fn dark_palette_and_dark_chrome_are_unchanged() {
        use super::{Surface, Tokens};
        for (s, want) in
            [(Surface::Content, 0xfa01_7710_5d75_5f3f_u64), (Surface::Bar, 0xdd46_e4e3_b3d1_11da), (Surface::Pill, 0xef52_1689_b7c9_d7ec)]
        {
            let now = format!("{:?}", Tokens::DARK.on(s));
            assert_eq!(fnv(&now), want, "the Dark {s:?} palette changed: {now}");
        }
    }

    #[test]
    fn default_theme_is_the_craneye_light_look() {
        assert_eq!(super::ThemePref::default(), super::ThemePref::Light);
    }

    /// Buttons, fields and tabs are fully rounded: a corner radius of at least half the default
    /// control height, in both themes.
    #[test]
    fn controls_are_pills() {
        for theme in [egui::Theme::Light, egui::Theme::Dark] {
            let ctx = egui::Context::default();
            super::apply(&ctx, theme, false);
            let style = ctx.style_of(theme);
            let half = style.spacing.interact_size.y / 2.0;
            let w = &style.visuals.widgets;
            for (state, radius) in [("inactive", w.inactive.corner_radius), ("hovered", w.hovered.corner_radius), ("active", w.active.corner_radius)]
            {
                assert!(f32::from(radius.nw) >= half && f32::from(radius.se) >= half, "{theme:?} {state} {radius:?} vs {half}");
            }
            // Cards and dialogs: rounded corners (the design's 12 px), not pills.
            let window = style.visuals.window_corner_radius;
            assert!((8..=16).contains(&window.nw), "{window:?}");
        }
    }

    /// The drawing area: Dark keeps upstream's colours (commit 0f7940a9) on every surface; Light
    /// has a light model space with the grid, axes, crosshair and lines drawn on it made for that
    /// background ([`super::Tokens::with_model_background`]), and keeps upstream's selection,
    /// grip, snap, compare and window colours and its paper. A colour the user set wins.
    #[test]
    fn canvas_colours_are_upstreams_in_dark_and_light_in_light() {
        use super::{Canvas, Tokens};
        let l = Tokens::LIGHT;
        let made = Tokens::DARK.with_model_background(l.canvas);
        for (name, t) in views().into_iter().filter(|(n, _)| n.starts_with("light")) {
            assert_eq!(
                [t.canvas, t.grid_minor, t.grid_major, t.axis_x, t.axis_y, t.canvas_ink, t.crosshair],
                [made.canvas, made.grid_minor, made.grid_major, made.axis_x, made.axis_y, made.canvas_ink, made.crosshair],
                "{name}"
            );
            // Light's selection, grip, snap, compare and window colours are made for the grey
            // drawing area: each reads on it at 3:1 (a graphic, not text); the paper is upstream's.
            for (what, c) in [
                ("selection", t.selection),
                ("hover", t.hover),
                ("grip", t.grip),
                ("hot grip", t.grip_hot),
                ("dynamic grip", t.grip_dyn),
                ("snap", t.snap),
                ("compare this", t.compare_this),
                ("compare other", t.compare_other),
                ("compare area", t.compare_area),
                ("window stroke", t.window_stroke),
                ("crossing stroke", t.crossing_stroke),
            ] {
                assert!(contrast(c, t.canvas) >= 3.0, "{name}: {what} on the drawing area {:.2}", contrast(c, t.canvas));
            }
            assert_eq!(t.paper, Tokens::DARK.paper, "{name}");
            assert!(contrast(t.canvas_ink, t.canvas) >= 4.5 && contrast(t.crosshair, t.canvas) >= 4.5, "{name}: ink on the light drawing area");
        }
        // The user's own drawing-area colour wins over the theme's.
        let mine = egui::Color32::from_rgb(0x22, 0x28, 0x2f);
        assert_eq!(Canvas { model: Some(mine), ..Canvas::default() }.over(l).canvas, mine);
        canvas_colours_are_untouched_in_dark();
    }

    fn canvas_colours_are_untouched_in_dark() {
        use egui::Color32;
        let rgb = Color32::from_rgb;
        let upstream = [
            rgb(0x22, 0x28, 0x2f),
            rgb(0x29, 0x30, 0x3a),
            rgb(0x31, 0x39, 0x45),
            rgb(0x56, 0x28, 0x29),
            rgb(0x28, 0x4a, 0x2e),
            rgb(0x4a, 0x8f, 0xff),
            rgb(0x9c, 0xc6, 0xff),
            rgb(0x2f, 0x6b, 0xff),
            rgb(0xff, 0x3b, 0x3b),
            rgb(0x26, 0xc6, 0xe8),
            rgb(0x2f, 0xd0, 0x62),
            rgb(0x4c, 0xd9, 0x7b),
            rgb(0xff, 0x5c, 0x5c),
            rgb(0xff, 0xb4, 0x3c),
            rgb(0x6f, 0xa8, 0xff),
            rgb(0x7f, 0xe0, 0x7f),
            rgb(0xa3, 0xaa, 0xb4),
            rgb(0xe8, 0xe8, 0xe8),
            Color32::WHITE,
        ];
        for (name, t) in views().into_iter().filter(|(n, _)| n.starts_with("dark")) {
            let now = [
                t.canvas,
                t.grid_minor,
                t.grid_major,
                t.axis_x,
                t.axis_y,
                t.selection,
                t.hover,
                t.grip,
                t.grip_hot,
                t.grip_dyn,
                t.snap,
                t.compare_this,
                t.compare_other,
                t.compare_area,
                t.window_stroke,
                t.crossing_stroke,
                t.canvas_ink,
                t.crosshair,
                t.paper,
            ];
            assert_eq!(now, upstream, "{name}");
        }
    }

    /// An empty font file found first doesn't hide a readable one after it: the CJK, Arabic and
    /// Japanese fonts are kept only when [`super::read_capped`] can take them.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn an_unreadable_first_candidate_does_not_hide_the_next() {
        let dir = std::env::temp_dir().join(format!("cadcraft-theme-fonts-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (empty, good) = (dir.join("CadcraftEmptyTestFont.ttf"), dir.join("CadcraftGoodTestFont.ttf"));
        std::fs::write(&empty, b"").unwrap();
        std::fs::write(&good, b"not empty").unwrap();
        let (e, g) = (empty.to_string_lossy().into_owned(), good.to_string_lossy().into_owned());
        let found = super::first_font(&[e.as_str(), g.as_str()]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found, Some(good));
    }

    /// The system interface font loaded: the first installed one, and for Vietnamese the first
    /// installed one with its letters (a later one when the first lacks them), including one
    /// found away from the candidates' own paths (a NixOS store path).
    #[test]
    fn the_vietnamese_interface_takes_the_first_installed_font_with_its_letters() {
        use std::path::{Path, PathBuf};
        let installed = || ["b.ttf", "c.ttf", "/nix/store/x/DejaVuSans.ttf"].map(PathBuf::from);
        let has_vietnamese = |p: &Path| p != Path::new("b.ttf");
        assert_eq!(super::ui_font_choice(installed(), false, has_vietnamese), Some(PathBuf::from("b.ttf")));
        assert_eq!(super::ui_font_choice(installed(), true, has_vietnamese), Some(PathBuf::from("c.ttf")));
        let only_found = |p: &Path| p.starts_with("/nix");
        assert_eq!(super::ui_font_choice(installed(), true, only_found), Some(PathBuf::from("/nix/store/x/DejaVuSans.ttf")));
        assert_eq!(super::ui_font_choice(installed(), true, |_| false), None);
    }

    use cadcraft_fonts::CraftFont;

    /// A face shaped like `build.rs` writes them, with no font file (as in `cadcraft-fonts`).
    fn face(family: &'static str, scripts: &'static [&'static str]) -> CraftFont {
        CraftFont { family, style: "Regular", scripts, bytes: &[] }
    }

    fn families<'a>(faces: &[&'a CraftFont]) -> Vec<&'a str> {
        faces.iter().map(|f| f.family).collect()
    }

    #[test]
    fn korean_font_rejects_invalid_or_glyphless_files() {
        for bytes in [vec![], vec![0xff; 32], vec![0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]] {
            assert!(super::korean_face(std::sync::Arc::new(bytes)).is_none());
        }
    }

    /// A Tamil font counts only when its first face has every Tamil letter the interface shows:
    /// the catalog's letters, its two-part and pre-base vowel signs and the language's own name
    /// among them.
    #[test]
    fn tamil_font_needs_every_letter_of_the_tamil_interface() {
        let letters = super::tamil_letters();
        assert!("தமிழ்".chars().chain(['ொ', 'ோ', 'ை']).all(|c| letters.contains(&c)), "{letters:?}");
        assert!(letters.iter().all(|c| ('\u{0b80}'..='\u{0bff}').contains(c)));
        for bytes in [vec![], vec![0xff; 32]] {
            assert!(cadcraft_fonts::ttf::faces(&std::sync::Arc::new(bytes)).first().is_none_or(|f| !super::covers_tamil(f)));
        }
        if let Some(path) = super::tamil_font() {
            let face = std::fs::read(path).ok().and_then(|bytes| cadcraft_fonts::ttf::faces(&std::sync::Arc::new(bytes)).into_iter().next());
            assert!(face.is_some_and(|f| super::covers_tamil(&f)), "{}", path.display());
        }
    }

    /// The interface's own script leads the embedded faces it loads, and العربية adds its face.
    #[test]
    fn embedded_faces_lead_with_the_interfaces_own_script() {
        let japanese = face("BIZ UDPGothic", &["Jpan", "Latn"]);
        let chinese = face("Han Test Face", &["Hans", "Latn"]);
        let arabic = face("Noto Sans Arabic", &["Arab"]);
        let georgian = face("Noto Sans Georgian", &["Geor"]);
        let faces = [&japanese, &chinese, &arabic, &georgian];
        // Every interface reads CJK names, so both CJK faces load, the sans-serif face first.
        // The Georgian face loads in every interface too, after them: the picker shows ქართული.
        assert_eq!(families(&super::embedded_ui_faces(&faces, "en")), ["BIZ UDPGothic", "Han Test Face", "Noto Sans Georgian"]);
        // A Chinese interface takes the Han face first: a Japanese face lacks 图 园 测.
        assert_eq!(families(&super::embedded_ui_faces(&faces, "zh")), ["Han Test Face", "BIZ UDPGothic", "Noto Sans Georgian"]);
        // العربية adds the Arabic face, after the CJK ones egui's bundled faces have no glyphs for.
        assert_eq!(families(&super::embedded_ui_faces(&faces, "ar")), ["BIZ UDPGothic", "Han Test Face", "Noto Sans Georgian", "Noto Sans Arabic"]);
        assert_eq!(families(&super::embedded_ui_faces(&faces, "ka")), ["BIZ UDPGothic", "Han Test Face", "Noto Sans Georgian"]);
        // தமிழ் adds the Tamil face; no other interface loads it.
        let tamil = face("Noto Sans Tamil", &["Taml"]);
        let with_tamil = [&japanese, &chinese, &arabic, &georgian, &tamil];
        assert_eq!(
            families(&super::embedded_ui_faces(&with_tamil, "ta")),
            ["BIZ UDPGothic", "Han Test Face", "Noto Sans Georgian", "Noto Sans Tamil"]
        );
        for language in ["en", "ar", "ka", "zh"] {
            assert!(!families(&super::embedded_ui_faces(&with_tamil, language)).contains(&"Noto Sans Tamil"), "{language}");
        }
        // Another weight is a style of a face, not an interface face of its own.
        let bold = CraftFont { family: "BIZ UDPGothic", style: "Bold", scripts: &["Jpan"], bytes: &[] };
        assert!(super::embedded_ui_faces(&[&bold], "en").is_empty());
    }

    /// What the gate asks of the table: an embedded face of the script stands in for an installed
    /// font, which the web build never has. The default (no `CRAFT_FONTS_DIR`) table answers no,
    /// leaving the installed-font answer the gate had before.
    #[test]
    fn embedded_faces_answer_for_their_scripts() {
        let faces = [face("BIZ UDPGothic", &["Jpan", "Latn"]), face("Noto Sans Arabic", &["Arab"]), face("Noto Sans Georgian", &["Geor"])];
        assert!(super::any_script(&faces, "Jpan") && super::any_script(&faces, "Arab") && super::any_script(&faces, "Geor"));
        assert!(!super::any_script(&faces, "Hans") && !super::any_script(&faces, "Hant"));
        // A `Bold`-only face is not the interface's, and a script code is matched whole.
        let bold = CraftFont { family: "Some Han Bold", style: "Bold", scripts: &["Hans"], bytes: &[] };
        assert!(!super::any_script(&[bold], "Hans") && !super::any_script(&faces, "Ara"));
        assert!(!super::embedded_script("Hans") || super::can_show("zh"));
        // ქართული rides on the embedded Georgian face alone.
        assert_eq!(super::can_show("ka"), super::embedded_script("Geor"));
        // தமிழ் takes an installed Tamil font or the embedded Tamil face.
        assert!(super::any_script(&[face("Noto Sans Tamil", &["Taml"])], "Taml") && !super::any_script(&faces, "Taml"));
        assert_eq!(super::can_show("ta"), super::tamil_font().is_some() || super::embedded_script("Taml"));
        assert!(super::can_show("en") && super::can_show("uk"));
    }

    /// With the craft-fonts Georgian face (release and web builds), every Mkhedruli letter and the
    /// picker's ქართული render in both families, in a Georgian and in an English interface.
    #[test]
    fn embedded_georgian_face_covers_the_alphabet_in_every_interface() {
        if !super::embedded_script("Geor") {
            return;
        }
        let letters: Vec<char> = ('ა'..='ჰ').chain("ქართული".chars()).collect();
        for language in ["ka", "en"] {
            let ctx = egui::Context::default();
            super::install_fonts(&ctx, language);
            let mut output = ctx.run_ui(Default::default(), |_| {});
            output.textures_delta.clear();
            ctx.fonts_mut(|view| {
                for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                    for c in &letters {
                        assert!(view.has_glyph(&egui::FontId::new(12.0, family.clone()), *c), "{language}: missing Georgian glyph {c} in {family:?}");
                    }
                }
            });
        }
    }

    /// craneye: every context shows the system fonts from one copy of each file. Upstream read the
    /// files again for each context, and a test that makes a context per case then held one copy of
    /// every system font per case (tens of gigabytes on macOS, enough to take the machine down).
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn contexts_share_the_bytes_of_the_system_fonts() {
        let system_fonts = || {
            let ctx = egui::Context::default();
            super::install_fonts(&ctx, "ja");
            let mut output = ctx.run_ui(Default::default(), |_| {});
            output.textures_delta.clear();
            let fonts: Vec<(String, *const u8, usize)> = ctx.fonts(|fonts| {
                let data = &fonts.definitions().font_data;
                data.iter()
                    .filter(|(name, _)| name.starts_with("system-"))
                    .map(|(name, d)| (name.clone(), d.bytes().as_ptr(), d.bytes().len()))
                    .collect()
            });
            (ctx, fonts)
        };
        // Both contexts are alive while they are compared.
        let (first, second) = (system_fonts(), system_fonts());
        assert_eq!(first.1, second.1, "each system font file is read once, not once per context");
        // A machine without any system font has nothing to share (and nothing to run out of).
        if super::cjk_font().is_some() {
            assert!(first.1.iter().any(|(name, ..)| name.starts_with("system-cjk-")), "{:?}", first.1);
        }
    }

    // craneye: a layout's surround follows the theme, and the viewport label reads on it.
    #[test]
    fn the_layout_surround_follows_the_theme_and_its_label_reads() {
        let before = super::active();
        super::set_active(egui::Theme::Dark);
        assert_eq!(super::paper_surround(), egui::Color32::from_rgb(0x50, 0x57, 0x63), "Dark keeps upstream's surround");
        super::set_active(egui::Theme::Light);
        assert!(super::luminance(super::paper_surround()) > 0.7, "Light's surround is light");
        let s = super::paper_surround();
        assert!(contrast(super::ink_on(s), s) >= 4.5, "Light: the label on the surround is {:.2}:1", contrast(super::ink_on(s), s));
        // Dark draws the label as before, in the dark canvas's ink.
        super::set_active(egui::Theme::Dark);
        assert_eq!(super::ink_on(super::paper_surround()), super::Tokens::DARK.canvas_ink);
        super::set_active(before);
    }
}
