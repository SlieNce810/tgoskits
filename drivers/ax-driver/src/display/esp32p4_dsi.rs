//! ESP32-P4 MIPI-DSI ST7102 (480x854 RGB565) static display driver adapter.

extern crate alloc;

use alloc::{format, string::ToString, sync::Arc, vec, vec::Vec};
use core::{num::NonZeroU64, ptr::NonNull};

use dma_api::{DmaCoherency, DmaConstraints, DmaDeviceInfo, DmaDomainId};
use esp32p4_peripherals::{
    Peripherals,
    mipi_dsi::{DsiPanelConfig, ST7102_480X854_CONFIG},
};
use mmio_api::MmioRaw;
use rdif_display::{
    DisplayController, DisplayError, DisplayEvent, DisplayState, Mode, OutputId, OutputInfo,
    OutputKind, ScanoutBuffer,
};
use rdif_gpu::{
    Backing, BufferDescriptor, BufferHandle, BusIdentity, Completion, CompletionStatus,
    DriverGeneric, DriverVersion, GpuCapabilities, GpuDevice, GpuError, GpuIdentity, PixelFormat,
};
use rdrive::{PlatformDevice, probe::OnProbeError};

use crate::{BindingInfo, display::PlatformDeviceGpu};

crate::model_register!(
    name: "ESP32-P4 MIPI-DSI ST7102",
    level: ProbeLevel::PostKernel,
    priority: ProbePriority::DEFAULT,
    probe_kinds: &[ProbeKind::Static {
        on_probe: probe_static,
    }],
);

fn esp32p4_mmio(base: usize, size: usize) -> MmioRaw {
    // SAFETY: ESP32-P4 runs identity-mapped (`nommu`) with PMA device attributes
    // covering `0x5000_0000..0x8FFC_0000` and `0x3FF0_0000..0x3FF2_0000`.
    unsafe { MmioRaw::new(base.into(), NonNull::new_unchecked(base as *mut u8), size) }
}

fn probe_static(platform: PlatformDevice) -> Result<(), OnProbeError> {
    let dma = axklib::dma::device(DmaDeviceInfo::new(
        DmaDomainId::Direct,
        DmaCoherency::NonCoherent,
        DmaConstraints::new(u32::MAX as u64),
    ));
    let device = Esp32P4MipiDsiDisplay::new(dma.info().domain(), ST7102_480X854_CONFIG);
    platform.register_gpu_display_with_info(device, dma, BindingInfo::empty());
    log::info!(
        "registered ESP32-P4 MIPI-DSI display ({}x{} RGB565)",
        ST7102_480X854_CONFIG.width,
        ST7102_480X854_CONFIG.height
    );
    Ok(())
}

struct RegisteredBuffer {
    handle: BufferHandle,
    backing: Arc<dyn Backing>,
}

struct ValidatedScanout {
    backing: Arc<dyn Backing>,
    fb_phys: u32,
}

struct Esp32P4MipiDsiDisplay {
    periph: Peripherals,
    cfg: DsiPanelConfig,
    dma_domain: DmaDomainId,
    buffers: Vec<RegisteredBuffer>,
    next_handle: u64,
    active_state: Option<DisplayState>,
    active_fb_phys: Option<u32>,
    panel_initialized: bool,
}

// SAFETY: `Esp32P4MipiDsiDisplay` is owned exclusively behind the `ax-gpu` runtime mutex.
unsafe impl Send for Esp32P4MipiDsiDisplay {}

impl Esp32P4MipiDsiDisplay {
    fn new(dma_domain: DmaDomainId, cfg: DsiPanelConfig) -> Self {
        // SAFETY: ESP32-P4 identity-mapped MMIO windows cover all requested peripherals.
        let periph = unsafe { Peripherals::new(esp32p4_mmio) };
        Self {
            periph,
            cfg,
            dma_domain,
            buffers: Vec::new(),
            next_handle: 1,
            active_state: None,
            active_fb_phys: None,
            panel_initialized: false,
        }
    }

    fn expected_fb_size(&self) -> usize {
        (self.cfg.width as usize)
            * (self.cfg.height as usize)
            * PixelFormat::Rgb565.bytes_per_pixel()
    }

