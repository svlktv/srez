use crate::config::Quality;
use std::ffi::OsString;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Mp4,
    Gif,
}
impl Format {
    pub fn extension(self) -> &'static str {
        match self {
            Self::Mp4 => "mp4",
            Self::Gif => "gif",
        }
    }
}

#[derive(Clone, Copy)]
pub struct Clip {
    pub from: f64,
    pub to: f64,
}
impl Clip {
    pub fn duration(self) -> f64 {
        (self.to - self.from).max(0.05)
    }
}

#[derive(Clone, Copy)]
pub struct Profile {
    pub w: u32,
    pub h: u32,
    pub fps: u32,
    pub bitrate: u32,
}
impl Profile {
    pub fn new(format: Format, quality: Quality, width: u32, height: u32, input_fps: u32) -> Self {
        let (long_edge, fps, bitrate) = match (format, quality) {
            (Format::Mp4, Quality::Low) => (854, 24, 1_800),
            (Format::Mp4, Quality::Medium) => (1920, 30, 6_000),
            (Format::Mp4, Quality::High) => (width.max(height), input_fps, 24_000),
            (Format::Gif, Quality::Low) => (480, 8, 0),
            (Format::Gif, Quality::Medium) => (800, 12, 0),
            (Format::Gif, Quality::High) => (1280, 20, 0),
        };
        let ratio = (long_edge as f64 / width.max(height).max(1) as f64).min(1.0);
        let dimension = |x: u32| (((x as f64 * ratio).round() as u32) & !1).max(2);
        let w = dimension(width);
        let h = dimension(height);
        let adjusted = ((bitrate as u64 * u64::from(w) * u64::from(h)) / (1920 * 1080))
            .clamp(380, bitrate.max(380) as u64) as u32;
        Self {
            w,
            h,
            fps: fps.min(input_fps).max(1),
            bitrate: adjusted,
        }
    }
}

pub fn arguments(
    source: &Path,
    output: &Path,
    clip: Clip,
    profile: Profile,
    format: Format,
    mp4_encoder: &str,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-hide_banner", "-loglevel", "error", "-y", "-ss"]
        .into_iter()
        .map(Into::into)
        .collect();
    args.extend([
        format!("{:.3}", clip.from).into(),
        "-t".into(),
        format!("{:.3}", clip.duration()).into(),
        "-i".into(),
        source.as_os_str().to_owned(),
    ]);
    let size = format!(
        "scale={}:{}:flags=lanczos,fps={}",
        profile.w, profile.h, profile.fps
    );
    match format {
        Format::Mp4 => args.extend([
            "-vf".into(), (size+",format=yuv420p").into(), "-c:v".into(), mp4_encoder.into(),
            "-b:v".into(), format!("{}k",profile.bitrate).into(), "-c:a".into(), "aac".into(),
            "-b:a".into(), "128k".into(), "-movflags".into(), "+faststart".into(),
        ]),
        Format::Gif => args.extend([
            "-an".into(), "-filter_complex".into(),
            format!("{size},split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=sierra2_4a:diff_mode=rectangle").into(),
            "-loop".into(), "0".into(),
        ]),
    }
    args.push(output.as_os_str().to_owned());
    args
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn small_regions_are_not_upscaled() {
        let info = Profile::new(Format::Gif, Quality::High, 321, 199, 15);
        assert_eq!((info.w, info.h, info.fps), (320, 198, 15));
    }
    #[test]
    fn large_portrait_gif_respects_preset_edge() {
        let info = Profile::new(Format::Gif, Quality::Medium, 1080, 1920, 60);
        assert_eq!((info.w, info.h, info.fps), (450, 800, 12));
    }
    #[test]
    fn export_uses_trim_length_and_preserves_a_file_name_as_one_argument() {
        let input = Path::new("source with spaces.mp4");
        let args = arguments(
            input,
            Path::new("output.gif"),
            Clip { from: 2.4, to: 7.1 },
            Profile::new(Format::Gif, Quality::Low, 1000, 600, 30),
            Format::Gif,
            "unused",
        );
        assert!(args.windows(2).any(|p| p[0] == "-t" && p[1] == "4.700"));
        assert!(args.contains(&input.as_os_str().to_owned()));
    }
}
