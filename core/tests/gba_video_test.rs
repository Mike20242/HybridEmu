use std::fs::File;
use std::io::Write;
use std::path::Path;

use hybridemu_core::bios::load_ds_archive;
use hybridemu_core::nds::gpu2d::{SCREEN_H, SCREEN_W};
use hybridemu_core::system::HybridSystem;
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

/// Official public 156-byte GBA boot logo bitmap checked by both DS & GBA BIOS.
const NINTENDO_LOGO: [u8; 156] = [
    0x24, 0xFF, 0xAE, 0x51, 0x69, 0x9A, 0xA2, 0x21, 0x3D, 0x84, 0x82, 0x0A, 0x84, 0xE4, 0x09, 0xAD,
    0x11, 0x24, 0x8B, 0x98, 0xC0, 0x81, 0x7F, 0x21, 0xA3, 0x52, 0xBE, 0x19, 0x93, 0x09, 0xCE, 0x20,
    0x10, 0x46, 0x4A, 0x4A, 0xF8, 0x27, 0x31, 0xEC, 0x58, 0xC7, 0xE8, 0x33, 0x82, 0xE3, 0xCE, 0xBF,
    0x85, 0xF4, 0xDF, 0x94, 0xCE, 0x4B, 0x09, 0xC1, 0x94, 0x56, 0x8A, 0xC0, 0x13, 0x72, 0xA7, 0xFC,
    0x9F, 0x84, 0x4D, 0x73, 0xA3, 0xCA, 0x9A, 0x61, 0x58, 0x97, 0xA3, 0x27, 0xFC, 0x03, 0x98, 0x76,
    0x23, 0x1D, 0xC7, 0x61, 0x03, 0x04, 0xAE, 0x56, 0xBF, 0x38, 0x84, 0x00, 0x40, 0xA7, 0x0E, 0xFD,
    0xFF, 0x52, 0xFE, 0x03, 0x6F, 0x95, 0x30, 0xF1, 0x97, 0xFB, 0xC0, 0x85, 0x60, 0xD6, 0x80, 0x25,
    0xA9, 0x63, 0xBE, 0x03, 0x01, 0x4E, 0x38, 0xE2, 0xF9, 0xA2, 0x34, 0xFF, 0xBB, 0x3E, 0x03, 0x44,
    0x78, 0x00, 0x90, 0xCB, 0x88, 0x11, 0x3A, 0x94, 0x65, 0xC0, 0x7C, 0x63, 0x87, 0xF0, 0x3C, 0xAF,
    0xD6, 0x25, 0xE4, 0x8B, 0x38, 0x0A, 0xAC, 0x72, 0x21, 0xD4, 0xF8, 0x07,
];

