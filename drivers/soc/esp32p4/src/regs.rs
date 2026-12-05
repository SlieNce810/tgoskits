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

/// UART0 register base (wired to USB-UART bridge on ESP32-P4 DevKit).
pub const UART0_BASE: usize = 0x500C_A000;
pub const UART0_SIZE: usize = 0x100;
pub const UART_FIFO_OFFSET: usize = 0x00;
pub const UART_STATUS_OFFSET: usize = 0x1c;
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

/// HP System register base (cross-core interrupts and stall status).
pub const HP_SYS_BASE: usize = 0x500E_5000;
pub const HP_SYS_SIZE: usize = 0x100;
pub const HP_SYS_CPU_INT_FROM_CPU_0_OFFSET: usize = 0x10;
pub const HP_SYS_CPU_INT_FROM_CPU_1_OFFSET: usize = 0x14;
pub const HP_SYS_CPU_CORESTALLED_ST_OFFSET: usize = 0x64;
pub const HP_SYS_CORE1_CORESTALLED_ST: u32 = 1 << 1;

/// HP System Clock & Reset register base.
pub const HP_SYS_CLKRST_BASE: usize = 0x500E_6000;
pub const HP_SYS_CLKRST_SIZE: usize = 0x100;
pub const HP_SYS_CLKRST_SOC_CLK_CTRL0_OFFSET: usize = 0x14;
pub const HP_SYS_CLKRST_CORE1_CPU_CLK_EN: u32 = 1 << 4;
pub const HP_SYS_CLKRST_SOC_CLK_CTRL2_OFFSET: usize = 0x1c;
pub const HP_SYS_CLKRST_PERI_CLK_CTRL21_OFFSET: usize = 0x98;
pub const HP_SYS_CLKRST_HP_RST_EN0_OFFSET: usize = 0xc0;
pub const HP_SYS_CLKRST_RST_EN_CORE1_GLOBAL: u32 = 1 << 8;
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

/// PMU register base (CPU software stall control).
pub const PMU_BASE: usize = 0x5011_5000;
pub const PMU_SIZE: usize = 0x300;
pub const PMU_CPU_SW_STALL_OFFSET: usize = 0x200;
pub const PMU_HPCORE1_STALL_SHIFT: u32 = 16;
pub const PMU_HPCORE1_STALL_MASK: u32 = 0xff << PMU_HPCORE1_STALL_SHIFT;
pub const PMU_STALL_CODE_UNSTALL: u32 = 0xff;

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
