//! ArceOS shell command for a Sipeed MaixSense A010 ToF camera.

use core::ptr::NonNull;
use std::{
    io::{self, Read},
    thread,
    time::{Duration, Instant},
};

use ax_std::os::arceos::api::display::{
    ax_framebuffer_flush, ax_framebuffer_info, ax_with_framebuffer,
};
use esp32p4_peripherals::{Peripherals, gpio::MAX_HP_GPIO, mipi_dsi::ST7102_480X854_CONFIG};
use mmio_api::MmioRaw;

use crate::{
    camera::{
        COL_STATUS_BG, COL_STATUS_FG, COL_TITLE_BG, COL_TITLE_FG, FbCanvas, PreviewDisplay,
        TextStyle, rgb565, uses_gpio,
    },
    tof_a010::{A010Parser, FrameSize, depth_color},
};

/// A010 TX is wired to ESP32-P4 GPIO53 (host RX).
const DEFAULT_RX_GPIO: u8 = 53;
/// A010 RX is wired to ESP32-P4 GPIO54 (host TX).
const DEFAULT_TX_GPIO: u8 = 54;
const INITIAL_BAUD: u32 = 115_200;
const STREAM_BAUD: u32 = 230_400;
const IMAGE_PX: usize = 400;
const TOP_BAR_H: usize = 48;
const COLORBAR_H: usize = 48;

const COL_DESKTOP: u16 = rgb565(0x0B1120);
const COL_VIEW_BG: u16 = rgb565(0x020617);

struct Stats {
    frames: u64,
    fps: u32,
    min_value: u8,
    status: &'static str,
}

impl Stats {
    fn new(status: &'static str) -> Self {
        Self {
            frames: 0,
            fps: 0,
            min_value: u8::MAX,
            status,
        }
    }
}

pub fn handle_command(args: &str) {
    let mut parts = args.split_whitespace();
    match parts.next() {
        Some("demo") => {
            let size = parse_size(parts.next()).unwrap_or(FrameSize::Binn4);
            run_demo(size);
        }
        Some("help") | Some("-h") | Some("--help") => print_usage(),
        Some("run") | None => run_camera(DEFAULT_RX_GPIO, DEFAULT_TX_GPIO, FrameSize::Binn4),
        Some(rx_str) => {
            let (rx, tx, size) = match parse_run_args(rx_str, parts.next(), parts.next()) {
                Ok(value) => value,
                Err(message) => {
                    println!("tof: {message}");
                    print_usage();
                    return;
                }
            };
            run_camera(rx, tx, size);
        }
    }
}

fn print_usage() {
    println!("Usage: tof [rx tx [binn]] | tof demo [binn]");
    println!("  default wiring: A010 TX -> GPIO53 (RX), A010 RX -> GPIO54 (TX)");
    println!("  binn: 4 = 25x25, 2 = 50x50, 1 = 100x100");
}

fn parse_run_args(
    rx_str: &str,
    tx_str: Option<&str>,
    binn_str: Option<&str>,
) -> Result<(u8, u8, FrameSize), String> {
    let tx_str = tx_str.ok_or("missing TX GPIO")?;
    let rx = parse_gpio("RX", rx_str)?;
    let tx = parse_gpio("TX", tx_str)?;
    if rx == tx {
        return Err("RX and TX must use different GPIOs".into());
    }
    let size = parse_size(binn_str).ok_or("binn must be 4, 2 or 1")?;
    Ok((rx, tx, size))
}

fn parse_gpio(direction: &str, value: &str) -> Result<u8, String> {
    let pin = value
        .parse::<u8>()
        .ok()
        .filter(|&pin| pin <= MAX_HP_GPIO)
        .ok_or_else(|| format!("{direction} GPIO must be 0..={MAX_HP_GPIO}"))?;

    let panel = &ST7102_480X854_CONFIG;
    let reserved_for = match pin {
        _ if uses_gpio(pin) => "the GC4023 camera",
        _ if pin == panel.lcd_rst_gpio
            || pin == panel.backlight_gpio
            || Some(pin) == panel.tp_rst_gpio =>
        {
            "the LCD panel"
        }
        24..=27 => "the USB PHYs",
        #[cfg(feature = "esp32p4-sdmmc")]
        4 | 39..=45 => "the microSD slot",
        // The onboard UART-DEBUG connector and the DevKit header UART0 route.
        37 | 38 | 51 | 52 => "the UART0 console",
        _ => return Ok(pin),
    };
    Err(format!(
        "{direction} GPIO{pin} is reserved for {reserved_for}"
    ))
}

fn parse_size(value: Option<&str>) -> Option<FrameSize> {
    match value.unwrap_or("4") {
        "1" | "100" | "100x100" => Some(FrameSize::Binn1),
        "2" | "50" | "50x50" => Some(FrameSize::Binn2),
        "4" | "25" | "25x25" => Some(FrameSize::Binn4),
        _ => None,
    }
}

