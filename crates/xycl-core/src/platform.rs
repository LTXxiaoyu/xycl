//! 平台相关的只读探测：物理内存、系统语言等。

/// 返回 (总内存 MB, 可用内存 MB)。
pub fn memory_mb() -> Option<(u64, u64)> {
    imp::memory_mb()
}

#[cfg(target_os = "windows")]
mod imp {
    #[repr(C)]
    struct MemoryStatusEx {
        length: u32,
        memory_load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page_file: u64,
        avail_page_file: u64,
        total_virtual: u64,
        avail_virtual: u64,
        avail_extended_virtual: u64,
    }

    extern "system" {
        fn GlobalMemoryStatusEx(buffer: *mut MemoryStatusEx) -> i32;
    }

    pub fn memory_mb() -> Option<(u64, u64)> {
        let mut status = MemoryStatusEx {
            length: std::mem::size_of::<MemoryStatusEx>() as u32,
            memory_load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page_file: 0,
            avail_page_file: 0,
            total_virtual: 0,
            avail_virtual: 0,
            avail_extended_virtual: 0,
        };
        let ok = unsafe { GlobalMemoryStatusEx(&mut status) };
        if ok == 0 {
            return None;
        }
        Some((status.total_phys / 1_048_576, status.avail_phys / 1_048_576))
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod imp {
    use std::os::raw::{c_char, c_int, c_void};

    extern "C" {
        fn sysctlbyname(
            name: *const c_char,
            oldp: *mut c_void,
            oldlenp: *mut usize,
            newp: *mut c_void,
            newlen: usize,
        ) -> c_int;
    }

    fn scalar(name: &str) -> Option<u64> {
        let cname = std::ffi::CString::new(name).ok()?;
        let mut buffer = [0u8; 8];
        let mut size = buffer.len();
        let rc = unsafe {
            sysctlbyname(
                cname.as_ptr(),
                buffer.as_mut_ptr() as *mut c_void,
                &mut size,
                std::ptr::null_mut(),
                0,
            )
        };
        if rc != 0 {
            return None;
        }
        match size {
            4 => {
                let mut bytes = [0u8; 4];
                bytes.copy_from_slice(&buffer[..4]);
                Some(u32::from_ne_bytes(bytes) as u64)
            }
            8 => {
                let mut bytes = [0u8; 8];
                bytes.copy_from_slice(&buffer);
                Some(u64::from_ne_bytes(bytes))
            }
            _ => None,
        }
    }

    pub fn memory_mb() -> Option<(u64, u64)> {
        let total = scalar("hw.memsize")? / 1_048_576;
        let page_size = scalar("hw.pagesize").unwrap_or(4096);
        let free_pages = scalar("vm.page_free_count").unwrap_or(0);
        Some((total, free_pages.saturating_mul(page_size) / 1_048_576))
    }
}

#[cfg(all(unix, not(any(target_os = "macos", target_os = "ios"))))]
mod imp {
    pub fn memory_mb() -> Option<(u64, u64)> {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let mut total = None;
        let mut available = None;
        for line in text.lines() {
            let mut parts = line.split_whitespace();
            let key = parts.next()?;
            let value: u64 = parts.next()?.parse().ok()?;
            match key {
                "MemTotal:" => total = Some(value / 1024),
                "MemAvailable:" => available = Some(value / 1024),
                _ => {}
            }
        }
        Some((total?, available.unwrap_or(0)))
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "ios", unix)))]
mod imp {
    pub fn memory_mb() -> Option<(u64, u64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn memory_probe_is_plausible_on_host() {
        // Windows/Linux/macOS 开发机上应能读到合理值；读不到时返回 None 也可接受。
        if let Some((total, free)) = super::memory_mb() {
            assert!(total > 0);
            assert!(free <= total);
        }
    }
}
