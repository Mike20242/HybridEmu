use std::fs::File;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const FLASH_64K_SIZE: usize = 64 * 1024;
pub const FLASH_128K_SIZE: usize = 128 * 1024;
pub const SRAM_SIZE: usize = 64 * 1024;
const SECTOR_SIZE: usize = 4 * 1024;

/// Macronix MX29L010 (128 KiB / 1 Mbit) — standard chip ID supported by Pokémon R/S/E/FR/LG.
const MFR_MACRONIX_1M: u8 = 0xC2;
const DEV_MACRONIX_1M: u8 = 0x09;

/// Panasonic MN63F805MNP (64 KiB / 512 Kbit).
const MFR_PANASONIC_512K: u8 = 0x32;
const DEV_PANASONIC_512K: u8 = 0x1B;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveType {
    Sram,
    Flash64K,
    Flash128K,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlashState {
    Ready,
    Unlock1,
    Unlock2,
    WriteByte,
    BankSwitch,
}

pub struct GbaSaveMemory {
    pub save_type: SaveType,
    pub data: Vec<u8>,
    state: FlashState,
    id_mode: bool,
    erase_armed: bool,
    bank: usize,
    mfr_id: u8,
    dev_id: u8,
    pub dirty: bool,
    save_path: Option<PathBuf>,
}

impl GbaSaveMemory {
    pub fn detect_from_rom(rom: &[u8]) -> SaveType {
        // Scan 4-byte aligned offsets (standard Nintendo SDK save-type tag layout).
        let mut i = 0usize;
        while i + 8 <= rom.len() {
            let chunk = &rom[i..];
            if chunk.starts_with(b"FLASH1M_V") {
                return SaveType::Flash128K;
            }
            if chunk.starts_with(b"FLASH512_V") || chunk.starts_with(b"FLASH_V") {
                return SaveType::Flash64K;
            }
            if chunk.starts_with(b"SRAM_V") || chunk.starts_with(b"SRAM_F_V") {
                return SaveType::Sram;
            }
            i += 4;
        }
        SaveType::Sram
    }

    /// Extracts a safe 4-byte ASCII GBA game code from ROM header offset `0xAC..0xB0`.
    pub fn game_code_from_rom(rom: &[u8]) -> Option<String> {
        if rom.len() < 0xB0 {
            return None;
        }
        let raw = &rom[0xAC..0xB0];
        if raw.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'_') {
            Some(String::from_utf8_lossy(raw).into_owned())
        } else {
            None
        }
    }

    /// Computes a standard IEEE 802.3 CRC32 checksum of the full ROM bytes.
    pub fn rom_crc32(rom: &[u8]) -> u32 {
        let mut table = [0u32; 256];
        for i in 0..256 {
            let mut c = i as u32;
            for _ in 0..8 {
                let mask = (c & 1).wrapping_neg();
                c = (c >> 1) ^ (0xEDB8_8320 & mask);
            }
            table[i] = c;
        }
        let mut crc = 0xFFFF_FFFFu32;
        for &byte in rom {
            crc = table[((crc ^ byte as u32) & 0xFF) as usize] ^ (crc >> 8);
        }
        !crc
    }

    /// Returns a unique save filename stem (`<CODE>_<CRC32>`) so ROM hacks sharing
    /// the same base header (e.g. multiple `BPEE` Emerald hacks) never collide.
    pub fn save_key_from_rom(rom: &[u8]) -> String {
        let code = Self::game_code_from_rom(rom).unwrap_or_else(|| "GBA".to_owned());
        let crc = Self::rom_crc32(rom);
        format!("{code}_{crc:08x}")
    }

    pub fn new(save_type: SaveType) -> Self {
        let (size, mfr_id, dev_id) = match save_type {
            SaveType::Sram => (SRAM_SIZE, 0, 0),
            SaveType::Flash64K => (FLASH_64K_SIZE, MFR_PANASONIC_512K, DEV_PANASONIC_512K),
            SaveType::Flash128K => (FLASH_128K_SIZE, MFR_MACRONIX_1M, DEV_MACRONIX_1M),
        };
        Self {
            save_type,
            data: vec![0xFF; size],
            state: FlashState::Ready,
            id_mode: false,
            erase_armed: false,
            bank: 0,
            mfr_id,
            dev_id,
            dirty: false,
            save_path: None,
        }
    }

    pub fn attach_save_path(&mut self, path: PathBuf) {
        if let Ok(existing) = std::fs::read(&path) {
            let copy_len = existing.len().min(self.data.len());
            self.data[..copy_len].copy_from_slice(&existing[..copy_len]);
        }
        self.save_path = Some(path);
        self.dirty = false;
    }

    pub fn flush_if_dirty(&mut self) -> Result<(), String> {
        if !self.dirty {
            return Ok(());
        }
        let Some(path) = self.save_path.clone() else {
            return Ok(());
        };
        self.save_to_path(&path)?;
        self.dirty = false;
        Ok(())
    }

    fn save_to_path(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = path.with_extension("sav.tmp");
        let mut file =
            File::create(&tmp).map_err(|e| format!("Cannot create temp save file: {e}"))?;
        file.write_all(&self.data)
            .map_err(|e| format!("Cannot write save data: {e}"))?;
        file.flush()
            .map_err(|e| format!("Cannot flush save data: {e}"))?;
        drop(file);
        std::fs::rename(&tmp, path).map_err(|e| format!("Cannot finalize save file: {e}"))?;
        Ok(())
    }

    #[inline(always)]
    fn bank_offset(&self) -> usize {
        if self.save_type == SaveType::Flash128K {
            self.bank * 0x1_0000
        } else {
            0
        }
    }

    #[inline(always)]
    pub fn read8(&self, addr: u32) -> u8 {
        let off = (addr as usize) & 0xFFFF;
        match self.save_type {
            SaveType::Sram => self.data[off],
            SaveType::Flash64K | SaveType::Flash128K => {
                if self.id_mode {
                    match off {
                        0x0000 => self.mfr_id,
                        0x0001 => self.dev_id,
                        _ => self.data[self.bank_offset() + off],
                    }
                } else {
                    self.data[self.bank_offset() + off]
                }
            }
        }
    }

    #[inline(always)]
    pub fn write8(&mut self, addr: u32, val: u8) {
        let off = (addr as usize) & 0xFFFF;
        if self.save_type == SaveType::Sram {
            if self.data[off] != val {
                self.data[off] = val;
                self.dirty = true;
            }
            return;
        }

        match self.state {
            FlashState::WriteByte => {
                let idx = self.bank_offset() + off;
                // Flash programming can only clear bits (1 -> 0); erase resets bits to 1 (0xFF).
                let next = self.data[idx] & val;
                if next != self.data[idx] {
                    self.data[idx] = next;
                    self.dirty = true;
                }
                self.state = FlashState::Ready;
            }
            FlashState::BankSwitch => {
                if off == 0x0000 && self.save_type == SaveType::Flash128K {
                    self.bank = (val & 1) as usize;
                }
                self.state = FlashState::Ready;
            }
            FlashState::Ready => {
                if off == 0x5555 && val == 0xAA {
                    self.state = FlashState::Unlock1;
                } else if val == 0xF0 {
                    // Single-byte terminate / exit ID mode.
                    self.id_mode = false;
                    self.erase_armed = false;
                }
            }
            FlashState::Unlock1 => {
                if off == 0x2AAA && val == 0x55 {
                    self.state = FlashState::Unlock2;
                } else if val == 0xF0 {
                    self.id_mode = false;
                    self.erase_armed = false;
                    self.state = FlashState::Ready;
                } else {
                    self.state = FlashState::Ready;
                }
            }
            FlashState::Unlock2 => {
                if off == 0x5555 {
                    match val {
                        0x90 => {
                            self.id_mode = true;
                            self.erase_armed = false;
                            self.state = FlashState::Ready;
                        }
                        0xF0 => {
                            self.id_mode = false;
                            self.erase_armed = false;
                            self.state = FlashState::Ready;
                        }
                        0x80 => {
                            self.erase_armed = true;
                            self.state = FlashState::Ready;
                        }
                        0x10 if self.erase_armed => {
                            self.data.fill(0xFF);
                            self.erase_armed = false;
                            self.dirty = true;
                            self.state = FlashState::Ready;
                        }
                        0xA0 => {
                            self.erase_armed = false;
                            self.state = FlashState::WriteByte;
                        }
                        0xB0 if self.save_type == SaveType::Flash128K => {
                            self.erase_armed = false;
                            self.state = FlashState::BankSwitch;
                        }
                        _ => {
                            self.erase_armed = false;
                            self.state = FlashState::Ready;
                        }
                    }
                } else if self.erase_armed && val == 0x30 {
                    // Erase 4 KiB sector inside the active 64 KiB bank.
                    let sector_start = self.bank_offset() + (off & 0xF000);
                    let sector_end = sector_start + SECTOR_SIZE;
                    self.data[sector_start..sector_end].fill(0xFF);
                    self.erase_armed = false;
                    self.dirty = true;
                    self.state = FlashState::Ready;
                } else {
                    self.erase_armed = false;
                    self.state = FlashState::Ready;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd_prefix(mem: &mut GbaSaveMemory) {
        mem.write8(0x5555, 0xAA);
        mem.write8(0x2AAA, 0x55);
    }

    #[test]
    fn detects_pokemon_flash1m_tag_and_game_code() {
        let mut rom = vec![0u8; 0x1000];
        rom[0xAC..0xB0].copy_from_slice(b"BPEE");
        rom[0x800..0x80C].copy_from_slice(b"FLASH1M_V103");
        assert_eq!(GbaSaveMemory::detect_from_rom(&rom), SaveType::Flash128K);
        assert_eq!(GbaSaveMemory::game_code_from_rom(&rom).as_deref(), Some("BPEE"));
    }

    #[test]
    fn rom_hacks_sharing_game_code_get_distinct_save_keys() {
        let mut rom_a = vec![0u8; 0x1000];
        rom_a[0xAC..0xB0].copy_from_slice(b"BPEE");
        let mut rom_b = rom_a.clone();
        rom_b[0x200] = 0x42;

        let key_a = GbaSaveMemory::save_key_from_rom(&rom_a);
        let key_b = GbaSaveMemory::save_key_from_rom(&rom_b);
        assert!(key_a.starts_with("BPEE_"));
        assert!(key_b.starts_with("BPEE_"));
        assert_ne!(key_a, key_b);
        assert_eq!(GbaSaveMemory::rom_crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn flash_1m_id_write_bank_switch_and_sector_erase() {
        let mut flash = GbaSaveMemory::new(SaveType::Flash128K);
        assert_eq!(flash.data.len(), FLASH_128K_SIZE);
        assert_eq!(flash.read8(0x0000), 0xFF);

        // Enter chip ID mode and verify Macronix 1 Mbit ID.
        cmd_prefix(&mut flash);
        flash.write8(0x5555, 0x90);
        assert_eq!(flash.read8(0x0000), MFR_MACRONIX_1M);
        assert_eq!(flash.read8(0x0001), DEV_MACRONIX_1M);

        // Exit ID mode.
        cmd_prefix(&mut flash);
        flash.write8(0x5555, 0xF0);
        assert_eq!(flash.read8(0x0000), 0xFF);

        // Write byte 0x42 in bank 0 at 0x0100.
        cmd_prefix(&mut flash);
        flash.write8(0x5555, 0xA0);
        flash.write8(0x0100, 0x42);
        assert_eq!(flash.read8(0x0100), 0x42);
        assert!(flash.dirty);

        // Switch to bank 1 and write 0x9A at same offset 0x0100.
        cmd_prefix(&mut flash);
        flash.write8(0x5555, 0xB0);
        flash.write8(0x0000, 0x01);
        assert_eq!(flash.read8(0x0100), 0xFF);
        cmd_prefix(&mut flash);
        flash.write8(0x5555, 0xA0);
        flash.write8(0x0100, 0x9A);
        assert_eq!(flash.read8(0x0100), 0x9A);

        // Sector erase bank 1 sector 0 (0x0000..0x0FFF).
        cmd_prefix(&mut flash);
        flash.write8(0x5555, 0x80);
        cmd_prefix(&mut flash);
        flash.write8(0x0000, 0x30);
        assert_eq!(flash.read8(0x0100), 0xFF);

        // Switch back to bank 0 — byte 0x42 must remain intact!
        cmd_prefix(&mut flash);
        flash.write8(0x5555, 0xB0);
        flash.write8(0x0000, 0x00);
        assert_eq!(flash.read8(0x0100), 0x42);

        // Chip erase clears everything back to 0xFF.
        cmd_prefix(&mut flash);
        flash.write8(0x5555, 0x80);
        cmd_prefix(&mut flash);
        flash.write8(0x5555, 0x10);
        assert_eq!(flash.read8(0x0100), 0xFF);
    }

    #[test]
    fn flash_persists_to_disk_and_reloads() {
        let path = std::env::temp_dir().join(format!("hybridemu-flash-test-{}.sav", std::process::id()));
        let _ = std::fs::remove_file(&path);

        {
            let mut flash = GbaSaveMemory::new(SaveType::Flash128K);
            flash.attach_save_path(path.clone());
            cmd_prefix(&mut flash);
            flash.write8(0x5555, 0xA0);
            flash.write8(0x0010, 0x5A);
            cmd_prefix(&mut flash);
            flash.write8(0x5555, 0xB0);
            flash.write8(0x0000, 0x01);
            cmd_prefix(&mut flash);
            flash.write8(0x5555, 0xA0);
            flash.write8(0x0010, 0xC3);
            flash.flush_if_dirty().unwrap();
        }

        let mut reloaded = GbaSaveMemory::new(SaveType::Flash128K);
        reloaded.attach_save_path(path.clone());
        assert_eq!(reloaded.read8(0x0010), 0x5A);
        cmd_prefix(&mut reloaded);
        reloaded.write8(0x5555, 0xB0);
        reloaded.write8(0x0000, 0x01);
        assert_eq!(reloaded.read8(0x0010), 0xC3);
        let _ = std::fs::remove_file(&path);
    }
}
