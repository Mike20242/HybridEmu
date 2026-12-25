# HybridEmu

**Nintendo DS Emulator with GBA support** — an Android-oriented emulator written
in pure Rust.

## Current status

* **Startup & UI**: adaptive Android launcher icon, Rust-rendered startup
  animation with synthesized stereo chime (tap to skip), immersive fullscreen UI
  (hidden status and navigation bars), modern dark-slate main screen and
  settings screen, and a responsive charcoal Nintendo DS Lite clamshell layout
  that adapts to full portrait phone resolution as well as classic landscape
  proportions, with multi-touch support (`D-Pad`, `X`/`Y`/`A`/`B`, `L`/`R`,
  `START`/`SELECT`, and bottom touch screen).
* **BIOS import & extraction (in Settings)**: validates and extracts
  user-provided `DS.zip` directly into `HybridEmu/` (no subfolder) in both app
  storage and your selected phone `/HybridEmu/` folder, plus optional
  `gba_bios.bin`.
* **Nintendo DS BIOS boot**: pure-Rust ARM946E-S, ARM7TDMI, CP15 TCM, memory
  and VRAM bank mapper, IPC, DMA, timers, hardware math, device-local-time RTC,
  SPI (PMIC / firmware flash with writes / touchscreen calibration), 16-channel
  SPU audio mixer with hardware sound capture (`AudioTrack` at 32,728 Hz stereo),
  and dual 2D graphics engines boot into the real DS BIOS/firmware menu.
* **GBA Mode & 64 MiB GBA Video**: insert GBA ROMs up to 64 MiB (including
  Matrix-mapped GBA Video cartridges) via **Insert GBA** and launch them through
  **Start GBA game.** inside the DS menu. Plays the optional GBA BIOS followed
  by the ROM, honors the DS firmware GBA screen setting (top or touch screen),
  and outputs stereo audio combining PSG Channels 1–4 and Direct Sound FIFO A/B
  (with DMA1/DMA2 refills driven by Timer 0/1 overflows).
* **Main screen & Settings**: main screen focuses on **Boot into BIOS**,
  Slot-2 GBA cartridge controls (**Insert GBA** / **Eject**), **Import DS ROM**
  (coming soon), and quick access to **Settings** (where BIOS files, phone
  storage folder selection, touch button skin, and display filter live).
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
