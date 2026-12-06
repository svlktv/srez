use crate::config::{Config, Hotkey};
use srez_ui::{
    ACCENT, ACCENT_HOVER, Align, Area, Canvas, FIELD, INK, MUTED, RULE, WASH, WHITE, Weight,
};
use std::sync::OnceLock;
use tiny_skia::Pixmap;

pub const WIDTH: i32 = 714;
pub const HEIGHT: i32 = 772;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Control {
    Close,
    Capture,
    Pin,
    Mode,
    Remember,
    Folder,
    Fps,
    Mic,
    Sound,
    Cursor,
    Autorun,
    Snipping,
    SnippingShortcut,
    Update,
}
const CLOSE: Area = Area(661, 27, 24, 28);
const CAPTURE: Area = Area(490, 142, 191, 32);
const PIN: Area = Area(490, 181, 191, 32);
const MODE: Area = Area(490, 220, 191, 32);
const REMEMBER: Area = Area(507, 257, 174, 36);
const FOLDER: Area = Area(31, 339, 650, 54);
const FPS: Area = Area(340, 403, 78, 34);
const MIC: Area = Area(426, 403, 107, 34);
const SOUND: Area = Area(541, 403, 140, 34);
const CURSOR: Area = Area(507, 444, 174, 36);
const AUTORUN: Area = Area(507, 526, 174, 36);
const SHORTCUT: Area = Area(422, 574, 259, 34);
const SNIPPING: Area = Area(422, 619, 259, 34);
const UPDATE: Area = Area(422, 675, 259, 34);

pub fn hit(x: i32, y: i32) -> Option<Control> {
    [
        (CLOSE, Control::Close),
        (CAPTURE, Control::Capture),
        (PIN, Control::Pin),
        (MODE, Control::Mode),
        (REMEMBER, Control::Remember),
        (FOLDER, Control::Folder),
        (FPS, Control::Fps),
        (MIC, Control::Mic),
        (SOUND, Control::Sound),
        (CURSOR, Control::Cursor),
        (AUTORUN, Control::Autorun),
        (SNIPPING, Control::Snipping),
        (SHORTCUT, Control::SnippingShortcut),
        (UPDATE, Control::Update),
    ]
    .into_iter()
    .find(|(area, _)| area.contains(x, y))
    .map(|(_, action)| action)
}

pub struct View<'a> {
    pub config: &'a Config,
    pub capture: Option<Hotkey>,
    pub pin: Option<Hotkey>,
    pub listen: Option<bool>,
    pub hook_ok: bool,
    pub snipping_label: &'a str,
    pub snipping_blocked: bool,
    pub hover: Option<Control>,
    pub status: &'a str,
    pub update: &'a str,
    pub version: &'a str,
}

pub fn render(view: &View<'_>, w: u32, h: u32) -> Option<Pixmap> {
    let mut surface = Canvas::new(w, h, WIDTH, HEIGHT)?;
    let config = view.config;
    static ART: OnceLock<Pixmap> = OnceLock::new();
    let art = ART.get_or_init(|| {
        Pixmap::decode_png(include_bytes!("../assets/settings-cover.png")).expect("settings cover")
    });
    surface.picture(Area(505, 26, 136, 65), art);
    if view.hover == Some(Control::Close) {
        surface.rounded(CLOSE, 6., WASH, None);
    }
    surface.line(&[(669., 36.), (677., 45.)], MUTED, 1.2);
    surface.line(&[(677., 36.), (669., 45.)], MUTED, 1.2);
    surface.text(
        Area(30, 30, 448, 55),
        "Настройки",
        41.,
        Weight::Demi,
        INK,
        Align::Left,
    );
    section(&mut surface, 110, "Захват");
    row(&mut surface, CAPTURE, "Открыть панель захвата");
    row(&mut surface, PIN, "Закрепить последний снимок");
    row(&mut surface, MODE, "Начальный режим захвата");
    row(&mut surface, REMEMBER, "Запоминать последний режим");
    pill(
        &mut surface,
        CAPTURE,
        &binding(view.capture, view.listen == Some(false)),
        false,
        view.hover == Some(Control::Capture),
    );
    pill(
        &mut surface,
        PIN,
        &binding(view.pin, view.listen == Some(true)),
        false,
        view.hover == Some(Control::Pin),
    );
    pill(
        &mut surface,
        MODE,
        config.default_mode.label(),
        false,
        view.hover == Some(Control::Mode),
    );
    toggle(
        &mut surface,
        REMEMBER,
        config.remember_mode,
        view.hover == Some(Control::Remember),
    );

    section(&mut surface, 307, "Видео и файлы");
    let folder_path = config.folder.to_string_lossy();
    let folder_path = surface.shorten_path(folder_path.as_ref(), 475., 13.);
    surface.rounded(
        FOLDER,
        8.,
        FIELD,
        Some(if view.hover == Some(Control::Folder) {
            ACCENT
        } else {
            RULE
        }),
    );
    surface.text(
        Area(44, 344, 460, 21),
        "Папка сохранения",
        13.,
        Weight::Medium,
        INK,
        Align::Left,
    );
    surface.text(
        Area(44, 365, 475, 23),
        &folder_path,
        13.,
        Weight::Regular,
        MUTED,
        Align::Left,
    );
    surface.line(&[(544., 350.), (544., 382.)], RULE, 1.);
    surface.text(
        Area(546, 339, 132, 54),
        "Изменить",
        14.,
        Weight::Medium,
        ACCENT,
        Align::Center,
    );
    row(&mut surface, FPS, "Параметры записи");
    pill(
        &mut surface,
        FPS,
        &format!("{} FPS", config.fps),
        false,
        view.hover == Some(Control::Fps),
    );
    pill(
        &mut surface,
        MIC,
        "Микрофон",
        config.mic,
        view.hover == Some(Control::Mic),
    );
    pill(
        &mut surface,
        SOUND,
        "Системный звук",
        config.sound,
        view.hover == Some(Control::Sound),
    );
    row(&mut surface, CURSOR, "Записывать указатель мыши");
    toggle(
        &mut surface,
        CURSOR,
        config.cursor,
        view.hover == Some(Control::Cursor),
    );

    section(&mut surface, 496, "Windows");
    row(&mut surface, AUTORUN, "Запускать при входе");
    toggle(
        &mut surface,
        AUTORUN,
        config.autorun,
        view.hover == Some(Control::Autorun),
    );
    row(&mut surface, SHORTCUT, "Win + Shift + S");
    let route = if config.take_snipping_shortcut && view.hook_ok {
        "Срез · вернуть Windows"
    } else if config.take_snipping_shortcut {
        "Ошибка хоткея · вернуть Windows"
    } else {
        "Windows · назначить Срезу"
    };
    pill(
        &mut surface,
        SHORTCUT,
        route,
        false,
        view.hover == Some(Control::SnippingShortcut),
    );
    surface.text(
        Area(32, 615, 362, 22),
        "Штатные «Ножницы»",
        16.,
        Weight::Medium,
        INK,
        Align::Left,
    );
    surface.text(
        Area(32, 639, 371, 20),
        view.snipping_label,
        13.,
        Weight::Regular,
        MUTED,
        Align::Left,
    );
    let action = if view.snipping_blocked {
        "Разрешить запуск"
    } else {
        "Отключить запуск"
    };
    pill(
        &mut surface,
        SNIPPING,
        action,
        false,
        view.hover == Some(Control::Snipping),
    );
    surface.line(&[(32., 665.), (681., 665.)], RULE, 1.);
    row(&mut surface, UPDATE, &format!("Версия {}", view.version));
    pill(
        &mut surface,
        UPDATE,
        view.update,
        false,
        view.hover == Some(Control::Update),
    );
    if !view.status.is_empty() {
        surface.paragraph(Area(32, 716, 643, 47), view.status, 13., MUTED);
    }
    Some(surface.finish())
}

