//! ESP32-P4 HP-core physical register addresses and bit fields (rev3 / `hw_ver3`).

/// Core-local CLIC base address (self-core alias on both HP Core 0 and HP Core 1).
pub const CLIC_BASE: usize = 0x2080_0000;
/// Core-local CLIC per-interrupt control block (`CLIC_BASE + 0x1000`).
pub const CLIC_CTRL_BASE: usize = 0x2080_1000;
/// CLIC window size covering `CLIC_INT_CONFIG` and lines `0..48`.
pub const CLIC_SIZE: usize = 0x1100;
/// CLIC control sub-window size covering lines `0..48`.
pub const CLIC_CTRL_SIZE: usize = 0x100;

/// CLIC global configuration register offset (`NLBITS = 3` encoded as `6`).
pub const CLIC_INT_CONFIG_OFFSET: usize = 0x0;
/// Encode `NLBITS = 3` in `CLIC_INT_CONFIG_REG`.
pub const CLIC_INT_CONFIG_NLBITS_3: u32 = 6;
/// Non-vectored, active-high level-triggered, machine-mode CLIC entry at level 1 (masked).
pub const CLIC_ENTRY_LEVEL_MASKED: u32 = 0x80c0_0000;
/// Non-vectored, active-high level-triggered, machine-mode CLIC entry at level 1 (enabled).
pub const CLIC_ENTRY_LEVEL_ENABLED: u32 = 0x80c0_0100;

/// Interrupt Matrix base for HP Core 0.
pub const INTMTX_CORE0_BASE: usize = 0x500D_6000;
/// Interrupt Matrix base for HP Core 1.
pub const INTMTX_CORE1_BASE: usize = 0x500D_6800;
/// Interrupt Matrix window size per core.
pub const INTMTX_SIZE: usize = 0x800;

/// Interrupt Matrix source index for UART0.
pub const INTMTX_SRC_UART0: usize = 31;
/// Interrupt Matrix source index for SYSTIMER Target 0 (Core 0 oneshot alarm).
pub const INTMTX_SRC_SYSTIMER_TARGET0: usize = 53;
/// Interrupt Matrix source index for SYSTIMER Target 1 (52-bit counter epoch checkpoint).
pub const INTMTX_SRC_SYSTIMER_TARGET1: usize = 54;
/// Interrupt Matrix source index for SYSTIMER Target 2 (Core 1 oneshot alarm).
pub const INTMTX_SRC_SYSTIMER_TARGET2: usize = 55;
/// Interrupt Matrix source index for CPU-to-CPU software interrupt 0.
pub const INTMTX_SRC_CPU_FROM_CPU_0: usize = 79;
/// Interrupt Matrix source index for CPU-to-CPU software interrupt 1.
pub const INTMTX_SRC_CPU_FROM_CPU_1: usize = 80;
/// Interrupt Matrix source index for ASSIST_DEBUG / CPU bus monitor.
pub const INTMTX_SRC_ASSIST_DEBUG: usize = 127;

/// UART0 register base (wired to USB-UART bridge on ESP32-P4 DevKit).
pub const UART0_BASE: usize = 0x500C_A000;
pub const UART0_SIZE: usize = 0x100;
pub const UART_FIFO_OFFSET: usize = 0x00;
pub const UART_INT_RAW_OFFSET: usize = 0x04;
pub const UART_INT_ST_OFFSET: usize = 0x08;
pub const UART_INT_ENA_OFFSET: usize = 0x0c;
pub const UART_INT_CLR_OFFSET: usize = 0x10;
pub const UART_STATUS_OFFSET: usize = 0x1c;
pub const UART_CONF1_OFFSET: usize = 0x24;
pub const UART_RXFIFO_FULL_INT: u32 = 1 << 0;
pub const UART_PARITY_ERR_INT: u32 = 1 << 2;
pub const UART_FRM_ERR_INT: u32 = 1 << 3;
pub const UART_RXFIFO_OVF_INT: u32 = 1 << 4;
pub const UART_INT_ALL_MASK: u32 = 0x000f_ffff;
pub const UART_RXFIFO_FULL_THRHD_MASK: u32 = 0xff;
pub const UART_RXFIFO_CNT_MASK: u32 = 0xff;
pub const UART_TXFIFO_CNT_SHIFT: u32 = 16;
pub const UART_TXFIFO_CNT_MASK: u32 = 0xff;
/// Hardware UART TX FIFO capacity is 128 bytes; keep headroom before pushing.
pub const UART_TXFIFO_SAFE_LIMIT: u32 = 120;

