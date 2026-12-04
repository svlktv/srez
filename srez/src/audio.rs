use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

pub fn clock() -> u64 {
    let (mut value, mut frequency) = (0, 0);
    unsafe {
        let _ = QueryPerformanceCounter(&mut value);
        let _ = QueryPerformanceFrequency(&mut frequency);
    }
    ((value as u128 * 10_000_000) / frequency.max(1) as u128) as u64
}

pub struct Audio {
    stop: Arc<AtomicBool>,
    worker: JoinHandle<Result<(), String>>,
    pub path: PathBuf,
    pub name: &'static str,
}

impl Audio {
    pub fn spawn(path: PathBuf, mic: bool, start: u64) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let file = path.clone();
        let worker = thread::spawn(move || {
            unsafe {
                CoInitializeEx(None, COINIT_MULTITHREADED)
                    .ok()
                    .map_err(|e| e.to_string())?;
            }
            let result = capture(&file, mic, start, &flag);
            unsafe {
                CoUninitialize();
            }
            result
        });
        Self {
            stop,
            worker,
            path,
            name: if mic {
                "Микрофон"
            } else {
                "Звук системы"
            },
        }
    }

    pub fn signal(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn finish(self) -> Result<PathBuf, String> {
        self.signal();
        match self.worker.join() {
            Ok(Ok(())) => Ok(self.path),
            Ok(Err(details)) => Err(format!("{} не записан. {}", self.name, details)),
            Err(_) => Err(format!("{} не записан.", self.name)),
        }
    }
}

fn capture(path: &Path, mic: bool, start: u64, stop: &AtomicBool) -> Result<(), String> {
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(|e| e.to_string())?;
        let device = enumerator
            .GetDefaultAudioEndpoint(if mic { eCapture } else { eRender }, eMultimedia)
            .map_err(|e| e.to_string())?;
        let client: IAudioClient = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| e.to_string())?;
        let channels = if mic { 1 } else { 2 };
        let wfx = WAVEFORMATEX {
            wFormatTag: 1,
            nChannels: channels,
            nSamplesPerSec: 48_000,
            nAvgBytesPerSec: 96_000 * u32::from(channels),
            nBlockAlign: channels * 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut flags =
            AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY;
        if !mic {
            flags |= AUDCLNT_STREAMFLAGS_LOOPBACK;
        }
        client
            .Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &wfx, None)
            .map_err(|e| e.to_string())?;
        let capture: IAudioCaptureClient = client.GetService().map_err(|e| e.to_string())?;
        let mut wav = Wav::new(path, channels).map_err(|e| e.to_string())?;
        client.Start().map_err(|e| e.to_string())?;
        loop {
            while capture.GetNextPacketSize().map_err(|e| e.to_string())? > 0 {
                let (mut data, mut count, mut status, mut time) = (std::ptr::null_mut(), 0, 0, 0);
                capture
                    .GetBuffer(&mut data, &mut count, &mut status, None, Some(&mut time))
                    .map_err(|e| e.to_string())?;
                let count = u64::from(count);
                let mut target = wav.frames;
                if time > 0 && status & AUDCLNT_BUFFERFLAGS_TIMESTAMP_ERROR.0 as u32 == 0 {
                    target = ((time.saturating_sub(start) as u128 * 48_000) / 10_000_000) as u64;
                }
                if wav.frames > 0 && target.abs_diff(wav.frames) < 480 {
                    target = wav.frames;
                }
                let result = if data.is_null() || status & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0
                {
                    wav.silence(target.saturating_add(count))
                } else {
                    let bytes = std::slice::from_raw_parts(data, (count * wav.align()) as usize);
                    wav.packet(target, count, bytes)
                };
                capture
                    .ReleaseBuffer(count as u32)
                    .map_err(|e| e.to_string())?;
                result.map_err(|e| e.to_string())?;
            }
            if stop.load(Ordering::Relaxed) {
                break;
            }
            thread::sleep(Duration::from_millis(8));
        }
        let _ = client.Stop();
        let end = ((clock().saturating_sub(start) as u128 * 48_000) / 10_000_000) as u64;
        wav.silence(end)
            .and_then(|_| wav.finish())
            .map_err(|e| e.to_string())
    }
}

struct Wav {
    file: BufWriter<File>,
    frames: u64,
    channels: u16,
}
impl Wav {
    fn new(path: &Path, channels: u16) -> std::io::Result<Self> {
        let mut file = BufWriter::new(File::create(path)?);
        file.write_all(&[0; 44])?;
        Ok(Self {
            file,
            frames: 0,
            channels,
        })
    }
    fn align(&self) -> u64 {
        u64::from(self.channels) * 2
    }
    fn silence(&mut self, end: u64) -> std::io::Result<()> {
        let mut remaining = end.saturating_sub(self.frames) * self.align();
        if remaining > u64::from(u32::MAX) {
            return Err(std::io::Error::other("Слишком длинная аудиодорожка."));
        }
        let zeros = [0_u8; 8192];
        while remaining > 0 {
            let count = remaining.min(zeros.len() as u64) as usize;
            self.file.write_all(&zeros[..count])?;
            remaining -= count as u64;
        }
        self.frames = self.frames.max(end);
        Ok(())
    }
    fn packet(&mut self, at: u64, count: u64, data: &[u8]) -> std::io::Result<()> {
        self.silence(at)?;
        let skip = self.frames.saturating_sub(at).min(count);
        self.file
            .write_all(&data[(skip * self.align()) as usize..])?;
        self.frames += count - skip;
        Ok(())
    }
    fn finish(mut self) -> std::io::Result<()> {
        let size = u32::try_from(self.frames * self.align()).map_err(std::io::Error::other)?;
        let total = size
            .checked_add(36)
            .ok_or_else(|| std::io::Error::other("Слишком длинная аудиодорожка."))?;
        let mut header = Vec::with_capacity(44);
        header.extend(b"RIFF");
        header.extend(total.to_le_bytes());
        header.extend(b"WAVEfmt ");
        header.extend(16_u32.to_le_bytes());
        header.extend(1_u16.to_le_bytes());
        header.extend(self.channels.to_le_bytes());
        header.extend(48_000_u32.to_le_bytes());
        header.extend((48_000 * self.align() as u32).to_le_bytes());
        header.extend((self.align() as u16).to_le_bytes());
        header.extend(16_u16.to_le_bytes());
        header.extend(b"data");
        header.extend(size.to_le_bytes());
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&header)?;
        self.file.flush()
    }
}
