//! The Craneye sign-in screen shown before the editor exists. Email and password only. Craneye's
//! own file.

use cadcraft_account::Secret;
use cadcraft_ui_egui::theme::Tokens;
use cadcraft_ui_egui::{brand, tl};
use egui::RichText;

use crate::gate_phase::{Notice, message};

pub(crate) enum ScreenAction {
    None,
    SubmitPassword { email: String, password: Secret },
    OpenUrl(String),
    Quit,
}

pub(crate) struct SignInScreen {
    email: String,
    /// The typed password; moved into a [`Secret`] (cleared on drop) when submitted.
    password: String,
    web_url: String,
    icon: Option<egui::TextureHandle>,
    /// The email field takes the keyboard on the next frame (the lock panel just opened).
    focus_email: bool,
}

/// The column's width, in points.
const WIDTH: f32 = 360.0;

impl SignInScreen {
    pub(crate) fn new(web_url: &str) -> SignInScreen {
        SignInScreen {
            email: String::new(),
            password: String::new(),
            web_url: web_url.trim_end_matches('/').to_string(),
            icon: None,
            focus_email: false,
        }
    }

    /// Gives the email field the keyboard on the next frame, so keys go to the panel.
    pub(crate) fn focus_email(&mut self) {
        self.focus_email = true;
    }

    /// The app icon, decoded once.
    fn icon(&mut self, ctx: &egui::Context) -> Option<egui::TextureId> {
        if self.icon.is_none() {
            let data = eframe::icon_data::from_png_bytes(crate::APP_ICON_PNG).ok()?;
            let size = [usize::try_from(data.width).ok()?, usize::try_from(data.height).ok()?];
            let image = egui::ColorImage::from_rgba_unmultiplied(size, &data.rgba);
            self.icon = Some(ctx.load_texture("craneye-app-icon", image, egui::TextureOptions::LINEAR));
        }
        self.icon.as_ref().map(egui::TextureHandle::id)
    }

    /// The full-window screen.
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui, notice: &Notice, busy: bool) -> ScreenAction {
        let t = Tokens::get();
        ui.painter().rect_filled(ui.max_rect(), 0.0, t.chrome);
        let mut action = ScreenAction::None;
        // Centred in the window, and again after every resize: the area is placed by its middle,
        // measured on the frame before.
        let area = egui::Area::new(egui::Id::unique("craneye_sign_in_card")).pivot(egui::Align2::CENTER_CENTER).fixed_pos(ui.max_rect().center());
        area.show(ui.ctx(), |ui| {
            card(ui, &t, |ui| {
                ui.vertical_centered(|ui| {
                    if let Some(icon) = self.icon(ui.ctx()) {
                        ui.add(egui::Image::new((icon, egui::vec2(64.0, 64.0))));
                    }
                    ui.label(RichText::new(brand::APP_NAME).font(egui::FontId::proportional(24.0)).color(t.text));
                    ui.label(RichText::new(tl!("Sign in with your Craneye account")).color(t.text_dim));
                    ui.add_space(12.0);
                    action = self.form(ui, &t, notice, busy);
                    ui.add_space(8.0);
                    if ui.add_enabled(!busy, egui::Link::new(tl!("Forgot password?"))).clicked() {
                        action = ScreenAction::OpenUrl(format!("{}/forgot-password", self.web_url));
                    }
                    if ui.add_enabled(!busy, egui::Link::new(tl!("Create an account on the Craneye website"))).clicked() {
                        action = ScreenAction::OpenUrl(format!("{}/signup", self.web_url));
                    }
                    ui.add_space(8.0);
                    if ui.button(tl!("Quit")).clicked() {
                        action = ScreenAction::Quit;
                    }
                });
            });
        });
        action
    }

    /// The notice, the two fields and the Sign in button: shared by the screen and the lock panel.
    pub(crate) fn form(&mut self, ui: &mut egui::Ui, t: &Tokens, notice: &Notice, busy: bool) -> ScreenAction {
        if let Some(text) = message(notice) {
            notice_box(ui, t, &text);
            ui.add_space(8.0);
        }
        let mut enter = false;
        ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            let label = ui.label(tl!("Email"));
            let email = ui.add_enabled(!busy, egui::TextEdit::singleline(&mut self.email).desired_width(f32::INFINITY).hint_text("name@company.com"));
            let email = email.labelled_by(label.id);
            if std::mem::take(&mut self.focus_email) {
                email.request_focus();
            }
            ui.add_space(6.0);
            let label = ui.label(tl!("Password"));
            let password = ui.add_enabled(!busy, egui::TextEdit::singleline(&mut self.password).password(true).desired_width(f32::INFINITY));
            let password = password.labelled_by(label.id);
            let pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
            enter = pressed && (email.lost_focus() || password.lost_focus());
        });
        ui.add_space(10.0);
        let button = egui::Button::new(RichText::new(tl!("Sign in")).color(t.craneye.cta_fg)).fill(t.cta).min_size(egui::vec2(120.0, 28.0));
        let clicked = ui.horizontal(|ui| {
            let clicked = ui.add_enabled(!busy, button).clicked();
            if busy {
                ui.spinner();
            }
            clicked
        });
        if busy || !(clicked.inner || enter) {
            return ScreenAction::None;
        }
        let email = self.email.trim().to_string();
        if email.is_empty() || self.password.is_empty() {
            return ScreenAction::None;
        }
        ScreenAction::SubmitPassword { email, password: Secret::new(std::mem::take(&mut self.password)) }
    }

    /// "Checking your Craneye account…" while the first check runs.
    pub(crate) fn checking_ui(ui: &mut egui::Ui) {
        let t = Tokens::get();
        ui.painter().rect_filled(ui.max_rect(), 0.0, t.chrome);
        ui.vertical_centered(|ui| {
            ui.add_space((ui.available_height() * 0.4).max(16.0));
            ui.spinner();
            ui.label(RichText::new(tl!("Checking your Craneye account…")).color(t.text));
        });
    }
}