/// Timer Group 0 register base.
pub const TIMG0_BASE: usize = 0x500C_2000;
/// Timer Group 1 register base.
pub const TIMG1_BASE: usize = 0x500C_3000;
pub const TIMG_SIZE: usize = 0x100;
pub const TIMG_WDTCONFIG0_OFFSET: usize = 0x48;
pub const TIMG_WDTWPROTECT_OFFSET: usize = 0x64;
pub const TIMG_WDT_EN: u32 = 1 << 31;
pub const TIMG_WDT_CONF_UPDATE_EN: u32 = 1 << 22;
pub const TIMG_WDT_FLASHBOOT_MOD_EN: u32 = 1 << 14;

/// SYSTIMER register base.
pub const SYSTIMER_BASE: usize = 0x500E_2000;
pub const SYSTIMER_SIZE: usize = 0x100;
pub const SYSTIMER_CONF_OFFSET: usize = 0x00;
pub const SYSTIMER_UNIT0_OP_OFFSET: usize = 0x04;
pub const SYSTIMER_TARGET0_HI_OFFSET: usize = 0x1c;
pub const SYSTIMER_TARGET0_LO_OFFSET: usize = 0x20;
pub const SYSTIMER_TARGET1_HI_OFFSET: usize = 0x24;
pub const SYSTIMER_TARGET1_LO_OFFSET: usize = 0x28;
pub const SYSTIMER_TARGET2_HI_OFFSET: usize = 0x2c;
pub const SYSTIMER_TARGET2_LO_OFFSET: usize = 0x30;
pub const SYSTIMER_TARGET0_CONF_OFFSET: usize = 0x34;
pub const SYSTIMER_TARGET1_CONF_OFFSET: usize = 0x38;
pub const SYSTIMER_TARGET2_CONF_OFFSET: usize = 0x3c;
pub const SYSTIMER_UNIT0_VALUE_HI_OFFSET: usize = 0x40;
pub const SYSTIMER_UNIT0_VALUE_LO_OFFSET: usize = 0x44;
pub const SYSTIMER_COMP0_LOAD_OFFSET: usize = 0x50;
pub const SYSTIMER_COMP1_LOAD_OFFSET: usize = 0x54;
pub const SYSTIMER_COMP2_LOAD_OFFSET: usize = 0x58;
pub const SYSTIMER_INT_ENA_OFFSET: usize = 0x64;
pub const SYSTIMER_INT_CLR_OFFSET: usize = 0x6c;
pub const SYSTIMER_UNIT0_WORK_EN: u32 = 1 << 30;
pub const SYSTIMER_TARGET0_WORK_EN: u32 = 1 << 24;
pub const SYSTIMER_TARGET1_WORK_EN: u32 = 1 << 23;
pub const SYSTIMER_TARGET2_WORK_EN: u32 = 1 << 22;
pub const SYSTIMER_UNIT0_UPDATE: u32 = 1 << 30;
pub const SYSTIMER_UNIT0_VALUE_VALID: u32 = 1 << 29;

/// HP System register base (cross-core interrupts, stall status, and error response).
pub const HP_SYS_BASE: usize = 0x500E_5000;
pub const HP_SYS_SIZE: usize = 0x200;
pub const HP_SYS_CPU_INT_FROM_CPU_0_OFFSET: usize = 0x10;
pub const HP_SYS_CPU_INT_FROM_CPU_1_OFFSET: usize = 0x14;
pub const HP_SYS_CPU_CORESTALLED_ST_OFFSET: usize = 0x64;
pub const HP_SYS_CORE1_CORESTALLED_ST: u32 = 1 << 1;
pub const HP_SYS_CORE_ERR_RESP_DIS_OFFSET: usize = 0x1a4;
pub const HP_SYS_CORE_ERR_RESP_DIS_ALL: u32 = 0x7;

