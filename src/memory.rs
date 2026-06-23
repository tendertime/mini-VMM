use libc::{c_void, mmap, MAP_ANONYMOUS, MAP_PRIVATE, PROT_EXEC, PROT_READ, PROT_WRITE};
use std::ptr;

use crate::constants::MEMORY_SIZE;

#[derive(Debug)]
pub struct VmMemory {
    pub ptr: *mut u8,
    pub size: usize,
}

impl VmMemory {
    pub fn new() -> Result<Self, std::io::Error> {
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
            return Err(std::io::Error::last_os_error());
        }

        Ok(Self {
            ptr: ptr as *mut u8,
            size: MEMORY_SIZE,
        })
    }

    pub fn write(&mut self, offset: usize, data: &[u8]) -> Result<(), std::io::Error> {
        if offset + data.len() > self.size {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "out of bounds",
            ));
        }

        unsafe {
            ptr::copy_nonoverlapping(data.as_ptr(), self.ptr.add(offset), data.len());
        }

        Ok(())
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