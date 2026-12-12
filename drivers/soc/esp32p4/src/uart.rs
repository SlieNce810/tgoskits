//! Direct MMIO UART2 driver for ESP32-P4.
//!
//! UART2 is kept independent from the UART0 console. The driver configures the
//! HP UART from the 40 MHz XTAL source and uses GPIO Matrix routing so the A010
//! camera can be wired to arbitrary HP GPIO pins.

use crate::{Peripherals, lock::IrqSpinLock, regs};

/// ESP32-P4 external crystal frequency used as the UART2 source clock.
pub const UART2_XTAL_HZ: u32 = 40_000_000;

static UART2_LOCK: IrqSpinLock = IrqSpinLock::new();

impl Peripherals {
    /// Initializes UART2 as 8N1 and routes `UART2_TXD`/`UART2_RXD` to the pins.
    pub fn uart2_init(&self, tx_pin: u8, rx_pin: u8, baud: u32) {
        self.enable_uart2_clock();
        self.configure_uart2_frame();
        self.gpio_configure_signal_output(tx_pin, regs::GPIO_SIG_UART2_TXD_OUT_IDX, true);
        self.gpio_route_input(rx_pin, regs::GPIO_SIG_UART2_RXD_IN_IDX, true);
        self.uart2_set_baudrate(baud);
    }

    /// Changes UART2 baud rate after draining TX and discarding stale RX bytes.
    pub fn uart2_set_baudrate(&self, baud: u32) {
        let _guard = UART2_LOCK.lock();
        self.uart2_flush_locked();
        self.uart2_set_baudrate_locked(baud);
        self.uart2_clear_rx_locked();
    }

    /// Writes bytes to UART2, blocking only while the TX FIFO is full.
    pub fn uart2_write_bytes(&self, bytes: &[u8]) {
        let _guard = UART2_LOCK.lock();
        let uart = self.window(regs::UART2_BASE, regs::UART2_SIZE);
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

    /// Drains all bytes currently available in UART2 RX FIFO without blocking.
    pub fn uart2_read_bytes(&self, out: &mut [u8]) -> usize {
        let _guard = UART2_LOCK.lock();
        let uart = self.window(regs::UART2_BASE, regs::UART2_SIZE);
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

    /// Waits until all queued UART2 TX bytes have left the FIFO.
    pub fn uart2_flush(&self) {
        let _guard = UART2_LOCK.lock();
        self.uart2_flush_locked();
    }

    fn enable_uart2_clock(&self) {
        let _guard = UART2_LOCK.lock();
        let clkrst = self.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);

        let ctrl1 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET)
            | regs::HP_SYS_CLKRST_UART2_SYS_CLK_EN;
        clkrst.write(regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET, ctrl1);

        let ctrl2 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_SOC_CLK_CTRL2_OFFSET)
            | regs::HP_SYS_CLKRST_UART2_APB_CLK_EN;
        clkrst.write(regs::HP_SYS_CLKRST_SOC_CLK_CTRL2_OFFSET, ctrl2);

        // Pulse the APB reset bit as ESP-IDF's UART low-level driver does.
        let rst = clkrst.read::<u32>(regs::HP_SYS_CLKRST_HP_RST_EN1_OFFSET)
            | regs::HP_SYS_CLKRST_RST_EN_UART2_APB;
        clkrst.write(regs::HP_SYS_CLKRST_HP_RST_EN1_OFFSET, rst);
        let rst = clkrst.read::<u32>(regs::HP_SYS_CLKRST_HP_RST_EN1_OFFSET)
            & !regs::HP_SYS_CLKRST_RST_EN_UART2_APB;
        clkrst.write(regs::HP_SYS_CLKRST_HP_RST_EN1_OFFSET, rst);

        // Select XTAL and enable the UART2 serial clock.
        let ctrl112 = (clkrst.read::<u32>(regs::HP_SYS_CLKRST_PERI_CLK_CTRL112_OFFSET)
            & !regs::HP_SYS_CLKRST_UART2_CLK_SRC_SEL_MASK)
            | regs::HP_SYS_CLKRST_UART2_CLK_EN;
        clkrst.write(regs::HP_SYS_CLKRST_PERI_CLK_CTRL112_OFFSET, ctrl112);

