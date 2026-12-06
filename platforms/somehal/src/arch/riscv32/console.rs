//! Direct MMIO UART0 console for ESP32-P4 machine-mode boot.

pub use esp32p4_peripherals::{
    console::UART0_VECTOR,
    regs::{UART_FRM_ERR_INT, UART_PARITY_ERR_INT, UART_RXFIFO_FULL_INT, UART_RXFIFO_OVF_INT},
};

use super::SOC;

/// Initializes early boot console state.
///
/// # Safety
/// The boot owner must hold exclusive access to UART0 until runtime handoff.
pub unsafe fn init() {}

/// Writes bytes to UART0 via direct MMIO polling.
pub fn write_bytes(bytes: &[u8]) {
    SOC.console_write_bytes(bytes);
}

/// Reads any available bytes from UART0 RX FIFO without blocking.
pub fn read_bytes(bytes: &mut [u8]) -> usize {
    SOC.console_read_bytes(bytes)
}

/// Initializes UART0 RX interrupt threshold and primary-core CLIC routing.
pub fn init_irq(core_id: usize) {
    SOC.init_console_irq(core_id);
}

/// Prepares a secondary core's local CLIC line for UART0 without stealing routing.
pub fn init_secondary_irq(core_id: usize) {
    SOC.init_secondary_console_irq(core_id);
}

/// Routes UART0 INTMTX source exclusively to `target_core`.
pub fn route_irq_to_core(target_core: usize, max_cpus: usize) {
    SOC.route_console_irq_to_core(target_core, max_cpus);
}

/// Masks or unmasks the device-side UART0 RX interrupt sources.
pub fn set_input_irq_enabled(enabled: bool) {
    SOC.set_console_input_irq_enabled(enabled);
}

/// Masks or unmasks the local CLIC line for UART0 on the calling core.
pub fn set_clic_irq_enabled(enabled: bool) {
    SOC.set_console_clic_irq_enabled(enabled);
}

/// Reads and acknowledges pending UART0 RX interrupt status bits.
pub fn handle_irq() -> u32 {
    SOC.handle_console_irq()
}

/// Flushes any final console state before power-off.
pub fn finish() {
    SOC.console_flush();
}