fn build_64mb_matrix_test_rom() -> Vec<u8> {
    let mut rom = vec![0u8; 64 * 1024 * 1024];

    // Entry branch: B 0x080000C0 (from 0x08000000 -> offset = (0xC0 - 8)/4 = 0x2E)
    rom[0..4].copy_from_slice(&0xEA00_002Eu32.to_le_bytes());
    // Nintendo Logo at 0x04..0xA0
    rom[0x04..0xA0].copy_from_slice(&NINTENDO_LOGO);
    // Title: "MATRIXTEST64"
    rom[0xA0..0xAC].copy_from_slice(b"MATRIXTEST64");
    // Game code: "MSTT"
    rom[0xAC..0xB0].copy_from_slice(b"MSTT");
    // Maker code: "01"
    rom[0xB0..0xB2].copy_from_slice(b"01");
    // Fixed value 0x96
    rom[0xB2] = 0x96;
    // Header complement check over 0xA0..0xBC
    let mut chk = 0u8;
    for &b in &rom[0xA0..0xBD] {
        chk = chk.wrapping_sub(b);
    }
    rom[0xBD] = chk.wrapping_sub(0x19);

    // Place a known RGB555 color sentinel at physical offset 0x0300_0000 (48 MiB)
    let color_green: u16 = 0x03E0; // bright green
    let sentinel: u32 = (color_green as u32) | ((color_green as u32) << 16);
    rom[0x0300_0000..0x0300_0004].copy_from_slice(&sentinel.to_le_bytes());

    // Small ARM program at 0x080000C0:
    //   1) Remap Matrix paddr=0x03000000 -> vaddr=0x1000, size=4 sectors (0x800)
    //   2) Read sentinel from 0x08001000
    //   3) Set DISPCNT = 0x0403 (Mode 3 + BG2)
    //   4) Fill VRAM (0x06000000..0x06012C00) with sentinel word
    //   5) Loop forever
    let code: [u32; 22] = [
        0xE59F_0040, // ldr r0, =0x08800100
        0xE59F_1040, // ldr r1, =0x03000000
        0xE580_1004, // str r1, [r0, #4] (paddr)
        0xE3A0_1A01, // mov r1, #0x1000
        0xE580_1008, // str r1, [r0, #8] (vaddr)
        0xE3A0_1004, // mov r1, #4
        0xE580_100C, // str r1, [r0, #12] (size = 4*512)
        0xE3A0_1001, // mov r1, #1
        0xE580_1000, // str r1, [r0, #0] (cmd = remap)
        0xE59F_2024, // ldr r2, =0x08001000
        0xE592_3000, // ldr r3, [r2] (read sentinel from 48 MiB!)
        0xE3A0_4301, // mov r4, #0x04000000
        0xE59F_501C, // ldr r5, =0x0403
        0xE1C4_50B0, // strh r5, [r4]
        0xE3A0_6406, // mov r6, #0x06000000
        0xE59F_7014, // ldr r7, =0x4B00 (240*160*2/4 words)
        // loop:
        0xE486_3004, // str r3, [r6], #4
        0xE257_7001, // subs r7, r7, #1
        0x1AFF_FFFC, // bne loop
        // spin:
        0xEAFF_FFFE, // b spin
        // literal pool:
        0x0880_0100, // [+0x40 from 0xC0 -> wait verify offsets below]
        0x0300_0000,
    ];
    let mut off = 0xC0usize;
    for &w in &code[..20] {
        rom[off..off + 4].copy_from_slice(&w.to_le_bytes());
        off += 4;
    }
    // Literal pool exact offsets relative to PC+8:
    // instr 0 (0xC0): PC+8=0xC8 -> want 0x110 => off=0x48
    // instr 1 (0xC4): PC+8=0xCC -> want 0x114 => off=0x48
    // instr 9 (0xE4): PC+8=0xEC -> want 0x118 => off=0x2C
    // instr 12 (0xF0): PC+8=0xF8 -> want 0x11C => off=0x24
    // instr 15 (0xFC): PC+8=0x104 -> want 0x120 => off=0x1C
    rom[0xC0..0xC4].copy_from_slice(&0xE59F_0048u32.to_le_bytes());
    rom[0xC4..0xC8].copy_from_slice(&0xE59F_1048u32.to_le_bytes());
    rom[0xE4..0xE8].copy_from_slice(&0xE59F_202Cu32.to_le_bytes());
    rom[0xF0..0xF4].copy_from_slice(&0xE59F_5024u32.to_le_bytes());
    rom[0xFC..0x100].copy_from_slice(&0xE59F_701Cu32.to_le_bytes());

    rom[0x110..0x114].copy_from_slice(&0x0880_0100u32.to_le_bytes());
    rom[0x114..0x118].copy_from_slice(&0x0300_0000u32.to_le_bytes());
    rom[0x118..0x11C].copy_from_slice(&0x0800_1000u32.to_le_bytes());
    rom[0x11C..0x120].copy_from_slice(&0x0000_0403u32.to_le_bytes());
    rom[0x120..0x124].copy_from_slice(&0x0000_4B00u32.to_le_bytes());

    rom
}

