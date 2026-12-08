use crate::audio::{Audio, clock};
use crate::capture::{Frame, Rect};
use crate::export::{self, Clip, Format, Profile};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

#[derive(Clone)]
pub struct Recording {
    pub path: PathBuf,
    pub w: u32,
    pub h: u32,
    pub fps: u32,
    pub elapsed: f64,
    pub note: Option<String>,
}
pub enum Event {
    Started,
    Recorded(Result<Option<Recording>, String>),
    Poster(u64, Option<Frame>),
    Exported(Result<PathBuf, String>, bool),
}
#[derive(Clone)]
pub struct Job {
    pub region: Rect,
    pub monitor: Rect,
    pub output: Option<u32>,
    pub fps: u32,
    pub cursor: bool,
    pub mic: bool,
    pub sound: bool,
    pub folder: PathBuf,
    pub temp: PathBuf,
}

static COUNTER: AtomicU64 = AtomicU64::new(0);

pub fn name() -> String {
    let mut time = unsafe { std::mem::zeroed::<windows_sys::Win32::Foundation::SYSTEMTIME>() };
    unsafe {
        GetLocalTime(&mut time);
    }
    format!(
        "Srez-{:04}-{:02}-{:02}_{:02}-{:02}-{:02}-{:03}-{}",
        time.wYear,
        time.wMonth,
        time.wDay,
        time.wHour,
        time.wMinute,
        time.wSecond,
        time.wMilliseconds,
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

pub fn ffmpeg() -> Option<PathBuf> {
    let sidecar = std::env::current_exe().ok()?.parent()?.join("ffmpeg.exe");
    if sidecar.is_file() {
        return Some(sidecar);
    }
    std::env::var_os("PATH")
        .into_iter()
        .flat_map(|paths| std::env::split_paths(&paths).collect::<Vec<_>>())
        .map(|dir| dir.join("ffmpeg.exe"))
        .find(|path| path.is_file())
}

fn command(ffmpeg: &Path) -> Command {
    let mut command = Command::new(ffmpeg);
    command.creation_flags(0x0800_0000).stdin(Stdio::null());
    command
}

pub fn output_id(handle: isize) -> Option<u32> {
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let adapter = factory.EnumAdapters1(0).ok()?;
        for index in 0..32 {
            let output = adapter.EnumOutputs(index).ok()?;
            if output.GetDesc().ok()?.Monitor == HMONITOR(handle as *mut _) {
                return Some(index);
            }
        }
        None
    }
}

pub fn start(job: Job, tx: Sender<Event>) -> Arc<AtomicBool> {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    thread::spawn(move || {
        let result = record(job, &flag, &tx);
        let _ = tx.send(Event::Recorded(result));
    });
    stop
}

fn record(job: Job, stop: &AtomicBool, tx: &Sender<Event>) -> Result<Option<Recording>, String> {
    let ffmpeg = ffmpeg().ok_or("Рядом со «Срез.exe» должен лежать ffmpeg.exe из комплекта.")?;
    std::fs::create_dir_all(&job.folder)
        .map_err(|e| format!("Не удалось открыть папку записей. {e}"))?;
    std::fs::create_dir_all(&job.temp).map_err(|e| e.to_string())?;
    let base = name();
    let scratch = job.temp.join(format!("{base}-raw.mp4"));
    let destination = job.folder.join(format!("{base}.mp4"));
    let log = job.temp.join(format!("{base}.log"));
    let failed = |msg: String| {
        let _ = std::fs::remove_file(&scratch);
        let _ = std::fs::remove_file(&log);
        msg
    };
    let mut methods = Vec::new();
    if let Some(output) = job.output {
        methods.extend([
            CaptureMethod::Gpu(output),
            CaptureMethod::Duplication(output),
        ]);
    }
    methods.extend([CaptureMethod::Gdi, CaptureMethod::Compatibility]);
    let mut last_error = String::new();
    let mut chosen = None;
    for method in methods {
        if stop.load(Ordering::Relaxed) {
            failed(String::new());
            return Ok(None);
        }
        let epoch = clock();
        let _ = std::fs::remove_file(&scratch);
        let attempt = capture_process(&ffmpeg, &job, method, &scratch, &log);
        let (mut process, frames) = match attempt {
            Ok(attempt) => attempt,
            Err(error) => {
                last_error = error;
                continue;
            }
        };
        let initial = Instant::now();
        loop {
            if let Some(status) = process.try_wait().map_err(|e| e.to_string())? {
                last_error = std::fs::read_to_string(&log).unwrap_or_else(|_| status.to_string());
                break;
            }
            if frames.load(Ordering::Relaxed) > 0 {
                chosen = Some((process, epoch));
                break;
            }
            if stop.load(Ordering::Relaxed) {
                stop_process(&mut process);
                failed(String::new());
                return Ok(None);
            }
            if initial.elapsed() >= Duration::from_secs(3) {
                let _ = process.kill();
                let _ = process.wait();
                last_error = std::fs::read_to_string(&log)
                    .ok()
                    .filter(|details| !details.trim().is_empty())
                    .unwrap_or_else(|| "Захват не передал ни одного кадра.".into());
                break;
            }
            thread::sleep(Duration::from_millis(25));
        }
        if chosen.is_some() {
            break;
        }
    }
    let Some((mut process, epoch)) = chosen else {
        return Err(failed(format!(
            "Захват экрана не запустился. {}",
            brief(&last_error)
        )));
    };
    let mut audio = Vec::new();
    if job.mic {
        audio.push(Audio::spawn(
            job.temp.join(format!("{base}-mic.wav")),
            true,
            epoch,
        ));
    }
    if job.sound {
        audio.push(Audio::spawn(
            job.temp.join(format!("{base}-system.wav")),
            false,
            epoch,
        ));
    }
    let _ = tx.send(Event::Started);
    loop {
        if stop.load(Ordering::Relaxed) || !matches!(process.try_wait(), Ok(None)) {
            break;
        }
        thread::sleep(Duration::from_millis(35));
    }
    for track in &audio {
        track.signal();
    }
    stop_process(&mut process);
    let mut notes = Vec::new();
    let mut tracks = Vec::new();
    for track in audio {
        let path = track.path.clone();
        match track.finish() {
            Ok(path) => tracks.push(path),
            Err(error) => {
                notes.push(error);
                let _ = std::fs::remove_file(path);
            }
        }
    }
    let backend_error = std::fs::read_to_string(&log).unwrap_or_default();
    let _ = std::fs::remove_file(&log);
    let Some(duration) = duration(&ffmpeg, &scratch) else {
        for track in tracks {
            let _ = std::fs::remove_file(track);
        }
        let details = brief(&backend_error);
        let message = if details.is_empty() {
            "Захват прервался до сохранения кадра.".into()
        } else {
            format!("Захват прервался. {details}")
        };
        return Err(failed(message));
    };
    let finalized = mux(&ffmpeg, &scratch, &tracks, &destination, duration);
    for track in &tracks {
        let _ = std::fs::remove_file(track);
    }
    if let Err(error) = finalized {
        if tracks.is_empty() {
            notes.push(format!("Сохранена исходная запись. {error}"));
        } else {
            notes.push(format!("Звук не добавлен. {error}"));
        }
        move_file(&scratch, &destination)?;
    } else {
        let _ = std::fs::remove_file(&scratch);
    }
    if !stop.load(Ordering::Relaxed) {
        notes.push("Захват прервался. Сохранена доступная часть.".into());
    }
    Ok(Some(Recording {
        path: destination,
        w: job.region.w as u32,
        h: job.region.h as u32,
        fps: job.fps,
        elapsed: duration,
        note: (!notes.is_empty()).then(|| notes.join(" ")),
    }))
}

#[derive(Clone, Copy)]
enum CaptureMethod {
    Gpu(u32),
    Duplication(u32),
    Gdi,
    Compatibility,
}
fn capture_process(
    ffmpeg: &Path,
    job: &Job,
    method: CaptureMethod,
    file: &Path,
    log: &Path,
) -> Result<(Child, Arc<AtomicU64>), String> {
    let mut command = command(ffmpeg);
    command.args([
        "-hide_banner",
        "-loglevel",
        "error",
        "-y",
        "-nostats",
        "-stats_period",
        "0.1",
        "-progress",
        "pipe:1",
    ]);
    let area = job.region;
    let bitrate = ((area.w as i64 * area.h as i64 * 18_000 / (1920 * 1080)).clamp(1_200, 40_000))
        .to_string()
        + "k";
    let geometry = format!("{}x{}", area.w, area.h);
    let fps = job.fps.to_string();
    let cursor = if job.cursor { "1" } else { "0" };
    match method {
        CaptureMethod::Gpu(output) | CaptureMethod::Duplication(output) => {
            let filter = format!(
                "ddagrab=output_idx={output}:framerate={fps}:video_size={geometry}:offset_x={}:offset_y={}:draw_mouse={cursor}:dup_frames=1",
                area.x - job.monitor.x,
                area.y - job.monitor.y
            );
            command.args(["-f", "lavfi", "-i", &filter]);
            if matches!(method, CaptureMethod::Gpu(_)) {
                command.args([
                    "-vf",
                    "scale_d3d11=format=nv12",
                    "-c:v",
                    "h264_mf",
                    "-hw_encoding",
                    "1",
                ]);
            } else {
                command.args([
                    "-vf",
                    "hwdownload,format=bgra,format=yuv420p",
                    "-c:v",
                    "h264_mf",
                ]);
            }
        }
        CaptureMethod::Gdi | CaptureMethod::Compatibility => {
            command.args([
                "-f",
                "gdigrab",
                "-framerate",
                &fps,
                "-draw_mouse",
                cursor,
                "-video_size",
                &geometry,
                "-offset_x",
                &area.x.to_string(),
                "-offset_y",
                &area.y.to_string(),
                "-i",
                "desktop",
                "-pix_fmt",
                "yuv420p",
            ]);
            command.args([
                "-c:v",
                if matches!(method, CaptureMethod::Gdi) {
                    "h264_mf"
                } else {
                    "mpeg4"
                },
            ]);
        }
    }
    let log = std::fs::File::create(log).map_err(|error| error.to_string())?;
    let mut process = command
        .args([
            "-b:v",
            &bitrate,
            "-an",
            "-fps_mode",
            "cfr",
            "-movflags",
            "+empty_moov+default_base_moof",
            "-frag_duration",
            "500000",
            "-flush_packets",
            "1",
        ])
        .arg(file)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(log)
        .spawn()
        .map_err(|error| error.to_string())?;
    let frames = Arc::new(AtomicU64::new(0));
    if let Some(output) = process.stdout.take() {
        let count = frames.clone();
        thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Some(frame) = line
                    .strip_prefix("frame=")
                    .and_then(|n| n.trim().parse::<u64>().ok())
                {
                    count.store(frame, Ordering::Relaxed);
                }
            }
        });
    }
    Ok((process, frames))
}

