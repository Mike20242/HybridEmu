use std::collections::HashSet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use zip::ZipArchive;

pub const DS_BIOS7_SIZE: u64 = 16 * 1024;
pub const DS_BIOS9_SIZE: u64 = 4 * 1024;
pub const DS_FIRMWARE_SIZE_128K: u64 = 128 * 1024;
pub const DS_FIRMWARE_SIZE_256K: u64 = 256 * 1024;
pub const DSI_BIOS7_SIZE: u64 = 64 * 1024;
pub const DSI_BIOS9_SIZE: u64 = 64 * 1024;
pub const DSI_FIRMWARE_SIZE: u64 = 128 * 1024;
pub const DSI_MAX_NAND_SIZE: u64 = 320 * 1024 * 1024;
pub const GBA_BIOS_SIZE: u64 = 16 * 1024;
const MAX_DS_ARCHIVE_ENTRIES: usize = 16;
const MAX_DSI_ARCHIVE_ENTRIES: usize = 32;

#[derive(Clone)]
pub struct DsBiosSet {
    pub bios7: Vec<u8>,
    pub bios9: Vec<u8>,
    pub firmware: Vec<u8>,
}

#[derive(Clone)]
pub struct DsiBiosSet {
    pub bios7: Vec<u8>,
    pub bios9: Vec<u8>,
    pub firmware: Vec<u8>,
    pub nand_present: bool,
}

fn stream_zip_entry_to_file(
    entry: &mut zip::read::ZipFile<'_, File>,
    dst_path: &Path,
    expected_exact: Option<u64>,
    max_size: u64,
    label: &str,
) -> Result<u64, String> {
    let tmp_path = dst_path.with_extension("importing");
    let res = (|| -> Result<u64, String> {
        let mut out =
            File::create(&tmp_path).map_err(|e| format!("Cannot create {label}: {e}"))?;
        let mut buf = [0u8; 64 * 1024];
        let mut total = 0u64;
        loop {
            let n = entry
                .read(&mut buf)
                .map_err(|e| format!("Cannot read {label} from archive: {e}"))?;
            if n == 0 {
                break;
            }
            total += n as u64;
            if total > max_size {
                return Err(format!("{label} exceeds maximum allowed size ({max_size} bytes)."));
            }
            out.write_all(&buf[..n])
                .map_err(|e| format!("Cannot write {label}: {e}"))?;
        }
        if let Some(exact) = expected_exact {
            if total != exact {
                return Err(format!(
                    "{label} has an unexpected extracted size ({total} bytes, expected {exact})."
                ));
            }
        }
        out.flush().map_err(|e| format!("Cannot flush {label}: {e}"))?;
        drop(out);
        std::fs::rename(&tmp_path, dst_path)
            .map_err(|e| format!("Cannot finalize {label}: {e}"))?;
        Ok(total)
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp_path);
    }
    res
}

fn load_exact_file(path: &Path, expected_size: u64, label: &str) -> Result<Vec<u8>, String> {
    let data = std::fs::read(path).map_err(|e| format!("Cannot read {label}: {e}"))?;
    if data.len() as u64 != expected_size {
        return Err(format!(
            "{label} has an unexpected size ({} bytes, expected {expected_size}).",
            data.len()
        ));
    }
    Ok(data)
}

/// Loads extracted DS BIOS files (`bios7.bin`, `bios9.bin`, `firmware.bin`) from `dir`.
pub fn load_ds_dir(dir: &Path) -> Result<DsBiosSet, String> {
    let bios7 = load_exact_file(&dir.join("bios7.bin"), DS_BIOS7_SIZE, "bios7.bin")?;
    let bios9 = load_exact_file(&dir.join("bios9.bin"), DS_BIOS9_SIZE, "bios9.bin")?;
    let firmware = std::fs::read(dir.join("firmware.bin"))
        .map_err(|e| format!("Cannot read firmware.bin: {e}"))?;
    let fw_len = firmware.len() as u64;
    if fw_len != DS_FIRMWARE_SIZE_128K && fw_len != DS_FIRMWARE_SIZE_256K {
        return Err(format!("firmware.bin has an unexpected size ({fw_len} bytes)."));
    }
    Ok(DsBiosSet {
        bios7,
        bios9,
        firmware,
    })
}

