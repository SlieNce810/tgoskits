//! HP SRAM and optional external PSRAM ranges for ESP32-P4.

use esp32p4_peripherals::{
    Peripherals,
    psram::{PsramInfo, PsramSpeed},
};
use spin::Once;

unsafe extern "C" {
    static __hp_sram_start: u8;
    static __hp_sram_end: u8;
    static __rom_workspace: u8;
    static __heap_start: u8;
}

fn psram_enabled() -> bool {
    matches!(option_env!("AX_BOARD_PSRAM"), Some("1"))
}

static PSRAM_INFO: Once<Option<PsramInfo>> = Once::new();

/// Initializes and maps external PSRAM when enabled by the selected board preset.
pub fn init_psram(soc: &Peripherals) {
    PSRAM_INFO.call_once(|| {
        if !psram_enabled() {
            return None;
        }
        match soc
            .init_psram(PsramSpeed::Mhz200)
            .or_else(|_| soc.init_psram(PsramSpeed::Mhz80))
        {
            Ok(info) => Some(info),
            Err(err) => {
                use core::fmt::Write;
                struct EarlyWriter;
                impl Write for EarlyWriter {
                    fn write_str(&mut self, s: &str) -> core::fmt::Result {
                        super::console::write_bytes(s.as_bytes());
                        Ok(())
                    }
                }
                let _ = writeln!(EarlyWriter, "[somehal] PSRAM init failed: {err:?}");
                None
            }
        }
    });
}

/// Returns metadata for the mapped PSRAM bank when enabled and detected.
pub fn psram_info() -> Option<PsramInfo> {
    PSRAM_INFO.get().copied().flatten()
}

/// Complete RAM banks available to the kernel image, sorted by physical address.
pub fn ram() -> &'static [(usize, usize)] {
    static RAM_STORAGE: Once<([(usize, usize); 2], usize)> = Once::new();
    let (ranges, count) = RAM_STORAGE.call_once(|| {
        let hp_start = (&raw const __hp_sram_start).addr();
        let hp_size = (&raw const __hp_sram_end).addr() - hp_start;
        if let Some(psram) = psram_info() {
            // PSRAM (`0x4800_0000`) lies below HP SRAM (`0x4FF0_0000`).
            ([(psram.base, psram.size_bytes), (hp_start, hp_size)], 2)
        } else {
            ([(hp_start, hp_size), (0, 0)], 1)
        }
    });
    &ranges[..*count]
}

/// Loaded kernel image, boot stacks, per-CPU areas, and bootloader/ROM workspace.
pub fn reserved_ram() -> &'static [(usize, usize)] {
    static RESERVED: Once<[(usize, usize); 2]> = Once::new();
    RESERVED.call_once(|| {
        let start = (&raw const __hp_sram_start).addr();
        let rom = (&raw const __rom_workspace).addr();
        [
            (start, (&raw const __heap_start).addr() - start),
            (rom, (&raw const __hp_sram_end).addr() - rom),
        ]
    })
}
