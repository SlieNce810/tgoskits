use std::{fs, path::PathBuf};

fn main() {
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let ld = include_str!("link.ld");
    #[cfg(feature = "esp-idf")]
    let ld = if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("riscv32") {
        let Some(board) = ax_config::boards::load_static_board().expect("load static board") else {
            return;
        };
        println!("cargo:rustc-env=AX_BOARD_MODEL={}", board.model);
        println!(
            "cargo:rustc-env=AX_BOARD_PSRAM={}",
            if board.enable_psram { "1" } else { "0" }
        );
        board.linker_script
    } else {
        ld
    };
    println!("cargo:rustc-link-search={}", out_dir.display());

    fs::write(out_dir.join("link.x"), ld).unwrap();
}