fn stop_process(process: &mut Child) {
    if let Some(mut input) = process.stdin.take() {
        let _ = input.write_all(b"q\n");
    }
    let deadline = Instant::now() + Duration::from_secs(8);
    while matches!(process.try_wait(), Ok(None)) && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(40));
    }
    if matches!(process.try_wait(), Ok(None)) {
        let _ = process.kill();
    }
    let _ = process.wait();
}

fn duration(ffmpeg: &Path, path: &Path) -> Option<f64> {
    let result = command(ffmpeg)
        .args(["-hide_banner", "-i"])
        .arg(path)
        .output()
        .ok()?;
    let text = String::from_utf8_lossy(&result.stderr);
    let raw = text.split_once("Duration: ")?.1.split(',').next()?;
    let d: Vec<f64> = raw
        .trim()
        .split(':')
        .map(str::parse::<f64>)
        .collect::<Result<_, _>>()
        .ok()?;
    (d.len() == 3)
        .then(|| d[0] * 3600.0 + d[1] * 60.0 + d[2])
        .filter(|t| t.is_finite() && *t > 0.)
}

fn mux(
    ffmpeg: &Path,
    video: &Path,
    tracks: &[PathBuf],
    out: &Path,
    seconds: f64,
) -> Result<(), String> {
    let temp = out.with_extension("partial.mp4");
    let mut command = command(ffmpeg);
    command.args(["-y", "-loglevel", "error", "-i"]).arg(video);
    for track in tracks {
        command.arg("-i").arg(track);
    }
    command.args(["-map", "0:v:0", "-c:v", "copy"]);
    if !tracks.is_empty() {
        command.args(["-c:a", "aac", "-b:a", "160k"]);
    }
    if tracks.len() == 2 {
        command.args([
            "-filter_complex",
            "[1:a][2:a]amix=inputs=2:duration=longest:dropout_transition=0[a]",
            "-map",
            "[a]",
        ]);
    } else if tracks.len() == 1 {
        command.args(["-map", "1:a:0"]);
    }
    let result = command
        .args(["-t", &format!("{seconds:.3}"), "-movflags", "+faststart"])
        .arg(&temp)
        .output();
    match checked(result) {
        Ok(()) => move_file(&temp, out),
        Err(error) => {
            let _ = std::fs::remove_file(&temp);
            Err(error)
        }
    }
}
fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    let temp = to.with_extension("transferring.mp4");
    std::fs::copy(from, &temp)
        .and_then(|_| std::fs::rename(&temp, to))
        .map_err(|e| e.to_string())?;
    let _ = std::fs::remove_file(from);
    Ok(())
}
fn brief(details: &str) -> String {
    details
        .lines()
        .filter(|x| !x.trim().is_empty())
        .take(3)
        .collect::<Vec<_>>()
        .join("\n")
}
fn checked(result: std::io::Result<Output>) -> Result<(), String> {
    let output = result.map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(brief(&String::from_utf8_lossy(&output.stderr)))
    }
}

