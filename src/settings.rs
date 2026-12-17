//! User settings (theme, fonts, sizes), kept between runs in eframe's storage.

use crate::theme;

#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// Palette id (`theme::PALETTES`).
    pub theme: String,
    /// Interface font family; `None` = the built-in one.
    pub ui_font: Option<String>,
    pub ui_size: f32,
    /// Code font family; `None` = the built-in one.
    pub code_font: Option<String>,
    pub code_size: f32,
    /// Look for new versions of the app.
    pub check_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: theme::PALETTES[0].id.to_owned(),
            ui_font: None,
            ui_size: theme::DEFAULT_UI_PX,
            code_font: None,
            code_size: theme::DEFAULT_CODE_PX,
            check_updates: true,
        }
    }
}

const THEME: &str = "theme";
const UI_FONT: &str = "ui_font";
const UI_SIZE: &str = "ui_size";
const CODE_FONT: &str = "code_font";
const CODE_SIZE: &str = "code_size";
const CHECK_UPDATES: &str = "check_updates";

impl Settings {
    pub fn load(storage: Option<&dyn eframe::Storage>) -> Self {
        let mut s = Self::default();
        let Some(storage) = storage else { return s };
        let font = |key| storage.get_string(key).filter(|v| !v.is_empty());
        let size = |key| storage.get_string(key).and_then(|v| v.parse::<f32>().ok());
        if let Some(t) = storage.get_string(THEME).filter(|t| theme::PALETTES.iter().any(|p| p.id == t)) {
            s.theme = t;
        }
        s.ui_font = font(UI_FONT);
        s.code_font = font(CODE_FONT);
        s.ui_size = size(UI_SIZE).unwrap_or(s.ui_size);
        s.code_size = size(CODE_SIZE).unwrap_or(s.code_size);
        s.check_updates = storage.get_string(CHECK_UPDATES).is_none_or(|v| v != "false");
        s
    }

    pub fn save(&self, storage: &mut dyn eframe::Storage) {
        storage.set_string(THEME, self.theme.clone());
        storage.set_string(UI_FONT, self.ui_font.clone().unwrap_or_default());
        storage.set_string(UI_SIZE, self.ui_size.to_string());
        storage.set_string(CODE_FONT, self.code_font.clone().unwrap_or_default());
        storage.set_string(CODE_SIZE, self.code_size.to_string());
        storage.set_string(CHECK_UPDATES, self.check_updates.to_string());
    }
}
