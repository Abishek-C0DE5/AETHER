// AETHER Native Windows Win32 C FFI Shim for Blood v0.0.28
// 100% real Win32 APIs: SetWinEventHook, GlobalMemoryStatusEx, EnumWindows,
// K32EmptyWorkingSet, SetProcessWorkingSetSizeEx, SetProcessInformation (EcoQoS),
// SetPriorityClass, RegisterHotKey (Alt+Space), Shell_NotifyIconW, ShellExecuteW.

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <psapi.h>
#include <shellapi.h>
#include <dwmapi.h>
#include <stdint.h>
#include <stddef.h>
#include <string.h>
#include <stdio.h>

#ifndef PROCESS_POWER_THROTTLING_CURRENT_VERSION
#define PROCESS_POWER_THROTTLING_CURRENT_VERSION 1
#endif
#ifndef PROCESS_POWER_THROTTLING_EXECUTION_SPEED
#define PROCESS_POWER_THROTTLING_EXECUTION_SPEED 0x1
#endif

typedef struct {
    uint64_t total_bytes;
    uint64_t available_bytes;
    uint64_t used_bytes;
    uint32_t load_percent;
    uint32_t is_elevated;
} AetherMemStats;

typedef struct {
    uint64_t before_bytes;
    uint64_t after_bytes;
    uint64_t reclaimed_bytes;
    uint32_t original_priority;
    uint32_t applied_mask; // bit 0: ecoqos, bit 1: prio, bit 2: trim
} AetherTrimResult;

// ---------------------------------------------------------------------------
// Zero-polling Focus Hook + Alt+Space Global Hotkey + System Tray Thread
// ---------------------------------------------------------------------------
#define AETHER_HOTKEY_ID 0xAE74
#define AETHER_TRAY_UID  0xAE75
#define AETHER_WM_TRAY   (WM_APP + 101)

static volatile LONG g_last_fg_pid = 0;
static volatile LONG g_fg_seq = 0;
static volatile LONG g_hotkey_count = 0;
static DWORD g_hook_tid = 0;
static HANDLE g_hook_thread = NULL;
static HWND g_msg_hwnd = NULL;

// Clean Exit Guarantee registry (tracks every modified PID -> original priority)
#define MAX_MODIFIED_PIDS 1024
typedef struct {
    DWORD pid;
    DWORD orig_priority;
    int active;
} SavedPidEntry;

static SavedPidEntry g_saved_pids[MAX_MODIFIED_PIDS];
static CRITICAL_SECTION g_saved_lock;
static LONG g_saved_lock_init = 0;

static void ensure_saved_lock(void) {
    if (InterlockedCompareExchange(&g_saved_lock_init, 1, 0) == 0) {
        InitializeCriticalSection(&g_saved_lock);
    }
}

static void record_modified_pid(DWORD pid, DWORD orig_prio) {
    ensure_saved_lock();
    EnterCriticalSection(&g_saved_lock);
    for (int i = 0; i < MAX_MODIFIED_PIDS; i++) {
        if (g_saved_pids[i].active && g_saved_pids[i].pid == pid) {
            LeaveCriticalSection(&g_saved_lock);
            return;
        }
    }
    for (int i = 0; i < MAX_MODIFIED_PIDS; i++) {
        if (!g_saved_pids[i].active) {
            g_saved_pids[i].pid = pid;
            g_saved_pids[i].orig_priority = orig_prio;
            g_saved_pids[i].active = 1;
            break;
        }
    }
    LeaveCriticalSection(&g_saved_lock);
}

static DWORD take_modified_pid(DWORD pid) {
    ensure_saved_lock();
    DWORD orig = NORMAL_PRIORITY_CLASS;
    EnterCriticalSection(&g_saved_lock);
    for (int i = 0; i < MAX_MODIFIED_PIDS; i++) {
        if (g_saved_pids[i].active && g_saved_pids[i].pid == pid) {
            orig = g_saved_pids[i].orig_priority ? g_saved_pids[i].orig_priority : NORMAL_PRIORITY_CLASS;
            g_saved_pids[i].active = 0;
            break;
        }
    }
    LeaveCriticalSection(&g_saved_lock);
    return orig;
}

