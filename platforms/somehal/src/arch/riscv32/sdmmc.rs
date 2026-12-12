//! Local CLIC interrupt for ESP32-P4 SDMMC.

pub use esp32p4_peripherals::sdmmc::SDMMC_VECTOR;

use super::SOC;

/// Routes SDMMC to the boot hart and leaves interrupt delivery masked.
pub fn init_irq(cpu_id: usize) {
    SOC.init_sdmmc_irq(cpu_id);
}

/// Masks or unmasks the SDMMC interrupt on its owning hart.
pub fn set_irq_enabled(enabled: bool) {
    SOC.set_local_clic_enable(SDMMC_VECTOR, enabled);
}
