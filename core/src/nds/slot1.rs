use std::path::Path;

pub const CARD_CHIP_ID: u32 = 0x0000_0FC2;
const BANNER_OFFSET: usize = 0x8000;
const BANNER_LEN: usize = 0x840;
const ROM_MIN_LEN: usize = BANNER_OFFSET + BANNER_LEN;
const LOGO_LEN: usize = 0x9C; // 156 bytes
const LOGO_CRC16: u16 = 0xCF56;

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

/// Searches user-supplied files on-device (never bundled in repo) for a valid
/// 156-byte boot logo matching CRC16 `0xCF56`.
pub fn find_boot_logo_in_dir(hybrid_emu_dir: &Path) -> Option<[u8; LOGO_LEN]> {
    // 1. User's gba_bios.bin (offset 0xA8..0x144)
    if let Ok(bytes) = std::fs::read(hybrid_emu_dir.join("gba_bios.bin")) {
        if bytes.len() >= 0xA8 + LOGO_LEN {
            let slice = &bytes[0xA8..0xA8 + LOGO_LEN];
            if nds_crc16(slice) == LOGO_CRC16 {
                let mut out = [0u8; LOGO_LEN];
                out.copy_from_slice(slice);
                return Some(out);
            }
        }
    }
    // 2. Any user-imported .nds ROM in HybridEmu/roms/ (offset 0xC0..0x15C)
    if let Ok(entries) = std::fs::read_dir(hybrid_emu_dir.join("roms")) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("nds")) {
                if let Ok(mut f) = std::fs::File::open(&p) {
                    use std::io::{Read, Seek, SeekFrom};
                    let mut buf = [0u8; LOGO_LEN];
                    if f.seek(SeekFrom::Start(0xC0)).is_ok() && f.read_exact(&mut buf).is_ok() {
                        if nds_crc16(&buf) == LOGO_CRC16 {
                            return Some(buf);
                        }
                    }
                }
            }
        }
    }
    // 3. User's inserted slot2.gba (offset 0x04..0xA0)
    if let Ok(mut f) = std::fs::File::open(hybrid_emu_dir.join("slot2.gba")) {
        use std::io::{Read, Seek, SeekFrom};
        let mut buf = [0u8; LOGO_LEN];
        if f.seek(SeekFrom::Start(0x04)).is_ok() && f.read_exact(&mut buf).is_ok() {
            if nds_crc16(&buf) == LOGO_CRC16 {
                return Some(buf);
            }
        }
    }
    None
}

fn rgb_to_bgr555(r: u8, g: u8, b: u8) -> u16 {
    ((r as u16 >> 3) & 0x1F) | (((g as u16 >> 3) & 0x1F) << 5) | (((b as u16 >> 3) & 0x1F) << 10)
}

