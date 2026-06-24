use anyhow::bail;
use kvm_ioctls::{VcpuExit, VcpuFd};
use log::{debug, error, info, warn};

use crate::constants::BOOT_ADDRESS;

pub struct Vcpu {
    fd: VcpuFd,
}

impl Vcpu {
    pub fn new(fd: VcpuFd) -> Self {
        Self { fd }
    }

    pub fn setup_registers(&self) -> anyhow::Result<()> {
        // 实模式配置
        let mut sregs = self.fd.get_sregs()?;
        debug!(
            "Initial sregs: cs.base={:#x}, cs.selector={:#x}, cr0={:#x}",
            sregs.cs.base, sregs.cs.selector, sregs.cr0
        );

        // 实模式: CR0.PE = 0
        sregs.cr0 &= !1; // 关闭保护模式

        sregs.cs.selector = 0;
        sregs.cs.base = 0; // 0xFFFF0
        sregs.cs.type_ = 11; // Execute/Read, accessed
        sregs.cs.s = 1; // Code/Data segment
        sregs.cs.present = 1;
        sregs.cs.dpl = 0;
        sregs.cs.g = 0; // Byte granularity
        sregs.cs.db = 0; // 16-bit
        sregs.cs.l = 0; // Not long mode

        // 数据段
        sregs.ds.selector = 0;
        sregs.ds.base = 0;
        sregs.ds.type_ = 3; // Read/Write, accessed
        sregs.ds.s = 1;
        sregs.ds.present = 1;
        sregs.ds.dpl = 0;
        sregs.ds.g = 0;
        sregs.ds.db = 0;

        sregs.es = sregs.ds;
        sregs.ss = sregs.ds;
        sregs.fs = sregs.ds;
        sregs.gs = sregs.ds;

        debug!(
            "Final sregs: cs.base={:#x}, cs.selector={:#x}, cr0={:#x}",
            sregs.cs.base, sregs.cs.selector, sregs.cr0
        );

        if let Err(e) = self.fd.set_sregs(&sregs) {
            error!("set_sregs failed at line {}: {}", line!(), e);
            bail!("set_sregs failed at line {}: {}", line!(), e);
        }

        // 设置通用寄存器
        let mut regs = self.fd.get_regs()?;
        debug!(
            "Initial regs: rip={:#x}, rflags={:#x}",
            regs.rip, regs.rflags
        );

        // 实模式下 RIP = 0x0010 (因为 CS.base = 0xFFFF0)
        // 物理地址 = 0xFFFF0 + 0x0010 = 0x100000
        regs.rip = BOOT_ADDRESS as u64;
        regs.rax = 0;
        regs.rbx = 0;
        regs.rcx = 0;
        regs.rdx = 0x3f8; // debug port
        regs.rflags = 2; // Reserved bit always 1

        if let Err(e) = self.fd.set_regs(&regs) {
            bail!(
                "set_regs failed at line {}: rip={:#x}, error={}",
                line!(),
                regs.rip,
                e
            );
        }

        debug!("Final regs: rip={:#x}, rdx={:#x}", regs.rip, regs.rdx);

        Ok(())
    }

    pub fn run(&self) -> anyhow::Result<()> {
        let mut count = 0;
        loop {
            // 每次运行前检查 RIP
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
