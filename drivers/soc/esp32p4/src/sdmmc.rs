//! ESP32-P4 SDMMC clock, ESPP4-A microSD slot, and interrupt routing.

use crate::{Peripherals, regs};

/// SDHOST controller input after the ESPP4-A host divider.
pub const SDMMC_CLOCK_HZ: u32 = 80_000_000;
/// Dedicated CLIC vector for the SDMMC controller.
pub const SDMMC_VECTOR: usize = 22;

const SDMMC_SYS_CLK_EN: u32 = 1 << 14;
const REF_160M_CLK_EN: u32 = 1;
const SDIO_HS_MODE: u32 = 1 << 22;
const SDIO_CLK_SOURCE_SEL: u32 = 1 << 23;
const SDIO_CLK_EN: u32 = 1 << 24;
const SDIO_CLK_CTRL_OFFSET: usize = 0x34;
const SDIO_CLK_UPDATE: u32 = 1 << 8;
const SDIO_CLK_EDGE_MASK: u32 = 0x0fff << 9;
const SDIO_CLK_PHASE_MASK: u32 = 0x3f << 21;
const SDIO_CLK_PHASE_ENABLE: u32 = 0x7 << 27;
const SDIO_CLK_DRIVE_PHASE: u32 = 1 << 23;
const SDIO_CLK_DIVIDER: u32 = 160_000_000 / SDMMC_CLOCK_HZ;
const LP_SDMMC_RESET_OFFSET: usize = 0x4c;
const LP_SDMMC_RESET: u32 = 1 << 28;

const SLOT0_CLK: usize = 43;
const SLOT0_CMD: usize = 44;
const SLOT0_CD: u8 = 45;
const SLOT0_CD_SIGNAL: usize = 126;
const SLOT0_POWER: u8 = 4;

impl Peripherals {
    /// Configures the ESPP4-A microSD slot and leaves the card supply off.
    ///
    /// Call once during board bring-up, with exclusive ownership of the slot
    /// and its pins.
    pub fn init_espp4a_sdmmc(&self) {
        self.enable_sdmmc_clock();

        for pin in [39, 40, 41, 42, SLOT0_CMD] {
            self.configure_sdmmc_pad(pin, regs::IO_MUX_FUN_IE | regs::IO_MUX_FUN_WPU);
        }
        self.configure_sdmmc_pad(SLOT0_CLK, 0);
        self.gpio_route_input(SLOT0_CD, SLOT0_CD_SIGNAL, true);
        self.gpio_configure_output(SLOT0_POWER, true);
    }

    /// Switches the ESPP4-A microSD socket's active-low power supply.
    pub fn set_espp4a_sd_power(&self, on: bool) {
        self.gpio_set_level(SLOT0_POWER, !on);
    }

    fn enable_sdmmc_clock(&self) {
        let hp_clk = self.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        let lp_clk = self.window(regs::LP_CLKRST_BASE, regs::LP_CLKRST_SIZE);

        let system = hp_clk.read::<u32>(regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET);
        hp_clk.write(
            regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET,
            system | SDMMC_SYS_CLK_EN,
        );

        let reset = lp_clk.read::<u32>(LP_SDMMC_RESET_OFFSET);
        lp_clk.write(LP_SDMMC_RESET_OFFSET, reset | LP_SDMMC_RESET);
        lp_clk.write(LP_SDMMC_RESET_OFFSET, reset & !LP_SDMMC_RESET);

        let reference = hp_clk.read::<u32>(regs::HP_SYS_CLKRST_REF_CLK_CTRL2_OFFSET);
        hp_clk.write(
            regs::HP_SYS_CLKRST_REF_CLK_CTRL2_OFFSET,
            reference | REF_160M_CLK_EN,
        );

        // Divide PLL160M by two. CLKDIV supplies the remaining card divider.
        let clock =
            hp_clk.read::<u32>(SDIO_CLK_CTRL_OFFSET) & !(SDIO_CLK_SOURCE_SEL | SDIO_HS_MODE);
        hp_clk.write(SDIO_CLK_CTRL_OFFSET, clock | SDIO_CLK_EN);
        let offset = regs::HP_SYS_CLKRST_PERI_CLK_CTRL02_OFFSET;
        let phase = hp_clk.read::<u32>(offset)
            & !(SDIO_CLK_EDGE_MASK | SDIO_CLK_PHASE_MASK | SDIO_CLK_UPDATE);
        let phase = phase
            | ((SDIO_CLK_DIVIDER - 1) << 9)
            | ((SDIO_CLK_DIVIDER / 2 - 1) << 13)
            | ((SDIO_CLK_DIVIDER - 1) << 17)
            | SDIO_CLK_PHASE_ENABLE
            | SDIO_CLK_DRIVE_PHASE;
        hp_clk.write(offset, phase | SDIO_CLK_UPDATE);
        hp_clk.write(offset, phase);
    }

    fn configure_sdmmc_pad(&self, pin: usize, flags: u32) {
        let iomux = self.window(regs::IO_MUX_BASE, regs::IO_MUX_SIZE);
        let offset = regs::IO_MUX_GPIO0_OFFSET + pin * size_of::<u32>();
        // Slot 0 uses native IO_MUX function 0 on GPIO39–44.
        let pad = iomux.read::<u32>(offset)
            & !(regs::IO_MUX_MCU_SEL_MASK
                | regs::IO_MUX_FUN_IE
                | regs::IO_MUX_FUN_WPU
                | regs::IO_MUX_FUN_WPD
                | regs::IO_MUX_FUN_DRV_MASK);
        iomux.write(offset, pad | (2 << regs::IO_MUX_FUN_DRV_SHIFT) | flags);
    }

    /// Installs the SDMMC level interrupt on the boot hart with delivery masked.
    #[cfg(target_arch = "riscv32")]
    pub fn init_sdmmc_irq(&self, core_id: usize) {
        // A zero route disconnects the source from the other HP core.
        self.route_intmtx(core_id ^ 1, regs::INTMTX_SRC_SDMMC, 0);
        self.route_intmtx(core_id, regs::INTMTX_SRC_SDMMC, SDMMC_VECTOR);
        self.configure_local_clic_level(SDMMC_VECTOR, false);
    }
}
