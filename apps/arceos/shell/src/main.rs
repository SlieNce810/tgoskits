#[cfg(any(feature = "arceos", feature = "arceos-nommu"))]
use ax_std as _;

#[cfg(any(feature = "esp32p4-camera", feature = "esp32p4-tof"))]
mod camera;
mod cmd;
#[cfg(feature = "esp32p4-tof")]
mod tof;
#[cfg(feature = "esp32p4-tof")]
mod tof_a010;
#[cfg(feature = "esp32p4-dwc2")]
mod usb_kbd;

use std::io::prelude::*;

const LF: u8 = b'\n';
const CR: u8 = b'\r';
const DL: u8 = b'\x7f';
const BS: u8 = b'\x08';
const SPACE: u8 = b' ';

const MAX_CMD_LEN: usize = 256;

fn path_to_str(path: &impl AsRef<std::ffi::OsStr>) -> &str {
    path.as_ref().to_str().unwrap()
}

fn print_prompt() {
    print!(
        "arceos:{}$ ",
        path_to_str(&std::env::current_dir().unwrap())
    );
    std::io::stdout().flush().unwrap();
}

fn main() {
    #[cfg(feature = "esp32p4-dsi")]
    let _ = ax_std::os::arceos::api::stdio::ax_console_enable_fb_mirror(
        "ArceOS Shell  |  ESP32-P4  480x854",
    );
    #[cfg(feature = "esp32p4-dwc2")]
    usb_kbd::spawn();

    let mut stdin = std::io::stdin();
    let mut stdout = std::io::stdout();

    let mut buf = [0; MAX_CMD_LEN];
    let mut cursor = 0;
    cmd::run_cmd("help".as_bytes());
    print_prompt();

    loop {
        if stdin.read(&mut buf[cursor..cursor + 1]).ok() != Some(1) {
            continue;
        }
        if buf[cursor] == b'\x1b' {
            buf[cursor] = b'^';
        }
        match buf[cursor] {
            CR | LF => {
                println!();
                if cursor > 0 {
                    cmd::run_cmd(&buf[..cursor]);
                    cursor = 0;
                }
                print_prompt();
            }
            BS | DL => {
                if cursor > 0 {
                    stdout.write_all(&[BS, SPACE, BS]).unwrap();
                    stdout.flush().unwrap();
                    cursor -= 1;
                }
            }
            0..=31 => {}
            c => {
                if cursor < MAX_CMD_LEN - 1 {
                    stdout.write_all(&[c]).unwrap();
                    stdout.flush().unwrap();
                    cursor += 1;
                }
            }
        }
    }
}
