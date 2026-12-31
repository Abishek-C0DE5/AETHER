//! Real Windows Win32 API integration via `windows-rs`.
//! Every memory stat, window enumeration, priority change, EcoQoS toggle,
//! working-set trim, and icon extraction invokes genuine Windows OS APIs.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::path::Path;

#[cfg(windows)]
use windows::{
    core::{PCWSTR, PWSTR},
    Win32::Foundation::{CloseHandle, BOOL, HANDLE, HWND, LPARAM, MAX_PATH},
    Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED},
    Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    },
    Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY},
    Win32::System::Memory::{SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS},
    Win32::System::ProcessStatus::{
        K32EmptyWorkingSet, K32EnumProcesses, K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX,
    },
    Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
    Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, GetPriorityClass, OpenProcess, OpenProcessToken,
        ProcessPowerThrottling, QueryFullProcessImageNameW, SetPriorityClass,
        SetProcessInformation, ABOVE_NORMAL_PRIORITY_CLASS,
        BELOW_NORMAL_PRIORITY_CLASS, HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS,
        NORMAL_PRIORITY_CLASS, PROCESS_ACCESS_RIGHTS, PROCESS_NAME_WIN32,
        PROCESS_POWER_THROTTLING_CURRENT_VERSION, PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_INFORMATION,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_QUOTA,
    },
    Win32::UI::Shell::{SHGetFileInfoW, ShellExecuteW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON},
    Win32::UI::WindowsAndMessaging::{
        DestroyIcon, EnumWindows, GetForegroundWindow, GetIconInfo, GetWindowLongW,
        GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
        GWL_EXSTYLE, ICONINFO, SW_SHOWNORMAL, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    },
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemMemoryStats {
    pub total_bytes: u64,
    pub available_bytes: u64,
    pub used_bytes: u64,
    pub load_percent: u8,
}

#[derive(Debug, Clone)]
pub struct WindowInfo {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub is_foreground: bool,
}

#[derive(Debug, Clone)]
pub struct ProcessSnapshot {
    pub pid: u32,
    pub exe_name: String,
    pub exe_path: String,
    pub working_set_bytes: u64,
    pub private_bytes: u64,
    pub priority_class: u32,
}

#[derive(Debug, Clone, Copy)]
pub struct TrimOutcome {
    pub before_bytes: u64,
    pub after_bytes: u64,
    pub reclaimed_bytes: u64,
    pub eco_qos_applied: bool,
    pub priority_applied: bool,
    pub trimmed: bool,
    pub original_priority: Option<u32>,
}

/// Returns the current process ID.
pub fn current_pid() -> u32 {
    #[cfg(windows)]
    unsafe {
        GetCurrentProcessId()
    }
    #[cfg(not(windows))]
    {
        std::process::id()
    }
}

/// Checks whether AETHER is running with Windows Administrator privileges.
pub fn is_process_elevated() -> bool {
    #[cfg(windows)]
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut ret_len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut ret_len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Queries real physical RAM usage via `GlobalMemoryStatusEx`.
pub fn get_system_memory() -> SystemMemoryStats {
    #[cfg(windows)]
    unsafe {
        let mut mem = MEMORYSTATUSEX {
            dwLength: size_of::<MEMORYSTATUSEX>() as u32,
            ..zeroed()
        };
        if GlobalMemoryStatusEx(&mut mem).is_ok() {
            let total = mem.ullTotalPhys;
            let avail = mem.ullAvailPhys;
            let used = total.saturating_sub(avail);
            return SystemMemoryStats {
                total_bytes: total,
                available_bytes: avail,
                used_bytes: used,
                load_percent: mem.dwMemoryLoad.min(100) as u8,
            };
        }
    }
    SystemMemoryStats {
        total_bytes: 0,
        available_bytes: 0,
        used_bytes: 0,
        load_percent: 0,
    }
}

/// Returns `(pid, hwnd)` of the currently focused foreground window.
pub fn get_foreground_process() -> Option<(u32, isize)> {
    #[cfg(windows)]
    unsafe {
        let hwnd = GetForegroundWindow();
        if hwnd.0.is_null() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return None;
        }
        Some((pid, hwnd.0 as isize))
    }
    #[cfg(not(windows))]
    {
        None
    }
}

