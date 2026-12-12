mod mem;
mod task;

cfg_fs! {
    mod fs;
    pub use fs::*;
}

cfg_net! {
    mod net;
    pub use net::*;
}

cfg_display! {
    mod display;
    mod fbterm;
    pub use display::*;
}

mod stdio {
    use core::{
        fmt::{self, Write},
        sync::atomic::{AtomicBool, Ordering},
    };

    static LAST_WAS_CR: AtomicBool = AtomicBool::new(false);

    fn runtime_input() -> ax_runtime::RuntimeResult<&'static ax_runtime::console::TaskConsoleInput>
    {
        static INPUT: ax_lazyinit::OnceLock<ax_runtime::console::TaskConsoleInput> =
            ax_lazyinit::OnceLock::new();
        INPUT.get_or_try_init(ax_runtime::console::take_input)
    }

    pub fn ax_console_read_bytes(buf: &mut [u8]) -> crate::ApiResult<usize> {
        let input = runtime_input()?;
        let mut read = 0;
        let mut items = [ax_runtime::console::RxItem::default(); 64];
        while read < buf.len() {
            let limit = items.len().min(buf.len() - read);
            let count = input.try_read(&mut items[..limit]);
            if count == 0 {
                break;
            }
            for item in &items[..count] {
                if let ax_runtime::console::RxItem::Byte { byte, .. } = *item {
                    if byte == b'\r' {
                        LAST_WAS_CR.store(true, Ordering::Release);
                        buf[read] = b'\n';
                        read += 1;
                    } else if byte == b'\n' && LAST_WAS_CR.swap(false, Ordering::AcqRel) {
                        continue;
                    } else {
                        LAST_WAS_CR.store(false, Ordering::Release);
                        buf[read] = byte;
                        read += 1;
                    }
                }
            }
        }
        Ok(read)
    }

    pub fn ax_console_write_bytes(buf: &[u8]) -> crate::ApiResult<usize> {
        let output = ax_runtime::console::output()?;
        let written = output.write_text_all(buf)?;
        #[cfg(feature = "display")]
        super::fbterm::write_bytes(&buf[..written]);
        Ok(written)
    }

    pub fn ax_console_write_fmt(args: fmt::Arguments) -> fmt::Result {
        #[cfg(feature = "display")]
        if super::fbterm::is_enabled() {
            let mut s = alloc::string::String::new();
            let _ = fmt::Write::write_fmt(&mut s, args);
            super::fbterm::write_bytes(s.as_bytes());
        }
        ax_runtime::console::output()
            .map_err(|_| fmt::Error)?
            .write_fmt(args)
    }

    /// Enables mirroring console output to the boot framebuffer terminal window.
    #[cfg(feature = "display")]
    pub fn ax_console_enable_fb_mirror(title: &str) -> bool {
        super::fbterm::enable(title)
    }

    /// Returns `false` when display support is not compiled in.
    #[cfg(not(feature = "display"))]
    pub fn ax_console_enable_fb_mirror(_title: &str) -> bool {
        false
    }

    /// Pauses or resumes framebuffer console redraws while keeping text history.
    #[cfg(feature = "display")]
    pub fn ax_console_set_fb_mirror_paused(paused: bool) {
        super::fbterm::set_paused(paused);
    }

    /// No-op when display support is not compiled in.
    #[cfg(not(feature = "display"))]
    pub fn ax_console_set_fb_mirror_paused(_paused: bool) {}

    /// Injects bytes from an external input device (e.g. USB keyboard) into console stdin.
    pub fn ax_console_inject_input_bytes(bytes: &[u8]) {
        ax_runtime::console::inject_input_bytes(bytes);
    }

    pub fn ax_console_wait_readable() -> crate::ApiResult {
        runtime_input()?.wait_readable()?;
        Ok(())
    }

    pub fn ax_console_flush() -> crate::ApiResult {
        ax_runtime::console::output()?.drain()?;
        Ok(())
    }
}

mod sys {
    pub use ax_hal::cpu_num as ax_get_cpu_num;
    pub use ax_runtime::terminate as ax_terminate;
}

mod time {
    pub use ax_hal::time::{
        TimeValue as AxTimeValue, monotonic_time as ax_monotonic_time, wall_time as ax_wall_time,
    };
}

pub use ax_io::PollState as AxPollState;
pub use ax_runtime::terminate as ax_terminate;

pub use self::{mem::*, stdio::*, sys::*, task::*, time::*};
