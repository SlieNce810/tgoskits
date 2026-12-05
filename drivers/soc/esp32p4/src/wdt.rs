//! Watchdog teardown and hardware system reset for ESP32-P4.

use crate::{Peripherals, regs};

impl Peripherals {
    /// Disables all boot-active watchdogs (LP_WDT, SWD, TIMG0, TIMG1) and
    /// restores their register write protection.
    pub fn finish_boot_watchdog(&self) {
        // 1. Disable LP_WDT (RTC watchdog) and its flashboot guard.
        let lp_wdt = self.window(regs::LP_WDT_BASE, regs::LP_WDT_SIZE);
        lp_wdt.write(regs::LP_WDT_WPROTECT_OFFSET, regs::WDT_WRITE_KEY);
        let cfg = lp_wdt.read::<u32>(regs::LP_WDT_CONFIG0_OFFSET);
        lp_wdt.write(
            regs::LP_WDT_CONFIG0_OFFSET,
            cfg & !(regs::LP_WDT_EN | regs::LP_WDT_FLASHBOOT_MOD_EN),
        );
        lp_wdt.write(regs::LP_WDT_WPROTECT_OFFSET, 0u32);

        // 2. Disable Super Watchdog (SWD) or enable auto-feed so it cannot reset
        // the chip after the bootloader hands off control.
        lp_wdt.write(regs::LP_WDT_SWD_WPROTECT_OFFSET, regs::WDT_WRITE_KEY);
        let swd = lp_wdt.read::<u32>(regs::LP_WDT_SWD_CONFIG_OFFSET);
        lp_wdt.write(
            regs::LP_WDT_SWD_CONFIG_OFFSET,
            swd | regs::LP_WDT_SWD_DISABLE | regs::LP_WDT_SWD_AUTO_FEED_EN,
        );
        lp_wdt.write(regs::LP_WDT_SWD_WPROTECT_OFFSET, 0u32);

        // 3. Disable Timer Group 0 and 1 main watchdogs (including flashboot).
        for base in [regs::TIMG0_BASE, regs::TIMG1_BASE] {
            let timg = self.window(base, regs::TIMG_SIZE);
            timg.write(regs::TIMG_WDTWPROTECT_OFFSET, regs::WDT_WRITE_KEY);
            let wdt_cfg = timg.read::<u32>(regs::TIMG_WDTCONFIG0_OFFSET);
            timg.write(
                regs::TIMG_WDTCONFIG0_OFFSET,
                (wdt_cfg & !(regs::TIMG_WDT_EN | regs::TIMG_WDT_FLASHBOOT_MOD_EN))
                    | regs::TIMG_WDT_CONF_UPDATE_EN,
            );
            timg.write(regs::TIMG_WDTWPROTECT_OFFSET, 0u32);
        }
    }

    /// Triggers an immediate full-system reset via `LP_WDT` stage 0.
    ///
    /// Using the hardware watchdog instead of a ROM function table entry keeps
    /// reset independent of silicon revision ROM addresses.
    pub fn trigger_system_reset(&self) -> ! {
        let lp_wdt = self.window(regs::LP_WDT_BASE, regs::LP_WDT_SIZE);
        lp_wdt.write(regs::LP_WDT_WPROTECT_OFFSET, regs::WDT_WRITE_KEY);
        lp_wdt.write(regs::LP_WDT_CONFIG1_OFFSET, 16u32);
        let reset_cfg =
            regs::LP_WDT_EN | (regs::LP_WDT_STG0_RESET_SYSTEM << regs::LP_WDT_STG0_SHIFT);
        lp_wdt.write(regs::LP_WDT_CONFIG0_OFFSET, reset_cfg);
        lp_wdt.write(regs::LP_WDT_WPROTECT_OFFSET, 0u32);
        loop {
            core::hint::spin_loop();
        }
    }
}
