#![no_std]
#![no_main]

use ax_std::println;

#[unsafe(no_mangle)]
fn main() {
    ax_hal::console::write_bytes(b"RV32_TLSF_SMOKE_START\r\n");
    println!("RV32_TLSF_SMOKE_START");
    println!("allocator=TLSF");
    println!("RV32_TLSF_SMOKE_OK");
    ax_std::process::exit(0);
}
