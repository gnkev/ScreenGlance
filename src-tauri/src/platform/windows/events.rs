//! A dedicated thread that listens for Windows notifications and forwards them
//! as [`SystemEvent`]s: foreground changes (SetWinEventHook), lock/unlock
//! (WTSRegisterSessionNotification), sleep/resume (WM_POWERBROADCAST) and
//! logoff/shutdown (WM_ENDSESSION).
//!
//! Hooks and window messages are delivered to the thread that registered
//! them, and only while that thread runs a message loop, hence the thread.

use std::cell::RefCell;
use std::io;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use ::windows::Win32::System::Threading::GetCurrentThreadId;
use ::windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EVENT_SYSTEM_FOREGROUND,
    GetMessageW, MSG, PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PBT_APMSUSPEND,
    PostThreadMessageW, RegisterClassW, TranslateMessage, WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT,
    WM_CLOSE, WM_ENDSESSION, WM_POWERBROADCAST, WM_QUIT, WM_WTSSESSION_CHANGE, WNDCLASSW,
    WS_OVERLAPPED, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
};
use ::windows::core::{PCWSTR, w};

use crate::platform::SystemEvent;

pub type Handler = Box<dyn Fn(SystemEvent) + Send>;

thread_local! {
    // Win32 callbacks are plain functions that can't capture variables, so the
    // handler sits in a thread-local that only the event thread touches.
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

pub struct EventThread {
    thread_id: u32,
    join: Option<JoinHandle<()>>,
}

pub fn spawn(handler: Handler) -> io::Result<EventThread> {
    let (id_tx, id_rx) = mpsc::channel();
    let join = thread::Builder::new()
        .name("win-events".into())
        .spawn(move || {
            // SAFETY: no arguments.
            let _ = id_tx.send(unsafe { GetCurrentThreadId() });
            HANDLER.with(|h| *h.borrow_mut() = Some(handler));
            if let Err(e) = run_message_loop() {
                log::error!("Windows event listener failed: {e}");
            }
            HANDLER.with(|h| h.borrow_mut().take());
        })?;
    let thread_id = id_rx
        .recv()
        .map_err(|_| io::Error::other("event thread exited during startup"))?;
    Ok(EventThread {
        thread_id,
        join: Some(join),
    })
}

impl EventThread {
    pub fn stop(mut self) {
        // SAFETY: posting WM_QUIT to a thread we created.
        let posted = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
        // Only wait if the quit message was delivered; otherwise joining could hang.
        if posted.is_ok()
            && let Some(join) = self.join.take()
        {
            let _ = join.join();
        }
    }
}

fn run_message_loop() -> ::windows::core::Result<()> {
    // SAFETY: standard window-class registration and message loop, all on this thread.
    unsafe {
        let instance = GetModuleHandleW(PCWSTR::null())?;
        let class_name = w!("ScreenGlanceEventSink");
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(::windows::core::Error::from_thread());
        }
        // A real top-level window that is never shown. A message-only window
        // would be lighter but doesn't receive broadcasts like WM_POWERBROADCAST.
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class_name,
            w!("ScreenGlance event listener"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;

        if let Err(e) = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) {
            log::warn!("lock/unlock notifications unavailable: {e}");
        }
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(win_event_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        if hook.is_invalid() {
            log::warn!("foreground hook unavailable; relying on the 1 s poll");
        }

        let mut msg = MSG::default();
        loop {
            // 0 = WM_QUIT, -1 = error.
            let result = GetMessageW(&mut msg, None, 0, 0).0;
            if result == 0 || result == -1 {
                break;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !hook.is_invalid() {
            let _ = UnhookWinEvent(hook);
        }
        let _ = WTSUnRegisterSessionNotification(hwnd);
        let _ = DestroyWindow(hwnd);
    }
    Ok(())
}

fn emit(event: SystemEvent) {
    HANDLER.with(|cell| {
        if let Ok(handler) = cell.try_borrow()
            && let Some(handler) = handler.as_ref()
        {
            handler(event);
        }
    });
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_WTSSESSION_CHANGE => {
            match wparam.0 as u32 {
                WTS_SESSION_LOCK => emit(SystemEvent::Locked),
                WTS_SESSION_UNLOCK => emit(SystemEvent::Unlocked),
                _ => {}
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST => {
            match wparam.0 as u32 {
                PBT_APMSUSPEND => emit(SystemEvent::Suspending),
                PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND => emit(SystemEvent::Resumed),
                _ => {}
            }
            LRESULT(1)
        }
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                emit(SystemEvent::EndingSession);
            }
            LRESULT(0)
        }
        // Another program (or a stray script) asking this hidden window to close
        // would otherwise destroy it and silently stop lock/sleep notifications.
        WM_CLOSE => LRESULT(0),
        // SAFETY: default handling for every message we don't care about.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_FOREGROUND {
        emit(SystemEvent::ForegroundChanged);
    }
}
