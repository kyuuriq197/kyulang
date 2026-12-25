#![cfg(feature = "mobile")]
//! Tests for the mobile host bridge (the C ABI used by the iOS app).
//! Run with: `cargo test --features mobile` (or `--no-default-features --features mobile`).

use std::ptr;
use std::time::{Duration, Instant};

use kyulang::mobile::{
    KyuApp, STATUS_ERROR, STATUS_FINISHED, kyu_app_copy_frame, kyu_app_free, kyu_app_key,
    kyu_app_key_count, kyu_app_last_error, kyu_app_new, kyu_app_start, kyu_app_status,
    kyu_app_stop, kyu_app_title,
};

const KEY_W: i32 = 5;
const KEY_SPACE: i32 = 14;

fn error_of(app: *mut KyuApp) -> String {
    let len = unsafe { kyu_app_last_error(app, ptr::null_mut(), 0) };
    if len == 0 {
        return String::new();
    }
    let mut buf = vec![0u8; len];
    let copied = unsafe { kyu_app_last_error(app, buf.as_mut_ptr(), buf.len()) };
    assert_eq!(copied, len);
    String::from_utf8_lossy(&buf[..copied.min(len)]).into_owned()
}

fn title_of(app: *mut KyuApp) -> String {
    let len = unsafe { kyu_app_title(app, ptr::null_mut(), 0) };
    if len == 0 {
        return String::new();
    }
    let mut buf = vec![0u8; len];
    let copied = unsafe { kyu_app_title(app, buf.as_mut_ptr(), buf.len()) };
    assert_eq!(copied, len);
    String::from_utf8_lossy(&buf[..copied.min(len)]).into_owned()
}

fn start_script(app: *mut KyuApp, source: &str) {
    let rc = unsafe { kyu_app_start(app, source.as_ptr(), source.len()) };
    assert_eq!(rc, 0, "kyu_app_start failed");
}