static void CALLBACK aether_win_event_proc(
    HWINEVENTHOOK hook,
    DWORD event,
    HWND hwnd,
    LONG idObject,
    LONG idChild,
    DWORD dwEventThread,
    DWORD dwmsEventTime
) {
    (void)hook; (void)event; (void)idObject; (void)idChild;
    (void)dwEventThread; (void)dwmsEventTime;
    if (!hwnd) return;
    DWORD pid = 0;
    GetWindowThreadProcessId(hwnd, &pid);
    if (pid != 0) {
        InterlockedExchange(&g_last_fg_pid, (LONG)pid);
        InterlockedIncrement(&g_fg_seq);
    }
}

static LRESULT CALLBACK aether_msg_wnd_proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
    if (msg == WM_HOTKEY && wp == AETHER_HOTKEY_ID) {
        InterlockedIncrement(&g_hotkey_count);
        return 0;
    }
    return DefWindowProcW(hwnd, msg, wp, lp);
}

static DWORD WINAPI aether_hook_thread_fn(LPVOID param) {
    (void)param;
    g_hook_tid = GetCurrentThreadId();

    WNDCLASSW wc;
    memset(&wc, 0, sizeof(wc));
    wc.lpfnWndProc = aether_msg_wnd_proc;
    wc.hInstance = GetModuleHandleW(NULL);
    wc.lpszClassName = L"AetherBloodMsgClass";
    RegisterClassW(&wc);

    g_msg_hwnd = CreateWindowExW(
        0, wc.lpszClassName, L"AETHER", 0,
        0, 0, 0, 0, HWND_MESSAGE, NULL, wc.hInstance, NULL
    );

    // Register global Alt + Space hotkey
    if (g_msg_hwnd) {
        RegisterHotKey(g_msg_hwnd, AETHER_HOTKEY_ID, MOD_ALT | MOD_NOREPEAT, VK_SPACE);

        // Add Windows System Tray icon
        NOTIFYICONDATAW nid;
        memset(&nid, 0, sizeof(nid));
        nid.cbSize = sizeof(nid);
        nid.hWnd = g_msg_hwnd;
        nid.uID = AETHER_TRAY_UID;
        nid.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        nid.uCallbackMessage = AETHER_WM_TRAY;
        nid.hIcon = LoadIconW(NULL, MAKEINTRESOURCEW(32512));
        wcsncpy_s(nid.szTip, 128, L"AETHER (Blood) - Focus-Aware Core", _TRUNCATE);
        Shell_NotifyIconW(NIM_ADD, &nid);
    }

    // Zero-polling foreground window focus hook
    HWINEVENTHOOK hook = SetWinEventHook(
        EVENT_SYSTEM_FOREGROUND,
        EVENT_SYSTEM_FOREGROUND,
        NULL,
        aether_win_event_proc,
        0,
        0,
        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS
    );

    // Capture initial foreground PID
    HWND fg = GetForegroundWindow();
    if (fg) {
        DWORD pid = 0;
        GetWindowThreadProcessId(fg, &pid);
        if (pid) {
            InterlockedExchange(&g_last_fg_pid, (LONG)pid);
            InterlockedIncrement(&g_fg_seq);
        }
    }

    MSG m;
    while (GetMessageW(&m, NULL, 0, 0) > 0) {
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }

    if (hook) UnhookWinEvent(hook);
    if (g_msg_hwnd) {
        UnregisterHotKey(g_msg_hwnd, AETHER_HOTKEY_ID);
        NOTIFYICONDATAW nid;
        memset(&nid, 0, sizeof(nid));
        nid.cbSize = sizeof(nid);
        nid.hWnd = g_msg_hwnd;
        nid.uID = AETHER_TRAY_UID;
        Shell_NotifyIconW(NIM_DELETE, &nid);
        DestroyWindow(g_msg_hwnd);
        g_msg_hwnd = NULL;
    }
    return 0;
}

uint32_t aether_win32_start_hooks(void) {
    ensure_saved_lock();
    if (g_hook_thread != NULL) return 1;
    g_hook_thread = CreateThread(NULL, 0, aether_hook_thread_fn, NULL, 0, NULL);
    return g_hook_thread != NULL ? 1 : 0;
}

void aether_win32_stop_hooks(void) {
    if (g_hook_tid != 0) {
        PostThreadMessageW(g_hook_tid, WM_QUIT, 0, 0);
    }
    if (g_hook_thread != NULL) {
        WaitForSingleObject(g_hook_thread, 2000);
        CloseHandle(g_hook_thread);
        g_hook_thread = NULL;
        g_hook_tid = 0;
    }
}