fn esp32p4_mmio(base: usize, size: usize) -> MmioRaw {
    // SAFETY: The `Peripherals` windows come from `esp32p4_peripherals::MMIO_RANGES`,
    // whose bases are non-zero physical device addresses. ESP32-P4 runs
    // identity-mapped (`nommu`) with PMA device attributes covering these ranges.
    unsafe { MmioRaw::new(base.into(), NonNull::new_unchecked(base as *mut u8), size) }
}

fn run_camera(rx_pin: u8, tx_pin: u8, size: FrameSize) {
    if ax_framebuffer_info().is_err() {
        println!("tof: display framebuffer unavailable");
        return;
    }
    let Some(mut preview) = PreviewDisplay::try_acquire() else {
        println!("tof: display is already in use (stop 'camera' with 'camera stop')");
        return;
    };

    let periph = unsafe { Peripherals::new(esp32p4_mmio) };
    preview.pause_console();
    let mut stats = Stats::new("Initializing A010...");
    if draw_screen(&[], 0, 0, &stats).is_err() {
        println!("tof: failed to draw the preview window");
        return;
    }

    periph.uart2_init(tx_pin, rx_pin, INITIAL_BAUD);
    if !send_command(&periph, b"AT+BAUD=3\r") {
        println!("tof: failed to send AT+BAUD=3");
        return;
    }
    thread::sleep(Duration::from_millis(200));
    periph.uart2_set_baudrate(STREAM_BAUD);
    for command in [
        b"AT+ISP=1\r".as_slice(),
        b"AT+UNIT=10\r".as_slice(),
        // UART-only output avoids unnecessary LCD/USB mux work.
        b"AT+DISP=4\r".as_slice(),
        match size {
            // Keep raw 8-bit frames within the 230400-baud payload budget.
            FrameSize::Binn4 => b"AT+FPS=19\r".as_slice(),
            FrameSize::Binn2 => b"AT+FPS=8\r".as_slice(),
            FrameSize::Binn1 => b"AT+FPS=2\r".as_slice(),
        },
        match size {
            FrameSize::Binn1 => b"AT+BINN=1\r".as_slice(),
            FrameSize::Binn2 => b"AT+BINN=2\r".as_slice(),
            FrameSize::Binn4 => b"AT+BINN=4\r".as_slice(),
        },
    ] {
        if !send_command(&periph, command) {
            println!("tof: failed to configure A010");
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    // `AT+ISP=1` schedules ISP startup; the manual specifies a 1-2 second delay.
    thread::sleep(Duration::from_millis(1200));

    let mut parser = A010Parser::new(Some(size));
    let mut uart_buf = [0u8; 1024];
    let mut last_pixels = Vec::new();
    let mut last_rows = 0usize;
    let mut last_cols = 0usize;
    let mut input_buf = [0u8; 16];
    let mut last_stats = Instant::now();
    let mut frames_since_report = 0u32;
    stats.status = "Waiting for frames...";

    loop {
        if quit_requested(&mut input_buf) {
            break;
        }

        let read = periph.uart2_read_bytes(&mut uart_buf);
        if read > 0 {
            for frame in parser.push(&uart_buf[..read]) {
                stats.frames += 1;
                stats.min_value = stats
                    .min_value
                    .min(frame.pixels.iter().copied().min().unwrap_or(u8::MAX));
                stats.status = if !frame.metadata_ok {
                    "A010 live (metadata warning)"
                } else if !frame.checksum_ok {
                    "A010 live (checksum warning)"
                } else {
                    "A010 live"
                };
                frames_since_report += 1;
                last_pixels.clone_from(&frame.pixels);
                last_rows = frame.rows;
                last_cols = frame.cols;
                if draw_screen(&last_pixels, last_rows, last_cols, &stats).is_err() {
                    stats.status = "Framebuffer update failed";
                }
            }
        }

        if last_stats.elapsed() >= Duration::from_secs(1) {
            stats.fps = frames_since_report;
            frames_since_report = 0;
            last_stats = Instant::now();
            let _ = draw_screen(&last_pixels, last_rows, last_cols, &stats);
        }
        thread::sleep(Duration::from_millis(1));
    }

    let _ = send_command(&periph, b"AT+DISP=0\r");
    periph.uart2_flush();
    drop(preview);
    println!(
        "tof: stopped (frames={}, bad_frames={}, resyncs={})",
        stats.frames, parser.bad_frames, parser.resyncs
    );
}

fn run_demo(size: FrameSize) {
    if ax_framebuffer_info().is_err() {
        println!("tof: display framebuffer unavailable");
        return;
    }
    let Some(mut preview) = PreviewDisplay::try_acquire() else {
        println!("tof: display is already in use (stop 'camera' with 'camera stop')");
        return;
    };

    preview.pause_console();
    let (rows, cols) = size.dimensions();
    let mut stats = Stats::new("Demo");
    let start = Instant::now();
    let mut input_buf = [0u8; 16];
    let mut frame = 0u32;
    loop {
        if quit_requested(&mut input_buf) {
            break;
        }
        let mut pixels = vec![0u8; rows * cols];
        for y in 0..rows {
            for x in 0..cols {
                let dx = x as i32 - cols as i32 / 2;
                let dy = y as i32 - rows as i32 / 2;
                let radial = ((dx * dx + dy * dy) as u32).min(4096) as u8;
                pixels[y * cols + x] = ((frame as u8).wrapping_add(radial / 2)) % 255;
            }
        }
        stats.frames += 1;
        stats.min_value = pixels.iter().copied().min().unwrap_or(0);
        stats.fps =
            ((stats.frames as f32 / start.elapsed().as_secs_f32().max(0.001)) as u32).min(999);
        if draw_screen(&pixels, rows, cols, &stats).is_err() {
            break;
        }
        frame = frame.wrapping_add(3);
        thread::sleep(Duration::from_millis(50));
    }
    drop(preview);
    println!("tof: demo stopped");
}

fn send_command(periph: &Peripherals, command: &[u8]) -> bool {
    periph.uart2_write_bytes(command);
    periph.uart2_flush();
    true
}

fn quit_requested(input_buf: &mut [u8; 16]) -> bool {
    let stdin = io::stdin();
    let mut lock = stdin.lock();
    let Ok(count) = lock.read(input_buf) else {
        return false;
    };
    input_buf[..count]
        .iter()
        .any(|&byte| matches!(byte, b'q' | b'Q' | 0x03 | 0x1b))
}

fn draw_screen(pixels: &[u8], rows: usize, cols: usize, stats: &Stats) -> Result<(), ()> {
    // SAFETY: `ax_with_framebuffer` serializes exclusive CPU access under the GPU lock.
    unsafe {
        ax_with_framebuffer(&mut |fb, info| {
            let width = info.width as usize;
            let height = info.height as usize;
            let mut canvas = FbCanvas { fb, info };
            canvas.fill_rect(0, 0, width, height, COL_DESKTOP);
            canvas.fill_rect(0, 0, width, TOP_BAR_H, COL_TITLE_BG);

            let min_mm = u32::from(stats.min_value) * 10;
            let status = format!(
                "MaixSense A010 | {}x{} | {} FPS | Min: {}mm | {} | [q] Quit",
                if rows == 0 { 0 } else { rows },
                if cols == 0 { 0 } else { cols },
                stats.fps,
                min_mm,
                stats.status
            );
            canvas.draw_text(
                8,
                (TOP_BAR_H.saturating_sub(8)) / 2,
                &status,
                TextStyle {
                    fg: COL_TITLE_FG,
                    bg: COL_TITLE_BG,
                    max_x: width.saturating_sub(8),
                },
            );

            let image_x = width.saturating_sub(IMAGE_PX) / 2;
            let image_y = TOP_BAR_H + 4;
            canvas.fill_rect(image_x, image_y, IMAGE_PX, IMAGE_PX, COL_VIEW_BG);

            if rows > 0 && cols > 0 && pixels.len() >= rows * cols {
                let block_w = IMAGE_PX / cols;
                let block_h = IMAGE_PX / rows;
                for y in 0..rows {
                    for x in 0..cols {
                        let value = pixels[y * cols + x];
                        canvas.fill_rect(
                            image_x + x * block_w,
                            image_y + y * block_h,
                            block_w,
                            block_h,
                            depth_color(value),
                        );
                    }
                }
            }

            let bar_y = height.saturating_sub(COLORBAR_H);
            let bar_h = 18usize;
            for x in 0..IMAGE_PX {
                let value = ((x * 255) / IMAGE_PX.saturating_sub(1).max(1)) as u8;
                canvas.fill_rect(image_x + x, bar_y + 4, 1, bar_h, depth_color(value));
            }
            canvas.draw_text(
                image_x,
                bar_y + 28,
                "0mm",
                TextStyle {
                    fg: COL_STATUS_FG,
                    bg: COL_STATUS_BG,
                    max_x: image_x + IMAGE_PX / 2,
                },
            );
            canvas.draw_text(
                image_x + IMAGE_PX / 2,
                bar_y + 28,
                "2550mm",
                TextStyle {
                    fg: COL_STATUS_FG,
                    bg: COL_STATUS_BG,
                    max_x: image_x + IMAGE_PX,
                },
            );
        })
    }
    .map_err(|_| ())?;
    ax_framebuffer_flush().map_err(|_| ())
}

#[cfg(test)]
mod protection_tests {
    use super::{FrameSize, parse_run_args};

    #[test]
    fn uart_arguments_require_distinct_unreserved_gpio() {
        assert_eq!(
            parse_run_args("53", Some("54"), Some("2")),
            Ok((53, 54, FrameSize::Binn2))
        );
        for (rx, tx) in [("9", "54"), ("53", "51"), ("27", "54"), ("53", "46")] {
            let error = parse_run_args(rx, Some(tx), None).unwrap_err();
            assert!(error.contains("reserved"), "{error}");
        }
        assert!(parse_run_args("53", Some("53"), None).is_err());
        assert!(parse_run_args("53", Some("55"), None).is_err());
    }
}
