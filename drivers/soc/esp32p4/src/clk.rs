//! ESP32-P4 HP-core clock upscaling and chip revision helpers (`hw_ver3`).
//!
//! The ESP-IDF 2nd-stage bootloader configures DCDC and calibrates CPLL
//! (400 MHz on rev >= v3.0, 360 MHz on rev < v3.0), handing over the CPU at
//! 100 MHz (`cpu_div=4, mem_div=1, sys_div=1, apb_div=1`). This module
//! performs the ordered divider upscale (`APB -> SYS -> MEM -> CPU`) required
//! to run both HP cores at full 400 MHz while keeping `MEM_CLK <= 200 MHz` and
//! `APB_CLK <= 100 MHz`.

use crate::{Peripherals, regs};

/// Decoded silicon wafer revision from `EFUSE_RD_MAC_SYS_2_REG`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ChipRevision {
    pub major: u8,
    pub minor: u8,
}

impl ChipRevision {
    /// Decodes major/minor revision from raw `EFUSE_RD_MAC_SYS_2_REG` bits.
    pub const fn from_efuse_word(raw: u32) -> Self {
        let minor = (raw & regs::EFUSE_WAFER_VERSION_MINOR_MASK) as u8;
        let major_lo = ((raw >> regs::EFUSE_WAFER_VERSION_MAJOR_LO_SHIFT)
            & regs::EFUSE_WAFER_VERSION_MAJOR_LO_MASK) as u8;
        let major_hi = ((raw >> regs::EFUSE_WAFER_VERSION_MAJOR_HI_SHIFT) & 0x1) as u8;
        Self {
            major: (major_hi << 2) | major_lo,
            minor,
        }
    }

    /// Returns the combined `major * 100 + minor` revision (e.g. `302` for rev3.2).
    pub const fn full(self) -> u16 {
        (self.major as u16) * 100 + (self.minor as u16)
    }

    /// Returns the rated CPLL frequency in MHz for this chip revision.
    pub const fn rated_cpll_mhz(self) -> u32 {
        if self.major >= 3 { 400 } else { 360 }
    }
}

/// Bus divider snapshot read from `HP_SYS_CLKRST_ROOT_CLK_CTRL0..2`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct BusDividers {
    pub cpu: u32,
    pub mem: u32,
    pub sys: u32,
    pub apb: u32,
}

impl BusDividers {
    /// Full-speed CPLL dividers (`CPU = CPLL`, `MEM = CPLL/2`, `SYS = MEM`, `APB = SYS/2`).
    pub const FULL_SPEED: Self = Self {
        cpu: 1,
        mem: 2,
        sys: 1,
        apb: 2,
    };
}

impl Peripherals {
    /// Reads the ESP32-P4 silicon revision from eFuse.
    pub fn chip_revision(&self) -> ChipRevision {
        let efuse = self.window(regs::EFUSE_BASE, regs::EFUSE_SIZE);
        ChipRevision::from_efuse_word(efuse.read::<u32>(regs::EFUSE_RD_MAC_SYS_2_OFFSET))
    }

