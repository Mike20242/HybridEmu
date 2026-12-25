use std::path::Path;

use crate::bios::DsBiosSet;
use crate::gba::Gba;
use crate::nds::gpu2d::{SCREEN_H, SCREEN_W};
use crate::nds::Nds;

enum ActiveCore {
    Nds(Box<Nds>),
    Gba(Box<Gba>),
}

pub struct HybridSystem {
    core: ActiveCore,
    gba_bios: Option<Vec<u8>>,
}

impl HybridSystem {
    pub fn new(ds_bios: DsBiosSet, gba_bios: Option<Vec<u8>>) -> Self {
        Self {
            core: ActiveCore::Nds(Box::new(Nds::new(ds_bios))),
            gba_bios,
        }
    }

    pub fn is_gba_mode(&self) -> bool {
        matches!(self.core, ActiveCore::Gba(_))
    }

    pub fn set_rtc_utc_offset_secs(&mut self, offset_secs: i64) {
        if let ActiveCore::Nds(nds) = &mut self.core {
            nds.set_rtc_utc_offset_secs(offset_secs);
        }
    }

    pub fn insert_gba_cart_from_path(&mut self, path: &Path) -> Result<(), String> {
        let data = std::fs::read(path)
            .map_err(|error| format!("Cannot read GBA cartridge ROM: {error}"))?;
        if data.len() < 0xC0 {
            return Err("Selected file is too small to be a valid GBA ROM.".to_owned());
        }
        if data.len() > 64 * 1024 * 1024 {
            return Err("GBA ROM exceeds the 64 MiB maximum supported size.".to_owned());
        }
        if let ActiveCore::Nds(nds) = &mut self.core {
            nds.insert_gba_cart(Some(data));
            Ok(())
        } else {
            Err("Cannot hot-swap cartridge while already running in GBA mode.".to_owned())
        }
    }

    pub fn insert_gba_cart(&mut self, rom: Option<Vec<u8>>) {
        if let ActiveCore::Nds(nds) = &mut self.core {
            nds.insert_gba_cart(rom);
        }
    }

    pub fn set_touch(&mut self, down: bool, x: u8, y: u8) {
        if let ActiveCore::Nds(nds) = &mut self.core {
            nds.set_touch(down, x, y);
        }
    }

    pub fn set_keys(&mut self, mask: u16) {
        match &mut self.core {
            ActiveCore::Nds(nds) => nds.set_keys(mask),
            ActiveCore::Gba(gba) => gba.set_keys(mask),
        }
    }

    /// Runs one frame, automatically transitioning into GBA mode (running GBA BIOS -> ROM)
    /// when the DS firmware triggers `HALTCNT = 0x40` after tapping "Start GBA Game".
    pub fn run_frame(&mut self) {
        let switch_to_gba = match &mut self.core {
            ActiveCore::Nds(nds) => {
                nds.run_frame();
                if nds.bus.enter_gba_mode && nds.bus.gba_rom.is_some() {
                    let gba_on_top = (nds.bus.powcnt1 & (1 << 15)) != 0;
                    nds.bus.gba_rom.take().map(|rom| (rom, gba_on_top))
                } else {
                    None
                }
            }
            ActiveCore::Gba(gba) => {
                gba.run_frame();
                None
            }
        };

        if let Some((rom, gba_on_top)) = switch_to_gba {
            let bios = self.gba_bios.clone();
            self.core = ActiveCore::Gba(Box::new(Gba::new(bios, rom, gba_on_top)));
        }
    }

    pub fn copy_combined_frame(&self, dst: &mut [u32]) {
        match &self.core {
            ActiveCore::Nds(nds) => nds.copy_combined_frame(dst),
            ActiveCore::Gba(gba) => gba.copy_combined_frame(dst),
        }
    }

    pub fn copy_combined_frame_i32(&self, dst: &mut [i32]) {
        let total = SCREEN_W * SCREEN_H * 2;
        if dst.len() < total {
            return;
        }
        let mut tmp = vec![0u32; total];
        self.copy_combined_frame(&mut tmp);
        for (o, &p) in dst[..total].iter_mut().zip(tmp.iter()) {
            *o = p as i32;
        }
    }

    pub fn drain_audio(&mut self, dst: &mut [i16]) -> usize {
        match &mut self.core {
            ActiveCore::Nds(nds) => nds.drain_audio(dst),
            ActiveCore::Gba(gba) => gba.drain_audio(dst),
        }
    }
}
