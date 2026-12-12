//! Background GC4023 MIPI-CSI camera preview window for ArceOS shell.

use core::{
    alloc::Layout,
    ptr::NonNull,
    sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering},
};
use std::{
    alloc::{alloc_zeroed, dealloc},
    sync::Mutex,
    thread::JoinHandle,
    time::{Duration, Instant},
};

use ax_std::os::arceos::api::{
    display::{AxDisplayInfo, ax_framebuffer_flush, ax_framebuffer_info, ax_with_framebuffer},
    stdio::ax_console_set_fb_mirror_paused,
};
use esp32p4_peripherals::{
    Peripherals,
    gc4023::{GC4023_HEIGHT, GC4023_WIDTH, Gc4023},
    lp_i2c::LpI2cMaster,
    mipi_csi::{CSI_RGB565_FRAME_BYTES, CsiCamera, CsiCameraConfig},
};
use mmio_api::MmioRaw;

const CAM_SDA_GPIO: u8 = 9;
const CAM_SCL_GPIO: u8 = 10;
const CAM_RESET_GPIO: u8 = 11;
const CAM_XCLK_GPIO: u8 = 21;

const MARGIN: usize = 6;
const TITLE_BAR_H: usize = 28;
const STATUS_BAR_H: usize = 20;
pub(crate) const FONT_W: usize = 8;
pub(crate) const FONT_H: usize = 8;

pub(crate) const COL_DESKTOP: u16 = rgb565(0x0B1120);
const COL_BORDER: u16 = rgb565(0x334155);
pub(crate) const COL_TITLE_BG: u16 = rgb565(0x1E293B);
pub(crate) const COL_TITLE_FG: u16 = rgb565(0xF8FAFC);
pub(crate) const COL_VIEW_BG: u16 = rgb565(0x020617);
pub(crate) const COL_STATUS_BG: u16 = rgb565(0x1E293B);
pub(crate) const COL_STATUS_FG: u16 = rgb565(0x94A3B8);
const COL_DOT_RED: u16 = rgb565(0xEF4444);
const COL_DOT_YELLOW: u16 = rgb565(0xF59E0B);
const COL_DOT_GREEN: u16 = rgb565(0x22C55E);

const START_IDLE: u8 = 0;
const START_OK: u8 = 1;
const START_ERR: u8 = 2;

static STOP_REQUESTED: AtomicBool = AtomicBool::new(false);
static RUNNING: AtomicBool = AtomicBool::new(false);
static START_STATUS: AtomicU8 = AtomicU8::new(START_IDLE);
static ROTATION_DEG: AtomicU32 = AtomicU32::new(90);
static FRAME_COUNT: AtomicU32 = AtomicU32::new(0);
static LAST_FPS: AtomicU32 = AtomicU32::new(0);

static WORKER: Mutex<Option<JoinHandle<()>>> = Mutex::new(None);
static LAST_ERR: Mutex<Option<String>> = Mutex::new(None);
static PREVIEW_CLAIMED: AtomicBool = AtomicBool::new(false);

pub(super) struct PreviewDisplay {
    console_paused: bool,
}

impl PreviewDisplay {
    pub(super) fn try_acquire() -> Option<Self> {
        PREVIEW_CLAIMED
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .ok()?;
        Some(Self {
            console_paused: false,
        })
    }

    pub(super) fn pause_console(&mut self) {
        ax_console_set_fb_mirror_paused(true);
        self.console_paused = true;
    }
}

impl Drop for PreviewDisplay {
    fn drop(&mut self) {
        // Restore the console before granting the display to another preview.
        if self.console_paused {
            ax_console_set_fb_mirror_paused(false);
        }
        PREVIEW_CLAIMED.store(false, Ordering::Release);
    }
}

#[cfg(feature = "esp32p4-tof")]
pub(super) fn uses_gpio(pin: u8) -> bool {
    matches!(
        pin,
        CAM_SDA_GPIO | CAM_SCL_GPIO | CAM_RESET_GPIO | CAM_XCLK_GPIO
    )
}

fn esp32p4_mmio(base: usize, size: usize) -> MmioRaw {
    // SAFETY: ESP32-P4 runs identity-mapped (`nommu`) with PMA device attributes
    // covering `0x5000_0000..0x8FFC_0000` and `0x3FF0_0000..0x3FF2_0000`.
    unsafe { MmioRaw::new(base.into(), NonNull::new_unchecked(base as *mut u8), size) }
}

struct AlignedFrameBuf {
    ptr: NonNull<u8>,
    layout: Layout,
}

