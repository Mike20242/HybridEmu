pub const CARD_CHIP_ID_BASE: u32 = 0x0000_00C2;
const KEYBUF_BYTES: usize = 0x1048; // 18 P-entries + 4*256 S-entries (4168 bytes)
const KEYBUF_WORDS: usize = KEYBUF_BYTES / 4;

/// Standard Nintendo DS Modbus CRC-16 (poly 0xA001, init 0xFFFF).
pub fn nds_crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

/// Computes a realistic NTR Slot-1 chip ID from the ROM size.
pub fn chip_id_for_rom_len(len: usize) -> u32 {
    let size_byte: u32 = match len {
        0..=0x000F_FFFF => 0x00,
        0x0010_0000..=0x00FF_FFFF => 0x0F,
        0x0100_0000..=0x01FF_FFFF => 0x1F,
        0x0200_0000..=0x03FF_FFFF => 0x3F,
        0x0400_0000..=0x07FF_FFFF => 0x7F,
        _ => 0xFF,
    };
    CARD_CHIP_ID_BASE | (size_byte << 8)
}

#[derive(Clone)]
struct Key1Cipher {
    keybuf: [u32; KEYBUF_WORDS],
}

impl Key1Cipher {
    /// Initializes the NDS Blowfish KEY1 cipher from the ROM game code and the
    /// user's `bios7.bin` key table at offset `0x30..0x1078` (never bundled in repo).
    fn from_bios7(gamecode: u32, bios7: &[u8]) -> Option<Self> {
        Self::from_bios7_level(gamecode, bios7, 2)
    }

    fn from_bios7_level(gamecode: u32, bios7: &[u8], level: u32) -> Option<Self> {
        if bios7.len() < 0x30 + KEYBUF_BYTES {
            return None;
        }
        let mut keybuf = [0u32; KEYBUF_WORDS];
        for i in 0..KEYBUF_WORDS {
            let o = 0x30 + i * 4;
            keybuf[i] = u32::from_le_bytes([bios7[o], bios7[o + 1], bios7[o + 2], bios7[o + 3]]);
        }
        let mut cipher = Self { keybuf };
        cipher.init_keycode(gamecode, level, 2);
        Some(cipher)
    }

    fn encrypt64(&self, y0: &mut u32, y1: &mut u32) {
        let mut y = *y0;
        let mut x = *y1;
        for i in 0..=0x0F {
            let z = self.keybuf[i] ^ x;
            let a = self.keybuf[0x012 + ((z >> 24) & 0xFF) as usize];
            let b = self.keybuf[0x112 + ((z >> 16) & 0xFF) as usize];
            let c = self.keybuf[0x212 + ((z >> 8) & 0xFF) as usize];
            let d = self.keybuf[0x312 + (z & 0xFF) as usize];
            x = (a.wrapping_add(b) ^ c).wrapping_add(d) ^ y;
            y = z;
        }
        *y0 = x ^ self.keybuf[0x10];
        *y1 = y ^ self.keybuf[0x11];
    }

    fn decrypt64(&self, y0: &mut u32, y1: &mut u32) {
        let mut y = *y0;
        let mut x = *y1;
        for i in (0x02..=0x11).rev() {
            let z = self.keybuf[i] ^ x;
            let a = self.keybuf[0x012 + ((z >> 24) & 0xFF) as usize];
            let b = self.keybuf[0x112 + ((z >> 16) & 0xFF) as usize];
            let c = self.keybuf[0x212 + ((z >> 8) & 0xFF) as usize];
            let d = self.keybuf[0x312 + (z & 0xFF) as usize];
            x = (a.wrapping_add(b) ^ c).wrapping_add(d) ^ y;
            y = z;
        }
        *y0 = x ^ self.keybuf[0x01];
        *y1 = y ^ self.keybuf[0x00];
    }

    fn apply_keycode(&mut self, keycode: &mut [u32; 3], modulo: u32) {
        let mut k1 = keycode[1];
        let mut k2 = keycode[2];
        self.encrypt64(&mut k1, &mut k2);
        keycode[1] = k1;
        keycode[2] = k2;

        let mut k0 = keycode[0];
        let mut k1b = keycode[1];
        self.encrypt64(&mut k0, &mut k1b);
        keycode[0] = k0;
        keycode[1] = k1b;

        let mut s0 = 0u32;
        let mut s1 = 0u32;
        for i in 0..=0x11 {
            let word_idx = (i * 4) % modulo as usize;
            let kc_word = keycode[(word_idx / 4) % 3].swap_bytes();
            self.keybuf[i] ^= kc_word;
        }
        for i in (0..KEYBUF_WORDS).step_by(2) {
            self.encrypt64(&mut s0, &mut s1);
            self.keybuf[i] = s1;
            self.keybuf[i + 1] = s0;
        }
    }