/// Builds a crisp 32x32 4bpp tiled NDS banner icon for the virtual R4 card.
fn build_r4_banner() -> [u8; BANNER_LEN] {
    let mut banner = [0u8; BANNER_LEN];
    // Banner version 0x0001
    banner[0x000..0x002].copy_from_slice(&0x0001u16.to_le_bytes());

    // 16-color BGR555 palette (index 0 = transparent)
    let pal: [u16; 16] = [
        0x0000,                        // 0: transparent
        rgb_to_bgr555(28, 34, 44),     // 1: dark charcoal body
        rgb_to_bgr555(54, 64, 80),     // 2: border highlight
        rgb_to_bgr555(245, 196, 105),  // 3: gold accent bar
        rgb_to_bgr555(241, 245, 249),  // 4: crisp white "R4"
        rgb_to_bgr555(111, 231, 200),  // 5: mint accent dot
        rgb_to_bgr555(16, 20, 28),     // 6: deep shadow
        rgb_to_bgr555(200, 152, 68),   // 7: gold shadow
        0, 0, 0, 0, 0, 0, 0, 0,
    ];
    for (i, &c) in pal.iter().enumerate() {
        banner[0x220 + i * 2..0x220 + i * 2 + 2].copy_from_slice(&c.to_le_bytes());
    }

    // 32x32 indexed canvas
    let mut img = [[0u8; 32]; 32];
    for y in 2..30 {
        for x in 3..29 {
            // Rounded cartridge corners + top notch
            let corner = (x < 5 && y < 4) || (x > 26 && y < 4) || (x < 5 && y > 27) || (x > 26 && y > 27);
            if corner {
                continue;
            }
            if y == 2 || y == 29 || x == 3 || x == 28 {
                img[y][x] = 2;
            } else {
                img[y][x] = 1;
            }
        }
    }
    // Gold stripe across lower label
    for x in 4..28 {
        img[23][x] = 3;
        img[24][x] = 3;
        img[25][x] = 7;
    }
    // Small mint LED dot top-right
    img[5][24] = 5;
    img[5][25] = 5;
    img[6][24] = 5;
    img[6][25] = 5;

    // Draw bold "R" (x: 7..14, y: 8..20)
    const R_GLYPH: [&str; 11] = [
        "XXXXXX.",
        "XX...XX",
        "XX...XX",
        "XX...XX",
        "XXXXXX.",
        "XXXXX..",
        "XX..XX.",
        "XX...XX",
        "XX...XX",
        "XX...XX",
        "XX...XX",
    ];
    for (dy, row) in R_GLYPH.iter().enumerate() {
        for (dx, ch) in row.bytes().enumerate() {
            if ch == b'X' {
                img[9 + dy][7 + dx] = 4;
            }
        }
    }
    // Draw bold "4" (x: 16..24, y: 9..20)
    const FOUR_GLYPH: [&str; 11] = [
        "....XX.",
        "...XXX.",
        "..XXXX.",
        ".XX.XX.",
        "XX..XX.",
        "XX..XX.",
        "XXXXXXX",
        "XXXXXXX",
        "....XX.",
        "....XX.",
        "....XX.",
    ];
    for (dy, row) in FOUR_GLYPH.iter().enumerate() {
        for (dx, ch) in row.bytes().enumerate() {
            if ch == b'X' {
                img[9 + dy][17 + dx] = 4;
            }
        }
    }

    // Encode 4x4 grid of 8x8 4bpp tiles
    let mut tile_idx = 0usize;
    for ty in 0..4 {
        for tx in 0..4 {
            let tile_base = 0x020 + tile_idx * 32;
            for py in 0..8 {
                let ry = ty * 8 + py;
                for px_pair in 0..4 {
                    let rx = tx * 8 + px_pair * 2;
                    let lo = img[ry][rx] & 0x0F;
                    let hi = img[ry][rx + 1] & 0x0F;
                    banner[tile_base + py * 4 + px_pair] = lo | (hi << 4);
                }
            }
            tile_idx += 1;
        }
    }

    // Titles (English + Japanese fallback)
    let title = "R4 Revolution for DS\nHybridEmu";
    for lang_off in [0x240usize, 0x340usize, 0x440usize, 0x540usize, 0x640usize, 0x740usize] {
        for (i, unit) in title.encode_utf16().enumerate() {
            let p = lang_off + i * 2;
            if p + 2 <= BANNER_LEN {
                banner[p..p + 2].copy_from_slice(&unit.to_le_bytes());
            }
        }
    }

    // Banner CRC16 over 0x020..0x840 stored at 0x002..0x004
    let crc = nds_crc16(&banner[0x020..BANNER_LEN]);
    banner[0x002..0x004].copy_from_slice(&crc.to_le_bytes());
    banner
}

#[derive(Clone, Debug)]
enum TransferKind {
    None,
    Dummy,
    ChipId,
    RomData { offset: usize },
}

pub struct Slot1Card {
    pub rom: Vec<u8>,
    pub chip_id: u32,
    pub label: String,
    pub cmd: [u8; 8],
    transfer: TransferKind,
    cursor: usize,
}

