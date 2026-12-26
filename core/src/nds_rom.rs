use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub const ICON_SIZE: usize = 32;
pub const ICON_PIXELS: usize = ICON_SIZE * ICON_SIZE;
const MIN_NDS_ROM_SIZE: u64 = 0x200;
const BANNER_READ_LEN: usize = 0x840;

#[derive(Clone, Debug)]
pub struct NdsRomInfo {
    pub title: String,
    pub game_code: String,
    pub has_icon: bool,
    pub icon_argb: Vec<u32>,
}

fn read_utf16_title(slice: &[u8]) -> Option<String> {
    let mut units = Vec::with_capacity(slice.len() / 2);
    for pair in slice.chunks_exact(2) {
        let u = u16::from_le_bytes([pair[0], pair[1]]);
        if u == 0 {
            break;
        }
        units.push(u);
    }
    if units.is_empty() {
        return None;
    }
    let text = String::from_utf16_lossy(&units)
        .replace('\r', "")
        .trim()
        .to_owned();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn decode_banner_icon(banner: &[u8]) -> Vec<u32> {
    let mut out = vec![0u32; ICON_PIXELS];
    if banner.len() < 0x240 {
        return out;
    }
    let tiles = &banner[0x020..0x220];
    let pal_bytes = &banner[0x220..0x240];
    let mut palette = [0u32; 16];
    for i in 1..16 {
        let c = u16::from_le_bytes([pal_bytes[i * 2], pal_bytes[i * 2 + 1]]);
        let r = ((c & 0x1F) as u32 * 255) / 31;
        let g = (((c >> 5) & 0x1F) as u32 * 255) / 31;
        let b = (((c >> 10) & 0x1F) as u32 * 255) / 31;
        palette[i] = 0xFF00_0000 | (r << 16) | (g << 8) | b;
    }

    // 4x4 grid of 8x8 4bpp tiles
    let mut tile_idx = 0usize;
    for ty in 0..4 {
        for tx in 0..4 {
            let tile = &tiles[tile_idx * 32..(tile_idx + 1) * 32];
            for py in 0..8 {
                let row_y = ty * 8 + py;
                for px_pair in 0..4 {
                    let b = tile[py * 4 + px_pair];
                    let x0 = tx * 8 + px_pair * 2;
                    let c0 = (b & 0x0F) as usize;
                    let c1 = ((b >> 4) & 0x0F) as usize;
                    out[row_y * ICON_SIZE + x0] = palette[c0];
                    out[row_y * ICON_SIZE + x0 + 1] = palette[c1];
                }
            }
            tile_idx += 1;
        }
    }
    out
}

/// Validates an `.nds` file header (without loading the entire ROM into memory).
pub fn validate_nds_rom(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Cannot inspect NDS ROM: {e}"))?;
    if !meta.is_file() {
        return Err("Selected NDS ROM path is not a file.".to_owned());
    }
    if meta.len() < MIN_NDS_ROM_SIZE {
        return Err("Selected file is too small to be a Nintendo DS ROM.".to_owned());
    }
    Ok(())
}

/// Reads only the NDS header and icon/banner block via seeking — instant even for 512 MiB ROMs.
pub fn read_nds_rom_info(path: &Path) -> Result<NdsRomInfo, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("Cannot open NDS ROM: {e}"))?;
    let file_len = meta.len();
    if file_len < MIN_NDS_ROM_SIZE {
        return Err("Selected file is too small to be a Nintendo DS ROM.".to_owned());
    }
    let mut file = File::open(path).map_err(|e| format!("Cannot open NDS ROM: {e}"))?;
    let mut header = [0u8; 0x200];
    file.read_exact(&mut header)
        .map_err(|e| format!("Cannot read NDS header: {e}"))?;

    let fallback_title = std::str::from_utf8(&header[0x00..0x0C])
        .unwrap_or("")
        .trim_matches('\0')
        .trim()
        .to_owned();
    let game_code = std::str::from_utf8(&header[0x0C..0x10])
        .unwrap_or("")
        .trim_matches('\0')
        .trim()
        .to_owned();

    let banner_off = u32::from_le_bytes([
        header[0x68],
        header[0x69],
        header[0x6A],
        header[0x6B],
    ]) as u64;

    let mut title = fallback_title;
    let mut has_icon = false;
    let mut icon_argb = vec![0u32; ICON_PIXELS];

    if banner_off >= 0x200 && banner_off + 0x440 <= file_len {
        let to_read = BANNER_READ_LEN.min((file_len - banner_off) as usize);
        let mut banner = vec![0u8; to_read];
        if file.seek(SeekFrom::Start(banner_off)).is_ok() && file.read_exact(&mut banner).is_ok() {
            icon_argb = decode_banner_icon(&banner);
            has_icon = icon_argb.iter().any(|&px| (px >> 24) != 0);
            if banner.len() >= 0x440 {
                // Prefer English title (+0x340), fall back to Japanese (+0x240)
                if let Some(en) = read_utf16_title(&banner[0x340..0x440]) {
                    title = en;
                } else if let Some(jp) = read_utf16_title(&banner[0x240..0x340]) {
                    title = jp;
                }
            }
        }
    }

    if title.is_empty() {
        title = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Nintendo DS ROM")
            .to_owned();
    }

    Ok(NdsRomInfo {
        title,
        game_code,
        has_icon,
        icon_argb,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_title_code_and_icon_from_synthetic_nds() {
        let path = std::env::temp_dir().join(format!("hybridemu-nds-meta-{}.nds", std::process::id()));
        let mut rom = vec![0u8; 0x1000];
        rom[0x00..0x0C].copy_from_slice(b"TEST GAME\0\0\0");
        rom[0x0C..0x10].copy_from_slice(b"ATST");
        let banner_off = 0x400u32;
        rom[0x68..0x6C].copy_from_slice(&banner_off.to_le_bytes());

        // Palette entry 1 = pure red (BGR555 0x001F), tile 0 pixel (0,0) = 1
        let bo = banner_off as usize;
        rom[bo..bo + 2].copy_from_slice(&1u16.to_le_bytes());
        rom[bo + 0x020] = 0x01; // x=0 is index 1, x=1 is index 0 (transparent)
        rom[bo + 0x222..bo + 0x224].copy_from_slice(&0x001Fu16.to_le_bytes());

        // English title: "Super Test\nNintendo"
        let en = "Super Test\nNintendo";
        for (i, ch) in en.encode_utf16().enumerate() {
            let p = bo + 0x340 + i * 2;
            rom[p..p + 2].copy_from_slice(&ch.to_le_bytes());
        }

        std::fs::write(&path, &rom).unwrap();
        let info = read_nds_rom_info(&path).unwrap();
        let _ = std::fs::remove_file(&path);

        assert_eq!(info.title, "Super Test\nNintendo");
        assert_eq!(info.game_code, "ATST");
        assert!(info.has_icon);
        assert_eq!(info.icon_argb[0], 0xFFFF_0000);
        assert_eq!(info.icon_argb[1], 0x0000_0000);
    }
}
