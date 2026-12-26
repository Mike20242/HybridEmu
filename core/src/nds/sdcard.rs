//! Placeholder for future SD Card support.

#[derive(Clone, Debug, Default)]
pub struct SdCard {
    pub inserted: bool,
}

impl SdCard {
    pub fn placeholder() -> Self {
        Self { inserted: false }
    }
}
