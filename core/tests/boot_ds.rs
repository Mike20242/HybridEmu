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
fn boot_real_ds_bios_and_dump_frames() {
    let bios_dir = Path::new("../BIOS-example/DS");
    let out_dir = Path::new("/home/giabao/.gemini/antigravity/brain/a302f349-18fa-4ee8-b8e3-bfc0a6be4611/scratch");
    std::fs::create_dir_all(out_dir).unwrap();

    // Pack BIOS files into a compressed DS.zip to verify deflate extraction
    let zip_path = out_dir.join("test_DS.zip");
    {
        let file = File::create(&zip_path).unwrap();
        let mut zip = ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for name in ["bios7.bin", "bios9.bin", "firmware.bin"] {
            zip.start_file(name, opts).unwrap();
            let data = std::fs::read(bios_dir.join(name)).unwrap();
            zip.write_all(&data).unwrap();
        }
        zip.finish().unwrap();
    }

    let bios = load_ds_archive(&zip_path).expect("load_ds_archive failed");
    let _ = std::fs::remove_file(&zip_path);
    let mut nds = Nds::new(bios);
    let mut combined = vec![0u32; SCREEN_W * SCREEN_H * 2];

    let mut audio_buf = vec![0i16; 4096];
    let mut total_samples = 0usize;
    let mut peak_amp = 0i32;
    let mut nonzero_frames = 0usize;

    for frame in 1..=200 {
        // Test D-pad Right (bit 4) briefly at frame 130 to confirm key input works
        if frame == 130 {
            nds.set_keys(1 << 4);
        } else if frame == 136 {
            nds.set_keys(0);
        }
        // Test touchscreen tap on the Settings icon (bottom center) at frame 160
        if frame == 160 {
            nds.set_touch(true, 128, 178);
        } else if frame == 168 {
            nds.set_touch(false, 128, 178);
        }

        nds.run_frame();
        let n = nds.drain_audio(&mut audio_buf);
        total_samples += n;
        let frame_peak = audio_buf[..n]
            .iter()
            .map(|&s| (s as i32).abs())
            .max()
            .unwrap_or(0);
        if frame_peak > 0 {
            nonzero_frames += 1;
        }
        if frame_peak > peak_amp {
            peak_amp = frame_peak;
        }

        if matches!(frame, 120 | 145 | 195) {
            nds.copy_combined_frame(&mut combined);
            save_ppm(&out_dir.join(format!("ds_verify_f{frame:03}.ppm")), &combined, SCREEN_W, SCREEN_H * 2);
            let nw = combined.iter().filter(|&&p| (p & 0x00FF_FFFF) != 0x00FF_FFFF).count();
            println!(
                "frame={frame:3} dispA={:#010x} dispB={:#010x} pow={:#x} nonwhite={nw} soundcnt={:#x} started_ch={} peak={peak_amp} nz_frames={nonzero_frames} cap={:#x}/{:#x}",
                nds.bus.gpu_a.dispcnt,
                nds.bus.gpu_b.dispcnt,
                nds.bus.powcnt1,
                nds.bus.spu.soundcnt,
                nds.bus.spu.started_count,
                nds.bus.spu.cap_cnt(0),
                nds.bus.spu.cap_cnt(1)
            );
            for ch in 0..16 {
                let cnt = nds.bus.spu.read32((ch * 0x10) as u32);
                let sad = nds.bus.spu.read32((ch * 0x10 + 4) as u32);
                let tmr = nds.bus.spu.read32((ch * 0x10 + 8) as u32);
                let len = nds.bus.spu.read32((ch * 0x10 + 12) as u32);
                if cnt != 0 || sad != 0 {
                    println!("  ch{ch:2}: cnt={cnt:#010x} sad={sad:#010x} tmr={tmr:#010x} len={len:#010x}");
                }
            }
        }
    }
    println!("audio total_samples={total_samples} ({} per frame) peak_amp={peak_amp} nonzero_frames={nonzero_frames} started_ch={}",
        total_samples / 200, nds.bus.spu.started_count);
    assert!(peak_amp > 0, "expected real non-zero DS BIOS audio!");
}
