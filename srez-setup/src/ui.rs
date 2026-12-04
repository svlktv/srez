#![allow(unsafe_op_in_unsafe_fn)]
use crate::design::{self, Action, HEIGHT, Hit, Page, WIDTH};
use crate::installer::{self, Choices, Failure, wide};
use std::cell::RefCell;
use std::mem::{size_of, zeroed};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver};
use std::time::Instant;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIMER: usize = 1;
const WM_MOUSELEAVE: u32 = 0x02A3;

enum Screen {
    Options,
    Installing(Receiver<Result<Option<String>, Failure>>, Instant),
    Done {
        folder: PathBuf,
        note: Option<String>,
        existed: bool,
    },
    Failed(Failure),
}

struct Setup {
    screen: Screen,
    choices: Choices,
    hover: Option<Action>,
    focus: Option<Action>,
    tracking: bool,
    context: HWND,
}
thread_local! { static STATE:RefCell<Option<Setup>>=const{RefCell::new(None)}; }

pub fn run() {
    unsafe {
        let lock = CreateMutexW(null(), 0, wide("Local\\Srez.Setup.0").as_ptr());
        let class = wide("SrezSetupWindow");
        if !lock.is_null() && GetLastError() == ERROR_ALREADY_EXISTS {
            let other = FindWindowW(class.as_ptr(), null());
            if !other.is_null() {
                SetForegroundWindow(other);
            }
            CloseHandle(lock);
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let mut icon = LoadIconW(instance, std::ptr::without_provenance::<u16>(1));
        if icon.is_null() {
            icon = LoadIconW(null_mut(), IDI_APPLICATION);
        }
        let cursor = LoadCursorW(null_mut(), IDC_ARROW);
        let window_class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wnd_proc),
            hInstance: instance,
            hIcon: icon,
            hIconSm: icon,
            hCursor: cursor,
            lpszClassName: class.as_ptr(),
            ..zeroed()
        };
        if RegisterClassExW(&window_class) == 0 {
            message(null_mut(), "Не удалось открыть мастер установки.");
            return;
        }
        let (w, h, work) = initial_size();
        let x = work.left + (work.right - work.left - w) / 2;
        let y = work.top + (work.bottom - work.top - h) / 2;
        let window = CreateWindowExW(
            WS_EX_APPWINDOW,
            class.as_ptr(),
            wide("Срез · Установка").as_ptr(),
            WS_POPUP | WS_SYSMENU | WS_MINIMIZEBOX,
            x,
            y,
            w,
            h,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            message(null_mut(), "Не удалось открыть окно установки.");
            return;
        }
        let round = 2_u32;
        DwmSetWindowAttribute(
            window,
            33,
            (&raw const round).cast(),
            size_of::<u32>() as u32,
        );
        set_corner_region(window, w, h);
        let mut choices = Choices::default();
        let screen = match installer::installed() {
            Some(folder) if installer::needs_update(&folder) => {
                choices.updating = true;
                choices.folder = folder;
                Screen::Options
            }
            Some(folder) => Screen::Done {
                folder,
                note: None,
                existed: true,
            },
            None => Screen::Options,
        };
        STATE.with(|s| {
            *s.borrow_mut() = Some(Setup {
                screen,
                choices,
                hover: None,
                focus: None,
                tracking: false,
                context: window,
            })
        });
        ShowWindow(window, SW_SHOW);
        UpdateWindow(window);
        let mut msg: MSG = zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !lock.is_null() {
            CloseHandle(lock);
        }
    }
}

unsafe fn initial_size() -> (i32, i32, RECT) {
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
    let mut desc: MONITORINFO = zeroed();
    desc.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(monitor, &mut desc);
    let mut dpi = 96;
    let mut vertical = 96;
    GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut vertical);
    let area = desc.rcWork;
    let scale = (f64::from(dpi) / 96.)
        .min(f64::from((area.right - area.left - 24).max(400)) / f64::from(WIDTH))
        .min(f64::from((area.bottom - area.top - 24).max(290)) / f64::from(HEIGHT));
    (
        (scale * f64::from(WIDTH)).round() as i32,
        (scale * f64::from(HEIGHT)).round() as i32,
        area,
    )
}

unsafe fn set_corner_region(window: HWND, w: i32, h: i32) {
    let radius = (w * 16 / WIDTH).max(10);
    let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, radius, radius);
    if SetWindowRgn(window, region, 1) == 0 {
        DeleteObject(region);
    }
}

