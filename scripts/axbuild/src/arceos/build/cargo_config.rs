use anyhow::bail;
use ostool::build::config::Cargo;

use super::info::config_with_makefile_features;
use crate::{
    build,
    context::{ResolvedBuildRequest, WorkspaceContext},
};

pub(crate) fn load_cargo_config(
    request: &ResolvedBuildRequest,
    workspace: &WorkspaceContext,
) -> anyhow::Result<Cargo> {
    load_cargo_config_with_default_features(request, workspace, true)
}

pub(crate) fn load_cargo_config_with_default_features(
    request: &ResolvedBuildRequest,
    workspace: &WorkspaceContext,
    include_default_features: bool,
) -> anyhow::Result<Cargo> {
    let (cargo, files) =
        resolve_cargo_config_with_defaults(request, workspace, include_default_features)?;
    files.materialize()?;
    Ok(cargo)
}

pub(crate) fn resolve_cargo_config(
    request: &ResolvedBuildRequest,
    workspace: &WorkspaceContext,
) -> anyhow::Result<(Cargo, build::BuildFiles)> {
    resolve_cargo_config_with_defaults(request, workspace, true)
}

const STATIC_RV32_PLATFORM_CRATE: &str = "axplat_riscv32_qemu_virt";

fn is_static_rv32_target(target: &str) -> bool {
    matches!(
        target,
        ax_config::boards::TARGET_RISCV32 | ax_config::boards::TARGET_RISCV32_F
    )
}

fn resolve_cargo_config_with_defaults(
    request: &ResolvedBuildRequest,
    workspace: &WorkspaceContext,
    include_default_features: bool,
) -> anyhow::Result<(Cargo, build::BuildFiles)> {
    let mut files = build::BuildFiles::default();
    let metadata = workspace.metadata();
    let axbuild_dir = workspace.axbuild_artifact_dir();
    let config = config_with_makefile_features(request, &[])?;
    if config.app_c.is_some() {
        bail!(
            "ArceOS build input {:?} uses `app-c`; use the C app build path",
            request.source
        );
    }
    let to_bin = config.to_bin;
    let build_info = config.common;
    let static_rv32 = is_static_rv32_target(&request.target);
    let link_mode = if static_rv32 {
        build::BareKernelLinkMode::Static
    } else {
        build::BareKernelLinkMode::Pie
    };
    let mut cargo = if config.freestanding {
        let mut cargo = build::into_prepared_no_std_cargo_config_with_metadata_and_defaults(
            build_info,
            &request.package,
            &request.target,
            metadata,
            link_mode,
            include_default_features,
            request.runtime,
        )?;
        if static_rv32
            && !cargo.env.contains_key("AX_BOARD")
            && !cargo.features.iter().any(|f| f.contains("esp-idf"))
        {
            cargo
                .env
                .entry("AX_PLATFORM_CRATE".to_string())
                .or_insert_with(|| STATIC_RV32_PLATFORM_CRATE.to_string());
        }
        cargo
    } else {
        let std_include_defaults = include_default_features && !static_rv32;
        let mut cargo = build::resolve_std_cargo_config(
            build_info,
            build::StdBuildInput {
                package: &request.package,
                target: &request.target,
                metadata,
                axbuild_dir: &axbuild_dir,
                include_default_features: std_include_defaults,
                runtime: request.runtime,
            },
            &mut files,
        )?;
        if !std_include_defaults && !cargo.args.iter().any(|arg| arg == "--no-default-features") {
            cargo.args.push("--no-default-features".to_string());
        }
        cargo
    };
    cargo.to_bin |= to_bin;
    Ok((cargo, files))
}

