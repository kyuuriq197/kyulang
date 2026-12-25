//! Mobile host bridge (iOS): a "virtual window" driven through a small C ABI.
//!
//! The kyu script keeps calling `window`, `present`, `key_down`, ... as usual.
//! On mobile the host app owns the screen and input:
//!
//! * a background thread runs the VM, `present()` publishes an RGBA frame and
//!   throttles to `set_fps`; it returns `false` once `kyu_app_stop` was called
//!   (or the script ends),
//! * the UI thread polls frames with [`kyu_app_copy_frame`] from a display
//!   link and updates the layer contents,
//! * touches call [`kyu_app_key`] with 1-based key codes from
//!   [`crate::gfx::KEY_NAMES`] (`KEY_W` = 5, `KEY_SPACE` = 14, ...).
//!
//! The [`KyuApp`] handle is opaque to C/Swift; create it with [`kyu_app_new`]
//! and release it with [`kyu_app_free`]. All pointer arguments must be valid
//! for the duration of the call; `kyu_app_start` copies the source text.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::gfx::KEY_NAMES;
use crate::run_source;
use crate::vm::VM;

/// Number of key codes understood by [`kyu_app_key`] (codes are 1-based).
pub const KEY_COUNT: usize = KEY_NAMES.len();

pub const STATUS_IDLE: i32 = 0;
pub const STATUS_RUNNING: i32 = 1;
pub const STATUS_FINISHED: i32 = 2;
pub const STATUS_ERROR: i32 = 3;

const _: () = assert!(KEY_COUNT <= 32);

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct Surface {
    rgba: Vec<u8>,
    width: u32,
    height: u32,
    seq: u64,
    opened: bool,
}

struct Pace {
    fps: usize,
    next: Option<Instant>,
}

/// Keyboard state shared between the host UI thread and the VM thread.
///
/// `pressed` holds presses that have not been reported by `key_pressed()` yet,
/// `seen` holds presses already reported during the current frame (so several
/// `key_pressed()` calls in one frame agree), and `stale` is the set of
/// unreported presses that were already pending at the previous `present()`.
/// A press that arrives while the VM is busy with `update()`/`render()` (after
/// the frame already read its input) therefore survives the upcoming
/// `present()` and is seen by the next frame instead of being dropped.
#[derive(Default)]
struct InputState {
    down: u32,
    pressed: u32,
    seen: u32,
    stale: u32,
}

/// Shared state between the VM thread and the host UI thread.
pub struct MobileState {
    input: Mutex<InputState>,
    stop: AtomicBool,
    title: Mutex<String>,
    surface: Mutex<Surface>,
    pace: Mutex<Pace>,
    wake: Condvar,
}