/// Returns `(exe_name, exe_path)` for a given PID using `QueryFullProcessImageNameW`.
pub fn get_process_exe(pid: u32) -> Option<(String, String)> {
    #[cfg(windows)]
    unsafe {
        if pid <= 4 {
            return None;
        }
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let res = query_exe_from_handle(handle);
        let _ = CloseHandle(handle);
        res
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

#[cfg(windows)]
unsafe fn query_exe_from_handle(handle: HANDLE) -> Option<(String, String)> {
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    if QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len)
        .is_err()
        || len == 0
    {
        return None;
    }
    let full_path = String::from_utf16_lossy(&buf[..len as usize]);
    let exe_name = Path::new(&full_path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| full_path.clone());
    Some((exe_name, full_path))
}

#[cfg(windows)]
unsafe fn query_memory_from_handle(handle: HANDLE) -> Option<(u64, u64)> {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
        ..zeroed()
    };
    let ok = K32GetProcessMemoryInfo(
        handle,
        &mut counters as *mut PROCESS_MEMORY_COUNTERS_EX as *mut _,
        size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
    );
    if ok.as_bool() {
        Some((counters.WorkingSetSize as u64, counters.PrivateUsage as u64))
    } else {
        None
    }
}

/// Queries live WorkingSetSize and PrivateUsage bytes for a PID.
pub fn get_process_memory(pid: u32) -> Option<(u64, u64)> {
    #[cfg(windows)]
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let res = query_memory_from_handle(handle);
        let _ = CloseHandle(handle);
        res
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

/// Enumerates visible top-level user windows via `EnumWindows`, skipping invisible/cloaked/tool windows.
pub fn enumerate_user_windows() -> Vec<WindowInfo> {
    #[cfg(windows)]
    unsafe {
        struct EnumCtx {
            fg_hwnd: isize,
            windows: Vec<WindowInfo>,
        }

        unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let ctx = &mut *(lparam.0 as *mut EnumCtx);
            if !IsWindowVisible(hwnd).as_bool() {
                return BOOL(1);
            }

            let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
            if (ex_style & WS_EX_TOOLWINDOW.0) != 0 || (ex_style & WS_EX_NOACTIVATE.0) != 0 {
                return BOOL(1);
            }

            // Skip DWM-cloaked UWP background windows
            let mut cloaked: u32 = 0;
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut c_void,
                size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked != 0
            {
                return BOOL(1);
            }

            let title_len = GetWindowTextLengthW(hwnd);
            if title_len <= 0 {
                return BOOL(1);
            }

            let mut title_buf = vec![0u16; (title_len + 1) as usize];
            let copied = GetWindowTextW(hwnd, &mut title_buf);
            if copied <= 0 {
                return BOOL(1);
            }
            let title = String::from_utf16_lossy(&title_buf[..copied as usize])
                .trim()
                .to_string();
            if title.is_empty() || title == "Program Manager" {
                return BOOL(1);
            }

            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return BOOL(1);
            }

            ctx.windows.push(WindowInfo {
                hwnd: hwnd.0 as isize,
                pid,
                title,
                is_foreground: hwnd.0 as isize == ctx.fg_hwnd,
            });
            BOOL(1)
        }

        let fg = GetForegroundWindow();
        let mut ctx = EnumCtx {
            fg_hwnd: fg.0 as isize,
            windows: Vec::with_capacity(64),
        };
        let _ = EnumWindows(Some(callback), LPARAM(&mut ctx as *mut EnumCtx as isize));
        ctx.windows
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Enumerates all inspectable running processes with real memory & priority readings.
pub fn enumerate_all_processes() -> HashMap<u32, ProcessSnapshot> {
    let mut map = HashMap::new();
    #[cfg(windows)]
    unsafe {
        let mut pids = vec![0u32; 2048];
        let mut bytes_returned = 0u32;
        loop {
            let cap_bytes = (pids.len() * size_of::<u32>()) as u32;
            if !K32EnumProcesses(pids.as_mut_ptr(), cap_bytes, &mut bytes_returned).as_bool() {
                return map;
            }
            let count = (bytes_returned as usize) / size_of::<u32>();
            if count < pids.len() {
                pids.truncate(count);
                break;
            }
            pids.resize(pids.len() * 2, 0);
        }

        for pid in pids {
            if pid <= 4 {
                continue;
            }
            let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                continue;
            };
            if let Some((exe_name, exe_path)) = query_exe_from_handle(handle) {
                let (ws, priv_bytes) = query_memory_from_handle(handle).unwrap_or((0, 0));
                let priority = GetPriorityClass(handle);
                map.insert(
                    pid,
                    ProcessSnapshot {
                        pid,
                        exe_name,
                        exe_path,
                        working_set_bytes: ws,
                        private_bytes: priv_bytes,
                        priority_class: priority,
                    },
                );
            }
            let _ = CloseHandle(handle);
        }
    }
    map
}

