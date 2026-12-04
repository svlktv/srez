use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

use windows::Win32::Foundation::HWND as ComHwnd;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog,
    IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH,
};
use windows::core::PCWSTR;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW,
};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::System::Threading::CreateMutexW;

const PAYLOAD: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/payload/srez.msi"));
const APP: &str = "Srez.exe";
const PRODUCT: &str = include_str!("../payload/product-code.txt");

#[derive(Clone)]
pub struct Choices {
    pub folder: PathBuf,
    pub desktop: bool,
    pub startup: bool,
    pub disable_snipping: bool,
    pub updating: bool,
}
impl Default for Choices {
    fn default() -> Self {
        let local = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self {
            folder: local.join("Programs").join("Srez"),
            desktop: false,
            startup: false,
            disable_snipping: false,
            updating: false,
        }
    }
}

pub struct Failure {
    pub message: String,
    pub log: Option<PathBuf>,
}

pub fn wide(text: impl AsRef<OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub fn choose_folder(owner: HWND, current: &Path) -> Option<PathBuf> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()?;
        let result = choose_using_com(owner, current);
        CoUninitialize();
        result
    }
}
unsafe fn choose_using_com(owner: HWND, current: &Path) -> Option<PathBuf> {
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        dialog
            .SetOptions(
                dialog.GetOptions().ok()?
                    | FOS_PICKFOLDERS
                    | FOS_FORCEFILESYSTEM
                    | FOS_PATHMUSTEXIST,
            )
            .ok()?;
        let title = wide("Выбор папки для Среза");
        dialog.SetTitle(PCWSTR(title.as_ptr())).ok()?;
        if let Some(parent) = current.ancestors().find(|p| p.is_dir()) {
            let buffer = wide(parent);
            if let Ok(folder) =
                SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(buffer.as_ptr()), None)
            {
                let _ = dialog.SetFolder(&folder);
            }
        }
        dialog.Show(Some(ComHwnd(owner))).ok()?;
        let item = dialog.GetResult().ok()?;
        let chars = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let selected = PathBuf::from(std::ffi::OsString::from_wide(chars.as_wide()));
        CoTaskMemFree(Some(chars.0.cast()));
        if selected
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("Srez") || name == "Срез")
        {
            Some(selected)
        } else {
            Some(selected.join("Srez"))
        }
    }
}

pub fn installed() -> Option<PathBuf> {
    let key = wide("Software\\Srez\\Install");
    let value = wide("Path");
    let mut buffer = vec![0_u16; 32768];
    let mut size = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let end = buffer.iter().position(|&unit| unit == 0)?;
    let path = PathBuf::from(std::ffi::OsString::from_wide(&buffer[..end]));
    path.join(APP).is_file().then_some(path)
}

pub fn needs_update(folder: &Path) -> bool {
    let version = package_version();
    application_version(&app_path(folder))
        .is_none_or(|installed| installed < version || (installed == version && !package_installed()))
}

fn package_version() -> [u32; 3] {
    [
        env!("CARGO_PKG_VERSION_MAJOR").parse().unwrap(),
        env!("CARGO_PKG_VERSION_MINOR").parse().unwrap(),
        env!("CARGO_PKG_VERSION_PATCH").parse().unwrap(),
    ]
}

fn package_installed() -> bool {
    const INSTALLSTATE_DEFAULT: i32 = 5;
    unsafe { MsiQueryProductStateW(wide(PRODUCT.trim()).as_ptr()) == INSTALLSTATE_DEFAULT }
}

