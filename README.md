# rust-vmm

Minimal KVM-based VMM experiment for booting a Linux x86_64 `bzImage`.

## Current State

The loader implements the first small step needed for Linux 5.10:

- validates the Linux setup header
- loads the protected-mode kernel payload at `0x100000`
- builds a minimal `boot_params` page at `0x7000`
- writes a serial-focused kernel command line at `0x20000`
- provides a small e820 memory map
- starts the vCPU in long mode with `RIP = 0x100000 + 0x200`
- passes `RSI = boot_params`
- prints COM1 output from port `0x3f8`

This is not a complete PC platform yet. Linux may still stop when it reaches
missing device models or unsupported exits.

## Development Machine Checks

This repository may be edited on Windows, but KVM is Linux-only. Treat the local
machine as a development environment, not as the runtime test environment.

Use syntax/build checks only:

```powershell
cargo fmt --check
cargo check --target x86_64-unknown-linux-gnu
```

Do not use the default Windows target as a correctness signal for this project.
`kvm-ioctls` depends on Unix/KVM APIs.

## Runtime Debugging On Linux/KVM

Run on a Linux host with `/dev/kvm` access:

```bash
RUST_LOG=debug cargo run --target x86_64-unknown-linux-gnu -- /path/to/bzImage
```

You can override the default kernel command line:

```bash
RUST_LOG=debug cargo run --target x86_64-unknown-linux-gnu -- \
  /path/to/bzImage \
  "console=ttyS0 earlyprintk=serial,ttyS0,115200 noapic nolapic acpi=off panic=-1"
```

Early success means seeing serial output such as:

```text
Linux version 5.10...
Command line: ...
BIOS-provided physical RAM map:
```

If the kernel reaches `Kernel panic - not syncing: No working init found`, the
early boot path is already working; the next step is adding initrd/rootfs
support.

## Debugging Checklist

- No `Linux version` output: verify `RIP`, long mode registers, GDT, page tables,
  bzImage header parsing and the `0x100000 + 0x200` entry assumption.
- No command line in Linux logs: verify `RSI = 0x7000`, `cmd_line_ptr` and the
  NUL-terminated command line at `0x20000`.
- Bad or missing memory map: verify `e820_entries` and entries at boot params
  offset `0x2d0`.
- Unknown KVM exits: add handling/logging for that exit before changing the
  loader again.

## TODO

- Honor more Linux setup header fields instead of relying on the initial fixed
  layout.
- Support relocatable kernels, KASLR control and `setup_data`.
- Add initrd loading and fill `ramdisk_image`/`ramdisk_size`.
- Add a proper CPUID policy for Linux.
- Handle guest MSR accesses needed by the kernel.
- Add better `VcpuExit::Shutdown`, `FailEntry`, MMIO and I/O diagnostics.
- Add PIT/APIC/IOAPIC or boot with constraints that avoid requiring them.
- Add virtio devices after the kernel reaches userspace.