/// HP System Clock & Reset register base.
pub const HP_SYS_CLKRST_BASE: usize = 0x500E_6000;
pub const HP_SYS_CLKRST_SIZE: usize = 0x100;
pub const HP_SYS_CLKRST_ROOT_CLK_CTRL0_OFFSET: usize = 0x04;
pub const HP_SYS_CLKRST_SOC_CLK_DIV_UPDATE: u32 = 1 << 4;
pub const HP_SYS_CLKRST_CPU_CLK_DIV_NUM_SHIFT: u32 = 5;
pub const HP_SYS_CLKRST_CPU_CLK_DIV_NUM_MASK: u32 = 0xff << HP_SYS_CLKRST_CPU_CLK_DIV_NUM_SHIFT;
pub const HP_SYS_CLKRST_CPU_CLK_DIV_NUMERATOR_SHIFT: u32 = 13;
pub const HP_SYS_CLKRST_CPU_CLK_DIV_NUMERATOR_MASK: u32 =
    0xff << HP_SYS_CLKRST_CPU_CLK_DIV_NUMERATOR_SHIFT;
pub const HP_SYS_CLKRST_CPU_CLK_DIV_DENOMINATOR_SHIFT: u32 = 21;
pub const HP_SYS_CLKRST_CPU_CLK_DIV_DENOMINATOR_MASK: u32 =
    0xff << HP_SYS_CLKRST_CPU_CLK_DIV_DENOMINATOR_SHIFT;
pub const HP_SYS_CLKRST_ROOT_CLK_CTRL1_OFFSET: usize = 0x08;
pub const HP_SYS_CLKRST_MEM_CLK_DIV_NUM_SHIFT: u32 = 0;
pub const HP_SYS_CLKRST_MEM_CLK_DIV_NUM_MASK: u32 = 0xff << HP_SYS_CLKRST_MEM_CLK_DIV_NUM_SHIFT;
pub const HP_SYS_CLKRST_SYS_CLK_DIV_NUM_SHIFT: u32 = 24;
pub const HP_SYS_CLKRST_SYS_CLK_DIV_NUM_MASK: u32 = 0xff << HP_SYS_CLKRST_SYS_CLK_DIV_NUM_SHIFT;
pub const HP_SYS_CLKRST_ROOT_CLK_CTRL2_OFFSET: usize = 0x0c;
pub const HP_SYS_CLKRST_APB_CLK_DIV_NUM_SHIFT: u32 = 16;
pub const HP_SYS_CLKRST_APB_CLK_DIV_NUM_MASK: u32 = 0xff << HP_SYS_CLKRST_APB_CLK_DIV_NUM_SHIFT;
pub const HP_SYS_CLKRST_SOC_CLK_CTRL0_OFFSET: usize = 0x14;
pub const HP_SYS_CLKRST_CORE1_CPU_CLK_EN: u32 = 1 << 4;
pub const HP_SYS_CLKRST_PSRAM_SYS_CLK_EN: u32 = 1 << 31;
pub const HP_SYS_CLKRST_SOC_CLK_CTRL2_OFFSET: usize = 0x1c;
pub const HP_SYS_CLKRST_PERI_CLK_CTRL00_OFFSET: usize = 0x30;
pub const HP_SYS_CLKRST_PSRAM_CLK_SRC_SEL_SHIFT: u32 = 12;
pub const HP_SYS_CLKRST_PSRAM_CLK_SRC_SEL_MASK: u32 = 0x3 << HP_SYS_CLKRST_PSRAM_CLK_SRC_SEL_SHIFT;
pub const HP_SYS_CLKRST_PSRAM_PLL_CLK_EN: u32 = 1 << 14;
pub const HP_SYS_CLKRST_PSRAM_CORE_CLK_EN: u32 = 1 << 15;
pub const HP_SYS_CLKRST_PSRAM_CORE_CLK_DIV_NUM_SHIFT: u32 = 16;
pub const HP_SYS_CLKRST_PSRAM_CORE_CLK_DIV_NUM_MASK: u32 =
    0xff << HP_SYS_CLKRST_PSRAM_CORE_CLK_DIV_NUM_SHIFT;
pub const HP_SYS_CLKRST_PERI_CLK_CTRL21_OFFSET: usize = 0x98;
pub const HP_SYS_CLKRST_ANA_PLL_CTRL0_OFFSET: usize = 0xbc;
pub const HP_SYS_CLKRST_MSPI_CAL_END: u32 = 1 << 8;
pub const HP_SYS_CLKRST_MSPI_CAL_STOP: u32 = 1 << 9;
pub const HP_SYS_CLKRST_HP_RST_EN0_OFFSET: usize = 0xc0;
pub const HP_SYS_CLKRST_RST_EN_CORE1_GLOBAL: u32 = 1 << 8;
pub const HP_SYS_CLKRST_RST_EN_DUAL_MSPI_AXI: u32 = 1 << 23;
pub const HP_SYS_CLKRST_RST_EN_DUAL_MSPI_APB: u32 = 1 << 25;
pub const HP_SYS_CLKRST_CPU_WAITI_CTRL0_OFFSET: usize = 0xf4;
pub const HP_SYS_CLKRST_CORE1_WAITI_ICG_EN: u32 = 1 << 1;
pub const HP_SYS_CLKRST_SYSTIMER_APB_CLK_EN: u32 = 1 << 23;
pub const HP_SYS_CLKRST_SYSTIMER_CLK_SRC_SEL: u32 = 1 << 29;
pub const HP_SYS_CLKRST_SYSTIMER_CLK_EN: u32 = 1 << 30;

