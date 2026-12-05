use anyhow::anyhow;

use super::{
    DEFAULT_ARCEOS_ARCH, DEFAULT_ARCEOS_TARGET, DEFAULT_AXVISOR_ARCH, DEFAULT_AXVISOR_TARGET,
    DEFAULT_STARRY_ARCH, DEFAULT_STARRY_TARGET,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CrossCompileSpec {
    pub(crate) llvm_target: &'static str,
    pub(crate) clang_target_flags: &'static [&'static str],
    pub(crate) rust_musl_target: &'static str,
    pub(crate) cmake_system_processor: &'static str,
    pub(crate) guest_tool_dir: &'static str,
    pub(crate) gnu_tool_prefix: &'static str,
    pub(crate) qemu_user_binaries: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LinuxQemuSpec {
    pub(crate) binary: &'static str,
    pub(crate) machine: &'static str,
    pub(crate) cpu: Option<&'static str>,
    pub(crate) console: &'static str,
    pub(crate) network_device: &'static str,
    pub(crate) kernel_args: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ArchSpec {
    pub(crate) arch: &'static str,
    pub(crate) target: &'static str,
    pub(crate) extra_targets: &'static [&'static str],
    pub(crate) default_rootfs_image: Option<&'static str>,
    pub(crate) cross_compile: Option<CrossCompileSpec>,
    pub(crate) linux_qemu: Option<LinuxQemuSpec>,
    pub(crate) supports_starry: bool,
    pub(crate) supports_axvisor: bool,
}

const ARCH_SPECS: &[ArchSpec] = &[
    ArchSpec {
        arch: "aarch64",
        target: ax_config::boards::TARGET_AARCH64,
        extra_targets: &[],
        default_rootfs_image: Some("rootfs-aarch64-alpine.img"),
        cross_compile: Some(CrossCompileSpec {
            llvm_target: "aarch64-linux-musl",
            clang_target_flags: &[],
            rust_musl_target: "aarch64-unknown-linux-musl",
            cmake_system_processor: "aarch64",
            guest_tool_dir: "usr/aarch64-alpine-linux-musl/bin",
            gnu_tool_prefix: "aarch64-linux-musl",
            qemu_user_binaries: &["qemu-aarch64-static", "qemu-aarch64"],
        }),
        linux_qemu: Some(LinuxQemuSpec {
            binary: "qemu-system-aarch64",
            machine: "virt",
            cpu: Some("cortex-a72"),
            console: "ttyAMA0",
            network_device: "virtio-net-pci",
            kernel_args: &[],
        }),
        supports_starry: true,
        supports_axvisor: true,
    },
    ArchSpec {
        arch: "x86_64",
        target: ax_config::boards::TARGET_X86_64,
        extra_targets: &[],
        default_rootfs_image: Some("rootfs-x86_64-alpine.img"),
        cross_compile: Some(CrossCompileSpec {
            llvm_target: "x86_64-linux-musl",
            clang_target_flags: &[],
            rust_musl_target: "x86_64-unknown-linux-musl",
            cmake_system_processor: "x86_64",
            guest_tool_dir: "usr/x86_64-alpine-linux-musl/bin",
            gnu_tool_prefix: "x86_64-linux-musl",
            qemu_user_binaries: &["qemu-x86_64-static", "qemu-x86_64"],
        }),
        linux_qemu: Some(LinuxQemuSpec {
            binary: "qemu-system-x86_64",
            machine: "q35",
            cpu: None,
            console: "ttyS0",
            network_device: "virtio-net-pci",
            kernel_args: &["nox2apic", "no_timer_check"],
        }),
        supports_starry: true,
        supports_axvisor: true,
    },
    ArchSpec {
        arch: "riscv64",
        target: ax_config::boards::TARGET_RISCV64,
        extra_targets: &[],
        default_rootfs_image: Some("rootfs-riscv64-alpine.img"),
        cross_compile: Some(CrossCompileSpec {
            llvm_target: "riscv64-linux-musl",
            clang_target_flags: &["-march=rv64gc", "-mabi=lp64d"],
            rust_musl_target: "riscv64gc-unknown-linux-musl",
            cmake_system_processor: "riscv64",
            guest_tool_dir: "usr/riscv64-alpine-linux-musl/bin",
            gnu_tool_prefix: "riscv64-linux-musl",
            qemu_user_binaries: &["qemu-riscv64-static", "qemu-riscv64"],
        }),
        linux_qemu: Some(LinuxQemuSpec {
            binary: "qemu-system-riscv64",
            machine: "virt",
            cpu: None,
            console: "ttyS0",
            network_device: "virtio-net-pci",
            kernel_args: &[],
        }),
        supports_starry: true,
        supports_axvisor: true,
    },
    ArchSpec {
        arch: "riscv32",
        target: ax_config::boards::TARGET_RISCV32,
        extra_targets: &[ax_config::boards::TARGET_RISCV32_F],
        default_rootfs_image: None,
        cross_compile: None,
        linux_qemu: None,
        supports_starry: false,
        supports_axvisor: false,
    },
    ArchSpec {
        arch: "loongarch64",
        target: ax_config::boards::TARGET_LOONGARCH64,
        extra_targets: &[],
        default_rootfs_image: Some("rootfs-loongarch64-alpine.img"),
        cross_compile: Some(CrossCompileSpec {
            llvm_target: "loongarch64-linux-musl",
            clang_target_flags: &[],
            rust_musl_target: "loongarch64-unknown-linux-musl",
            cmake_system_processor: "loongarch64",
            guest_tool_dir: "usr/loongarch64-alpine-linux-musl/bin",
            gnu_tool_prefix: "loongarch64-linux-musl",
            qemu_user_binaries: &["qemu-loongarch64-static", "qemu-loongarch64"],
        }),
        linux_qemu: Some(LinuxQemuSpec {
            binary: "qemu-system-loongarch64",
            machine: "virt",
            cpu: Some("la464"),
            console: "ttyS0",
            network_device: "e1000e",
            kernel_args: &["earlycon=uart8250,mmio,0x1fe001e0,115200"],
        }),
        supports_starry: true,
        supports_axvisor: true,
    },
];

const SUPPORTED_ARCH_VALUES: &str = "aarch64, x86_64, riscv64, riscv32, loongarch64";
const SUPPORTED_TARGET_VALUES: &str = "x86_64-unknown-none, aarch64-unknown-none-softfloat, \
                                       riscv64gc-unknown-none-elf, riscv32imac-unknown-none-elf, \
                                       riscv32imafc-unknown-none-elf, \
                                       loongarch64-unknown-none-softfloat";
const SUPPORTED_MMU_ARCH_VALUES: &str = "aarch64, x86_64, riscv64, loongarch64";
const SUPPORTED_MMU_TARGET_VALUES: &str = "x86_64-unknown-none, aarch64-unknown-none-softfloat, \
                                           riscv64gc-unknown-none-elf, \
                                           loongarch64-unknown-none-softfloat";

pub(crate) fn supported_arches() -> Vec<&'static str> {
    ARCH_SPECS.iter().map(|spec| spec.arch).collect()
}

