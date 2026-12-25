//! C interface to the emulator core for the console frontends.
//! See `ports/include/fliwheel.h`.

use std::ffi::{c_char, c_int, CStr, CString};
use std::path::Path;

/// The desktop app's per-title database, so titles get the same options here.
#[allow(dead_code)]
#[path = "../../../runtime/src/db.rs"]
mod db;

use fliwheel_core::gui::{RenderCallback, TakeControls};
use fliwheel_core::sys::eapp::{
    self, Eapp, EappAudioEventQueue, EappBinds, EappKey, WheelTouch,
};

pub struct Fw {
    system: Eapp,
    binds: EappBinds,
    render: RenderCallback,
    audio: EappAudioEventQueue,
    touch: WheelTouch,
    frame: Vec<u32>,
    title: CString,
    error: CString,
}

#[repr(C)]
pub struct FwAudio {
    kind: u32,
    index: u32,
    rate: f32,
    volume: f32,
    /// Empty when the event names no file.
    path: [c_char; 512],
}

fn cstring(s: impl Into<Vec<u8>>) -> CString {
    let mut v = s.into();
    v.retain(|&b| b != 0);
    CString::new(v).unwrap_or_default()
}

fn put(out: &mut [c_char], s: &str) {
    let n = s.len().min(out.len().saturating_sub(1));
    for (d, b) in out.iter_mut().zip(s.as_bytes()[..n].iter()) {
        *d = *b as c_char;
    }
    if let Some(end) = out.get_mut(n) {
        *end = 0;
    }
}

/// Open a game bundle directory. On failure returns null and fills `err`.
#[no_mangle]
pub unsafe extern "C" fn fw_open(dir: *const c_char, err: *mut c_char, err_len: usize) -> *mut Fw {
    let err: &mut [c_char] = if err.is_null() {
        &mut []
    } else {
        std::slice::from_raw_parts_mut(err, err_len)
    };
    let dir = match CStr::from_ptr(dir).to_str() {
        Ok(d) => d,
        Err(_) => {
            put(err, "path is not UTF-8");
            return std::ptr::null_mut();
        }
    };
    apply_title_options(Path::new(dir));
    let mut system = match Eapp::from_bundle_dir(dir) {
        Ok(s) => s,
        Err(e) => {
            put(err, &e.to_string());
            return std::ptr::null_mut();
        }
    };
    let binds = match system.take_controls() {
        Some(b) => b,
        None => {
            put(err, "no controls");
            return std::ptr::null_mut();
        }
    };
    Box::into_raw(Box::new(Fw {
        render: system.render_callback(),
        audio: system.audio_event_queue(),
        touch: system.wheel_touch(),
        title: cstring(system.title()),
        binds,
        system,
        frame: Vec::new(),
        error: CString::default(),
    }))
}

fn title_id(dir: &Path) -> Option<String> {
    let id = eapp::bundle_platform_executable(dir, 1).map(|exe| eapp::canonical_title(dir, &exe));
    match id {
        Some(id) if db::get(&id).is_some() => Some(id),
        _ => db::id_for_title(dir.file_name()?.to_str()?),
    }
}

fn apply_title_options(dir: &Path) {
    for k in db::ALL_ENV {
        std::env::remove_var(k);
    }
    // A folder may ask for the live renderer itself (homebrew, unknown builds).
    let forced = dir.join("live-gl").exists().then(|| db::env_for("AAAAA"));
    for (k, v) in forced.into_iter().flatten() {
        std::env::set_var(k, v);
    }
    if dir.join("live-gl").exists() {
        std::env::set_var("FLIWHEEL_GL_PRESENT_VFLIP", "0");
    }
    if let Some(id) = title_id(dir) {
        for (k, v) in db::env_for(&id) {
            std::env::set_var(k, v);
        }
    }
    eapp::reset_env_cache();
}

/// Let the host show its own screens again, not the graphics chip's picture.
unsafe fn forget_picture() {
    #[cfg(feature = "gx")]
    {
        extern "C" {
            fn fw_gpu_reset();
        }
        fw_gpu_reset();
    }
}

