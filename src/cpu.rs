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

        // CR3 指向 PML4，告诉 CPU 从这里开始做 4 级页表转换。
        sregs.cr3 = PML4_ADDRESS;
        // CR4.PAE 是进入 IA-32e long mode 的前置条件，即使用 PAE 形式的页表。
        sregs.cr4 |= CR4_PAE;
        // CR0.PE 打开保护模式，CR0.PG 打开分页；二者配合 EFER.LME 才能进入 long mode。
        sregs.cr0 |= CR0_PE | CR0_PG;
        // EFER.LME 请求 long mode，LMA 表示 long mode 已激活；KVM 允许宿主直接设置好目标状态。
        sregs.efer |= EFER_LME | EFER_LMA;

        // GDTR 指向内存中的 GDT，供段选择子解析；这里包含空描述符、代码段和数据段。
        sregs.gdt.base = GDT_ADDRESS;
        // GDT 有 3 个 8 字节描述符，limit 是最后一个有效字节的偏移。
        sregs.gdt.limit = 3 * 8 - 1;

        // CS 选择 64 位代码段，让 RIP 指向的启动代码按 long mode 代码执行。
        sregs.cs.selector = CODE_SELECTOR;
        // 64 位模式下 CS base 被视为 0，使用平坦地址空间。
        sregs.cs.base = 0;
        // limit 在 64 位模式下基本被忽略，但保持最大值以匹配平坦段描述符。
        sregs.cs.limit = u32::MAX;
        // type=0b1011 表示已访问、可读、可执行代码段。
        sregs.cs.type_ = 11;
        // s=1 表示普通代码/数据段，而不是系统段。
        sregs.cs.s = 1;
        // present=1 表示段描述符有效，否则加载 CS 会触发异常。
        sregs.cs.present = 1;
        // dpl=0 让客户机从 ring 0 启动，符合内核/裸机代码的执行环境。
        sregs.cs.dpl = 0;
        // g=1 以 4 KiB 为 limit 粒度，和 GDT 中的平坦段描述符保持一致。
        sregs.cs.g = 1;
        // db=0 是 64 位代码段要求；默认操作数大小由 l 位决定。
        sregs.cs.db = 0;
        // l=1 打开 64 位代码段语义，这是执行 x86_64 指令流的关键位。
        sregs.cs.l = 1;
        // unusable=0 表示该段可用，KVM 才会把段缓存当作有效状态。
        sregs.cs.unusable = 0;

        // DS 选择平坦数据段，供栈和普通数据访问使用。
        sregs.ds.selector = DATA_SELECTOR;
        // 数据段 base 设为 0，保证线性地址等于段内偏移。
        sregs.ds.base = 0;
        // 数据段 limit 设为最大，和页表共同覆盖低地址客户机内存。
        sregs.ds.limit = u32::MAX;
        // type=0b0011 表示已访问、可写的数据段。
        sregs.ds.type_ = 3;
        // s=1 表示普通数据段。
        sregs.ds.s = 1;
        // present=1 表示数据段有效，可以被 SS/DS/ES/FS/GS 使用。
        sregs.ds.present = 1;
        // dpl=0 与 CS 保持同一特权级，避免 ring 0 代码访问数据段时权限不匹配。
        sregs.ds.dpl = 0;
        // g=1 使用 4 KiB 粒度，匹配 GDT 中的数据段描述符。
        sregs.ds.g = 1;
        // db=1 表示 32 位默认栈/操作数属性；数据段在 long mode 下仍保留这个兼容属性。
        sregs.ds.db = 1;
        // l=0 是数据段要求；long mode 只允许代码段使用 l 位。
        sregs.ds.l = 0;
        // unusable=0 表示数据段有效。
        sregs.ds.unusable = 0;

        // 其他数据相关段复用同一个平坦数据段，避免早期代码访问这些段时遇到无效段状态。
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

        // RIP 从加载客户机代码的位置开始执行。
        regs.rip = BOOT_ADDRESS;
        // RSP 指向预留的低内存栈顶，让客户机一开始就能安全使用 push/call。
        regs.rsp = STACK_ADDRESS;
        // RBP 与 RSP 对齐，给使用帧指针的启动代码一个确定的初始栈帧。
        regs.rbp = STACK_ADDRESS;
        // 通用寄存器清零，避免客户机启动逻辑依赖未定义的 KVM 初始值。
        regs.rax = 0;
        regs.rbx = 0;
        regs.rcx = 0;
        // RDX 传入 0x3f8，作为客户机调试输出使用的 COM1 I/O 端口号。
        regs.rdx = 0x3f8;
        // RFLAGS bit 1 是架构规定的保留置 1 位；其余标志清零，给客户机确定状态。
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