fn application_version(file: &Path) -> Option<[u32; 3]> {
    unsafe {
        let path = wide(file);
        let size = GetFileVersionInfoSizeW(path.as_ptr(), null_mut());
        if size == 0 {
            return None;
        }
        let mut bytes = vec![0_u8; size as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, bytes.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let mut info = null_mut();
        let mut length = 0;
        if VerQueryValueW(
            bytes.as_ptr().cast(),
            wide("\\").as_ptr(),
            &mut info,
            &mut length,
        ) == 0
            || length < std::mem::size_of::<VS_FIXEDFILEINFO>() as u32
            || info.is_null()
        {
            return None;
        }
        let info = std::ptr::read_unaligned(info.cast::<VS_FIXEDFILEINFO>());
        (info.dwSignature == 0xfeef04bd).then_some([
            info.dwFileVersionMS >> 16,
            info.dwFileVersionMS & 0xffff,
            info.dwFileVersionLS >> 16,
        ])
    }
}

pub fn app_path(folder: &Path) -> PathBuf {
    folder.join(APP)
}

pub fn install(choices: &Choices) -> Result<Option<String>, Failure> {
    let error = |message: &str| Failure {
        message: message.to_owned(),
        log: None,
    };
    if srez_is_running() {
        return Err(error(
            "Срез сейчас работает. Закрой его через меню в трее и повтори установку.",
        ));
    }
    let folder = choices
        .folder
        .to_str()
        .ok_or_else(|| error("Выбери другую папку."))?;
    if !choices.folder.is_absolute()
        || folder.contains('"')
        || folder.contains('\r')
        || folder.contains('\n')
    {
        return Err(error("Выбери папку с обычным абсолютным путём."));
    }
    if choices.updating && installed().as_deref() != Some(&choices.folder) {
        return Err(error("Не удалось подтвердить папку установленного Среза."));
    }
    if choices.folder.exists() {
        let metadata = choices
            .folder
            .symlink_metadata()
            .map_err(|e| error(&e.to_string()))?;
        if !metadata.is_dir() || metadata.is_symlink() {
            return Err(error("Выбери обычную папку, доступную для записи."));
        }
        if !choices.updating
            && ["Srez.exe", "ffmpeg.exe", "Srez-Sources.zip", "Readme.txt"]
                .iter()
                .any(|name| choices.folder.join(name).exists())
        {
            return Err(error(
                "В папке уже есть файлы Среза или файлы с такими именами. Выбери другую папку.",
            ));
        }
    }
    let job = new_job().map_err(|e| error(&format!("Не удалось подготовить установку. {e}")))?;
    let package = job.join("srez.msi");
    let log = job.join("installation.log");
    if let Err(e) = fs::write(&package, PAYLOAD) {
        let _ = fs::remove_dir_all(&job);
        return Err(error(&format!("Не удалось распаковать установщик. {e}")));
    }
    let features = if choices.desktop {
        "Core,DesktopShortcut"
    } else {
        "Core"
    };
    let autorun = u8::from(choices.startup);
    let properties = if choices.updating {
        wide(format!("INSTALLFOLDER=\"{folder}\" REBOOT=ReallySuppress"))
    } else {
        wide(format!(
            "INSTALLFOLDER=\"{folder}\" ADDLOCAL={features} SREZAUTORUN={autorun} REBOOT=ReallySuppress"
        ))
    };
    let status = unsafe {
        let previous = MsiSetInternalUI(2, null_mut());
        MsiEnableLogW(0x0000_7fff, wide(&log).as_ptr(), 2);
        let status = MsiInstallProductW(wide(&package).as_ptr(), properties.as_ptr());
        MsiEnableLogW(0, null(), 0);
        MsiSetInternalUI(previous, null_mut());
        status
    };
    let _ = fs::remove_file(package);
    if status == ERROR_SUCCESS || status == 3010 {
        if package_installed()
            && application_version(&app_path(&choices.folder)) == Some(package_version())
        {
            let _ = fs::remove_dir_all(job);
            let mut note = (status == 3010)
                .then(|| "Windows рекомендует перезапуск, чтобы завершить установку.".to_owned());
            if choices.disable_snipping || !choices.updating {
                let mode = if choices.disable_snipping {
                    "--setup-snipping-off"
                } else {
                    "--setup-snipping-on"
                };
                let result = std::process::Command::new(app_path(&choices.folder))
                    .arg(mode)
                    .output();
                let code = result
                    .as_ref()
                    .ok()
                    .and_then(|process| process.status.code());
                let preference = match (choices.disable_snipping, code) {
                    (true, Some(0)) => {
                        Some("Штатные «Ножницы» отключены. Win + Shift + S открывает Срез.")
                    }
                    (true, Some(2)) => Some(
                        "Win + Shift + S открывает Срез. Штатные «Ножницы» доступны из «Пуска».",
                    ),
                    (_, Some(3)) => Some("Существующая политика Windows для «Ножниц» сохранена."),
                    (_, Some(0 | 2)) => None,
                    (_, Some(4)) => Some(
                        "Срез не смог записать настройки. Текущее назначение хоткея сохранено.",
                    ),
                    (_, Some(5)) => Some(
                        "Win + Shift + S назначен Срезу. Windows запретила системное отключение «Ножниц».",
                    ),
                    (_, Some(6)) => Some(
                        "Win + Shift + S назначен Срезу. Системное правило «Ножниц» применить не удалось.",
                    ),
                    (_, Some(7)) => Some(
                        "Windows не дала снять системное правило. Текущее назначение хоткея сохранено.",
                    ),
                    _ => Some("Срез установлен, но обработчик настроек «Ножниц» не запустился."),
                };
                if let Some(preference) = preference {
                    note = Some(match note {
                        None => preference.into(),
                        Some(previous) => format!("{previous} {preference}"),
                    });
                }
            }
            return Ok(note);
        }
        return Err(Failure {
            message:
                "Windows завершила установку, но в выбранной папке нет актуальной версии Среза."
                    .into(),
            log: log.is_file().then_some(log),
        });
    }
    let message = match status {
        1602 => "Установка отменена.".to_owned(),
        1618 => "Windows уже устанавливает другое приложение. Дождись завершения и попробуй снова.".to_owned(),
        1625 => "Политика Windows блокирует установку пакета для этой учётной записи.".to_owned(),
        1638 => "Уже установлена другая версия Среза. Открой «Установленные приложения» в настройках Windows.".to_owned(),
        status => format!("Windows Installer не завершил установку. Код {status}."),
    };
    Err(Failure {
        message,
        log: log.is_file().then_some(log),
    })
}

fn new_job() -> io::Result<PathBuf> {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    for index in 0..8 {
        let dir =
            std::env::temp_dir().join(format!("SrezSetup-{}-{stamp}-{index}", std::process::id()));
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::other("Не удалось создать временную папку."))
}

fn srez_is_running() -> bool {
    unsafe {
        let guard = CreateMutexW(null(), 0, wide("Local\\Srez.Desktop.0").as_ptr());
        if guard.is_null() {
            return false;
        }
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        CloseHandle(guard);
        exists
    }
}

#[link(name = "msi")]
unsafe extern "system" {
    fn MsiQueryProductStateW(product: *const u16) -> i32;
    fn MsiInstallProductW(package: *const u16, properties: *const u16) -> u32;
    fn MsiSetInternalUI(level: u32, owner: *mut HWND) -> u32;
    fn MsiEnableLogW(mode: u32, file: *const u16, flags: u32) -> u32;
}