pub(crate) fn supported_targets() -> Vec<&'static str> {
    ARCH_SPECS
        .iter()
        .flat_map(|spec| core::iter::once(spec.target).chain(spec.extra_targets.iter().copied()))
        .collect()
}

pub(crate) fn axvisor_supported_arches() -> Vec<&'static str> {
    ARCH_SPECS
        .iter()
        .filter(|spec| spec.supports_axvisor)
        .map(|spec| spec.arch)
        .collect()
}

pub(crate) fn axvisor_supported_targets() -> Vec<&'static str> {
    ARCH_SPECS
        .iter()
        .filter(|spec| spec.supports_axvisor)
        .map(|spec| spec.target)
        .collect()
}

pub(crate) fn arch_spec(arch: &str) -> Option<&'static ArchSpec> {
    ARCH_SPECS.iter().find(|spec| spec.arch == arch)
}

pub(crate) fn arch_spec_for_target(target: &str) -> Option<&'static ArchSpec> {
    ARCH_SPECS
        .iter()
        .find(|spec| spec.target == target || spec.extra_targets.contains(&target))
}

pub(crate) fn starry_target_for_arch_checked(arch: &str) -> anyhow::Result<&'static str> {
    target_for_arch_checked_impl(arch, ComponentScope::Starry)
}

