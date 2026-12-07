//! ESP32-P4 USB 2.0 OTG High-Speed (DWC2) PHY/clock bring-up and CLIC IRQ routing (`hw_ver3`).

use crate::{Peripherals, regs};

/// Dedicated local CLIC vector assigned to `INTMTX_SRC_USB_OTG` (93).
pub const USB_OTG_VECTOR: usize = 21;

impl Peripherals {
    /// Enables clocks, resets the USB 2.0 OTG HS controller + internal UTMI PHY,
    /// configures ESP32-P4 rev3 Host-mode 15k D+/D- pulldowns, and enables
    /// Low-Speed keep-alive for HID keyboards.
    pub fn init_usb_otg_hs_host(&self) {
        let hp_clkrst = self.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        let lp_clkrst = self.window(regs::LP_CLKRST_BASE, regs::LP_CLKRST_SIZE);
        let hp_sys = self.window(regs::HP_SYS_BASE, regs::HP_SYS_SIZE);
        let lp_sys = self.window(regs::LP_SYS_BASE, regs::LP_SYS_SIZE);
        let utmi = self.window(regs::USB_UTMI_PHY_BASE, regs::USB_UTMI_PHY_SIZE);

        // 1. Enable USB OTG 2.0 system clock and 48 MHz PHY reference clock.
        let clk1 = hp_clkrst.read::<u32>(regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET);
        hp_clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET,
            clk1 | regs::HP_SYS_CLKRST_USB_OTG20_SYS_CLK_EN,
        );
        let usb_clk = lp_clkrst.read::<u32>(regs::LP_CLKRST_HP_USB_CLKRST_CTRL1_OFFSET);
        lp_clkrst.write::<u32>(
            regs::LP_CLKRST_HP_USB_CLKRST_CTRL1_OFFSET,
            usb_clk | regs::LP_CLKRST_USB_OTG20_PHYREF_CLK_EN,
        );

        // 2. Pulse controller + UTMI PHY resets in ESP-IDF `usb_utmi_ll_reset_register` order.
        let base = lp_clkrst.read::<u32>(regs::LP_CLKRST_HP_USB_CLKRST_CTRL1_OFFSET);
        lp_clkrst.write::<u32>(
            regs::LP_CLKRST_HP_USB_CLKRST_CTRL1_OFFSET,
            base | regs::LP_CLKRST_RST_EN_USB_OTG20,
        );
        lp_clkrst.write::<u32>(
            regs::LP_CLKRST_HP_USB_CLKRST_CTRL1_OFFSET,
            base | regs::LP_CLKRST_RST_EN_USB_OTG20 | regs::LP_CLKRST_RST_EN_USB_OTG20_PHY,
        );
        lp_clkrst.write::<u32>(
            regs::LP_CLKRST_HP_USB_CLKRST_CTRL1_OFFSET,
            base | regs::LP_CLKRST_RST_EN_USB_OTG20,
        );
        lp_clkrst.write::<u32>(
            regs::LP_CLKRST_HP_USB_CLKRST_CTRL1_OFFSET,
            base & !(regs::LP_CLKRST_RST_EN_USB_OTG20 | regs::LP_CLKRST_RST_EN_USB_OTG20_PHY),
        );

        // 3. Enable VBUS precise detection (`sys_otg_suspendm = 1`).
        let otg_ctrl = hp_sys.read::<u32>(regs::HP_SYS_USBOTG20_CTRL_OFFSET);
        hp_sys.write::<u32>(
            regs::HP_SYS_USBOTG20_CTRL_OFFSET,
            otg_ctrl | regs::HP_SYS_OTG_SUSPENDM,
        );

        // 4. ESP32-P4 rev3+: explicitly connect 15k pulldown resistors on D+/D- for Host mode.
        let phy_ctrl = lp_sys.read::<u32>(regs::LP_SYS_HP_USB_OTGHS_PHY_CTRL_OFFSET);
        lp_sys.write::<u32>(
            regs::LP_SYS_HP_USB_OTGHS_PHY_CTRL_OFFSET,
            phy_ctrl | regs::LP_SYS_HP_UTMIOTG_DPPULLDOWN | regs::LP_SYS_HP_UTMIOTG_DMPULLDOWN,
        );

        // 5. Configure UTMI PHY for Low-Speed parallel mode and keep-alive
        // (matches ESP-IDF `usb_utmi_ll_configure_ls(dev, true)`).
        let fc06 = utmi.read::<u32>(regs::USB_UTMI_FC_06_OFFSET);
        utmi.write::<u32>(
            regs::USB_UTMI_FC_06_OFFSET,
            fc06 | regs::USB_UTMI_LS_PAR_EN | regs::USB_UTMI_LS_KPALV_EN,
        );
    }

    /// Routes `INTMTX_SRC_USB_OTG` onto `core_id`'s local CLIC vector (masked until enabled).
    #[cfg(target_arch = "riscv32")]
    pub fn init_usb_otg_irq(&self, core_id: usize) {
        self.route_intmtx(core_id, regs::INTMTX_SRC_USB_OTG, USB_OTG_VECTOR);
        self.configure_local_clic_level(USB_OTG_VECTOR, false);
    }

    /// Prepares a secondary core's local CLIC line for USB OTG without stealing routing.
    #[cfg(target_arch = "riscv32")]
    pub fn init_secondary_usb_otg_irq(&self, core_id: usize) {
        self.route_intmtx(core_id, regs::INTMTX_SRC_USB_OTG, 0);
        self.configure_local_clic_level(USB_OTG_VECTOR, false);
    }

    /// Routes `INTMTX_SRC_USB_OTG` exclusively to `target_core` among `0..max_cpus`.
    #[cfg(target_arch = "riscv32")]
    pub fn route_usb_otg_irq_to_core(&self, target_core: usize, max_cpus: usize) {
        for cpu in 0..max_cpus {
            let vector = if cpu == target_core {
                USB_OTG_VECTOR
            } else {
                0
            };
            self.route_intmtx(cpu, regs::INTMTX_SRC_USB_OTG, vector);
        }
    }

    /// Masks or unmasks the local CLIC line for USB OTG on the calling core.
    #[cfg(target_arch = "riscv32")]
    pub fn set_usb_otg_clic_irq_enabled(&self, enabled: bool) {
        self.set_local_clic_enable(USB_OTG_VECTOR, enabled);
    }
}
