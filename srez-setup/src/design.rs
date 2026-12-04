#![cfg_attr(not(windows), allow(dead_code))]

use srez_ui::{
    ACCENT, ACCENT_HOVER, Align, Area, Canvas, FIELD, INK, MUTED, PAPER, RULE, WASH, WHITE, Weight,
};
use std::sync::OnceLock;
use tiny_skia::Pixmap;

pub const WIDTH: i32 = 884;
pub const HEIGHT: i32 = 534;
const COVER_WIDTH: i32 = 324;

const CLOSE: Area = Area(835, 20, 32, 32);
const FIELD_AREA: Area = Area(366, 175, 474, 51);
const DESKTOP: Area = Area(366, 248, 472, 40);
const START: Area = Area(366, 294, 472, 40);
const NATIVE: Area = Area(366, 340, 472, 40);
const PRIMARY: Area = Area(672, 456, 168, 46);
const SECONDARY: Area = Area(366, 456, 175, 46);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Close,
    Folder,
    Desktop,
    Start,
    DisableSnipping,
    Install,
    Launch,
    Back,
    Log,
    Manage,
}

pub struct Hit {
    pub area: Area,
    pub action: Action,
}
impl Hit {
    fn new(area: Area, action: Action) -> Self {
        Self { area, action }
    }
}

pub enum Page<'a> {
    Options {
        folder: &'a str,
        updating: bool,
        desktop: bool,
        startup: bool,
        disable_snipping: bool,
    },
    Installing {
        seconds: f64,
        updating: bool,
    },
    Done {
        note: Option<&'a str>,
        existed: bool,
        updated: bool,
    },
    Failed {
        message: &'a str,
        log: bool,
    },
}

impl Page<'_> {
    pub fn controls(&self) -> Vec<Hit> {
        let control = Hit::new;
        match self {
            Self::Options { updating, .. } => {
                let mut out = Vec::new();
                if !updating {
                    out.extend([
                        control(FIELD_AREA, Action::Folder),
                        control(DESKTOP, Action::Desktop),
                        control(START, Action::Start),
                    ]);
                }
                out.extend([
                    control(NATIVE, Action::DisableSnipping),
                    control(PRIMARY, Action::Install),
                    control(CLOSE, Action::Close),
                ]);
                out
            }
            Self::Installing { .. } => Vec::new(),
            Self::Done { .. } => vec![
                control(PRIMARY, Action::Launch),
                control(SECONDARY, Action::Manage),
                control(CLOSE, Action::Close),
            ],
            Self::Failed { log, .. } => {
                let mut out = vec![control(PRIMARY, Action::Back)];
                if *log {
                    out.push(control(SECONDARY, Action::Log));
                }
                out.push(control(CLOSE, Action::Close));
                out
            }
        }
    }

    pub fn default_action(&self) -> Option<Action> {
        match self {
            Self::Options { .. } => Some(Action::Install),
            Self::Installing { .. } => None,
            Self::Done { .. } => Some(Action::Launch),
            Self::Failed { .. } => Some(Action::Back),
        }
    }
}

fn cover() -> &'static Pixmap {
    static COVER: OnceLock<Pixmap> = OnceLock::new();
    COVER.get_or_init(|| {
        Pixmap::decode_png(include_bytes!("../assets/cover.png"))
            .expect("bundled cover is valid PNG")
    })
}