pub(crate) fn load_c_app_cargo_config(
    request: &ResolvedBuildRequest,
    workspace: &WorkspaceContext,
) -> anyhow::Result<Cargo> {
    let metadata = workspace.metadata();
    let config = config_with_makefile_features(request, &[])?;
    let to_bin = config.to_bin;
    let mut build_info = config.common;
    build_info.validate()?;
    build::resolve_c_app_features(&mut build_info)?;
    let mut cargo = build::into_prepared_no_std_cargo_config_with_metadata(
        build_info,
        &request.package,
        &request.target,
        metadata,
        build::BareKernelLinkMode::Default,
        request.runtime,
    )?;
    cargo.to_bin = to_bin;
    Ok(cargo)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::context::test_support;

    #[test]
    fn static_rv32_freestanding_uses_static_link_and_platform_crate_without_affecting_pie() {
        let workspace = WorkspaceContext::discover(None).unwrap();
        let metadata = workspace.metadata();
        let rv32_request = ResolvedBuildRequest {
            package: "rv32-freestanding-smoke".to_string(),
            arch: "riscv32".to_string(),
            target: ax_config::boards::TARGET_RISCV32.to_string(),
            smp: Some(1),
            debug: false,
            source: crate::build::ConfigSource::Preset("qemu-riscv32".to_string()),
            config: crate::arceos::config::presets::find_preset("qemu-riscv32")
                .unwrap()
                .materialize(),
            runtime: ax_config::resolve_runtime(Some(1), Default::default(), &Default::default())
                .unwrap(),
            runtime_env: Default::default(),
            environment_features: Vec::new(),
            qemu_config: None,
            uboot_config: None,
        };
        let rv32_cargo = load_cargo_config(&rv32_request, &workspace).unwrap();
        let rv32_args = rv32_cargo.args.join("\n");
        assert!(
            rv32_cargo
                .target
                .ends_with("scripts/targets/bare/riscv32imac-unknown-none-elf.json")
        );
        assert!(rv32_cargo.to_bin);
        assert!(rv32_args.contains("-Clink-args=--gc-sections"));
        assert!(rv32_args.contains("-Clink-args=-Tlink.x"));
        assert!(!rv32_args.contains("-Crelocation-model=pic"));
        assert!(!rv32_args.contains("-Clink-args=-pie"));
        assert!(!rv32_args.contains("-Clink-args=-Tlinker.x"));
        assert!(!rv32_args.contains("-Clink-args=-u _head"));
        assert!(!rv32_args.contains("-Zstack-protector=strong"));
        assert_eq!(
            rv32_cargo.env.get("AX_PLATFORM_CRATE").map(String::as_str),
            Some("axplat_riscv32_qemu_virt")
        );

        let mut custom_override = rv32_request.clone();
        custom_override.config.common.env.insert(
            "AX_PLATFORM_CRATE".to_string(),
            "custom_rv32_plat".to_string(),
        );
        let overridden_cargo = load_cargo_config(&custom_override, &workspace).unwrap();
        assert_eq!(
            overridden_cargo
                .env
                .get("AX_PLATFORM_CRATE")
                .map(String::as_str),
            Some("custom_rv32_plat")
        );

        let mut std_rv32 = rv32_request;
        std_rv32.config.freestanding = false;
        assert!(load_cargo_config(&std_rv32, &workspace).is_err());

        let esp32p4_shell_request = ResolvedBuildRequest {
            package: "arceos-shell".to_string(),
            arch: "riscv32".to_string(),
            target: ax_config::boards::TARGET_RISCV32_F.to_string(),
            smp: Some(2),
            debug: false,
            source: crate::build::ConfigSource::Preset("esp32p4-devkit-shell".to_string()),
            config: crate::arceos::config::presets::find_preset("esp32p4-devkit-shell")
                .unwrap()
                .materialize(),
            runtime: ax_config::resolve_runtime(Some(2), Default::default(), &Default::default())
                .unwrap(),
            runtime_env: Default::default(),
            environment_features: Vec::new(),
            qemu_config: None,
            uboot_config: None,
        };
        let esp32p4_shell_cargo = load_cargo_config(&esp32p4_shell_request, &workspace).unwrap();
        assert!(
            esp32p4_shell_cargo
                .target
                .ends_with("scripts/targets/std/riscv32imafc-unknown-linux-musl.json")
        );
        assert!(
            esp32p4_shell_cargo
                .args
                .iter()
                .any(|arg| arg == "--no-default-features")
        );
        assert!(
            esp32p4_shell_cargo
                .features
                .iter()
                .any(|f| f == "arceos-nommu")
        );
        assert!(
            esp32p4_shell_cargo
                .features
                .iter()
                .any(|f| f == "ax-std/esp-idf")
        );
        assert!(
            esp32p4_shell_cargo
                .features
                .iter()
                .any(|f| f == "ax-std/tlsf")
        );

        let mut pie_request = test_support::arceos_request(
            &PathBuf::from("test-suit/arceos/cpu/normal/freestanding/build.toml"),
            "arceos-cpu-normal-freestanding",
            "riscv64",
            ax_config::boards::TARGET_RISCV64,
        );
        pie_request.config.freestanding = true;
        let _ = metadata;
        let pie_cargo = load_cargo_config(&pie_request, &workspace).unwrap();
        let pie_args = pie_cargo.args.join("\n");
        assert!(pie_args.contains("-Crelocation-model=pic"));
        assert!(pie_args.contains("-Clink-args=-Tlinker.x"));
        assert!(!pie_args.contains("-Clink-args=-Tlink.x"));
        assert!(!pie_cargo.env.contains_key("AX_PLATFORM_CRATE"));
    }
}
