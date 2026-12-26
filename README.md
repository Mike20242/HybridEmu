# HybridEmu

**Nintendo DS Emulator with GBA support** — an Android-oriented emulator written
in pure Rust.

## Current status

* **Startup & UI**: portrait-only Android app with adaptive launcher icon,
  Rust-rendered startup animation with synthesized stereo chime (tap to skip),
  immersive fullscreen UI, modern dark-slate main screen, dedicated **Library**
  screen (folder icon) and **Settings** screen, a charcoal Nintendo DS Lite
  clamshell layout for **DS Mode**, and a Cobalt Blue Game Boy Advance SP
  clamshell layout for **Game Boy Advance**, with multi-touch controls.
* **BIOS import & extraction (in Settings)**: validates and extracts
  user-provided `DS.zip` directly into `HybridEmu/` (no subfolder) in both app
  storage and your selected phone `/HybridEmu/` folder, plus optional
  `gba_bios.bin`.
* **DS Mode**: pure-Rust ARM946E-S, ARM7TDMI, CP15 TCM, memory
  and VRAM bank mapper, IPC, DMA, timers, hardware math, device-local-time RTC,
  SPI (PMIC / firmware flash with writes / touchscreen calibration), 16-channel
  SPU audio mixer with hardware sound capture (`AudioTrack` at 32,728 Hz stereo),
  and dual 2D graphics engines boot into the real DS firmware menu.
* **Game Boy Advance (GBA SP) & 64 MiB GBA Video**: boot straight into
  `gba_bios.bin` from the **Game Boy Advance** section on the main screen (with
  or without an inserted cartridge) inside a Cobalt Blue GBA SP shell, or launch
  inserted GBA ROMs up to 64 MiB (including Matrix-mapped GBA Video cartridges)
  through **Start GBA game.** inside DS Mode.
* **Main screen, Library & Settings**: main screen houses **DS Mode** (**Boot
  into BIOS**), **Game Boy Advance** (**Boot into BIOS**), and Slot-2
  cartridge status, with header icons for **Library** (folder icon: DS ROM
  import placeholder, Slot-2 GBA cartridge management, settings shortcut) and
  **Settings** (BIOS files, storage folder, button skin, display filter).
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