uint32_t aether_win32_foreground_pid(void) {
    LONG pid = InterlockedCompareExchange(&g_last_fg_pid, 0, 0);
    if (pid > 0) return (uint32_t)pid;
    HWND fg = GetForegroundWindow();
    if (!fg) return 0;
    DWORD dpid = 0;
    GetWindowThreadProcessId(fg, &dpid);
    return (uint32_t)dpid;
}

uint32_t aether_win32_poll_hotkey(void) {
    return (uint32_t)InterlockedExchange(&g_hotkey_count, 0);
}

uint32_t aether_win32_current_pid(void) {
    return (uint32_t)GetCurrentProcessId();
}

// ---------------------------------------------------------------------------
// Real System Memory & Elevation Check
// ---------------------------------------------------------------------------
static uint32_t check_elevated(void) {
    HANDLE token = NULL;
    if (!OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &token)) return 0;
    TOKEN_ELEVATION elev;
    DWORD len = 0;
    BOOL ok = GetTokenInformation(token, TokenElevation, &elev, sizeof(elev), &len);
    CloseHandle(token);
    return (ok && elev.TokenIsElevated) ? 1 : 0;
}

AetherMemStats aether_win32_system_memory(void) {
    AetherMemStats out;
    memset(&out, 0, sizeof(out));
    MEMORYSTATUSEX ms;
    ms.dwLength = sizeof(ms);
    if (GlobalMemoryStatusEx(&ms)) {
        out.total_bytes = ms.ullTotalPhys;
        out.available_bytes = ms.ullAvailPhys;
        out.used_bytes = ms.ullTotalPhys - ms.ullAvailPhys;
        out.load_percent = ms.dwMemoryLoad > 100 ? 100 : (uint32_t)ms.dwMemoryLoad;
    }
    out.is_elevated = check_elevated();
    return out;
}

// ---------------------------------------------------------------------------
// Real Process Control: EcoQoS, Priority, EmptyWorkingSet, Clean Restore
// ---------------------------------------------------------------------------
static HANDLE open_for_control(DWORD pid) {
    HANDLE h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_INFORMATION | PROCESS_SET_QUOTA, FALSE, pid);
    if (h) return h;
    h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION | PROCESS_SET_QUOTA, FALSE, pid);
    if (h) return h;
    return OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION, FALSE, pid);
}

static uint64_t query_ws_bytes(HANDLE h) {
    PROCESS_MEMORY_COUNTERS_EX pmc;
    memset(&pmc, 0, sizeof(pmc));
    pmc.cb = sizeof(pmc);
    if (K32GetProcessMemoryInfo(h, (PROCESS_MEMORY_COUNTERS *)&pmc, sizeof(pmc))) {
        return (uint64_t)pmc.WorkingSetSize;
    }
    return 0;
}

AetherTrimResult aether_win32_park_pid(uint32_t pid) {
    AetherTrimResult res;
    memset(&res, 0, sizeof(res));
    if (pid <= 4) return res;

    HANDLE h = open_for_control((DWORD)pid);
    if (!h) return res;

    DWORD orig_prio = GetPriorityClass(h);
    res.original_priority = (uint32_t)orig_prio;
    res.before_bytes = query_ws_bytes(h);

    // 1. Enable Windows Efficiency Mode (EcoQoS)
    PROCESS_POWER_THROTTLING_STATE ppts;
    memset(&ppts, 0, sizeof(ppts));
    ppts.Version = PROCESS_POWER_THROTTLING_CURRENT_VERSION;
    ppts.ControlMask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    ppts.StateMask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    if (SetProcessInformation(h, ProcessPowerThrottling, &ppts, sizeof(ppts))) {
        res.applied_mask |= 1;
    }

    // 2. Lower process priority to BELOW_NORMAL_PRIORITY_CLASS
    if (SetPriorityClass(h, BELOW_NORMAL_PRIORITY_CLASS)) {
        res.applied_mask |= 2;
    }

    // 3. Trim unused working set via K32EmptyWorkingSet / SetProcessWorkingSetSizeEx
    BOOL trimmed = K32EmptyWorkingSet(h);
    if (!trimmed) {
        trimmed = SetProcessWorkingSetSizeEx(h, (SIZE_T)-1, (SIZE_T)-1, 0);
    }
    if (trimmed) {
        res.applied_mask |= 4;
    }

    res.after_bytes = query_ws_bytes(h);
    res.reclaimed_bytes = res.before_bytes > res.after_bytes ? (res.before_bytes - res.after_bytes) : 0;

    if (res.applied_mask != 0) {
        record_modified_pid((DWORD)pid, orig_prio);
    }

    CloseHandle(h);
    return res;
}

