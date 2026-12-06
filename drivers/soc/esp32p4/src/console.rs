//! Direct MMIO UART0 console polling for ESP32-P4.
//!
//! The ESP-IDF second-stage bootloader initializes UART0 (115200 8N1) before
//! jumping to the application image. Accessing UART0 registers directly avoids
//! silicon-revision-specific ROM function addresses.

use crate::{Peripherals, lock::IrqSpinLock, regs};

/// Core-local CLIC vector routed to UART0 (`INTMTX_SRC_UART0 = 31`).
pub const UART0_VECTOR: usize = 20;

const UART_RX_IRQ_MASK: u32 = regs::UART_RXFIFO_FULL_INT
    | regs::UART_PARITY_ERR_INT
    | regs::UART_FRM_ERR_INT
    | regs::UART_RXFIFO_OVF_INT;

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
    ///
    /// Once the RX FIFO drains to zero, clears the sticky `RXFIFO_FULL` raw
    /// interrupt bit so the level-triggered CLIC line de-asserts cleanly.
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
        if count > 0
            && (uart.read::<u32>(regs::UART_STATUS_OFFSET) & regs::UART_RXFIFO_CNT_MASK) == 0
        {
            uart.write(regs::UART_INT_CLR_OFFSET, regs::UART_RXFIFO_FULL_INT);
        }
        count
    }

    /// Initializes UART0 RX interrupt threshold and routes `INTMTX_SRC_UART0`
    /// onto `core_id`'s local CLIC vector (masked until explicitly enabled).
    #[cfg(target_arch = "riscv32")]
    pub fn init_console_irq(&self, core_id: usize) {
        let uart = self.window(regs::UART0_BASE, regs::UART0_SIZE);
        uart.write(regs::UART_INT_ENA_OFFSET, 0u32);
        // Drain any framing-glitch bytes latched in RX FIFO during reset / baud transition.
        while (uart.read::<u32>(regs::UART_STATUS_OFFSET) & regs::UART_RXFIFO_CNT_MASK) != 0 {
            let _ = uart.read::<u32>(regs::UART_FIFO_OFFSET);
        }
        uart.write(regs::UART_INT_CLR_OFFSET, regs::UART_INT_ALL_MASK);
        // Trigger `RXFIFO_FULL` as soon as 1 byte is received for low-latency input.
        let conf1 =
            (uart.read::<u32>(regs::UART_CONF1_OFFSET) & !regs::UART_RXFIFO_FULL_THRHD_MASK) | 1u32;
        uart.write(regs::UART_CONF1_OFFSET, conf1);
        self.route_intmtx(core_id, regs::INTMTX_SRC_UART0, UART0_VECTOR);
        self.configure_local_clic_level(UART0_VECTOR, false);
    }

    /// Prepares a secondary core's local CLIC vector for UART0 without claiming
    /// the INTMTX route away from the current owner core.
    #[cfg(target_arch = "riscv32")]
    pub fn init_secondary_console_irq(&self, core_id: usize) {
        self.route_intmtx(core_id, regs::INTMTX_SRC_UART0, 0);
        self.configure_local_clic_level(UART0_VECTOR, false);
    }

    /// Routes `INTMTX_SRC_UART0` exclusively to `target_core` among `0..max_cpus`.
    #[cfg(target_arch = "riscv32")]
    pub fn route_console_irq_to_core(&self, target_core: usize, max_cpus: usize) {
        for cpu in 0..max_cpus {
            let vector = if cpu == target_core { UART0_VECTOR } else { 0 };
            self.route_intmtx(cpu, regs::INTMTX_SRC_UART0, vector);
        }
    }

    /// Masks or unmasks the device-side UART0 RX interrupt sources.
    pub fn set_console_input_irq_enabled(&self, enabled: bool) {
        let uart = self.window(regs::UART0_BASE, regs::UART0_SIZE);
        let cur = uart.read::<u32>(regs::UART_INT_ENA_OFFSET);
        if enabled {
            uart.write(
                regs::UART_INT_CLR_OFFSET,
                regs::UART_PARITY_ERR_INT | regs::UART_FRM_ERR_INT | regs::UART_RXFIFO_OVF_INT,
            );
            uart.write(regs::UART_INT_ENA_OFFSET, cur | UART_RX_IRQ_MASK);
        } else {
            uart.write(regs::UART_INT_ENA_OFFSET, cur & !UART_RX_IRQ_MASK);
        }
    }

    /// Masks or unmasks the local CLIC line for UART0 on the calling core.
    #[cfg(target_arch = "riscv32")]
    pub fn set_console_clic_irq_enabled(&self, enabled: bool) {
        self.set_local_clic_enable(UART0_VECTOR, enabled);
    }

    /// Reads and acknowledges pending UART0 RX interrupt status bits.
    pub fn handle_console_irq(&self) -> u32 {
        let uart = self.window(regs::UART0_BASE, regs::UART0_SIZE);
        let status = uart.read::<u32>(regs::UART_INT_ST_OFFSET) & UART_RX_IRQ_MASK;
        if status != 0 {
            uart.write(regs::UART_INT_CLR_OFFSET, status);
        }
        status
    }
}