unsafe extern "system" fn wnd_proc(window: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if msg == WM_ERASEBKGND {
        return 1;
    }
    let result = STATE.with(|s| {
        let Ok(mut state) = s.try_borrow_mut() else {
            return None;
        };
        state.as_mut()?.event(msg, w, l)
    });
    result.unwrap_or_else(|| DefWindowProcW(window, msg, w, l))
}

impl Setup {
    fn event(&mut self, msg: u32, w: WPARAM, l: LPARAM) -> Option<LRESULT> {
        let window = self.context;
        match msg {
            WM_PAINT => paint(window, &self.page(), self.hover, self.focus),
            WM_MOUSEMOVE => {
                let hover = self.hit(self.logical(l));
                if !self.tracking {
                    unsafe {
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: window,
                            dwHoverTime: 0,
                        };
                        TrackMouseEvent(&mut track);
                        self.tracking = true;
                    }
                }
                if hover != self.hover {
                    self.hover = hover;
                    self.redraw();
                }
            }
            WM_MOUSELEAVE => {
                self.hover = None;
                self.tracking = false;
                self.redraw();
            }
            WM_LBUTTONUP => {
                if let Some(action) = self.hit(self.logical(l)) {
                    self.perform(action);
                }
            }
            WM_KEYDOWN => {
                if w == VK_ESCAPE as usize {
                    self.perform(Action::Close);
                } else if w == VK_TAB as usize {
                    self.tab(unsafe { GetKeyState(VK_SHIFT as i32) < 0 });
                } else if w == VK_SPACE as usize || w == VK_RETURN as usize {
                    if let Some(action) = self.focus.or_else(|| {
                        if w == VK_RETURN as usize {
                            self.page().default_action()
                        } else {
                            None
                        }
                    }) {
                        self.perform(action);
                    }
                } else {
                    return None;
                }
            }
            WM_CLOSE => self.perform(Action::Close),
            WM_NCHITTEST => {
                let mut p = point(l);
                unsafe {
                    ScreenToClient(window, &mut p);
                }
                let logical = window_point(window, p);
                if (0..640).contains(&logical.x) && (0..58).contains(&logical.y) {
                    return Some(HTCAPTION as isize);
                }
                return None;
            }
            WM_SETCURSOR if l as u16 == HTCLIENT as u16 => {
                unsafe {
                    SetCursor(LoadCursorW(
                        null_mut(),
                        if self.hover.is_some() {
                            IDC_HAND
                        } else {
                            IDC_ARROW
                        },
                    ));
                }
                return Some(1);
            }
            WM_TIMER if w == TIMER => self.poll(),
            WM_DPICHANGED => {
                let size = unsafe { &*(l as *const RECT) };
                let w = size.right - size.left;
                let h = size.bottom - size.top;
                unsafe {
                    SetWindowPos(
                        window,
                        null_mut(),
                        size.left,
                        size.top,
                        w,
                        h,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                    set_corner_region(window, w, h);
                }
                self.redraw();
            }
            _ => return None,
        }
        Some(0)
    }
    fn logical(&self, l: LPARAM) -> POINT {
        window_point(self.context, point(l))
    }
    fn hit(&self, p: POINT) -> Option<Action> {
        self.items()
            .into_iter()
            .find(|hit| hit.area.contains(p.x, p.y))
            .map(|hit| hit.action)
    }
    fn page(&self) -> Page<'_> {
        match &self.screen {
            Screen::Options => Page::Options {
                folder: self
                    .choices
                    .folder
                    .to_str()
                    .unwrap_or("Путь к папке установки"),
                updating: self.choices.updating,
                desktop: self.choices.desktop,
                startup: self.choices.startup,
                disable_snipping: self.choices.disable_snipping,
            },
            Screen::Installing(_, since) => Page::Installing {
                seconds: since.elapsed().as_secs_f64(),
                updating: self.choices.updating,
            },
            Screen::Done { note, existed, .. } => Page::Done {
                note: note.as_deref(),
                existed: *existed,
                updated: self.choices.updating,
            },
            Screen::Failed(failure) => Page::Failed {
                message: &failure.message,
                log: failure.log.is_some(),
            },
        }
    }

    fn items(&self) -> Vec<Hit> {
        self.page().controls()
    }
    fn tab(&mut self, back: bool) {
        let items = self.items();
        if items.is_empty() {
            return;
        }
        let index = self
            .focus
            .and_then(|action| items.iter().position(|hit| hit.action == action));
        let next = match (index, back) {
            (None, false) => 0,
            (None, true) => items.len() - 1,
            (Some(i), true) => (i + items.len() - 1) % items.len(),
            (Some(i), false) => (i + 1) % items.len(),
        };
        self.focus = Some(items[next].action);
        self.redraw();
    }
    fn perform(&mut self, action: Action) {
        if matches!(self.screen, Screen::Installing(..)) {
            return;
        }
        self.focus = None;
        match action {
            Action::Close => unsafe {
                DestroyWindow(self.context);
            },
            Action::Folder => {
                if let Some(folder) = installer::choose_folder(self.context, &self.choices.folder) {
                    self.choices.folder = folder;
                }
            }
            Action::Desktop => self.choices.desktop = !self.choices.desktop,
            Action::Start => self.choices.startup = !self.choices.startup,
            Action::DisableSnipping => {
                self.choices.disable_snipping = !self.choices.disable_snipping
            }
            Action::Install => {
                let choices = self.choices.clone();
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let _ = tx.send(installer::install(&choices));
                });
                self.hover = None;
                self.screen = Screen::Installing(rx, Instant::now());
                unsafe {
                    SetTimer(self.context, TIMER, 80, None);
                }
            }
            Action::Launch => {
                if let Screen::Done { folder, .. } = &self.screen {
                    let path = installer::app_path(folder);
                    let result = std::process::Command::new(path)
                        .arg("--settings")
                        .current_dir(folder)
                        .spawn();
                    if let Err(e) = result {
                        message(self.context, &format!("Не удалось открыть Срез. {e}"));
                    } else {
                        unsafe {
                            DestroyWindow(self.context);
                        }
                    }
                }
            }
            Action::Back => {
                self.hover = None;
                self.screen = Screen::Options;
            }
            Action::Log => {
                if let Screen::Failed(Failure {
                    log: Some(path), ..
                }) = &self.screen
                {
                    shell(self.context, path);
                }
            }
            Action::Manage => shell(self.context, Path::new("ms-settings:appsfeatures")),
        }
        self.redraw();
    }
    fn poll(&mut self) {
        if let Screen::Installing(rx, _) = &self.screen {
            let result = match rx.try_recv() {
                Ok(result) => Some(result),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err(Failure {
                    message: "Процесс установки прервался.".into(),
                    log: None,
                })),
                Err(mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = result {
                self.hover = None;
                self.screen = match result {
                    Ok(note) => Screen::Done {
                        folder: self.choices.folder.clone(),
                        note,
                        existed: false,
                    },
                    Err(failure) => Screen::Failed(failure),
                };
                unsafe {
                    KillTimer(self.context, TIMER);
                }
            }
            self.redraw();
        }
    }
    fn redraw(&self) {
        unsafe {
            InvalidateRect(self.context, null(), 0);
        }
    }
}

