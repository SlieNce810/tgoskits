"""Build, package, flash, and verify ArceOS images on an ESP32-P4 DevKit."""

import argparse
import hashlib
import json
import os
import shutil
import struct
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import esptool
import serial

WORKSPACE = Path(__file__).resolve().parents[1]
DEFAULT_APP_OFFSET = 0x10000
MAX_APP_SIZE = 0xFA0000  # Existing factory partition size on 16 MiB DevKit.
DEFAULT_MARKERS = (
    b"RV32_TLSF_SMOKE_START",
    b"RV32_TLSF_SMOKE_OK",
)


def find_objcopy() -> str:
    """Locate llvm-objcopy or rust-objcopy without requiring external tools."""
    for candidate in ("rust-objcopy", "llvm-objcopy"):
        found = shutil.which(candidate)
        if found:
            return found

    sysroot = subprocess.check_output(
        ["rustc", "--print", "sysroot"], cwd=WORKSPACE, text=True
    ).strip()
    host = subprocess.check_output(
        ["rustc", "-vV"], cwd=WORKSPACE, text=True
    )
    host_triple = None
    for line in host.splitlines():
        if line.startswith("host: "):
            host_triple = line.split(": ", 1)[1].strip()
            break
    if host_triple:
        exe = "llvm-objcopy.exe" if os.name == "nt" else "llvm-objcopy"
        path = Path(sysroot) / "lib" / "rustlib" / host_triple / "bin" / exe
        if path.is_file():
            return str(path)
    raise FileNotFoundError("Could not find rust-objcopy or llvm-objcopy")


def app_descriptor(elf: Path, name: str, version: str) -> bytearray:
    """Build ESP-IDF esp_app_desc_t (256 bytes) for the given ELF."""
    data = bytearray(256)
    struct.pack_into("<I", data, 0, 0xABCD5432)  # ESP_APP_DESC_MAGIC_WORD
    for offset, value in ((16, version), (48, name)):
        encoded = value.encode("utf-8")
        if len(encoded) >= 32 or b"\0" in encoded:
            raise ValueError(f"Cannot encode {value!r} in a 32-byte ESP-IDF string")
        struct.pack_into("32s", data, offset, encoded)
    data[144:176] = hashlib.sha256(elf.read_bytes()).digest()
    # min_efuse_blk_rev_full = 0, max_efuse_blk_rev_full = 0xffff, mmu_page_size = log2(64 KiB) = 16
    struct.pack_into("<HB", data, 178, 0xFFFF, 16)
    return data


def package_image(elf: Path, name: str, version: str) -> Path:
    """Embed .app_descriptor into ELF and convert to ESP32-P4 flash image."""
    objcopy = find_objcopy()
    output = elf.with_suffix(".esp.bin")
    with tempfile.TemporaryDirectory(dir=elf.parent) as temp:
        directory = Path(temp)
        image_elf = directory / "app.elf"
        shutil.copyfile(elf, image_elf)
        descriptor = app_descriptor(image_elf, name, version)
        desc_file = directory / "app.desc"
        desc_file.write_bytes(descriptor)
        subprocess.run(
            [
                objcopy,
                "--update-section",
                f".app_descriptor={desc_file}",
                str(image_elf),
            ],
            check=True,
        )
        packed = directory / "app.bin"
        esptool.main(
            [
                "--chip",
                "esp32p4",
                "elf2image",
                "--flash_mode",
                "dio",
                "--flash_freq",
                "80m",
                "--flash_size",
                "16MB",
                "-o",
                str(packed),
                str(image_elf),
            ]
        )
        image = packed.read_bytes()
        if image[32 : 32 + len(descriptor)] != descriptor:
            raise ValueError(
                "ESP-IDF application descriptor is missing from offset 32 of the image"
            )
        if len(image) > MAX_APP_SIZE:
            raise ValueError(
                f"Image size {len(image)} exceeds factory slot {MAX_APP_SIZE}"
            )
        packed.replace(output)
    print(f"Packaged ESP32-P4 image: {output} ({output.stat().st_size} bytes)")
    return output


