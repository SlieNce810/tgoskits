#![no_std]

//! ESP32-P4 HP-core peripherals for machine-mode boot under an ESP-IDF loader.

use mmio_api::MmioRaw;

pub mod cache;
#[cfg(target_arch = "riscv32")]
pub mod clic;
pub mod clk;
pub mod console;
#[cfg(any(target_arch = "riscv32", test))]
mod counter;
pub mod cpu_protect;
pub mod gc4023;
pub mod gpio;
mod lock;
pub mod lp_i2c;
pub mod mipi_csi;
pub mod mipi_dsi;
pub mod psram;
pub mod regs;
pub mod sdmmc;
#[cfg(target_arch = "riscv32")]
pub mod smp;
#[cfg(target_arch = "riscv32")]
pub mod timer;
pub mod uart;
pub mod usb_otg;
pub mod wdt;

/// Access to ESP32-P4 peripheral windows supplied by the kernel or bootloader.
pub struct Peripherals {
    registers: fn(usize, usize) -> MmioRaw,
}

impl Peripherals {
    /// Binds the peripheral driver to a platform's MMIO address space.
    ///
    /// # Safety
    /// For every requested window the provider must return the aligned, live
    /// ESP32-P4 device mapping for that physical address and size. The boot
    /// owner must serialize configuration with other users of the same hardware.
    pub const unsafe fn new(registers: fn(usize, usize) -> MmioRaw) -> Self {
        Self { registers }
    }

    pub(crate) fn window(&self, base: usize, size: usize) -> MmioRaw {
        (self.registers)(base, size)
    }
}

/// Physical MMIO windows used by early ESP32-P4 HP-core drivers.
pub const MMIO_RANGES: &[(usize, usize)] = &[
    (regs::CLIC_BASE, regs::CLIC_SIZE),
    (regs::ASSIST_DEBUG_BASE, regs::ASSIST_DEBUG_SIZE),
    (regs::CACHE_BASE, regs::CACHE_SIZE),
    (regs::USB2_OTG_BASE, regs::USB2_OTG_SIZE),
    (regs::USB_WRAP_BASE, regs::USB_WRAP_SIZE),
    (regs::DW_GDMA_BASE, regs::DW_GDMA_SIZE),
    (regs::SDMMC_BASE, regs::SDMMC_SIZE),
    (regs::PSRAM_MSPI0_BASE, regs::PSRAM_MSPI0_SIZE),
    (regs::PSRAM_MSPI1_BASE, regs::PSRAM_MSPI1_SIZE),
    (regs::USB_UTMI_PHY_BASE, regs::USB_UTMI_PHY_SIZE),
    (regs::DSI_HOST_BASE, regs::DSI_HOST_SIZE),
    (regs::DSI_BRG_BASE, regs::DSI_BRG_SIZE),
    (regs::CSI_HOST_BASE, regs::CSI_HOST_SIZE),
    (regs::CSI_BRG_BASE, regs::CSI_BRG_SIZE),
    (regs::ISP_BASE, regs::ISP_SIZE),
    (regs::LP_I2C_BASE, regs::LP_I2C_SIZE),
    (regs::LP_GPIO_BASE, regs::LP_GPIO_SIZE),
    (regs::LP_IOMUX_BASE, regs::LP_IOMUX_SIZE),
    (regs::TIMG0_BASE, regs::TIMG_SIZE),
    (regs::TIMG1_BASE, regs::TIMG_SIZE),
    (regs::UART0_BASE, regs::UART0_SIZE),
    (regs::UART2_BASE, regs::UART2_SIZE),
    (regs::USB_SERIAL_JTAG_BASE, regs::USB_SERIAL_JTAG_SIZE),
    (regs::INTMTX_CORE0_BASE, regs::INTMTX_SIZE),
    (regs::INTMTX_CORE1_BASE, regs::INTMTX_SIZE),
    (regs::GPIO_BASE, regs::GPIO_SIZE),
    (regs::IO_MUX_BASE, regs::IO_MUX_SIZE),
    (regs::IOMUX_MSPI_PIN_BASE, regs::IOMUX_MSPI_PIN_SIZE),
    (regs::SYSTIMER_BASE, regs::SYSTIMER_SIZE),
    (regs::HP_SYS_BASE, regs::HP_SYS_SIZE),
    (regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE),
    (regs::LP_SYS_BASE, regs::LP_SYS_SIZE),
    (regs::LP_CLKRST_BASE, regs::LP_CLKRST_SIZE),
    (regs::PMU_BASE, regs::PMU_SIZE),
    (regs::LP_WDT_BASE, regs::LP_WDT_SIZE),
    (regs::LPPERI_BASE, regs::LPPERI_SIZE),
    (regs::I2C_ANA_MST_BASE, regs::I2C_ANA_MST_SIZE),
    (regs::EFUSE_BASE, regs::EFUSE_SIZE),
];