impl MobileState {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            input: Mutex::new(InputState::default()),
            stop: AtomicBool::new(false),
            title: Mutex::new(String::new()),
            surface: Mutex::new(Surface {
                rgba: Vec::new(),
                width: 0,
                height: 0,
                seq: 0,
                opened: false,
            }),
            pace: Mutex::new(Pace {
                fps: 60,
                next: None,
            }),
            wake: Condvar::new(),
        })
    }

    /// Called by `Platform::open` for a windowed `window(...)` call.
    pub fn begin(&self, title: &str, _width: usize, _height: usize) {
        *lock(&self.title) = title.to_string();
        *lock(&self.input) = InputState::default();
    }

    pub fn set_title(&self, title: &str) {
        *lock(&self.title) = title.to_string();
    }

    pub fn key_down(&self, code: usize) -> bool {
        let Some(bit) = key_bit(code) else {
            return false;
        };
        lock(&self.input).down & bit != 0
    }

    pub fn key_pressed(&self, code: usize) -> bool {
        let Some(bit) = key_bit(code) else {
            return false;
        };
        let mut input = lock(&self.input);
        if input.pressed & bit != 0 {
            input.pressed &= !bit;
            input.seen |= bit;
            true
        } else {
            input.seen & bit != 0
        }
    }

    /// Host input: press (`down == true`) or release a key. A fresh press is
    /// reported by `key_pressed()` until the frame after it was read.
    pub fn press_key(&self, code: usize, down: bool) {
        let Some(bit) = key_bit(code) else {
            return;
        };
        let mut input = lock(&self.input);
        if down {
            if input.down & bit == 0 {
                input.pressed |= bit;
                input.seen &= !bit;
                input.stale &= !bit;
            }
            input.down |= bit;
        } else {
            input.down &= !bit;
        }
    }

    /// Frame boundary: forget the presses reported during this frame and
    /// expire unreported presses that were already pending before it.
    fn end_frame(&self) {
        let mut input = lock(&self.input);
        input.seen = 0;
        input.pressed &= !input.stale;
        input.stale = input.pressed;
    }

    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::Release);
        self.wake.notify_all();
    }

    pub fn stop_requested(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    /// Publish the framebuffer as RGBA, clear the `key_pressed` flags and
    /// sleep until the next frame deadline. Returns `false` if stopping.
    pub fn present(&self, buffer: &[u32], width: usize, height: usize, fps: usize) -> bool {
        if self.stop_requested() {
            return false;
        }

        {
            let mut surface = lock(&self.surface);
            surface.rgba.clear();
            surface.rgba.reserve(buffer.len() * 4);
            for &color in buffer {
                surface.rgba.push((color >> 16) as u8);
                surface.rgba.push((color >> 8) as u8);
                surface.rgba.push(color as u8);
                surface.rgba.push(0xFF);
            }
            surface.width = width as u32;
            surface.height = height as u32;
            surface.seq = surface.seq.wrapping_add(1);
            surface.opened = true;
        }

        // `key_pressed` reports keys pressed since the previous frame.
        self.end_frame();

        if fps > 0 {
            let interval = Duration::from_secs_f64(1.0 / fps as f64);
            let mut pace = lock(&self.pace);
            if pace.fps != fps {
                pace.fps = fps;
                pace.next = None;
            }
            let now = Instant::now();
            let deadline = match pace.next {
                Some(previous) if previous > now && previous <= now + interval * 2 => previous,
                _ => now + interval,
            };
            pace.next = Some(deadline + interval);
            loop {
                if self.stop_requested() {
                    return false;
                }
                let now = Instant::now();
                if now >= deadline {
                    break;
                }
                let wait = (deadline - now).min(Duration::from_millis(50));
                let (guard, _) = self
                    .wake
                    .wait_timeout(pace, wait)
                    .unwrap_or_else(|poisoned| poisoned.into_inner());
                pace = guard;
            }
        }

        !self.stop_requested()
    }
}

fn key_bit(code: usize) -> Option<u32> {
    if (1..=KEY_COUNT).contains(&code) {
        Some(1u32 << (code - 1))
    } else {
        None
    }
}

struct Inner {
    shared: Arc<MobileState>,
    status: AtomicI32,
    error: Mutex<Option<String>>,
    thread: Mutex<Option<JoinHandle<()>>>,
    started: AtomicBool,
}

/// Opaque handle passed to Swift/C.
pub struct KyuApp {
    inner: Arc<Inner>,
}

/// Create an app handle. Returns null only if allocation fails.
#[unsafe(no_mangle)]
pub extern "C" fn kyu_app_new() -> *mut KyuApp {
    let app = KyuApp {
        inner: Arc::new(Inner {
            shared: MobileState::new(),
            status: AtomicI32::new(STATUS_IDLE),
            error: Mutex::new(None),
            thread: Mutex::new(None),
            started: AtomicBool::new(false),
        }),
    };
    Box::into_raw(Box::new(app))
}

/// Stop the VM (if running), join its thread and free the handle.
///
/// # Safety
/// `app` must be a pointer returned by [`kyu_app_new`] and must not be used
/// afterwards.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kyu_app_free(app: *mut KyuApp) {
    if app.is_null() {
        return;
    }
    // SAFETY: the caller guarantees `app` came from `kyu_app_new` and is not
    // used after this call.
    unsafe {
        kyu_app_stop(app);
        drop(Box::from_raw(app));
    }
}