pub(crate) enum LockAction {
    None,
    SubmitPassword { email: String, password: Secret },
    Quit,
}

/// The sign-in panel over an open editor (the editor below takes no input). Drawings stay open and
/// autosave keeps running; Quit goes through the normal unsaved-changes question.
pub(crate) fn lock_ui(ctx: &egui::Context, screen: &mut SignInScreen, notice: &Notice, busy: bool) -> LockAction {
    let t = Tokens::get();
    let mut action = LockAction::None;
    cadcraft_ui_egui::modal::instant(ctx, egui::Id::unique("craneye_sign_in_lock")).show(ctx, |ui| {
        ui.set_width(WIDTH - 48.0);
        ui.label(RichText::new(tl!("Sign in to keep working")).font(egui::FontId::proportional(18.0)).color(t.text));
        ui.label(RichText::new(tl!("Your drawings are still open and autosave keeps running.")).color(t.text_dim));
        ui.add_space(10.0);
        if let ScreenAction::SubmitPassword { email, password } = screen.form(ui, &t, notice, busy) {
            action = LockAction::SubmitPassword { email, password };
        }
        ui.add_space(8.0);
        if ui.button(tl!("Quit")).clicked() {
            action = LockAction::Quit;
        }
    });
    action
}

/// The column every screen sits in: the panel colour with a border.
fn card<R>(ui: &mut egui::Ui, t: &Tokens, content: impl FnOnce(&mut egui::Ui) -> R) -> R {
    egui::Frame::new()
        .fill(t.panel)
        .stroke(egui::Stroke::new(1.0, t.border))
        .corner_radius(8.0)
        .inner_margin(24.0)
        .show(ui, |ui| {
            ui.set_width(WIDTH - 48.0);
            content(ui)
        })
        .inner
}

/// A notice with a warning stripe on its left edge (the stripe is not the only signal: the text
/// says what happened).
fn notice_box(ui: &mut egui::Ui, t: &Tokens, text: &str) {
    let r = egui::Frame::new()
        .fill(t.field)
        .inner_margin(egui::Margin { left: 12, right: 8, top: 6, bottom: 6 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(text).color(t.text));
        })
        .response
        .rect;
    ui.painter().rect_filled(egui::Rect::from_min_max(r.min, egui::pos2(r.min.x + 4.0, r.max.y)), 0.0, t.warn);
}

#[cfg(test)]
mod tests {
    use super::*;
    use cadcraft_account::NeedReason;
    use egui::Color32;
    use egui_kittest::kittest::Queryable;