    fn init_keycode(&mut self, idcode: u32, level: u32, modulo: u32) {
        let mut keycode = [idcode, idcode / 2, idcode.wrapping_shl(1)];
        if level >= 1 {
            self.apply_keycode(&mut keycode, modulo * 4);
        }
        if level >= 2 {
            self.apply_keycode(&mut keycode, modulo * 4);
        }
        keycode[1] = keycode[1].wrapping_mul(modulo);
        keycode[2] /= modulo;
        if level >= 3 {
            self.apply_keycode(&mut keycode, modulo * 4);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardMode {
    Unencrypted,
    Key1,
    Key2,
}

#[derive(Clone, Debug)]
enum TransferKind {
    None,
    Dummy,
    ChipId,
    HeaderData,
    RomData { offset: usize },
}

pub struct Slot1Card {
    pub rom: Vec<u8>,
    pub chip_id: u32,
    pub mode: CardMode,
    pub cmd: [u8; 8],
    key1: Option<Key1Cipher>,
    transfer: TransferKind,
    cursor: usize,
}

impl Slot1Card {
    pub fn from_rom(rom: Vec<u8>) -> Self {
        let chip_id = chip_id_for_rom_len(rom.len());
        Self {
            rom,
            chip_id,
            mode: CardMode::Unencrypted,
            cmd: [0; 8],
            key1: None,
            transfer: TransferKind::None,
            cursor: 0,
        }
    }

    /// Initializes KEY1 Blowfish command decryption using the loaded `bios7.bin`,
    /// and re-encrypts decrypted Secure Area dumps (`0xE7FFDEFF`) in-place so the
    /// real DS BIOS validates `"encryObj"` and displays the cartridge on the home menu.
    pub fn init_key1(&mut self, bios7: &[u8]) {
        if self.rom.len() >= 0x10 {
            let gamecode = u32::from_le_bytes([
                self.rom[0x0C],
                self.rom[0x0D],
                self.rom[0x0E],
                self.rom[0x0F],
            ]);
            self.key1 = Key1Cipher::from_bios7(gamecode, bios7);

            if self.rom.len() >= 0x4800 && self.rom[0x4000..0x4004] == [0xFF, 0xDE, 0xFF, 0xE7] {
                if let (Some(k2), Some(k3)) = (
                    Key1Cipher::from_bios7_level(gamecode, bios7, 2),
                    Key1Cipher::from_bios7_level(gamecode, bios7, 3),
                ) {
                    // Restore standard Secure Area header marker, then encrypt with level 3
                    // and double-encrypt the first 8 bytes with level 2 (per GBATEK).
                    self.rom[0x4000..0x4008].copy_from_slice(b"encryObj");
                    for off in (0x4000..0x4800).step_by(8) {
                        let mut lo = u32::from_le_bytes([
                            self.rom[off],
                            self.rom[off + 1],
                            self.rom[off + 2],
                            self.rom[off + 3],
                        ]);
                        let mut hi = u32::from_le_bytes([
                            self.rom[off + 4],
                            self.rom[off + 5],
                            self.rom[off + 6],
                            self.rom[off + 7],
                        ]);
                        k3.encrypt64(&mut lo, &mut hi);
                        self.rom[off..off + 4].copy_from_slice(&lo.to_le_bytes());
                        self.rom[off + 4..off + 8].copy_from_slice(&hi.to_le_bytes());
                    }
                    let mut lo = u32::from_le_bytes([
                        self.rom[0x4000],
                        self.rom[0x4001],
                        self.rom[0x4002],
                        self.rom[0x4003],
                    ]);
                    let mut hi = u32::from_le_bytes([
                        self.rom[0x4004],
                        self.rom[0x4005],
                        self.rom[0x4006],
                        self.rom[0x4007],
                    ]);
                    k2.encrypt64(&mut lo, &mut hi);
                    self.rom[0x4000..0x4004].copy_from_slice(&lo.to_le_bytes());
                    self.rom[0x4004..0x4008].copy_from_slice(&hi.to_le_bytes());
                }
            }
        }
    }

    pub fn start_command(&mut self) {
        self.cursor = 0;

        match self.mode {
            CardMode::Unencrypted => match self.cmd[0] {
                0x9F => self.transfer = TransferKind::Dummy,
                0x00 => self.transfer = TransferKind::HeaderData,
                0x90 => self.transfer = TransferKind::ChipId,
                0x3C => {
                    self.mode = CardMode::Key1;
                    self.transfer = TransferKind::Dummy;
                }
                0xB7 => {
                    let raw = u32::from_be_bytes([
                        self.cmd[1],
                        self.cmd[2],
                        self.cmd[3],
                        self.cmd[4],
                    ]) as usize;
                    let off = if raw < 0x8000 { 0x8000 | (raw & 0x1FF) } else { raw };
                    self.transfer = TransferKind::RomData { offset: off };
                }
                0xB8 => self.transfer = TransferKind::ChipId,
                _ => self.transfer = TransferKind::Dummy,
            },
            CardMode::Key1 => {
                // Decrypt 64-bit KEY1 command when Blowfish keybuf is initialized.
                let dec_bytes = if let Some(k1) = &self.key1 {
                    let mut lo = u32::from_be_bytes([self.cmd[4], self.cmd[5], self.cmd[6], self.cmd[7]]);
                    let mut hi = u32::from_be_bytes([self.cmd[0], self.cmd[1], self.cmd[2], self.cmd[3]]);
                    k1.decrypt64(&mut lo, &mut hi);
                    let hb = hi.to_be_bytes();
                    let lb = lo.to_be_bytes();
                    [hb[0], hb[1], hb[2], hb[3], lb[0], lb[1], lb[2], lb[3]]
                } else {
                    self.cmd
                };
                let op = dec_bytes[0] >> 4;
                match op {
                    0x4 => {
                        // Activate KEY2 ack
                        self.transfer = TransferKind::Dummy;
                    }
                    0x1 => {
                        // KEY1 Get Chip ID
                        self.transfer = TransferKind::ChipId;
                    }
                    0x2 => {
                        // GBATEK KEY1 command `2bbbbiiijjjjkkkk`: read 4 KiB Secure Area block
                        // at offset `bbbb * 0x1000` (bbbb = 0x0004..=0x0007).
                        let block = (((dec_bytes[0] & 0x0F) as usize) << 12)
                            | ((dec_bytes[1] as usize) << 4)
                            | ((dec_bytes[2] as usize) >> 4);
                        let off = if (4..=7).contains(&block) {
                            block * 0x1000
                        } else {
                            0x4000 + (block & 3) * 0x1000
                        };
                        self.transfer = TransferKind::RomData { offset: off };
                    }
                    0xA => {
                        // Enter KEY2 (Main Data Mode)
                        self.mode = CardMode::Key2;
                        self.transfer = TransferKind::Dummy;
                    }
                    _ => self.transfer = TransferKind::Dummy,
                }
            }
            CardMode::Key2 => match self.cmd[0] {
                0xB8 | 0x90 => self.transfer = TransferKind::ChipId,
                0x00 => self.transfer = TransferKind::HeaderData,
                0xB7 => {
                    let raw = u32::from_be_bytes([
                        self.cmd[1],
                        self.cmd[2],
                        self.cmd[3],
                        self.cmd[4],
                    ]) as usize;
                    let off = if raw < 0x8000 { 0x8000 | (raw & 0x1FF) } else { raw };
                    self.transfer = TransferKind::RomData { offset: off };
                }
                _ => self.transfer = TransferKind::Dummy,
            },
        }
    }

    pub fn read_word(&mut self) -> u32 {
        let word = match self.transfer {
            TransferKind::None | TransferKind::Dummy => 0xFFFF_FFFF,
            TransferKind::ChipId => self.chip_id,
            TransferKind::HeaderData => {
                // DS hardware returns header bytes 0x000..0x1FF (repeating cleanly on larger reads).
                let pos = self.cursor & 0x1FF;
                if pos + 4 <= self.rom.len() {
                    u32::from_le_bytes([
                        self.rom[pos],
                        self.rom[pos + 1],
                        self.rom[pos + 2],
                        self.rom[pos + 3],
                    ])
                } else {
                    0xFFFF_FFFF
                }
            }
            TransferKind::RomData { offset } => {
                let pos = offset.wrapping_add(self.cursor);
                if pos + 4 <= self.rom.len() {
                    u32::from_le_bytes([
                        self.rom[pos],
                        self.rom[pos + 1],
                        self.rom[pos + 2],
                        self.rom[pos + 3],
                    ])
                } else {
                    0xFFFF_FFFF
                }
            }
        };
        self.cursor = self.cursor.wrapping_add(4);
        word
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key1_transition_and_key2_banner_read() {
        let mut rom = vec![0u8; 0x1_0000];
        rom[0x0C..0x10].copy_from_slice(b"TEST");
        rom[0x4000..0x4004].copy_from_slice(&0xAAAA_4000u32.to_le_bytes());
        rom[0x5000..0x5004].copy_from_slice(&0xBBBB_5000u32.to_le_bytes());
        rom[0x6000..0x6004].copy_from_slice(&0xCCCC_6000u32.to_le_bytes());
        rom[0x7000..0x7004].copy_from_slice(&0xDDDD_7000u32.to_le_bytes());
        rom[0x8000..0x8004].copy_from_slice(&0x1234_0001u32.to_le_bytes());

        // Synthetic non-copyrighted table in place of bios7.bin for unit testing cipher symmetry
        let mut fake_bios7 = vec![0u8; 0x2000];
        for i in 0..KEYBUF_BYTES {
            fake_bios7[0x30 + i] = ((i.wrapping_mul(37)) ^ 0xA5) as u8;
        }

        let mut card = Slot1Card::from_rom(rom);
        card.init_key1(&fake_bios7);
        assert_eq!(card.chip_id, 0x0000_00C2);

        // 0x00 unencrypted header read
        card.cmd = [0x00, 0, 0, 0, 0, 0, 0, 0];
        card.start_command();
        assert_eq!(card.mode, CardMode::Unencrypted);

        // 0x3C enters KEY1
        card.cmd = [0x3C, 0, 0, 0, 0, 0, 0, 0];
        card.start_command();
        assert_eq!(card.mode, CardMode::Key1);

        // Encrypt 0x1000_0000_0000_0000 (KEY1 Get Chip ID)
        let k1 = card.key1.clone().unwrap();
        let (mut lo, mut hi) = (0u32, 0x1000_0000u32);
        k1.encrypt64(&mut lo, &mut hi);
        card.cmd[0..4].copy_from_slice(&hi.to_be_bytes());
        card.cmd[4..8].copy_from_slice(&lo.to_be_bytes());
        card.start_command();
        assert_eq!(card.read_word(), card.chip_id);

        // Verify all four KEY1 `2bbbb...` Secure Area 4 KiB pages (0x4000..=0x7000).
        for (blk, expected) in [
            (4u32, 0xAAAA_4000u32),
            (5u32, 0xBBBB_5000u32),
            (6u32, 0xCCCC_6000u32),
            (7u32, 0xDDDD_7000u32),
        ] {
            let (mut lo_s, mut hi_s) = (0u32, 0x2000_0000u32 | (blk << 12));
            k1.encrypt64(&mut lo_s, &mut hi_s);
            card.cmd[0..4].copy_from_slice(&hi_s.to_be_bytes());
            card.cmd[4..8].copy_from_slice(&lo_s.to_be_bytes());
            card.start_command();
            assert_eq!(card.read_word(), expected, "mismatch for KEY1 block {blk}");
        }

        // Encrypt 0xA000_0000_0000_0000 (Enter KEY2)
        let (mut lo2, mut hi2) = (0u32, 0xA000_0000u32);
        k1.encrypt64(&mut lo2, &mut hi2);
        card.cmd[0..4].copy_from_slice(&hi2.to_be_bytes());
        card.cmd[4..8].copy_from_slice(&lo2.to_be_bytes());
        card.start_command();
        assert_eq!(card.mode, CardMode::Key2);

        // 0xB7 reads offset 0x8000 in KEY2 mode
        let off = 0x8000u32.to_be_bytes();
        card.cmd = [0xB7, off[0], off[1], off[2], off[3], 0, 0, 0];
        card.start_command();
        assert_eq!(card.read_word(), 0x1234_0001);
    }
}