/// Start running kyu source on a background thread. The source bytes are
/// copied and must be valid UTF-8. An app handle runs at most one script.
///
/// Returns `0` on success, `-1` for null arguments, `-2` for invalid UTF-8,
/// `-3` if the script already started, `-4` if the VM thread failed to spawn.
///
/// # Safety
/// `app` must be valid; `source` must point to `len` readable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kyu_app_start(app: *mut KyuApp, source: *const u8, len: usize) -> i32 {
    if app.is_null() {
        return -1;
    }
    // SAFETY: `app` is valid per the caller's contract.
    let app = unsafe { &*app };
    if source.is_null() && len > 0 {
        return -1;
    }
    if app.inner.started.swap(true, Ordering::AcqRel) {
        return -3;
    }
    // SAFETY: `source` points to `len` bytes (or `len == 0`).
    let bytes = if len == 0 {
        &[][..]
    } else {
        unsafe { std::slice::from_raw_parts(source, len) }
    };
    let Ok(source) = std::str::from_utf8(bytes) else {
        app.inner.started.store(false, Ordering::Release);
        return -2;
    };
    let source = source.to_owned();

    *lock(&app.inner.error) = None;
    app.inner.status.store(STATUS_RUNNING, Ordering::Release);

    let inner = Arc::clone(&app.inner);
    let spawned = thread::Builder::new()
        .name("kyu-vm".to_string())
        .spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let mut vm = VM::new();
                vm.attach_mobile(Arc::clone(&inner.shared));
                run_source(&mut vm, &source)
            }));
            match result {
                Ok(Ok(())) => {
                    inner.status.store(STATUS_FINISHED, Ordering::Release);
                }
                Ok(Err(error)) => {
                    *lock(&inner.error) = Some(error.to_string());
                    inner.status.store(STATUS_ERROR, Ordering::Release);
                }
                Err(_) => {
                    *lock(&inner.error) = Some("internal error: the kyu VM panicked".to_string());
                    inner.status.store(STATUS_ERROR, Ordering::Release);
                }
            }
            inner.shared.request_stop();
        });

    match spawned {
        Ok(handle) => {
            *lock(&app.inner.thread) = Some(handle);
            0
        }
        Err(error) => {
            *lock(&app.inner.error) = Some(format!("cannot start kyu thread: {error}"));
            app.inner.status.store(STATUS_ERROR, Ordering::Release);
            app.inner.started.store(false, Ordering::Release);
            -4
        }
    }
}

/// Ask the script to finish and wait for the VM thread. `present()` returns
/// `false` while stopping, so a normal game loop exits cleanly. Safe to call
/// multiple times.
///
/// # Safety
/// `app` must be a valid handle from [`kyu_app_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kyu_app_stop(app: *mut KyuApp) {
    if app.is_null() {
        return;
    }
    // SAFETY: `app` is valid per the caller's contract.
    let app = unsafe { &*app };
    let handle = lock(&app.inner.thread).take();
    if let Some(handle) = handle {
        app.inner.shared.request_stop();
        let _ = handle.join();
        let _ = app.inner.status.compare_exchange(
            STATUS_RUNNING,
            STATUS_FINISHED,
            Ordering::AcqRel,
            Ordering::Acquire,
        );
    }
}

/// Current status: 0 idle, 1 running, 2 finished, 3 error, -1 bad handle.
///
/// # Safety
/// `app` must be null or a valid handle from [`kyu_app_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kyu_app_status(app: *const KyuApp) -> i32 {
    if app.is_null() {
        return -1;
    }
    // SAFETY: `app` is valid per the caller's contract.
    let app = unsafe { &*app };
    app.inner.status.load(Ordering::Acquire)
}

/// Copy the last error message (UTF-8, not NUL-terminated) into `buf`.
/// Returns the full message length; pass `buf = null, cap = 0` to query it.
///
/// # Safety
/// `app` must be valid; `buf` must be null or point to `cap` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kyu_app_last_error(app: *const KyuApp, buf: *mut u8, cap: usize) -> usize {
    if app.is_null() {
        return 0;
    }
    // SAFETY: `app` is valid per the caller's contract.
    let app = unsafe { &*app };
    let error = lock(&app.inner.error);
    match error.as_deref() {
        // SAFETY: `buf` is valid for `cap` bytes per the caller's contract.
        Some(text) => unsafe { copy_out(text, buf, cap) },
        None => 0,
    }
}

