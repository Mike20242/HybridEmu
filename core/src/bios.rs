use std::collections::HashSet;
use std::fs::File;
use std::io::Read;
use std::path::Path;

use zip::ZipArchive;

pub const DS_BIOS7_SIZE: u64 = 16 * 1024;
pub const DS_BIOS9_SIZE: u64 = 4 * 1024;
pub const DS_FIRMWARE_SIZE_128K: u64 = 128 * 1024;
pub const DS_FIRMWARE_SIZE_256K: u64 = 256 * 1024;
pub const GBA_BIOS_SIZE: u64 = 16 * 1024;
const MAX_DS_ARCHIVE_ENTRIES: usize = 16;

#[derive(Clone)]
pub struct DsBiosSet {
    pub bios7: Vec<u8>,
    pub bios9: Vec<u8>,
    pub firmware: Vec<u8>,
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

    use super::{validate_ds_archive, validate_gba_bios};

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
}