#[no_mangle]
pub unsafe extern "C" fn fw_close(fw: *mut Fw) {
    forget_picture();
    if !fw.is_null() {
        drop(Box::from_raw(fw));
    }
}

#[no_mangle]
pub unsafe extern "C" fn fw_title(fw: *const Fw) -> *const c_char {
    (*fw).title.as_ptr()
}

/// Run up to `cycles` guest instructions. 0 = running, 1 = the game quit,
/// -1 = the emulator stopped (see `fw_error`).
#[no_mangle]
pub unsafe extern "C" fn fw_run(fw: *mut Fw, cycles: u32) -> c_int {
    let fw = &mut *fw;
    if let Err(e) = fw.system.run_cycles(cycles as usize) {
        forget_picture();
        fw.error = cstring(format!("{e:?}"));
        return -1;
    }
    if fw.system.guest_finished() {
        1
    } else if fw.system.is_halted() {
        fw.error = cstring("the game halted");
        -1
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn fw_error(fw: *const Fw) -> *const c_char {
    (*fw).error.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn fw_frame_count(fw: *const Fw) -> u32 {
    (*fw).system.frame_count() as u32
}

/// The screen as 0xAARRGGBB words, valid until the next call.
#[no_mangle]
pub unsafe extern "C" fn fw_frame(fw: *mut Fw, width: *mut u32, height: *mut u32) -> *const u32 {
    let fw = &mut *fw;
    let (w, h) = (fw.render)(&mut fw.frame);
    *width = w as u32;
    *height = h as u32;
    fw.frame.as_ptr()
}

#[no_mangle]
pub unsafe extern "C" fn fw_button(fw: *mut Fw, button: c_int, down: c_int) {
    let key = match button {
        0 => EappKey::Up,
        1 => EappKey::Down,
        2 => EappKey::Left,
        3 => EappKey::Right,
        4 => EappKey::Action,
        5 => EappKey::Menu,
        _ => return,
    };
    if let Some(cb) = (*fw).binds.keys.get_mut(&key) {
        cb(down != 0);
    }
}

/// Turn the click wheel; positive is clockwise.
#[no_mangle]
pub unsafe extern "C" fn fw_wheel(fw: *mut Fw, delta: f32) {
    if let Some(cb) = (*fw).binds.wheel.as_mut() {
        cb((0.0, delta));
    }
}

/// A finger resting on the wheel at `position` (0-255), or lifted when negative.
#[no_mangle]
pub unsafe extern "C" fn fw_touch(fw: *mut Fw, position: c_int) {
    if let Ok(mut t) = (*fw).touch.lock() {
        *t = (position >= 0).then(|| (position.min(255) as u8, std::time::Instant::now()));
    }
}

/// Pop the next sound event; returns 0 when there is none.
#[no_mangle]
pub unsafe extern "C" fn fw_next_audio(fw: *mut Fw, out: *mut FwAudio) -> c_int {
    let event = match (*fw).audio.lock() {
        Ok(mut q) => q.pop_front(),
        Err(_) => None,
    };
    let Some(e) = event else { return 0 };
    let out = &mut *out;
    out.kind = e.resource_type;
    out.index = e.resource_index;
    out.rate = e.rate;
    out.volume = e.volume;
    let path = e.host_path.as_ref().and_then(|p| p.to_str()).unwrap_or("");
    put(&mut out.path, path);
    1
}

/// Run `trials` random programs through the recompiler and the interpreter.
/// Returns 0 if they agree, else 1 with the first difference in `out`.
#[cfg(feature = "jit")]
#[no_mangle]
pub unsafe extern "C" fn fw_jit_selftest(seed: u32, trials: u32, out: *mut c_char, out_len: usize) -> c_int {
    match fliwheel_core::jit::selftest::run(seed, trials) {
        None => 0,
        Some(difference) => {
            put(std::slice::from_raw_parts_mut(out, out_len), &difference);
            1
        }
    }
}
