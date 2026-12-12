//! Minimal framebuffer terminal window mirroring ArceOS console output.
//!
//! Renders a bordered terminal window (title bar + scrollable monospace viewport)
//! into the active `ax_display` boot framebuffer (`Rgb565` or `Xrgb8888`/`Argb8888`).

use alloc::{string::String, vec, vec::Vec};
use core::sync::atomic::{AtomicBool, Ordering};

use ax_display::{DisplayInfo, PixelFormat};
use ax_task::sync::Mutex;

static FB_MIRROR_ENABLED: AtomicBool = AtomicBool::new(false);
static FB_MIRROR_PAUSED: AtomicBool = AtomicBool::new(false);
static FB_TERM: Mutex<Option<FbTerminal>> = Mutex::new(None);

const FONT_W: usize = 8;
const FONT_H: usize = 16; // 8x8 glyphs scaled 1x2 vertically
const LINE_PITCH: usize = 18;
const MARGIN: usize = 6;
const TITLE_BAR_H: usize = 32;
const BODY_PAD_X: usize = 10;
const BODY_PAD_Y: usize = 8;

// RGB888 palette (dark slate theme)
const COL_DESKTOP: u32 = 0x0B1120;
const COL_BORDER: u32 = 0x334155;
const COL_TITLE_BG: u32 = 0x1E293B;
const COL_TITLE_FG: u32 = 0xF8FAFC;
const COL_TERM_BG: u32 = 0x0F172A;
const COL_TERM_FG: u32 = 0xE2E8F0;
const COL_CURSOR: u32 = 0x4ADE80;
const COL_DOT_RED: u32 = 0xEF4444;
const COL_DOT_YELLOW: u32 = 0xF59E0B;
const COL_DOT_GREEN: u32 = 0x22C55E;

/// Enables framebuffer terminal mirroring if a boot display is available.
pub fn enable(title: &str) -> bool {
    let Ok(info) = ax_display::framebuffer_info() else {
        return false;
    };
    let mut guard = FB_TERM.lock();
    let term = FbTerminal::new(info, title);
    let ok = term.redraw_all();
    if ok {
        *guard = Some(term);
        FB_MIRROR_PAUSED.store(false, Ordering::Release);
        FB_MIRROR_ENABLED.store(true, Ordering::Release);
    }
    ok
}

/// Pauses or resumes framebuffer console redraws while preserving cell history.
///
/// Resuming (`paused == false`) repaints the terminal window and buffered contents.
pub fn set_paused(paused: bool) {
    if !is_enabled() {
        return;
    }
    let guard = FB_TERM.lock();
    FB_MIRROR_PAUSED.store(paused, Ordering::Release);
    if !paused && let Some(term) = guard.as_ref() {
        let _ = term.redraw_all();
    }
}

/// Returns `true` if framebuffer console mirroring is currently active.
pub fn is_enabled() -> bool {
    FB_MIRROR_ENABLED.load(Ordering::Acquire)
}

/// Mirrors raw console bytes to the framebuffer terminal window.
pub fn write_bytes(bytes: &[u8]) {
    if !is_enabled() || bytes.is_empty() {
        return;
    }
    let mut guard = FB_TERM.lock();
    let Some(term) = guard.as_mut() else {
        return;
    };
    term.push_bytes(bytes);
}

struct FbTerminal {
    info: DisplayInfo,
    title: String,
    body_x: usize,
    body_y: usize,
    body_w: usize,
    body_h: usize,
    cols: usize,
    rows: usize,
    cursor_col: usize,
    cursor_row: usize,
    cells: Vec<u8>,
}

impl FbTerminal {
    fn new(info: DisplayInfo, title: &str) -> Self {
        let w = info.width as usize;
        let h = info.height as usize;
        let win_x = MARGIN.min(w / 4);
        let win_y = MARGIN.min(h / 4);
        let win_w = w.saturating_sub(win_x * 2);
        let win_h = h.saturating_sub(win_y * 2);
        let body_x = win_x + 1 + BODY_PAD_X;
        let body_y = win_y + 1 + TITLE_BAR_H + BODY_PAD_Y;
        let body_w = win_w.saturating_sub(2 + BODY_PAD_X * 2);
        let body_h = win_h.saturating_sub(2 + TITLE_BAR_H + BODY_PAD_Y * 2);
        let cols = (body_w / FONT_W).max(1);
        let rows = (body_h / LINE_PITCH).max(1);
        Self {
            info,
            title: String::from(title),
            body_x,
            body_y,
            body_w,
            body_h,
            cols,
            rows,
            cursor_col: 0,
            cursor_row: 0,
            cells: vec![b' '; cols * rows],
        }
    }

