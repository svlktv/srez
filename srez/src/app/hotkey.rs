#![allow(unsafe_op_in_unsafe_fn)]
use super::{Hotkey, REMAP, START};
use std::cell::Cell;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

static HWND_TARGET: AtomicIsize = AtomicIsize::new(0);
static PRIMARY: AtomicBool = AtomicBool::new(false);
static LEARN: AtomicBool = AtomicBool::new(false);
thread_local! { static ACTIVE:Cell<u32>=const{Cell::new(0)}; }

pub fn enable(on: bool) {
    PRIMARY.store(on, Ordering::Relaxed);
}
pub fn listen(on: bool) {
    LEARN.store(on, Ordering::Relaxed);
}
pub fn start(hwnd: HWND) -> bool {
    HWND_TARGET.store(hwnd as isize, Ordering::Relaxed);
    let (ready, rx) = mpsc::sync_channel(1);
    std::thread::spawn(move || unsafe {
        let hk = SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(handler),
            GetModuleHandleW(std::ptr::null()),
            0,
        );
        let _ = ready.send(!hk.is_null());
        if hk.is_null() {
            return;
        }
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        UnhookWindowsHookEx(hk);
    });
    rx.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
}
unsafe extern "system" fn handler(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    let pass = || CallNextHookEx(null_mut(), code, w, l);
    if code < 0 {
        return pass();
    }
    let e = &*(l as *const KBDLLHOOKSTRUCT);
    if e.flags & LLKHF_INJECTED != 0 {
        return pass();
    }
    let down = matches!(w as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
    let key = e.vkCode;
    if ACTIVE.with(|s| s.get() == key) {
        if !down {
            ACTIVE.with(|s| s.set(0));
        }
        return 1;
    }
    let learn = LEARN.load(Ordering::Relaxed);
    let primary = PRIMARY.load(Ordering::Relaxed);
    if !down || (!learn && (!primary || key != u32::from(Hotkey::CAPTURE.key))) {
        return pass();
    }
    let is_down = |k: u16| GetAsyncKeyState(i32::from(k)) < 0;
    let mut mods = 0;
    if is_down(VK_LWIN) || is_down(VK_RWIN) {
        mods |= Hotkey::WIN;
    }
    if is_down(VK_SHIFT) {
        mods |= Hotkey::SHIFT;
    }
    if is_down(VK_CONTROL) {
        mods |= Hotkey::CTRL;
    }
    if is_down(VK_MENU) {
        mods |= Hotkey::ALT;
    }
    let combo = Hotkey {
        mods,
        key: key as u8,
    };
    if learn && key == u32::from(VK_ESCAPE) {
        return pass();
    }
    if (learn && combo.allowed()) || (primary && combo == Hotkey::CAPTURE) {
        ACTIVE.with(|s| s.set(key));
        let target = HWND_TARGET.load(Ordering::Relaxed) as HWND;
        PostMessageW(
            target,
            if learn { REMAP } else { START },
            ((mods as usize) << 8) | key as usize,
            0,
        );
        if mods & Hotkey::WIN != 0 {
            let input = |flags| INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0xe8,
                        wScan: 0,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            };
            SendInput(
                2,
                [input(0), input(KEYEVENTF_KEYUP)].as_ptr(),
                size_of::<INPUT>() as i32,
            );
        }
        return 1;
    }
    pass()
}
