use std::process::Command;

use crate::model::{SmartHealth, SmartSource};

/// Probes SSD SMART health and wear level using zero-admin native OS paths first,
/// falling back to `smartctl` or unprivileged sysfs counters where needed.
pub fn probe_smart_health() -> SmartHealth {
    #[cfg(windows)]
    {
        let boot_written = probe_physical_disk_written_bytes();
        if let Some(mut health) = probe_windows_nvme_zero_admin() {
            health.boot_written_bytes = boot_written;
            return health;
        }
        if let Some(mut health) = probe_smartctl("C:") {
            health.boot_written_bytes = boot_written;
            return health;
        }
        SmartHealth {
            boot_written_bytes: boot_written,
            ..SmartHealth::default()
        }
    }

    #[cfg(target_os = "macos")]
    {
        if let Some(health) = probe_smartctl("disk0") {
            return health;
        }
        probe_macos_diskutil().unwrap_or_default()
    }

    #[cfg(target_os = "linux")]
    {
        let boot_written = probe_physical_disk_written_bytes();
        if let Some(mut health) = probe_smartctl("/dev/nvme0") {
            health.boot_written_bytes = boot_written;
            return health;
        }
        let mut sysfs = probe_linux_sysfs();
        sysfs.boot_written_bytes = boot_written;
        sysfs
    }
}

/// Probes cumulative physical disk bytes written since boot without requiring Admin/root.
pub fn probe_physical_disk_written_bytes() -> Option<u64> {
    #[cfg(windows)]
    {
        probe_windows_disk_performance_bytes()
    }

    #[cfg(target_os = "linux")]
    {
        probe_linux_block_written_bytes()
    }

    #[cfg(target_os = "macos")]
    {
        None
    }
}

fn probe_smartctl(device: &str) -> Option<SmartHealth> {
    let output = Command::new("smartctl")
        .args(["-a", "-j", device])
        .output()
        .ok()?;
    if output.stdout.is_empty() {
        return None;
    }
    let val: serde_json::Value = serde_json::from_slice(&output.stdout).ok()?;
    let model = val
        .get("model_name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().to_string());
    let temp = val
        .get("temperature")
        .and_then(|t| t.get("current"))
        .and_then(|v| v.as_i64())
        .map(|t| t as i16);

    let nvme = val.get("nvme_smart_health_information_log");
    let pct_used = nvme
        .and_then(|n| n.get("percentage_used"))
        .and_then(|v| v.as_u64())
        .map(|v| v.min(100) as u8);
    let avail_spare = nvme
        .and_then(|n| n.get("available_spare"))
        .and_then(|v| v.as_u64())
        .map(|v| v.min(100) as u8);
    let tbw = nvme
        .and_then(|n| n.get("data_units_written"))
        .and_then(|v| v.as_u64())
        .map(|units| (units as u128).saturating_mul(512_000));

    if model.is_none() && pct_used.is_none() && temp.is_none() {
        return None;
    }

    Some(SmartHealth {
        drive_model: model,
        health_pct: pct_used.map(|u| 100u8.saturating_sub(u)),
        percentage_used: pct_used,
        available_spare_pct: avail_spare,
        temperature_c: temp,
        lifetime_tbw_bytes: tbw,
        boot_written_bytes: None,
        source: SmartSource::Smartctl,
    })
}

#[cfg(windows)]
fn open_system_volume_handle() -> Option<windows_sys::Win32::Foundation::HANDLE> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };

    let path: Vec<u16> = "\\\\.\\C:\0".encode_utf16().collect();
    let handle = unsafe {
        CreateFileW(
            path.as_ptr(),
            0, // FILE_ANY_ACCESS metadata handle: succeeds without Administrator rights!
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            null(),
            OPEN_EXISTING,
            0,
            null_mut(),
        )
    };
    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        None
    } else {
        Some(handle)
    }
}

#[cfg(windows)]
fn probe_windows_disk_performance_bytes() -> Option<u64> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const IOCTL_DISK_PERFORMANCE: u32 = 0x0007_0020;

    let handle = open_system_volume_handle()?;
    let mut buf = [0u8; 88];
    let mut bytes_returned: u32 = 0;

    let ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_DISK_PERFORMANCE,
            null(),
            0,
            buf.as_mut_ptr().cast(),
            buf.len() as u32,
            &mut bytes_returned,
            null_mut(),
        )
    };
    unsafe {
        CloseHandle(handle);
    }

    if ok == 0 || bytes_returned < 16 {
        return None;
    }
    let written = i64::from_le_bytes(buf[8..16].try_into().ok()?);
    if written >= 0 {
        Some(written as u64)
    } else {
        None
    }
}

