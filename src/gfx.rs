use font8x8::{BASIC_FONTS, UnicodeFonts};

#[cfg(feature = "mobile")]
use std::sync::Arc;

#[cfg(feature = "desktop")]
use minifb::{Key, KeyRepeat, Window, WindowOptions};

#[cfg(feature = "mobile")]
use crate::mobile::MobileState;
use crate::value::Value;

/// Names of the keys exposed to kyu as globals (`KEY_W`, `KEY_UP`, ...).
/// A key's kyu value is its 1-based position in this table.
pub const KEY_NAMES: &[&str] = &[
    "KEY_UP",
    "KEY_DOWN",
    "KEY_LEFT",
    "KEY_RIGHT",
    "KEY_W",
    "KEY_A",
    "KEY_S",
    "KEY_D",
    "KEY_E",
    "KEY_Q",
    "KEY_R",
    "KEY_F",
    "KEY_M",
    "KEY_SPACE",
    "KEY_ENTER",
    "KEY_ESC",
    "KEY_TAB",
    "KEY_SHIFT",
    "KEY_CTRL",
    "KEY_ALT",
    "KEY_1",
    "KEY_2",
    "KEY_3",
    "KEY_4",
    "KEY_5",
    "KEY_F1",
    "KEY_F2",
];

/// Number of named keys (valid key codes are `1..=KEY_COUNT`).
pub const KEY_COUNT: usize = KEY_NAMES.len();

/// True when `code` is a valid kyu key code (1-based index into [`KEY_NAMES`]).
pub fn key_code_valid(code: i64) -> bool {
    code >= 1 && (code as usize) <= KEY_COUNT
}

/// Resolve a kyu key code to its global name (`1 -> "KEY_UP"`, ...).
pub fn key_name(code: i64) -> Option<&'static str> {
    if key_code_valid(code) {
        KEY_NAMES.get(code as usize - 1).copied()
    } else {
        None
    }
}

/// Resolve a kyu key code to a `minifb` key (desktop window backend).
#[cfg(feature = "desktop")]
pub fn key_from_code(code: i64) -> Option<Key> {
    Some(match code {
        1 => Key::Up,
        2 => Key::Down,
        3 => Key::Left,
        4 => Key::Right,
        5 => Key::W,
        6 => Key::A,
        7 => Key::S,
        8 => Key::D,
        9 => Key::E,
        10 => Key::Q,
        11 => Key::R,
        12 => Key::F,
        13 => Key::M,
        14 => Key::Space,
        15 => Key::Enter,
        16 => Key::Escape,
        17 => Key::Tab,
        18 => Key::LeftShift,
        19 => Key::LeftCtrl,
        20 => Key::LeftAlt,
        21 => Key::Key1,
        22 => Key::Key2,
        23 => Key::Key3,
        24 => Key::Key4,
        25 => Key::Key5,
        26 => Key::F1,
        27 => Key::F2,
        _ => return None,
    })
}

pub const MAX_DIMENSION: usize = 4096;
pub const MAX_PIXELS: usize = 4 * 1024 * 1024;
pub const MAX_SCALE: usize = 16;

/// Headless mode (`scale == 0`) keeps the framebuffer in memory without
/// opening an OS window. Tests and tooling use it to render off-screen.
/// A windowed `window(...)` opens a `minifb` window on desktop or publishes
/// frames to an attached mobile surface (see [`crate::mobile`]).
///
/// Colors are `0xRRGGBB` values. Drawing functions silently ignore pixels
/// outside of the framebuffer, which makes clipping automatic.
pub struct Platform {
    #[cfg(feature = "desktop")]
    window: Option<Window>,
    #[cfg(feature = "mobile")]
    mobile: Option<Arc<MobileState>>,
    #[cfg(feature = "mobile")]
    mobile_window: bool,
    buffer: Vec<u32>,
    width: usize,
    height: usize,
    open: bool,
    headless: bool,
    frames: u64,
    fps: usize,
}

