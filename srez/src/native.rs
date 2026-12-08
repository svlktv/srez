#![allow(unsafe_op_in_unsafe_fn)]

use crate::capture::{Color, Frame, Point, Rect};
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{copy_nonoverlapping, null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::*;
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub const BACK: Color = (25, 25, 29);
pub const PANEL: Color = (33, 33, 38);
pub const LINE: Color = (68, 68, 76);
pub const TEXT: Color = (247, 247, 249);
pub const MUTED: Color = (174, 174, 185);
pub const ACCENT: Color = (247, 174, 147);
pub const INK: Color = (22, 45, 38);

pub fn wide(s: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain([0]).collect()
}
pub fn color(c: Color) -> u32 {
    u32::from(c.0) | (u32::from(c.1) << 8) | (u32::from(c.2) << 16)
}
pub fn point_from(l: LPARAM) -> Point {
    Point::new(l as i16 as i32, (l >> 16) as i16 as i32)
}
pub fn win_rect(r: Rect) -> RECT {
    RECT {
        left: r.x,
        top: r.y,
        right: r.right(),
        bottom: r.bottom(),
    }
}
pub fn rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}
pub fn cursor() -> Point {
    let mut p: POINT = unsafe { zeroed() };
    unsafe {
        GetCursorPos(&mut p);
    }
    Point::new(p.x, p.y)
}
pub fn desktop() -> Rect {
    unsafe {
        Rect::new(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}
pub fn monitor(p: Point) -> (HMONITOR, Rect, Rect) {
    unsafe {
        let handle = MonitorFromPoint(POINT { x: p.x, y: p.y }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(handle, &mut info) == 0 {
            return (handle, desktop(), desktop());
        }
        (handle, rect(info.rcMonitor), rect(info.rcWork))
    }
}
pub fn monitor_scale(handle: HMONITOR) -> f32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x.max(96) as f32 / 96.0
}

pub fn work_areas() -> Vec<(HMONITOR, Rect)> {
    unsafe extern "system" fn collect(
        handle: HMONITOR,
        _: HDC,
        _: *mut RECT,
        data: LPARAM,
    ) -> windows_sys::core::BOOL {
        let areas = &mut *(data as *mut Vec<(HMONITOR, Rect)>);
        let mut info: MONITORINFO = zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(handle, &mut info) != 0 {
            areas.push((handle, rect(info.rcWork)));
        }
        1
    }

    let mut areas = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(collect),
            (&raw mut areas) as LPARAM,
        );
    }
    areas
}
pub fn center(area: Rect, w: i32, h: i32) -> Rect {
    Rect::new(area.x + (area.w - w) / 2, area.y + (area.h - h) / 2, w, h)
}

pub struct Dib {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    pixels: *mut u8,
    w: i32,
    h: i32,
}
impl Dib {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        if w < 1 || h < 1 {
            return None;
        }
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut pointer: *mut c_void = null_mut();
            let bitmap = CreateDIBSection(
                dc,
                &dib_info(w, h),
                DIB_RGB_COLORS,
                &mut pointer,
                null_mut(),
                0,
            );
            if bitmap.is_null() || pointer.is_null() {
                DeleteDC(dc);
                return None;
            }
            let old = SelectObject(dc, bitmap);
            Some(Self {
                dc,
                bitmap,
                old,
                pixels: pointer.cast(),
                w,
                h,
            })
        }
    }

    pub fn from_frame(frame: &Frame) -> Option<Self> {
        let dib = Self::new(frame.w, frame.h)?;
        unsafe { copy_nonoverlapping(frame.data.as_ptr(), dib.pixels, frame.data.len()) };
        Some(dib)
    }

    pub fn frame(&self) -> Frame {
        unsafe {
            GdiFlush();
        }
        let data =
            unsafe { std::slice::from_raw_parts(self.pixels, (self.w * self.h * 4) as usize) }
                .to_vec();
        let mut frame = Frame {
            w: self.w,
            h: self.h,
            data,
        };
        frame.set_opaque();
        frame
    }
}
impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

fn dib_info(w: i32, h: i32) -> BITMAPINFO {
    let mut info: BITMAPINFO = unsafe { zeroed() };
    info.bmiHeader = BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: w,
        biHeight: -h,
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB,
        ..unsafe { zeroed() }
    };
    info
}