/// Copy the current window title (UTF-8) into `buf`; same conventions as
/// [`kyu_app_last_error`].
///
/// # Safety
/// `app` must be valid; `buf` must be null or point to `cap` writable bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kyu_app_title(app: *const KyuApp, buf: *mut u8, cap: usize) -> usize {
    if app.is_null() {
        return 0;
    }
    // SAFETY: `app` is valid per the caller's contract.
    let app = unsafe { &*app };
    let title = lock(&app.inner.shared.title);
    // SAFETY: `buf` is valid for `cap` bytes per the caller's contract.
    unsafe { copy_out(&title, buf, cap) }
}

/// Press (`down != 0`) or release (`down == 0`) a key. `code` is the 1-based
/// key code from [`KEY_NAMES`] (e.g. `5` = `KEY_W`, `14` = `KEY_SPACE`).
///
/// # Safety
/// `app` must be valid.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kyu_app_key(app: *mut KyuApp, code: i32, down: i32) {
    if app.is_null() || code < 1 {
        return;
    }
    // SAFETY: `app` is valid per the caller's contract.
    let app = unsafe { &*app };
    app.inner.shared.press_key(code as usize, down != 0);
}

/// Fetch a new RGBA frame (top-left origin, 4 bytes per pixel) if the surface
/// changed since `since_seq`.
///
/// Returns:
/// * `1` — a new frame was copied to `out`; `*out_seq` got its sequence number,
/// * `0` — no new frame yet (or no window was opened),
/// * `-1` — `out` is null or `cap < width * height * 4`; `*out_w`/`*out_h`
///   contain the required dimensions,
/// * `-2` — `app` is null.
///
/// # Safety
/// `app` must be valid; `out` must be null or point to `cap` writable bytes;
/// the out pointers must be null or valid for writes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kyu_app_copy_frame(
    app: *mut KyuApp,
    out: *mut u8,
    cap: usize,
    out_w: *mut u32,
    out_h: *mut u32,
    out_seq: *mut u64,
    since_seq: u64,
) -> i32 {
    if app.is_null() {
        return -2;
    }
    // SAFETY: `app` is valid per the caller's contract.
    let app = unsafe { &*app };
    let surface = lock(&app.inner.shared.surface);
    if !surface.opened {
        return 0;
    }
    let width = surface.width;
    let height = surface.height;
    if !out_w.is_null() {
        // SAFETY: non-null out pointer is valid for writes.
        unsafe {
            *out_w = width;
        }
    }
    if !out_h.is_null() {
        // SAFETY: non-null out pointer is valid for writes.
        unsafe {
            *out_h = height;
        }
    }
    let needed = width as usize * height as usize * 4;
    if out.is_null() || cap < needed {
        return -1;
    }
    if surface.seq <= since_seq {
        return 0;
    }
    // SAFETY: `out` has room for `needed` bytes and `surface.rgba` holds at
    // least `needed` bytes because it was filled by `present`.
    unsafe {
        std::ptr::copy_nonoverlapping(surface.rgba.as_ptr(), out, needed);
    }
    if !out_seq.is_null() {
        // SAFETY: non-null out pointer is valid for writes.
        unsafe {
            *out_seq = surface.seq;
        }
    }
    1
}

/// Number of valid key codes (`1..=kyu_app_key_count()`).
#[unsafe(no_mangle)]
pub extern "C" fn kyu_app_key_count() -> u32 {
    KEY_COUNT as u32
}

/// # Safety
/// `buf` must be null or point to `cap` writable bytes.
unsafe fn copy_out(text: &str, buf: *mut u8, cap: usize) -> usize {
    let bytes = text.as_bytes();
    if !buf.is_null() && cap > 0 {
        let count = bytes.len().min(cap);
        // SAFETY: `buf` is valid for `cap` bytes per the caller's contract.
        unsafe {
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buf, count);
        }
    }
    bytes.len()
}
