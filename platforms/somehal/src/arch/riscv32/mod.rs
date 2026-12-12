use core::ptr::NonNull;

use esp32p4_peripherals::Peripherals;
use mmio_api::MmioRaw;
// Link the RV32 machine-mode entry selected by the board linker script.
use someboot as _;

pub mod cache;
pub mod console;
mod mem;
pub mod sdmmc;
pub mod smp;
pub mod timer;
pub mod usb_otg;

pub use esp32p4_peripherals::MMIO_RANGES;
pub use mem::{psram_info, ram, reserved_ram};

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

/// Enables the primary HP core's branch predictor and PMA invalid-region
/// protection, and upscales the HP core clock from the bootloader handover
/// frequency (100 MHz) to full CPLL speed (400 MHz on rev3+).
pub fn early_cpu_and_clock_init() {
    esp32p4_peripherals::cpu_protect::enable_branch_predictor();
    esp32p4_peripherals::cpu_protect::configure_pma_invalid_regions();
    let _ = SOC.boost_cpu_clock();
}

/// Initializes and maps external PSRAM when enabled by the selected board preset.
///
/// Called after the boot console and CLIC trap vector are ready, before the
/// runtime queries physical memory ranges.
pub fn early_psram_init() {
    mem::init_psram(&SOC);
}

/// Enables the secondary HP core's branch predictor and PMA invalid-region
/// protection before entering the secondary runtime path.
pub fn early_secondary_cpu_init() {
    esp32p4_peripherals::cpu_protect::enable_branch_predictor();
    esp32p4_peripherals::cpu_protect::configure_pma_invalid_regions();
}

/// Returns the silicon wafer revision decoded from eFuse.
pub fn chip_revision() -> esp32p4_peripherals::clk::ChipRevision {
    SOC.chip_revision()
}

/// Measures actual HP-core frequency in MHz against the 16 MHz SYSTIMER.
pub fn measure_cpu_freq_mhz() -> u32 {
    SOC.measure_cpu_freq_mhz()
}

/// Arms `ASSIST_DEBUG` hardware stack-pointer bounds monitoring for `core_id`.
pub fn enable_stack_guard(core_id: usize, sp_min: usize, sp_max: usize, enable_irq: bool) {
    SOC.enable_stack_guard(core_id, sp_min, sp_max, enable_irq);
}

/// Disables `ASSIST_DEBUG` hardware stack-pointer monitoring for `core_id`.
pub fn disable_stack_guard(core_id: usize) {
    SOC.disable_stack_guard(core_id);
}

/// Reads the raw `ASSIST_DEBUG` stack-spill status bits for `core_id`.
pub fn stack_guard_raw_status(core_id: usize) -> u32 {
    SOC.stack_guard_raw_status(core_id)
}

/// Reads the offending PC latched by `ASSIST_DEBUG` for `core_id`.
pub fn stack_guard_pc(core_id: usize) -> u32 {
    SOC.stack_guard_pc(core_id)
}

/// Clears latched `ASSIST_DEBUG` stack-spill flags for `core_id`.
pub fn clear_stack_guard_irq(core_id: usize) {
    SOC.clear_stack_guard_irq(core_id);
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