/// Wait until the status is no longer running (or the timeout expires).
fn wait_until_stopped(app: *mut KyuApp, timeout: Duration) -> i32 {
    let deadline = Instant::now() + timeout;
    loop {
        let status = unsafe { kyu_app_status(app) };
        if status != 1 || Instant::now() >= deadline {
            return status;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// Wait for a frame newer than `since`; returns `(seq, width, height, rgba)`.
fn wait_for_frame(
    app: *mut KyuApp,
    since: u64,
    timeout: Duration,
) -> Option<(u64, u32, u32, Vec<u8>)> {
    let deadline = Instant::now() + timeout;
    loop {
        let mut w = 0u32;
        let mut h = 0u32;
        let mut seq = 0u64;
        let rc =
            unsafe { kyu_app_copy_frame(app, ptr::null_mut(), 0, &mut w, &mut h, &mut seq, since) };
        if rc == -1 {
            let mut buf = vec![0u8; w as usize * h as usize * 4];
            let rc = unsafe {
                kyu_app_copy_frame(
                    app,
                    buf.as_mut_ptr(),
                    buf.len(),
                    &mut w,
                    &mut h,
                    &mut seq,
                    since,
                )
            };
            if rc == 1 {
                return Some((seq, w, h, buf));
            }
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[test]
fn key_codes_are_exposed_for_the_host() {
    assert_eq!(kyu_app_key_count(), 27);
}

#[test]
fn mobile_bridge_renders_frames_and_reports_input_edges() {
    let app = kyu_app_new();
    assert!(!app.is_null());
    assert_eq!(unsafe { kyu_app_status(app) }, 0);

    let source = r#"
        window("mobile test", 4, 3, 2);
        set_fps(120);
        clear(0x102030);
        pixel(1, 1, 0xFF0000);
        present();
        while !key_down(KEY_SPACE) {
            present();
        }
        let seen = key_pressed(KEY_SPACE);
        present();
        let after = key_pressed(KEY_SPACE);
        let still_down = key_down(KEY_SPACE);
        clear(0x00FF00);
        pixel(0, 2, 0x0000FF);
        if seen && !after { pixel(2, 2, 0x0000FF); }
        if !still_down { pixel(3, 0, 0xFFFFFF); }
        present();
    "#;
    start_script(app, source);

    let (seq1, w, h, frame1) = wait_for_frame(app, 0, Duration::from_secs(5)).expect("first frame");
    assert_eq!((w, h), (4, 3));
    assert!(seq1 >= 1);
    assert_eq!(title_of(app), "mobile test");
    let pixel = |buf: &[u8], x: usize, y: usize| -> [u8; 4] {
        let i = (y * 4 + x) * 4;
        [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
    };
    assert_eq!(pixel(&frame1, 0, 0), [0x10, 0x20, 0x30, 0xFF]);
    assert_eq!(pixel(&frame1, 1, 1), [0xFF, 0x00, 0x00, 0xFF]);

    // No new frame when nothing changed.
    let mut w2 = 0u32;
    let mut h2 = 0u32;
    let mut seq2 = 0u64;
    let mut scratch = vec![0u8; 4 * 3 * 4];
    let rc = unsafe {
        kyu_app_copy_frame(
            app,
            scratch.as_mut_ptr(),
            scratch.len(),
            &mut w2,
            &mut h2,
            &mut seq2,
            seq1,
        )
    };
    assert_eq!(rc, 0);

    // Press SPACE (the script is polling `key_down` inside its loop).
    unsafe { kyu_app_key(app, KEY_SPACE, 1) };
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut last_seq = seq1;
    let final_frame = loop {
        let frame =
            wait_for_frame(app, last_seq, Duration::from_secs(5)).expect("frame after key press");
        last_seq = frame.0;
        // Marker pixel(0, 2) is only drawn after the input check.
        if pixel(&frame.3, 0, 2) == [0x00, 0x00, 0xFF, 0xFF] {
            break frame;
        }
        assert!(Instant::now() < deadline, "script did not react to SPACE");
    };
    assert_eq!(pixel(&final_frame.3, 0, 0), [0x00, 0xFF, 0x00, 0xFF]);
    assert_eq!(
        pixel(&final_frame.3, 2, 2),
        [0x00, 0x00, 0xFF, 0xFF],
        "key_pressed should be true once and cleared by present"
    );
    assert_ne!(
        pixel(&final_frame.3, 3, 0),
        [0xFF, 0xFF, 0xFF, 0xFF],
        "key_down should stay true while the host holds the key"
    );

    unsafe { kyu_app_key(app, KEY_SPACE, 0) };
    let status = wait_until_stopped(app, Duration::from_secs(5));
    assert_eq!(status, STATUS_FINISHED, "error: {}", error_of(app));
    assert_eq!(error_of(app), "");

    unsafe {
        kyu_app_stop(app);
        kyu_app_free(app);
    }
}

#[test]
fn mobile_press_during_a_busy_frame_is_not_lost() {
    let app = kyu_app_new();
    start_script(
        app,
        r#"
        window("edge", 2, 2, 1);
        set_fps(0);
        present();
        let t = clock();
        let spin = 0;
        while clock() - t < 0.2 { spin += 1; }
        present();
        if key_pressed(KEY_SPACE) { pixel(0, 0, 0xFFFFFF); } else { pixel(0, 0, 0xFF0000); }
        present();
        "#,
    );
    let (seq1, _, _, _) = wait_for_frame(app, 0, Duration::from_secs(5)).expect("first frame");
    // The VM is now busy in the 0.2s loop and will not read input until after
    // the next present(); the press must survive that frame boundary.
    unsafe { kyu_app_key(app, KEY_SPACE, 1) };
    let (_, w, h, frame) =
        wait_for_frame(app, seq1 + 1, Duration::from_secs(5)).expect("third frame");
    assert_eq!((w, h), (2, 2));
    assert_eq!(
        &frame[0..4],
        &[0xFF, 0xFF, 0xFF, 0xFF],
        "key_pressed should see a press that arrived while the VM was busy"
    );
    unsafe {
        kyu_app_key(app, KEY_SPACE, 0);
        kyu_app_stop(app);
        kyu_app_free(app);
    }
}

#[test]
fn mobile_stop_ends_an_infinite_loop_promptly() {
    let app = kyu_app_new();
    start_script(
        app,
        r#"
        window("loop", 8, 8, 1);
        set_fps(60);
        while true {
            clear(0x010203);
            if !present() { break; }
        }
        "#,
    );
    let (seq, w, h, _) = wait_for_frame(app, 0, Duration::from_secs(5)).expect("first frame");
    assert_eq!((w, h), (8, 8));

    let started = Instant::now();
    unsafe { kyu_app_stop(app) };
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "stop took too long"
    );
    assert_eq!(unsafe { kyu_app_status(app) }, STATUS_FINISHED);
    assert_eq!(error_of(app), "");

    // The script stopped presenting frames.
    let mut w2 = 0u32;
    let mut h2 = 0u32;
    let mut seq2 = 0u64;
    let mut buf = vec![0u8; 8 * 8 * 4];
    let rc = unsafe {
        kyu_app_copy_frame(
            app,
            buf.as_mut_ptr(),
            buf.len(),
            &mut w2,
            &mut h2,
            &mut seq2,
            seq + 1_000_000,
        )
    };
    assert_eq!(rc, 0);
    unsafe { kyu_app_free(app) };
}

#[test]
fn mobile_reports_compile_errors_and_rejects_double_start() {
    let app = kyu_app_new();
    let bad = "let x = ;";
    start_script(app, bad);
    let status = wait_until_stopped(app, Duration::from_secs(5));
    assert_eq!(status, STATUS_ERROR);
    let message = error_of(app);
    assert!(!message.is_empty(), "compile error message should be kept");
    // Second start on the same handle is rejected.
    let rc = unsafe { kyu_app_start(app, bad.as_ptr(), bad.len()) };
    assert_eq!(rc, -3);

    // Invalid UTF-8 is rejected before starting.
    let other = kyu_app_new();
    let invalid = [0xFFu8, 0xFE, 0xFD];
    let rc = unsafe { kyu_app_start(other, invalid.as_ptr(), invalid.len()) };
    assert_eq!(rc, -2);

    unsafe {
        kyu_app_free(app);
        kyu_app_free(other);
    }
}

#[test]
fn mobile_runs_the_real_doom_game_and_accepts_touch_input() {
    let app = kyu_app_new();
    let source = include_str!("../examples/doom.kyu");
    start_script(app, source);

    let (seq1, w, h, frame1) =
        wait_for_frame(app, 0, Duration::from_secs(20)).expect("doom first frame");
    assert_eq!((w, h), (320, 200));
    let (pixels, _) = frame1.as_chunks::<4>();
    assert!(pixels.iter().all(|px| px[3] == 0xFF));
    let distinct = {
        let mut colors: Vec<u32> = pixels.iter().map(|px| u32::from_be_bytes(*px)).collect();
        colors.sort_unstable();
        colors.dedup();
        colors.len()
    };
    assert!(distinct > 16, "suspiciously flat first frame: {distinct}");

    // Walk forward and fire a shot through the mobile input API.
    unsafe {
        kyu_app_key(app, KEY_W, 1);
        kyu_app_key(app, KEY_SPACE, 1);
        kyu_app_key(app, KEY_SPACE, 0);
    }
    let target_seq = seq1 + 12;
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut last_seq = seq1;
    let mut frame = Vec::new();
    while last_seq < target_seq {
        let (seq, w, h, buf) =
            wait_for_frame(app, last_seq, Duration::from_secs(10)).expect("doom keeps drawing");
        assert_eq!((w, h), (320, 200));
        last_seq = seq;
        frame = buf;
        assert!(Instant::now() < deadline, "doom stopped producing frames");
    }
    assert_ne!(frame, frame1, "the view should change while walking");
    unsafe { kyu_app_key(app, KEY_W, 0) };

    unsafe { kyu_app_stop(app) };
    assert_eq!(unsafe { kyu_app_status(app) }, STATUS_FINISHED);
    assert_eq!(error_of(app), "");
    unsafe { kyu_app_free(app) };
}