        let uart = self.window(regs::UART2_BASE, regs::UART2_SIZE);
        let clk_conf = uart.read::<u32>(regs::UART_CLK_CONF_OFFSET)
            | regs::UART_TX_SCLK_EN
            | regs::UART_RX_SCLK_EN;
        uart.write(regs::UART_CLK_CONF_OFFSET, clk_conf);
        self.uart2_update_locked(&uart);
    }

    fn configure_uart2_frame(&self) {
        let _guard = UART2_LOCK.lock();
        let uart = self.window(regs::UART2_BASE, regs::UART2_SIZE);
        uart.write(regs::UART_CONF0_SYNC_OFFSET, regs::UART_CONF0_8N1);
        let conf1 = (uart.read::<u32>(regs::UART_CONF1_OFFSET)
            & !(regs::UART_RXFIFO_FULL_THRHD_MASK
                | (regs::UART_TXFIFO_EMPTY_THRHD_MASK << regs::UART_TXFIFO_EMPTY_THRHD_SHIFT)))
            | 1u32;
        uart.write(regs::UART_CONF1_OFFSET, conf1);
        self.uart2_update_locked(&uart);
        self.uart2_clear_rx_locked();
    }

    fn uart2_set_baudrate_locked(&self, baud: u32) {
        if baud == 0 {
            return;
        }

        let max_div = u64::from(regs::UART_CLKDIV_MASK);
        let sclk_div = ((u64::from(UART2_XTAL_HZ) + max_div * u64::from(baud) - 1)
            / (max_div * u64::from(baud)))
        .max(1);
        if sclk_div > 256 {
            return;
        }

        let fixed_div = (u64::from(UART2_XTAL_HZ) << 4) / (u64::from(baud) * sclk_div);
        let integer = (fixed_div >> 4) as u32;
        if integer > regs::UART_CLKDIV_MASK {
            return;
        }

        let uart = self.window(regs::UART2_BASE, regs::UART2_SIZE);
        let clkdiv = (integer & regs::UART_CLKDIV_MASK)
            | (((fixed_div as u32) & 0xf) << regs::UART_CLKDIV_FRAG_SHIFT);
        uart.write(regs::UART_CLKDIV_SYNC_OFFSET, clkdiv);

        let clkrst = self.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        let ctrl113 = (clkrst.read::<u32>(regs::HP_SYS_CLKRST_PERI_CLK_CTRL113_OFFSET)
            & !regs::HP_SYS_CLKRST_UART2_SCLK_DIV_NUM_MASK)
            | ((sclk_div as u32 - 1) & regs::HP_SYS_CLKRST_UART2_SCLK_DIV_NUM_MASK);
        clkrst.write(regs::HP_SYS_CLKRST_PERI_CLK_CTRL113_OFFSET, ctrl113);
        self.uart2_update_locked(&uart);
    }

    fn uart2_flush_locked(&self) {
        let uart = self.window(regs::UART2_BASE, regs::UART2_SIZE);
        while ((uart.read::<u32>(regs::UART_STATUS_OFFSET) >> regs::UART_TXFIFO_CNT_SHIFT)
            & regs::UART_TXFIFO_CNT_MASK)
            != 0
        {
            core::hint::spin_loop();
        }
    }

    fn uart2_clear_rx_locked(&self) {
        let uart = self.window(regs::UART2_BASE, regs::UART2_SIZE);
        while (uart.read::<u32>(regs::UART_STATUS_OFFSET) & regs::UART_RXFIFO_CNT_MASK) != 0 {
            let _ = uart.read::<u32>(regs::UART_FIFO_OFFSET);
        }
        uart.write(regs::UART_INT_CLR_OFFSET, regs::UART_INT_ALL_MASK);
    }

    fn uart2_update_locked(&self, uart: &mmio_api::MmioRaw) {
        uart.write(regs::UART_REG_UPDATE_OFFSET, regs::UART_REG_UPDATE);
        while (uart.read::<u32>(regs::UART_REG_UPDATE_OFFSET) & regs::UART_REG_UPDATE) != 0 {
            core::hint::spin_loop();
        }
    }
}