    fn resolve_scanout_backing(
        &self,
        buffer: &ScanoutBuffer,
    ) -> Result<Arc<dyn Backing>, DisplayError> {
        match buffer {
            ScanoutBuffer::Gpu(handle) => self
                .buffers
                .iter()
                .find(|entry| entry.handle == *handle)
                .map(|entry| entry.backing.clone())
                .ok_or(DisplayError::InvalidState),
            ScanoutBuffer::Backing(backing) => Ok(backing.clone()),
        }
    }

    fn validate_state(
        &self,
        state: &DisplayState,
    ) -> Result<Option<ValidatedScanout>, DisplayError> {
        if state.output != OutputId::new(0) {
            return Err(DisplayError::InvalidOutput);
        }
        if let Some(mode) = state.mode
            && (mode.width != self.cfg.width || mode.height != self.cfg.height)
        {
            return Err(DisplayError::Unsupported);
        }
        let Some(fb) = &state.framebuffer else {
            return Ok(None);
        };
        let expected_stride = self.cfg.width * (PixelFormat::Rgb565.bytes_per_pixel() as u32);
        if fb.width != self.cfg.width
            || fb.height != self.cfg.height
            || fb.format != PixelFormat::Rgb565
            || fb.stride != expected_stride
            || fb.offset != 0
        {
            return Err(DisplayError::Unsupported);
        }
        let backing = self.resolve_scanout_backing(&fb.buffer)?;
        if backing.domain_id() != self.dma_domain || backing.len() < self.expected_fb_size() {
            return Err(DisplayError::InvalidState);
        }
        let segments = backing.segments();
        if segments.len() != 1 {
            return Err(DisplayError::Unsupported);
        }
        let fb_phys =
            u32::try_from(segments[0].addr.as_u64()).map_err(|_| DisplayError::InvalidState)?;
        Ok(Some(ValidatedScanout { backing, fb_phys }))
    }
}

impl DriverGeneric for Esp32P4MipiDsiDisplay {
    fn name(&self) -> &str {
        "esp32p4-mipi-dsi0"
    }
}

impl GpuDevice for Esp32P4MipiDsiDisplay {
    fn identity(&self) -> GpuIdentity {
        GpuIdentity {
            driver_name: "esp32p4-mipi-dsi".to_string(),
            device_name: "esp32p4-mipi-dsi0".to_string(),
            driver_version: DriverVersion {
                major: 0,
                minor: 1,
                patch: 0,
            },
            description: format!(
                "ESP32-P4 MIPI-DSI ST7102 ({}x{} RGB565)",
                self.cfg.width, self.cfg.height
            ),
            bus: BusIdentity::Platform {
                name: "esp32p4-mipi-dsi".to_string(),
                compatible: Some("espressif,esp32p4-mipi-dsi".to_string()),
            },
            modalias: Some("platform:esp32p4-mipi-dsi".to_string()),
        }
    }

    fn capabilities(&self) -> GpuCapabilities {
        GpuCapabilities {
            dma_domain: self.dma_domain,
            supports_image_2d: true,
            supports_3d: false,
            supports_blob: false,
            supports_context_init: false,
        }
    }

    fn create_buffer(
        &mut self,
        desc: BufferDescriptor,
        backing: Arc<dyn Backing>,
    ) -> Result<BufferHandle, GpuError> {
        let required = desc.required_len().ok_or(GpuError::InvalidArgument)?;
        if backing.domain_id() != self.dma_domain || backing.len() < required {
            return Err(GpuError::InvalidArgument);
        }
        if backing.segments().len() != 1 {
            return Err(GpuError::Unsupported);
        }
        let id = NonZeroU64::new(self.next_handle).ok_or(GpuError::OutOfMemory)?;
        self.next_handle = self
            .next_handle
            .checked_add(1)
            .ok_or(GpuError::OutOfMemory)?;
        let handle = BufferHandle::new(id);
        self.buffers.push(RegisteredBuffer { handle, backing });
        Ok(handle)
    }

    fn buffer_backing(&self, buffer: BufferHandle) -> Result<Option<Arc<dyn Backing>>, GpuError> {
        self.buffers
            .iter()
            .find(|entry| entry.handle == buffer)
            .map(|entry| Some(entry.backing.clone()))
            .ok_or(GpuError::InvalidHandle)
    }