pub(crate) fn starry_arch_for_target_checked(target: &str) -> anyhow::Result<&'static str> {
    arch_for_target_checked_impl(target, ComponentScope::Starry)
}

pub(crate) fn arch_for_target_checked(target: &str) -> anyhow::Result<&'static str> {
    arch_for_target_checked_impl(target, ComponentScope::ArceOS)
}

pub(crate) fn default_rootfs_image_for_arch(arch: &str) -> Option<&'static str> {
    arch_spec(arch).and_then(|spec| spec.default_rootfs_image)
}

pub(crate) fn cross_compile_spec_for_arch_checked(arch: &str) -> anyhow::Result<CrossCompileSpec> {
    arch_spec(arch)
        .and_then(|spec| spec.cross_compile)
        .ok_or_else(|| {
            anyhow!(
                "cross-compiled tests are only supported on {SUPPORTED_MMU_ARCH_VALUES}, but got \
                 `{arch}`"
            )
        })
}

pub(crate) fn linux_qemu_spec_for_arch_checked(arch: &str) -> anyhow::Result<LinuxQemuSpec> {
    arch_spec(arch)
        .and_then(|spec| spec.linux_qemu)
        .ok_or_else(|| {
            anyhow!("unsupported architecture `{arch}`; expected: {SUPPORTED_MMU_ARCH_VALUES}")
        })
}

pub(crate) fn resolve_starry_arch_and_target(
    arch: Option<String>,
    target: Option<String>,
) -> anyhow::Result<(String, String)> {
    resolve_arch_and_target(
        arch,
        target,
        DEFAULT_STARRY_ARCH,
        DEFAULT_STARRY_TARGET,
        ComponentScope::Starry,
    )
}

pub(crate) fn resolve_arceos_arch_and_target(
    arch: Option<String>,
    target: Option<String>,
) -> anyhow::Result<(String, String)> {
    resolve_arch_and_target(
        arch,
        target,
        DEFAULT_ARCEOS_ARCH,
        DEFAULT_ARCEOS_TARGET,
        ComponentScope::ArceOS,
    )
}

pub(crate) fn resolve_axvisor_arch_and_target(
    arch: Option<String>,
    target: Option<String>,
) -> anyhow::Result<(String, String)> {
    resolve_arch_and_target(
        arch,
        target,
        DEFAULT_AXVISOR_ARCH,
        DEFAULT_AXVISOR_TARGET,
        ComponentScope::Axvisor,
    )
}

pub(crate) fn validate_supported_target(
    target: &str,
    suite_name: &str,
    supported_kind: &str,
    supported: &[&str],
) -> anyhow::Result<()> {
    if supported.contains(&target) {
        Ok(())
    } else {
        anyhow::bail!(
            "unsupported target `{}` for {}. Supported {} are: {}",
            target,
            suite_name,
            supported_kind,
            supported.join(", ")
        )
    }
}

#[derive(Clone, Copy)]
enum ComponentScope {
    ArceOS,
    Starry,
    Axvisor,
}