pub fn render(
    page: &Page<'_>,
    width: u32,
    height: u32,
    hover: Option<Action>,
    focus: Option<Action>,
) -> Option<Pixmap> {
    let mut surface = Canvas::new(width, height, WIDTH, HEIGHT)?;
    surface.cover_art();
    if !matches!(page, Page::Installing { .. }) {
        if hover == Some(Action::Close) || focus == Some(Action::Close) {
            surface.rounded(CLOSE, 6., WASH, None);
        }
        if focus == Some(Action::Close) {
            surface.rounded(CLOSE, 6., WASH, Some(ACCENT));
        }
        surface.line(&[(846., 31.), (856., 41.)], MUTED, 1.3);
        surface.line(&[(856., 31.), (846., 41.)], MUTED, 1.3);
    }
    let control = Control { hover, focus };
    match page {
        Page::Options {
            folder,
            updating,
            desktop,
            startup,
            disable_snipping,
        } => {
            surface.title(if *updating {
                "Обновление"
            } else {
                "Установка"
            });
            surface.text(
                Area(366, 147, 472, 23),
                "Папка установки",
                14.,
                Weight::Medium,
                INK,
                Align::Left,
            );
            let edge = if control.active(Action::Folder) {
                ACCENT
            } else {
                RULE
            };
            surface.rounded(FIELD_AREA, 8., FIELD, Some(edge));
            if !updating {
                surface.text(
                    Area(382, 176, 333, 49),
                    &surface.shorten_path(folder, 333., 13.5),
                    13.5,
                    Weight::Regular,
                    INK,
                    Align::Left,
                );
                surface.line(&[(724., 186.), (724., 215.)], RULE, 0.8);
                surface.text(
                    Area(729, 176, 105, 49),
                    "Изменить",
                    13.5,
                    Weight::Medium,
                    ACCENT,
                    Align::Center,
                );
            } else {
                surface.text(
                    Area(382, 176, 436, 49),
                    &surface.shorten_path(folder, 436., 13.5),
                    13.5,
                    Weight::Regular,
                    INK,
                    Align::Left,
                );
            }
            if *updating {
                surface.paragraph(
                    Area(367, 260, 457, 48),
                    "Закрой Срез через значок в трее. Папка и ярлыки сохранятся.",
                    14.,
                    MUTED,
                );
            } else {
                surface.check(
                    DESKTOP,
                    Action::Desktop,
                    *desktop,
                    "Ярлык на рабочем столе",
                    &control,
                );
                surface.check(
                    START,
                    Action::Start,
                    *startup,
                    "Запускать при входе в Windows",
                    &control,
                );
            }
            surface.check(
                NATIVE,
                Action::DisableSnipping,
                *disable_snipping,
                "Выключить штатные «Ножницы»",
                &control,
            );
            surface.text(
                Area(399, 378, 435, 25),
                "Их можно вернуть в настройках Среза.",
                13.,
                Weight::Regular,
                MUTED,
                Align::Left,
            );
            surface.footer();
            surface.text(
                Area(367, 456, 263, 46),
                "Для текущего пользователя",
                13.,
                Weight::Regular,
                MUTED,
                Align::Left,
            );
            surface.button(
                PRIMARY,
                Action::Install,
                if *updating {
                    "Обновить"
                } else {
                    "Установить"
                },
                true,
                &control,
            );
        }
        Page::Installing { seconds, updating } => {
            surface.title(if *updating {
                "Обновляем Срез"
            } else {
                "Устанавливаем Срез"
            });
            surface.paragraph(
                Area(367, 150, 464, 67),
                "Windows копирует файлы приложения.",
                15.,
                MUTED,
            );
            surface.rounded(Area(367, 247, 472, 6), 3., RULE, None);
            let step =
                ((1.0 - (seconds * 0.9 * std::f64::consts::PI).cos()) / 2.0 * 352.0).round() as i32;
            surface.rounded(Area(367 + step, 247, 120, 6), 3., ACCENT, None);
        }
        Page::Done {
            note,
            existed,
            updated,
        } => {
            let heading = if *existed {
                "Срез уже установлен"
            } else if *updated {
                "Срез обновлён"
            } else {
                "Срез установлен"
            };
            surface.title(heading);
            let body = note.unwrap_or(
                "Горячие клавиши и настройки захвата доступны через значок Среза в трее.",
            );
            surface.paragraph(Area(367, 150, 464, 125), body, 16., MUTED);
            surface.footer();
            surface.button(
                SECONDARY,
                Action::Manage,
                "Приложения Windows",
                false,
                &control,
            );
            surface.button(PRIMARY, Action::Launch, "Открыть Срез", true, &control);
        }
        Page::Failed { message, log } => {
            surface.title("Установка прервалась");
            surface.paragraph(Area(367, 150, 464, 160), message, 16., MUTED);
            surface.footer();
            if *log {
                surface.button(SECONDARY, Action::Log, "Открыть журнал", false, &control);
            }
            surface.button(PRIMARY, Action::Back, "Назад", true, &control);
        }
    }
    Some(surface.finish())
}
struct Control {
    hover: Option<Action>,
    focus: Option<Action>,
}
impl Control {
    fn active(&self, action: Action) -> bool {
        self.hover == Some(action) || self.focus == Some(action)
    }
}

trait SetupCanvas {
    fn cover_art(&mut self);
    fn title(&mut self, text: &str);
    fn footer(&mut self);
    fn check(
        &mut self,
        area: Area,
        action: Action,
        checked: bool,
        caption: &str,
        control: &Control,
    );
    fn button(&mut self, area: Area, action: Action, title: &str, primary: bool, control: &Control);
}