#[test]
#[ignore]
fn test_gba_direct_bios_and_matrix() {
    let out_dir = Path::new("/home/giabao/.gemini/antigravity/brain/a302f349-18fa-4ee8-b8e3-bfc0a6be4611/scratch");
    let gba_bios = std::fs::read("../BIOS-example/gba_bios.bin").unwrap();
    let rom = build_64mb_matrix_test_rom();
    let mut gba = hybridemu_core::gba::Gba::new(Some(gba_bios), rom, true);
    let mut combined = vec![0u32; SCREEN_W * SCREEN_H * 2];
    let mut audio = vec![0i16; 4096];
    let mut peak_amp = 0i32;
    let mut nonzero_audio_frames = 0usize;
    let mut total_samples = 0usize;
    for f in 1..=320 {
        gba.run_frame();
        let n = gba.drain_audio(&mut audio);
        total_samples += n;
        let f_peak = audio[..n].iter().map(|&s| (s as i32).abs()).max().unwrap_or(0);
        if f_peak > 0 {
            nonzero_audio_frames += 1;
        }
        if f_peak > peak_amp {
            peak_amp = f_peak;
        }
        if matches!(f, 1 | 30 | 60 | 90 | 120 | 150 | 180 | 210 | 240 | 280 | 320) {
            gba.copy_combined_frame(&mut combined);
            save_ppm(&out_dir.join(format!("gba_dir_{f:03}.ppm")), &combined, SCREEN_W, SCREEN_H * 2);
            let green = combined.iter().filter(|&&p| ((p >> 8) & 0xFF) > 200 && (p & 0xFF) < 30 && ((p >> 16) & 0xFF) < 30).count();
            let non_w = combined.iter().filter(|&&p| (p & 0x00FF_FFFF) != 0x00FF_FFFF && (p & 0x00FF_FFFF) != 0).count();
            println!(
                "f={f:3} pc={:#010x} disp={:#06x} non_wb={non_w} green={green} f_peak={f_peak:5} snd_l={:#06x} snd_h={:#06x} snd_x={:#06x}",
                gba.cpu.regs.r[15], gba.bus.ppu.dispcnt,
                gba.bus.apu.soundcnt_l, gba.bus.apu.soundcnt_h, gba.bus.apu.soundcnt_x
            );
        }
    }
    println!("AUDIO summary: total_samples={total_samples} nonzero_frames={nonzero_audio_frames} peak_amp={peak_amp}");
    assert!(peak_amp > 0, "Expected GBA BIOS PSG chime to produce non-zero audio!");
    println!("r3={:#010x} r6={:#010x} map8={:#010x} vram0={:02x?}", gba.cpu.regs.r[3], gba.cpu.regs.r[6], gba.bus.matrix.mappings[8], &gba.bus.vram[0..8]);
}

#[test]
fn test_gba_direct_sound_fifo_and_psg() {
    use hybridemu_core::nds::cpu::MemoryBus;
    let rom = vec![0u8; 4096];
    let mut gba = hybridemu_core::gba::Gba::new(None, rom, true);

    // Put a simple looping PCM square wave into EWRAM (0x02000000)
    for i in 0..256 {
        let s: i8 = if (i & 8) == 0 { 64 } else { -64 };
        gba.bus.ewram[i] = s as u8;
    }

    // Enable master sound + Direct Sound A on L+R at 100%, Timer 0, reset FIFO A
    gba.bus.write16(false, 0x0400_0084, 0x0080);
    gba.bus.write16(false, 0x0400_0082, 0x0B04);
    // Timer 0: ~32 kHz (reload = 65536 - 512), ENABLE=1, IRQ=0 (bit 6 clear!)
    gba.bus.write16(false, 0x0400_0100, 0u16.wrapping_sub(512));
    gba.bus.write16(false, 0x0400_0102, 0x0080);
    // DMA1: src=0x02000000, dst=0x040000A0 (FIFO_A), repeat=1, 32-bit, mode=3 (Sound FIFO)
    gba.bus.write32(false, 0x0400_00BC, 0x0200_0000);
    gba.bus.write32(false, 0x0400_00C0, 0x0400_00A0);
    gba.bus.write32(false, 0x0400_00C4, 0xB600_0000);

    // Tick enough cycles for multiple FIFO pops and DMA1 refills
    for _ in 0..4000 {
        gba.bus.tick_timers_and_audio(16);
    }

    let mut out = vec![0i16; 8192];
    let n = gba.drain_audio(&mut out);
    let peak = out[..n].iter().map(|&s| (s as i32).abs()).max().unwrap_or(0);
    let min_v = out[..n].iter().copied().min().unwrap_or(0);
    let max_v = out[..n].iter().copied().max().unwrap_or(0);
    assert!(n > 100, "Expected audio samples, got {n}");
    assert!(peak > 1000, "Expected loud Direct Sound FIFO output, got peak={peak}");
    assert!(min_v < 0 && max_v > 0, "Expected alternating PCM wave, got min={min_v} max={max_v}");
    assert!(gba.bus.dma.ch[1].cur_sad > 0x0200_0000, "Expected DMA1 to refill FIFO_A with timer IRQ disabled");

    // Verify 8-bit PSG writes preserve upper frequency bits and trigger properly
    gba.bus.write16(false, 0x0400_0080, 0xFF77); // enable all PSG L+R max vol
    gba.bus.write16(false, 0x0400_0082, 0x0002); // PSG 100% (FIFO muted)
    gba.bus.write8(false, 0x0400_0062, 0x80); // 50% duty
    gba.bus.write8(false, 0x0400_0063, 0xF0); // vol=15, no envelope
    gba.bus.write8(false, 0x0400_0065, 0x85); // trigger + high freq bits = 0x500
    gba.bus.write8(false, 0x0400_0064, 0xAB); // low freq bits = 0xAB (must preserve 0x500!)
    gba.bus.tick_timers_and_audio(20000);
    let n2 = gba.drain_audio(&mut out);
    let peak2 = out[..n2].iter().map(|&s| (s as i32).abs()).max().unwrap_or(0);
    assert!(peak2 > 1000, "Expected PSG Ch1 byte-written output, got peak={peak2}");
}

