use anyhow::bail;
use libc::{c_void, mmap, MAP_ANONYMOUS, MAP_PRIVATE, PROT_EXEC, PROT_READ, PROT_WRITE};
use std::ptr;

use crate::constants::MEMORY_SIZE;

#[derive(Debug)]
pub struct VmMemory {
    pub ptr: *mut u8,
    pub size: usize,
}

impl VmMemory {
    pub fn new() -> anyhow::Result<Self> {
        let ptr = unsafe {
            mmap(
                ptr::null_mut(),
                MEMORY_SIZE,
                PROT_READ | PROT_WRITE | PROT_EXEC,
                MAP_PRIVATE | MAP_ANONYMOUS,
                -1,
                0,
            )
        };

        if ptr == libc::MAP_FAILED {
            bail!("mmap failed: {}", std::io::Error::last_os_error());
        }

        Ok(Self {
            ptr: ptr as *mut u8,
            size: MEMORY_SIZE,
        })
    }

    pub fn write(&mut self, offset: usize, data: &[u8]) -> anyhow::Result<()> {
        let end = offset
            .checked_add(data.len())
            .ok_or_else(|| anyhow::anyhow!("write offset overflow"))?;
        if end > self.size {
            bail!(
                "write out of bounds: offset={}, data_len={}, size={}",
                offset,
                data.len(),
                self.size
            );
        }

        unsafe {
            ptr::copy_nonoverlapping(data.as_ptr(), self.ptr.add(offset), data.len());
        }

        Ok(())
    }

    pub fn write_u64(&mut self, offset: usize, value: u64) -> anyhow::Result<()> {
        self.write(offset, &value.to_le_bytes())
    }

    pub fn read(&self, offset: usize, len: usize) -> anyhow::Result<Vec<u8>> {
        let end = offset
            .checked_add(len)
            .ok_or_else(|| anyhow::anyhow!("read offset overflow"))?;
        if end > self.size {
            bail!(
                "read out of bounds: offset={}, len={}, size={}",
                offset,
                len,
                self.size
            );
        }

        let mut buf = vec![0u8; len];
        unsafe {
            ptr::copy_nonoverlapping(self.ptr.add(offset), buf.as_mut_ptr(), len);
        }

        Ok(buf)
    }

    pub fn as_slice(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.ptr, self.size) }
    }

    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.ptr, self.size) }
    }
}

impl Drop for VmMemory {
    fn drop(&mut self) {
        unsafe {
            libc::munmap(self.ptr as *mut c_void, self.size);
        }
    }
}