impl SetupCanvas for Canvas {
    fn cover_art(&mut self) {
        self.picture(Area(0, 0, COVER_WIDTH, HEIGHT), cover());
        self.text(
            Area(32, 32, 260, 61),
            "Срез",
            42.,
            Weight::Demi,
            WHITE,
            Align::Left,
        );
        self.text(
            Area(34, 93, 260, 27),
            "Снимки и запись экрана",
            14.,
            Weight::Regular,
            (255, 239, 222),
            Align::Left,
        );
    }
    fn title(&mut self, text: &str) {
        self.text(
            Area(364, 58, 477, 74),
            text,
            43.,
            Weight::Demi,
            INK,
            Align::Left,
        );
    }
    fn footer(&mut self) {
        self.line(&[(366., 433.), (840., 433.)], RULE, 1.);
    }
    fn check(
        &mut self,
        area: Area,
        action: Action,
        checked: bool,
        caption: &str,
        control: &Control,
    ) {
        if control.active(action) {
            self.rounded(
                area,
                7.,
                WASH,
                (control.focus == Some(action)).then_some(ACCENT),
            );
        }
        let x = area.0 + 4;
        let y = area.1 + 11;
        let box_ = Area(x, y, 18, 18);
        let edge = if checked { ACCENT } else { (149, 136, 127) };
        self.rounded(box_, 4., if checked { ACCENT } else { FIELD }, Some(edge));
        if checked {
            self.line(
                &[
                    (x as f32 + 4.3, y as f32 + 9.1),
                    (x as f32 + 7.7, y as f32 + 12.3),
                    (x as f32 + 13.8, y as f32 + 5.9),
                ],
                WHITE,
                1.7,
            );
        }
        self.text(
            Area(area.0 + 33, area.1, area.2 - 33, area.3),
            caption,
            15.,
            Weight::Regular,
            INK,
            Align::Left,
        );
    }
    fn button(
        &mut self,
        area: Area,
        action: Action,
        title: &str,
        primary: bool,
        control: &Control,
    ) {
        let active = control.active(action);
        let (bg, edge, fg) = if primary {
            (if active { ACCENT_HOVER } else { ACCENT }, None, WHITE)
        } else {
            (
                if active { WASH } else { PAPER },
                Some(if control.focus == Some(action) {
                    ACCENT
                } else {
                    RULE
                }),
                INK,
            )
        };
        if primary && control.focus == Some(action) {
            self.rounded(
                Area(area.0 - 3, area.1 - 3, area.2 + 6, area.3 + 6),
                11.,
                PAPER,
                Some(ACCENT),
            );
        }
        self.rounded(area, 8., bg, edge);
        self.text(area, title, 14., Weight::Medium, fg, Align::Center);
    }
}

#[cfg(not(windows))]
pub fn preview(path: &std::path::Path, page: &str) -> Result<(), Box<dyn std::error::Error>> {
    let screen = match page {
        "done" => Page::Done {
            note: None,
            existed: false,
            updated: false,
        },
        "update" => Page::Options {
            folder: r"C:\Users\consultant\AppData\Local\Programs\Srez",
            updating: true,
            desktop: false,
            startup: false,
            disable_snipping: false,
        },
        "installing" => Page::Installing {
            seconds: 0.27,
            updating: false,
        },
        "failed" => Page::Failed {
            message: "Срез сейчас работает. Закрой его через меню в трее и повтори установку.",
            log: true,
        },
        _ => Page::Options {
            folder: r"C:\Users\consultant\AppData\Local\Programs\Srez",
            updating: false,
            desktop: false,
            startup: false,
            disable_snipping: false,
        },
    };
    let w = WIDTH as u32 * 3 / 2;
    let h = HEIGHT as u32 * 3 / 2;
    let mut image = render(&screen, w, h, None, None).ok_or("could not render setup")?;
    let corner = 12.0_f32;
    let stride = w as usize;
    for y in 0..corner.ceil() as usize {
        for x in 0..corner.ceil() as usize {
            let outer =
                ((corner - x as f32 - 0.5).hypot(corner - y as f32 - 0.5) - corner).clamp(0.0, 1.0);
            let alpha = ((1.0 - outer) * 255.0).round() as u16;
            let data = image.data_mut();
            for (px, py) in [
                (x, y),
                (w as usize - 1 - x, y),
                (x, h as usize - 1 - y),
                (w as usize - 1 - x, h as usize - 1 - y),
            ] {
                let base = (py * stride + px) * 4;
                for channel in &mut data[base..base + 3] {
                    *channel = (u16::from(*channel) * alpha / 255) as u8;
                }
                data[base + 3] = alpha as u8;
            }
        }
    }
    image.save_png(path)?;
    Ok(())
}