pub fn thumbnail(source: PathBuf, at: f64, generation: u64, tx: Sender<Event>) {
    thread::spawn(move || {
        let frame = decode_thumbnail(&source, at);
        let _ = tx.send(Event::Poster(generation, frame));
    });
}
fn decode_thumbnail(source: &Path, at: f64) -> Option<Frame> {
    let ffmpeg = ffmpeg()?;
    let result = command(&ffmpeg)
        .args(["-loglevel", "error", "-ss", &format!("{at:.3}"), "-i"])
        .arg(source)
        .args([
            "-frames:v", "1", "-vf",
            "scale=576:252:force_original_aspect_ratio=decrease,pad=576:252:(ow-iw)/2:(oh-ih)/2:color=0x101013",
            "-pix_fmt", "bgra", "-c:v", "rawvideo", "-f", "rawvideo", "pipe:1",
        ])
        .output().ok()?;
    if !result.status.success() || result.stdout.len() != 576 * 252 * 4 {
        return None;
    }
    Some(Frame {
        w: 576,
        h: 252,
        data: result.stdout,
    })
}
pub fn export(
    source: PathBuf,
    output: PathBuf,
    clip: Clip,
    profile: Profile,
    format: Format,
    copy: bool,
    tx: Sender<Event>,
) {
    thread::spawn(move || {
        let result = (|| {
            let ffmpeg = ffmpeg().ok_or("ffmpeg.exe не найден рядом с утилитой.")?;
            let temp = output.with_extension(format!("partial.{}", format.extension()));
            let mut result = checked(
                command(&ffmpeg)
                    .args(export::arguments(
                        &source, &temp, clip, profile, format, "h264_mf",
                    ))
                    .output(),
            );
            if result.is_err() && format == Format::Mp4 {
                result = checked(
                    command(&ffmpeg)
                        .args(export::arguments(
                            &source, &temp, clip, profile, format, "mpeg4",
                        ))
                        .output(),
                );
            }
            if let Err(err) = result {
                let _ = std::fs::remove_file(&temp);
                return Err(err);
            }
            move_file(&temp, &output)?;
            Ok(output)
        })();
        let _ = tx.send(Event::Exported(result, copy));
    });
}