pub fn grab(area: Rect) -> Option<Frame> {
    if i64::from(area.w) * i64::from(area.h) > 90_000_000 {
        return None;
    }
    let dib = Dib::new(area.w, area.h)?;
    unsafe {
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let result = BitBlt(
            dib.dc,
            0,
            0,
            area.w,
            area.h,
            screen,
            area.x,
            area.y,
            SRCCOPY | CAPTUREBLT,
        );
        ReleaseDC(null_mut(), screen);
        (result != 0).then(|| dib.frame())
    }
}
pub fn blit(hdc: HDC, frame: &Frame, dst: Rect) {
    unsafe {
        SetStretchBltMode(hdc, HALFTONE);
        SetBrushOrgEx(hdc, 0, 0, null_mut());
        StretchDIBits(
            hdc,
            dst.x,
            dst.y,
            dst.w,
            dst.h,
            0,
            0,
            frame.w,
            frame.h,
            frame.data.as_ptr().cast(),
            &dib_info(frame.w, frame.h),
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}
pub fn paint(hwnd: HWND, draw: impl FnOnce(HDC, Rect)) {
    unsafe {
        let mut ps: PAINTSTRUCT = zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        let area = rect(ps.rcPaint);
        if area.w > 0 && area.h > 0 {
            if let Some(buffer) = Dib::new(area.w, area.h) {
                SetViewportOrgEx(buffer.dc, -area.x, -area.y, null_mut());
                draw(buffer.dc, area);
                BitBlt(
                    dc, area.x, area.y, area.w, area.h, buffer.dc, area.x, area.y, SRCCOPY,
                );
            } else {
                draw(dc, area);
            }
        }
        EndPaint(hwnd, &ps);
    }
}

pub fn fill(dc: HDC, r: Rect, c: Color) {
    unsafe {
        let brush = CreateSolidBrush(color(c));
        FillRect(dc, &win_rect(r), brush);
        DeleteObject(brush);
    }
}
pub fn round(dc: HDC, r: Rect, radius: i32, bg: Color, border: Color) {
    unsafe {
        let pen = CreatePen(PS_SOLID, 1, color(border));
        let brush = CreateSolidBrush(color(bg));
        let op = SelectObject(dc, pen);
        let ob = SelectObject(dc, brush);
        RoundRect(dc, r.x, r.y, r.right(), r.bottom(), radius * 2, radius * 2);
        SelectObject(dc, op);
        SelectObject(dc, ob);
        DeleteObject(pen);
        DeleteObject(brush);
    }
}
pub fn outline(dc: HDC, r: Rect, c: Color, size: i32) {
    fill(dc, Rect::new(r.x, r.y, r.w, size), c);
    fill(dc, Rect::new(r.x, r.bottom() - size, r.w, size), c);
    fill(dc, Rect::new(r.x, r.y, size, r.h), c);
    fill(dc, Rect::new(r.right() - size, r.y, size, r.h), c);
}
pub fn ellipse(dc: HDC, r: Rect, border: Color, size: i32, face: Option<Color>) {
    unsafe {
        let pen = CreatePen(PS_SOLID, size, color(border));
        let brush = face.map_or_else(
            || GetStockObject(NULL_BRUSH),
            |c| CreateSolidBrush(color(c)),
        );
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, brush);
        Ellipse(dc, r.x, r.y, r.right(), r.bottom());
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        if face.is_some() {
            DeleteObject(brush);
        }
        DeleteObject(pen);
    }
}
pub fn line(dc: HDC, a: Point, b: Point, c: Color, width: i32) {
    unsafe {
        let pen = CreatePen(PS_SOLID, width, color(c));
        let old = SelectObject(dc, pen);
        MoveToEx(dc, a.x, a.y, null_mut());
        LineTo(dc, b.x, b.y);
        SelectObject(dc, old);
        DeleteObject(pen);
    }
}
pub fn label(dc: HDC, r: Rect, s: &str, size: i32, bold: bool, c: Color, center: bool) {
    let text = wide(s);
    unsafe {
        let font = make_font(size, bold);
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color(c));
        let mut bounds = win_rect(r);
        let al = if center { DT_CENTER } else { DT_LEFT };
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32 - 1,
            &mut bounds,
            DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX | al,
        );
        SelectObject(dc, old);
        DeleteObject(font);
    }
}
pub fn make_font(size: i32, bold: bool) -> HFONT {
    unsafe {
        CreateFontW(
            -size,
            0,
            0,
            0,
            if bold { 600 } else { 400 },
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            ANTIALIASED_QUALITY as u32,
            DEFAULT_PITCH as u32,
            wide("Segoe UI").as_ptr(),
        )
    }
}
pub fn text_on(frame: &mut Frame, p: Point, s: &str, c: Color) {
    if let Some(dib) = Dib::from_frame(frame) {
        let r = Rect::new(p.x, p.y, (frame.w - p.x).max(0), 34);
        label(dib.dc, r.offset(1, 1), s, 21, true, (15, 15, 17), false);
        label(dib.dc, r, s, 21, true, c, false);
        *frame = dib.frame();
    }
}

pub fn badge(dc: HDC, area: Rect, number: u32, tint: Color) {
    let light = u32::from(tint.0) * 299 + u32::from(tint.1) * 587 + u32::from(tint.2) * 114;
    let ink = if light > 142_000 {
        (21, 21, 24)
    } else {
        (255, 255, 255)
    };
    ellipse(dc, area, ink, 1, Some(tint));
    label(
        dc,
        area,
        &number.to_string(),
        (area.h / 2).max(1),
        true,
        ink,
        true,
    );
}