    fn draw_chrome(&self, fb: &mut [u8], info: DisplayInfo) {
        let w = self.info.width as usize;
        let h = self.info.height as usize;
        let win_x = MARGIN.min(w / 4);
        let win_y = MARGIN.min(h / 4);
        let win_w = w.saturating_sub(win_x * 2);
        let win_h = h.saturating_sub(win_y * 2);

        // Desktop background
        fill_rect(fb, info, 0, 0, w, h, COL_DESKTOP);
        // Window outer border
        fill_rect(fb, info, win_x, win_y, win_w, win_h, COL_BORDER);
        // Title bar
        fill_rect(
            fb,
            info,
            win_x + 1,
            win_y + 1,
            win_w.saturating_sub(2),
            TITLE_BAR_H,
            COL_TITLE_BG,
        );
        // Traffic-light window dots
        let dot_y = win_y + 1 + (TITLE_BAR_H.saturating_sub(10)) / 2;
        fill_rect(fb, info, win_x + 14, dot_y, 10, 10, COL_DOT_RED);
        fill_rect(fb, info, win_x + 30, dot_y, 10, 10, COL_DOT_YELLOW);
        fill_rect(fb, info, win_x + 46, dot_y, 10, 10, COL_DOT_GREEN);
        // Title string
        let title_y = win_y + 1 + (TITLE_BAR_H.saturating_sub(FONT_H)) / 2;
        let mut tx = win_x + 70;
        for &b in self.title.as_bytes() {
            if tx + FONT_W > win_x + win_w.saturating_sub(8) {
                break;
            }
            draw_glyph(fb, info, tx, title_y, b, COL_TITLE_FG, COL_TITLE_BG);
            tx += FONT_W;
        }
        // Terminal body background
        fill_rect(
            fb,
            info,
            win_x + 1,
            win_y + 1 + TITLE_BAR_H,
            win_w.saturating_sub(2),
            win_h.saturating_sub(2 + TITLE_BAR_H),
            COL_TERM_BG,
        );
    }

    fn redraw_body_cells(&self, fb: &mut [u8], info: DisplayInfo) {
        for row in 0..self.rows {
            let y = self.body_y + row * LINE_PITCH;
            for col in 0..self.cols {
                let ch = self.cells[row * self.cols + col];
                if ch != b' ' {
                    let x = self.body_x + col * FONT_W;
                    draw_glyph(fb, info, x, y, ch, COL_TERM_FG, COL_TERM_BG);
                }
            }
        }
        self.draw_cursor(fb, info, true);
    }

