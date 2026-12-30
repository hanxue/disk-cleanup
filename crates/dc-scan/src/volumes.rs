//! Volume metadata + elevation probing (read-only Win32 calls).

use anyhow::Result;
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDriveStringsW,
    GetVolumeInformationW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};

const DRIVE_FIXED: u32 = 3;

#[derive(Debug, Clone)]
pub struct VolumeInfo {
    pub drive: char,
    pub fs_type: String,
    pub total_bytes: u64,
    pub free_bytes: u64,
    /// True when a raw read-only volume handle can be opened (MFT mode possible).
    pub raw_read_ok: bool,
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Fixed drives with filesystem type, capacity and raw-read capability.
pub fn list_volumes() -> Result<Vec<VolumeInfo>> {
    let mut buf = vec![0u16; 512];
    let len = unsafe { GetLogicalDriveStringsW(buf.len() as u32, buf.as_mut_ptr()) };
    buf.truncate(len as usize);

    let mut out = Vec::new();
    for root in buf.split(|&c| c == 0).filter(|s| !s.is_empty()) {
        let root_str = String::from_utf16_lossy(root); // e.g. "C:\"
        let drive = root_str.chars().next().unwrap_or('?');
        let root_w = wide(&root_str);
        let kind = unsafe { GetDriveTypeW(root_w.as_ptr()) };
        if kind != DRIVE_FIXED {
            continue;
        }

        let mut fs_buf = [0u16; 32];
        let ok = unsafe {
            GetVolumeInformationW(
                root_w.as_ptr(),
                std::ptr::null_mut(),
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                fs_buf.as_mut_ptr(),
                fs_buf.len() as u32,
            )
        };
        let fs_type = if ok != 0 {
            let end = fs_buf.iter().position(|&c| c == 0).unwrap_or(fs_buf.len());
            String::from_utf16_lossy(&fs_buf[..end])
        } else {
            "unknown".into()
        };

        let mut free_avail: u64 = 0;
        let mut total: u64 = 0;
        let mut _free_total: u64 = 0;
        unsafe {
            GetDiskFreeSpaceExW(root_w.as_ptr(), &mut free_avail, &mut total, &mut _free_total);
        }

        out.push(VolumeInfo {
            drive,
            fs_type,
            total_bytes: total,
            free_bytes: free_avail,
            raw_read_ok: can_read_raw(drive),
        });
    }
    Ok(out)
}

/// Probe: can we open the raw volume read-only? Requires admin on NTFS.
/// This is both the elevation check and the MFT feasibility check.
pub fn can_read_raw(drive: char) -> bool {
    let path = wide(&format!("\\\\.\\{drive}:"));
    let h = unsafe {
        CreateFileW(
            path.as_ptr(),
            GENERIC_READ,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            std::ptr::null(),
            OPEN_EXISTING,
            0,
            std::ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        return false;
    }
    unsafe { CloseHandle(h) };
    true
}

/// Practical elevation check: raw read of C: succeeds only when elevated
/// (or otherwise granted raw-volume read rights).
pub fn is_elevated() -> bool {
    can_read_raw('C')
}

/// Total size of a fixed volume in bytes (via GetDiskFreeSpaceExW); 0 on failure.
/// Raw volume handles report 0 length through `File::metadata()`, so MFT mode uses
/// this to size the sector-aligned reader (see `aligned::for_volume`).
pub fn volume_total_bytes(drive: char) -> u64 {
    let root_w = wide(&format!("{drive}:\\"));
    let mut total: u64 = 0;
    unsafe {
        GetDiskFreeSpaceExW(root_w.as_ptr(), std::ptr::null_mut(), &mut total, std::ptr::null_mut());
    }
    total
}