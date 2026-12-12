//! ESP32-P4 MIPI CSI-2 Host + Bridge + ISP (RAW10 RGGB -> RGB565) + DW-GDMA CH2 capture driver.
//!
//! Uses DW-GDMA channel 2 (`0x200`) so it never disturbs MIPI-DSI scanout on channel 1 (`0x100`).

use core::sync::atomic::{Ordering, fence};

use crate::{Peripherals, regs};

/// RGB565 bytes per `1920x1080` captured camera frame (`4,147,200` bytes).
pub const CSI_RGB565_FRAME_BYTES: usize = 1920 * 1080 * 2;
/// Total 64-bit DW-GDMA transfers per RGB565 frame (`518,400`).
const CSI_TRANSFER_QWORDS: u32 = (CSI_RGB565_FRAME_BYTES / 8) as u32;

/// 16-segment piecewise linear gamma LUT points (`x` deltas = 16, sRGB `gamma = 2.2`).
const SRGB_GAMMA_Y: [u8; 16] = [
    68, 94, 113, 129, 144, 157, 169, 180, 190, 200, 209, 218, 227, 235, 243, 255,
];

/// CSI/ISP hardware pipeline configuration for MIPI camera capture.
#[derive(Clone, Copy, Debug)]
pub struct CsiCameraConfig {
    pub width: u32,
    pub height: u32,
    pub data_lanes: u8,
    pub lane_bit_rate_mbps: u32,
    /// `0=BGGR`, `1=GBRG`, `2=GRBG`, `3=RGGB`.
    pub bayer_order: u32,
    pub has_line_sync: bool,
    pub byte_swap_en: bool,
}

impl CsiCameraConfig {
    /// Default configuration for DOIT ESPP4-A + GC4023 (`1920x1080` 2-lane RAW10 RGGB -> RGB565).
    pub const fn gc4023_1080p_rgb565() -> Self {
        Self {
            width: 1920,
            height: 1080,
            data_lanes: 2,
            lane_bit_rate_mbps: 720,
            bayer_order: 3, // COLOR_RAW_ELEMENT_ORDER_RGGB
            has_line_sync: false,
            byte_swap_en: false,
        }
    }
}

/// Errors reported by [`CsiCamera`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CsiCameraError {
    /// Unsupported resolution or lane rate parameter.
    InvalidConfig,
    /// Destination buffer address or length is unaligned or outside PSRAM/SRAM.
    InvalidBuffer,
    /// Frame transfer timed out waiting for DW-GDMA CH2 completion.
    CaptureTimeout,
    /// DW-GDMA channel 2 reported a bus or descriptor error (`INTSTATUS0`).
    DmaError(u32),
}

/// Active MIPI CSI + ISP + DW-GDMA CH2 capture pipeline controller.
pub struct CsiCamera<'a> {
    periph: &'a Peripherals,
    transfer_qwords: u32,
    frame_bytes: usize,
}

