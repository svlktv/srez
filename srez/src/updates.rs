use crate::{native::wide, snipping::installed_folder};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::ffi::{OsStr, c_void};
use std::fs;
use std::io;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{CloseHandle, WAIT_FAILED, WAIT_TIMEOUT};
use windows_sys::Win32::Networking::WinHttp::*;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
};

const OWNER: &str = "svlktv";
const REPOSITORY: &str = "srez";
const MAX_PACKAGE: usize = 128 * 1024 * 1024;

#[derive(Clone, Debug)]
pub struct Release {
    pub version: String,
    route: String,
    digest: String,
    size: usize,
}
#[derive(Clone, Default)]
pub enum State {
    #[default]
    Idle,
    Checking,
    Available(Release),
    Downloading(Release),
    Failed(Option<Release>),
}
impl State {
    pub fn busy(&self) -> bool {
        matches!(self, Self::Checking | Self::Downloading(_))
    }
    pub fn release(&self) -> Option<&Release> {
        match self {
            Self::Available(r) | Self::Downloading(r) | Self::Failed(Some(r)) => Some(r),
            _ => None,
        }
    }
    pub fn label(&self) -> String {
        match self {
            Self::Idle => "Проверить".into(),
            Self::Checking => "Проверяем…".into(),
            Self::Available(r) => format!("Обновить до {}", r.version),
            Self::Downloading(_) => "Загрузка…".into(),
            Self::Failed(Some(_)) => "Повторить обновление".into(),
            Self::Failed(None) => "Повторить проверку".into(),
        }
    }
}

pub enum Event {
    Checked(Result<Option<Release>, String>),
    Ready(Result<Option<Prepared>, String>),
}
pub struct Prepared {
    directory: PathBuf,
    digest: String,
}
impl Drop for Prepared {
    fn drop(&mut self) {
        if !self.directory.as_os_str().is_empty() {
            let _ = fs::remove_dir_all(&self.directory);
        }
    }
}
impl Prepared {
    pub fn start(mut self) -> Result<(), String> {
        Command::new(self.directory.join("SrezUpdate.exe"))
            .arg("--apply-update")
            .arg(&self.digest)
            .arg(std::process::id().to_string())
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|error| error.to_string())?;
        self.directory.clear();
        Ok(())
    }
}

pub fn check(tx: Sender<Event>) {
    std::thread::spawn(move || {
        let _ = tx.send(Event::Checked(latest()));
    });
}

pub fn download(tx: Sender<Event>) {
    std::thread::spawn(move || {
        let result = latest().and_then(|current| current.as_ref().map(prepare).transpose());
        let _ = tx.send(Event::Ready(result));
    });
}

#[derive(Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    digest: Option<String>,
    size: usize,
}
fn version(raw: &str) -> Option<[u32; 3]> {
    let mut parts = raw.split('.');
    let make = |part: &str| {
        (!part.is_empty()
            && part.len() <= 5
            && part.bytes().all(|c| c.is_ascii_digit())
            && !(part.len() > 1 && part.starts_with('0')))
        .then(|| part.parse().ok())
        .flatten()
    };
    let value = [
        make(parts.next()?)?,
        make(parts.next()?)?,
        make(parts.next()?)?,
    ];
    parts.next().is_none().then_some(value)
}

fn latest() -> Result<Option<Release>, String> {
    let check = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let route = format!("/repos/{OWNER}/{REPOSITORY}/releases/latest?srez_check={check}");
    let (status, bytes) = fetch("api.github.com", &route, 1024 * 1024)?;
    if status == 404 {
        return Ok(None);
    }
    if status != 200 {
        return Err(format!("GitHub вернул код {status}."));
    }
    let release: GitHubRelease = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
    if release.draft || release.prerelease {
        return Ok(None);
    }
    let raw = release
        .tag_name
        .strip_prefix('v')
        .ok_or("У релиза неизвестный формат версии.")?;
    let latest = version(raw).ok_or("У релиза неверный номер версии.")?;
    let installed =
        version(env!("CARGO_PKG_VERSION")).ok_or("Не удалось определить версию Среза.")?;
    if latest <= installed {
        return Ok(None);
    }
    let file = format!("Srez-{raw}-x64.msi");
    let route = format!("/{OWNER}/{REPOSITORY}/releases/download/v{raw}/{file}");
    let asset = release
        .assets
        .into_iter()
        .find(|item| item.name == file)
        .ok_or("В релизе ещё нет файла обновления.")?;
    if asset.browser_download_url != format!("https://github.com{route}")
        || !(4096..=MAX_PACKAGE).contains(&asset.size)
    {
        return Err("GitHub вернул неверные данные файла обновления.".into());
    }
    let digest = asset
        .digest
        .as_deref()
        .and_then(|d| d.strip_prefix("sha256:"))
        .filter(|d| valid_digest(d))
        .ok_or("GitHub ещё не опубликовал контрольную сумму обновления.")?
        .to_owned();
    Ok(Some(Release {
        version: raw.to_owned(),
        route,
        digest,
        size: asset.size,
    }))
}
fn valid_digest(digest: &str) -> bool {
    digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit())
}

