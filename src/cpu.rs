use anyhow::bail;
use kvm_ioctls::{VcpuExit, VcpuFd};
use log::{debug, error, info, warn};

use crate::constants::{
    BOOT_ADDRESS, CODE_SELECTOR, DATA_SELECTOR, GDT_ADDRESS, PML4_ADDRESS, STACK_ADDRESS,
};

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

    pub fn setup_registers(&self) -> anyhow::Result<()> {
        let mut sregs = self.fd.get_sregs()?;
        debug!(
            "Initial sregs: cr0={:#x}, cr3={:#x}, cr4={:#x}, efer={:#x}",
            sregs.cr0, sregs.cr3, sregs.cr4, sregs.efer
        );

        // KVM 允许宿主直接建立长模式，无需让客户机先执行实模式跳板。
        sregs.cr3 = PML4_ADDRESS;
        sregs.cr4 |= CR4_PAE;
        sregs.cr0 |= CR0_PE | CR0_PG;
        sregs.efer |= EFER_LME | EFER_LMA;

        sregs.gdt.base = GDT_ADDRESS;
        sregs.gdt.limit = 3 * 8 - 1;

        sregs.cs.selector = CODE_SELECTOR;
        sregs.cs.base = 0;
        sregs.cs.limit = u32::MAX;
        sregs.cs.type_ = 11;
        sregs.cs.s = 1;
        sregs.cs.present = 1;
        sregs.cs.dpl = 0;
        sregs.cs.g = 1;
        sregs.cs.db = 0;
        sregs.cs.l = 1;
        sregs.cs.unusable = 0;

        sregs.ds.selector = DATA_SELECTOR;
        sregs.ds.base = 0;
        sregs.ds.limit = u32::MAX;
        sregs.ds.type_ = 3;
        sregs.ds.s = 1;
        sregs.ds.present = 1;
        sregs.ds.dpl = 0;
        sregs.ds.g = 1;
        sregs.ds.db = 1;
        sregs.ds.l = 0;
        sregs.ds.unusable = 0;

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

        regs.rip = BOOT_ADDRESS;
        regs.rsp = STACK_ADDRESS;
        regs.rbp = STACK_ADDRESS;
        regs.rax = 0;
        regs.rbx = 0;
        regs.rcx = 0;
        regs.rdx = 0x3f8;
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
            "Final regs: rip={:#x}, rsp={:#x}, rdx={:#x}",
            regs.rip, regs.rsp, regs.rdx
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
                    info!("I/O port out: port={:#x}, data={:?}", port, data);
                }
                VcpuExit::IoIn(port, data) => {
                    info!("I/O port in: port={:#x}, data={:?}", port, data);
                }
                VcpuExit::InternalError => {
                    error!("VCPU internal error");
                    break;
                }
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