impl<'a> CsiCamera<'a> {
    /// Initializes D-PHY, CSI Host, CSI Bridge, ISP (`RAW10 -> RGB565`), and DW-GDMA CH2.
    ///
    /// Caller should keep the sensor in standby (`LP-11`) until `start_stream` is called.
    pub fn init(periph: &'a Peripherals, cfg: &CsiCameraConfig) -> Result<Self, CsiCameraError> {
        let hs_freq_sel =
            hs_freq_sel_for_mbps(cfg.lane_bit_rate_mbps).ok_or(CsiCameraError::InvalidConfig)?;
        if cfg.data_lanes == 0 || cfg.data_lanes > 2 || cfg.width == 0 || cfg.height == 0 {
            return Err(CsiCameraError::InvalidConfig);
        }

        // Power MIPI D-PHY LDO_VO3 at 2500 mV (idempotent when DSI is already running).
        periph.enable_ldo_vo3(2500);

        // Enable CSI Host, CSI Bridge, GDMA, and ISP clocks; pulse module resets.
        let clkrst = periph.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        let clk0 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_SOC_CLK_CTRL0_OFFSET);
        clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_SOC_CLK_CTRL0_OFFSET,
            clk0 | regs::HP_SYS_CLKRST_GDMA_CPU_CLK_EN,
        );
        let clk1 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET);
        clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET,
            clk1 | regs::HP_SYS_CLKRST_GDMA_SYS_CLK_EN
                | regs::HP_SYS_CLKRST_CSI_BRG_SYS_CLK_EN
                | regs::HP_SYS_CLKRST_CSI_HOST_SYS_CLK_EN,
        );

        // CSI D-PHY clock source = PLL_F20M (0), toggle config clock reset.
        let ctrl03 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_PERI_CLK_CTRL03_OFFSET)
            & !regs::HP_SYS_CLKRST_MIPI_CSI_DPHY_CLK_SRC_SEL_MASK;
        clkrst.write::<u32>(regs::HP_SYS_CLKRST_PERI_CLK_CTRL03_OFFSET, ctrl03);
        clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_PERI_CLK_CTRL03_OFFSET,
            ctrl03 | regs::HP_SYS_CLKRST_MIPI_CSI_DPHY_CFG_CLK_EN,
        );

        // Reset CSI Host, CSI Bridge, and ISP cleanly (never touch GDMA global reset because DSI CH1 is active).
        let rst = clkrst.read::<u32>(regs::HP_SYS_CLKRST_HP_RST_EN0_OFFSET);
        let csi_isp_rst = regs::HP_SYS_CLKRST_RST_EN_CSI_HOST
            | regs::HP_SYS_CLKRST_RST_EN_CSI_BRG
            | regs::HP_SYS_CLKRST_RST_EN_ISP;
        clkrst.write::<u32>(regs::HP_SYS_CLKRST_HP_RST_EN0_OFFSET, rst | csi_isp_rst);
        clkrst.write::<u32>(regs::HP_SYS_CLKRST_HP_RST_EN0_OFFSET, rst & !csi_isp_rst);

        // Configure CSI D-PHY + Host.
        Self::init_csi_host_and_phy(periph, cfg.data_lanes, hs_freq_sel);

        // Configure CSI Bridge (before enabling it).
        Self::init_csi_bridge(periph, cfg);

        // Configure ISP pipeline (RAW10 RGGB -> RGB565 + sRGB Gamma).
        Self::init_isp(periph, cfg);

        // Ensure DW-GDMA engine is enabled without resetting CH1, and configure CH2.
        Self::init_dw_gdma_ch2(periph);

        Ok(Self {
            periph,
            transfer_qwords: (cfg.width * cfg.height * 16) / 64,
            frame_bytes: (cfg.width * cfg.height * 2) as usize,
        })
    }

    fn init_csi_host_and_phy(periph: &Peripherals, data_lanes: u8, hs_freq_sel: u8) {
        let host = periph.window(regs::CSI_HOST_BASE, regs::CSI_HOST_SIZE);

        // Hold PHY & host in reset/shutdown during D-PHY test register programming.
        host.write::<u32>(regs::CSI_HOST_PHY_SHUTDOWNZ_OFFSET, 0);
        host.write::<u32>(regs::CSI_HOST_DPHY_RSTZ_OFFSET, 0);
        host.write::<u32>(regs::CSI_HOST_CSI2_RESETN_OFFSET, 0);
        host.write::<u32>(regs::CSI_HOST_PHY_TEST_CTRL1_OFFSET, 0);
        host.write::<u32>(regs::CSI_HOST_PHY_TEST_CTRL0_OFFSET, 1);
        host.write::<u32>(regs::CSI_HOST_PHY_TEST_CTRL0_OFFSET, 0);

        // Program D-PHY HS frequency band in register 0x44 (`hs_freq_sel << 1`).
        host.write::<u32>(regs::CSI_HOST_PHY_TEST_CTRL0_OFFSET, 0);
        host.write::<u32>(regs::CSI_HOST_PHY_TEST_CTRL1_OFFSET, (1u32 << 16) | 0x44u32);
        host.write::<u32>(regs::CSI_HOST_PHY_TEST_CTRL0_OFFSET, 1 << 1);
        host.write::<u32>(regs::CSI_HOST_PHY_TEST_CTRL0_OFFSET, 0);
        host.write::<u32>(
            regs::CSI_HOST_PHY_TEST_CTRL1_OFFSET,
            ((hs_freq_sel as u32) << 1) & 0xff,
        );
        host.write::<u32>(regs::CSI_HOST_PHY_TEST_CTRL0_OFFSET, 1 << 1);
        host.write::<u32>(regs::CSI_HOST_PHY_TEST_CTRL0_OFFSET, 0);

        // Release D-PHY & CSI Host resets.
        host.write::<u32>(regs::CSI_HOST_PHY_SHUTDOWNZ_OFFSET, 1);
        host.write::<u32>(regs::CSI_HOST_DPHY_RSTZ_OFFSET, 1);
        host.write::<u32>(regs::CSI_HOST_CSI2_RESETN_OFFSET, 1);

        host.write::<u32>(regs::CSI_HOST_N_LANES_OFFSET, (data_lanes - 1) as u32);
        // Disable VCX (`vcx = 1` means disabled per `mipi_csi_host_ll_enable_virtual_channel_extension`).
        host.write::<u32>(regs::CSI_HOST_VC_EXTENSION_OFFSET, 1);
        host.write::<u32>(regs::CSI_HOST_SCRAMBLING_OFFSET, 0);
    }

    fn init_csi_bridge(periph: &Peripherals, cfg: &CsiCameraConfig) {
        let brg = periph.window(regs::CSI_BRG_BASE, regs::CSI_BRG_SIZE);
        brg.write::<u32>(regs::CSI_BRG_CSI_EN_OFFSET, 0);
        brg.write::<u32>(
            regs::CSI_BRG_FRAME_CFG_OFFSET,
            (cfg.height & 0x0fff) | ((cfg.width & 0x0fff) << 12) | (1u32 << 24),
        );
        brg.write::<u32>(regs::CSI_BRG_BUF_FLOW_CTL_OFFSET, 960);
        brg.write::<u32>(regs::CSI_BRG_DATA_TYPE_CFG_OFFSET, 0x12 | (0x2fu32 << 8));
        brg.write::<u32>(
            regs::CSI_BRG_ENDIAN_MODE_OFFSET,
            u32::from(cfg.byte_swap_en),
        );
        // Burst length = 512, `csi_dma_flow_controller = 1` (bit 17).
        brg.write::<u32>(regs::CSI_BRG_DMA_REQ_CFG_OFFSET, 512 | (1u32 << 17));
        brg.write::<u32>(regs::CSI_BRG_INT_CLR_OFFSET, 0xffff_ffff);
        brg.write::<u32>(regs::CSI_BRG_HOST_CTRL_OFFSET, 0x3);
    }

    fn init_isp(periph: &Peripherals, cfg: &CsiCameraConfig) {
        let clkrst = periph.window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        // Enable 240 MHz clock if needed (`REF_CLK_CTRL1` bit 30), then select PLL240 (2) and div=1 (`div_num = 0`).
        let ref1 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_REF_CLK_CTRL1_OFFSET);
        clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_REF_CLK_CTRL1_OFFSET,
            ref1 | regs::HP_SYS_CLKRST_REF_240M_CLK_EN,
        );
        let ctrl26 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_PERI_CLK_CTRL26_OFFSET);
        clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_PERI_CLK_CTRL26_OFFSET,
            ctrl26 & !regs::HP_SYS_CLKRST_ISP_CLK_DIV_NUM_MASK,
        );
        let ctrl25 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_PERI_CLK_CTRL25_OFFSET)
            & !regs::HP_SYS_CLKRST_ISP_CLK_SRC_SEL_MASK;
        clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_PERI_CLK_CTRL25_OFFSET,
            ctrl25
                | (2u32 << regs::HP_SYS_CLKRST_ISP_CLK_SRC_SEL_SHIFT)
                | regs::HP_SYS_CLKRST_ISP_CLK_EN,
        );

        let isp = periph.window(regs::ISP_BASE, regs::ISP_SIZE);
        // Clear control and mask interrupts (`isp_ll_init`).
        isp.write::<u32>(regs::ISP_CNTL_OFFSET, 0);
        isp.write::<u32>(regs::ISP_INT_CLR_OFFSET, 0xffff_ffff);
        isp.write::<u32>(regs::ISP_INT_ENA_OFFSET, 0);
        isp.write::<u32>(regs::ISP_CLK_EN_OFFSET, 1);

        // Configure frame size `(h - 1, v - 1)`, Bayer order RGGB (`3`), line sync flags.
        let frame_cfg = ((cfg.height - 1) & 0x0fff)
            | (((cfg.width - 1) & 0x0fff) << 12)
            | ((cfg.bayer_order & 0x3) << 27)
            | ((u32::from(cfg.has_line_sync)) << 29)
            | ((u32::from(cfg.has_line_sync)) << 30);
        isp.write::<u32>(regs::ISP_FRAME_CFG_OFFSET, frame_cfg);

        // Program standard sRGB gamma curve on R/G/B channels (`gamma_x = 16 each => power=4`).
        // Four 3-bit exponents per 12 bits: in `gamma_x1`, indices 0..7 sit at shifts `21, 18, ..., 0`.
        let gamma_x: u32 =
            (4 << 21) | (4 << 18) | (4 << 15) | (4 << 12) | (4 << 9) | (4 << 6) | (4 << 3) | 4;
        let y1 = pack_gamma_y(&SRGB_GAMMA_Y[0..4]);
        let y2 = pack_gamma_y(&SRGB_GAMMA_Y[4..8]);
        let y3 = pack_gamma_y(&SRGB_GAMMA_Y[8..12]);
        let y4 = pack_gamma_y(&SRGB_GAMMA_Y[12..16]);

        // R/G/B Y LUT offsets start at `0x78` (stride 0x10 per channel: R=0x78, G=0x88, B=0x98),
        // R/G/B X LUT offsets start at `0xa8` (stride 0x08 per channel: R=0xa8, G=0xb0, B=0xb8).
        for ch in 0..3usize {
            let x_off = regs::ISP_GAMMA_RX1_OFFSET + ch * 8;
            isp.write::<u32>(x_off, gamma_x);
            isp.write::<u32>(x_off + 4, gamma_x);
            let y_off = regs::ISP_GAMMA_RY1_OFFSET + ch * 16;
            isp.write::<u32>(y_off, y1);
            isp.write::<u32>(y_off + 4, y2);
            isp.write::<u32>(y_off + 8, y3);
            isp.write::<u32>(y_off + 12, y4);
        }
        // Latch gamma LUT (`gamma_update = 1`, keep last-segment correction bits 1..3 set).
        isp.write::<u32>(regs::ISP_GAMMA_CTRL_OFFSET, 0x0f);
        while (isp.read::<u32>(regs::ISP_GAMMA_CTRL_OFFSET) & 1) != 0 {
            core::hint::spin_loop();
        }

        // Neutral contrast (128), saturation (128), hue (0).
        isp.write::<u32>(regs::ISP_COLOR_CTRL_OFFSET, (128u32 << 16) | 128u32);
        isp.write::<u32>(regs::ISP_DEMOSAIC_GRAD_RATIO_OFFSET, 0);

        // Shadow update every VSYNC (`shadow_update_sel = 1 << 30`).
        isp.write::<u32>(regs::ISP_SHADOW_REG_CTRL_OFFSET, 1u32 << 30);

        // Input=CSI(`isp_in_src=0`, `mipi_data_en=1`), RAW10(`isp_data_type=1`),
        // Output=RGB565(`isp_out_type=4`), Demosaic+Gamma+RGB2YUV+Color+YUV2RGB enabled.
        let cntl = (1u32 << 0) // MIPI_DATA_EN
            | (1u32 << 6)      // DEMOSAIC_EN
            | (1u32 << 9)      // GAMMA_EN
            | (1u32 << 10)     // RGB2YUV_EN
            | (1u32 << 12)     // COLOR_EN
            | (1u32 << 13)     // YUV2RGB_EN
            | (1u32 << 25)     // ISP_DATA_TYPE = 1 (RAW10)
            | (4u32 << 29); // ISP_OUT_TYPE = 4 (RGB565)
        isp.write::<u32>(regs::ISP_CNTL_OFFSET, cntl);
    }

    fn init_dw_gdma_ch2(periph: &Peripherals) {
        let dma = periph.window(regs::DW_GDMA_BASE, regs::DW_GDMA_SIZE);
        let cfg0 = dma.read::<u32>(regs::DW_GDMA_CFG0_OFFSET);
        if (cfg0 & regs::DW_GDMA_CFG0_DMAC_EN) == 0 {
            dma.write::<u32>(
                regs::DW_GDMA_CFG0_OFFSET,
                regs::DW_GDMA_CFG0_DMAC_EN | regs::DW_GDMA_CFG0_INT_EN,
            );
        }

        // Disable CH2 if previously active, then program contiguous P2M_SRC mode.
        dma.write::<u32>(regs::DW_GDMA_CHEN0_OFFSET, regs::DW_GDMA_CHEN0_CH2_EN_WE);
        // Contiguous src & dst (`src_multblk_type = 0`, `dst_multblk_type = 0`).
        dma.write::<u32>(regs::DW_GDMA_CH2_CFG0_OFFSET, 0);
        // `tt_fc = 4` (P2M_SRC), `hs_sel_src = 0` (HW), `hs_sel_dst = 0` (HW),
        // `src_per = 1` (CSI), `ch_prior = 1`, `src_osr_lmt = 4` (5), `dst_osr_lmt = 4` (5).
        let cfg1 = 4u32 | (1u32 << 7) | (1u32 << 17) | (4u32 << 23) | (4u32 << 27);
        dma.write::<u32>(regs::DW_GDMA_CH2_CFG1_OFFSET, cfg1);

        // `sms = 0` (CSI bridge), `dms = 1` (memory), `sinc = 1` (fixed), `dinc = 0` (incr),
        // `src_tr_width = 3` (64-bit), `dst_tr_width = 3` (64-bit),
        // `src_msize = 8` (512), `dst_msize = 8` (512).
        let ctl0 =
            (1u32 << 2) | (1u32 << 4) | (3u32 << 8) | (3u32 << 11) | (8u32 << 14) | (8u32 << 18);
        dma.write::<u32>(regs::DW_GDMA_CH2_CTL0_OFFSET, ctl0);

        // `arlen_en = 1`, `arlen = 16`, `awlen_en = 1`, `awlen = 16`, `ioc_blktfr = 1`.
        let ctl1 = (1u32 << 6) | (16u32 << 7) | (1u32 << 15) | (16u32 << 16) | (1u32 << 26);
        dma.write::<u32>(regs::DW_GDMA_CH2_CTL1_OFFSET, ctl1);

        dma.write::<u32>(regs::DW_GDMA_CH2_SAR0_OFFSET, regs::MIPI_CSI_BRG_MEM_BASE);
        dma.write::<u32>(regs::DW_GDMA_CH2_SAR1_OFFSET, 0);
        dma.write::<u32>(regs::DW_GDMA_CH2_DAR1_OFFSET, 0);
        dma.write::<u32>(regs::DW_GDMA_CH2_LLP0_OFFSET, 0);
        dma.write::<u32>(regs::DW_GDMA_CH2_LLP1_OFFSET, 0);
        dma.write::<u32>(regs::DW_GDMA_CH2_INTSTATUS_ENABLE0_OFFSET, 0xffff_ffff);
        dma.write::<u32>(regs::DW_GDMA_CH2_INTCLEAR0_OFFSET, 0xffff_ffff);
    }

    /// Enables ISP and MIPI CSI Bridge after arming the first destination buffer.
    pub fn start(&self, initial_dst_phys: usize) -> Result<(), CsiCameraError> {
        self.arm_buffer(initial_dst_phys)?;

        let isp = self.periph.window(regs::ISP_BASE, regs::ISP_SIZE);
        let cntl = isp.read::<u32>(regs::ISP_CNTL_OFFSET);
        isp.write::<u32>(regs::ISP_CNTL_OFFSET, cntl | (1u32 << 1)); // ISP_EN

        let brg = self.periph.window(regs::CSI_BRG_BASE, regs::CSI_BRG_SIZE);
        brg.write::<u32>(regs::CSI_BRG_CSI_EN_OFFSET, 1); // CSI_BRG_EN
        Ok(())
    }

    /// Arms DW-GDMA CH2 to write the next full frame into `dst_phys` (64-byte aligned PSRAM/SRAM).
    pub fn arm_buffer(&self, dst_phys: usize) -> Result<(), CsiCameraError> {
        if (dst_phys & (regs::CACHE_LINE_SIZE - 1)) != 0 {
            return Err(CsiCameraError::InvalidBuffer);
        }
        let dma = self.periph.window(regs::DW_GDMA_BASE, regs::DW_GDMA_SIZE);
        dma.write::<u32>(regs::DW_GDMA_CH2_INTCLEAR0_OFFSET, 0xffff_ffff);
        dma.write::<u32>(regs::DW_GDMA_CH2_SAR0_OFFSET, regs::MIPI_CSI_BRG_MEM_BASE);
        dma.write::<u32>(regs::DW_GDMA_CH2_DAR0_OFFSET, dst_phys as u32);
        dma.write::<u32>(regs::DW_GDMA_CH2_BLOCK_TS0_OFFSET, self.transfer_qwords - 1);
        fence(Ordering::SeqCst);
        dma.write::<u32>(
            regs::DW_GDMA_CHEN0_OFFSET,
            regs::DW_GDMA_CHEN0_CH2_EN | regs::DW_GDMA_CHEN0_CH2_EN_WE,
        );
        Ok(())
    }

    /// Returns `true` if DW-GDMA CH2 has finished writing the armed frame.
    pub fn poll_frame_ready(&self) -> Result<bool, CsiCameraError> {
        let dma = self.periph.window(regs::DW_GDMA_BASE, regs::DW_GDMA_SIZE);
        let st = dma.read::<u32>(regs::DW_GDMA_CH2_INTSTATUS0_OFFSET);
        // Bits 5..=13 and bit 31 indicate bus/LLI/abort errors.
        let err_bits = st & ((0x1ffu32 << 5) | (1u32 << 31));
        if err_bits != 0 {
            dma.write::<u32>(regs::DW_GDMA_CH2_INTCLEAR0_OFFSET, 0xffff_ffff);
            return Err(CsiCameraError::DmaError(st));
        }
        // `DMA_TFR_DONE` (bit 1) or `BLOCK_TFR_DONE` (bit 0) + channel auto-disabled.
        let chen = dma.read::<u32>(regs::DW_GDMA_CHEN0_OFFSET);
        if (st & 0x3) != 0 || (chen & regs::DW_GDMA_CHEN0_CH2_EN) == 0 {
            dma.write::<u32>(regs::DW_GDMA_CH2_INTCLEAR0_OFFSET, 0xffff_ffff);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Invalidate L1+L2 caches covering the freshly DMA-written buffer at `dst_phys`.
    pub fn sync_buffer_for_cpu(&self, dst_phys: usize) {
        self.periph.dcache_invalidate(dst_phys, self.frame_bytes);
    }

    /// Reads raw CSI bridge interrupt flags for diagnostics (non-destructive).
    pub fn bridge_int_raw(&self) -> u32 {
        self.periph
            .window(regs::CSI_BRG_BASE, regs::CSI_BRG_SIZE)
            .read::<u32>(regs::CSI_BRG_INT_RAW_OFFSET)
    }

    /// Stops CSI Bridge, DW-GDMA CH2, ISP, and CSI peripheral clocks cleanly without affecting DSI.
    pub fn stop(&self) {
        let brg = self.periph.window(regs::CSI_BRG_BASE, regs::CSI_BRG_SIZE);
        brg.write::<u32>(regs::CSI_BRG_CSI_EN_OFFSET, 0);
        brg.write::<u32>(regs::CSI_BRG_HOST_CTRL_OFFSET, 0);

        let dma = self.periph.window(regs::DW_GDMA_BASE, regs::DW_GDMA_SIZE);
        if (dma.read::<u32>(regs::DW_GDMA_CHEN0_OFFSET) & regs::DW_GDMA_CHEN0_CH2_EN) != 0 {
            dma.write::<u32>(
                regs::DW_GDMA_CHEN1_OFFSET,
                regs::DW_GDMA_CHEN1_CH2_ABORT | regs::DW_GDMA_CHEN1_CH2_ABORT_WE,
            );
            for _ in 0..50_000 {
                if (dma.read::<u32>(regs::DW_GDMA_CHEN1_OFFSET) & regs::DW_GDMA_CHEN1_CH2_ABORT)
                    == 0
                    && (dma.read::<u32>(regs::DW_GDMA_CHEN0_OFFSET) & regs::DW_GDMA_CHEN0_CH2_EN)
                        == 0
                {
                    break;
                }
                core::hint::spin_loop();
            }
            dma.write::<u32>(regs::DW_GDMA_CHEN0_OFFSET, regs::DW_GDMA_CHEN0_CH2_EN_WE);
        }
        dma.write::<u32>(regs::DW_GDMA_CH2_INTCLEAR0_OFFSET, 0xffff_ffff);

        let isp = self.periph.window(regs::ISP_BASE, regs::ISP_SIZE);
        isp.write::<u32>(regs::ISP_CNTL_OFFSET, 0);
        isp.write::<u32>(regs::ISP_CLK_EN_OFFSET, 0);

        let host = self.periph.window(regs::CSI_HOST_BASE, regs::CSI_HOST_SIZE);
        host.write::<u32>(regs::CSI_HOST_CSI2_RESETN_OFFSET, 0);
        host.write::<u32>(regs::CSI_HOST_DPHY_RSTZ_OFFSET, 0);
        host.write::<u32>(regs::CSI_HOST_PHY_SHUTDOWNZ_OFFSET, 0);

        let clkrst = self
            .periph
            .window(regs::HP_SYS_CLKRST_BASE, regs::HP_SYS_CLKRST_SIZE);
        let clk1 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET);
        clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_SOC_CLK_CTRL1_OFFSET,
            clk1 & !(regs::HP_SYS_CLKRST_CSI_BRG_SYS_CLK_EN
                | regs::HP_SYS_CLKRST_CSI_HOST_SYS_CLK_EN),
        );
        let ctrl25 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_PERI_CLK_CTRL25_OFFSET);
        clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_PERI_CLK_CTRL25_OFFSET,
            ctrl25 & !regs::HP_SYS_CLKRST_ISP_CLK_EN,
        );
        let ctrl03 = clkrst.read::<u32>(regs::HP_SYS_CLKRST_PERI_CLK_CTRL03_OFFSET);
        clkrst.write::<u32>(
            regs::HP_SYS_CLKRST_PERI_CLK_CTRL03_OFFSET,
            ctrl03 & !regs::HP_SYS_CLKRST_MIPI_CSI_DPHY_CFG_CLK_EN,
        );
    }

    /// Expected RGB565 frame buffer size in bytes.
    pub const fn frame_bytes(&self) -> usize {
        self.frame_bytes
    }

    /// Nominal transfer size in 64-bit DW-GDMA beats (`1920*1080*16/64 = 518_400`).
    pub const fn expected_qwords() -> u32 {
        CSI_TRANSFER_QWORDS
    }
}

