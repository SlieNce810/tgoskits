use core::ptr::NonNull;

use esp32p4_peripherals::Peripherals;
use mmio_api::MmioRaw;
// Link the RV32 machine-mode entry selected by the board linker script.
use someboot as _;

pub mod cache;
pub mod console;
mod mem;
pub mod smp;
pub mod timer;

pub use esp32p4_peripherals::MMIO_RANGES;
pub use mem::{ram, reserved_ram};

// SAFETY: This ESP-IDF image runs in machine mode with identity-mapped ESP32-P4
// device windows. It owns the early timer, watchdogs, and UART0 console.
const SOC: Peripherals = unsafe { Peripherals::new(registers) };

fn registers(base: usize, size: usize) -> MmioRaw {
    // SAFETY: Only the ESP32-P4 peripheral driver calls this provider with
    // aligned hardware register windows that remain mapped until reset.
    unsafe { MmioRaw::new(base.into(), NonNull::new(base as *mut u8).unwrap(), size) }
}

/// Disables boot-active watchdogs immediately during early boot before the
/// runtime takes longer than the bootloader's flashboot watchdog window.
pub fn early_disable_watchdogs() {
    SOC.finish_boot_watchdog();
}

/// Completes static device initialization after allocator bring-up.
pub fn post_paging() {
    rdrive::init(rdrive::Platform::Static).expect("initialize static platform devices");
    SOC.finish_boot_watchdog();
}

/// Board name selected by the firmware build preset.
pub fn model() -> &'static str {
    option_env!("AX_BOARD_MODEL").unwrap_or("ESP32-P4")
}

/// Resets the chip via the hardware `LP_WDT` full-system reset mechanism.
pub fn reset() -> ! {
    SOC.trigger_system_reset()
}
