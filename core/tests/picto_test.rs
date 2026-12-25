use std::fs::File;
use std::io::Write;
use std::path::Path;

use hybridemu_core::bios::load_ds_archive;
use hybridemu_core::nds::gpu2d::{SCREEN_H, SCREEN_W};
use hybridemu_core::nds::Nds;
use zip::write::SimpleFileOptions;
use zip::ZipWriter;

fn save_ppm(path: &Path, pixels: &[u32], w: usize, h: usize) {
    let mut out = Vec::with_capacity(32 + w * h * 3);
    out.extend_from_slice(format!("P6\n{w} {h}\n255\n").as_bytes());
    for &argb in pixels {
        out.push(((argb >> 16) & 0xFF) as u8);
        out.push(((argb >> 8) & 0xFF) as u8);
        out.push((argb & 0xFF) as u8);
    }
    std::fs::write(path, out).unwrap();
}

#[test]
#[ignore]
fn test_ds_boot_splash_and_pictochat() {
    let bios_dir = Path::new("../BIOS-example/DS");
    let out_dir = Path::new("/home/giabao/.gemini/antigravity/brain/a302f349-18fa-4ee8-b8e3-bfc0a6be4611/scratch");
    std::fs::create_dir_all(out_dir).unwrap();

    let zip_path = out_dir.join("picto_DS.zip");
    {
        let file = File::create(&zip_path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for name in ["bios7.bin", "bios9.bin", "firmware.bin"] {
            zip.start_file(name, opts).unwrap();
            zip.write_all(&std::fs::read(bios_dir.join(name)).unwrap()).unwrap();
        }
        zip.finish().unwrap();
    }
    let bios = load_ds_archive(&zip_path).unwrap();
    let _ = std::fs::remove_file(&zip_path);
    let mut nds = Nds::new(bios);
    let mut combined = vec![0u32; SCREEN_W * SCREEN_H * 2];

    for frame in 1..=700 {
        match frame {
            // Double-tap PictoChat center (79, 95)
            125..=132 => nds.set_touch(true, 79, 95),
            133..=145 => nds.set_touch(false, 0, 0),
            146..=153 => nds.set_touch(true, 79, 95),
            154 => nds.set_touch(false, 0, 0),
            // Hold A longer at frame 320..335, then test B at frame 500..515
            320..=335 => nds.set_keys(1 << 0),
            336 => nds.set_keys(0),
            500..=515 => nds.set_keys(1 << 1),
            516 => nds.set_keys(0),
            _ => {}
        }

        nds.run_frame();

        if matches!(frame, 350 | 420 | 490 | 570 | 690) {
            nds.copy_combined_frame(&mut combined);
            save_ppm(&out_dir.join(format!("picto_f{frame:03}.ppm")), &combined, SCREEN_W, SCREEN_H * 2);
            println!(
                "f={frame:3} pc9={:#010x} pc7={:#010x} dispA={:#010x} dispB={:#010x} wi_ie={:#x} wi_if={:#x} wi_pwr={:#x} nonwhite={}",
                nds.arm9.regs.r[15],
                nds.arm7.regs.r[15],
                nds.bus.gpu_a.dispcnt,
                nds.bus.gpu_b.dispcnt,
                nds.bus.wifi.ie,
                nds.bus.wifi.if_,
                nds.bus.wifi.regs[0x03C/2],
                combined.iter().filter(|&&p| (p & 0x00FF_FFFF) != 0x00FF_FFFF).count()
            );
        }
    }
}
