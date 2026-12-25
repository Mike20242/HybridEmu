use std::path::{Path, PathBuf};
use std::sync::Mutex;

use jni::objects::{JIntArray, JObject, JShortArray, JString};
use jni::sys::{jboolean, jint, jlong, jstring, JNI_TRUE};
use jni::JNIEnv;

use crate::bios::{
    extract_ds_archive, extract_dsi_archive, load_ds_archive, load_ds_dir, load_dsi_dir,
    validate_ds_archive, validate_dsi_archive, validate_gba_bios, GBA_BIOS_SIZE,
};
use crate::splash::SplashAnim;
use crate::system::HybridSystem;

static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

fn set_last_error(msg: impl Into<String>) {
    if let Ok(mut guard) = LAST_ERROR.lock() {
        *guard = msg.into();
    }
}

fn validate_path(
    mut env: JNIEnv,
    path: JString,
    validator: fn(&Path) -> Result<(), String>,
) -> jstring {
    let result = env
        .get_string(&path)
        .map(|value| PathBuf::from(value.to_string_lossy().into_owned()))
        .map_err(|error| format!("Could not read file path: {error}"))
        .and_then(|path| validator(&path));
    let message = result.err().unwrap_or_default();

    env.new_string(message)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn extract_archive(
    mut env: JNIEnv,
    zip_path: JString,
    out_dir: JString,
    extractor: fn(&Path, &Path) -> Result<Vec<String>, String>,
) -> jstring {
    let res = (|| -> Result<(), String> {
        let zp = env
            .get_string(&zip_path)
            .map(|v| PathBuf::from(v.to_string_lossy().into_owned()))
            .map_err(|e| format!("Could not read zip path: {e}"))?;
        let od = env
            .get_string(&out_dir)
            .map(|v| PathBuf::from(v.to_string_lossy().into_owned()))
            .map_err(|e| format!("Could not read output dir: {e}"))?;
        extractor(&zp, &od).map(|_| ())
    })();
    let message = res.err().unwrap_or_default();
    env.new_string(message)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_MainActivity_validateDsZip(
    env: JNIEnv,
    _this: JObject,
    path: JString,
) -> jstring {
    validate_path(env, path, validate_ds_archive)
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_MainActivity_validateDsiZip(
    env: JNIEnv,
    _this: JObject,
    path: JString,
) -> jstring {
    validate_path(env, path, validate_dsi_archive)
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_MainActivity_extractDsZip(
    env: JNIEnv,
    _this: JObject,
    zip_path: JString,
    out_dir: JString,
) -> jstring {
    extract_archive(env, zip_path, out_dir, extract_ds_archive)
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_MainActivity_extractDsiZip(
    env: JNIEnv,
    _this: JObject,
    zip_path: JString,
    out_dir: JString,
) -> jstring {
    extract_archive(env, zip_path, out_dir, extract_dsi_archive)
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_MainActivity_validateGbaBios(
    env: JNIEnv,
    _this: JObject,
    path: JString,
) -> jstring {
    validate_path(env, path, validate_gba_bios)
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeCreate(
    mut env: JNIEnv,
    _this: JObject,
    ds_path_arg: JString,
    gba_bios_path: JString,
    utc_offset_secs: jint,
) -> jlong {
    let ds_path = match env.get_string(&ds_path_arg) {
        Ok(value) => value.to_string_lossy().into_owned(),
        Err(error) => {
            set_last_error(format!("Could not read DS BIOS path: {error}"));
            return 0;
        }
    };

    let gba_bios = env
        .get_string(&gba_bios_path)
        .ok()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .and_then(|p| std::fs::read(p).ok())
        .filter(|b| b.len() as u64 == GBA_BIOS_SIZE);

    let p = Path::new(&ds_path);
    let loaded = if p.is_dir() {
        load_ds_dir(p)
    } else {
        load_ds_archive(p)
    };
    match loaded {
        Ok(bios) => {
            set_last_error("");
            let mut sys = Box::new(HybridSystem::new(bios, gba_bios));
            sys.set_rtc_utc_offset_secs(utc_offset_secs as i64);
            Box::into_raw(sys) as jlong
        }
        Err(error) => {
            set_last_error(error);
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeCreateDsi(
    mut env: JNIEnv,
    _this: JObject,
    dsi_dir_arg: JString,
    utc_offset_secs: jint,
) -> jlong {
    let dir_str = match env.get_string(&dsi_dir_arg) {
        Ok(value) => value.to_string_lossy().into_owned(),
        Err(error) => {
            set_last_error(format!("Could not read DSi BIOS directory: {error}"));
            return 0;
        }
    };
    match load_dsi_dir(Path::new(&dir_str)) {
        Ok(bios) => {
            set_last_error("");
            let mut sys = Box::new(HybridSystem::new_dsi(bios));
            sys.set_rtc_utc_offset_secs(utc_offset_secs as i64);
            Box::into_raw(sys) as jlong
        }
        Err(error) => {
            set_last_error(error);
            0
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeInsertGbaCart(
    mut env: JNIEnv,
    _this: JObject,
    handle: jlong,
    rom_path: JString,
) -> jstring {
    if handle == 0 {
        return env
            .new_string("Emulator is not running.")
            .map(|v| v.into_raw())
            .unwrap_or(std::ptr::null_mut());
    }
    let path_str = match env.get_string(&rom_path) {
        Ok(v) => v.to_string_lossy().into_owned(),
        Err(e) => {
            return env
                .new_string(format!("Could not read ROM path: {e}"))
                .map(|v| v.into_raw())
                .unwrap_or(std::ptr::null_mut());
        }
    };
    let sys = unsafe { &mut *(handle as *mut HybridSystem) };
    let msg = sys
        .insert_gba_cart_from_path(Path::new(&path_str))
        .err()
        .unwrap_or_default();
    env.new_string(msg)
        .map(|v| v.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeIsGbaMode(
    _env: JNIEnv,
    _this: JObject,
    handle: jlong,
) -> jboolean {
    if handle == 0 {
        return 0;
    }
    let sys = unsafe { &*(handle as *const HybridSystem) };
    if sys.is_gba_mode() {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeIsDsiMode(
    _env: JNIEnv,
    _this: JObject,
    handle: jlong,
) -> jboolean {
    if handle == 0 {
        return 0;
    }
    let sys = unsafe { &*(handle as *const HybridSystem) };
    if sys.is_dsi_mode() {
        1
    } else {
        0
    }
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeLastError(
    env: JNIEnv,
    _this: JObject,
) -> jstring {
    let message = LAST_ERROR
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| "Unknown error.".to_owned());
    env.new_string(message)
        .map(|value| value.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeDestroy(
    _env: JNIEnv,
    _this: JObject,
    handle: jlong,
) {
    if handle != 0 {
        unsafe {
            let _ = Box::from_raw(handle as *mut HybridSystem);
        }
    }
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeStepFrame(
    env: JNIEnv,
    _this: JObject,
    handle: jlong,
    pixels: JIntArray,
) {
    if handle == 0 {
        return;
    }
    let sys = unsafe { &mut *(handle as *mut HybridSystem) };
    sys.run_frame();
    // Zero-alloc cached framebuffer write directly into the JVM IntArray.
    let buf = sys.render_combined_i32();
    let _ = env.set_int_array_region(&pixels, 0, buf);
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeSetTouch(
    _env: JNIEnv,
    _this: JObject,
    handle: jlong,
    down: jboolean,
    x: jint,
    y: jint,
) {
    if handle == 0 {
        return;
    }
    let sys = unsafe { &mut *(handle as *mut HybridSystem) };
    let cx = x.clamp(0, 255) as u8;
    let cy = y.clamp(0, 191) as u8;
    sys.set_touch(down == JNI_TRUE, cx, cy);
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeSetKeys(
    _env: JNIEnv,
    _this: JObject,
    handle: jlong,
    mask: jint,
) {
    if handle == 0 {
        return;
    }
    let sys = unsafe { &mut *(handle as *mut HybridSystem) };
    sys.set_keys((mask & 0x0FFF) as u16);
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_EmulatorActivity_nativeDrainAudio(
    env: JNIEnv,
    _this: JObject,
    handle: jlong,
    out: JShortArray,
) -> jint {
    if handle == 0 {
        return 0;
    }
    let sys = unsafe { &mut *(handle as *mut HybridSystem) };
    let cap = env.get_array_length(&out).unwrap_or(0).max(0) as usize;
    if cap == 0 {
        return 0;
    }
    // Stack buffer avoids per-frame heap allocation on the hot path.
    let mut stack_buf = [0i16; 4096];
    let limit = cap.min(stack_buf.len());
    let count = sys.drain_audio(&mut stack_buf[..limit]);
    if count > 0 {
        let _ = env.set_short_array_region(&out, 0, &stack_buf[..count]);
    }
    count as jint
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_SplashActivity_nativeSplashCreate(
    _env: JNIEnv,
    _this: JObject,
) -> jlong {
    Box::into_raw(Box::new(SplashAnim::new())) as jlong
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_SplashActivity_nativeSplashStep(
    env: JNIEnv,
    _this: JObject,
    handle: jlong,
    pixels: JIntArray,
    audio_out: JShortArray,
) -> jint {
    if handle == 0 {
        return -1;
    }
    let anim = unsafe { &mut *(handle as *mut SplashAnim) };
    let mut audio_buf = [0i16; 2048];
    let written = anim.step(&mut audio_buf);
    let _ = env.set_int_array_region(&pixels, 0, anim.frame_buffer());
    if written > 0 {
        let _ = env.set_short_array_region(&audio_out, 0, &audio_buf[..written]);
    }
    if anim.is_finished() {
        -(written as jint + 1) // negative signals finished
    } else {
        written as jint
    }
}

#[no_mangle]
pub extern "system" fn Java_com_hybridemu_SplashActivity_nativeSplashDestroy(
    _env: JNIEnv,
    _this: JObject,
    handle: jlong,
) {
    if handle != 0 {
        unsafe {
            let _ = Box::from_raw(handle as *mut SplashAnim);
        }
    }
}