impl Default for Platform {
    fn default() -> Self {
        Self {
            #[cfg(feature = "desktop")]
            window: None,
            #[cfg(feature = "mobile")]
            mobile: None,
            #[cfg(feature = "mobile")]
            mobile_window: false,
            buffer: Vec::new(),
            width: 0,
            height: 0,
            open: false,
            headless: false,
            frames: 0,
            fps: 60,
        }
    }
}

impl Platform {
    /// Route windowed output and input to a mobile host surface. Headless
    /// mode (`scale == 0`) keeps rendering locally.
    #[cfg(feature = "mobile")]
    pub fn attach_mobile(&mut self, state: Arc<MobileState>) {
        self.mobile = Some(state);
    }

    #[cfg(feature = "mobile")]
    fn open_mobile(&mut self, title: &str, width: usize, height: usize) -> bool {
        let Some(mobile) = self.mobile.clone() else {
            return false;
        };
        mobile.begin(title, width, height);
        self.mobile_window = true;
        self.headless = false;
        #[cfg(feature = "desktop")]
        {
            self.window = None;
        }
        true
    }

    pub fn open(
        &mut self,
        title: &str,
        width: usize,
        height: usize,
        scale: usize,
    ) -> Result<(), String> {
        if width == 0 || height == 0 {
            return Err("window width and height must be at least 1".to_string());
        }
        if width > MAX_DIMENSION
            || height > MAX_DIMENSION
            || width.saturating_mul(height) > MAX_PIXELS
        {
            return Err(format!(
                "window {width}x{height} is too large (max {MAX_DIMENSION}x{MAX_DIMENSION}, {MAX_PIXELS} pixels)"
            ));
        }
        if scale > MAX_SCALE {
            return Err(format!(
                "scale must be between 0 and {MAX_SCALE} (0 = headless)"
            ));
        }

        if scale == 0 {
            #[cfg(feature = "desktop")]
            {
                self.window = None;
            }
            #[cfg(feature = "mobile")]
            {
                self.mobile_window = false;
            }
            self.headless = true;
        } else {
            #[cfg(feature = "mobile")]
            let opened_mobile = self.open_mobile(title, width, height);
            #[cfg(not(feature = "mobile"))]
            let opened_mobile = false;

            if !opened_mobile {
                #[cfg(feature = "desktop")]
                {
                    let options = WindowOptions {
                        resize: true,
                        ..WindowOptions::default()
                    };
                    let mut window = Window::new(title, width * scale, height * scale, options)
                        .map_err(|error| format!("cannot open window: {error}"))?;
                    window.set_target_fps(60);
                    self.window = Some(window);
                    self.headless = false;
                }
                #[cfg(not(feature = "desktop"))]
                {
                    return Err(
                        "cannot open window: this kyu build has no window backend (use scale 0 for headless mode)"
                            .to_string(),
                    );
                }
            }
        }

        self.width = width;
        self.height = height;
        self.buffer = vec![0; width * height];
        self.open = true;
        self.frames = 0;
        Ok(())
    }

    pub fn width(&self) -> usize {
        self.width
    }

    pub fn height(&self) -> usize {
        self.height
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// True when no OS window was opened (headless mode).
    pub fn is_headless(&self) -> bool {
        self.headless
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }

    fn ready(&self) -> Result<(), String> {
        if self.buffer.is_empty() {
            Err("no window is open: call window(title, width, height, scale) first".to_string())
        } else {
            Ok(())
        }
    }

    pub fn clear(&mut self, color: u32) -> Result<(), String> {
        self.ready()?;
        self.buffer.fill(color);
        Ok(())
    }

    pub fn pixel(&mut self, x: i64, y: i64, color: u32) -> Result<(), String> {
        self.ready()?;
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            let index = y as usize * self.width + x as usize;
            self.buffer[index] = color;
        }
        Ok(())
    }

    pub fn pixel_at(&self, x: i64, y: i64) -> Result<u32, String> {
        self.ready()?;
        if x >= 0 && y >= 0 && (x as usize) < self.width && (y as usize) < self.height {
            Ok(self.buffer[y as usize * self.width + x as usize])
        } else {
            Ok(0)
        }
    }

    pub fn rect(&mut self, x: i64, y: i64, w: i64, h: i64, color: u32) -> Result<(), String> {
        self.ready()?;
        self.fill_block(x, y, w, h, color);
        Ok(())
    }

