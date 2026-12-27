use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows_sys::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, TerminateProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_SUSPEND_RESUME, PROCESS_TERMINATE,
};

#[link(name = "ntdll")]
extern "system" {
    fn NtSuspendProcess(process_handle: HANDLE) -> i32;
    fn NtResumeProcess(process_handle: HANDLE) -> i32;
}

fn query_unix_start_time(handle: HANDLE) -> Option<u64> {
    let mut create = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut exit = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut kernel = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let mut user = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };

    let ok = unsafe { GetProcessTimes(handle, &mut create, &mut exit, &mut kernel, &mut user) };
    if ok == 0 {
        return None;
    }
    let ft_u64 = ((create.dwHighDateTime as u64) << 32) | (create.dwLowDateTime as u64);
    let secs_since_1601 = ft_u64 / 10_000_000;
    Some(secs_since_1601.saturating_sub(11_644_473_600))
}

fn verify_start_time(handle: HANDLE, pid: u32, expected_start_time: u64) -> Result<(), String> {
    if expected_start_time == 0 {
        return Ok(());
    }
    if let Some(actual) = query_unix_start_time(handle) {
        if actual.abs_diff(expected_start_time) > 2 {
            return Err(format!(
                "PID {} was recycled (expected start_time {}, found {})",
                pid, expected_start_time, actual
            ));
        }
    }
    Ok(())
}

pub fn suspend_pid(pid: u32, expected_start_time: u64) -> Result<(), String> {
    let handle = unsafe {
        OpenProcess(
            PROCESS_SUSPEND_RESUME | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return Err(format!("OpenProcess failed for PID {}", pid));
    }

    let res = verify_start_time(handle, pid, expected_start_time).and_then(|_| {
        let status = unsafe { NtSuspendProcess(handle) };
        if status >= 0 {
            Ok(())
        } else {
            Err(format!(
                "NtSuspendProcess failed for PID {} (NTSTATUS 0x{:08X})",
                pid, status as u32
            ))
        }
    });

    unsafe {
        CloseHandle(handle);
    }
    res
}

pub fn resume_pid(pid: u32, expected_start_time: u64) -> Result<(), String> {
    let handle = unsafe {
        OpenProcess(
            PROCESS_SUSPEND_RESUME | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return Err(format!("OpenProcess failed for PID {}", pid));
    }

    let res = verify_start_time(handle, pid, expected_start_time).and_then(|_| {
        let status = unsafe { NtResumeProcess(handle) };
        if status >= 0 {
            Ok(())
        } else {
            Err(format!(
                "NtResumeProcess failed for PID {} (NTSTATUS 0x{:08X})",
                pid, status as u32
            ))
        }
    });

    unsafe {
        CloseHandle(handle);
    }
    res
}

pub fn kill_pid(pid: u32, expected_start_time: u64) -> Result<(), String> {
    let handle = unsafe {
        OpenProcess(
            PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        )
    };
    if handle.is_null() {
        return Err(format!("OpenProcess failed for PID {}", pid));
    }

    let res = verify_start_time(handle, pid, expected_start_time).and_then(|_| {
        let ok = unsafe { TerminateProcess(handle, 1) };
        if ok != 0 {
            Ok(())
        } else {
            Err(format!("TerminateProcess failed for PID {}", pid))
        }
    });

    unsafe {
        CloseHandle(handle);
    }
    res
}

pub fn is_pid_alive(pid: u32, expected_start_time: u64) -> bool {
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return false;
    }
    let alive = verify_start_time(handle, pid, expected_start_time).is_ok();
    unsafe {
        CloseHandle(handle);
    }
    alive
}