pub fn badge_on(frame: &mut Frame, p: Point, number: u32, tint: Color) {
    let radius = crate::capture::badge_radius(number);
    let area = Rect::new(p.x - radius, p.y - radius, radius * 2, radius * 2);
    let visible = area.intersect(frame.bounds());
    if visible.w == 0 || visible.h == 0 {
        return;
    }
    let Some(dib) = Dib::from_frame(&frame.crop(visible)) else {
        return;
    };
    badge(dib.dc, area.offset(-visible.x, -visible.y), number, tint);
    let tile = dib.frame();
    for (row, pixels) in tile.data.chunks_exact(tile.w as usize * 4).enumerate() {
        let at = ((visible.y as usize + row) * frame.w as usize + visible.x as usize) * 4;
        frame.data[at..at + pixels.len()].copy_from_slice(pixels);
    }
}

pub fn message(owner: HWND, msg: &str) {
    unsafe {
        MessageBoxW(
            owner,
            wide(msg).as_ptr(),
            wide("Срез").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

const CF_DIB_VALUE: u32 = 8;
const CF_HDROP_VALUE: u32 = 15;
fn global(bytes: &[u8]) -> HGLOBAL {
    unsafe {
        let ptr = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        if ptr.is_null() {
            return ptr;
        }
        let data = GlobalLock(ptr);
        if data.is_null() {
            GlobalFree(ptr);
            return null_mut();
        }
        copy_nonoverlapping(bytes.as_ptr(), data.cast(), bytes.len());
        GlobalUnlock(ptr);
        ptr
    }
}
fn clipboard(owner: HWND, pieces: &[(u32, Vec<u8>)]) -> Result<(), String> {
    unsafe {
        let mut opened = false;
        for _ in 0..5 {
            if OpenClipboard(owner) != 0 {
                opened = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(12));
        }
        if !opened {
            return Err("Буфер обмена занят. Попробуй ещё раз.".into());
        }
        let mut ok = false;
        if EmptyClipboard() != 0 {
            for (format, bytes) in pieces {
                if *format == 0 || bytes.is_empty() {
                    continue;
                }
                let handle = global(bytes);
                if handle.is_null() {
                    continue;
                }
                if SetClipboardData(*format, handle).is_null() {
                    GlobalFree(handle);
                } else {
                    ok = true;
                }
            }
        }
        CloseClipboard();
        if ok {
            Ok(())
        } else {
            Err("Не удалось скопировать в буфер обмена.".into())
        }
    }
}
pub fn copy_image(owner: HWND, frame: &Frame) -> Result<(), String> {
    let info = dib_info(frame.w, frame.h).bmiHeader;
    let header = unsafe {
        std::slice::from_raw_parts(
            (&raw const info).cast::<u8>(),
            size_of::<BITMAPINFOHEADER>(),
        )
    };
    let mut bytes = Vec::with_capacity(header.len() + frame.data.len());
    bytes.extend_from_slice(header);
    bytes.extend_from_slice(&frame.data);
    clipboard(owner, &[(CF_DIB_VALUE, bytes)])
}
pub fn copy_file(owner: HWND, path: &Path) -> Result<(), String> {
    let mut files = vec![0_u8; 20];
    files[0] = 20;
    files[16] = 1;
    for ch in wide(path).into_iter().chain([0]) {
        files.extend_from_slice(&ch.to_le_bytes());
    }
    let mut formats = vec![(CF_HDROP_VALUE, files)];
    if path.extension().is_some_and(|ext| ext == "gif") {
        if let Ok(bytes) = std::fs::read(path) {
            let format = unsafe { RegisterClipboardFormatW(wide("image/gif").as_ptr()) };
            formats.push((format, bytes));
        }
    }
    clipboard(owner, &formats)
}

pub fn save_dialog(owner: HWND, default: &Path, extension: &str) -> Option<PathBuf> {
    unsafe {
        let mut name = wide(default);
        name.resize(32768, 0);
        let filter = wide(format!(
            "Файл {}\0*.{}\0\0",
            extension.to_uppercase(),
            extension
        ));
        let ext = wide(extension);
        let mut dlg: OPENFILENAMEW = zeroed();
        dlg.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        dlg.hwndOwner = owner;
        dlg.lpstrFilter = filter.as_ptr();
        dlg.lpstrFile = name.as_mut_ptr();
        dlg.nMaxFile = name.len() as u32;
        dlg.lpstrDefExt = ext.as_ptr();
        dlg.Flags = OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST;
        (GetSaveFileNameW(&mut dlg) != 0).then(|| {
            PathBuf::from(std::ffi::OsString::from_wide(
                &name[..name.iter().position(|&x| x == 0).unwrap_or(name.len())],
            ))
        })
    }
}

pub fn shell_open(path: &Path) {
    unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide(path).as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
pub fn show_in_folder(path: &Path) {
    let mut param = std::ffi::OsString::from("/select,\"");
    param.push(path);
    param.push("\"");
    unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            wide("explorer.exe").as_ptr(),
            wide(param).as_ptr(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
