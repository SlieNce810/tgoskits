use alloc::format;
use core::{num::NonZeroU32, ptr::NonNull, time::Duration};

use dma_api::{DmaCoherency, DmaConstraints, DmaDeviceInfo, DmaDomainId};
use dwmmc_host::{DwMmc, IDMAC_MAX_BLOCKS, IDMAC_MAX_TRANSFER_SIZE};
use esp32p4_peripherals::{
    Peripherals, regs,
    sdmmc::{SDMMC_CLOCK_HZ, SDMMC_VECTOR},
};
use irq_framework::{HwIrq, IrqDomainId, IrqId};
use mmio_api::MmioRaw;
use rdrive::{PlatformDevice, probe::OnProbeError};
use sdmmc_protocol::{
    rdif::{config::BlockConfig, device::BlockDevice},
    sdio::{SdMmcIrqHost, init::CardInitPreference, native::SdMmcCard},
};

use super::PlatformDeviceBlock;
use crate::{BindingInfo, mmio::iomap};

const DEVICE_NAME: &str = "esp32p4-sdmmc";

crate::model_register!(
    name: "ESP32-P4 SDMMC",
    level: ProbeLevel::PostKernel,
    priority: ProbePriority::DEFAULT,
    probe_kinds: &[ProbeKind::Static { on_probe: probe }],
);

fn registers(base: usize, size: usize) -> MmioRaw {
    // SAFETY: On ESP32-P4 the clock and GPIO windows are identity mapped as
    // device memory and remain live for the lifetime of the static probe.
    unsafe { MmioRaw::new(base.into(), NonNull::new(base as *mut u8).unwrap(), size) }
}

fn probe(platform: PlatformDevice) -> Result<(), OnProbeError> {
    let base = iomap(regs::SDMMC_BASE, regs::SDMMC_SIZE)?;
    // SAFETY: This static probe owns the controller and the ESPP4-A slot pins.
    let peripherals = unsafe { Peripherals::new(registers) };
    peripherals.init_espp4a_sdmmc();
    axklib::time::busy_wait(Duration::from_millis(100));
    peripherals.set_espp4a_sd_power(true);
    axklib::time::busy_wait(Duration::from_millis(50));

    // SAFETY: The static probe exclusively owns the mapped SDHOST register file.
    let mut host = unsafe { DwMmc::new(base) };
    if !host.card_present() {
        log::info!("ESP32-P4 SDMMC: no microSD card detected");
        return Ok(());
    }
    host.set_reference_clock(SDMMC_CLOCK_HZ);
    host.set_clock_limit(NonZeroU32::new(10_000_000).unwrap());
    host.set_card_clock_auto_gate(true);
    // SDHOST uses its reset FIFO thresholds and single-beat IDMAC transfers.
    host.preserve_fifo_thresholds();

    let dma = axklib::dma::device(DmaDeviceInfo::new(
        DmaDomainId::Direct,
        DmaCoherency::NonCoherent,
        DmaConstraints::new(u32::MAX.into()).with_align(64),
    ));
    let config = BlockConfig::dma(DEVICE_NAME, 0, &dma)
        .with_max_blocks_per_request(IDMAC_MAX_BLOCKS)
        .with_max_segment_size(IDMAC_MAX_TRANSFER_SIZE);
    host.configure_dma(dma)
        .map_err(|error| OnProbeError::other(format!("ESP32-P4 SDMMC IDMAC: {error:?}")))?;

    let parts = host.into_parts();
    let mut card = SdMmcCard::new(parts.bus);
    card.set_sd_speed_selection_enabled(false);
    let device = BlockDevice::new_initializing(card, parts.irq, config, CardInitPreference::SdOnly);
    let irq = IrqId::new(IrqDomainId(0), HwIrq(SDMMC_VECTOR as u32));
    platform.register_block_with_info(device, BindingInfo::with_irq_id(Some(irq)));
    log::info!("ESP32-P4 SDMMC: microSD slot registered");
    Ok(())
}
