use std::{env, fs, io::Result, path::PathBuf};

use quote::{format_ident, quote};

const SELECTED_PLATFORM_NAME: &str = "selected_platform.rs";
const BUILD_INFO_NAME: &str = "build_info.rs";
const PLATFORM_CRATE_ENV: &str = "AX_PLATFORM_CRATE";
const DEFAULT_PLATFORM_CRATE: &str = "axplat_dyn";
const RISCV32_QEMU_VIRT_CRATE: &str = "axplat_riscv32_qemu_virt";

fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    if env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("riscv32")
        && env::var_os("CARGO_FEATURE_PAGING").is_some()
    {
        return Err("ax-hal: the RV32 machine-mode backend does not implement paging".into());
    }
    let kernel_tls = std::env::var_os("CARGO_FEATURE_TLS").is_some()
        && std::env::var_os("CARGO_FEATURE_USPACE").is_none();
    println!("cargo::rustc-check-cfg=cfg(kernel_tls)");
    println!("cargo::rustc-check-cfg=cfg(ax_platform_dyn)");
    println!("cargo::rustc-check-cfg=cfg(ax_platform_selected)");
    if kernel_tls {
        println!("cargo::rustc-cfg=kernel_tls");
    }
    let selected_crate = resolve_selected_platform_crate();
    if let Some(crate_name) = selected_crate.as_deref() {
        println!("cargo::rustc-cfg=ax_platform_selected");
        if std::env::var_os("CARGO_FEATURE_DYN_BACKEND").is_some()
            && crate_name == DEFAULT_PLATFORM_CRATE
        {
            println!("cargo::rustc-cfg=ax_platform_dyn");
        }
    }

    println!("cargo:rerun-if-env-changed={PLATFORM_CRATE_ENV}");

    let config = ax_config::load_build_env()?;
    gen_selected_platform(selected_crate.as_deref())?;
    gen_build_info(config.cpu_capacity)?;
    Ok(())
}

fn resolve_selected_platform_crate() -> Option<String> {
    if let Ok(explicit) = env::var(PLATFORM_CRATE_ENV) {
        return Some(explicit);
    }
    if env::var_os("CARGO_FEATURE_DYN_BACKEND").is_some() {
        return Some(DEFAULT_PLATFORM_CRATE.to_string());
    }
    if env::var_os("CARGO_FEATURE_AXPLAT_RISCV32_QEMU_VIRT").is_some() {
        return Some(RISCV32_QEMU_VIRT_CRATE.to_string());
    }
    None
}

fn gen_selected_platform(crate_name: Option<&str>) -> Result<()> {
    let content = selected_platform_source(crate_name);
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    fs::write(out_dir.join(SELECTED_PLATFORM_NAME), content)
}

fn selected_platform_source(crate_name: Option<&str>) -> String {
    match crate_name {
        Some(crate_name) => {
            let crate_ident = format_ident!("{crate_name}");
            quote! {
                pub extern crate #crate_ident as selected;
            }
            .to_string()
        }
        None => quote! {
            pub mod selected {}
        }
        .to_string(),
    }
}

fn gen_build_info(cpu_capacity: usize) -> Result<()> {
    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    fs::write(
        out_dir.join(BUILD_INFO_NAME),
        build_info_source(cpu_capacity),
    )
}

fn build_info_source(cpu_capacity: usize) -> String {
    quote! {
        #[cfg(feature = "smp")]
        pub const CPU_CAPACITY: usize = #cpu_capacity;
    }
    .to_string()
}