    /// Reads the current `HP_SYS_CLKRST` CPU/MEM/SYS/APB integer dividers.
    pub fn bus_dividers(&self) -> BusDividers {
        let clkrst = self.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        let ctrl0 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL0_OFFSET);
        let ctrl1 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL1_OFFSET);
        let ctrl2 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL2_OFFSET);
        BusDividers {
            cpu: ((ctrl0 & regs::HP_SYS_CLKRST_CPU_CLK_DIV_NUM_MASK)
                >> regs::HP_SYS_CLKRST_CPU_CLK_DIV_NUM_SHIFT)
                + 1,
            mem: ((ctrl1 & regs::HP_SYS_CLKRST_MEM_CLK_DIV_NUM_MASK)
                >> regs::HP_SYS_CLKRST_MEM_CLK_DIV_NUM_SHIFT)
                + 1,
            sys: ((ctrl1 & regs::HP_SYS_CLKRST_SYS_CLK_DIV_NUM_MASK)
                >> regs::HP_SYS_CLKRST_SYS_CLK_DIV_NUM_SHIFT)
                + 1,
            apb: ((ctrl2 & regs::HP_SYS_CLKRST_APB_CLK_DIV_NUM_MASK)
                >> regs::HP_SYS_CLKRST_APB_CLK_DIV_NUM_SHIFT)
                + 1,
        }
    }

    /// Upscales the HP cores from the bootloader handover clock to full CPLL speed
    /// (400 MHz on rev >= v3.0, 360 MHz on rev < v3.0) when running from CPLL.
    ///
    /// Returns the expected CPU frequency in MHz after the update.
    pub fn boost_cpu_clock(&self) -> u32 {
        let rev = self.chip_revision();
        let lp_clkrst = self.window(regs::LP_CLKRST_BASE, regs::LP_CLKRST_SIZE);
        let root_src = lp_clkrst.read::<u32>(regs::LP_CLKRST_HP_CLK_CTRL_OFFSET)
            & regs::LP_CLKRST_HP_ROOT_CLK_SRC_SEL_MASK;
        if root_src != regs::LP_CLKRST_HP_ROOT_CLK_SRC_CPLL {
            return 40;
        }

        let current = self.bus_dividers();
        let target = BusDividers::FULL_SPEED;
        if current == target {
            return rev.rated_cpll_mhz();
        }

        // Wait for any in-flight UART0 bytes before changing bus dividers.
        self.console_flush();

        let clkrst = self.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);

        // Upscaling must raise downstream dividers before lowering CPU_DIV so
        // MEM_CLK never exceeds 200 MHz and APB_CLK never exceeds 100 MHz.
        let ctrl2 = (clkrst.read::<u32>(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL2_OFFSET)
            & !regs::HP_SYS_CLKRST_APB_CLK_DIV_NUM_MASK)
            | ((target.apb - 1) << regs::HP_SYS_CLKRST_APB_CLK_DIV_NUM_SHIFT);
        clkrst.write(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL2_OFFSET, ctrl2);
        Self::wait_bus_div_update(&clkrst);

        let ctrl1_sys = (clkrst.read::<u32>(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL1_OFFSET)
            & !regs::HP_SYS_CLKRST_SYS_CLK_DIV_NUM_MASK)
            | ((target.sys - 1) << regs::HP_SYS_CLKRST_SYS_CLK_DIV_NUM_SHIFT);
        clkrst.write(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL1_OFFSET, ctrl1_sys);
        Self::wait_bus_div_update(&clkrst);

        let ctrl1_mem = (clkrst.read::<u32>(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL1_OFFSET)
            & !regs::HP_SYS_CLKRST_MEM_CLK_DIV_NUM_MASK)
            | ((target.mem - 1) << regs::HP_SYS_CLKRST_MEM_CLK_DIV_NUM_SHIFT);
        clkrst.write(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL1_OFFSET, ctrl1_mem);
        Self::wait_bus_div_update(&clkrst);

        let ctrl0 = (clkrst.read::<u32>(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL0_OFFSET)
            & !(regs::HP_SYS_CLKRST_CPU_CLK_DIV_NUM_MASK
                | regs::HP_SYS_CLKRST_CPU_CLK_DIV_NUMERATOR_MASK
                | regs::HP_SYS_CLKRST_CPU_CLK_DIV_DENOMINATOR_MASK))
            | ((target.cpu - 1) << regs::HP_SYS_CLKRST_CPU_CLK_DIV_NUM_SHIFT);
        clkrst.write(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL0_OFFSET, ctrl0);
        Self::wait_bus_div_update(&clkrst);

        rev.rated_cpll_mhz()
    }

    fn wait_bus_div_update(clkrst: &mmio_api::MmioRaw) {
        let ctrl0 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL0_OFFSET)
            | regs::HP_SYS_CLKRST_SOC_CLK_DIV_UPDATE;
        clkrst.write(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL0_OFFSET, ctrl0);
        while (clkrst.read::<u32>(regs::HP_SYS_CLKRST_ROOT_CLK_CTRL0_OFFSET)
            & regs::HP_SYS_CLKRST_SOC_CLK_DIV_UPDATE)
            != 0
        {
            core::hint::spin_loop();
        }
    }

    /// Measures actual CPU frequency in MHz by comparing `mcycle` against the
    /// fixed 16 MHz SYSTIMER over a ~2 ms sampling window.
    ///
    /// Requires SYSTIMER Unit 0 to be running (`enable_timer()`).
    #[cfg(target_arch = "riscv32")]
    pub fn measure_cpu_freq_mhz(&self) -> u32 {
        const SAMPLE_TICKS: u64 = 32_000; // 2 ms at 16 MHz SYSTIMER.
        let t0 = self.ticks();
        let c0 = read_mcycle();
        let mut t1 = t0;
        while t1.wrapping_sub(t0) < SAMPLE_TICKS {
            core::hint::spin_loop();
            t1 = self.ticks();
        }
        let c1 = read_mcycle();
        let dt = t1.wrapping_sub(t0);
        let dc = c1.wrapping_sub(c0);
        // freq_mhz = (dc / (dt / 16 MHz)) / 1 MHz = (dc * 16) / dt.
        ((dc.saturating_mul(16) + dt / 2) / dt) as u32
    }

    /// Configures clock-out channel 0 (`DBG_CH0_CLK`) to output 24 MHz derived
    /// from SPLL (480 MHz / 20) onto `gpio_pin`, or disables it cleanly.
    pub fn configure_camera_xclk_24mhz(&self, gpio_pin: u8, enable: bool) {
        let clkrst = self.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        let ctrl1 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_DBG_CLK_CTRL1_OFFSET);
        if enable {
            // CLKOUT_SIG_SPLL = 1 (480 MHz), divider = 20 (`reg = div - 1 = 19`) => 24 MHz.
            let ctrl0 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_DBG_CLK_CTRL0_OFFSET);
            let next_ctrl0 = (ctrl0
                & !(regs::HP_SYS_CLKRST_DBG_CH0_SEL_MASK
                    | regs::HP_SYS_CLKRST_DBG_CH0_DIV_NUM_MASK))
                | (1u32 << regs::HP_SYS_CLKRST_DBG_CH0_SEL_SHIFT)
                | (19u32 << regs::HP_SYS_CLKRST_DBG_CH0_DIV_NUM_SHIFT);
            clkrst.write::<u32>(regs::HP_SYS_CLKRST_DBG_CLK_CTRL0_OFFSET, next_ctrl0);
            clkrst.write::<u32>(
                regs::HP_SYS_CLKRST_DBG_CLK_CTRL1_OFFSET,
                ctrl1 | regs::HP_SYS_CLKRST_DBG_CH0_EN,
            );
            self.gpio_configure_signal_output(gpio_pin, regs::GPIO_SIG_DBG_CH0_CLK_OUT_IDX, false);
        } else {
            clkrst.write::<u32>(
                regs::HP_SYS_CLKRST_DBG_CLK_CTRL1_OFFSET,
                ctrl1 & !regs::HP_SYS_CLKRST_DBG_CH0_EN,
            );
            self.gpio_configure_output(gpio_pin, false);
        }
    }
}

