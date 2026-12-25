/*
 * C ABI of the kyu mobile bridge (Rust: src/mobile.rs).
 * Link against libkyulang.a built with `--no-default-features --features mobile`.
 */
#ifndef KYU_MOBILE_H
#define KYU_MOBILE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct KyuApp KyuApp;

/* Status values returned by kyu_app_status(). */
#define KYU_STATUS_IDLE 0
#define KYU_STATUS_RUNNING 1
#define KYU_STATUS_FINISHED 2
#define KYU_STATUS_ERROR 3

/* Key codes: 1-based positions in kyu's KEY_NAMES table. */
#define KYU_KEY_UP 1
#define KYU_KEY_DOWN 2
#define KYU_KEY_LEFT 3
#define KYU_KEY_RIGHT 4
#define KYU_KEY_W 5
#define KYU_KEY_A 6
#define KYU_KEY_S 7
#define KYU_KEY_D 8
#define KYU_KEY_E 9
#define KYU_KEY_Q 10
#define KYU_KEY_R 11
#define KYU_KEY_F 12
#define KYU_KEY_M 13
#define KYU_KEY_SPACE 14
#define KYU_KEY_ENTER 15
#define KYU_KEY_ESC 16
#define KYU_KEY_TAB 17
#define KYU_KEY_SHIFT 18
#define KYU_KEY_CTRL 19
#define KYU_KEY_ALT 20
#define KYU_KEY_1 21
#define KYU_KEY_2 22
#define KYU_KEY_3 23
#define KYU_KEY_4 24
#define KYU_KEY_5 25
#define KYU_KEY_F1 26
#define KYU_KEY_F2 27

/* Create / destroy an app handle. kyu_app_free() stops a running script. */
KyuApp *kyu_app_new(void);
void kyu_app_free(KyuApp *app);

/*
 * Run kyu source on a background VM thread. The source is copied (UTF-8).
 * Returns 0 on success; an app handle can run only one script.
 */
int32_t kyu_app_start(KyuApp *app, const uint8_t *source, size_t len);

/* Ask the script to stop (present() returns false) and join the VM thread. */
void kyu_app_stop(KyuApp *app);

/* 0 idle, 1 running, 2 finished, 3 error, -1 bad handle. */
int32_t kyu_app_status(const KyuApp *app);

/*
 * Copy a UTF-8 error message / window title into buf (not NUL-terminated).
 * Returns the full byte length; call with buf = NULL, cap = 0 to measure.
 */
size_t kyu_app_last_error(const KyuApp *app, uint8_t *buf, size_t cap);
size_t kyu_app_title(const KyuApp *app, uint8_t *buf, size_t cap);

/* Press (down != 0) or release (down == 0) a key code (see KYU_KEY_*). */
void kyu_app_key(KyuApp *app, int32_t code, int32_t down);

/*
 * Fetch the newest RGBA frame (top-left origin, 4 bytes per pixel) if it is
 * newer than since_seq. Returns:
 *   1  frame copied (out_seq updated),
 *   0  no new frame yet / no window opened yet,
 *  -1  out is NULL or cap is too small; out_w/out_h hold the needed size,
 *  -2  app is NULL.
 */
int32_t kyu_app_copy_frame(KyuApp *app, uint8_t *out, size_t cap,
                           uint32_t *out_w, uint32_t *out_h, uint64_t *out_seq,
                           uint64_t since_seq);

uint32_t kyu_app_key_count(void);

#ifdef __cplusplus
}
#endif

#endif /* KYU_MOBILE_H */