const fn pack_gamma_y(pts: &[u8]) -> u32 {
    ((pts[0] as u32) << 24) | ((pts[1] as u32) << 16) | ((pts[2] as u32) << 8) | (pts[3] as u32)
}

const fn hs_freq_sel_for_mbps(mbps: u32) -> Option<u8> {
    match mbps {
        80..=89 => Some(0x00),
        90..=99 => Some(0x10),
        100..=109 => Some(0x20),
        110..=119 => Some(0x30),
        120..=129 => Some(0x01),
        130..=139 => Some(0x11),
        140..=149 => Some(0x21),
        150..=159 => Some(0x31),
        160..=169 => Some(0x02),
        170..=179 => Some(0x12),
        180..=199 => Some(0x22),
        200..=219 => Some(0x32),
        220..=239 => Some(0x03),
        240..=249 => Some(0x13),
        250..=269 => Some(0x23),
        270..=299 => Some(0x33),
        300..=329 => Some(0x04),
        330..=359 => Some(0x14),
        360..=399 => Some(0x24),
        400..=449 => Some(0x34),
        450..=499 => Some(0x05),
        500..=549 => Some(0x15),
        550..=599 => Some(0x07),
        600..=649 => Some(0x17),
        650..=699 => Some(0x08),
        700..=749 => Some(0x18),
        750..=799 => Some(0x09),
        800..=849 => Some(0x19),
        850..=899 => Some(0x29),
        900..=949 => Some(0x39),
        950..=999 => Some(0x0a),
        1000..=1049 => Some(0x1a),
        1050..=1099 => Some(0x2a),
        1100..=1149 => Some(0x3a),
        1150..=1199 => Some(0x0b),
        1200..=1249 => Some(0x1b),
        1250..=1299 => Some(0x2b),
        1300..=1349 => Some(0x3b),
        1350..=1399 => Some(0x0c),
        1400..=1449 => Some(0x1c),
        1450..=1499 => Some(0x2c),
        1500..=1549 => Some(0x3c),
        _ => None,
    }
}