    fn redraw_all(&self) -> bool {
        // SAFETY: `ax_display::with_framebuffer` serializes exclusive CPU access
        // under the GPU runtime lock and flushes cache lines before returning.
        let res = unsafe {
            ax_display::with_framebuffer(&mut |fb, info| {
                self.draw_chrome(fb, info);
                self.redraw_body_cells(fb, info);
            })
        };
        if res.is_err() {
            return false;
        }
        let _ = ax_display::framebuffer_flush();
        true
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        let mut full_redraw = false;
        let mut dirty_cells: Vec<(usize, usize)> = Vec::new();
        let prev_cursor = (self.cursor_col, self.cursor_row);

        for &b in bytes {
            match b {
                b'\r' => {
                    self.cursor_col = 0;
                }
                b'\n' => {
                    self.cursor_col = 0;
                    if self.advance_row() {
                        full_redraw = true;
                    }
                }
                0x08 | 0x7f => {
                    if self.cursor_col > 0 {
                        self.cursor_col -= 1;
                    }
                }
                b'\t' => {
                    let next = (self.cursor_col + 4) & !3;
                    let spaces = next.min(self.cols) - self.cursor_col;
                    for _ in 0..spaces {
                        self.put_cell(b' ', &mut dirty_cells, &mut full_redraw);
                    }
                }
                0x20..=0x7e => {
                    self.put_cell(b, &mut dirty_cells, &mut full_redraw);
                }
                _ => {}
            }
        }

        if FB_MIRROR_PAUSED.load(Ordering::Acquire) {
            return;
        }

        // SAFETY: Exclusive CPU framebuffer access serialized under the GPU lock.
        let res = unsafe {
            ax_display::with_framebuffer(&mut |fb, info| {
                if full_redraw {
                    fill_rect(
                        fb,
                        info,
                        self.body_x,
                        self.body_y,
                        self.body_w,
                        self.body_h,
                        COL_TERM_BG,
                    );
                    self.redraw_body_cells(fb, info);
                } else {
                    // Erase previous cursor cell with its underlying character.
                    let (pc, pr) = prev_cursor;
                    if pc < self.cols && pr < self.rows {
                        let ch = self.cells[pr * self.cols + pc];
                        draw_glyph(
                            fb,
                            info,
                            self.body_x + pc * FONT_W,
                            self.body_y + pr * LINE_PITCH,
                            ch,
                            COL_TERM_FG,
                            COL_TERM_BG,
                        );
                    }
                    for &(col, row) in &dirty_cells {
                        if col < self.cols && row < self.rows {
                            let ch = self.cells[row * self.cols + col];
                            draw_glyph(
                                fb,
                                info,
                                self.body_x + col * FONT_W,
                                self.body_y + row * LINE_PITCH,
                                ch,
                                COL_TERM_FG,
                                COL_TERM_BG,
                            );
                        }
                    }
                }
                self.draw_cursor(fb, info, true);
            })
        };
        if res.is_ok() {
            let _ = ax_display::framebuffer_flush();
        }
    }

    fn put_cell(&mut self, ch: u8, dirty: &mut Vec<(usize, usize)>, full_redraw: &mut bool) {
        if self.cursor_col >= self.cols {
            self.cursor_col = 0;
            if self.advance_row() {
                *full_redraw = true;
            }
        }
        let idx = self.cursor_row * self.cols + self.cursor_col;
        self.cells[idx] = ch;
        if !*full_redraw {
            dirty.push((self.cursor_col, self.cursor_row));
        }
        self.cursor_col += 1;
        if self.cursor_col >= self.cols {
            self.cursor_col = 0;
            if self.advance_row() {
                *full_redraw = true;
            }
        }
    }

    fn advance_row(&mut self) -> bool {
        if self.cursor_row + 1 < self.rows {
            self.cursor_row += 1;
            false
        } else {
            // Scroll viewport up by 1 line.
            let cols = self.cols;
            let keep = (self.rows - 1) * cols;
            self.cells.copy_within(cols.., 0);
            self.cells[keep..].fill(b' ');
            true
        }
    }

    fn draw_cursor(&self, fb: &mut [u8], info: DisplayInfo, visible: bool) {
        if self.cursor_col >= self.cols || self.cursor_row >= self.rows {
            return;
        }
        let x = self.body_x + self.cursor_col * FONT_W;
        let y = self.body_y + self.cursor_row * LINE_PITCH;
        if visible {
            fill_rect(fb, info, x, y + FONT_H - 3, FONT_W, 3, COL_CURSOR);
        }
    }
}

#[inline]
const fn rgb888_to_rgb565(rgb: u32) -> u16 {
    let r = ((rgb >> 16) & 0xff) as u16;
    let g = ((rgb >> 8) & 0xff) as u16;
    let b = (rgb & 0xff) as u16;
    ((r & 0xf8) << 8) | ((g & 0xfc) << 3) | (b >> 3)
}