/// LP System register base (Core 1 boot address).
pub const LP_SYS_BASE: usize = 0x5011_0000;
pub const LP_SYS_SIZE: usize = 0x200;
pub const LP_SYS_BOOT_ADDR_HP_CORE1_OFFSET: usize = 0x164;

/// LP Clock & Reset register base.
pub const LP_CLKRST_BASE: usize = 0x5011_1000;
pub const LP_CLKRST_SIZE: usize = 0x100;
pub const LP_CLKRST_HP_CLK_CTRL_OFFSET: usize = 0x40;
pub const LP_CLKRST_HP_ROOT_CLK_SRC_SEL_MASK: u32 = 0x3;
pub const LP_CLKRST_HP_ROOT_CLK_SRC_XTAL: u32 = 0;
pub const LP_CLKRST_HP_ROOT_CLK_SRC_CPLL: u32 = 1;
pub const LP_CLKRST_HP_MPLL_500M_CLK_EN: u32 = 1 << 28;

/// PMU register base (CPU software stall, external LDOs, and RF/MSPI power control).
pub const PMU_BASE: usize = 0x5011_5000;
pub const PMU_SIZE: usize = 0x300;
pub const PMU_RF_PWC_OFFSET: usize = 0x15c;
pub const PMU_MSPI_PHY_XPD: u32 = 1 << 24;
/// Internal LDO VO2 (`ldo_unit = 1`, `ext_ldo[3]` = `P1_0P1A`) powering PSRAM + MPLL.
pub const PMU_EXT_LDO_VO2_OFFSET: usize = 0x1d0;
pub const PMU_EXT_LDO_VO2_ANA_OFFSET: usize = 0x1d4;
pub const PMU_EXT_LDO_FORCE_TIEH_SEL: u32 = 1 << 7;
pub const PMU_EXT_LDO_XPD: u32 = 1 << 8;
pub const PMU_EXT_LDO_TIEH_SEL_MASK: u32 = 0x7 << 9;
pub const PMU_EXT_LDO_TIEH: u32 = 1 << 14;
pub const PMU_EXT_LDO_ANA_MUL_SHIFT: u32 = 23;
pub const PMU_EXT_LDO_ANA_MUL_MASK: u32 = 0x7 << PMU_EXT_LDO_ANA_MUL_SHIFT;
pub const PMU_EXT_LDO_ANA_EN_VDET: u32 = 1 << 26;
pub const PMU_EXT_LDO_ANA_DREF_SHIFT: u32 = 28;
pub const PMU_EXT_LDO_ANA_DREF_MASK: u32 = 0xf << PMU_EXT_LDO_ANA_DREF_SHIFT;
pub const PMU_CPU_SW_STALL_OFFSET: usize = 0x200;
pub const PMU_HPCORE1_STALL_SHIFT: u32 = 16;
pub const PMU_HPCORE1_STALL_MASK: u32 = 0xff << PMU_HPCORE1_STALL_SHIFT;
pub const PMU_STALL_CODE_UNSTALL: u32 = 0xff;

/// eFuse controller register base (chip wafer revision and LDO calibration).
pub const EFUSE_BASE: usize = 0x5012_D000;
pub const EFUSE_SIZE: usize = 0x200;
pub const EFUSE_RD_MAC_SYS_2_OFFSET: usize = 0x4c;
pub const EFUSE_RD_MAC_SYS_3_OFFSET: usize = 0x50;
pub const EFUSE_WAFER_VERSION_MINOR_MASK: u32 = 0x0f;
pub const EFUSE_WAFER_VERSION_MAJOR_LO_SHIFT: u32 = 4;
pub const EFUSE_WAFER_VERSION_MAJOR_LO_MASK: u32 = 0x03;
pub const EFUSE_WAFER_VERSION_MAJOR_HI_SHIFT: u32 = 23;
pub const EFUSE_LDO_VO2_DREF_SHIFT: u32 = 28;
pub const EFUSE_LDO_VO2_DREF_MASK: u32 = 0x0f;
pub const EFUSE_LDO_VO2_MUL_SHIFT: u32 = 3;
pub const EFUSE_LDO_VO2_MUL_MASK: u32 = 0x07;