#[cfg(windows)]
fn probe_windows_nvme_zero_admin() -> Option<SmartHealth> {
    use std::ptr::null_mut;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;

    let handle = open_system_volume_handle()?;

    // 1. Read drive model string via StorageDeviceProperty (PropertyId = 0).
    let mut dev_buf = [0u8; 512];
    let mut dev_ret: u32 = 0;
    let dev_ok = unsafe {
        DeviceIoControl(
            handle,
            IOCTL_STORAGE_QUERY_PROPERTY,
            dev_buf.as_ptr().cast(),
            12,
            dev_buf.as_mut_ptr().cast(),
            dev_buf.len() as u32,
            &mut dev_ret,
            null_mut(),
        )
    };

    let drive_model = if dev_ok != 0 && dev_ret >= 24 {
        let product_off =
            u32::from_le_bytes([dev_buf[16], dev_buf[17], dev_buf[18], dev_buf[19]]) as usize;
        extract_c_string(&dev_buf, product_off)
    } else {
        None
    };

    // 2. Query NVMe SMART Health Information Log (Log Page 0x02) via PropertyId 49 or 50.
    let mut result: Option<SmartHealth> = None;
    for prop_id in [49i32, 50i32] {
        let mut buf = [0u8; 560];
        buf[0..4].copy_from_slice(&prop_id.to_le_bytes()); // PropertyId
        buf[4..8].copy_from_slice(&0i32.to_le_bytes()); // QueryType = PropertyStandardQuery
        buf[8..12].copy_from_slice(&3u32.to_le_bytes()); // ProtocolType = ProtocolTypeNvme (3)
        buf[12..16].copy_from_slice(&2u32.to_le_bytes()); // DataType = NVMeDataTypeLogPage (2)
        buf[16..20].copy_from_slice(&2u32.to_le_bytes()); // ProtocolDataRequestValue = 0x02 Health Info
        buf[20..24].copy_from_slice(&0u32.to_le_bytes()); // SubValue = 0
        buf[24..28].copy_from_slice(&40u32.to_le_bytes()); // ProtocolDataOffset = sizeof(STORAGE_PROTOCOL_SPECIFIC_DATA)
        buf[28..32].copy_from_slice(&512u32.to_le_bytes()); // ProtocolDataLength = 512

        let mut ret: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                IOCTL_STORAGE_QUERY_PROPERTY,
                buf.as_ptr().cast(),
                buf.len() as u32,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut ret,
                null_mut(),
            )
        };

        if ok != 0 && ret >= 112 {
            // STORAGE_PROTOCOL_DATA_DESCRIPTOR: Version(4) + Size(4) + STORAGE_PROTOCOL_SPECIFIC_DATA(40)
            let out_off = u32::from_le_bytes([buf[24], buf[25], buf[26], buf[27]]) as usize;
            let log_start = 8usize.saturating_add(out_off);
            if log_start + 64 <= buf.len() {
                let log = &buf[log_start..];
                let temp_kelvin = u16::from_le_bytes([log[1], log[2]]);
                let temp_c = if (200..=450).contains(&temp_kelvin) {
                    Some((temp_kelvin as i16) - 273)
                } else {
                    None
                };
                let avail_spare = Some(log[3].min(100));
                let pct_used = Some(log[5].min(100));
                let units_written = u128::from_le_bytes(log[48..64].try_into().unwrap_or([0; 16]));
                let tbw = if units_written > 0 {
                    Some(units_written.saturating_mul(512_000))
                } else {
                    None
                };

                result = Some(SmartHealth {
                    drive_model: drive_model.clone(),
                    health_pct: pct_used.map(|u| 100u8.saturating_sub(u)),
                    percentage_used: pct_used,
                    available_spare_pct: avail_spare,
                    temperature_c: temp_c,
                    lifetime_tbw_bytes: tbw,
                    boot_written_bytes: None,
                    source: SmartSource::Win32NvmeIoctl,
                });
                break;
            }
        }
    }

    unsafe {
        CloseHandle(handle);
    }

    result
}

#[cfg(windows)]
fn extract_c_string(buf: &[u8], offset: usize) -> Option<String> {
    if offset == 0 || offset >= buf.len() {
        return None;
    }
    let slice = &buf[offset..];
    let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    let s = String::from_utf8_lossy(&slice[..end]).trim().to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

#[cfg(target_os = "macos")]
fn probe_macos_diskutil() -> Option<SmartHealth> {
    let output = Command::new("/usr/sbin/diskutil")
        .args(["info", "disk0"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut model = None;
    let mut verified = false;
    for line in text.lines() {
        if let Some(rest) = line.split("Device / Media Name:").nth(1) {
            model = Some(rest.trim().to_string());
        } else if let Some(rest) = line.split("SMART Status:").nth(1) {
            verified = rest.trim().eq_ignore_ascii_case("Verified");
        }
    }
    Some(SmartHealth {
        drive_model: model,
        health_pct: if verified { Some(100) } else { None },
        percentage_used: None,
        available_spare_pct: None,
        temperature_c: None,
        lifetime_tbw_bytes: None,
        boot_written_bytes: None,
        source: SmartSource::MacOsIoReg,
    })
}

#[cfg(target_os = "linux")]
fn probe_linux_sysfs() -> SmartHealth {
    let model = std::fs::read_to_string("/sys/class/nvme/nvme0/model")
        .or_else(|_| std::fs::read_to_string("/sys/block/sda/device/model"))
        .ok()
        .map(|s| s.trim().to_string());

    let mut temp_c = None;
    if let Ok(entries) = std::fs::read_dir("/sys/class/nvme/nvme0") {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if name.starts_with("hwmon") {
                if let Ok(raw) = std::fs::read_to_string(entry.path().join("temp1_input")) {
                    if let Ok(milli) = raw.trim().parse::<i64>() {
                        temp_c = Some((milli / 1000) as i16);
                        break;
                    }
                }
            }
        }
    }

    SmartHealth {
        drive_model: model,
        health_pct: None,
        percentage_used: None,
        available_spare_pct: None,
        temperature_c: temp_c,
        lifetime_tbw_bytes: None,
        boot_written_bytes: None,
        source: SmartSource::LinuxSysfs,
    }
}

#[cfg(target_os = "linux")]
fn probe_linux_block_written_bytes() -> Option<u64> {
    let candidates = [
        "/sys/block/nvme0n1/stat",
        "/sys/block/sda/stat",
        "/sys/block/vda/stat",
    ];
    for path in candidates {
        if let Ok(raw) = std::fs::read_to_string(path) {
            let fields: Vec<&str> = raw.split_whitespace().collect();
            if fields.len() >= 7 {
                if let Ok(write_sectors) = fields[6].parse::<u64>() {
                    return Some(write_sectors.saturating_mul(512));
                }
            }
        }
    }
    None
}