uint32_t aether_win32_restore_pid(uint32_t pid, uint32_t boost) {
    if (pid <= 4) return 0;
    HANDLE h = open_for_control((DWORD)pid);
    if (!h) return 0;

    DWORD orig_prio = boost ? GetPriorityClass(h) : take_modified_pid((DWORD)pid);
    if (boost) {
        record_modified_pid((DWORD)pid, orig_prio);
    }

    PROCESS_POWER_THROTTLING_STATE ppts;
    memset(&ppts, 0, sizeof(ppts));
    ppts.Version = PROCESS_POWER_THROTTLING_CURRENT_VERSION;
    if (boost) {
        // HighQoS: disable power throttling explicitly
        ppts.ControlMask = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
        ppts.StateMask = 0;
    } else {
        // Return execution speed management to Windows OS default
        ppts.ControlMask = 0;
        ppts.StateMask = 0;
    }
    BOOL eco_ok = SetProcessInformation(h, ProcessPowerThrottling, &ppts, sizeof(ppts));
    DWORD target_prio = boost ? ABOVE_NORMAL_PRIORITY_CLASS : (orig_prio ? orig_prio : NORMAL_PRIORITY_CLASS);
    BOOL prio_ok = SetPriorityClass(h, target_prio);

    CloseHandle(h);
    return (eco_ok || prio_ok) ? 1 : 0;
}

uint32_t aether_win32_restore_all(void) {
    ensure_saved_lock();
    uint32_t count = 0;
    EnterCriticalSection(&g_saved_lock);
    for (int i = 0; i < MAX_MODIFIED_PIDS; i++) {
        if (g_saved_pids[i].active) {
            DWORD pid = g_saved_pids[i].pid;
            DWORD orig = g_saved_pids[i].orig_priority ? g_saved_pids[i].orig_priority : NORMAL_PRIORITY_CLASS;
            g_saved_pids[i].active = 0;
            HANDLE h = open_for_control(pid);
            if (h) {
                PROCESS_POWER_THROTTLING_STATE ppts;
                memset(&ppts, 0, sizeof(ppts));
                ppts.Version = PROCESS_POWER_THROTTLING_CURRENT_VERSION;
                SetProcessInformation(h, ProcessPowerThrottling, &ppts, sizeof(ppts));
                SetPriorityClass(h, orig);
                CloseHandle(h);
                count++;
            }
        }
    }
    LeaveCriticalSection(&g_saved_lock);
    return count;
}

// Writes UTF-8 executable filename for a PID into Blood's mutable byte buffer; returns byte length.
uint64_t aether_win32_get_exe_name(uint32_t pid, uint8_t *out_buf, size_t out_cap) {
    if (!out_buf || out_cap == 0 || pid <= 4) return 0;
    HANDLE h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, (DWORD)pid);
    if (!h) return 0;
    WCHAR wpath[1024];
    DWORD wlen = 1024;
    uint64_t written = 0;
    if (QueryFullProcessImageNameW(h, 0, wpath, &wlen) && wlen > 0) {
        const WCHAR *leaf = wpath;
        for (DWORD i = 0; i < wlen; i++) {
            if (wpath[i] == L'\\' || wpath[i] == L'/') {
                leaf = &wpath[i + 1];
            }
        }
        int n = WideCharToMultiByte(CP_UTF8, 0, leaf, -1, (char *)out_buf, (int)out_cap, NULL, NULL);
        if (n > 1) written = (uint64_t)(n - 1);
    }
    CloseHandle(h);
    return written;
}

uint64_t aether_win32_get_working_set(uint32_t pid) {
    if (pid <= 4) return 0;
    HANDLE h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, (DWORD)pid);
    if (!h) return 0;
    uint64_t ws = query_ws_bytes(h);
    CloseHandle(h);
    return ws;
}

uint32_t aether_win32_shell_launch(const uint8_t *target, size_t target_len) {
    if (!target || target_len == 0) return 0;
    WCHAR wtarget[1024];
    int n = MultiByteToWideChar(CP_UTF8, 0, (const char *)target, (int)target_len, wtarget, 1023);
    if (n <= 0) return 0;
    wtarget[n] = L'\0';
    HINSTANCE r = ShellExecuteW(NULL, L"open", wtarget, NULL, NULL, SW_SHOWNORMAL);
    return ((intptr_t)r > 32) ? 1 : 0;
}

void aether_win32_sleep_ms(uint32_t ms) {
    Sleep(ms);
}
