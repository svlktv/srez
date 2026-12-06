use crate::{config::Config, native::wide};
use std::io;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const POLICY: &str = "Software\\Policies\\Microsoft\\TabletPC";
const VALUE: &str = "DisableSnippingTool";
const OWNER: &str = "Software\\Srez\\Snipping";
const MARKER: &str = "PolicyOwned";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    Policy,
    Shortcut,
    External,
    Restricted,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Available,
    Blocked,
    Managed,
    Unsupported,
    Unreadable,
}

impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Self::Available => "Запрет запуска не задан",
            Self::Blocked => "Запуск запрещён настройкой Среза",
            Self::Managed => "Запуск контролирует политика Windows",
            Self::Unsupported => "Системный запрет здесь недоступен",
            Self::Unreadable => "Не удалось проверить политику Windows",
        }
    }
}

pub fn status() -> Status {
    let read = || -> io::Result<Status> {
        let own = value(HKEY_CURRENT_USER, OWNER, MARKER)? == Some(1);
        let user = value(HKEY_CURRENT_USER, POLICY, VALUE)?;
        let machine = value(HKEY_LOCAL_MACHINE, POLICY, VALUE)?;
        Ok(
            if machine.is_some() || (user.is_some() && !(own && user == Some(1))) {
                Status::Managed
            } else if own && user == Some(1) {
                Status::Blocked
            } else if supported_edition() && installed() {
                Status::Available
            } else {
                Status::Unsupported
            },
        )
    };
    read().unwrap_or(Status::Unreadable)
}

pub fn disable() -> io::Result<Effect> {
    if !supported_edition() || !installed() {
        return Ok(Effect::Shortcut);
    }
    let apply = || -> io::Result<Effect> {
        let own = value(HKEY_CURRENT_USER, OWNER, MARKER)? == Some(1);
        let user = value(HKEY_CURRENT_USER, POLICY, VALUE)?;
        if value(HKEY_LOCAL_MACHINE, POLICY, VALUE)?.is_some()
            || user.is_some_and(|policy| !own || policy != 1)
        {
            return Ok(Effect::External);
        }
        if user == Some(1) {
            return Ok(Effect::Policy);
        }
        set(OWNER, MARKER, 1)?;
        if let Err(error) = set(POLICY, VALUE, 1) {
            let _ = delete(OWNER, MARKER);
            return Err(error);
        }
        refresh();
        Ok(Effect::Policy)
    };
    match apply() {
        Err(err) if err.kind() == io::ErrorKind::PermissionDenied => Ok(Effect::Restricted),
        Err(err) if matches!(err.raw_os_error(), Some(1630 | 1804 | 13 | 234)) => {
            Ok(Effect::External)
        }
        result => result,
    }
}

pub fn restore() -> io::Result<Effect> {
    let own = value(HKEY_CURRENT_USER, OWNER, MARKER)? == Some(1);
    let read = |root| value(root, POLICY, VALUE);
    let user = if own {
        read(HKEY_CURRENT_USER)?
    } else {
        read(HKEY_CURRENT_USER).ok().flatten()
    };
    if own {
        if user == Some(1) {
            delete(POLICY, VALUE)?;
            refresh();
        }
        delete(OWNER, MARKER)?;
    }
    let external = read(HKEY_LOCAL_MACHINE).ok().flatten() == Some(1) || (!own && user == Some(1));
    Ok(if external {
        Effect::External
    } else if own && user == Some(1) {
        Effect::Policy
    } else {
        Effect::Shortcut
    })
}

pub fn maintenance(argument: &str) -> Option<i32> {
    if argument == "--remove-snipping-policy" {
        return Some(if restore().is_ok() { 0 } else { 4 });
    }
    let disable_native = match argument {
        "--setup-snipping-off" => true,
        "--setup-snipping-on" => false,
        _ => return None,
    };
    let path = Config::path();
    let mut config = Config::load(&path);
    let previous = config.take_snipping_shortcut;
    config.take_snipping_shortcut = disable_native;
    if std::fs::create_dir_all(path.parent().expect("settings path has a parent"))
        .and_then(|_| config.save(&path))
        .is_err()
    {
        return Some(4);
    }
    let effect = if disable_native { disable() } else { restore() };
    if !disable_native && effect.is_err() {
        config.take_snipping_shortcut = previous;
        let _ = config.save(&path);
    }
    Some(match effect {
        Ok(Effect::Policy) => 0,
        Ok(Effect::Shortcut) => 2,
        Ok(Effect::External) => 3,
        Ok(Effect::Restricted) => 5,
        Err(error) => {
            eprintln!("{error}");
            if disable_native { 6 } else { 7 }
        }
    })
}

fn installed() -> bool {
    installed_folder().is_some()
}

pub fn installed_folder() -> Option<std::path::PathBuf> {
    string(HKEY_CURRENT_USER, "Software\\Srez\\Install", "Path")
        .map(std::path::PathBuf::from)
        .filter(|folder| folder.join("Srez.exe").is_file())
}

fn supported_edition() -> bool {
    let Some(edition) = string(
        HKEY_LOCAL_MACHINE,
        "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion",
        "EditionID",
    ) else {
        return false;
    };
    ["Professional", "Enterprise", "Education", "IoTEnterprise"]
        .iter()
        .any(|prefix| edition.starts_with(prefix))
}

fn string(root: HKEY, path: &str, name: &str) -> Option<String> {
    let mut buffer = vec![0_u16; 32768];
    let mut bytes = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = buffer.iter().position(|&n| n == 0)?;
    Some(String::from_utf16_lossy(&buffer[..end]))
}

fn value(root: HKEY, path: &str, name: &str) -> io::Result<Option<u32>> {
    let mut data = 0_u32;
    let mut length = 4;
    let status = unsafe {
        RegGetValueW(
            root,
            wide(path).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut data).cast(),
            &mut length,
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        ERROR_SUCCESS => Ok(Some(data)),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

fn set(path: &str, name: &str, data: u32) -> io::Result<()> {
    unsafe {
        let mut key = null_mut();
        let status = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide(path).as_ptr(),
            0,
            null(),
            0,
            KEY_SET_VALUE,
            null(),
            &mut key,
            null_mut(),
        );
        if status != ERROR_SUCCESS {
            return Err(io::Error::from_raw_os_error(status as i32));
        }
        let status = RegSetValueExW(
            key,
            wide(name).as_ptr(),
            0,
            REG_DWORD,
            (&raw const data).cast(),
            4,
        );
        RegCloseKey(key);
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status as i32))
        }
    }
}

fn delete(path: &str, name: &str) -> io::Result<()> {
    let status =
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(path).as_ptr(), wide(name).as_ptr()) };
    if matches!(
        status,
        ERROR_SUCCESS | ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND
    ) {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

fn refresh() {
    let policy = wide("Policy");
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            policy.as_ptr() as LPARAM,
            SMTO_ABORTIFHUNG,
            60,
            null_mut(),
        );
    }
}