    fn fill_block(&mut self, x: i64, y: i64, w: i64, h: i64, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let width = self.width as i64;
        let height = self.height as i64;
        let x0 = x.clamp(0, width);
        let y0 = y.clamp(0, height);
        let x1 = x.saturating_add(w).clamp(0, width);
        let y1 = y.saturating_add(h).clamp(0, height);
        for py in y0..y1 {
            let row = py as usize * self.width;
            self.buffer[row + x0 as usize..row + x1 as usize].fill(color);
        }
    }

    /// Draw text with the 8x8 bitmap font. Each font pixel becomes a
    /// `scale`×`scale` square (1..=8). `\n` starts a new line.
    pub fn text(
        &mut self,
        x: i64,
        y: i64,
        text: &str,
        color: u32,
        scale: usize,
    ) -> Result<(), String> {
        self.ready()?;
        if !(1..=8).contains(&scale) {
            return Err("text(): scale must be between 1 and 8".to_string());
        }
        let s = scale as i64;
        let advance = 8 * s;
        let line_height = 9 * s;
        let mut pen_x = x;
        let mut pen_y = y;

        for ch in text.chars() {
            if ch == '\n' {
                pen_x = x;
                pen_y = pen_y.saturating_add(line_height);
                continue;
            }
            if ch == '\r' {
                continue;
            }
            if let Some(glyph) = BASIC_FONTS.get(ch) {
                for (row, bits) in glyph.iter().enumerate() {
                    if *bits == 0 {
                        continue;
                    }
                    for col in 0..8usize {
                        if bits & (1 << col) != 0 {
                            let px = pen_x + col as i64 * s;
                            let py = pen_y + row as i64 * s;
                            self.fill_block(px, py, s, s, color);
                        }
                    }
                }
            }
            pen_x = pen_x.saturating_add(advance);
        }
        Ok(())
    }

    pub fn hline(&mut self, x0: i64, x1: i64, y: i64, color: u32) -> Result<(), String> {
        self.ready()?;
        if y < 0 || y as usize >= self.height {
            return Ok(());
        }
        let (x0, x1) = if x0 <= x1 { (x0, x1) } else { (x1, x0) };
        let x0 = x0.clamp(0, self.width as i64);
        let x1 = x1.clamp(-1, self.width as i64 - 1);
        if x0 <= x1 {
            let row = y as usize * self.width;
            self.buffer[row + x0 as usize..=row + x1 as usize].fill(color);
        }
        Ok(())
    }

    pub fn vline(&mut self, x: i64, y0: i64, y1: i64, color: u32) -> Result<(), String> {
        self.ready()?;
        if x < 0 || x as usize >= self.width {
            return Ok(());
        }
        let (y0, y1) = if y0 <= y1 { (y0, y1) } else { (y1, y0) };
        let y0 = y0.clamp(0, self.height as i64);
        let y1 = y1.clamp(-1, self.height as i64 - 1);
        if y0 <= y1 {
            let x = x as usize;
            for py in y0..=y1 {
                self.buffer[py as usize * self.width + x] = color;
            }
        }
        Ok(())
    }

