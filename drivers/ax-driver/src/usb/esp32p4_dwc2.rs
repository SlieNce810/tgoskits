//! ESP32-P4 USB 2.0 OTG High-Speed (Synopsys DWC2) static host driver adapter.

extern crate alloc;

use alloc::format;
use core::ptr::NonNull;

use crab_usb::{
    Dwc2FifoSizes, Dwc2HostParams, Dwc2NewParams, Dwc2UtmiWidth, USBHost, usb_if::Speed,
};
use dma_api::DmaCoherency;
use esp32p4_peripherals::{Peripherals, regs, usb_otg::USB_OTG_VECTOR};
use irq_framework::{HwIrq, IrqDomainId, IrqId};
use mmio_api::MmioRaw;
use rdrive::{PlatformDevice, probe::OnProbeError};

use super::{register_usb_host_with_info_and_root_hub_speed, usb_device_dma, usb_runtime};
use crate::{BindingInfo, mmio::iomap};

pub const DRIVER_NAME: &str = "usb-esp32p4-dwc2";

crate::model_register!(
    name: "ESP32-P4 USB 2.0 OTG HS DWC2 Host",
    level: ProbeLevel::PostKernel,
    priority: ProbePriority::DEFAULT,
    probe_kinds: &[ProbeKind::Static {
        on_probe: probe_static,
    }],
);

fn esp32p4_mmio(base: usize, size: usize) -> MmioRaw {
    // SAFETY: ESP32-P4 runs identity-mapped (`nommu`) with PMA device attributes
    // covering `0x5000_0000..0x8FFC_0000`.
    unsafe { MmioRaw::new(base.into(), NonNull::new_unchecked(base as *mut u8), size) }
}

fn esp32p4_dwc2_params() -> Dwc2HostParams {
    // Inherit 32-bit DMA, post-4.20a CSFTRST_DONE reset handshake, and OTG host session
    // override quirks; ESP32-P4 uses 16-bit UTMI+ (`phyif = 1`) and 1024-word (4 KiB) FIFO.
    let mut params = Dwc2HostParams::sg2002();
    params.utmi = Dwc2UtmiWidth::Sixteen;
    params.fifo = Dwc2FifoSizes {
        rx_depth: 512,
        non_periodic_tx_depth: 256,
        periodic_tx_depth: 256,
    };
    params
}

fn probe_static(platform: PlatformDevice) -> Result<(), OnProbeError> {
    // SAFETY: ESP32-P4 identity-mapped MMIO windows cover all requested USB/clock/PHY regs.
    let periph = unsafe { Peripherals::new(esp32p4_mmio) };
    periph.init_usb_otg_hs_host();

    let mmio = iomap(regs::USB2_OTG_BASE, regs::USB2_OTG_SIZE)
        .map_err(|err| OnProbeError::other(format!("ESP32-P4 DWC2 iomap failed: {err:?}")))?;

    let host = USBHost::new_dwc2(Dwc2NewParams {
        mmio,
        dma: usb_device_dma(DmaCoherency::NonCoherent),
        kernel: usb_runtime(),
        params: esp32p4_dwc2_params(),
    })
    .map_err(|err| OnProbeError::other(format!("ESP32-P4 DWC2 host init failed: {err}")))?;

    let irq_id = IrqId::new(IrqDomainId(0), HwIrq(USB_OTG_VECTOR as u32));
    let info = BindingInfo::with_irq_id(Some(irq_id));
    let irq = register_usb_host_with_info_and_root_hub_speed(
        platform,
        DRIVER_NAME,
        host,
        info,
        Speed::High,
    )?;
    log::info!(
        "registered ESP32-P4 USB 2.0 OTG HS DWC2 host (base={:#x}, irq={irq:?})",
        regs::USB2_OTG_BASE
    );
    Ok(())
}