/// ASSIST_DEBUG / CPU bus monitor register base (hardware stack guard).
pub const ASSIST_DEBUG_BASE: usize = 0x3FF0_6000;
pub const ASSIST_DEBUG_SIZE: usize = 0x200;
pub const ASSIST_DEBUG_CORE_STRIDE: usize = 0x80;
pub const ASSIST_DEBUG_INTR_ENA_OFFSET: usize = 0x00;
pub const ASSIST_DEBUG_INTR_RAW_OFFSET: usize = 0x04;
pub const ASSIST_DEBUG_INTR_RLS_OFFSET: usize = 0x08;
pub const ASSIST_DEBUG_INTR_CLR_OFFSET: usize = 0x0c;
pub const ASSIST_DEBUG_SP_MIN_OFFSET: usize = 0x38;
pub const ASSIST_DEBUG_SP_MAX_OFFSET: usize = 0x3c;
pub const ASSIST_DEBUG_SP_PC_OFFSET: usize = 0x40;
pub const ASSIST_DEBUG_RCD_EN_OFFSET: usize = 0x44;
pub const ASSIST_DEBUG_SP_SPILL_MIN: u32 = 1 << 8;
pub const ASSIST_DEBUG_SP_SPILL_MAX: u32 = 1 << 9;
pub const ASSIST_DEBUG_SP_SPILL_BOTH: u32 = ASSIST_DEBUG_SP_SPILL_MIN | ASSIST_DEBUG_SP_SPILL_MAX;
pub const ASSIST_DEBUG_RCD_RECORDEN: u32 = 1 << 0;
pub const ASSIST_DEBUG_RCD_PDEBUGEN: u32 = 1 << 1;

/// LP Watchdog & Super Watchdog register base.
pub const LP_WDT_BASE: usize = 0x5011_6000;
pub const LP_WDT_SIZE: usize = 0x100;
pub const LP_WDT_CONFIG0_OFFSET: usize = 0x00;
pub const LP_WDT_CONFIG1_OFFSET: usize = 0x04;
pub const LP_WDT_WPROTECT_OFFSET: usize = 0x18;
pub const LP_WDT_SWD_CONFIG_OFFSET: usize = 0x1c;
pub const LP_WDT_SWD_WPROTECT_OFFSET: usize = 0x20;
pub const LP_WDT_EN: u32 = 1 << 31;
pub const LP_WDT_STG0_SHIFT: u32 = 28;
pub const LP_WDT_STG0_RESET_SYSTEM: u32 = 3;
pub const LP_WDT_FLASHBOOT_MOD_EN: u32 = 1 << 12;
pub const LP_WDT_SWD_DISABLE: u32 = 1 << 30;
pub const LP_WDT_SWD_AUTO_FEED_EN: u32 = 1 << 18;

/// Shared write-protection unlock key for LP_WDT, SWD, and TIMG WDTs.
pub const WDT_WRITE_KEY: u32 = 0x50d8_3aa1;

/// L1/L2 Cache controller register base (rev3 / `hw_ver3`).
pub const CACHE_BASE: usize = 0x3FF1_0000;
pub const CACHE_SIZE: usize = 0x400;
pub const CACHE_SYNC_CTRL_OFFSET: usize = 0x98;
pub const CACHE_SYNC_MAP_OFFSET: usize = 0x9c;
pub const CACHE_SYNC_ADDR_OFFSET: usize = 0xa0;
pub const CACHE_SYNC_SIZE_OFFSET: usize = 0xa4;
pub const CACHE_INVALIDATE_ENA: u32 = 1 << 0;
pub const CACHE_WRITEBACK_ENA: u32 = 1 << 2;
pub const CACHE_WRITEBACK_INVALIDATE_ENA: u32 = 1 << 3;
pub const CACHE_SYNC_DONE: u32 = 1 << 4;
pub const CACHE_MAP_L1_DCACHE: u32 = 1 << 4;
pub const CACHE_MAP_L2_CACHE: u32 = 1 << 5;
pub const CACHE_LINE_SIZE: usize = 64;

