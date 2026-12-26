use std::path::{Path, PathBuf};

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
    gba_save_dir: Option<PathBuf>,
    frame_buf: Vec<u32>,
}

impl HybridSystem {
    pub fn new(ds_bios: DsBiosSet, gba_bios: Option<Vec<u8>>) -> Self {
        Self {
            core: ActiveCore::Nds(Box::new(Nds::new(ds_bios))),
            gba_bios,
            gba_save_dir: None,
            frame_buf: vec![0u32; SCREEN_W * SCREEN_H * 2],
        }
    }

    pub fn new_gba(gba_bios: Vec<u8>, rom: Vec<u8>) -> Self {
        Self::new_gba_with_save_dir(gba_bios, rom, None)
    }

    pub fn new_gba_with_save_dir(
        gba_bios: Vec<u8>,
        rom: Vec<u8>,
        save_dir: Option<PathBuf>,
    ) -> Self {
        Self {
            core: ActiveCore::Gba(Box::new(Gba::new_with_save_dir(
                Some(gba_bios),
                rom,
                true,
                save_dir.as_deref(),
            ))),
            gba_bios: None,
            gba_save_dir: save_dir,
            frame_buf: vec![0u32; SCREEN_W * SCREEN_H * 2],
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
            self.gba_save_dir = path.parent().map(|p| p.join("saves"));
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

    pub fn set_slot2_mode(&mut self, mode: crate::nds::slot2::Slot2Mode) {
        if let ActiveCore::Nds(nds) = &mut self.core {
            nds.set_slot2_mode(mode);
        }
    }

    pub fn is_rumble_active(&self) -> bool {
        if let ActiveCore::Nds(nds) = &self.core {
            nds.is_rumble_active()
        } else {
            false
        }
    }

    pub fn insert_slot1_from_path(&mut self, path: &Path) -> Result<(), String> {
        let data = std::fs::read(path)
            .map_err(|e| format!("Cannot read NDS ROM: {e}"))?;
        if data.len() < 0x200 {
            return Err("Selected file is too small to be an NDS ROM.".to_owned());
        }
        if let ActiveCore::Nds(nds) = &mut self.core {
            nds.insert_slot1_card(Some(crate::nds::slot1::Slot1Card::from_rom(data)));
            Ok(())
        } else {
            Err("Cannot insert DS cartridge while in GBA mode.".to_owned())
        }
    }

    pub fn boot_slot1_from_path(&mut self, nds_path: &Path) -> Result<(), String> {
        let data = std::fs::read(nds_path)
            .map_err(|e| format!("Cannot read NDS ROM: {e}"))?;
        if let ActiveCore::Nds(nds) = &mut self.core {
            nds.boot_slot1_direct(data)
        } else {
            Err("Cannot launch DS ROM while in GBA mode.".to_owned())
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
                if nds.bus.enter_gba_mode && nds.bus.slot2.gba_rom.is_some() {
                    // Honor DS Firmware user settings (+0x64 bit 1: 0 = top, 1 = bottom).
                    let gba_on_top = nds.bus.spi.gba_on_top();
                    nds.bus.slot2.gba_rom.take().map(|rom| (rom, gba_on_top))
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
            self.core = ActiveCore::Gba(Box::new(Gba::new_with_save_dir(
                bios,
                rom,
                gba_on_top,
                self.gba_save_dir.as_deref(),
            )));
        }
    }

    pub fn copy_combined_frame(&self, dst: &mut [u32]) {
        match &self.core {
            ActiveCore::Nds(nds) => nds.copy_combined_frame(dst),
            ActiveCore::Gba(gba) => gba.copy_combined_frame(dst),
        }
    }

    pub fn render_combined_i32(&mut self) -> &[i32] {
        let total = SCREEN_W * SCREEN_H * 2;
        if self.frame_buf.len() < total {
            self.frame_buf.resize(total, 0);
        }
        match &self.core {
            ActiveCore::Nds(nds) => nds.copy_combined_frame(&mut self.frame_buf),
            ActiveCore::Gba(gba) => gba.copy_combined_frame(&mut self.frame_buf),
        }
        // Safe: u32 and i32 have identical size and alignment (4 bytes).
        unsafe { std::slice::from_raw_parts(self.frame_buf.as_ptr() as *const i32, total) }
    }

    pub fn copy_combined_frame_i32(&self, dst: &mut [i32]) {
        let total = SCREEN_W * SCREEN_H * 2;
        if dst.len() < total {
            return;
        }
        let dst_u32 = unsafe { std::slice::from_raw_parts_mut(dst.as_mut_ptr() as *mut u32, total) };
        self.copy_combined_frame(dst_u32);
    }

    pub fn drain_audio(&mut self, dst: &mut [i16]) -> usize {
        match &mut self.core {
            ActiveCore::Nds(nds) => nds.drain_audio(dst),
            ActiveCore::Gba(gba) => gba.drain_audio(dst),
        }
    }
}