    /// WCAG contrast ratio of two colours (as theme.rs's tests compute it).
    fn contrast(a: Color32, b: Color32) -> f64 {
        fn lin(c: u8) -> f64 {
            let c = f64::from(c) / 255.0;
            if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        }
        let l = |c: Color32| 0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b());
        let (hi, lo) = (l(a).max(l(b)), l(a).min(l(b)));
        (hi + 0.05) / (lo + 0.05)
    }

    struct State {
        screen: SignInScreen,
        notice: Notice,
        busy: bool,
        last: Option<ScreenAction>,
    }

    fn harness(notice: Notice, busy: bool) -> egui_kittest::Harness<'static, State> {
        let state = State { screen: SignInScreen::new("https://web.test"), notice, busy, last: None };
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 700.0)).build_ui_state(
            |ui, s: &mut State| {
                let a = s.screen.ui(ui, &s.notice, s.busy);
                if !matches!(a, ScreenAction::None) {
                    s.last = Some(a);
                }
            },
            state,
        );
        h.run_steps(2);
        h
    }

    #[test]
    fn signin_screen_shows_the_reason_text() {
        let h = harness(Notice::Need(NeedReason::ClockMovedBack), false);
        assert!(h.query_by_label_contains("clock").is_some(), "the reason is shown");
    }

    #[test]
    fn password_field_is_masked_and_submits_on_enter() {
        let mut h = harness(Notice::Need(NeedReason::NotSignedIn), false);
        h.get_by_label("Email").focus();
        h.run_steps(1);
        h.get_by_label("Email").type_text("a@b.c");
        h.run_steps(1);
        h.get_by_label("Password").focus();
        h.run_steps(1);
        h.get_by_label("Password").type_text("pw");
        h.run_steps(1);
        let shown = h.get_by_label("Password").value().unwrap_or_default().to_string();
        assert_ne!(shown, "pw", "the password is shown in the clear");
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        match h.state_mut().last.take() {
            Some(ScreenAction::SubmitPassword { email, password }) => {
                assert_eq!(email, "a@b.c");
                assert_eq!(password.expose(), "pw");
            }
            _ => panic!("Enter did not submit"),
        }
    }

    /// The vertical middle of the card's content: from the product name to the Quit button.
    fn card_middle(h: &egui_kittest::Harness<'static, State>) -> f32 {
        let top = h.get_by_label(brand::APP_NAME).rect().top();
        let bottom = h.get_by_label("Quit").rect().bottom();
        (top + bottom) / 2.0
    }

    #[test]
    fn card_is_centred_and_stays_centred_on_resize() {
        let mut h = harness(Notice::Need(NeedReason::NotSignedIn), false);
        let middle = card_middle(&h);
        assert!((middle - 350.0).abs() < 40.0, "card middle {middle} in a 700 pt window");
        h.set_size(egui::vec2(900.0, 1100.0));
        h.run_steps(3);
        let middle = card_middle(&h);
        assert!((middle - 550.0).abs() < 40.0, "card middle {middle} in a 1100 pt window");
    }

    #[test]
    fn lock_panel_takes_the_keyboard_when_it_opens() {
        let state = State { screen: SignInScreen::new("https://web.test"), notice: Notice::Need(NeedReason::Revoked), busy: false, last: None };
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 700.0)).build_ui_state(
            |ui, s: &mut State| {
                let _ = lock_ui(ui.ctx(), &mut s.screen, &s.notice, s.busy);
            },
            state,
        );
        h.state_mut().screen.focus_email();
        h.run_steps(3);
        assert!(h.get_by_label("Email").is_focused(), "keys would go to the editor below");
    }

    #[test]
    fn create_an_account_opens_the_sign_up_page() {
        let mut h = harness(Notice::Need(NeedReason::NotSignedIn), false);
        h.get_by_label("Create an account on the Craneye website").click();
        h.run_steps(2);
        match h.state_mut().last.take() {
            Some(ScreenAction::OpenUrl(url)) => assert_eq!(url, "https://web.test/signup"),
            _ => panic!("the link opened nothing"),
        }
    }

    #[test]
    fn busy_screen_disables_sign_in() {
        let mut h = harness(Notice::Need(NeedReason::NotSignedIn), true);
        h.get_by_label("Sign in").click();
        h.run_steps(2);
        assert!(h.state().last.is_none(), "a busy screen took a second sign-in");
    }

    #[test]
    fn signin_button_label_meets_4_5_on_cta() {
        for t in [Tokens::DARK, Tokens::LIGHT] {
            let ratio = contrast(t.craneye.cta_fg, t.cta);
            assert!(ratio >= 4.5, "{ratio:.2}");
        }
    }
}