/// Cached internal HP SRAM (L2MEM) physical range.
pub const HP_SRAM_CACHED_START: usize = 0x4FF0_0000;
pub const HP_SRAM_CACHED_END: usize = 0x4FFC_0000;
/// External PSRAM cached XIP window (`SOC_EXTRAM`).
pub const PSRAM_CACHED_START: usize = 0x4800_0000;
pub const PSRAM_CACHED_END: usize = 0x4C00_0000;
/// Fixed hardware offset from cached memory to its non-cacheable alias (`SOC_NON_CACHEABLE_OFFSET`).
pub const NON_CACHEABLE_OFFSET: usize = 0x4000_0000;
/// Non-cacheable alias for internal HP SRAM (`0x8FF0_0000..0x8FFC_0000`).
pub const HP_SRAM_UNCACHED_START: usize = HP_SRAM_CACHED_START + NON_CACHEABLE_OFFSET;
pub const HP_SRAM_UNCACHED_END: usize = HP_SRAM_CACHED_END + NON_CACHEABLE_OFFSET;
/// Non-cacheable alias for external PSRAM (`0x8800_0000..0x8C00_0000`).
pub const PSRAM_UNCACHED_START: usize = PSRAM_CACHED_START + NON_CACHEABLE_OFFSET;
pub const PSRAM_UNCACHED_END: usize = PSRAM_CACHED_END + NON_CACHEABLE_OFFSET;

/// LP Peripheral Clock & Reset register base (`LPPERI`).
pub const LPPERI_BASE: usize = 0x5012_0000;
pub const LPPERI_SIZE: usize = 0x100;
pub const LPPERI_CLK_EN_OFFSET: usize = 0x00;
pub const LPPERI_CK_EN_LP_I2CMST: u32 = 1 << 27;

/// Analog I2C Master register base (`I2C_ANA_MST`, used for MPLL configuration).
pub const I2C_ANA_MST_BASE: usize = 0x5012_4000;
pub const I2C_ANA_MST_SIZE: usize = 0x100;
pub const I2C_ANA_MST_I2C0_CTRL_OFFSET: usize = 0x00;
pub const I2C_ANA_MST_ANA_CONF1_OFFSET: usize = 0x1c;
pub const I2C_ANA_MST_ANA_CONF2_OFFSET: usize = 0x20;
pub const I2C_ANA_MST_CLK160M_OFFSET: usize = 0x34;
pub const I2C_ANA_MST_CLK_SEL_160M: u32 = 1 << 0;
pub const I2C_ANA_MST_ANA_CONF_MASK: u32 = 0x00ff_ffff;
pub const I2C_ANA_MST_MSPI_XTAL_SEL: u32 = 1 << 9;
pub const I2C_ANA_MST_BUSY: u32 = 1 << 25;
pub const I2C_ANA_MST_WR_CNTL: u32 = 1 << 24;
pub const I2C_ANA_MST_DATA_SHIFT: u32 = 16;
pub const I2C_ANA_MST_ADDR_SHIFT: u32 = 8;

/// IOMUX MSPI pin control register base (PSRAM pad drive, DQS phase, and delaylines).
pub const IOMUX_MSPI_PIN_BASE: usize = 0x500E_1200;
pub const IOMUX_MSPI_PIN_SIZE: usize = 0x100;
pub const IOMUX_MSPI_PSRAM_GROUP0_OFFSET: usize = 0x1c;
pub const IOMUX_MSPI_PSRAM_GROUP0_COUNT: usize = 8;
pub const IOMUX_MSPI_PSRAM_DQS0_OFFSET: usize = 0x3c;
pub const IOMUX_MSPI_PSRAM_GROUP1_OFFSET: usize = 0x40;
pub const IOMUX_MSPI_PSRAM_GROUP1_COUNT: usize = 10;
pub const IOMUX_MSPI_PSRAM_DQS1_OFFSET: usize = 0x68;
pub const IOMUX_MSPI_PIN_DLC_SHIFT: u32 = 4;
pub const IOMUX_MSPI_PIN_DLC_MASK: u32 = 0xf << IOMUX_MSPI_PIN_DLC_SHIFT;
pub const IOMUX_MSPI_PIN_DRV_SHIFT: u32 = 12;
pub const IOMUX_MSPI_PIN_DRV_MASK: u32 = 0x3 << IOMUX_MSPI_PIN_DRV_SHIFT;
pub const IOMUX_MSPI_DQS_XPD: u32 = 1 << 0;
pub const IOMUX_MSPI_DQS_PHASE_SHIFT: u32 = 1;
pub const IOMUX_MSPI_DQS_PHASE_MASK: u32 = 0x3 << IOMUX_MSPI_DQS_PHASE_SHIFT;
pub const IOMUX_MSPI_DQS_DELAY_90_SHIFT: u32 = 7;
pub const IOMUX_MSPI_DQS_DELAY_90_MASK: u32 = 0xf << IOMUX_MSPI_DQS_DELAY_90_SHIFT;
pub const IOMUX_MSPI_DQS_DRV_SHIFT: u32 = 15;
pub const IOMUX_MSPI_DQS_DRV_MASK: u32 = 0x3 << IOMUX_MSPI_DQS_DRV_SHIFT;
pub const IOMUX_MSPI_DQS_DELAY_270_SHIFT: u32 = 17;
pub const IOMUX_MSPI_DQS_DELAY_270_MASK: u32 = 0xf << IOMUX_MSPI_DQS_DELAY_270_SHIFT;