#[cfg(target_arch = "riscv32")]
fn read_mcycle() -> u64 {
    loop {
        let hi1: u32;
        let lo: u32;
        let hi2: u32;
        // SAFETY: `mcycle` and `mcycleh` are read-only M-mode performance counters.
        unsafe {
            core::arch::asm!(
                "csrr {hi1}, mcycleh",
                "csrr {lo}, mcycle",
                "csrr {hi2}, mcycleh",
                hi1 = out(reg) hi1,
                lo = out(reg) lo,
                hi2 = out(reg) hi2,
                options(nomem, nostack, preserves_flags),
            );
        }
        if hi1 == hi2 {
            return ((hi1 as u64) << 32) | (lo as u64);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_rev3_2_from_efuse_word() {
        // major=3 (hi=0, lo=3 -> bits[5:4]=0b11), minor=2 (bits[3:0]=0x2)
        let rev = ChipRevision::from_efuse_word((3 << 4) | 2);
        assert_eq!(rev, ChipRevision { major: 3, minor: 2 });
        assert_eq!(rev.full(), 302);
        assert_eq!(rev.rated_cpll_mhz(), 400);

        // major=5 (hi=1 at bit 23, lo=1 at bits[5:4]), minor=1
        let rev5 = ChipRevision::from_efuse_word((1 << 23) | (1 << 4) | 1);
        assert_eq!(rev5, ChipRevision { major: 5, minor: 1 });
        assert_eq!(rev5.full(), 501);
        assert_eq!(rev5.rated_cpll_mhz(), 400);

        // rev 1.0 falls back to 360 MHz
        let rev1 = ChipRevision::from_efuse_word(1 << 4);
        assert_eq!(rev1.rated_cpll_mhz(), 360);
    }
}
