#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BootMode {
    #[default]
    Ds,
    Gba,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisplayFilter {
    #[default]
    Nearest,
    Bilinear,
    Scanlines,
    LcdGrid,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ButtonSkin {
    #[default]
    Classic,
    Neon,
    Minimal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalMultiplayer {
    pub enabled: bool,
    pub max_players: u8,
}

impl Default for LocalMultiplayer {
    fn default() -> Self {
        Self {
            enabled: false,
            max_players: 2,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DsiSdCard {
    pub enabled: bool,
    pub image_path: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EmulatorSettings {
    pub boot_mode: BootMode,
    pub local_multiplayer: LocalMultiplayer,
    pub dsi_sd_card: DsiSdCard,
    pub button_skin: ButtonSkin,
    pub display_filter: DisplayFilter,
}