/// PSRAM MSPI0 (`SPIMEM2`) XIP controller and PSRAM MMU register base.
pub const PSRAM_MSPI0_BASE: usize = 0x5008_E000;
pub const PSRAM_MSPI0_SIZE: usize = 0x400;
pub const SPIMEM2_CTRL1_OFFSET: usize = 0x0c;
pub const SPIMEM2_AR_SPLICE_EN: u32 = 1 << 25;
pub const SPIMEM2_AW_SPLICE_EN: u32 = 1 << 26;
pub const SPIMEM2_CACHE_FCTRL_OFFSET: usize = 0x3c;
pub const SPIMEM2_AXI_REQ_EN: u32 = 1 << 0;
pub const SPIMEM2_CLOSE_AXI_INF_EN: u32 = 1 << 31;
pub const SPIMEM2_CACHE_SCTRL_OFFSET: usize = 0x40;
pub const SPIMEM2_USR_SADDR_4BYTE: u32 = 1 << 0;
pub const SPIMEM2_USR_WR_SRAM_DUMMY: u32 = 1 << 3;
pub const SPIMEM2_USR_RD_SRAM_DUMMY: u32 = 1 << 4;
pub const SPIMEM2_USR_RCMD: u32 = 1 << 5;
pub const SPIMEM2_SRAM_RDUMMY_SHIFT: u32 = 6;
pub const SPIMEM2_SRAM_RDUMMY_MASK: u32 = 0x3f << SPIMEM2_SRAM_RDUMMY_SHIFT;
pub const SPIMEM2_SRAM_ADDR_BITLEN_SHIFT: u32 = 14;
pub const SPIMEM2_SRAM_ADDR_BITLEN_MASK: u32 = 0x3f << SPIMEM2_SRAM_ADDR_BITLEN_SHIFT;
pub const SPIMEM2_USR_WCMD: u32 = 1 << 20;
pub const SPIMEM2_SRAM_OCT: u32 = 1 << 21;
pub const SPIMEM2_SRAM_WDUMMY_SHIFT: u32 = 22;
pub const SPIMEM2_SRAM_WDUMMY_MASK: u32 = 0x3f << SPIMEM2_SRAM_WDUMMY_SHIFT;
pub const SPIMEM2_SRAM_CMD_OFFSET: usize = 0x44;
pub const SPIMEM2_SDIN_OCT: u32 = 1 << 18;
pub const SPIMEM2_SDOUT_OCT: u32 = 1 << 19;
pub const SPIMEM2_SADDR_OCT: u32 = 1 << 20;
pub const SPIMEM2_SCMD_OCT: u32 = 1 << 21;
pub const SPIMEM2_SDUMMY_WOUT: u32 = 1 << 23;
pub const SPIMEM2_SDIN_HEX: u32 = 1 << 26;
pub const SPIMEM2_SDOUT_HEX: u32 = 1 << 27;
pub const SPIMEM2_SRAM_DRD_CMD_OFFSET: usize = 0x48;
pub const SPIMEM2_SRAM_DWR_CMD_OFFSET: usize = 0x4c;
pub const SPIMEM2_SRAM_CMD_VALUE_MASK: u32 = 0xffff;
pub const SPIMEM2_SRAM_CMD_BITLEN_SHIFT: u32 = 28;
pub const SPIMEM2_SRAM_CMD_BITLEN_MASK: u32 = 0xf << SPIMEM2_SRAM_CMD_BITLEN_SHIFT;
pub const SPIMEM2_SRAM_CLK_OFFSET: usize = 0x50;
pub const SPIMEM2_SCLK_EQU_SYSCLK: u32 = 1 << 31;
pub const SPIMEM2_SCLKCNT_L_SHIFT: u32 = 0;
pub const SPIMEM2_SCLKCNT_H_SHIFT: u32 = 8;
pub const SPIMEM2_SCLKCNT_N_SHIFT: u32 = 16;
pub const SPIMEM2_SMEM_DDR_OFFSET: usize = 0xd8;
pub const SPIMEM2_SMEM_DDR_EN: u32 = 1 << 0;
pub const SPIMEM2_SMEM_VAR_DUMMY: u32 = 1 << 1;
pub const SPIMEM2_SMEM_DDR_RDAT_SWP: u32 = 1 << 2;
pub const SPIMEM2_SMEM_DDR_WDAT_SWP: u32 = 1 << 3;
pub const SPIMEM2_SMEM_ECC_CTRL_OFFSET: usize = 0x174;
pub const SPIMEM2_SMEM_PAGE_SIZE_SHIFT: u32 = 18;
pub const SPIMEM2_SMEM_PAGE_SIZE_MASK: u32 = 0x3 << SPIMEM2_SMEM_PAGE_SIZE_SHIFT;
pub const SPIMEM2_TIMING_CALI_OFFSET: usize = 0x180;
pub const SPIMEM2_DLL_TIMING_CALI: u32 = 1 << 5;
pub const SPIMEM2_SMEM_TIMING_CALI_OFFSET: usize = 0x190;
pub const SPIMEM2_SMEM_DLL_TIMING_CALI: u32 = 1 << 5;
pub const SPIMEM2_SMEM_AC_OFFSET: usize = 0x1a0;
pub const SPIMEM2_SMEM_CS_SETUP: u32 = 1 << 0;
pub const SPIMEM2_SMEM_CS_HOLD: u32 = 1 << 1;
pub const SPIMEM2_SMEM_CS_SETUP_TIME_SHIFT: u32 = 2;
pub const SPIMEM2_SMEM_CS_SETUP_TIME_MASK: u32 = 0x1f << SPIMEM2_SMEM_CS_SETUP_TIME_SHIFT;
pub const SPIMEM2_SMEM_CS_HOLD_TIME_SHIFT: u32 = 7;
pub const SPIMEM2_SMEM_CS_HOLD_TIME_MASK: u32 = 0x1f << SPIMEM2_SMEM_CS_HOLD_TIME_SHIFT;
pub const SPIMEM2_SMEM_CS_HOLD_DELAY_SHIFT: u32 = 25;
pub const SPIMEM2_SMEM_CS_HOLD_DELAY_MASK: u32 = 0x3f << SPIMEM2_SMEM_CS_HOLD_DELAY_SHIFT;
pub const SPIMEM2_SMEM_SPLIT_TRANS_EN: u32 = 1 << 31;
pub const SPIMEM2_MMU_ITEM_CONTENT_OFFSET: usize = 0x37c;
pub const SPIMEM2_MMU_ITEM_INDEX_OFFSET: usize = 0x380;
pub const PSRAM_MMU_PAGE_SIZE: usize = 64 * 1024;
pub const PSRAM_MMU_PADDR_MASK: u32 = 0x3ff;
pub const PSRAM_MMU_ACCESS_PSRAM: u32 = 1 << 10;
pub const PSRAM_MMU_VALID: u32 = 1 << 11;

/// PSRAM MSPI1 (`SPIMEM3`) command controller register base.
pub const PSRAM_MSPI1_BASE: usize = 0x5008_F000;
pub const PSRAM_MSPI1_SIZE: usize = 0x400;
pub const SPIMEM3_CLOCK_OFFSET: usize = 0x14;
pub const SPIMEM3_CLK_EQU_SYSCLK: u32 = 1 << 31;
pub const SPIMEM3_CLKCNT_L_SHIFT: u32 = 0;
pub const SPIMEM3_CLKCNT_H_SHIFT: u32 = 8;
pub const SPIMEM3_CLKCNT_N_SHIFT: u32 = 16;
pub const SPIMEM3_DDR_OFFSET: usize = 0xd4;
pub const SPIMEM3_FMEM_VAR_DUMMY: u32 = 1 << 1;