impl AlignedFrameBuf {
    fn new_zeroed(bytes: usize) -> Option<Self> {
        let layout = Layout::from_size_align(bytes, 64).ok()?;
        // SAFETY: `bytes > 0` and alignment is a power of two (`64`).
        let raw = unsafe { alloc_zeroed(layout) };
        let ptr = NonNull::new(raw)?;
        Some(Self { ptr, layout })
    }

    fn addr(&self) -> usize {
        self.ptr.as_ptr() as usize
    }

    fn as_u16_slice(&self) -> &[u16] {
        // SAFETY: Buffer is 64-byte aligned and owns `layout.size()` initialized bytes.
        unsafe {
            core::slice::from_raw_parts(self.ptr.as_ptr() as *const u16, self.layout.size() / 2)
        }
    }
}

impl Drop for AlignedFrameBuf {
    fn drop(&mut self) {
        // SAFETY: Allocated with the same `alloc` global allocator and `self.layout`.
        unsafe { dealloc(self.ptr.as_ptr(), self.layout) };
    }
}

/// Dispatches `camera` shell subcommands.
pub fn handle_command(args: &str) {
    let sub = args.split_whitespace().next().unwrap_or("start");
    match sub {
        "start" | "on" | "open" => start(),
        "stop" | "exit" | "quit" | "off" | "close" => stop(),
        "status" | "info" => status(),
        "rot" | "rotate" => {
            let deg_str = args.split_whitespace().nth(1).unwrap_or("");
            match deg_str.parse::<u32>() {
                Ok(d) if matches!(d, 0 | 90 | 180 | 270) => {
                    ROTATION_DEG.store(d, Ordering::Release);
                    println!("camera: rotation set to {d} deg");
                }
                _ => println!("usage: camera rot <0|90|180|270>"),
            }
        }
        "help" | "-h" | "--help" => print_usage(),
        other => {
            println!("camera: unknown subcommand '{other}'");
            print_usage();
        }
    }
}

fn print_usage() {
    println!("Usage: camera [start|stop|exit|status|rot <0|90|180|270>]");
}

fn status() {
    let active = RUNNING.load(Ordering::Acquire);
    let frames = FRAME_COUNT.load(Ordering::Acquire);
    let fps = LAST_FPS.load(Ordering::Acquire);
    let rot = ROTATION_DEG.load(Ordering::Acquire);
    println!(
        "camera: {} (frames={}, fps={}, rot={}deg)",
        if active { "running" } else { "stopped" },
        frames,
        fps,
        rot
    );
}

fn start() {
    if RUNNING.load(Ordering::Acquire) {
        println!("camera: preview window already active (use 'camera stop' to exit)");
        return;
    }

    if let Err(err) = ax_framebuffer_info() {
        println!("camera: display framebuffer unavailable ({err:?})");
        return;
    }

    let Some(preview) = PreviewDisplay::try_acquire() else {
        println!("camera: display is already in use by a preview");
        return;
    };

    // Reap any stale finished handle first.
    if let Ok(mut guard) = WORKER.lock()
        && let Some(handle) = guard.take()
    {
        let _ = handle.join();
    }

    if let Ok(mut err_guard) = LAST_ERR.lock() {
        *err_guard = None;
    }
    FRAME_COUNT.store(0, Ordering::Release);
    LAST_FPS.store(0, Ordering::Release);
    START_STATUS.store(START_IDLE, Ordering::Release);
    STOP_REQUESTED.store(false, Ordering::Release);

    let spawn_res = std::thread::Builder::new()
        .name("camera-preview".into())
        .stack_size(32 * 1024)
        .spawn(move || run_preview_thread(preview));

    let handle = match spawn_res {
        Ok(h) => h,
        Err(err) => {
            println!("camera: failed to spawn preview thread: {err}");
            return;
        }
    };
    if let Ok(mut guard) = WORKER.lock() {
        *guard = Some(handle);
    }

    // Wait briefly for sensor/CSI probe result before returning the shell prompt.
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match START_STATUS.load(Ordering::Acquire) {
            START_OK => {
                println!("camera: GC4023 preview started (type 'camera stop' to exit)");
                return;
            }
            START_ERR => {
                let msg = LAST_ERR
                    .lock()
                    .ok()
                    .and_then(|g| g.clone())
                    .unwrap_or_else(|| String::from("unknown initialization error"));
                println!("camera: failed to start: {msg}");
                if let Ok(mut guard) = WORKER.lock()
                    && let Some(h) = guard.take()
                {
                    let _ = h.join();
                }
                return;
            }
            _ if Instant::now() >= deadline => {
                println!("camera: timed out initializing hardware");
                STOP_REQUESTED.store(true, Ordering::Release);
                return;
            }
            _ => std::thread::sleep(Duration::from_millis(10)),
        }
    }
}