    /// Bresenham line with Cohen-Sutherland clipping.
    pub fn line(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, color: u32) -> Result<(), String> {
        self.ready()?;

        // Keep the clipping arithmetic far away from i64 overflow. Anything
        // beyond a million pixels is far outside of any framebuffer anyway.
        const LIMIT: i64 = 1_000_000;
        let (mut x0, mut y0) = (x0.clamp(-LIMIT, LIMIT), y0.clamp(-LIMIT, LIMIT));
        let (mut x1, mut y1) = (x1.clamp(-LIMIT, LIMIT), y1.clamp(-LIMIT, LIMIT));
        let max_x = self.width as i64 - 1;
        let max_y = self.height as i64 - 1;

        const LEFT: u8 = 1;
        const RIGHT: u8 = 2;
        const TOP: u8 = 4;
        const BOTTOM: u8 = 8;

        let outcode = |x: i64, y: i64| -> u8 {
            let mut code = 0u8;
            if x < 0 {
                code |= LEFT;
            } else if x > max_x {
                code |= RIGHT;
            }
            if y < 0 {
                code |= TOP;
            } else if y > max_y {
                code |= BOTTOM;
            }
            code
        };

        loop {
            let code0 = outcode(x0, y0);
            let code1 = outcode(x1, y1);
            if code0 == 0 && code1 == 0 {
                break;
            }
            if code0 & code1 != 0 {
                return Ok(());
            }

            let out = if code0 != 0 { code0 } else { code1 };
            let (x, y);

            if out & BOTTOM != 0 {
                x = x0 + (x1 - x0) * (max_y - y0) / (y1 - y0);
                y = max_y;
            } else if out & TOP != 0 {
                x = x0 + (x1 - x0) * (0 - y0) / (y1 - y0);
                y = 0;
            } else if out & RIGHT != 0 {
                y = y0 + (y1 - y0) * (max_x - x0) / (x1 - x0);
                x = max_x;
            } else {
                y = y0 + (y1 - y0) * (0 - x0) / (x1 - x0);
                x = 0;
            }

            if code0 != 0 {
                x0 = x;
                y0 = y;
            } else {
                x1 = x;
                y1 = y;
            }
        }

        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;

        loop {
            self.buffer[y0 as usize * self.width + x0 as usize] = color;
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
        Ok(())
    }

    /// Draw one column of a texture, clipped to the framebuffer.
    ///
    /// `tex` is a flat array of colors (`0xRRGGBB`, negative values are
    /// transparent). A `size`×`size` texture starts at `base`; column `tx`
    /// is sampled from texture row `start` (measured in texels, fractional
    /// values allowed) and advances its row by `step` for every screen row.
    /// Screen rows are `y0` (inclusive) to `y1` (exclusive).
    #[allow(clippy::too_many_arguments)]
    pub fn vtex(
        &mut self,
        x: i64,
        y0: i64,
        y1: i64,
        tex: &[Value],
        base: i64,
        size: i64,
        tx: i64,
        start: f64,
        step: f64,
    ) -> Result<(), String> {
        self.ready()?;
        if !(1..=64).contains(&size) {
            return Err("vtex(): size must be between 1 and 64".to_string());
        }
        if tx < 0 || tx >= size {
            return Err(format!("vtex(): tx must be between 0 and {}", size - 1));
        }
        if base < 0 {
            return Err("vtex(): base must not be negative".to_string());
        }
        if !start.is_finite() || !step.is_finite() {
            return Err("vtex(): start and step must be finite numbers".to_string());
        }
        if x < 0 || x >= self.width as i64 || y0 >= y1 || y1 <= 0 || y0 >= self.height as i64 {
            return Ok(());
        }
        let first_y = y0.max(0);
        let last_y = y1.min(self.height as i64);
        let width = self.width;
        let mut pos = start + (first_y - y0) as f64 * step;
        let base_index = base + tx;
        let stride = size;

        for y in first_y..last_y {
            let row = (pos.floor() as i64).rem_euclid(size);
            let index = base_index + row * stride;
            if let Some(Value::Number(color)) = tex.get(index as usize)
                && *color >= 0.0
            {
                self.buffer[y as usize * width + x as usize] = (*color as i64 as u32) & 0xFF_FFFF;
            }
            pos += step;
        }
        Ok(())
    }

    /// Save the framebuffer as a binary PPM (P6) image. Works in headless
    /// mode too, which makes it handy for tests and screenshots.
    pub fn save_ppm(&self, path: &str) -> Result<(), String> {
        self.ready()?;
        use std::io::Write;

        let file = std::fs::File::create(path)
            .map_err(|error| format!("save_ppm(): cannot create '{path}': {error}"))?;
        let mut writer = std::io::BufWriter::new(file);
        let write_error =
            |error: std::io::Error| format!("save_ppm(): failed to write '{path}': {error}");
        writer
            .write_all(format!("P6\n{} {}\n255\n", self.width, self.height).as_bytes())
            .map_err(write_error)?;
        let mut row = Vec::with_capacity(self.width * 3);
        for y in 0..self.height {
            row.clear();
            for &color in &self.buffer[y * self.width..(y + 1) * self.width] {
                row.push((color >> 16) as u8);
                row.push((color >> 8) as u8);
                row.push(color as u8);
            }
            writer.write_all(&row).map_err(write_error)?;
        }
        writer.flush().map_err(write_error)?;
        Ok(())
    }

    /// Show the framebuffer. Returns `false` once the window has been closed
    /// (or `present` is called again after it was closed). On mobile this
    /// publishes the frame for the host and waits for the next frame deadline;
    /// it returns `false` after the host requested a stop.
    pub fn present(&mut self) -> Result<bool, String> {
        self.ready()?;
        if !self.open {
            return Ok(false);
        }

        if self.headless {
            self.frames += 1;
            return Ok(self.open);
        }

        #[cfg(feature = "mobile")]
        if self.mobile_window {
            let keep_running = match &self.mobile {
                Some(mobile) => mobile.present(&self.buffer, self.width, self.height, self.fps),
                None => false,
            };
            if !keep_running {
                self.open = false;
                return Ok(false);
            }
            self.frames += 1;
            return Ok(self.open);
        }

        #[cfg(feature = "desktop")]
        if let Some(window) = self.window.as_mut() {
            if !window.is_open() {
                self.open = false;
                return Ok(false);
            }
            if let Err(error) = window.update_with_buffer(&self.buffer, self.width, self.height) {
                if window.is_open() {
                    return Err(format!("present failed: {error}"));
                }
                self.open = false;
                return Ok(false);
            }
            if !window.is_open() {
                self.open = false;
            }
        }

        self.frames += 1;
        Ok(self.open)
    }

    /// True while a key with this kyu key code (see [`KEY_NAMES`]) is held.
    pub fn key_down(&self, code: i64) -> bool {
        if !key_code_valid(code) {
            return false;
        }
        #[cfg(feature = "mobile")]
        if let Some(mobile) = &self.mobile {
            return mobile.key_down(code as usize);
        }
        #[cfg(feature = "desktop")]
        if let Some(key) = key_from_code(code) {
            return self
                .window
                .as_ref()
                .is_some_and(|window| window.is_key_down(key));
        }
        false
    }

    /// True if the key was newly pressed since the previous `present()`.
    pub fn key_pressed(&self, code: i64) -> bool {
        if !key_code_valid(code) {
            return false;
        }
        #[cfg(feature = "mobile")]
        if let Some(mobile) = &self.mobile {
            return mobile.key_pressed(code as usize);
        }
        #[cfg(feature = "desktop")]
        if let Some(key) = key_from_code(code) {
            return self
                .window
                .as_ref()
                .is_some_and(|window| window.is_key_pressed(key, KeyRepeat::No));
        }
        false
    }

    pub fn set_fps(&mut self, fps: usize) {
        self.fps = fps;
        #[cfg(feature = "desktop")]
        if let Some(window) = self.window.as_mut() {
            window.set_target_fps(fps);
        }
    }

    pub fn set_title(&mut self, title: &str) {
        #[cfg(feature = "mobile")]
        if let Some(mobile) = &self.mobile {
            mobile.set_title(title);
        }
        #[cfg(feature = "desktop")]
        if let Some(window) = self.window.as_mut() {
            window.set_title(title);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headless(width: usize, height: usize) -> Platform {
        let mut platform = Platform::default();
        platform.open("test", width, height, 0).unwrap();
        platform
    }

    #[test]
    fn needs_a_window_before_drawing() {
        let mut platform = Platform::default();
        assert!(platform.clear(0xFF0000).unwrap_err().contains("no window"));
        assert!(platform.pixel(0, 0, 0).is_err());
        assert!(platform.present().is_err());
    }

    #[test]
    fn validates_window_parameters() {
        let mut platform = Platform::default();
        assert!(platform.open("t", 0, 10, 0).is_err());
        assert!(platform.open("t", 10, 0, 0).is_err());
        assert!(platform.open("t", MAX_DIMENSION + 1, 10, 0).is_err());
        assert!(platform.open("t", 10, 10, MAX_SCALE + 1).is_err());
        assert!(platform.open("t", 10, 10, 0).is_ok());
        assert!(platform.is_headless());
    }

    #[test]
    fn clear_pixel_and_bounds() {
        let mut platform = headless(4, 3);
        platform.clear(0x102030).unwrap();
        assert_eq!(platform.pixel_at(0, 0).unwrap(), 0x102030);
        assert_eq!(platform.pixel_at(3, 2).unwrap(), 0x102030);

        platform.pixel(2, 1, 0xFF0000).unwrap();
        assert_eq!(platform.pixel_at(2, 1).unwrap(), 0xFF0000);
        assert_eq!(platform.pixel_at(1, 1).unwrap(), 0x102030);

        // Out-of-bounds pixels are ignored, not errors.
        platform.pixel(-1, 0, 0xFFFFFF).unwrap();
        platform.pixel(0, -1, 0xFFFFFF).unwrap();
        platform.pixel(4, 0, 0xFFFFFF).unwrap();
        platform.pixel(0, 3, 0xFFFFFF).unwrap();
        platform.pixel(i64::MAX, i64::MAX, 0xFFFFFF).unwrap();
        assert_eq!(platform.pixel_at(-1, 0).unwrap(), 0);
        assert_eq!(platform.pixel_at(100, 100).unwrap(), 0);
        assert_eq!(platform.pixel_at(0, 0).unwrap(), 0x102030);
    }

    #[test]
    fn rect_and_span_functions_clip() {
        let mut platform = headless(6, 5);
        platform.rect(2, 1, 3, 2, 0x00FF00).unwrap();
        assert_eq!(platform.pixel_at(1, 1).unwrap(), 0);
        assert_eq!(platform.pixel_at(2, 1).unwrap(), 0x00FF00);
        assert_eq!(platform.pixel_at(4, 2).unwrap(), 0x00FF00);
        assert_eq!(platform.pixel_at(5, 2).unwrap(), 0);
        assert_eq!(platform.pixel_at(2, 3).unwrap(), 0);

        platform.rect(-2, -2, 4, 3, 0x0000FF).unwrap();
        assert_eq!(platform.pixel_at(0, 0).unwrap(), 0x0000FF);
        assert_eq!(platform.pixel_at(1, 0).unwrap(), 0x0000FF);
        assert_eq!(platform.pixel_at(2, 0).unwrap(), 0);
        assert_eq!(platform.pixel_at(0, 1).unwrap(), 0);

        // Degenerate rects do nothing.
        platform.clear(0).unwrap();
        platform.rect(0, 0, 0, 3, 0xFFFFFF).unwrap();
        platform.rect(0, 0, 3, -1, 0xFFFFFF).unwrap();
        assert_eq!(platform.pixel_at(0, 0).unwrap(), 0);

        platform.hline(5, 2, 4, 0xABCDEF).unwrap();
        assert_eq!(platform.pixel_at(1, 4).unwrap(), 0);
        assert_eq!(platform.pixel_at(2, 4).unwrap(), 0xABCDEF);
        assert_eq!(platform.pixel_at(5, 4).unwrap(), 0xABCDEF);

        platform.vline(1, 10, -3, 0x112233).unwrap();
        assert_eq!(platform.pixel_at(1, 0).unwrap(), 0x112233);
        assert_eq!(platform.pixel_at(1, 4).unwrap(), 0x112233);
        platform.hline(0, 100, 5, 0xFFFFFF).unwrap(); // outside: no panic
        platform.vline(6, 0, 4, 0xFFFFFF).unwrap(); // outside: no panic
    }

    #[test]
    fn lines_are_drawn_and_clipped() {
        let mut platform = headless(8, 8);
        platform.line(0, 0, 7, 7, 0xFF0000).unwrap();
        for i in 0..8 {
            assert_eq!(platform.pixel_at(i, i).unwrap(), 0xFF0000);
        }

        platform.clear(0).unwrap();
        platform.line(-100, 3, 100, 3, 0x00FF00).unwrap();
        for x in 0..8 {
            assert_eq!(platform.pixel_at(x, 3).unwrap(), 0x00FF00);
        }

        platform.clear(0).unwrap();
        platform.line(100, 100, 200, 200, 0xFFFFFF).unwrap();
        platform.line(-5, -5, -1, -1, 0xFFFFFF).unwrap();
        assert_eq!(platform.pixel_at(0, 0).unwrap(), 0);

        // Steep clipped line should enter the framebuffer at (0, 4)... at least
        // some pixels on the right column must be drawn and nothing may panic.
        platform.line(4, -10, 4, 20, 0x0000FF).unwrap();
        for y in 0..8 {
            assert_eq!(platform.pixel_at(4, y).unwrap(), 0x0000FF);
        }
        platform
            .line(i64::MIN, i64::MIN, i64::MAX, i64::MAX, 0x123456)
            .unwrap();
    }

    #[test]
    fn text_draws_glyphs_with_scale_and_newlines() {
        let mut platform = headless(24, 24);
        platform.text(0, 0, "A", 0xFFFFFF, 1).unwrap();
        assert_eq!(platform.pixel_at(2, 0).unwrap(), 0xFFFFFF);
        assert_eq!(platform.pixel_at(3, 0).unwrap(), 0xFFFFFF);
        assert_eq!(platform.pixel_at(0, 0).unwrap(), 0);
        assert_eq!(platform.pixel_at(0, 4).unwrap(), 0xFFFFFF);
        assert_eq!(platform.pixel_at(5, 4).unwrap(), 0xFFFFFF);
        assert_eq!(platform.pixel_at(6, 4).unwrap(), 0);
        assert_eq!(platform.pixel_at(0, 7).unwrap(), 0);

        platform.clear(0).unwrap();
        platform.text(0, 0, "A", 0x00FF00, 2).unwrap();
        assert_eq!(platform.pixel_at(4, 0).unwrap(), 0x00FF00);
        assert_eq!(platform.pixel_at(7, 0).unwrap(), 0x00FF00);
        assert_eq!(platform.pixel_at(2, 0).unwrap(), 0);
        assert_eq!(platform.pixel_at(10, 6).unwrap(), 0x00FF00);
        assert_eq!(platform.pixel_at(11, 6).unwrap(), 0x00FF00);
        assert_eq!(platform.pixel_at(4, 6).unwrap(), 0);

        platform.clear(0).unwrap();
        platform.text(0, 0, "A\nB", 0xABCDEF, 1).unwrap();
        assert_eq!(platform.pixel_at(2, 0).unwrap(), 0xABCDEF);
        assert_eq!(platform.pixel_at(0, 9).unwrap(), 0xABCDEF);
        assert_eq!(platform.pixel_at(1, 9).unwrap(), 0xABCDEF);

        assert!(platform.text(0, 0, "x", 0, 0).is_err());
        assert!(platform.text(0, 0, "x", 0, 9).is_err());
        // Clipping never panics.
        platform.text(-50, -50, "clipped", 0xFFFFFF, 3).unwrap();
        platform.text(1000, 1000, "far away", 0xFFFFFF, 1).unwrap();

        let mut empty = Platform::default();
        assert!(empty.text(0, 0, "x", 0, 1).is_err());
    }

    #[test]
    fn vtex_samples_texture_columns_and_clips() {
        let mut platform = headless(4, 8);
        let texture: Vec<Value> = (0..16).map(|i| Value::Number(100.0 + i as f64)).collect();
        // Full 4x4 column at x=1 from y=0..8: rows 0,0,1,1,2,2,3,3.
        platform.vtex(1, 0, 8, &texture, 0, 4, 2, 0.0, 0.5).unwrap();
        let colors: Vec<u32> = (0..8).map(|y| platform.pixel_at(1, y).unwrap()).collect();
        assert_eq!(colors, vec![102, 102, 106, 106, 110, 110, 114, 114]);
        assert_eq!(platform.pixel_at(0, 0).unwrap(), 0);

        // Base offset selects a different shade block; clipped rows still
        // advance the texture position correctly.
        platform.clear(0).unwrap();
        platform
            .vtex(2, -2, 4, &texture, 0, 4, 0, 0.0, 1.0)
            .unwrap();
        assert_eq!(platform.pixel_at(2, 0).unwrap(), 108);
        assert_eq!(platform.pixel_at(2, 1).unwrap(), 112);
        assert_eq!(platform.pixel_at(2, 2).unwrap(), 100);
        assert_eq!(platform.pixel_at(2, 3).unwrap(), 104);

        // Negative colors are transparent; outside columns do nothing.
        let holes = vec![
            Value::Number(-1.0),
            Value::Number(0.0),
            Value::Number(0xFFFFFF as f64),
            Value::Number(0.0),
        ];
        platform.clear(0).unwrap();
        platform.vtex(0, 0, 2, &holes, 0, 2, 0, 0.0, 1.0).unwrap();
        assert_eq!(platform.pixel_at(0, 0).unwrap(), 0);
        assert_eq!(platform.pixel_at(0, 1).unwrap(), 0xFFFFFF);
        platform.vtex(99, 0, 2, &holes, 0, 2, 0, 0.0, 1.0).unwrap();

        assert!(platform.vtex(0, 0, 1, &holes, 0, 0, 0, 0.0, 1.0).is_err());
        assert!(platform.vtex(0, 0, 1, &holes, 0, 2, 2, 0.0, 1.0).is_err());
        assert!(platform.vtex(0, 0, 1, &holes, -1, 2, 0, 0.0, 1.0).is_err());
        assert!(
            platform
                .vtex(0, 0, 1, &holes, 0, 2, 0, f64::NAN, 1.0)
                .is_err()
        );
        let mut empty = Platform::default();
        assert!(empty.vtex(0, 0, 1, &holes, 0, 2, 0, 0.0, 1.0).is_err());
    }

    #[test]
    fn save_ppm_writes_binary_pixels() {
        let mut platform = headless(2, 1);
        platform.pixel(0, 0, 0x112233).unwrap();
        platform.pixel(1, 0, 0xAABBCC).unwrap();
        let path = std::env::temp_dir().join(format!("kyu_save_ppm_{}.ppm", std::process::id()));
        let path_str = path.to_string_lossy().into_owned();
        platform.save_ppm(&path_str).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(&bytes[..11], b"P6\n2 1\n255\n");
        assert_eq!(&bytes[11..], &[0x11, 0x22, 0x33, 0xAA, 0xBB, 0xCC]);
        let empty = Platform::default();
        assert!(empty.save_ppm(&path_str).is_err());
    }

    #[test]
    fn present_increments_frames_and_closing_behaviour() {
        let mut platform = headless(2, 2);
        assert!(platform.present().unwrap());
        assert!(platform.present().unwrap());
        assert_eq!(platform.frames(), 2);
        assert!(platform.is_open());
        assert!(!platform.key_down(5));
        assert!(!platform.key_pressed(5));
        assert!(!platform.key_down(0));
        assert!(!platform.key_down(KEY_COUNT as i64 + 1));
    }

    #[test]
    fn key_codes_resolve_to_names() {
        assert_eq!(key_name(0), None);
        assert_eq!(key_name(-1), None);
        assert_eq!(key_name(1), Some("KEY_UP"));
        assert_eq!(key_name(KEY_COUNT as i64 + 1), None);
        assert_eq!(KEY_NAMES[4], "KEY_W");
        assert_eq!(KEY_NAMES[13], "KEY_SPACE");
        assert_eq!(key_name(5), Some("KEY_W"));

        for (index, name) in KEY_NAMES.iter().enumerate() {
            assert_eq!(key_name(index as i64 + 1), Some(*name));
        }
        let mut names: Vec<&str> = KEY_NAMES.to_vec();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), KEY_NAMES.len());
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn key_codes_map_to_minifb_keys() {
        assert_eq!(key_from_code(0), None);
        assert_eq!(key_from_code(-1), None);
        assert_eq!(key_from_code(1), Some(Key::Up));
        assert_eq!(key_from_code(KEY_COUNT as i64 + 1), None);

        for (index, name) in KEY_NAMES.iter().enumerate() {
            assert!(key_from_code(index as i64 + 1).is_some(), "{name}");
        }
        assert_eq!(key_from_code(14), Some(Key::Space));
        assert_eq!(key_from_code(27), Some(Key::F2));
    }
}
