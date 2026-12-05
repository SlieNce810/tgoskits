//! ESP32-P4 dual-core HP Core SMP startup and IPI adapter.

pub use esp32p4_peripherals::smp::{IPI_VECTOR, current_core_id};

use super::SOC;

pub fn init_local_ipi(core_id: usize) {
    SOC.init_local_ipi(core_id);
}

pub fn set_ipi_enabled(enabled: bool) {
    SOC.set_ipi_enabled(enabled);
}

pub fn send_ipi(target_core: usize) {
    SOC.send_ipi(target_core);
}

pub fn clear_ipi(core_id: usize) {
    SOC.clear_ipi(core_id);
}

pub fn boot_core1(entry_addr: usize) {
    SOC.boot_core1(entry_addr);
}

pub fn clear_core1_boot_addr() {
    SOC.clear_core1_boot_addr();
}