fn prepare(release: &Release) -> Result<Prepared, String> {
    if installed_folder().is_none() {
        return Err("Поставь Срез из установщика, чтобы обновлять его из приложения.".into());
    }
    let (status, bytes) = fetch("github.com", &release.route, release.size)?;
    if status != 200 {
        return Err(format!("GitHub вернул код {status} при загрузке."));
    }
    if bytes.len() != release.size || !verify(&bytes, &release.digest) {
        return Err("Контрольная сумма файла обновления не совпала.".into());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("SrezUpdate-{}-{now}", std::process::id()));
    fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let prepared = Prepared {
        directory: dir,
        digest: release.digest.clone(),
    };
    fs::write(prepared.directory.join("SrezUpdate.msi"), bytes).map_err(|e| e.to_string())?;
    fs::copy(
        std::env::current_exe().map_err(|e| e.to_string())?,
        prepared.directory.join("SrezUpdate.exe"),
    )
    .map_err(|e| e.to_string())?;
    Ok(prepared)
}
fn verify(content: &[u8], digest: &str) -> bool {
    valid_digest(digest)
        && content.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1])
        && format!("{:x}", Sha256::digest(content)).eq_ignore_ascii_case(digest)
}

pub fn apply(digest: &str, pid: &OsStr) -> i32 {
    let result = apply_inner(digest, pid);
    let status = if result.is_ok() { 0 } else { 1 };
    if let Some(folder) = installed_folder() {
        let app = folder.join("Srez.exe");
        let mut command = Command::new(app);
        if let Err(message) = result {
            let path = crate::config::Config::path().with_file_name("update-error.txt");
            let _ = fs::write(path, message);
            command.arg("--settings");
        }
        let _ = command.spawn();
    }
    status
}

fn apply_inner(digest: &str, pid: &OsStr) -> Result<(), String> {
    let pid = pid
        .to_str()
        .and_then(|p| p.parse::<u32>().ok())
        .filter(|p| *p > 0)
        .ok_or("Неверный номер процесса обновления.")?;
    let folder = installed_folder().ok_or("Папка Среза не найдена.")?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = exe.parent().ok_or("Папка обновления не найдена.")?;
    let package = dir.join("SrezUpdate.msi");
    let metadata = fs::metadata(&package).map_err(|e| e.to_string())?;
    if metadata.len() > MAX_PACKAGE as u64 {
        return Err("Файл обновления слишком большой.".into());
    }
    let bytes = fs::read(&package).map_err(|e| e.to_string())?;
    if !verify(&bytes, digest) {
        return Err("Файл обновления повреждён.".into());
    }
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if !process.is_null() {
            let code = WaitForSingleObject(process, 30_000);
            CloseHandle(process);
            if code == WAIT_TIMEOUT || code == WAIT_FAILED {
                return Err("Не удалось дождаться завершения Среза.".into());
            }
        }
    }
    let location = folder
        .to_str()
        .filter(|path| !path.contains(['"', '\r', '\n']))
        .ok_or("Установленная папка имеет неподдерживаемый путь.")?;
    let properties = wide(format!(
        "INSTALLFOLDER=\"{location}\" REBOOT=ReallySuppress"
    ));
    let status = unsafe {
        let mode = MsiSetInternalUI(2, null_mut());
        let result = MsiInstallProductW(wide(&package).as_ptr(), properties.as_ptr());
        MsiSetInternalUI(mode, null_mut());
        result
    };
    let _ = fs::remove_file(package);
    if status == 0 || status == 3010 {
        Ok(())
    } else {
        Err(format!("Windows Installer не обновил Срез. Код {status}."))
    }
}

#[link(name = "msi")]
unsafe extern "system" {
    fn MsiSetInternalUI(level: u32, owner: *mut windows_sys::Win32::Foundation::HWND) -> u32;
    fn MsiInstallProductW(package: *const u16, properties: *const u16) -> u32;
}

struct Http(*mut c_void);
impl Http {
    fn new(raw: *mut c_void) -> io::Result<Self> {
        if raw.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(Self(raw))
        }
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn win(value: i32) -> io::Result<()> {
    if value == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
fn fetch(host: &str, route: &str, limit: usize) -> Result<(u32, Vec<u8>), String> {
    let request = || unsafe {
        let session = Http::new(WinHttpOpen(
            wide("Srez").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        win(WinHttpSetTimeouts(session.0, 6000, 8000, 10000, 15000))?;
        let connection = Http::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let handle = Http::new(WinHttpOpenRequest(
            connection.0,
            wide("GET").as_ptr(),
            wide(route).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE | WINHTTP_FLAG_REFRESH,
        ))?;
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_DISALLOW_HTTPS_TO_HTTP;
        win(WinHttpSetOption(
            handle.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&raw const policy).cast(),
            4,
        ))?;
        win(WinHttpSendRequest(handle.0, null(), 0, null(), 0, 0, 0))?;
        win(WinHttpReceiveResponse(handle.0, null_mut()))?;
        let mut status = 0;
        let mut size = 4;
        win(WinHttpQueryHeaders(
            handle.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&raw mut status).cast(),
            &mut size,
            null_mut(),
        ))?;
        if status != 200 {
            return Ok((status, Vec::new()));
        }
        let mut data = Vec::new();
        let mut buffer = [0; 32 * 1024];
        let began = std::time::Instant::now();
        loop {
            let mut size = 0;
            win(WinHttpReadData(
                handle.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut size,
            ))?;
            if size == 0 {
                break;
            }
            if data.len() + size as usize > limit || began.elapsed().as_secs() > 180 {
                return Err(io::Error::other("Загрузка обновления превысила лимит."));
            }
            data.extend_from_slice(&buffer[..size as usize]);
        }
        Ok((status, data))
    };
    request().map_err(|error: io::Error| format!("Не удалось связаться с GitHub. {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stable_versions_only() {
        assert_eq!(version("0.12.2"), Some([0, 12, 2]));
        assert!(version("0.12.2-beta").is_none());
        assert!(version("0.12.02").is_none());
    }
}
