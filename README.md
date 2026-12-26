# HybridEmu

**Nintendo DS Emulator with GBA support** — an Android-oriented emulator written
in pure Rust.

## Current status

* **Startup & UI**: portrait-only Android app with adaptive launcher icon,
  Rust-rendered startup animation with synthesized stereo chime (tap to skip),
  immersive fullscreen UI, modern dark-slate main screen and **Settings**
  screen, a charcoal Nintendo DS Lite clamshell layout for **DS Mode**, and a
  Cobalt Blue Game Boy Advance SP clamshell layout for **Game Boy Advance**,
  with multi-touch controls.
* **BIOS setup (in Settings)**: select the `HybridEmu` folder containing
  `bios7.bin`, `bios9.bin`, `firmware.bin`, and `gba_bios.bin`. Valid files are
  detected and synced automatically — no zip importing required.
* **DS Mode & Slot-1 DS Cartridge**: pure-Rust ARM946E-S, ARM7TDMI, CP15 TCM,
  memory and VRAM bank mapper, IPC, DMA, timers, hardware math, RTC, SPI,
  16-channel SPU audio mixer, dual 2D graphics engines, and a Slot-1 cartridge
  controller with `EXMEMSTAT` mirroring and **KEY1 Blowfish** command
  decryption (using the user's loaded `bios7.bin`) so inserted `.nds` ROMs
  appear inside the real DS firmware menu, plus direct **Play** booting. SD
  Card support is currently a placeholder (`core/src/nds/sdcard.rs`).
* **Slot-2 Expansion Peripherals**: tap **Slot-2 Cartridge** on the main screen
  to choose **Empty**, **GBA Game** (manual ROM insert, up to 64 MiB + Flash
  1 Mbit / 64 KiB CRC32-keyed saves), **DS Memory Expansion Pak (8 MiB PSRAM)**,
  or **DS Rumble Pak** (triggers Android vibration).
* **Game Boy Advance (GBA SP)**: boot straight into `gba_bios.bin` from **Game
  Boy Advance** on the main screen (with or without an inserted cartridge)
  inside a Cobalt Blue GBA SP shell.
* **Debug telemetry**: smoothed rolling FPS & frame-time (`ms`) pill appears
  in debug builds only (`BuildConfig.DEBUG`) and is hidden in release builds.
* **Deferred**: DS ROM importing/loading, full PictoChat wireless peer room
  joining, 3D rasterization, and local multiplayer.

## BIOS files

No BIOS, firmware, or game image is included in this repository. Import files
you are authorized to use from **Settings**:

* **DS (required for DS boot)**: `DS.zip`, containing `bios7.bin` (16 KiB),
  `bios9.bin` (4 KiB), and `firmware.bin` (128 or 256 KiB). Extracted directly
  into `HybridEmu/`.
* **GBA (optional)**: `gba_bios.bin` (16 KiB) to play the GBA boot animation
  before launching an inserted cartridge.

In Android, open **Settings**, optionally select the `HybridEmu` folder in
phone internal storage with the system folder picker, and import `DS.zip`.
Contents are validated and extracted straight into `HybridEmu/` (both
app-private storage `files/HybridEmu/` and the selected phone `HybridEmu/`
folder), where the native Rust core loads them directly.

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