#[test]
#[ignore]
fn test_ds_to_gba_bios_and_64mb_matrix_cart() {
    let bios_dir = Path::new("../BIOS-example/DS");
    let gba_bios_path = Path::new("../BIOS-example/gba_bios.bin");
    let out_dir = Path::new("/home/giabao/.gemini/antigravity/brain/a302f349-18fa-4ee8-b8e3-bfc0a6be4611/scratch");
    std::fs::create_dir_all(out_dir).unwrap();

    let zip_path = out_dir.join("gba_test_DS.zip");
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
    let ds_bios = load_ds_archive(&zip_path).unwrap();
    let _ = std::fs::remove_file(&zip_path);
    let gba_bios = std::fs::read(gba_bios_path).ok();

    let mut sys = HybridSystem::new(ds_bios, gba_bios);
    sys.insert_gba_cart(Some(build_64mb_matrix_test_rom()));

    let mut combined = vec![0u32; SCREEN_W * SCREEN_H * 2];
    let mut switched_at = None;
    let mut gba_frame = 0usize;

    for frame in 1..=520 {
        if !sys.is_gba_mode() {
            // Tap "Start GBA Game" card (bottom screen around x=128, y=142) at frame 130
            if (130..=138).contains(&frame) {
                sys.set_touch(true, 128, 142);
            } else if frame == 139 {
                sys.set_touch(false, 0, 0);
            } else if (150..=158).contains(&frame) {
                sys.set_touch(true, 128, 142);
            } else if frame == 159 {
                sys.set_touch(false, 0, 0);
            }
        }

        sys.run_frame();

        if frame == 115 && !sys.is_gba_mode() {
            sys.copy_combined_frame(&mut combined);
            save_ppm(&out_dir.join("ds_with_gba_cart.ppm"), &combined, SCREEN_W, SCREEN_H * 2);
            println!("Saved DS menu with inserted 64MB GBA cart");
        }

        if sys.is_gba_mode() {
            if switched_at.is_none() {
                switched_at = Some(frame);
                println!("Switched from DS BIOS to GBA mode at frame {frame}!");
            }
            gba_frame += 1;
            if matches!(gba_frame, 60 | 120 | 200 | 280) {
                sys.copy_combined_frame(&mut combined);
                save_ppm(&out_dir.join(format!("gba_after_switch_{gba_frame:03}.ppm")), &combined, SCREEN_W, SCREEN_H * 2);
                let green_px = combined.iter().filter(|&&p| ((p >> 8) & 0xFF) > 200 && (p & 0xFF) < 30 && ((p >> 16) & 0xFF) < 30).count();
                let non_black = combined.iter().filter(|&&p| (p & 0x00FF_FFFF) != 0).count();
                println!("GBA frame={gba_frame:3} non_black={non_black} green_matrix_px={green_px}");
            }
        }
    }

    assert!(switched_at.is_some(), "DS firmware did not switch to GBA mode!");
    let green_px = combined.iter().filter(|&&p| ((p >> 8) & 0xFF) > 200 && (p & 0xFF) < 30 && ((p >> 16) & 0xFF) < 30).count();
    assert!(green_px > 30_000, "Expected 64MB Matrix mapper to paint green Mode 3 frame (got {green_px})!");
}
