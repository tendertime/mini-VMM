use anyhow::{bail, Context};
use kvm_ioctls::{Kvm, VmFd};
use log::{debug, error};

use crate::constants::{
    BOOT_ADDRESS, GDT_ADDRESS, MEMORY_SIZE, PDE_ADDRESS, PDPTE_ADDRESS, PML4_ADDRESS,
};
use crate::cpu::Vcpu;
use crate::memory::VmMemory;

pub struct Vm {
    kvm: Kvm,
    vm_fd: VmFd,
    memory: VmMemory,
    vcpu: Vcpu,
}

impl Vm {
    pub fn new() -> anyhow::Result<Self> {
        let kvm = match Kvm::new() {
            Ok(k) => k,
            Err(e) => {
                bail!("Kvm::new() error: {:?}", e);
            }
        };

        let vm_fd = match kvm.create_vm() {
            Ok(fd) => fd,
            Err(e) => {
                bail!("create_vm error: {:?}", e);
            }
        };

        let memory = VmMemory::new().context("Failed to allocate VM memory")?;
        let mem_region = kvm_bindings::kvm_userspace_memory_region {
            slot: 0,
            guest_phys_addr: 0,
            memory_size: MEMORY_SIZE as u64,
            userspace_addr: memory.ptr as u64,
            flags: 0,
        };
        debug!("set_user_memory_region params: slot={}, guest_phys_addr={:#x}, memory_size={}, userspace_addr={:#x}, flags={}",
            mem_region.slot, mem_region.guest_phys_addr, mem_region.memory_size, mem_region.userspace_addr, mem_region.flags);
        unsafe {
            if let Err(e) = vm_fd.set_user_memory_region(mem_region) {
                bail!("set_user_memory_region failed: {}", e);
            }
        }

        let vcpu_fd = vm_fd.create_vcpu(0).context("Failed to create vCPU")?;
        let vcpu = Vcpu::new(vcpu_fd);

        Ok(Self {
            kvm,
            vm_fd,
            memory,
            vcpu,
        })
    }

    pub fn load_code(&mut self, code: &[u8]) -> anyhow::Result<()> {
        debug!(
            "load_code: offset={:#x}, len={}, BOOT_ADDRESS={:#x}",
            BOOT_ADDRESS as usize,
            code.len(),
            BOOT_ADDRESS
        );
        self.memory
            .write(BOOT_ADDRESS as usize, code)
            .context("Failed to load code into VM memory")?;

        // 验证代码是否正确加载
        let loaded = self.memory.read(BOOT_ADDRESS as usize, code.len())?;
        debug!("Loaded code at {:#x}: {:02x?}", BOOT_ADDRESS, loaded);
        Ok(())
    }

    fn setup_long_mode_memory(&mut self) -> anyhow::Result<()> {
        const PAGE_PRESENT: u64 = 1 << 0;
        const PAGE_WRITABLE: u64 = 1 << 1;
        const PAGE_HUGE: u64 = 1 << 7;

        // PML4[0] -> PDPTE[0] -> 512 个 2 MiB 大页，恒等映射前 1 GiB。
        self.memory.write_u64(
            PML4_ADDRESS as usize,
            PDPTE_ADDRESS | PAGE_PRESENT | PAGE_WRITABLE,
        )?;
        self.memory.write_u64(
            PDPTE_ADDRESS as usize,
            PDE_ADDRESS | PAGE_PRESENT | PAGE_WRITABLE,
        )?;
        for index in 0..512 {
            let physical_address = index as u64 * 2 * 1024 * 1024;
            self.memory.write_u64(
                PDE_ADDRESS as usize + index * 8,
                physical_address | PAGE_PRESENT | PAGE_WRITABLE | PAGE_HUGE,
            )?;
        }

        // 64 位代码段和数据段。KVM 从 sregs 获取段缓存，GDT 也保持一致。
        let gdt = [0_u64, 0x00af_9b00_0000_ffff_u64, 0x00cf_9300_0000_ffff_u64];
        for (index, descriptor) in gdt.into_iter().enumerate() {
            self.memory
                .write_u64(GDT_ADDRESS as usize + index * 8, descriptor)?;
        }

        Ok(())
    }

    pub fn run(&mut self) -> anyhow::Result<()> {
        self.setup_long_mode_memory()
            .context("Failed to prepare long mode memory")?;
        if let Err(e) = self.vcpu.setup_registers() {
            bail!("setup_registers error at line {}: {:?}", line!(), e);
        }
        if let Err(e) = self.vcpu.run() {
            bail!("vcpu.run error at line {}: {:?}", line!(), e);
        }
        Ok(())
    }
}