impl Slot1Card {
    /// Builds a virtual R4 Revolution for DS Slot-1 cartridge.
    /// Uses `boot_logo` extracted at runtime from user-supplied files if available.
    pub fn new_r4(boot_logo: Option<[u8; LOGO_LEN]>) -> Self {
        let mut rom = vec![0u8; ROM_MIN_LEN];
        rom[0x00..0x0C].copy_from_slice(b"R4DS MENU\0\0\0");
        rom[0x0C..0x10].copy_from_slice(b"R4DS");
        rom[0x10..0x12].copy_from_slice(b"01");
        rom[0x14] = 0x00; // Device capacity (128 KiB class)
        rom[0x68..0x6C].copy_from_slice(&(BANNER_OFFSET as u32).to_le_bytes());
        rom[0x80..0x84].copy_from_slice(&(ROM_MIN_LEN as u32).to_le_bytes());
        rom[0x84..0x88].copy_from_slice(&0x4000u32.to_le_bytes());

        if let Some(logo) = boot_logo {
            rom[0xC0..0xC0 + LOGO_LEN].copy_from_slice(&logo);
        }
        let logo_crc = nds_crc16(&rom[0xC0..0xC0 + LOGO_LEN]);
        rom[0x15C..0x15E].copy_from_slice(&logo_crc.to_le_bytes());

        let hdr_crc = nds_crc16(&rom[0x00..0x15E]);
        rom[0x15E..0x160].copy_from_slice(&hdr_crc.to_le_bytes());

        let banner = build_r4_banner();
        rom[BANNER_OFFSET..BANNER_OFFSET + BANNER_LEN].copy_from_slice(&banner);

        Self {
            rom,
            chip_id: CARD_CHIP_ID,
            label: "R4 Revolution for DS".to_owned(),
            cmd: [0; 8],
            transfer: TransferKind::None,
            cursor: 0,
        }
    }

    /// Loads a user-supplied Slot-1 `.nds` ROM (e.g. `HybridEmu/r4.nds`).
    pub fn from_rom(rom: Vec<u8>, label: String) -> Self {
        Self {
            rom,
            chip_id: CARD_CHIP_ID,
            label,
            cmd: [0; 8],
            transfer: TransferKind::None,
            cursor: 0,
        }
    }

    pub fn load_from_hybrid_dir(hybrid_emu_dir: &Path) -> Self {
        let custom_r4 = hybrid_emu_dir.join("r4.nds");
        if custom_r4.is_file() {
            if let Ok(bytes) = std::fs::read(&custom_r4) {
                if bytes.len() >= 0x200 {
                    return Self::from_rom(bytes, "R4 Card (r4.nds)".to_owned());
                }
            }
        }
        let logo = find_boot_logo_in_dir(hybrid_emu_dir);
        Self::new_r4(logo)
    }

    pub fn start_command(&mut self) {
        self.cursor = 0;
        self.transfer = match self.cmd[0] {
            0x9F => TransferKind::Dummy,
            0x00 => TransferKind::RomData { offset: 0 },
            0x90 | 0xB8 => TransferKind::ChipId,
            0xB7 => {
                let raw = u32::from_be_bytes([
                    self.cmd[1],
                    self.cmd[2],
                    self.cmd[3],
                    self.cmd[4],
                ]) as usize;
                TransferKind::RomData { offset: raw }
            }
            _ => TransferKind::Dummy,
        };
    }

    pub fn read_word(&mut self) -> u32 {
        let word = match self.transfer {
            TransferKind::None | TransferKind::Dummy => 0xFFFF_FFFF,
            TransferKind::ChipId => self.chip_id,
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
    fn r4_card_serves_valid_header_chip_id_and_banner() {
        let mut card = Slot1Card::new_r4(None);

        // Chip ID command (0x90)
        card.cmd = [0x90, 0, 0, 0, 0, 0, 0, 0];
        card.start_command();
        assert_eq!(card.read_word(), CARD_CHIP_ID);

        // Header read command (0x00)
        card.cmd = [0x00, 0, 0, 0, 0, 0, 0, 0];
        card.start_command();
        let w0 = card.read_word();
        assert_eq!(&w0.to_le_bytes(), b"R4DS");

        // Header CRC16 must match 0x15E..0x160
        let stored_crc = u16::from_le_bytes([card.rom[0x15E], card.rom[0x15F]]);
        assert_eq!(nds_crc16(&card.rom[0x00..0x15E]), stored_crc);

        // Banner read command (0xB7 at 0x8000)
        let off = (BANNER_OFFSET as u32).to_be_bytes();
        card.cmd = [0xB7, off[0], off[1], off[2], off[3], 0, 0, 0];
        card.start_command();
        let banner_hdr = card.read_word();
        assert_eq!(banner_hdr & 0xFFFF, 0x0001); // banner version 1
        let banner_crc = (banner_hdr >> 16) as u16;
        assert_eq!(
            nds_crc16(&card.rom[BANNER_OFFSET + 0x020..BANNER_OFFSET + BANNER_LEN]),
            banner_crc
        );
    }
}
