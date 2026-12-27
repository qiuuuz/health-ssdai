use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

fn verify_start_time(pid: u32, expected_start_time: u64) -> Result<(), String> {
    if expected_start_time == 0 {
        return Ok(());
    }
    let mut sys = System::new();
    let target = Pid::from_u32(pid);
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&[target]),
        true,
        ProcessRefreshKind::nothing(),
    );
    let Some(proc_) = sys.process(target) else {
        return Err(format!("PID {} no longer exists", pid));
    };
    let actual = proc_.start_time();
    if actual.abs_diff(expected_start_time) > 2 {
        return Err(format!(
            "PID {} was recycled (expected start_time {}, found {})",
            pid, expected_start_time, actual
        ));
    }
    Ok(())
}

pub fn suspend_pid(pid: u32, expected_start_time: u64) -> Result<(), String> {
    verify_start_time(pid, expected_start_time)?;
    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGSTOP) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!(
            "SIGSTOP failed for PID {}: {}",
            pid,
            std::io::Error::last_os_error()
        ))
    }
}

pub fn resume_pid(pid: u32, expected_start_time: u64) -> Result<(), String> {
    verify_start_time(pid, expected_start_time)?;
    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGCONT) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!(
            "SIGCONT failed for PID {}: {}",
            pid,
            std::io::Error::last_os_error()
        ))
    }
}

pub fn kill_pid(pid: u32, expected_start_time: u64) -> Result<(), String> {
    verify_start_time(pid, expected_start_time)?;
    let rc = unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
    if rc == 0 {
        Ok(())
    } else {
        Err(format!(
            "SIGTERM failed for PID {}: {}",
            pid,
            std::io::Error::last_os_error()
        ))
    }
}

pub fn is_pid_alive(pid: u32, expected_start_time: u64) -> bool {
    let rc = unsafe { libc::kill(pid as libc::pid_t, 0) };
    if rc != 0 {
        return false;
    }
    verify_start_time(pid, expected_start_time).is_ok()
}
