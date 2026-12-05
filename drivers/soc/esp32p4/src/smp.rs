//! ESP32-P4 dual-core HP Core 1 startup and `FROM_CPU_INTR` IPI transport.

use core::sync::atomic::{Ordering, fence};

use crate::{Peripherals, regs};

/// Core-local CLIC vector routed to `CPU_INT_FROM_CPU_{0,1}` for IPIs.
pub const IPI_VECTOR: usize = 19;

/// Returns the hardware hart ID (`0` for HP Core 0, `1` for HP Core 1).
#[inline]
pub fn current_core_id() -> usize {
    riscv::register::mhartid::read()
}

impl Peripherals {
    /// Routes and configures this core's `FROM_CPU_INTR` IPI line (masked initially).
    pub fn init_local_ipi(&self, core_id: usize) {
        let source = if core_id == 0 {
            regs::INTMTX_SRC_CPU_FROM_CPU_0
        } else {
            regs::INTMTX_SRC_CPU_FROM_CPU_1
        };
        self.clear_ipi(core_id);
        self.route_intmtx(core_id, source, IPI_VECTOR);
        self.configure_local_clic_level(IPI_VECTOR, false);
    }

    /// Masks or unmasks the local IPI CLIC vector on the current core.
    pub fn set_ipi_enabled(&self, enabled: bool) {
        self.set_local_clic_enable(IPI_VECTOR, enabled);
    }

    /// Asserts the software IPI interrupt line targeting `target_core` (`0` or `1`).
    pub fn send_ipi(&self, target_core: usize) {
        // Ensure prior cross-core payload writes are visible before asserting IRQ.
        fence(Ordering::Release);
        let hp_sys = self.window(regs::HP_SYS_BASE, regs::HP_SYS_SIZE);
        let offset = if target_core == 0 {
            regs::HP_SYS_CPU_INT_FROM_CPU_0_OFFSET
        } else {
            regs::HP_SYS_CPU_INT_FROM_CPU_1_OFFSET
        };
        hp_sys.write(offset, 1u32);
    }

    /// De-asserts the software IPI interrupt line targeting `core_id` (`0` or `1`).
    pub fn clear_ipi(&self, core_id: usize) {
        let hp_sys = self.window(regs::HP_SYS_BASE, regs::HP_SYS_SIZE);
        let offset = if core_id == 0 {
            regs::HP_SYS_CPU_INT_FROM_CPU_0_OFFSET
        } else {
            regs::HP_SYS_CPU_INT_FROM_CPU_1_OFFSET
        };
        hp_sys.write(offset, 0u32);
        // Ensure the line de-assertion completes before draining software flags.
        fence(Ordering::SeqCst);
    }

    /// Releases HP Core 1 from stall/reset and points its ROM boot vector to `entry_addr`.
    pub fn boot_core1(&self, entry_addr: usize) {
        let clkrst = self.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        let pmu = self.window(regs::PMU_BASE, regs::PMU_SIZE);
        let hp_sys = self.window(regs::HP_SYS_BASE, regs::HP_SYS_SIZE);
        let lp_sys = self.window(regs::LP_SYS_BASE, regs::LP_SYS_SIZE);

        // 1. Re-enable Core 1 WFI auto-clock-gating coordination.
        let waiti = clkrst.read::<u32>(regs::HP_SYS_CLKRST_CPU_WAITI_CTRL0_OFFSET);
        clkrst.write(
            regs::HP_SYS_CLKRST_CPU_WAITI_CTRL0_OFFSET,
            waiti | regs::HP_SYS_CLKRST_CORE1_WAITI_ICG_EN,
        );

        // 2. Unstall HP Core 1 in PMU and wait for stall status bit to clear.
        let stall = pmu.read::<u32>(regs::PMU_CPU_SW_STALL_OFFSET);
        pmu.write(
            regs::PMU_CPU_SW_STALL_OFFSET,
            (stall & !regs::PMU_HPCORE1_STALL_MASK)
                | (regs::PMU_STALL_CODE_UNSTALL << regs::PMU_HPCORE1_STALL_SHIFT),
        );
        while (hp_sys.read::<u32>(regs::HP_SYS_CPU_CORESTALLED_ST_OFFSET)
            & regs::HP_SYS_CORE1_CORESTALLED_ST)
            != 0
        {
            core::hint::spin_loop();
        }

        // 3. Enable Core 1 CPU clock and release global reset.
        let clk0 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_SOC_CLK_CTRL0_OFFSET);
        clkrst.write(
            regs::HP_SYS_CLKRST_SOC_CLK_CTRL0_OFFSET,
            clk0 | regs::HP_SYS_CLKRST_CORE1_CPU_CLK_EN,
        );
        let rst0 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_HP_RST_EN0_OFFSET);
        clkrst.write(
            regs::HP_SYS_CLKRST_HP_RST_EN0_OFFSET,
            rst0 & !regs::HP_SYS_CLKRST_RST_EN_CORE1_GLOBAL,
        );

        // 4. Publish all prior memory initialization before waking Core 1 ROM.
        fence(Ordering::SeqCst);
        lp_sys.write(regs::LP_SYS_BOOT_ADDR_HP_CORE1_OFFSET, entry_addr as u32);
    }

    /// Clears `BOOT_ADDR_HP_CORE1` after Core 1 has entered kernel code.
    pub fn clear_core1_boot_addr(&self) {
        let lp_sys = self.window(regs::LP_SYS_BASE, regs::LP_SYS_SIZE);
        lp_sys.write(regs::LP_SYS_BOOT_ADDR_HP_CORE1_OFFSET, 0u32);
    }
}