#[cfg(windows)]
unsafe fn open_process_for_control(pid: u32) -> Option<HANDLE> {
    let desired = PROCESS_ACCESS_RIGHTS(
        PROCESS_QUERY_INFORMATION.0 | PROCESS_SET_INFORMATION.0 | PROCESS_SET_QUOTA.0,
    );
    if let Ok(h) = OpenProcess(desired, false, pid) {
        return Some(h);
    }
    let fallback = PROCESS_ACCESS_RIGHTS(
        PROCESS_QUERY_LIMITED_INFORMATION.0 | PROCESS_SET_INFORMATION.0 | PROCESS_SET_QUOTA.0,
    );
    if let Ok(h) = OpenProcess(fallback, false, pid) {
        return Some(h);
    }
    let minimal = PROCESS_ACCESS_RIGHTS(
        PROCESS_QUERY_LIMITED_INFORMATION.0 | PROCESS_SET_INFORMATION.0,
    );
    OpenProcess(minimal, false, pid).ok()
}

/// Applies real Windows Efficiency Mode (`EcoQoS`), `BELOW_NORMAL_PRIORITY_CLASS`,
/// and trims the working set via `EmptyWorkingSet` / `SetProcessWorkingSetSizeEx`.
/// Returns exact measured before/after working set bytes.
pub fn park_pid(pid: u32) -> Option<TrimOutcome> {
    #[cfg(windows)]
    unsafe {
        let handle = open_process_for_control(pid)?;

        let original_prio = GetPriorityClass(handle);
        let original_priority = if original_prio != 0 {
            Some(original_prio)
        } else {
            None
        };

        let (before_ws, _) = query_memory_from_handle(handle).unwrap_or((0, 0));

        // 1. Enable Windows Efficiency Mode (EcoQoS)
        let throttling = PROCESS_POWER_THROTTLING_STATE {
            Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
            ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
            StateMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
        };
        let eco_qos_applied = SetProcessInformation(
            handle,
            ProcessPowerThrottling,
            &throttling as *const _ as *const c_void,
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok();

        // 2. Lower process priority to BELOW_NORMAL_PRIORITY_CLASS
        let priority_applied = SetPriorityClass(handle, BELOW_NORMAL_PRIORITY_CLASS).is_ok();

        // 3. Trim unused working set via EmptyWorkingSet (fallback: SetProcessWorkingSetSizeEx(-1, -1))
        let mut trimmed = K32EmptyWorkingSet(handle).as_bool();
        if !trimmed {
            trimmed = SetProcessWorkingSetSizeEx(
                handle,
                usize::MAX,
                usize::MAX,
                SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
            )
            .is_ok();
        }

        // 4. Measure real post-trim working set bytes
        let (after_ws, _) = query_memory_from_handle(handle).unwrap_or((before_ws, 0));
        let _ = CloseHandle(handle);

        Some(TrimOutcome {
            before_bytes: before_ws,
            after_bytes: after_ws,
            reclaimed_bytes: before_ws.saturating_sub(after_ws),
            eco_qos_applied,
            priority_applied,
            trimmed,
            original_priority,
        })
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        None
    }
}

/// Disables `EcoQoS` and restores the original priority class (or applies `ABOVE_NORMAL_PRIORITY_CLASS` + HighQoS if `boost` is true).
pub fn restore_pid(pid: u32, original_priority: Option<u32>, boost: bool) -> bool {
    #[cfg(windows)]
    unsafe {
        let Some(handle) = open_process_for_control(pid) else {
            return false;
        };

        // Disable EcoQoS: HighQoS (ControlMask = EXECUTION_SPEED, StateMask = 0) when boosting,
        // or return execution-speed management cleanly to OS default (0, 0) on restore.
        let throttling = if boost {
            PROCESS_POWER_THROTTLING_STATE {
                Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                ControlMask: PROCESS_POWER_THROTTLING_EXECUTION_SPEED,
                StateMask: 0,
            }
        } else {
            PROCESS_POWER_THROTTLING_STATE {
                Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
                ControlMask: 0,
                StateMask: 0,
            }
        };
        let eco_ok = SetProcessInformation(
            handle,
            ProcessPowerThrottling,
            &throttling as *const _ as *const c_void,
            size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
        .is_ok();

        let target_prio = if boost {
            ABOVE_NORMAL_PRIORITY_CLASS
        } else {
            match original_priority {
                Some(p) if p != 0 => windows::Win32::System::Threading::PROCESS_CREATION_FLAGS(p),
                _ => NORMAL_PRIORITY_CLASS,
            }
        };
        let prio_ok = SetPriorityClass(handle, target_prio).is_ok();
        let _ = CloseHandle(handle);
        eco_ok || prio_ok
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, original_priority, boost);
        false
    }
}

/// Human-readable label for a Win32 priority class constant.
pub fn priority_label(priority_class: u32) -> &'static str {
    #[cfg(windows)]
    {
        if priority_class == IDLE_PRIORITY_CLASS.0 {
            return "IDLE";
        }
        if priority_class == BELOW_NORMAL_PRIORITY_CLASS.0 {
            return "BELOW_NORMAL";
        }
        if priority_class == NORMAL_PRIORITY_CLASS.0 {
            return "NORMAL";
        }
        if priority_class == ABOVE_NORMAL_PRIORITY_CLASS.0 {
            return "ABOVE_NORMAL";
        }
        if priority_class == HIGH_PRIORITY_CLASS.0 {
            return "HIGH";
        }
        if priority_class == 0 {
            return "SYSTEM";
        }
    }
    let _ = priority_class;
    "NORMAL"
}

