//! HP SRAM ranges from the ESP32-P4 linker layout.

use spin::Once;

unsafe extern "C" {
    static __hp_sram_start: u8;
    static __hp_sram_end: u8;
    static __rom_workspace: u8;
    static __heap_start: u8;
}

/// Complete HP SRAM bank available to the kernel image.
pub fn ram() -> &'static [(usize, usize)] {
    static RAM: Once<[(usize, usize); 1]> = Once::new();
    RAM.call_once(|| {
        let start = (&raw const __hp_sram_start).addr();
        [(start, (&raw const __hp_sram_end).addr() - start)]
    })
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
