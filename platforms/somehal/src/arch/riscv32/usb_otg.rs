//! ESP32-P4 USB 2.0 OTG High-Speed CLIC interrupt helpers.

pub use esp32p4_peripherals::usb_otg::USB_OTG_VECTOR;

use super::SOC;

/// Routes `INTMTX_SRC_USB_OTG` onto `core_id`'s local CLIC vector (masked).
pub fn init_irq(core_id: usize) {
    SOC.init_usb_otg_irq(core_id);
}

/// Prepares a secondary core's local CLIC line for USB OTG without claiming routing.
pub fn init_secondary_irq(core_id: usize) {
    SOC.init_secondary_usb_otg_irq(core_id);
}

/// Routes `INTMTX_SRC_USB_OTG` exclusively to `target_core`.
pub fn route_irq_to_core(target_core: usize, max_cpus: usize) {
    SOC.route_usb_otg_irq_to_core(target_core, max_cpus);
}

/// Masks or unmasks the local CLIC line for USB OTG on the calling core.
pub fn set_clic_irq_enabled(enabled: bool) {
    SOC.set_usb_otg_clic_irq_enabled(enabled);
}