#[inline]
fn write_pixel(fb: &mut [u8], info: DisplayInfo, x: usize, y: usize, rgb: u32) {
    let width = info.width as usize;
    let height = info.height as usize;
    if x >= width || y >= height {
        return;
    }
    // 180-degree display rotation: (x, y) -> (width - 1 - x, height - 1 - y).
    let px = width - 1 - x;
    let py = height - 1 - y;
    let bpp = info.format.bytes_per_pixel();
    let off = py * info.stride + px * bpp;
    if off + bpp > fb.len() {
        return;
    }
    match info.format {
        PixelFormat::Rgb565 => {
            let p = rgb888_to_rgb565(rgb).to_le_bytes();
            fb[off] = p[0];
            fb[off + 1] = p[1];
        }
        PixelFormat::Xrgb8888 | PixelFormat::Argb8888 => {
            let p = (0xff00_0000 | rgb).to_le_bytes();
            fb[off..off + 4].copy_from_slice(&p);
        }
        PixelFormat::Xbgr8888 => {
            let r = (rgb >> 16) & 0xff;
            let g = (rgb >> 8) & 0xff;
            let b = rgb & 0xff;
            let p = (0xff00_0000 | (b << 16) | (g << 8) | r).to_le_bytes();
            fb[off..off + 4].copy_from_slice(&p);
        }
        PixelFormat::Rgb888 => {
            fb[off] = ((rgb >> 16) & 0xff) as u8;
            fb[off + 1] = ((rgb >> 8) & 0xff) as u8;
            fb[off + 2] = (rgb & 0xff) as u8;
        }
        PixelFormat::Bgr888 => {
            fb[off] = (rgb & 0xff) as u8;
            fb[off + 1] = ((rgb >> 8) & 0xff) as u8;
            fb[off + 2] = ((rgb >> 16) & 0xff) as u8;
        }
    }
}

fn fill_rect(fb: &mut [u8], info: DisplayInfo, x: usize, y: usize, w: usize, h: usize, rgb: u32) {
    let width = info.width as usize;
    let height = info.height as usize;
    let x_end = (x + w).min(width);
    let y_end = (y + h).min(height);
    if x >= x_end || y >= y_end {
        return;
    }
    if info.format == PixelFormat::Rgb565 {
        // 180-degree rotated bounding box in physical framebuffer coordinates.
        let rx_start = width - x_end;
        let rx_end = width - x;
        let ry_start = height - y_end;
        let ry_end = height - y;
        let p = rgb888_to_rgb565(rgb).to_le_bytes();
        for py in ry_start..ry_end {
            let row_off = py * info.stride;
            for px in rx_start..rx_end {
                let off = row_off + px * 2;
                if off + 2 <= fb.len() {
                    fb[off] = p[0];
                    fb[off + 1] = p[1];
                }
            }
        }
    } else {
        for py in y..y_end {
            for px in x..x_end {
                write_pixel(fb, info, px, py, rgb);
            }
        }
    }
}

fn draw_glyph(
    fb: &mut [u8],
    info: DisplayInfo,
    x: usize,
    y: usize,
    ch: u8,
    fg: u32,
    bg: u32,
) {
    let idx = if (0x20..=0x7e).contains(&ch) {
        (ch - 0x20) as usize
    } else {
        0
    };
    let bitmap = &FONT_8X8[idx];
    for (row, &bits) in bitmap.iter().enumerate() {
        let py0 = y + row * 2;
        let py1 = py0 + 1;
        for col in 0..8 {
            let color = if (bits & (1 << col)) != 0 { fg } else { bg };
            write_pixel(fb, info, x + col, py0, color);
            write_pixel(fb, info, x + col, py1, color);
        }
    }
}