/// Launches an executable, shortcut (`.lnk`), URL (`steam://`), or folder via `ShellExecuteW`.
pub fn shell_launch(target: &str, args: Option<&str>, working_dir: Option<&str>) -> Result<(), String> {
    #[cfg(windows)]
    unsafe {
        let verb = to_wide("open");
        let file = to_wide(target);
        let params_w = args.map(to_wide);
        let dir_w = working_dir.map(to_wide);

        let result = ShellExecuteW(
            HWND::default(),
            PCWSTR(verb.as_ptr()),
            PCWSTR(file.as_ptr()),
            params_w
                .as_ref()
                .map(|w| PCWSTR(w.as_ptr()))
                .unwrap_or(PCWSTR::null()),
            dir_w
                .as_ref()
                .map(|w| PCWSTR(w.as_ptr()))
                .unwrap_or(PCWSTR::null()),
            SW_SHOWNORMAL,
        );
        // ShellExecuteW returns > 32 on success.
        if (result.0 as isize) > 32 {
            Ok(())
        } else {
            Err(format!(
                "ShellExecuteW failed for '{}' (code {})",
                target, result.0 as isize
            ))
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (target, args, working_dir);
        Err("Not supported on non-Windows".to_string())
    }
}

/// Extracts the real 32x32 Windows shell icon for an `.exe` or `.lnk` file and encodes it as a `data:image/png;base64,...` URI.
pub fn extract_icon_data_url(path: &str) -> Option<String> {
    #[cfg(windows)]
    unsafe {
        if path.is_empty() || path.len() > (MAX_PATH as usize * 4) {
            return None;
        }
        let wide = to_wide(path);
        let mut shfi = SHFILEINFOW::default();
        let ret = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_NORMAL,
            Some(&mut shfi),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if ret == 0 || shfi.hIcon.is_invalid() {
            return None;
        }

        let hicon = shfi.hIcon;
        let mut icon_info = ICONINFO::default();
        if GetIconInfo(hicon, &mut icon_info).is_err() {
            let _ = DestroyIcon(hicon);
            return None;
        }

        let mut bmp = BITMAP::default();
        let bmp_ok = GetObjectW(
            icon_info.hbmColor,
            size_of::<BITMAP>() as i32,
            Some(&mut bmp as *mut _ as *mut c_void),
        ) != 0;

        let mut data_url = None;
        if bmp_ok && bmp.bmWidth > 0 && bmp.bmHeight > 0 && bmp.bmWidth <= 128 && bmp.bmHeight <= 128 {
            let w = bmp.bmWidth as usize;
            let h = bmp.bmHeight as usize;
            let mut bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: bmp.bmWidth,
                    biHeight: -bmp.bmHeight, // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..zeroed()
                },
                ..zeroed()
            };

            let mut bgra = vec![0u8; w * h * 4];
            let hdc = GetDC(HWND::default());
            let lines = GetDIBits(
                hdc,
                icon_info.hbmColor,
                0,
                h as u32,
                Some(bgra.as_mut_ptr() as *mut c_void),
                &mut bi,
                DIB_RGB_COLORS,
            );
            let _ = ReleaseDC(HWND::default(), hdc);

            if lines > 0 {
                // Convert BGRA -> RGBA and handle icons with zeroed alpha channel
                let mut any_alpha = false;
                let mut rgba = vec![0u8; w * h * 4];
                for i in 0..(w * h) {
                    let b = bgra[i * 4];
                    let g = bgra[i * 4 + 1];
                    let r = bgra[i * 4 + 2];
                    let a = bgra[i * 4 + 3];
                    if a != 0 {
                        any_alpha = true;
                    }
                    rgba[i * 4] = r;
                    rgba[i * 4 + 1] = g;
                    rgba[i * 4 + 2] = b;
                    rgba[i * 4 + 3] = a;
                }
                if !any_alpha {
                    for i in 0..(w * h) {
                        if rgba[i * 4] != 0 || rgba[i * 4 + 1] != 0 || rgba[i * 4 + 2] != 0 {
                            rgba[i * 4 + 3] = 255;
                        }
                    }
                }
                let png_bytes = encode_rgba_png(w as u32, h as u32, &rgba);
                use base64::Engine as _;
                let b64 = base64::engine::general_purpose::STANDARD.encode(png_bytes);
                data_url = Some(format!("data:image/png;base64,{}", b64));
            }
        }

        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(icon_info.hbmColor);
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(icon_info.hbmMask);
        }
        let _ = DestroyIcon(hicon);
        data_url
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

