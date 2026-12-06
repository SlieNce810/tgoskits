use std::{env, fs, io::Result, path::PathBuf};

const LINKER_SCRIPT_NAME: &str = "link.x";

fn main() -> Result<()> {
    println!("cargo:rerun-if-changed={LINKER_SCRIPT_NAME}");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR must be set by Cargo"));
    println!("cargo:rustc-link-search={}", out_dir.display());
    fs::copy(LINKER_SCRIPT_NAME, out_dir.join(LINKER_SCRIPT_NAME))?;
    Ok(())
}
