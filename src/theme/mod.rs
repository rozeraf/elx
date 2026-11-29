pub mod colors;
pub mod icons;
pub mod style;

use crate::theme::colors::Palette;
use crate::theme::icons::IconManager;

pub struct Theme {
    pub icons: IconManager,
    pub colors: Palette,
}

impl Theme {
    pub fn new() -> Self {
        Self {
            icons: IconManager::new(),
            colors: Palette::builtin(),
        }
    }
}
