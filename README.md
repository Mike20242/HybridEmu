# HybridEmu

HybridEmu is an Android-oriented Rust emulator for Nintendo DS and Game Boy
Advance.

## Current status

* **BIOS import & validation**: validates user-provided `DS.zip` (supporting
  both stored and deflated entries) and optional `gba_bios.bin`.
* **Nintendo DS BIOS boot**: pure-Rust ARM946E-S, ARM7TDMI, CP15 TCM, DS
  memory/VRAM bank mapper, IPC, DMA, timers, hardware math, RTC, SPI
  (PMIC / Firmware Flash / Touchscreen Controller with firmware calibration),
  16-channel SPU audio mixer with hardware sound capture (`AudioTrack` output
  at 32,728 Hz stereo), and dual 2D graphics engines boot straight into the real
  DS BIOS/firmware menu with interactive touch and button controls.
* **Main screen**: immersive fullscreen UI (hidden system bars) with **Boot
  into BIOS** (enabled after importing `DS.zip`), **Import ROM** (disabled for
  now), BIOS import controls, touch button skin, and display filter settings.
* **Deferred**: ROM loading, GBA BIOS boot (requires cartridge header), 3D
  rasterization, local multiplayer, and DSi runtime.

The settings screen persists local multiplayer, DSi SD-card, boot system,
button skin, and display-filter selections. Their runtime behavior depends on
the future emulation and rendering backends.

## BIOS files

No BIOS, firmware, NAND, or game image is included or extracted by this
project. Import files you are authorized to use:

* Required: select `DS.zip`, containing `bios7.bin` (16 KiB), `bios9.bin`
  (4 KiB), and `firmware.bin` (128 or 256 KiB).
* Optional: select `gba_bios.bin` (16 KiB).

In Android, first select the `HybridEmu` folder in phone internal storage with
the system folder picker, then import `DS.zip`. The app writes the validated
archive there and keeps an app-private copy at `files/HybridEmu/DS.zip` for the
native core. The optional GBA BIOS is also copied to that folder when selected.
The app validates the ZIP directory and expected file sizes without extracting
or distributing BIOS contents. BIOS-example files, if present in the checkout,
are not used by the app.

## Build

Run the Rust validation tests:

```sh
cargo test --manifest-path core/Cargo.toml
```

For Android, install the Android SDK/NDK, Gradle, Rust Android targets, and
`cargo-ndk`, then build the native libraries and Android app:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
cargo install cargo-ndk
./scripts/build-android.sh
cd android
gradle assembleDebug
```

## Upstream inspiration

The long-term DS architecture is informed by the public project structure and
feature set of [WatermelonDS](https://github.com/SapphireRhodonite/WatermelonDS).
This scaffold contains no copied WatermelonDS source code; it is an original
Rust implementation foundation.
