use anyhow::{bail, Context};
use kvm_ioctls::{Kvm, VmFd};
use log::{debug, error};

use crate::constants::{BOOT_ADDRESS, MEMORY_SIZE};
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

    pub fn run(&self) -> anyhow::Result<()> {
        if let Err(e) = self.vcpu.setup_registers() {
            bail!("setup_registers error at line {}: {:?}", line!(), e);
        }
        if let Err(e) = self.vcpu.run() {
            bail!("vcpu.run error at line {}: {:?}", line!(), e);
        }
        Ok(())
    }
}
