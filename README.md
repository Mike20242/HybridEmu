# HybridEmu

**Nintendo DS Emulator with GBA support** — an Android-oriented emulator written
in pure Rust.

## Current status

* **Startup & UI**: adaptive Android launcher icon, Rust-rendered startup
  animation with synthesized stereo chime (tap to skip), immersive fullscreen UI
  (hidden status and navigation bars), and a responsive charcoal Nintendo DS
  Lite clamshell layout that adapts to full portrait phone resolution as well as
  classic landscape proportions, with multi-touch support (`D-Pad`, `X`/`Y`/`A`/`B`,
  `L`/`R`, `START`/`SELECT`, and bottom touch screen).
* **BIOS import & extraction**: validates and extracts user-provided `DS.zip`
  directly into `HybridEmu/DS/` and `DSi.zip` directly into `HybridEmu/DSi/`
  (mirrored to both app storage and your selected phone `/HybridEmu/` folder),
  plus optional `gba_bios.bin`.
* **Nintendo DS BIOS boot**: pure-Rust ARM946E-S, ARM7TDMI, CP15 TCM, memory
  and VRAM bank mapper, IPC, DMA, timers, hardware math, device-local-time RTC,
  SPI (PMIC / firmware flash with writes / touchscreen calibration), 16-channel
  SPU audio mixer with hardware sound capture (`AudioTrack` at 32,728 Hz stereo),
  and dual 2D graphics engines boot into the real DS BIOS/firmware menu.
* **GBA Mode & 64 MiB GBA Video**: insert GBA ROMs up to 64 MiB (including
  Matrix-mapped GBA Video cartridges) via **Insert Cartridge (GBA)** and launch
  them through **Start GBA game.** inside the DS menu. Plays the optional GBA
  BIOS followed by the ROM, honors the DS firmware GBA screen setting (top or
  touch screen), and outputs stereo audio combining PSG Channels 1–4 and Direct
  Sound FIFO A/B (with DMA1/DMA2 refills driven by Timer 0/1 overflows).
* **Experimental DSi BIOS support**: boots imported 64 KiB ARM9/ARM7 DSi BIOS
  images on an extended TWL memory map (16 MiB main RAM, `SCFG_*`, basic `BPTWL`
  I2C and `SDMMC` stubs) with live ARM9/ARM7 PC and register telemetry. Full
  AES-encrypted TWL NAND/launcher booting is still in progress.
* **Main screen**: includes **Boot into BIOS**, **Boot into DSi BIOS
  (Experimental)**, **Insert Cartridge (GBA)**, **Eject Cartridge**, **Import
  ROM** (disabled for now), BIOS import controls, touch button skin (`Classic`,
  `Neon`, `Minimal`), and display filter (`Nearest neighbor`, `Bilinear`,
  `Scanlines`, `LCD grid`).
* **Deferred**: DS ROM importing/loading, full PictoChat wireless peer room
  joining, 3D rasterization, full DSi NAND/launcher emulation, and local
  multiplayer.

## BIOS files

No BIOS, firmware, NAND, or game image is included in this repository. Import
files you are authorized to use:

* **DS (required for DS boot)**: `DS.zip`, containing `bios7.bin` (16 KiB),
  `bios9.bin` (4 KiB), and `firmware.bin` (128 or 256 KiB). Extracted into
  `HybridEmu/DS/`.
* **DSi (optional, experimental)**: `DSi.zip`, containing 64 KiB ARM7 BIOS
  (`bios7.bin` / `biosdsi7.bin` / `dsi_bios7.bin`), 64 KiB ARM9 BIOS
  (`bios9.bin` / `biosdsi9.bin` / `dsi_bios9.bin`), 128 KiB `firmware.bin` (or
  `dsi_firmware.bin`), and optional `nand.bin` (or `dsi_nand.bin`). Extracted
  into `HybridEmu/DSi/`.
* **GBA (optional)**: `gba_bios.bin` (16 KiB) to play the GBA boot animation
  before launching an inserted cartridge.

In Android, first select the `HybridEmu` folder in phone internal storage with
the system folder picker, then import `DS.zip` and/or `DSi.zip`. Contents are
validated and extracted into `HybridEmu/{system}/` in both the selected phone
folder and app-private storage (`files/HybridEmu/{system}/`), where the native
Rust core loads them directly.

## Build

Run the Rust tests:

```sh
cargo test --manifest-path core/Cargo.toml
```

For Android, install the Android SDK/NDK, Gradle, Rust Android targets, and
`cargo-ndk`, then build the native libraries and debug APK:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
./scripts/build-android.sh
gradle -p android assembleDebug
```