/// Public-domain 8x8 ASCII bitmap font (`0x20..=0x7E`, LSB = leftmost pixel).
#[rustfmt::skip]
const FONT_8X8: [[u8; 8]; 95] = [
    [0x00,0x00,0x00,0x00,0x00,0x00,0x00,0x00], // ' '
    [0x18,0x3C,0x3C,0x18,0x18,0x00,0x18,0x00], // '!'
    [0x36,0x36,0x24,0x00,0x00,0x00,0x00,0x00], // '"'
    [0x36,0x36,0x7F,0x36,0x7F,0x36,0x36,0x00], // '#'
    [0x0C,0x3E,0x03,0x1E,0x30,0x1F,0x0C,0x00], // '$'
    [0x00,0x63,0x33,0x18,0x0C,0x66,0x63,0x00], // '%'
    [0x1C,0x36,0x1C,0x6E,0x3B,0x33,0x6E,0x00], // '&'
    [0x06,0x06,0x04,0x00,0x00,0x00,0x00,0x00], // '\''
    [0x18,0x0C,0x06,0x06,0x06,0x0C,0x18,0x00], // '('
    [0x06,0x0C,0x18,0x18,0x18,0x0C,0x06,0x00], // ')'
    [0x00,0x66,0x3C,0xFF,0x3C,0x66,0x00,0x00], // '*'
    [0x00,0x0C,0x0C,0x3F,0x0C,0x0C,0x00,0x00], // '+'
    [0x00,0x00,0x00,0x00,0x00,0x0C,0x0C,0x06], // ','
    [0x00,0x00,0x00,0x3F,0x00,0x00,0x00,0x00], // '-'
    [0x00,0x00,0x00,0x00,0x00,0x0C,0x0C,0x00], // '.'
    [0x60,0x30,0x18,0x0C,0x06,0x03,0x01,0x00], // '/'
    [0x3E,0x63,0x73,0x7B,0x6F,0x67,0x3E,0x00], // '0'
    [0x0C,0x0E,0x0C,0x0C,0x0C,0x0C,0x3F,0x00], // '1'
    [0x1E,0x33,0x30,0x1C,0x06,0x33,0x3F,0x00], // '2'
    [0x1E,0x33,0x30,0x1C,0x30,0x33,0x1E,0x00], // '3'
    [0x38,0x3C,0x36,0x33,0x7F,0x30,0x78,0x00], // '4'
    [0x3F,0x03,0x1F,0x30,0x30,0x33,0x1E,0x00], // '5'
    [0x1C,0x06,0x03,0x1F,0x33,0x33,0x1E,0x00], // '6'
    [0x3F,0x33,0x30,0x18,0x0C,0x0C,0x0C,0x00], // '7'
    [0x1E,0x33,0x33,0x1E,0x33,0x33,0x1E,0x00], // '8'
    [0x1E,0x33,0x33,0x3E,0x30,0x18,0x0E,0x00], // '9'
    [0x00,0x0C,0x0C,0x00,0x00,0x0C,0x0C,0x00], // ':'
    [0x00,0x0C,0x0C,0x00,0x00,0x0C,0x0C,0x06], // ';'
    [0x18,0x0C,0x06,0x03,0x06,0x0C,0x18,0x00], // '<'
    [0x00,0x00,0x3F,0x00,0x00,0x3F,0x00,0x00], // '='
    [0x06,0x0C,0x18,0x30,0x18,0x0C,0x06,0x00], // '>'
    [0x1E,0x33,0x30,0x18,0x0C,0x00,0x0C,0x00], // '?'
    [0x3E,0x63,0x7B,0x7B,0x7B,0x03,0x1E,0x00], // '@'
    [0x0C,0x1E,0x33,0x33,0x3F,0x33,0x33,0x00], // 'A'
    [0x3F,0x66,0x66,0x3E,0x66,0x66,0x3F,0x00], // 'B'
    [0x3C,0x66,0x03,0x03,0x03,0x66,0x3C,0x00], // 'C'
    [0x1F,0x36,0x66,0x66,0x66,0x36,0x1F,0x00], // 'D'
    [0x7F,0x46,0x16,0x1E,0x16,0x46,0x7F,0x00], // 'E'
    [0x7F,0x46,0x16,0x1E,0x16,0x06,0x0F,0x00], // 'F'
    [0x3C,0x66,0x03,0x03,0x73,0x66,0x7C,0x00], // 'G'
    [0x33,0x33,0x33,0x3F,0x33,0x33,0x33,0x00], // 'H'
    [0x1E,0x0C,0x0C,0x0C,0x0C,0x0C,0x1E,0x00], // 'I'
    [0x78,0x30,0x30,0x30,0x33,0x33,0x1E,0x00], // 'J'
    [0x67,0x66,0x36,0x1E,0x36,0x66,0x67,0x00], // 'K'
    [0x0F,0x06,0x06,0x06,0x46,0x66,0x7F,0x00], // 'L'
    [0x63,0x77,0x7F,0x7F,0x6B,0x63,0x63,0x00], // 'M'
    [0x63,0x67,0x6F,0x7B,0x73,0x63,0x63,0x00], // 'N'
    [0x1C,0x36,0x63,0x63,0x63,0x36,0x1C,0x00], // 'O'
    [0x3F,0x66,0x66,0x3E,0x06,0x06,0x0F,0x00], // 'P'
    [0x1E,0x33,0x33,0x33,0x3B,0x1E,0x38,0x00], // 'Q'
    [0x3F,0x66,0x66,0x3E,0x36,0x66,0x67,0x00], // 'R'
    [0x1E,0x33,0x07,0x0E,0x38,0x33,0x1E,0x00], // 'S'
    [0x3F,0x2D,0x0C,0x0C,0x0C,0x0C,0x1E,0x00], // 'T'
    [0x33,0x33,0x33,0x33,0x33,0x33,0x3F,0x00], // 'U'
    [0x33,0x33,0x33,0x33,0x33,0x1E,0x0C,0x00], // 'V'
    [0x63,0x63,0x63,0x6B,0x7F,0x77,0x63,0x00], // 'W'
    [0x63,0x63,0x36,0x1C,0x1C,0x36,0x63,0x00], // 'X'
    [0x33,0x33,0x33,0x1E,0x0C,0x0C,0x1E,0x00], // 'Y'
    [0x7F,0x63,0x31,0x18,0x4C,0x66,0x7F,0x00], // 'Z'
    [0x1E,0x06,0x06,0x06,0x06,0x06,0x1E,0x00], // '['
    [0x03,0x06,0x0C,0x18,0x30,0x60,0x40,0x00], // '\\'
    [0x1E,0x18,0x18,0x18,0x18,0x18,0x1E,0x00], // ']'
    [0x08,0x1C,0x36,0x63,0x00,0x00,0x00,0x00], // '^'
    [0x00,0x00,0x00,0x00,0x00,0x00,0x00,0xFF], // '_'
    [0x0C,0x0C,0x18,0x00,0x00,0x00,0x00,0x00], // '`'
    [0x00,0x00,0x1E,0x30,0x3E,0x33,0x6E,0x00], // 'a'
    [0x07,0x06,0x06,0x3E,0x66,0x66,0x3B,0x00], // 'b'
    [0x00,0x00,0x1E,0x33,0x03,0x33,0x1E,0x00], // 'c'
    [0x38,0x30,0x30,0x3E,0x33,0x33,0x6E,0x00], // 'd'
    [0x00,0x00,0x1E,0x33,0x3F,0x03,0x1E,0x00], // 'e'
    [0x1C,0x36,0x06,0x0F,0x06,0x06,0x0F,0x00], // 'f'
    [0x00,0x00,0x6E,0x33,0x33,0x3E,0x30,0x1F], // 'g'
    [0x07,0x06,0x36,0x6E,0x66,0x66,0x67,0x00], // 'h'
    [0x0C,0x00,0x0E,0x0C,0x0C,0x0C,0x1E,0x00], // 'i'
    [0x30,0x00,0x30,0x30,0x30,0x33,0x33,0x1E], // 'j'
    [0x07,0x06,0x66,0x36,0x1E,0x36,0x67,0x00], // 'k'
    [0x0E,0x0C,0x0C,0x0C,0x0C,0x0C,0x1E,0x00], // 'l'
    [0x00,0x00,0x33,0x7F,0x7F,0x6B,0x63,0x00], // 'm'
    [0x00,0x00,0x1F,0x33,0x33,0x33,0x33,0x00], // 'n'
    [0x00,0x00,0x1E,0x33,0x33,0x33,0x1E,0x00], // 'o'
    [0x00,0x00,0x3B,0x66,0x66,0x3E,0x06,0x0F], // 'p'
    [0x00,0x00,0x6E,0x33,0x33,0x3E,0x30,0x78], // 'q'
    [0x00,0x00,0x3B,0x6E,0x66,0x06,0x0F,0x00], // 'r'
    [0x00,0x00,0x3E,0x03,0x1E,0x30,0x1F,0x00], // 's'
    [0x08,0x0C,0x3E,0x0C,0x0C,0x2C,0x18,0x00], // 't'
    [0x00,0x00,0x33,0x33,0x33,0x33,0x6E,0x00], // 'u'
    [0x00,0x00,0x33,0x33,0x33,0x1E,0x0C,0x00], // 'v'
    [0x00,0x00,0x63,0x6B,0x7F,0x7F,0x36,0x00], // 'w'
    [0x00,0x00,0x63,0x36,0x1C,0x36,0x63,0x00], // 'x'
    [0x00,0x00,0x33,0x33,0x33,0x3E,0x30,0x1F], // 'y'
    [0x00,0x00,0x3F,0x19,0x0C,0x26,0x3F,0x00], // 'z'
    [0x38,0x0C,0x0C,0x07,0x0C,0x0C,0x38,0x00], // '{'
    [0x18,0x18,0x18,0x00,0x18,0x18,0x18,0x00], // '|'
    [0x07,0x0C,0x0C,0x38,0x0C,0x0C,0x07,0x00], // '}'
    [0x6E,0x3B,0x00,0x00,0x00,0x00,0x00,0x00], // '~'
];