/// Loads extracted DSi BIOS files from `dir` (`bios7.bin`, `bios9.bin`, `firmware.bin`, optional `nand.bin`).
pub fn load_dsi_dir(dir: &Path) -> Result<DsiBiosSet, String> {
    let bios7 = load_exact_file(&dir.join("bios7.bin"), DSI_BIOS7_SIZE, "DSi bios7.bin")?;
    let bios9 = load_exact_file(&dir.join("bios9.bin"), DSI_BIOS9_SIZE, "DSi bios9.bin")?;
    let firmware = load_exact_file(&dir.join("firmware.bin"), DSI_FIRMWARE_SIZE, "DSi firmware.bin")?;
    let nand_present = dir.join("nand.bin").is_file();
    Ok(DsiBiosSet {
        bios7,
        bios9,
        firmware,
        nand_present,
    })
}

/// Validates and extracts `DS.zip` directly into `out_dir` (e.g. `HybridEmu/DS/`).
pub fn extract_ds_archive(zip_path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    validate_ds_archive(zip_path)?;
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Cannot create DS BIOS directory: {e}"))?;
    let file = File::open(zip_path).map_err(|e| format!("Cannot open DS.zip: {e}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("DS.zip is not a valid ZIP archive: {e}"))?;
    let mut extracted = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("Cannot read DS.zip entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().trim_end_matches('/');
        let basename = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
        let (target_name, exact, max) = match basename.as_str() {
            "bios7.bin" => ("bios7.bin", Some(DS_BIOS7_SIZE), DS_BIOS7_SIZE),
            "bios9.bin" => ("bios9.bin", Some(DS_BIOS9_SIZE), DS_BIOS9_SIZE),
            "firmware.bin" => ("firmware.bin", None, DS_FIRMWARE_SIZE_256K),
            _ => continue,
        };
        let sz = stream_zip_entry_to_file(&mut entry, &out_dir.join(target_name), exact, max, target_name)?;
        if target_name == "firmware.bin" && sz != DS_FIRMWARE_SIZE_128K && sz != DS_FIRMWARE_SIZE_256K {
            let _ = std::fs::remove_file(out_dir.join(target_name));
            return Err(format!("firmware.bin has an unexpected extracted size ({sz} bytes)."));
        }
        extracted.push(target_name.to_owned());
    }
    extracted.sort();
    Ok(extracted)
}

fn map_dsi_entry_name(basename: &str) -> Option<&'static str> {
    match basename {
        "bios7.bin" | "biosdsi7.bin" | "dsi_bios7.bin" => Some("bios7.bin"),
        "bios9.bin" | "biosdsi9.bin" | "dsi_bios9.bin" => Some("bios9.bin"),
        "firmware.bin" | "dsi_firmware.bin" => Some("firmware.bin"),
        "nand.bin" | "dsi_nand.bin" => Some("nand.bin"),
        _ => None,
    }
}

pub fn validate_dsi_archive(path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|error| format!("Cannot open DSi.zip: {error}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|error| format!("DSi.zip is not a valid ZIP archive: {error}"))?;

    if archive.len() > MAX_DSI_ARCHIVE_ENTRIES {
        return Err("DSi.zip contains too many entries.".to_owned());
    }

    let mut seen = HashSet::new();
    let mut bios7 = false;
    let mut bios9 = false;
    let mut firmware = false;

    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| format!("Cannot read DSi.zip directory: {error}"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().trim_end_matches('/');
        let basename = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
        let Some(canonical) = map_dsi_entry_name(&basename) else {
            continue;
        };
        if !seen.insert(canonical) {
            return Err(format!("DSi.zip contains duplicate {canonical} files."));
        }
        match canonical {
            "bios7.bin" => {
                if entry.size() != DSI_BIOS7_SIZE {
                    return Err(format!(
                        "DSi bios7.bin has an unexpected size ({} bytes, expected {DSI_BIOS7_SIZE}).",
                        entry.size()
                    ));
                }
                bios7 = true;
            }
            "bios9.bin" => {
                if entry.size() != DSI_BIOS9_SIZE {
                    return Err(format!(
                        "DSi bios9.bin has an unexpected size ({} bytes, expected {DSI_BIOS9_SIZE}).",
                        entry.size()
                    ));
                }
                bios9 = true;
            }
            "firmware.bin" => {
                if entry.size() != DSI_FIRMWARE_SIZE && entry.size() != DS_FIRMWARE_SIZE_256K {
                    return Err(format!(
                        "DSi firmware.bin has an unexpected size ({} bytes).",
                        entry.size()
                    ));
                }
                firmware = true;
            }
            "nand.bin" => {
                if entry.size() == 0 || entry.size() > DSI_MAX_NAND_SIZE {
                    return Err(format!(
                        "DSi nand.bin has an unexpected size ({} bytes).",
                        entry.size()
                    ));
                }
            }
            _ => {}
        }
    }

    let missing: Vec<&str> = [
        (!bios7).then_some("bios7.bin"),
        (!bios9).then_some("bios9.bin"),
        (!firmware).then_some("firmware.bin"),
    ]
    .into_iter()
    .flatten()
    .collect();

    if !missing.is_empty() {
        return Err(format!(
            "DSi.zip must contain DSi bios7.bin (64 KiB), bios9.bin (64 KiB), and firmware.bin (128 KiB); missing: {}.",
            missing.join(", ")
        ));
    }

    Ok(())
}

/// Validates and extracts `DSi.zip` directly into `out_dir` (e.g. `HybridEmu/DSi/`).
pub fn extract_dsi_archive(zip_path: &Path, out_dir: &Path) -> Result<Vec<String>, String> {
    validate_dsi_archive(zip_path)?;
    std::fs::create_dir_all(out_dir)
        .map_err(|e| format!("Cannot create DSi BIOS directory: {e}"))?;
    let file = File::open(zip_path).map_err(|e| format!("Cannot open DSi.zip: {e}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|e| format!("DSi.zip is not a valid ZIP archive: {e}"))?;
    let mut extracted = Vec::new();
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|e| format!("Cannot read DSi.zip entry: {e}"))?;
        if entry.is_dir() {
            continue;
        }
        let name = entry.name().trim_end_matches('/');
        let basename = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();
        let Some(canonical) = map_dsi_entry_name(&basename) else {
            continue;
        };
        let (exact, max) = match canonical {
            "bios7.bin" => (Some(DSI_BIOS7_SIZE), DSI_BIOS7_SIZE),
            "bios9.bin" => (Some(DSI_BIOS9_SIZE), DSI_BIOS9_SIZE),
            "firmware.bin" => (None, DS_FIRMWARE_SIZE_256K),
            "nand.bin" => (None, DSI_MAX_NAND_SIZE),
            _ => continue,
        };
        stream_zip_entry_to_file(&mut entry, &out_dir.join(canonical), exact, max, canonical)?;
        extracted.push(canonical.to_owned());
    }
    extracted.sort();
    Ok(extracted)
}

fn read_exact_zip_entry(
    entry: &mut zip::read::ZipFile<'_, File>,
    expected_size: u64,
    label: &str,
) -> Result<Vec<u8>, String> {
    let mut buf = Vec::with_capacity(expected_size as usize);
    entry
        .take(expected_size + 1)
        .read_to_end(&mut buf)
        .map_err(|error| format!("Cannot read {label} from DS.zip: {error}"))?;
    if buf.len() as u64 != expected_size {
        return Err(format!(
            "{label} has an unexpected extracted size ({} bytes).",
            buf.len()
        ));
    }
    Ok(buf)
}

pub fn load_ds_archive(path: &Path) -> Result<DsBiosSet, String> {
    let file = File::open(path).map_err(|error| format!("Cannot open DS.zip: {error}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|error| format!("DS.zip is not a valid ZIP archive: {error}"))?;

    if archive.len() > MAX_DS_ARCHIVE_ENTRIES {
        return Err("DS.zip contains too many entries.".to_owned());
    }

    let mut seen = HashSet::new();
    let mut bios7: Option<Vec<u8>> = None;
    let mut bios9: Option<Vec<u8>> = None;
    let mut firmware: Option<Vec<u8>> = None;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("Cannot read DS.zip directory: {error}"))?;
        let name = entry.name().trim_end_matches('/');
        let basename = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();

        if basename == "bios7.bin" {
            if !seen.insert(basename.clone()) {
                return Err("DS.zip contains duplicate bios7.bin files.".to_owned());
            }
            if entry.size() != DS_BIOS7_SIZE {
                return Err(format!(
                    "bios7.bin has an unexpected size ({} bytes).",
                    entry.size()
                ));
            }
            bios7 = Some(read_exact_zip_entry(&mut entry, DS_BIOS7_SIZE, "bios7.bin")?);
        } else if basename == "bios9.bin" {
            if !seen.insert(basename.clone()) {
                return Err("DS.zip contains duplicate bios9.bin files.".to_owned());
            }
            if entry.size() != DS_BIOS9_SIZE {
                return Err(format!(
                    "bios9.bin has an unexpected size ({} bytes).",
                    entry.size()
                ));
            }
            bios9 = Some(read_exact_zip_entry(&mut entry, DS_BIOS9_SIZE, "bios9.bin")?);
        } else if basename == "firmware.bin" {
            if !seen.insert(basename.clone()) {
                return Err("DS.zip contains duplicate firmware.bin files.".to_owned());
            }
            let size = entry.size();
            if size != DS_FIRMWARE_SIZE_128K && size != DS_FIRMWARE_SIZE_256K {
                return Err(format!(
                    "firmware.bin has an unexpected size ({size} bytes)."
                ));
            }
            firmware = Some(read_exact_zip_entry(&mut entry, size, "firmware.bin")?);
        }
    }

    let missing: Vec<&str> = [
        bios7.is_none().then_some("bios7.bin"),
        bios9.is_none().then_some("bios9.bin"),
        firmware.is_none().then_some("firmware.bin"),
    ]
    .into_iter()
    .flatten()
    .collect();

    if !missing.is_empty() {
        return Err(format!(
            "DS.zip must contain bios7.bin, bios9.bin, and firmware.bin; missing: {}.",
            missing.join(", ")
        ));
    }

    Ok(DsBiosSet {
        bios7: bios7.unwrap(),
        bios9: bios9.unwrap(),
        firmware: firmware.unwrap(),
    })
}

pub fn validate_ds_archive(path: &Path) -> Result<(), String> {
    let file = File::open(path).map_err(|error| format!("Cannot open DS.zip: {error}"))?;
    let mut archive = ZipArchive::new(file)
        .map_err(|error| format!("DS.zip is not a valid ZIP archive: {error}"))?;

    if archive.len() > MAX_DS_ARCHIVE_ENTRIES {
        return Err("DS.zip contains too many entries.".to_owned());
    }

    let mut seen = HashSet::new();
    let mut bios7 = false;
    let mut bios9 = false;
    let mut firmware = false;

    for index in 0..archive.len() {
        let entry = archive
            .by_index(index)
            .map_err(|error| format!("Cannot read DS.zip directory: {error}"))?;
        let name = entry.name().trim_end_matches('/');
        let basename = name.rsplit('/').next().unwrap_or(name).to_ascii_lowercase();

        if basename == "bios7.bin" {
            if !seen.insert(basename.clone()) {
                return Err("DS.zip contains duplicate bios7.bin files.".to_owned());
            }
            if entry.size() != DS_BIOS7_SIZE {
                return Err(format!(
                    "bios7.bin has an unexpected size ({} bytes).",
                    entry.size()
                ));
            }
            bios7 = true;
        } else if basename == "bios9.bin" {
            if !seen.insert(basename.clone()) {
                return Err("DS.zip contains duplicate bios9.bin files.".to_owned());
            }
            if entry.size() != DS_BIOS9_SIZE {
                return Err(format!(
                    "bios9.bin has an unexpected size ({} bytes).",
                    entry.size()
                ));
            }
            bios9 = true;
        } else if basename == "firmware.bin" {
            if !seen.insert(basename.clone()) {
                return Err("DS.zip contains duplicate firmware.bin files.".to_owned());
            }
            if entry.size() != 128 * 1024 && entry.size() != 256 * 1024 {
                return Err(format!(
                    "firmware.bin has an unexpected size ({} bytes).",
                    entry.size()
                ));
            }
            firmware = true;
        }
    }

    let missing: Vec<&str> = [
        (!bios7).then_some("bios7.bin"),
        (!bios9).then_some("bios9.bin"),
        (!firmware).then_some("firmware.bin"),
    ]
    .into_iter()
    .flatten()
    .collect();

    if !missing.is_empty() {
        return Err(format!(
            "DS.zip must contain bios7.bin, bios9.bin, and firmware.bin; missing: {}.",
            missing.join(", ")
        ));
    }

    Ok(())
}

pub fn validate_gba_bios(path: &Path) -> Result<(), String> {
    let metadata =
        std::fs::metadata(path).map_err(|error| format!("Cannot open GBA BIOS file: {error}"))?;
    if !metadata.is_file() {
        return Err("GBA BIOS path is not a regular file.".to_owned());
    }
    if metadata.len() != GBA_BIOS_SIZE {
        return Err(format!(
            "GBA BIOS must be exactly {GBA_BIOS_SIZE} bytes (got {}).",
            metadata.len()
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::Write;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    use super::{
        extract_ds_archive, extract_dsi_archive, load_ds_dir, load_dsi_dir, validate_ds_archive,
        validate_gba_bios,
    };

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct TempFile(PathBuf);

    impl TempFile {
        fn new(extension: &str) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            Self(std::env::temp_dir().join(format!(
                "hybridemu-test-{}-{id}.{extension}",
                std::process::id()
            )))
        }

        fn path(&self) -> &std::path::Path {
            &self.0
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    fn write_ds_zip(path: &std::path::Path, include_firmware: bool) {
        let file = File::create(path).unwrap();
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default();

        zip.start_file("bios7.bin", options).unwrap();
        zip.write_all(&vec![0; 16 * 1024]).unwrap();
        zip.start_file("bios9.bin", options).unwrap();
        zip.write_all(&vec![0; 4 * 1024]).unwrap();
        if include_firmware {
            zip.start_file("firmware.bin", options).unwrap();
            zip.write_all(&vec![0; 256 * 1024]).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn accepts_complete_ds_bios_archive() {
        let path = TempFile::new("zip");
        write_ds_zip(path.path(), true);
        assert!(validate_ds_archive(path.path()).is_ok());
    }

    #[test]
    fn rejects_ds_archive_missing_firmware() {
        let path = TempFile::new("zip");
        write_ds_zip(path.path(), false);
        let error = validate_ds_archive(path.path()).unwrap_err();
        assert!(error.contains("firmware.bin"));
    }

    #[test]
    fn validates_optional_gba_bios_size() {
        let path = TempFile::new("bin");
        std::fs::write(path.path(), vec![0; 16 * 1024]).unwrap();
        assert!(validate_gba_bios(path.path()).is_ok());

        std::fs::write(path.path(), b"not a BIOS").unwrap();
        assert!(validate_gba_bios(path.path()).is_err());
    }

    #[test]
    fn extracts_and_loads_ds_dir() {
        let zip_path = TempFile::new("zip");
        write_ds_zip(zip_path.path(), true);
        let dir = std::env::temp_dir().join(format!("hybridemu-dsdir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = extract_ds_archive(zip_path.path(), &dir).unwrap();
        assert_eq!(files, vec!["bios7.bin", "bios9.bin", "firmware.bin"]);
        let set = load_ds_dir(&dir).unwrap();
        assert_eq!(set.bios7.len(), 16 * 1024);
        assert_eq!(set.bios9.len(), 4 * 1024);
        assert_eq!(set.firmware.len(), 256 * 1024);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn extracts_and_loads_dsi_dir_with_aliases() {
        let zip_path = TempFile::new("zip");
        let file = File::create(zip_path.path()).unwrap();
        let mut zip = ZipWriter::new(file);
        let options = SimpleFileOptions::default();
        zip.start_file("biosdsi7.bin", options).unwrap();
        zip.write_all(&vec![0x11; 64 * 1024]).unwrap();
        zip.start_file("biosdsi9.bin", options).unwrap();
        zip.write_all(&vec![0x22; 64 * 1024]).unwrap();
        zip.start_file("dsi_firmware.bin", options).unwrap();
        zip.write_all(&vec![0x33; 128 * 1024]).unwrap();
        zip.start_file("dsi_nand.bin", options).unwrap();
        zip.write_all(&vec![0x44; 4096]).unwrap();
        zip.finish().unwrap();

        let dir = std::env::temp_dir().join(format!("hybridemu-dsidir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let files = extract_dsi_archive(zip_path.path(), &dir).unwrap();
        assert_eq!(files, vec!["bios7.bin", "bios9.bin", "firmware.bin", "nand.bin"]);
        let set = load_dsi_dir(&dir).unwrap();
        assert_eq!(set.bios7.len(), 64 * 1024);
        assert_eq!(set.bios9.len(), 64 * 1024);
        assert_eq!(set.firmware.len(), 128 * 1024);
        assert!(set.nand_present);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
