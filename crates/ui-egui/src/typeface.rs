//! craneye: the interface typeface, Zalando Sans (SIL OFL 1.1), embedded unmodified.
//!
//! egui draws a variable font at its default instance (width 100, weight 400), which is the
//! regular weight. Tabular-figure features are deliberately not used: Zalando Sans draws a
//! slashed zero with them.

/// The variable font file, as published (`assets/fonts/zalando-sans/`).
pub static ZALANDO_SANS: &[u8] = include_bytes!("../../../assets/fonts/zalando-sans/ZalandoSans[wdth,wght].ttf");

/// The name the font is registered under in egui's font definitions.
pub const ZALANDO_SANS_NAME: &str = "zalando-sans";

/// Static weight 600 and 700 instances of the same font, renamed "Craneye Sans" as the OFL asks of
/// a modified version (`assets/fonts/craneye-sans/`), for titles: egui draws only the default
/// instance of a variable font.
pub static SEMIBOLD: &[u8] = include_bytes!("../../../assets/fonts/craneye-sans/CraneyeSans-SemiBold.ttf");
pub static BOLD: &[u8] = include_bytes!("../../../assets/fonts/craneye-sans/CraneyeSans-Bold.ttf");
