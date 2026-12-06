//! Direct MMIO UART0 console polling for ESP32-P4.
//!
//! The ESP-IDF second-stage bootloader initializes UART0 (115200 8N1) before
//! jumping to the application image. Accessing UART0 registers directly avoids
//! silicon-revision-specific ROM function addresses.

use crate::{Peripherals, lock::IrqSpinLock, regs};

static UART_TX_LOCK: IrqSpinLock = IrqSpinLock::new();

impl Peripherals {
    /// Writes bytes to UART0, serialized across cores and local interrupts.
    pub fn console_write_bytes(&self, bytes: &[u8]) {
        let _guard = UART_TX_LOCK.lock();
        let uart = self.window(regs::UART0_BASE, regs::UART0_SIZE);
        for &byte in bytes {
            while ((uart.read::<u32>(regs::UART_STATUS_OFFSET) >> regs::UART_TXFIFO_CNT_SHIFT)
                & regs::UART_TXFIFO_CNT_MASK)
                >= regs::UART_TXFIFO_SAFE_LIMIT
            {
                core::hint::spin_loop();
            }
            uart.write(regs::UART_FIFO_OFFSET, u32::from(byte));
        }
    }

    /// Waits until all queued bytes have drained from the UART0 TX FIFO.
    pub fn console_flush(&self) {
        let _guard = UART_TX_LOCK.lock();
        let uart = self.window(regs::UART0_BASE, regs::UART0_SIZE);
        while ((uart.read::<u32>(regs::UART_STATUS_OFFSET) >> regs::UART_TXFIFO_CNT_SHIFT)
            & regs::UART_TXFIFO_CNT_MASK)
            != 0
        {
            core::hint::spin_loop();
        }
    }

    /// Reads any immediately available bytes from the UART0 RX FIFO without blocking.
    pub fn console_read_bytes(&self, out: &mut [u8]) -> usize {
        let uart = self.window(regs::UART0_BASE, regs::UART0_SIZE);
        let mut count = 0;
        while count < out.len() {
            let rx_cnt = uart.read::<u32>(regs::UART_STATUS_OFFSET) & regs::UART_RXFIFO_CNT_MASK;
            if rx_cnt == 0 {
                break;
            }
            out[count] = (uart.read::<u32>(regs::UART_FIFO_OFFSET) & 0xff) as u8;
            count += 1;
        }
        count
    }
}
