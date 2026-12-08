#![allow(unsafe_op_in_unsafe_fn)]
use crate::capture::{Color, Frame, Point, Rect};
use crate::native::*;
use srez_ui::{Area, Canvas};
use windows_sys::Win32::Graphics::Gdi::HDC;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Pen,
    Highlight,
    Line,
    Arrow,
    Box,
    Ellipse,
    Badge,
    Text,
    Blur,
    BlurBrush,
    Mask,
}
impl Tool {
    pub fn name(self) -> &'static str {
        match self {
            Self::Pen => "Перо",
            Self::Highlight => "Маркер",
            Self::Line => "Линия",
            Self::Arrow => "Стрелка",
            Self::Box => "Рамка",
            Self::Ellipse => "Эллипс",
            Self::Badge => "Нумерация шагов",
            Self::Text => "Текст",
            Self::Blur => "Размытие области",
            Self::BlurBrush => "Кисть блюра",
            Self::Mask => "Заливка",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Line => "Линия · Shift — 45°",
            Self::Arrow => "Стрелка · Shift — 45°",
            Self::Box => "Рамка · Shift — квадрат",
            Self::Ellipse => "Эллипс · Shift — круг",
            _ => self.name(),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ToolGroup {
    Brushes,
    Shapes,
    Redaction,
}

impl ToolGroup {
    pub fn tools(self) -> &'static [Tool] {
        match self {
            Self::Brushes => &[Tool::Pen, Tool::Highlight, Tool::BlurBrush],
            Self::Shapes => &[Tool::Box, Tool::Ellipse, Tool::Line, Tool::Arrow],
            Self::Redaction => &[Tool::Blur, Tool::Mask],
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Brushes => "Кисти",
            Self::Shapes => "Фигуры",
            Self::Redaction => "Скрыть данные",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EditorMenu {
    Tools(ToolGroup),
    Appearance,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Shot,
    Video,
    Pen,
    Highlight,
    Line,
    Arrow,
    Box,
    Ellipse,
    Badge,
    Text,
    Blur,
    BlurBrush,
    Mask,
    Pin,
    Copy,
    Save,
    Undo,
    Repeat,
    Close,
    Mic,
    Sound,
    Stop,
    Grip,
    MoveRegion,
    Plus,
    Palette,
    Minus,
    Fit,
    Confirm,
}
impl From<Tool> for Icon {
    fn from(tool: Tool) -> Self {
        match tool {
            Tool::Pen => Self::Pen,
            Tool::Highlight => Self::Highlight,
            Tool::Line => Self::Line,
            Tool::Arrow => Self::Arrow,
            Tool::Box => Self::Box,
            Tool::Ellipse => Self::Ellipse,
            Tool::Badge => Self::Badge,
            Tool::Text => Self::Text,
            Tool::Blur => Self::Blur,
            Tool::BlurBrush => Self::BlurBrush,
            Tool::Mask => Self::Mask,
        }
    }
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Close,
    Shot,
    RepeatShot,
    Edit,
    Video,
    Scroll,
    BeginScroll,
    ManualScroll,
    FinishScroll,
    CancelScroll,
    Tool(Tool),
    EditorMenu(EditorMenu),
    Color(usize),
    Undo,
    Pin,
    CopyShot,
    SaveShot,
    BlurStrength,
    StrokeWidth,
    CustomColor,
    MovePanel,
    MoveRegion,
    FullMonitor,
    ResetRegion,
    VideoFps(u32),
    Start,
    Stop,
    Mic,
    Sound,
    Folder,
    Hotkey(bool),
    Mode,
    Remember,
    Fps,
    Cursor,
    Autorun,
    NativeSnipping,
    SnippingShortcut,
    Update,
    Mp4,
    Gif,
    Quality(usize),
    SaveExport,
    CopyExport,
    Play,
    Reveal,
    InputOk,
    InputCancel,
}

#[derive(Clone)]
pub struct Button {
    pub area: Rect,
    pub action: Action,
    pub caption: String,
    pub icon: Option<Icon>,
    pub style: Style,
    pub light: bool,
}
#[derive(Clone, Copy)]
pub enum Style {
    Plain,
    Active,
    Primary,
    Quiet,
    Danger,
    Swatch(Color),
}
impl Button {
    pub fn new(
        area: Rect,
        action: Action,
        caption: impl Into<String>,
        icon: Option<Icon>,
        style: Style,
    ) -> Self {
        Self {
            area,
            action,
            caption: caption.into(),
            icon,
            style,
            light: false,
        }
    }
    pub fn paint(&self, dc: HDC, hover: Point, scale: f32) {
        let s = |x: i32| (x as f32 * scale).round() as i32;
        let over = self.area.contains(hover);
        let style = self.style;
        let (bg, edge, fg) = if self.light {
            use srez_ui::{ACCENT, ACCENT_HOVER, FIELD, INK, PAPER, RULE, WASH, WHITE};
            match style {
                Style::Plain => {
                    let color = if over { WASH } else { PAPER };
                    (color, color, INK)
                }
                Style::Active => ((245, 228, 218), (222, 174, 155), ACCENT),
                Style::Primary => (if over { ACCENT_HOVER } else { ACCENT }, ACCENT, WHITE),
                Style::Quiet => (if over { WASH } else { FIELD }, RULE, INK),
                Style::Danger => ((245, 228, 218), (222, 174, 155), ACCENT),
                Style::Swatch(c) => (c, if over { INK } else { RULE }, INK),
            }
        } else {
            match style {
                Style::Plain if over => ((55, 55, 63), (55, 55, 63), TEXT),
                Style::Plain => (PANEL, PANEL, TEXT),
                Style::Active => ((67, 47, 42), (105, 68, 57), ACCENT),
                Style::Primary => (if over { (255, 200, 176) } else { ACCENT }, ACCENT, INK),
                Style::Quiet => (if over { (55, 55, 64) } else { (39, 39, 45) }, LINE, TEXT),
                Style::Danger => ((83, 41, 46), (111, 57, 62), (255, 187, 190)),
                Style::Swatch(c) => (c, if over { TEXT } else { c }, TEXT),
            }
        };
        let mut r = self.area;
        if matches!(style, Style::Swatch(_)) {
            r = r.inset(s(4));
        }
        round(dc, r, s(7), bg, edge);
        match (self.icon, self.caption.is_empty()) {
            (Some(icon), true)
                if matches!(self.action, Action::EditorMenu(EditorMenu::Tools(_))) =>
            {
                let center = center(r, s(18), s(18)).offset(-s(5), 0);
                draw_icon(dc, icon, center, fg, bg);
                let p = Point::new(r.right() - s(13), r.y + r.h / 2);
                let mid = Point::new(p.x + s(3), p.y + s(3));
                line(dc, p, mid, fg, 1);
                line(dc, mid, Point::new(p.x + s(6), p.y), fg, 1);
            }
            (Some(icon), true) => draw_icon(dc, icon, center(r, s(19), s(19)), fg, bg),
            (Some(icon), false) => {
                draw_icon(
                    dc,
                    icon,
                    Rect::new(r.x + s(9), r.y + (r.h - s(16)) / 2, s(16), s(16)),
                    fg,
                    bg,
                );
                let text = Rect::new(r.x + s(30), r.y, r.w - s(36), r.h);
                label(dc, text, &self.caption, s(12), false, fg, false);
            }
            (None, false) => label(
                dc,
                r.inset(s(2)),
                &self.caption,
                s(13),
                matches!(style, Style::Primary | Style::Active),
                fg,
                true,
            ),
            (None, true) => {}
        }
    }
}
pub fn hit(buttons: &[Button], p: Point) -> Option<Action> {
    buttons
        .iter()
        .find(|b| b.area.contains(p))
        .map(|b| b.action)
}
pub fn frame_from_rgba(image: tiny_skia::Pixmap) -> Frame {
    let (w, h) = (image.width() as i32, image.height() as i32);
    let mut data = image.take();
    for pixel in data.chunks_exact_mut(4) {
        pixel.swap(0, 2);
    }
    Frame { w, h, data }
}

pub fn draw_icon(dc: HDC, icon: Icon, r: Rect, ink: Color, background: Color) {
    let Some(mut canvas) =
        Canvas::with_background(r.w.max(1) as u32, r.h.max(1) as u32, 24, 24, background)
    else {
        return;
    };
    let stroke = 1.65;
    let mark = |canvas: &mut Canvas, points: &[(f32, f32)]| canvas.line(points, ink, stroke);
    let dot = |canvas: &mut Canvas, x: i32, y: i32| {
        canvas.rounded(Area(x - 1, y - 1, 2, 2), 1., ink, None)
    };
    match icon {
        Icon::Shot => {
            mark(&mut canvas, &[(3.5, 9.), (3.5, 4.), (9., 4.)]);
            mark(&mut canvas, &[(15., 4.), (20.5, 4.), (20.5, 9.)]);
            mark(&mut canvas, &[(20.5, 15.), (20.5, 20.), (15., 20.)]);
            mark(&mut canvas, &[(9., 20.), (3.5, 20.), (3.5, 15.)]);
            dot(&mut canvas, 12, 12);
        }
        Icon::Video => {
            canvas.rounded(Area(3, 6, 12, 12), 2., background, Some(ink));
            mark(
                &mut canvas,
                &[(15., 10.), (21., 7.), (21., 17.), (15., 14.)],
            );
        }
        Icon::Pen => {
            mark(
                &mut canvas,
                &[
                    (4., 20.),
                    (5., 15.),
                    (16., 4.),
                    (20., 8.),
                    (9., 19.),
                    (4., 20.),
                ],
            );
            mark(&mut canvas, &[(14., 6.), (18., 10.)]);
        }
        Icon::Arrow => {
            mark(&mut canvas, &[(5., 19.), (19., 5.)]);
            mark(&mut canvas, &[(10., 5.), (19., 5.), (19., 14.)]);
        }
        Icon::Line => mark(&mut canvas, &[(5., 19.), (19., 5.)]),
        Icon::Box => canvas.rounded(Area(4, 5, 16, 14), 2., background, Some(ink)),
        Icon::Ellipse => canvas.rounded(Area(4, 6, 16, 12), 6., background, Some(ink)),
        Icon::Badge => {
            canvas.rounded(Area(4, 4, 16, 16), 8., background, Some(ink));
            mark(&mut canvas, &[(10., 10.), (12., 8.), (12., 16.)]);
        }
        Icon::Highlight => {
            mark(
                &mut canvas,
                &[(4., 16.), (13., 7.), (17., 11.), (8., 20.), (4., 16.)],
            );
            mark(&mut canvas, &[(12., 8.), (16., 4.), (20., 8.), (16., 12.)]);
            mark(&mut canvas, &[(4., 20.), (7., 20.)]);
        }
        Icon::Text => {
            mark(&mut canvas, &[(5., 6.), (19., 6.)]);
            mark(&mut canvas, &[(12., 6.), (12., 18.)]);
            mark(&mut canvas, &[(9., 18.), (15., 18.)]);
        }
        Icon::Blur => {
            for (x, y) in [
                (7, 7),
                (12, 7),
                (17, 7),
                (7, 12),
                (12, 12),
                (17, 12),
                (7, 17),
                (12, 17),
                (17, 17),
            ] {
                dot(&mut canvas, x, y);
            }
        }
        Icon::BlurBrush => {
            mark(
                &mut canvas,
                &[
                    (3., 20.),
                    (6., 14.),
                    (15., 5.),
                    (19., 9.),
                    (10., 18.),
                    (3., 20.),
                ],
            );
            dot(&mut canvas, 18, 16);
            dot(&mut canvas, 21, 19);
            dot(&mut canvas, 15, 20);
        }
        Icon::Plus => {
            mark(&mut canvas, &[(5., 12.), (19., 12.)]);
            mark(&mut canvas, &[(12., 5.), (12., 19.)]);
        }
        Icon::Palette => {
            canvas.rounded(Area(3, 3, 18, 18), 6., background, Some(ink));
            for (x, y) in [(8, 8), (15, 8), (8, 15), (15, 15)] {
                canvas.rounded(Area(x - 1, y - 1, 3, 3), 1.5, ink, None);
            }
        }
        Icon::Minus => mark(&mut canvas, &[(5., 12.), (19., 12.)]),
        Icon::Fit => {
            mark(&mut canvas, &[(4., 9.), (4., 4.), (9., 4.)]);
            mark(&mut canvas, &[(15., 4.), (20., 4.), (20., 9.)]);
            mark(&mut canvas, &[(20., 15.), (20., 20.), (15., 20.)]);
            mark(&mut canvas, &[(9., 20.), (4., 20.), (4., 15.)]);
        }
        Icon::Confirm => mark(&mut canvas, &[(5., 12.), (10., 17.), (19., 7.)]),
        Icon::Mask => canvas.rounded(Area(4, 7, 16, 10), 2., ink, None),
        Icon::Pin => {
            mark(
                &mut canvas,
                &[
                    (8., 4.),
                    (16., 4.),
                    (15., 10.),
                    (18., 14.),
                    (6., 14.),
                    (9., 10.),
                    (8., 4.),
                ],
            );
            mark(&mut canvas, &[(12., 14.), (12., 21.)]);
        }
        Icon::Copy => {
            mark(
                &mut canvas,
                &[(5., 15.), (4., 15.), (4., 4.), (15., 4.), (15., 5.)],
            );
            canvas.rounded(Area(8, 8, 12, 12), 2., background, Some(ink));
        }
        Icon::Save => {
            mark(&mut canvas, &[(12., 3.), (12., 15.)]);
            mark(&mut canvas, &[(7.5, 10.5), (12., 15.), (16.5, 10.5)]);
            mark(&mut canvas, &[(4., 16.), (4., 20.), (20., 20.), (20., 16.)]);
        }
        Icon::Undo => {
            mark(&mut canvas, &[(9., 5.), (4., 10.), (9., 15.)]);
            mark(
                &mut canvas,
                &[(4., 10.), (14., 10.), (17.5, 11.), (19., 13.5), (19., 18.)],
            );
        }
        Icon::Repeat => {
            canvas.rounded(Area(5, 6, 14, 12), 2., background, Some(ink));
            mark(&mut canvas, &[(10., 4.), (13., 6.), (10., 8.)]);
            mark(&mut canvas, &[(14., 16.), (11., 18.), (14., 20.)]);
        }
        Icon::Close => {
            mark(&mut canvas, &[(6.5, 6.5), (17.5, 17.5)]);
            mark(&mut canvas, &[(17.5, 6.5), (6.5, 17.5)]);
        }
        Icon::Mic => {
            canvas.rounded(Area(9, 3, 6, 11), 3., background, Some(ink));
            mark(
                &mut canvas,
                &[
                    (6., 10.),
                    (6., 13.),
                    (7., 15.),
                    (9., 17.),
                    (15., 17.),
                    (17., 15.),
                    (18., 13.),
                    (18., 10.),
                ],
            );
            mark(&mut canvas, &[(12., 17.), (12., 21.)]);
        }
        Icon::Sound => {
            mark(
                &mut canvas,
                &[
                    (4., 9.),
                    (8., 9.),
                    (12., 5.),
                    (12., 19.),
                    (8., 15.),
                    (4., 15.),
                    (4., 9.),
                ],
            );
            mark(&mut canvas, &[(15.5, 9.), (17., 12.), (15.5, 15.)]);
            mark(&mut canvas, &[(18.5, 6.5), (21., 12.), (18.5, 17.5)]);
        }
        Icon::Stop => canvas.rounded(Area(6, 6, 12, 12), 2., ink, None),
        Icon::Grip => {
            for (x, y) in [(9, 7), (15, 7), (9, 12), (15, 12), (9, 17), (15, 17)] {
                dot(&mut canvas, x, y);
            }
        }
        Icon::MoveRegion => {
            mark(&mut canvas, &[(12., 3.5), (12., 20.5)]);
            mark(&mut canvas, &[(3.5, 12.), (20.5, 12.)]);
            mark(&mut canvas, &[(8.5, 7.), (12., 3.5), (15.5, 7.)]);
            mark(&mut canvas, &[(8.5, 17.), (12., 20.5), (15.5, 17.)]);
            mark(&mut canvas, &[(7., 8.5), (3.5, 12.), (7., 15.5)]);
            mark(&mut canvas, &[(17., 8.5), (20.5, 12.), (17., 15.5)]);
        }
    }
    blit(dc, &frame_from_rgba(canvas.finish()), r);
}
pub fn thumb(dc: HDC, p: Point, scale: f32) {
    let size = (14.0 * scale).round() as i32;
    round(
        dc,
        Rect::new(p.x - size / 2, p.y - size / 2, size, size),
        size / 2,
        ACCENT,
        ACCENT,
    );
}
pub fn scale(sf: f32, value: i32) -> i32 {
    (sf * value as f32).round() as i32
}

pub fn light_slider(dc: HDC, r: Rect, value: f64, scale: f32) {
    let y = r.y + r.h / 2;
    let h = scale.round() as i32 * 3 + 2;
    let x = r.x + (r.w as f64 * value.clamp(0.0, 1.0)).round() as i32;
    round(
        dc,
        Rect::new(r.x, y - h / 2, r.w, h),
        h / 2,
        srez_ui::RULE,
        srez_ui::RULE,
    );
    let dot = (scale * 14.).round() as i32;
    round(
        dc,
        Rect::new(x - dot / 2, y - dot / 2, dot, dot),
        dot / 2,
        srez_ui::ACCENT,
        srez_ui::ACCENT,
    );
}
