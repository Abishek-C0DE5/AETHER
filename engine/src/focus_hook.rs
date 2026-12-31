//! Zero-polling foreground window focus detection via `SetWinEventHook(EVENT_SYSTEM_FOREGROUND)`.
//! Runs on a dedicated lightweight Win32 message-loop thread consuming ~0% CPU when idle.

use crossbeam_channel::{Receiver, Sender};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

#[derive(Debug, Clone, Copy)]
pub struct FocusEvent {
    pub pid: u32,
    pub hwnd: isize,
}

static FOCUS_TX: Mutex<Option<Sender<FocusEvent>>> = Mutex::new(None);

pub struct FocusHook {
    thread_id: Arc<AtomicU32>,
    handle: Option<JoinHandle<()>>,
    pub rx: Receiver<FocusEvent>,
}

impl FocusHook {
    /// Starts the dedicated Win32 `EVENT_SYSTEM_FOREGROUND` hook thread.
    pub fn start() -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        *FOCUS_TX.lock() = Some(tx);

        let thread_id = Arc::new(AtomicU32::new(0));
        let tid_clone = Arc::clone(&thread_id);

        let handle = thread::Builder::new()
            .name("aether-focus-hook".to_string())
            .spawn(move || {
                #[cfg(windows)]
                run_win32_hook_loop(tid_clone);
                #[cfg(not(windows))]
                let _ = tid_clone;
            })
            .ok();

        Self {
            thread_id,
            handle,
            rx,
        }
    }

    /// Cleanly posts `WM_QUIT` to the hook thread, unhooks `SetWinEventHook`, and joins.
    pub fn stop(&mut self) {
        #[cfg(windows)]
        {
            let tid = self.thread_id.load(Ordering::SeqCst);
            if tid != 0 {
                unsafe {
                    use windows::Win32::Foundation::{LPARAM, WPARAM};
                    use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_QUIT};
                    let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
                }
            }
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        *FOCUS_TX.lock() = None;
    }
}

impl Drop for FocusHook {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(windows)]
fn run_win32_hook_loop(thread_id_slot: Arc<AtomicU32>) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::GetCurrentThreadId;
    use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, GetWindowThreadProcessId, TranslateMessage,
        EVENT_SYSTEM_FOREGROUND, MSG, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
    };

    unsafe extern "system" fn win_event_proc(
        _hook: HWINEVENTHOOK,
        _event: u32,
        hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _event_thread: u32,
        _event_time: u32,
    ) {
        if hwnd.0.is_null() {
            return;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return;
        }
        if let Some(tx) = FOCUS_TX.lock().as_ref() {
            let _ = tx.send(FocusEvent {
                pid,
                hwnd: hwnd.0 as isize,
            });
        }
    }

    unsafe {
        let tid = GetCurrentThreadId();
        thread_id_slot.store(tid, Ordering::SeqCst);

        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, HWND::default(), 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !hook.is_invalid() {
            let _ = UnhookWinEvent(hook);
        }
    }
}