/// Minimal, zero-dependency valid RGBA PNG encoder using uncompressed zlib stored blocks.
pub fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    fn write_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(chunk_type);
        out.extend_from_slice(data);
        let mut hasher = crc32fast::Hasher::new();
        hasher.update(chunk_type);
        hasher.update(data);
        out.extend_from_slice(&hasher.finalize().to_be_bytes());
    }

    // Build raw filtered scanlines (filter type 0 = None)
    let row_bytes = (width as usize) * 4;
    let mut raw = Vec::with_capacity((row_bytes + 1) * (height as usize));
    for y in 0..(height as usize) {
        raw.push(0u8);
        let start = y * row_bytes;
        raw.extend_from_slice(&rgba[start..start + row_bytes]);
    }

    // Wrap raw in valid zlib stream with stored DEFLATE blocks (max 65535 bytes/block)
    let mut zlib = Vec::with_capacity(raw.len() + 32);
    zlib.push(0x78); // CMF: deflate, 32K window
    zlib.push(0x01); // FLG: no dict, check bits

    let mut offset = 0usize;
    while offset < raw.len() {
        let chunk_len = (raw.len() - offset).min(65535);
        let is_final = offset + chunk_len >= raw.len();
        zlib.push(if is_final { 0x01 } else { 0x00 });
        let len_u16 = chunk_len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw[offset..offset + chunk_len]);
        offset += chunk_len;
    }

    // Adler-32 checksum of uncompressed data
    let mut s1: u32 = 1;
    let mut s2: u32 = 0;
    for &b in &raw {
        s1 = (s1 + b as u32) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    let adler = (s2 << 16) | s1;
    zlib.extend_from_slice(&adler.to_be_bytes());

    let mut out = Vec::with_capacity(zlib.len() + 64);
    out.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]); // PNG signature

    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.push(8); // bit depth
    ihdr.push(6); // color type RGBA
    ihdr.push(0); // compression
    ihdr.push(0); // filter
    ihdr.push(0); // interlace
    write_chunk(&mut out, b"IHDR", &ihdr);
    write_chunk(&mut out, b"IDAT", &zlib);
    write_chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(windows)]
fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
