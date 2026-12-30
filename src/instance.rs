use std::sync::Mutex;

static INSTANCE: Mutex<Option<platform::Guard>> = Mutex::new(None);

pub fn acquire() -> bool {
    let mut slot = INSTANCE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if slot.is_some() {
        return true;
    }
    match platform::acquire() {
        Some(guard) => {
            *slot = Some(guard);
            true
        }
        None => false,
    }
}

#[cfg(windows)]
pub fn release() {
    *INSTANCE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = None;
}

#[cfg(unix)]
mod platform {
    use std::fs::{File, OpenOptions};
    use std::io;
    use std::os::fd::AsRawFd;

    use crate::settings;

    pub struct Guard {
        _file: Option<File>,
    }

    pub fn acquire() -> Option<Guard> {
        let Some(directory) = settings::data_dir() else {
            return Some(Guard { _file: None });
        };
        let Ok(file) = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .truncate(false)
            .open(directory.join("instance.lock"))
        else {
            return Some(Guard { _file: None });
        };
        let locked = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) };
        if locked == 0 {
            return Some(Guard { _file: Some(file) });
        }
        if io::Error::last_os_error().kind() == io::ErrorKind::WouldBlock {
            return None;
        }
        Some(Guard { _file: None })
    }
}

#[cfg(windows)]
mod platform {
    use std::ptr;

    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows_sys::Win32::System::Threading::CreateMutexW;

    pub struct Guard {
        handle: Option<HANDLE>,
    }

    // Kernel mutex handles may be released from any thread.
    unsafe impl Send for Guard {}

    impl Drop for Guard {
        fn drop(&mut self) {
            if let Some(handle) = self.handle {
                unsafe {
                    CloseHandle(handle);
                }
            }
        }
    }

    pub fn acquire() -> Option<Guard> {
        let name: Vec<u16> = "Local\\flarevpn-obsidian-instance\0"
            .encode_utf16()
            .collect();
        let handle = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Some(Guard { handle: None });
        }
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            unsafe {
                CloseHandle(handle);
            }
            return None;
        }
        Some(Guard {
            handle: Some(handle),
        })
    }
}

#[cfg(not(any(unix, windows)))]
mod platform {
    pub struct Guard;

    pub fn acquire() -> Option<Guard> {
        Some(Guard)
    }
}