def build(preset: str, smp: int | None) -> Path:
    """Build the selected ArceOS preset and package it as an ESP32-P4 bin."""
    cmd = ["cargo", "xtask", "arceos", "build", "--preset", preset]
    if smp is not None:
        cmd.extend(["--smp", str(smp)])
    result = subprocess.run(
        cmd, cwd=WORKSPACE, check=True, stdout=subprocess.PIPE, text=True
    )
    print(result.stdout, end="")
    package_name = None
    elf_path = None
    for line in result.stdout.splitlines():
        if line.startswith("[axbuild] cargo build package="):
            package_name = line.split("=", 1)[1].split()[0]
        if line.startswith("[axbuild] cargo build elf=") and package_name:
            raw_path = line.split("=", 1)[1].strip()
            if raw_path.startswith("\\\\?\\"):
                raw_path = raw_path[4:]
            elf_path = Path(raw_path)
    if not package_name or not elf_path:
        raise ValueError("axbuild did not report package name and ELF path")

    metadata = subprocess.check_output(
        ["cargo", "metadata", "--format-version", "1", "--no-deps"],
        cwd=WORKSPACE,
        text=True,
    )
    for pkg in json.loads(metadata)["packages"]:
        if pkg["name"] == package_name:
            return package_image(elf_path, package_name, pkg["version"])
    raise ValueError(f"Package {package_name!r} not found in cargo metadata")


def flash_image(port_name: str, image: Path, offset: int) -> None:
    """Flash the packaged ESP32-P4 application image to the factory slot."""
    args = [
        "--chip",
        "esp32p4",
        "--port",
        port_name,
        "--baud",
        "921600",
        "--before",
        "default_reset",
        "--after",
        "hard_reset",
        "write_flash",
        "-z",
        "--flash_mode",
        "dio",
        "--flash_freq",
        "80m",
        "--flash_size",
        "16MB",
        hex(offset),
        str(image),
    ]
    esptool.main(args)


def capture_boot_log(
    port_name: str,
    timeout_s: float,
    markers: tuple[bytes, ...],
    extra_soak_s: float,
    hard_reset: bool,
) -> None:
    """Read UART0 output, verify expected markers, and optionally soak-test WDT."""
    with serial.Serial(port_name, 115200, timeout=0.1) as port:
        if hard_reset:
            # Toggle EN (RTS) without pulling GPIO0/BOOT (DTR) low.
            port.dtr = False
            port.rts = True
            time.sleep(0.1)
            port.rts = False

        deadline = time.monotonic() + timeout_s
        log = bytearray()
        markers_matched_at: float | None = None

        while time.monotonic() < deadline:
            chunk = port.read(2048)
            if chunk:
                sys.stdout.buffer.write(chunk)
                sys.stdout.buffer.flush()
                log.extend(chunk)
            if b"ARCEOS_PANIC" in log or b"Guru Meditation" in log:
                raise SystemExit("Kernel panic or fault detected in UART0 log")
            if markers_matched_at is None and all(m in log for m in markers):
                markers_matched_at = time.monotonic()
                if extra_soak_s <= 0:
                    return
                deadline = min(deadline, markers_matched_at + extra_soak_s)
            if markers_matched_at is not None and time.monotonic() >= markers_matched_at + extra_soak_s:
                # Verify the board did not reboot from a watchdog during soak.
                tail = log[log.rfind(markers[-1]) :]
                if b"ESP-ROM:esp32p4" in tail:
                    raise SystemExit("Unexpected reboot (possible watchdog reset) during soak")
                return

        if markers_matched_at is not None:
            tail = log[log.rfind(markers[-1]) :]
            if b"ESP-ROM:esp32p4" in tail:
                raise SystemExit("Unexpected reboot (possible watchdog reset) during soak")
            return
        missing = [m.decode("utf-8", "replace") for m in markers if m not in log]
        raise SystemExit(f"Timed out waiting for boot markers: {missing}")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["build", "flash", "boot"])
    parser.add_argument("--preset", default="esp32p4-devkit")
    parser.add_argument("--smp", type=int, default=None)
    parser.add_argument("--port", default="COM15")
    parser.add_argument("--offset", type=lambda s: int(s, 0), default=DEFAULT_APP_OFFSET)
    parser.add_argument("--timeout", type=float, default=25.0)
    parser.add_argument("--soak", type=float, default=0.0)
    parser.add_argument("--marker", action="append", default=[])
    args = parser.parse_args()

    markers = (
        tuple(m.encode("utf-8") for m in args.marker)
        if args.marker
        else DEFAULT_MARKERS
    )

    if args.action == "build":
        build(args.preset, args.smp)
        return

    if args.action == "flash":
        image = build(args.preset, args.smp)
        flash_image(args.port, image, args.offset)
        # esptool --after hard_reset already resets the board; open serial immediately
        # and also trigger a clean RTS pulse so we capture from line 1 of ROM output.
        capture_boot_log(
            args.port,
            timeout_s=args.timeout,
            markers=markers,
            extra_soak_s=args.soak,
            hard_reset=True,
        )
        return

    capture_boot_log(
        args.port,
        timeout_s=args.timeout,
        markers=markers,
        extra_soak_s=args.soak,
        hard_reset=True,
    )


if __name__ == "__main__":
    main()
