use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct Hotkey {
    pub mods: u8,
    pub key: u8,
}
impl Hotkey {
    pub const ALT: u8 = 1;
    pub const CTRL: u8 = 2;
    pub const SHIFT: u8 = 4;
    pub const WIN: u8 = 8;
    pub const CAPTURE: Self = Self {
        mods: Self::WIN | Self::SHIFT,
        key: b'S',
    };
    pub const FALLBACK: Self = Self {
        mods: Self::CTRL | Self::SHIFT,
        key: 0x77,
    };

    pub fn label(self) -> String {
        let mut parts = Vec::new();
        for (flag, label) in [
            (Self::WIN, "Win"),
            (Self::CTRL, "Ctrl"),
            (Self::ALT, "Alt"),
            (Self::SHIFT, "Shift"),
        ] {
            if self.mods & flag != 0 {
                parts.push(label.to_owned());
            }
        }
        let key = match self.key {
            b'A'..=b'Z' | b'0'..=b'9' => char::from(self.key).to_string(),
            0x70..=0x87 => format!("F{}", self.key - 0x6f),
            0x2c => "Print Screen".into(),
            value => format!("VK {value:02X}"),
        };
        parts.push(key);
        parts.join(" + ")
    }

    pub fn allowed(self) -> bool {
        matches!(self.key, b'A'..=b'Z' | b'0'..=b'9' | 0x70..=0x87 | 0x2c)
            && (self.mods != 0 || matches!(self.key, 0x70..=0x87 | 0x2c))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Mode {
    #[default]
    Shot,
    Edit,
    Video,
    Scroll,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Shot => "Снимок",
            Self::Edit => "Разметка",
            Self::Video => "Видео",
            Self::Scroll => "Длинный снимок",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Quality {
    Low,
    #[default]
    Medium,
    High,
}
impl Quality {
    pub fn label(self) -> &'static str {
        match self {
            Self::Low => "Низкое",
            Self::Medium => "Среднее",
            Self::High => "Высокое",
        }
    }
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub capture: Hotkey,
    pub take_snipping_shortcut: bool,
    pub pin: Option<Hotkey>,
    pub default_mode: Mode,
    pub remember_mode: bool,
    #[serde(default)]
    pub editing_version: u32,
    pub stroke_width: u32,
    pub highlight_width: u32,
    pub blur_width: u32,
    pub blur_strength: u32,
    #[serde(default)]
    pub(crate) palette_version: u32,
    pub mark_color: (u8, u8, u8),
    pub custom_color: (u8, u8, u8),
    pub last_mode: Mode,
    pub folder: PathBuf,
    pub fps: u32,
    pub cursor: bool,
    pub mic: bool,
    pub sound: bool,
    pub autorun: bool,
    pub mp4_quality: Quality,
    pub gif_quality: Quality,
}
impl Default for Config {
    fn default() -> Self {
        let home = std::env::var_os("USERPROFILE")
            .map(PathBuf::from)
            .unwrap_or_default();
        Self {
            capture: Hotkey::CAPTURE,
            take_snipping_shortcut: true,
            pin: Some(Hotkey {
                mods: Hotkey::CTRL | Hotkey::SHIFT,
                key: 0x78,
            }),
            default_mode: Mode::Shot,
            remember_mode: true,
            editing_version: 1,
            stroke_width: 4,
            highlight_width: 22,
            blur_width: 44,
            blur_strength: 15,
            palette_version: 1,
            mark_color: crate::capture::COLORS[0],
            custom_color: (194, 68, 46),
            last_mode: Mode::Shot,
            folder: home.join("Videos").join("Срез"),
            fps: 30,
            cursor: true,
            mic: false,
            sound: false,
            autorun: false,
            mp4_quality: Quality::Medium,
            gif_quality: Quality::Medium,
        }
    }
}

impl Config {
    pub fn path() -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("Srez")
            .join("settings.json")
    }

    pub fn capture_binding(&self) -> Hotkey {
        if self.capture == Hotkey::CAPTURE && !self.take_snipping_shortcut {
            if self.pin == Some(Hotkey::FALLBACK) {
                Hotkey {
                    mods: Hotkey::FALLBACK.mods,
                    key: 0x79,
                }
            } else {
                Hotkey::FALLBACK
            }
        } else {
            self.capture
        }
    }

    pub fn load(path: &Path) -> Self {
        let mut config: Self = std::fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        if !config.capture.allowed() {
            config.capture = Hotkey::CAPTURE;
        }
        config.pin = config
            .pin
            .filter(|key| key.allowed() && *key != config.capture);
        config.fps = if config.fps == 60 { 60 } else { 30 };
        config.stroke_width = config.stroke_width.clamp(1, 30);
        config.highlight_width = config.highlight_width.clamp(8, 80);
        config.blur_width = config.blur_width.clamp(8, 160);
        config.blur_strength = config.blur_strength.clamp(3, 40);
        if config.editing_version == 0 {
            config.remember_mode = true;
            config.editing_version = 1;
        }
        config.migrate_palette();
        config
    }

    fn migrate_palette(&mut self) {
        if self.palette_version == 0 {
            use crate::capture::{COLORS, LEGACY_COLORS};
            if self.mark_color != self.custom_color {
                if let Some(index) = LEGACY_COLORS
                    .iter()
                    .position(|color| *color == self.mark_color)
                {
                    self.mark_color = COLORS[index];
                }
            }
            self.palette_version = 1;
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        use std::io::Write;
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let temp = path.with_extension(format!(
            "{}-{}.tmp",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let result = (|| -> std::io::Result<()> {
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp)?;
            file.write_all(&serde_json::to_vec_pretty(self)?)?;
            file.flush()?;
            drop(file);
            for _ in 0..3 {
                match std::fs::rename(&temp, path) {
                    Err(err)
                        if cfg!(windows) && matches!(err.raw_os_error(), Some(5 | 32 | 33)) =>
                    {
                        std::thread::sleep(std::time::Duration::from_millis(25));
                    }
                    result => return result,
                }
            }
            std::fs::rename(&temp, path)
        })();
        if result.is_err() {
            let _ = std::fs::remove_file(temp);
        }
        result
    }

    pub fn startup_mode(&self) -> Mode {
        if self.remember_mode {
            self.last_mode
        } else {
            self.default_mode
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_settings_keep_the_capture_shortcut() {
        let config: Config = serde_json::from_str("{}").unwrap();
        assert!(config.take_snipping_shortcut);
        assert_eq!(config.capture_binding(), Hotkey::CAPTURE);
    }

    #[test]
    fn migrating_presets_keeps_explicit_custom_colors() {
        let mut preset: Config = serde_json::from_str(r#"{"mark_color":[251,99,106]}"#).unwrap();
        preset.migrate_palette();
        assert_eq!(preset.mark_color, crate::capture::COLORS[0]);
        let mut custom: Config =
            serde_json::from_str(r#"{"mark_color":[251,99,106],"custom_color":[251,99,106]}"#)
                .unwrap();
        custom.migrate_palette();
        assert_eq!(custom.mark_color, (251, 99, 106));
    }
    #[test]
    fn restoring_windows_preserves_a_custom_capture_binding_and_the_pin_binding() {
        let mut config = Config {
            take_snipping_shortcut: false,
            pin: Some(Hotkey::FALLBACK),
            ..Config::default()
        };
        assert_eq!(
            config.capture_binding(),
            Hotkey {
                mods: Hotkey::CTRL | Hotkey::SHIFT,
                key: 0x79
            }
        );
        config.capture = Hotkey {
            mods: Hotkey::ALT,
            key: b'Q',
        };
        assert_eq!(config.capture_binding(), config.capture);
        config.take_snipping_shortcut = true;
        assert_eq!(config.capture_binding(), config.capture);
    }
}
