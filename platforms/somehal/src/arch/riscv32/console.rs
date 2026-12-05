//! Direct MMIO UART0 console for ESP32-P4 machine-mode boot.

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

/// Flushes any final console state before power-off.
pub fn finish() {}