fn stop() {
    if !RUNNING.load(Ordering::Acquire) && WORKER.lock().map(|g| g.is_none()).unwrap_or(true) {
        println!("camera: not active");
        return;
    }
    STOP_REQUESTED.store(true, Ordering::Release);
    if let Ok(mut guard) = WORKER.lock()
        && let Some(handle) = guard.take()
    {
        let _ = handle.join();
    }
    println!("camera: exited preview window");
}

fn fail_start(msg: String) {
    if let Ok(mut guard) = LAST_ERR.lock() {
        *guard = Some(msg);
    }
    START_STATUS.store(START_ERR, Ordering::Release);
    RUNNING.store(false, Ordering::Release);
}

fn run_preview_thread(mut preview: PreviewDisplay) {
    // SAFETY: ESP32-P4 identity-mapped MMIO windows cover all requested peripherals.
    let periph = unsafe { Peripherals::new(esp32p4_mmio) };

    let Some(buf0) = AlignedFrameBuf::new_zeroed(CSI_RGB565_FRAME_BYTES) else {
        fail_start("out of PSRAM allocating camera frame buffer 0".into());
        return;
    };
    let Some(buf1) = AlignedFrameBuf::new_zeroed(CSI_RGB565_FRAME_BYTES) else {
        fail_start("out of PSRAM allocating camera frame buffer 1".into());
        return;
    };
    periph.dcache_clean_invalidate(buf0.addr(), CSI_RGB565_FRAME_BYTES);
    periph.dcache_clean_invalidate(buf1.addr(), CSI_RGB565_FRAME_BYTES);

    // 1. Supply 24 MHz XCLK on GPIO 21 before talking to GC4023.
    periph.configure_camera_xclk_24mhz(CAM_XCLK_GPIO, true);
    periph.systimer_delay_ms(5);

    // 2. Initialize LP_I2C0 on SDA=GPIO9, SCL=GPIO10 and probe/init GC4023 (`0x29`).
    let sccb = match LpI2cMaster::init(&periph, CAM_SDA_GPIO, CAM_SCL_GPIO) {
        Ok(bus) => bus,
        Err(err) => {
            periph.configure_camera_xclk_24mhz(CAM_XCLK_GPIO, false);
            fail_start(format!("LP_I2C init failed: {err:?}"));
            return;
        }
    };
    if let Err(err) = Gc4023::init(&periph, &sccb, CAM_RESET_GPIO) {
        periph.configure_camera_xclk_24mhz(CAM_XCLK_GPIO, false);
        fail_start(format!("GC4023 init failed: {err:?}"));
        return;
    }

    // 3. Configure MIPI CSI Host/Bridge + ISP (`RAW10 RGGB -> RGB565`) + DW-GDMA CH2.
    let csi_cfg = CsiCameraConfig::gc4023_1080p_rgb565();
    let csi = match CsiCamera::init(&periph, &csi_cfg) {
        Ok(c) => c,
        Err(err) => {
            periph.configure_camera_xclk_24mhz(CAM_XCLK_GPIO, false);
            fail_start(format!("MIPI CSI/ISP init failed: {err:?}"));
            return;
        }
    };

    let bufs = [&buf0, &buf1];
    let mut dma_idx = 0usize;
    if let Err(err) = csi.start(bufs[dma_idx].addr()) {
        csi.stop();
        periph.configure_camera_xclk_24mhz(CAM_XCLK_GPIO, false);
        fail_start(format!("CSI start failed: {err:?}"));
        return;
    }
    if let Err(err) = Gc4023::set_stream(&sccb, true) {
        csi.stop();
        periph.configure_camera_xclk_24mhz(CAM_XCLK_GPIO, false);
        fail_start(format!("GC4023 stream start failed: {err:?}"));
        return;
    }

    preview.pause_console();
    RUNNING.store(true, Ordering::Release);
    START_STATUS.store(START_OK, Ordering::Release);
    let _ = draw_window_chrome(0, "Streaming 1920x1080...");

    let mut fps_frames = 0u32;
    let mut fps_timer = Instant::now();
    let mut last_frame_at = Instant::now();
    let mut no_frame_notice_shown = false;

    while !STOP_REQUESTED.load(Ordering::Acquire) {
        match csi.poll_frame_ready() {
            Ok(true) => {
                let completed_idx = dma_idx;
                dma_idx ^= 1;
                // Re-arm the alternate PSRAM buffer immediately for ping-pong overlap.
                if let Err(err) = csi.arm_buffer(bufs[dma_idx].addr()) {
                    let _ = draw_status_line(&format!("DMA arm err: {err:?}"));
                    break;
                }

                csi.sync_buffer_for_cpu(bufs[completed_idx].addr());
                let src = bufs[completed_idx].as_u16_slice();
                let rot = ROTATION_DEG.load(Ordering::Acquire);
                let _ = draw_camera_frame(src, rot);

                FRAME_COUNT.fetch_add(1, Ordering::Relaxed);
                fps_frames += 1;
                last_frame_at = Instant::now();
                no_frame_notice_shown = false;

                let elapsed = fps_timer.elapsed();
                if elapsed >= Duration::from_secs(1) {
                    let secs = elapsed.as_secs_f32().max(0.001);
                    let fps = ((fps_frames as f32) / secs) as u32;
                    LAST_FPS.store(fps, Ordering::Release);
                    let _ = draw_status_line(&format!("Cmd: 'camera stop' to exit  |  {fps} fps"));
                    fps_frames = 0;
                    fps_timer = Instant::now();
                }
            }
            Ok(false) => {
                if !no_frame_notice_shown && last_frame_at.elapsed() >= Duration::from_secs(2) {
                    no_frame_notice_shown = true;
                    let raw = csi.bridge_int_raw();
                    let _ = draw_status_line(&format!(
                        "Waiting MIPI frame (brg={raw:#x}) | 'camera stop'"
                    ));
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            Err(err) => {
                let _ = draw_status_line(&format!("CSI DMA error: {err:?}"));
                let _ = csi.arm_buffer(bufs[dma_idx].addr());
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    // Teardown hardware cleanly before restoring fbterm.
    let _ = Gc4023::set_stream(&sccb, false);
    csi.stop();
    periph.configure_camera_xclk_24mhz(CAM_XCLK_GPIO, false);

    RUNNING.store(false, Ordering::Release);
}

#[derive(Clone, Copy)]
struct WindowLayout {
    win_x: usize,
    win_y: usize,
    win_w: usize,
    win_h: usize,
    view_x: usize,
    view_y: usize,
    view_w: usize,
    view_h: usize,
    status_y: usize,
}

fn compute_layout(info: AxDisplayInfo) -> WindowLayout {
    let w = info.width as usize;
    let h = info.height as usize;
    let win_x = MARGIN.min(w / 4);
    let win_y = MARGIN.min(h / 4);
    let win_w = w.saturating_sub(win_x * 2);
    let win_h = h.saturating_sub(win_y * 2);
    let inner_x = win_x + 2;
    let inner_y = win_y + 1 + TITLE_BAR_H;
    let inner_w = win_w.saturating_sub(4);
    let inner_h = win_h.saturating_sub(2 + TITLE_BAR_H + STATUS_BAR_H);

    // 450x800 fits nicely in a 464x792 area? Clamp to inner bounds preserving 9:16 portrait when rotated.
    let target_w = inner_w.min(448);
    let target_h = ((target_w * 16) / 9).min(inner_h);
    let view_w = (target_h * 9 / 16).min(target_w);
    let view_h = target_h;
    let view_x = inner_x + (inner_w.saturating_sub(view_w)) / 2;
    let view_y = inner_y + (inner_h.saturating_sub(view_h)) / 2;
    let status_y = win_y + win_h - 1 - STATUS_BAR_H;

    WindowLayout {
        win_x,
        win_y,
        win_w,
        win_h,
        view_x,
        view_y,
        view_w,
        view_h,
        status_y,
    }
}

fn draw_window_chrome(fps: u32, status_msg: &str) -> Result<(), ()> {
    // SAFETY: `ax_with_framebuffer` serializes exclusive CPU access under the GPU lock.
    unsafe {
        ax_with_framebuffer(&mut |fb, info| {
            let layout = compute_layout(info);
            let w = info.width as usize;
            let h = info.height as usize;
            let mut canvas = FbCanvas { fb, info };

            canvas.fill_rect(0, 0, w, h, COL_DESKTOP);
            canvas.fill_rect(
                layout.win_x,
                layout.win_y,
                layout.win_w,
                layout.win_h,
                COL_BORDER,
            );
            canvas.fill_rect(
                layout.win_x + 1,
                layout.win_y + 1,
                layout.win_w.saturating_sub(2),
                TITLE_BAR_H,
                COL_TITLE_BG,
            );

            let dot_y = layout.win_y + 1 + (TITLE_BAR_H.saturating_sub(10)) / 2;
            canvas.fill_rect(layout.win_x + 12, dot_y, 10, 10, COL_DOT_RED);
            canvas.fill_rect(layout.win_x + 28, dot_y, 10, 10, COL_DOT_YELLOW);
            canvas.fill_rect(layout.win_x + 44, dot_y, 10, 10, COL_DOT_GREEN);

            let title = "GC4023 Camera  |  1920x1080";
            canvas.draw_text(
                layout.win_x + 66,
                layout.win_y + 1 + (TITLE_BAR_H.saturating_sub(FONT_H)) / 2,
                title,
                TextStyle {
                    fg: COL_TITLE_FG,
                    bg: COL_TITLE_BG,
                    max_x: layout.win_x + layout.win_w - 8,
                },
            );

            let body_h = layout.win_h.saturating_sub(2 + TITLE_BAR_H + STATUS_BAR_H);
            canvas.fill_rect(
                layout.win_x + 1,
                layout.win_y + 1 + TITLE_BAR_H,
                layout.win_w.saturating_sub(2),
                body_h,
                COL_VIEW_BG,
            );

            draw_status_bar_inner(&mut canvas, layout, &format!("{status_msg} ({fps} fps)"));
        })
    }
    .map_err(|_| ())?;
    ax_framebuffer_flush().map_err(|_| ())
}

fn draw_status_line(msg: &str) -> Result<(), ()> {
    // SAFETY: `ax_with_framebuffer` serializes exclusive CPU access under the GPU lock.
    unsafe {
        ax_with_framebuffer(&mut |fb, info| {
            let layout = compute_layout(info);
            let mut canvas = FbCanvas { fb, info };
            draw_status_bar_inner(&mut canvas, layout, msg);
        })
    }
    .map_err(|_| ())?;
    ax_framebuffer_flush().map_err(|_| ())
}

fn draw_status_bar_inner(canvas: &mut FbCanvas<'_>, layout: WindowLayout, msg: &str) {
    canvas.fill_rect(
        layout.win_x + 1,
        layout.status_y,
        layout.win_w.saturating_sub(2),
        STATUS_BAR_H,
        COL_STATUS_BG,
    );
    canvas.draw_text(
        layout.win_x + 10,
        layout.status_y + (STATUS_BAR_H.saturating_sub(FONT_H)) / 2,
        msg,
        TextStyle {
            fg: COL_STATUS_FG,
            bg: COL_STATUS_BG,
            max_x: layout.win_x + layout.win_w - 8,
        },
    );
}

fn draw_camera_frame(src: &[u16], rot_deg: u32) -> Result<(), ()> {
    let src_w = GC4023_WIDTH as usize;
    let src_h = GC4023_HEIGHT as usize;
    // SAFETY: `ax_with_framebuffer` serializes exclusive CPU access under the GPU lock.
    unsafe {
        ax_with_framebuffer(&mut |fb, info| {
            let layout = compute_layout(info);
            let width = info.width as usize;
            let height = info.height as usize;
            let vw = layout.view_w;
            let vh = layout.view_h;
            if vw == 0 || vh == 0 || src.len() < src_w * src_h {
                return;
            }

            // Physical 180-degree rotated bounding box matching `fbterm.rs`.
            let rx_start = width.saturating_sub(layout.view_x + vw);
            let rx_end = width.saturating_sub(layout.view_x);
            let ry_start = height.saturating_sub(layout.view_y + vh);
            let ry_end = height.saturating_sub(layout.view_y);

            for py in ry_start..ry_end {
                let uy = (height - 1 - py) - layout.view_y;
                let row_off = py * info.stride;
                if row_off + rx_end * 2 > fb.len() {
                    continue;
                }
                for px in rx_start..rx_end {
                    let ux = (width - 1 - px) - layout.view_x;
                    let (sx, sy) = match rot_deg {
                        90 => ((uy * src_w) / vh, ((vw - 1 - ux) * src_h) / vw),
                        180 => (((vw - 1 - ux) * src_w) / vw, ((vh - 1 - uy) * src_h) / vh),
                        270 => (((vh - 1 - uy) * src_w) / vh, (ux * src_h) / vw),
                        _ => ((ux * src_w) / vw, (uy * src_h) / vh),
                    };
                    let pixel = src[sy * src_w + sx].to_le_bytes();
                    let off = row_off + px * 2;
                    fb[off] = pixel[0];
                    fb[off + 1] = pixel[1];
                }
            }
        })
    }
    .map_err(|_| ())?;
    ax_framebuffer_flush().map_err(|_| ())
}

#[inline]
pub(crate) const fn rgb565(rgb: u32) -> u16 {
    let r = ((rgb >> 16) & 0xff) as u16;
    let g = ((rgb >> 8) & 0xff) as u16;
    let b = (rgb & 0xff) as u16;
    ((r & 0xf8) << 8) | ((g & 0xfc) << 3) | (b >> 3)
}

#[derive(Clone, Copy)]
pub(crate) struct TextStyle {
    pub(crate) fg: u16,
    pub(crate) bg: u16,
    pub(crate) max_x: usize,
}

pub(crate) struct FbCanvas<'a> {
    pub(crate) fb: &'a mut [u8],
    pub(crate) info: AxDisplayInfo,
}

impl FbCanvas<'_> {
    pub(crate) fn fill_rect(&mut self, x: usize, y: usize, w: usize, h: usize, color: u16) {
        let width = self.info.width as usize;
        let height = self.info.height as usize;
        let x_end = (x + w).min(width);
        let y_end = (y + h).min(height);
        if x >= x_end || y >= y_end {
            return;
        }
        let rx_start = width - x_end;
        let rx_end = width - x;
        let ry_start = height - y_end;
        let ry_end = height - y;
        let p = color.to_le_bytes();
        for py in ry_start..ry_end {
            let row_off = py * self.info.stride;
            for px in rx_start..rx_end {
                let off = row_off + px * 2;
                if off + 2 <= self.fb.len() {
                    self.fb[off] = p[0];
                    self.fb[off + 1] = p[1];
                }
            }
        }
    }

    pub(crate) fn draw_text(&mut self, mut x: usize, y: usize, text: &str, style: TextStyle) {
        let width = self.info.width as usize;
        let height = self.info.height as usize;
        for &ch in text.as_bytes() {
            if x + FONT_W > style.max_x {
                break;
            }
            let idx = if (0x20..=0x7e).contains(&ch) {
                (ch - 0x20) as usize
            } else {
                0
            };
            let bitmap = &FONT_8X8[idx];
            for (row, &bits) in bitmap.iter().enumerate() {
                let uy = y + row;
                if uy >= height {
                    continue;
                }
                let py = height - 1 - uy;
                let row_off = py * self.info.stride;
                for col in 0..8 {
                    let ux = x + col;
                    if ux >= width {
                        continue;
                    }
                    let px = width - 1 - ux;
                    let off = row_off + px * 2;
                    if off + 2 <= self.fb.len() {
                        let color = if (bits & (1 << col)) != 0 {
                            style.fg
                        } else {
                            style.bg
                        };
                        let p = color.to_le_bytes();
                        self.fb[off] = p[0];
                        self.fb[off + 1] = p[1];
                    }
                }
            }
            x += FONT_W;
        }
    }
}

// Compact ASCII 0x20..=0x7e 8x8 bitmap font (matching fbterm.rs).
const FONT_8X8: [[u8; 8]; 95] = [
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x18, 0x3C, 0x3C, 0x18, 0x18, 0x00, 0x18, 0x00],
    [0x36, 0x36, 0x12, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x36, 0x36, 0x7F, 0x36, 0x7F, 0x36, 0x36, 0x00],
    [0x0C, 0x3E, 0x03, 0x1E, 0x30, 0x1F, 0x0C, 0x00],
    [0x00, 0x63, 0x33, 0x18, 0x0C, 0x66, 0x63, 0x00],
    [0x1C, 0x36, 0x1C, 0x6E, 0x3B, 0x33, 0x6E, 0x00],
    [0x06, 0x06, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x18, 0x0C, 0x06, 0x06, 0x06, 0x0C, 0x18, 0x00],
    [0x06, 0x0C, 0x18, 0x18, 0x18, 0x0C, 0x06, 0x00],
    [0x00, 0x66, 0x3C, 0xFF, 0x3C, 0x66, 0x00, 0x00],
    [0x00, 0x0C, 0x0C, 0x3F, 0x0C, 0x0C, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C, 0x06],
    [0x00, 0x00, 0x00, 0x3F, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x0C, 0x0C, 0x00],
    [0x60, 0x30, 0x18, 0x0C, 0x06, 0x03, 0x01, 0x00],
    [0x3E, 0x63, 0x73, 0x7B, 0x6F, 0x67, 0x3E, 0x00],
    [0x0C, 0x0E, 0x0C, 0x0C, 0x0C, 0x0C, 0x3F, 0x00],
    [0x1E, 0x33, 0x30, 0x1C, 0x06, 0x33, 0x3F, 0x00],
    [0x1E, 0x33, 0x30, 0x1C, 0x30, 0x33, 0x1E, 0x00],
    [0x38, 0x3C, 0x36, 0x33, 0x7F, 0x30, 0x78, 0x00],
    [0x3F, 0x03, 0x1F, 0x30, 0x30, 0x33, 0x1E, 0x00],
    [0x1C, 0x06, 0x03, 0x1F, 0x33, 0x33, 0x1E, 0x00],
    [0x3F, 0x33, 0x30, 0x18, 0x0C, 0x0C, 0x0C, 0x00],
    [0x1E, 0x33, 0x33, 0x1E, 0x33, 0x33, 0x1E, 0x00],
    [0x1E, 0x33, 0x33, 0x3E, 0x30, 0x18, 0x0E, 0x00],
    [0x00, 0x0C, 0x0C, 0x00, 0x00, 0x0C, 0x0C, 0x00],
    [0x00, 0x0C, 0x0C, 0x00, 0x00, 0x0C, 0x0C, 0x06],
    [0x18, 0x0C, 0x06, 0x03, 0x06, 0x0C, 0x18, 0x00],
    [0x00, 0x00, 0x3F, 0x00, 0x00, 0x3F, 0x00, 0x00],
    [0x06, 0x0C, 0x18, 0x30, 0x18, 0x0C, 0x06, 0x00],
    [0x1E, 0x33, 0x30, 0x18, 0x0C, 0x00, 0x0C, 0x00],
    [0x3E, 0x63, 0x7B, 0x7B, 0x7B, 0x03, 0x1E, 0x00],
    [0x0C, 0x1E, 0x33, 0x33, 0x3F, 0x33, 0x33, 0x00],
    [0x3F, 0x66, 0x66, 0x3E, 0x66, 0x66, 0x3F, 0x00],
    [0x3C, 0x66, 0x03, 0x03, 0x03, 0x66, 0x3C, 0x00],
    [0x1F, 0x36, 0x66, 0x66, 0x66, 0x36, 0x1F, 0x00],
    [0x7F, 0x46, 0x16, 0x1E, 0x16, 0x46, 0x7F, 0x00],
    [0x7F, 0x46, 0x16, 0x1E, 0x16, 0x06, 0x0F, 0x00],
    [0x3C, 0x66, 0x03, 0x03, 0x73, 0x66, 0x7C, 0x00],
    [0x33, 0x33, 0x33, 0x3F, 0x33, 0x33, 0x33, 0x00],
    [0x1E, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x1E, 0x00],
    [0x78, 0x30, 0x30, 0x30, 0x33, 0x33, 0x1E, 0x00],
    [0x67, 0x66, 0x36, 0x1E, 0x36, 0x66, 0x67, 0x00],
    [0x0F, 0x06, 0x06, 0x06, 0x46, 0x66, 0x7F, 0x00],
    [0x63, 0x77, 0x7F, 0x7F, 0x6B, 0x63, 0x63, 0x00],
    [0x63, 0x67, 0x6F, 0x7B, 0x73, 0x63, 0x63, 0x00],
    [0x1C, 0x36, 0x63, 0x63, 0x63, 0x36, 0x1C, 0x00],
    [0x3F, 0x66, 0x66, 0x3E, 0x06, 0x06, 0x0F, 0x00],
    [0x1E, 0x33, 0x33, 0x33, 0x3B, 0x1E, 0x38, 0x00],
    [0x3F, 0x66, 0x66, 0x3E, 0x36, 0x66, 0x67, 0x00],
    [0x1E, 0x33, 0x07, 0x0E, 0x38, 0x33, 0x1E, 0x00],
    [0x3F, 0x2D, 0x0C, 0x0C, 0x0C, 0x0C, 0x1E, 0x00],
    [0x33, 0x33, 0x33, 0x33, 0x33, 0x33, 0x3F, 0x00],
    [0x33, 0x33, 0x33, 0x33, 0x33, 0x1E, 0x0C, 0x00],
    [0x63, 0x63, 0x63, 0x6B, 0x7F, 0x77, 0x63, 0x00],
    [0x63, 0x63, 0x36, 0x1C, 0x1C, 0x36, 0x63, 0x00],
    [0x33, 0x33, 0x33, 0x1E, 0x0C, 0x0C, 0x1E, 0x00],
    [0x7F, 0x63, 0x31, 0x18, 0x4C, 0x66, 0x7F, 0x00],
    [0x1E, 0x06, 0x06, 0x06, 0x06, 0x06, 0x1E, 0x00],
    [0x03, 0x06, 0x0C, 0x18, 0x30, 0x60, 0x40, 0x00],
    [0x1E, 0x18, 0x18, 0x18, 0x18, 0x18, 0x1E, 0x00],
    [0x08, 0x1C, 0x36, 0x63, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF],
    [0x0C, 0x0C, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00],
    [0x00, 0x00, 0x1E, 0x30, 0x3E, 0x33, 0x6E, 0x00],
    [0x07, 0x06, 0x06, 0x3E, 0x66, 0x66, 0x3B, 0x00],
    [0x00, 0x00, 0x1E, 0x33, 0x03, 0x33, 0x1E, 0x00],
    [0x38, 0x30, 0x30, 0x3E, 0x33, 0x33, 0x6E, 0x00],
    [0x00, 0x00, 0x1E, 0x33, 0x3F, 0x03, 0x1E, 0x00],
    [0x1C, 0x36, 0x06, 0x0F, 0x06, 0x06, 0x0F, 0x00],
    [0x00, 0x00, 0x6E, 0x33, 0x33, 0x3E, 0x30, 0x1F],
    [0x07, 0x06, 0x36, 0x6E, 0x66, 0x66, 0x67, 0x00],
    [0x0C, 0x00, 0x0E, 0x0C, 0x0C, 0x0C, 0x1E, 0x00],
    [0x30, 0x00, 0x30, 0x30, 0x30, 0x33, 0x33, 0x1E],
    [0x07, 0x06, 0x66, 0x36, 0x1E, 0x36, 0x67, 0x00],
    [0x0E, 0x0C, 0x0C, 0x0C, 0x0C, 0x0C, 0x1E, 0x00],
    [0x00, 0x00, 0x33, 0x7F, 0x7F, 0x6B, 0x63, 0x00],
    [0x00, 0x00, 0x1F, 0x33, 0x33, 0x33, 0x33, 0x00],
    [0x00, 0x00, 0x1E, 0x33, 0x33, 0x33, 0x1E, 0x00],
    [0x00, 0x00, 0x3B, 0x66, 0x66, 0x3E, 0x06, 0x0F],
    [0x00, 0x00, 0x6E, 0x33, 0x33, 0x3E, 0x30, 0x78],
    [0x00, 0x00, 0x3B, 0x6E, 0x66, 0x06, 0x0F, 0x00],
    [0x00, 0x00, 0x3E, 0x03, 0x1E, 0x30, 0x1F, 0x00],
    [0x08, 0x0C, 0x3E, 0x0C, 0x0C, 0x2C, 0x18, 0x00],
    [0x00, 0x00, 0x33, 0x33, 0x33, 0x33, 0x6E, 0x00],
    [0x00, 0x00, 0x33, 0x33, 0x33, 0x1E, 0x0C, 0x00],
    [0x00, 0x00, 0x63, 0x6B, 0x7F, 0x7F, 0x36, 0x00],
    [0x00, 0x00, 0x63, 0x36, 0x1C, 0x36, 0x63, 0x00],
    [0x00, 0x00, 0x33, 0x33, 0x33, 0x3E, 0x30, 0x1F],
    [0x00, 0x00, 0x3F, 0x19, 0x0C, 0x26, 0x3F, 0x00],
    [0x38, 0x0C, 0x0C, 0x07, 0x0C, 0x0C, 0x38, 0x00],
    [0x18, 0x18, 0x18, 0x00, 0x18, 0x18, 0x18, 0x00],
    [0x07, 0x0C, 0x0C, 0x38, 0x0C, 0x0C, 0x07, 0x00],
    [0x6E, 0x3B, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
];

#[cfg(test)]
mod protection_tests {
    use super::PreviewDisplay;

    #[test]
    fn preview_reservation_is_exclusive_until_released() {
        let preview = PreviewDisplay::try_acquire().expect("display should be available");
        assert!(PreviewDisplay::try_acquire().is_none());
        drop(preview);
        assert!(PreviewDisplay::try_acquire().is_some());
    }
}