    fn release_buffer(&mut self, buffer: BufferHandle) -> Result<Completion, GpuError> {
        let in_use = self
            .active_state
            .as_ref()
            .and_then(|s| s.framebuffer.as_ref())
            .is_some_and(|fb| matches!(fb.buffer, ScanoutBuffer::Gpu(h) if h == buffer));
        if in_use {
            return Err(GpuError::Busy);
        }
        let pos = self
            .buffers
            .iter()
            .position(|entry| entry.handle == buffer)
            .ok_or(GpuError::InvalidHandle)?;
        self.buffers.swap_remove(pos);
        Ok(Completion::Complete)
    }

    fn completion_status(&mut self, completion: Completion) -> Result<CompletionStatus, GpuError> {
        match completion {
            Completion::Complete => Ok(CompletionStatus::Complete),
            Completion::Pending(_) => Err(GpuError::InvalidHandle),
        }
    }
}

impl DisplayController for Esp32P4MipiDsiDisplay {
    fn output_count(&self) -> u32 {
        1
    }

    fn output(&self, id: OutputId) -> Result<OutputInfo, DisplayError> {
        if id != OutputId::new(0) {
            return Err(DisplayError::InvalidOutput);
        }
        let mode = Mode {
            width: self.cfg.width,
            height: self.cfg.height,
            refresh_millihz: 60_000,
        };
        Ok(OutputInfo {
            id,
            name: "DSI-1".to_string(),
            kind: OutputKind::Internal,
            connected: true,
            physical_size_mm: None,
            modes: vec![mode],
            preferred_mode: Some(mode),
            formats: vec![PixelFormat::Rgb565],
        })
    }

    fn current_state(&self, id: OutputId) -> Result<Option<DisplayState>, DisplayError> {
        if id != OutputId::new(0) {
            return Err(DisplayError::InvalidOutput);
        }
        Ok(self.active_state.clone())
    }

    fn check(&self, state: &DisplayState) -> Result<(), DisplayError> {
        let _ = self.validate_state(state)?;
        Ok(())
    }

    fn commit(&mut self, state: &DisplayState) -> Result<Completion, DisplayError> {
        let Some(ValidatedScanout { backing, fb_phys }) = self.validate_state(state)? else {
            // Blank display by turning off backlight.
            if self.panel_initialized {
                self.periph.gpio_set_level(self.cfg.backlight_gpio, false);
            }
            self.active_state = Some(state.clone());
            return Ok(Completion::Complete);
        };

        let fb_size = self.expected_fb_size();
        backing
            .sync_for_device(0..fb_size)
            .map_err(|_| DisplayError::Io)?;

        if !self.panel_initialized {
            let delay = |ms: u32| self.periph.systimer_delay_ms(ms);
            // SAFETY: `fb_phys` is backed by `backing` (retained in `self.buffers`/`active_state`).
            unsafe { self.periph.init_mipi_dsi_panel(&self.cfg, fb_phys, &delay) }.map_err(
                |err| {
                    log::error!("ESP32-P4 MIPI-DSI init failed: {err:?}");
                    DisplayError::Io
                },
            )?;
            self.panel_initialized = true;
            self.active_fb_phys = Some(fb_phys);
            let (brg_raw, gdma_en, _, _, ch_int) = self.periph.dsi_status_snapshot();
            log::info!(
                "ESP32-P4 MIPI-DSI ST7102 scanout active: fb={fb_phys:#x} ({}x{} RGB565) \
                 brg_raw={brg_raw:#x} gdma={gdma_en:#x} int={ch_int:#x}",
                self.cfg.width,
                self.cfg.height
            );
        } else {
            if self.active_fb_phys != Some(fb_phys) {
                self.periph.update_dsi_framebuffer_addr(fb_phys);
                self.active_fb_phys = Some(fb_phys);
            }
            self.periph.gpio_set_level(self.cfg.backlight_gpio, true);
        }

        self.active_state = Some(state.clone());
        Ok(Completion::Complete)
    }

    fn commit_status(&mut self, completion: Completion) -> Result<CompletionStatus, DisplayError> {
        match completion {
            Completion::Complete => Ok(CompletionStatus::Complete),
            Completion::Pending(_) => Err(DisplayError::InvalidState),
        }
    }

    fn poll_event(&mut self) -> Option<DisplayEvent> {
        None
    }
}