fn point(l: LPARAM) -> POINT {
    POINT {
        x: l as i16 as i32,
        y: (l >> 16) as i16 as i32,
    }
}
fn window_point(window: HWND, p: POINT) -> POINT {
    let mut bounds: RECT = unsafe { zeroed() };
    unsafe {
        GetClientRect(window, &mut bounds);
    }
    POINT {
        x: p.x * WIDTH / bounds.right.max(1),
        y: p.y * HEIGHT / bounds.bottom.max(1),
    }
}

fn shell(owner: HWND, path: &Path) {
    unsafe {
        ShellExecuteW(
            owner,
            wide("open").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
fn message(owner: HWND, msg: &str) {
    unsafe {
        MessageBoxW(
            owner,
            wide(msg).as_ptr(),
            wide("Срез").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn paint(window: HWND, page: &Page<'_>, hover: Option<Action>, focus: Option<Action>) {
    unsafe {
        let mut paint: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(window, &mut paint);
        let mut bounds: RECT = zeroed();
        GetClientRect(window, &mut bounds);
        if bounds.right > 0 && bounds.bottom > 0 {
            let frame = design::render(
                page,
                bounds.right as u32,
                bounds.bottom as u32,
                hover,
                focus,
            );
            if let Some(mut frame) = frame {
                for pixel in frame.data_mut().chunks_exact_mut(4) {
                    pixel.swap(0, 2);
                }
                let mut bmi: BITMAPINFO = zeroed();
                bmi.bmiHeader = BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: bounds.right,
                    biHeight: -bounds.bottom,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..zeroed()
                };
                StretchDIBits(
                    dc,
                    0,
                    0,
                    bounds.right,
                    bounds.bottom,
                    0,
                    0,
                    bounds.right,
                    bounds.bottom,
                    frame.data().as_ptr().cast(),
                    &bmi,
                    DIB_RGB_COLORS,
                    SRCCOPY,
                );
            }
        }
        EndPaint(window, &paint);
    }
}