fn binding(key: Option<Hotkey>, listen: bool) -> String {
    if listen {
        "Нажми сочетание…".into()
    } else {
        key.map_or_else(|| "Назначить".into(), Hotkey::label)
    }
}

fn section(surface: &mut Canvas, y: i32, title: &str) {
    surface.text(
        Area(32, y, 400, 23),
        title,
        14.,
        Weight::Demi,
        ACCENT,
        Align::Left,
    );
    surface.line(&[(32., (y + 25) as f32), (681., (y + 25) as f32)], RULE, 1.);
}

fn row(surface: &mut Canvas, area: Area, title: &str) {
    surface.text(
        Area(32, area.1, area.0 - 42, area.3),
        title,
        15.,
        Weight::Regular,
        INK,
        Align::Left,
    );
}

fn pill(surface: &mut Canvas, area: Area, text: &str, selected: bool, hover: bool) {
    surface.rounded(
        area,
        7.,
        if selected {
            (243, 226, 217)
        } else if hover {
            WASH
        } else {
            FIELD
        },
        Some(if selected || hover { ACCENT } else { RULE }),
    );
    surface.text(
        area,
        text,
        13.,
        Weight::Medium,
        if selected { ACCENT } else { INK },
        Align::Center,
    );
}

fn toggle(surface: &mut Canvas, area: Area, active: bool, hover: bool) {
    let x = area.0 + area.2 - 47;
    let y = area.1 + (area.3 - 23) / 2;
    surface.rounded(
        Area(x, y, 47, 23),
        12.,
        if active {
            if hover { ACCENT_HOVER } else { ACCENT }
        } else {
            if hover {
                (210, 199, 186)
            } else {
                (223, 215, 205)
            }
        },
        None,
    );
    surface.rounded(
        Area(x + if active { 27 } else { 4 }, y + 4, 15, 15),
        8.,
        WHITE,
        None,
    );
    surface.text(
        Area(x - 89, area.1, 81, area.3),
        if active { "Вкл." } else { "Выкл." },
        13.,
        Weight::Regular,
        MUTED,
        Align::Center,
    );
}

#[cfg(not(windows))]
pub fn preview(path: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    let config = Config {
        folder: r"C:\Users\User\Videos\Срез".into(),
        autorun: true,
        ..Config::default()
    };
    let view = View {
        config: &config,
        capture: Some(config.capture),
        pin: config.pin,
        listen: None,
        hook_ok: true,
        snipping_label: "Запрет запуска не задан",
        snipping_blocked: false,
        hover: None,
        status: "",
        update: "Проверить обновления",
        version: env!("CARGO_PKG_VERSION"),
    };
    let pixmap = render(&view, WIDTH as u32 * 3 / 2, HEIGHT as u32 * 3 / 2)
        .ok_or("could not render settings")?;
    pixmap.save_png(path)?;
    Ok(())
}