impl ComponentScope {
    fn label(self) -> &'static str {
        match self {
            Self::ArceOS => "ArceOS",
            Self::Starry => "Starry",
            Self::Axvisor => "Axvisor",
        }
    }

    fn supports(self, spec: &ArchSpec) -> bool {
        match self {
            Self::ArceOS => true,
            Self::Starry => spec.supports_starry,
            Self::Axvisor => spec.supports_axvisor,
        }
    }

    fn supported_arches(self) -> &'static str {
        match self {
            Self::ArceOS => SUPPORTED_ARCH_VALUES,
            Self::Starry | Self::Axvisor => SUPPORTED_MMU_ARCH_VALUES,
        }
    }

    fn supported_targets(self) -> &'static str {
        match self {
            Self::ArceOS => SUPPORTED_TARGET_VALUES,
            Self::Starry | Self::Axvisor => SUPPORTED_MMU_TARGET_VALUES,
        }
    }
}

fn target_for_arch_checked_impl(arch: &str, scope: ComponentScope) -> anyhow::Result<&'static str> {
    arch_spec(arch)
        .filter(|spec| scope.supports(spec))
        .map(|spec| spec.target)
        .ok_or_else(|| unsupported_arch_error(arch, scope))
}

fn arch_for_target_checked_impl(
    target: &str,
    scope: ComponentScope,
) -> anyhow::Result<&'static str> {
    arch_spec_for_target(target)
        .filter(|spec| scope.supports(spec))
        .map(|spec| spec.arch)
        .ok_or_else(|| {
            anyhow!(
                "unsupported {} target `{target}`; expected one of {}",
                scope.label(),
                scope.supported_targets()
            )
        })
}

fn unsupported_arch_error(arch: &str, scope: ComponentScope) -> anyhow::Error {
    anyhow!(
        "unsupported {} architecture `{arch}`; expected one of {}",
        scope.label(),
        scope.supported_arches()
    )
}

fn resolve_arch_and_target(
    arch: Option<String>,
    target: Option<String>,
    default_arch: &str,
    default_target: &str,
    scope: ComponentScope,
) -> anyhow::Result<(String, String)> {
    match (arch, target) {
        (Some(arch), Some(target)) => {
            let expected_target = target_for_arch_checked_impl(&arch, scope)?;
            if target != expected_target {
                anyhow::bail!(
                    "{} arch `{arch}` maps to target `{expected_target}`, but got `{target}`",
                    scope.label()
                );
            }
            Ok((arch, target))
        }
        (Some(arch), None) => Ok((
            arch.clone(),
            target_for_arch_checked_impl(&arch, scope)?.to_string(),
        )),
        (None, Some(target)) => Ok((
            arch_for_target_checked_impl(&target, scope)?.to_string(),
            target,
        )),
        (None, None) => Ok((default_arch.to_string(), default_target.to_string())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bare_only_rv32_resolves_for_arceos_while_staying_rejected_for_mmu_and_linux_paths() {
        let target = ax_config::boards::TARGET_RISCV32;
        assert_eq!(
            resolve_arceos_arch_and_target(Some("riscv32".into()), None).unwrap(),
            ("riscv32".into(), target.into())
        );
        assert_eq!(
            resolve_arceos_arch_and_target(None, Some(target.into())).unwrap(),
            ("riscv32".into(), target.into())
        );
        assert_eq!(arch_for_target_checked(target).unwrap(), "riscv32");
        assert!(default_rootfs_image_for_arch("riscv32").is_none());
        assert!(!axvisor_supported_arches().contains(&"riscv32"));
        assert!(!axvisor_supported_targets().contains(&target));

        assert!(resolve_starry_arch_and_target(Some("riscv32".into()), None).is_err());
        assert!(resolve_starry_arch_and_target(None, Some(target.into())).is_err());
        assert!(starry_target_for_arch_checked("riscv32").is_err());
        assert!(starry_arch_for_target_checked(target).is_err());
        assert!(resolve_axvisor_arch_and_target(Some("riscv32".into()), None).is_err());
        assert!(resolve_axvisor_arch_and_target(None, Some(target.into())).is_err());
        assert!(cross_compile_spec_for_arch_checked("riscv32").is_err());
        assert!(linux_qemu_spec_for_arch_checked("riscv32").is_err());
    }
}
