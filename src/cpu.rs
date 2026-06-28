use anyhow::bail;
use kvm_ioctls::{VcpuExit, VcpuFd};
use log::{debug, error, info, warn};

use crate::bzimage::GuestBootInfo;
use crate::constants::{CODE_SELECTOR, DATA_SELECTOR, GDT_ADDRESS, PML4_ADDRESS, STACK_ADDRESS};

const CR0_PE: u64 = 1 << 0;
const CR0_PG: u64 = 1 << 31;
const CR4_PAE: u64 = 1 << 5;
const EFER_LME: u64 = 1 << 8;
const EFER_LMA: u64 = 1 << 10;

pub struct Vcpu {
    fd: VcpuFd,
}

impl Vcpu {
    pub fn new(fd: VcpuFd) -> Self {
        Self { fd }
    }

    pub fn setup_registers(&self, boot_info: GuestBootInfo) -> anyhow::Result<()> {
        let mut sregs = self.fd.get_sregs()?;
        debug!(
            "Initial sregs: cr0={:#x}, cr3={:#x}, cr4={:#x}, efer={:#x}",
            sregs.cr0, sregs.cr3, sregs.cr4, sregs.efer
        );

        // CR3 points at the PML4 so paging starts from the page tables built by the VMM.
        sregs.cr3 = PML4_ADDRESS;
        // CR4.PAE is required before IA-32e long mode can use 4-level paging.
        sregs.cr4 |= CR4_PAE;
        // CR0.PE enables protected mode and CR0.PG enables paging for long mode.
        sregs.cr0 |= CR0_PE | CR0_PG;
        // EFER.LME requests long mode and LMA records the active long mode state in KVM.
        sregs.efer |= EFER_LME | EFER_LMA;

        // GDTR resolves the code/data selectors used below.
        sregs.gdt.base = GDT_ADDRESS;
        // Three descriptors: null, 64-bit code and data.
        sregs.gdt.limit = 3 * 8 - 1;

        // CS selects the 64-bit code segment used by the Linux entry point.
        sregs.cs.selector = CODE_SELECTOR;
        // Long mode treats CS base as zero, giving a flat address space.
        sregs.cs.base = 0;
        // Long mode mostly ignores the limit, but keep it consistent with a flat descriptor.
        sregs.cs.limit = u32::MAX;
        // 0b1011 means accessed, readable, executable code segment.
        sregs.cs.type_ = 11;
        // s=1 marks a normal code/data segment instead of a system segment.
        sregs.cs.s = 1;
        // present=1 makes the segment valid for KVM.
        sregs.cs.present = 1;
        // Linux starts in ring 0.
        sregs.cs.dpl = 0;
        // 4 KiB granularity matches the GDT descriptor.
        sregs.cs.g = 1;
        // db=0 is required for a 64-bit code segment.
        sregs.cs.db = 0;
        // l=1 enables 64-bit code execution.
        sregs.cs.l = 1;
        // unusable=0 tells KVM this segment cache is valid.
        sregs.cs.unusable = 0;

        // DS selects a flat writable data segment for early stack/data access.
        sregs.ds.selector = DATA_SELECTOR;
        // Data segment base is zero so offsets equal linear addresses.
        sregs.ds.base = 0;
        // The flat data segment spans the low guest memory range.
        sregs.ds.limit = u32::MAX;
        // 0b0011 means accessed, writable data segment.
        sregs.ds.type_ = 3;
        // s=1 marks a normal data segment.
        sregs.ds.s = 1;
        // present=1 makes the segment usable for DS/ES/SS/FS/GS.
        sregs.ds.present = 1;
        // Match CS privilege level.
        sregs.ds.dpl = 0;
        // 4 KiB granularity matches the GDT descriptor.
        sregs.ds.g = 1;
        // db=1 keeps the conventional data/stack segment attribute.
        sregs.ds.db = 1;
        // Data segments must not set the long-mode code bit.
        sregs.ds.l = 0;
        // unusable=0 tells KVM the segment is valid.
        sregs.ds.unusable = 0;

        // Reuse the same flat data segment for all data-related segment registers.
        sregs.es = sregs.ds;
        sregs.ss = sregs.ds;
        sregs.fs = sregs.ds;
        sregs.gs = sregs.ds;

        debug!(
            "Long mode sregs: cr0={:#x}, cr3={:#x}, cr4={:#x}, efer={:#x}, cs={:#x}",
            sregs.cr0, sregs.cr3, sregs.cr4, sregs.efer, sregs.cs.selector
        );

        if let Err(e) = self.fd.set_sregs(&sregs) {
            error!("set_sregs failed at line {}: {}", line!(), e);
            bail!("set_sregs failed at line {}: {}", line!(), e);
        }

        let mut regs = self.fd.get_regs()?;
        debug!(
            "Initial regs: rip={:#x}, rflags={:#x}",
            regs.rip, regs.rflags
        );

        // RIP jumps to the bzImage 64-bit entry after the VMM prepares long mode.
        regs.rip = boot_info.entry;
        // RSP points at a scratch stack in low memory.
        regs.rsp = STACK_ADDRESS;
        // RBP starts aligned with RSP for early code that uses a frame pointer.
        regs.rbp = STACK_ADDRESS;
        // Clear general registers so Linux sees deterministic initial state.
        regs.rax = 0;
        regs.rbx = 0;
        regs.rcx = 0;
        // RDX is not part of the Linux 64-bit boot ABI here; keep COM1 for debug code paths.
        regs.rdx = 0x3f8;
        // RSI is the Linux x86_64 boot protocol pointer to boot_params.
        regs.rsi = boot_info.boot_params;
        // RFLAGS bit 1 is architecturally reserved and must be set.
        regs.rflags = 2;

        if let Err(e) = self.fd.set_regs(&regs) {
            bail!(
                "set_regs failed at line {}: rip={:#x}, error={}",
                line!(),
                regs.rip,
                e
            );
        }

        debug!(
            "Final regs: rip={:#x}, rsp={:#x}, rsi={:#x}, rdx={:#x}",
            regs.rip, regs.rsp, regs.rsi, regs.rdx
        );

        Ok(())
    }

    pub fn run(&self) -> anyhow::Result<()> {
        let mut count = 0;
        loop {
            let regs = self.fd.get_regs()?;
            debug!(
                "run loop {}: rip={:#x}, rax={:#x}, rdx={:#x}",
                count, regs.rip, regs.rax, regs.rdx
            );

            match self.fd.run()? {
                VcpuExit::Hlt => {
                    info!("VCPU exited with HLT at rip={:#x}", regs.rip);
                    break;
                }
                VcpuExit::IoOut(port, data) => {
                    if port == 0x3f8 {
                        for byte in data {
                            print!("{}", *byte as char);
                        }
                    } else {
                        info!("I/O port out: port={:#x}, data={:?}", port, data);
                    }
                }
                VcpuExit::IoIn(port, data) => {
                    info!("I/O port in: port={:#x}, data={:?}", port, data);
                }
                VcpuExit::InternalError => {
                    error!("VCPU internal error");
                    break;
                }
                // TODO: Linux will need more exit handling here: CPUID policy,
                // MSR access, MMIO, shutdown diagnostics, PIT/APIC/IOAPIC and
                // eventually virtio devices.
                exit => {
                    info!("Unhandled exit: {:?} at rip={:#x}", exit, regs.rip);
                    break;
                }
            }
            count += 1;
            if count > 100 {
                warn!("Too many iterations, breaking");
                break;
            }
        }

        Ok(())
    }
}
