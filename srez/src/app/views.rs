#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use crate::ui::{Button, Icon, Style, ToolGroup};
use windows_sys::Win32::Graphics::Gdi::HDC;

impl App {
    fn show_repeat_control(&self, sel: &Selection) -> bool {
        self.last_region.is_some() && !sel.editing() && matches!(sel.mode, Mode::Shot | Mode::Edit)
    }

    pub(super) fn overlay_position(&self, sel: &Selection) -> (Rect, Rect, f32) {
        let width = if sel.editing() {
            458
        } else if sel.mode == Mode::Video {
            550
        } else if self.show_repeat_control(sel) {
            490
        } else {
            454
        };
        let height = if sel.editing() {
            50
        } else if sel.mode == Mode::Video {
            145
        } else if sel.mode == Mode::Scroll {
            100
        } else {
            54
        };
        let editor_screen = || {
            let global = sel.target.offset(sel.desk.x, sel.desk.y);
            let (_, screen, _) =
                monitor(Point::new(global.x + global.w / 2, global.y + global.h / 2));
            screen.offset(-sel.desk.x, -sel.desk.y)
        };
        let screen = sel.toolbar_position.map_or_else(
            || {
                if sel.editing() {
                    editor_screen()
                } else {
                    sel.panel_monitor
                }
            },
            |(_, screen)| screen,
        );
        let placement_height = if sel.editing() {
            height + 2 * (148 + 7)
        } else {
            height
        };
        let sf = sel
            .scale
            .min((screen.w - 16).max(1) as f32 / width as f32)
            .min((screen.h - 16).max(1) as f32 / placement_height as f32);
        let s = |x| ui::scale(sf, x);
        let position = capture::placed_toolbar(
            sel.editing().then_some(sel.target),
            screen,
            (s(width), s(height)),
            s(13),
            sel.toolbar_position.map(|(position, _)| position),
        );
        (position, screen, sf)
    }

    pub(super) fn overlay_layout(&self, sel: &Selection) -> (Rect, Vec<Button>) {
        let (panel, bounds, sf) = self.overlay_position(sel);
        let s = |x| ui::scale(sf, x);
        let item = |x, y, w, h| Rect::new(panel.x + s(x), panel.y + s(y), s(w), s(h));
        let mut buttons = vec![Button::new(
            item(6, 8, 24, 38),
            Action::MovePanel,
            "",
            Some(Icon::Grip),
            Style::Plain,
        )];
        if sel.editing() {
            if sel.pin_target.is_none() {
                buttons.push(Button::new(
                    item(32, 8, 32, 38),
                    Action::MoveRegion,
                    "",
                    Some(Icon::MoveRegion),
                    if sel.move_region {
                        Style::Active
                    } else {
                        Style::Plain
                    },
                ));
            }
            for (x, group) in [
                (65, ToolGroup::Brushes),
                (107, ToolGroup::Shapes),
                (149, ToolGroup::Redaction),
            ] {
                let menu = EditorMenu::Tools(group);
                let current = group.tools().contains(&sel.tool);
                let icon = if current { sel.tool } else { group.tools()[0] };
                let active = sel.editor_menu == Some(menu) || (!sel.move_region && current);
                buttons.push(Button::new(
                    item(x, 6, 40, 38),
                    Action::EditorMenu(menu),
                    "",
                    Some(icon.into()),
                    if active { Style::Active } else { Style::Plain },
                ));
            }
            for (x, tool) in [(192, Tool::Text), (224, Tool::Badge)] {
                let active = !sel.move_region && sel.tool == tool;
                buttons.push(Button::new(
                    item(x, 6, 30, 38),
                    Action::Tool(tool),
                    "",
                    Some(tool.into()),
                    if active { Style::Active } else { Style::Plain },
                ));
            }
            let appearance = EditorMenu::Appearance;
            buttons.push(Button::new(
                item(258, 7, 33, 36),
                Action::EditorMenu(appearance),
                "",
                Some(Icon::Palette),
                if sel.editor_menu == Some(appearance) {
                    Style::Active
                } else {
                    Style::Quiet
                },
            ));
            let pinned = sel.pin_target.is_some();
            for (x, width, action, icon, style) in [
                (301, 28, Action::Undo, Icon::Undo, Style::Plain),
                (330, 28, Action::SaveShot, Icon::Save, Style::Plain),
                (
                    359,
                    28,
                    if pinned {
                        Action::CopyShot
                    } else {
                        Action::Pin
                    },
                    if pinned { Icon::Copy } else { Icon::Pin },
                    Style::Plain,
                ),
                (
                    389,
                    35,
                    if pinned {
                        Action::Pin
                    } else {
                        Action::CopyShot
                    },
                    if pinned { Icon::Confirm } else { Icon::Copy },
                    Style::Primary,
                ),
                (426, 27, Action::Close, Icon::Close, Style::Plain),
            ] {
                buttons.push(Button::new(
                    item(x, 7, width, 36),
                    action,
                    "",
                    Some(icon),
                    style,
                ));
            }
            if let Some((popover, menu)) = Self::editor_popover(sel, panel, bounds, sf) {
                Self::editor_menu_buttons(&mut buttons, sel, popover, menu, sf);
            }
        } else {
            buttons.extend([
                Button::new(
                    item(34, 8, 102, 38),
                    Action::Shot,
                    "Снимок",
                    Some(Icon::Shot),
                    if sel.mode == Mode::Shot {
                        Style::Active
                    } else {
                        Style::Plain
                    },
                ),
                Button::new(
                    item(140, 8, 89, 38),
                    Action::Video,
                    "Видео",
                    Some(Icon::Video),
                    if sel.mode == Mode::Video {
                        Style::Active
                    } else {
                        Style::Plain
                    },
                ),
                Button::new(
                    item(234, 8, 52, 38),
                    Action::Edit,
                    "",
                    Some(Icon::Pen),
                    if sel.mode == Mode::Edit {
                        Style::Active
                    } else {
                        Style::Plain
                    },
                ),
                Button::new(
                    item(290, 8, 113, 38),
                    Action::Scroll,
                    "С прокруткой",
                    None,
                    if sel.mode == Mode::Scroll {
                        Style::Active
                    } else {
                        Style::Plain
                    },
                ),
                Button::new(
                    item(
                        if sel.mode == Mode::Video {
                            506
                        } else if self.show_repeat_control(sel) {
                            446
                        } else {
                            410
                        },
                        8,
                        36,
                        38,
                    ),
                    Action::Close,
                    "",
                    Some(Icon::Close),
                    Style::Plain,
                ),
            ]);
            if self.show_repeat_control(sel) {
                buttons.push(Button::new(
                    item(410, 8, 34, 38),
                    Action::RepeatShot,
                    "",
                    Some(Icon::Repeat),
                    Style::Plain,
                ));
            }
            if sel.mode == Mode::Video {
                buttons.extend([
                    Button::new(
                        item(22, 53, 108, 36),
                        Action::Mic,
                        "Микрофон",
                        Some(Icon::Mic),
                        if sel.mic { Style::Active } else { Style::Quiet },
                    ),
                    Button::new(
                        item(135, 53, 129, 36),
                        Action::Sound,
                        "Звук системы",
                        Some(Icon::Sound),
                        if sel.sound {
                            Style::Active
                        } else {
                            Style::Quiet
                        },
                    ),
                    Button::new(
                        item(269, 53, 91, 36),
                        Action::Cursor,
                        "Курсор",
                        None,
                        if self.config.cursor {
                            Style::Active
                        } else {
                            Style::Quiet
                        },
                    ),
                    Button::new(
                        item(381, 53, 67, 36),
                        Action::VideoFps(30),
                        "30 FPS",
                        None,
                        if sel.fps == 30 {
                            Style::Active
                        } else {
                            Style::Quiet
                        },
                    ),
                    Button::new(
                        item(455, 53, 73, 36),
                        Action::VideoFps(60),
                        "60 FPS",
                        None,
                        if sel.fps == 60 {
                            Style::Active
                        } else {
                            Style::Quiet
                        },
                    ),
                    Button::new(
                        item(22, 99, 144, 34),
                        Action::FullMonitor,
                        "Весь монитор",
                        None,
                        Style::Quiet,
                    ),
                ]);
                if sel.target.w > 0 && sel.target.h > 0 {
                    buttons.push(Button::new(
                        item(173, 99, 90, 34),
                        Action::ResetRegion,
                        "Сбросить",
                        None,
                        Style::Plain,
                    ));
                }
                if sel.area_ready() {
                    buttons.push(Button::new(
                        item(406, 99, 122, 34),
                        Action::Start,
                        "Записать",
                        None,
                        Style::Primary,
                    ));
                }
            } else if sel.mode == Mode::Scroll && sel.area_ready() {
                buttons.push(Button::new(
                    item(322, 54, 113, 33),
                    Action::BeginScroll,
                    "Снять",
                    None,
                    Style::Primary,
                ));
            }
        }
        for button in &mut buttons {
            button.light = true;
        }
        (panel, buttons)
    }

    pub(super) fn editor_popover(
        sel: &Selection,
        panel: Rect,
        bounds: Rect,
        sf: f32,
    ) -> Option<(Rect, EditorMenu)> {
        let menu = sel.editor_menu?;
        let s = |x| ui::scale(sf, x);
        let (anchor, width, height) = match menu {
            EditorMenu::Tools(group) => {
                let x = match group {
                    ToolGroup::Brushes => 85,
                    ToolGroup::Shapes => 127,
                    ToolGroup::Redaction => 169,
                };
                (x, 176, 12 + 34 * group.tools().len() as i32)
            }
            EditorMenu::Appearance => {
                let rows = [Action::StrokeWidth, Action::BlurStrength]
                    .into_iter()
                    .filter(|&action| slider_row(sel.tool, action).is_some())
                    .count() as i32;
                (274, 250, 48 + 35 * rows)
            }
        };
        let w = s(width);
        let h = s(height);
        let above = panel.y - s(7) - h;
        let below = panel.bottom() + s(7);
        let prefer_above = panel.bottom() <= sel.target.y;
        let y = if above >= bounds.y && (prefer_above || below + h > bounds.bottom()) {
            above
        } else {
            below.min(bounds.bottom() - h).max(bounds.y)
        };
        let x = (panel.x + s(anchor) - w / 2).clamp(bounds.x, (bounds.right() - w).max(bounds.x));
        Some((Rect::new(x, y, w, h), menu))
    }

    fn editor_menu_buttons(
        buttons: &mut Vec<Button>,
        sel: &Selection,
        popover: Rect,
        menu: EditorMenu,
        sf: f32,
    ) {
        let s = |x| ui::scale(sf, x);
        let item = |x, y, w, h| Rect::new(popover.x + s(x), popover.y + s(y), s(w), s(h));
        match menu {
            EditorMenu::Tools(group) => {
                for (i, &tool) in group.tools().iter().enumerate() {
                    let style = if sel.tool == tool {
                        Style::Active
                    } else {
                        Style::Plain
                    };
                    buttons.push(Button::new(
                        item(6, 6 + i as i32 * 34, 164, 34),
                        Action::Tool(tool),
                        tool.name(),
                        Some(tool.into()),
                        style,
                    ));
                }
            }
            EditorMenu::Appearance => {
                for (i, color) in capture::COLORS.into_iter().enumerate() {
                    buttons.push(Button::new(
                        item(12 + i as i32 * 33, 8, 29, 29),
                        Action::Color(i),
                        "",
                        None,
                        Style::Swatch(color),
                    ));
                }
                buttons.push(Button::new(
                    item(183, 7, 55, 33),
                    Action::CustomColor,
                    "",
                    Some(Icon::Palette),
                    Style::Quiet,
                ));
                for action in [Action::StrokeWidth, Action::BlurStrength] {
                    if let Some(track) = Self::editor_slider(sel.tool, popover, sf, action) {
                        buttons.push(Button::new(track, action, "", None, Style::Plain));
                    }
                }
            }
        }
    }

    pub(super) fn editor_slider(
        tool: Tool,
        popover: Rect,
        sf: f32,
        action: Action,
    ) -> Option<Rect> {
        let s = |x| ui::scale(sf, x);
        let row = slider_row(tool, action)?;
        Some(Rect::new(
            popover.x + s(116),
            popover.y + s(44 + row * 35),
            s(81),
            s(27),
        ))
    }

    pub(super) fn settings_action(&self, p: Point, area: Rect) -> Option<crate::settings::Control> {
        crate::settings::hit(
            p.x * crate::settings::WIDTH / area.w.max(1),
            p.y * crate::settings::HEIGHT / area.h.max(1),
        )
    }

    pub(super) fn record_layout(&self) -> Vec<Button> {
        let s = |x| ui::scale(self.bar_scale, x);
        if let Some(scroll) = &self.scroll {
            let automatic = matches!(scroll.drive, ScrollDrive::Auto(_));
            let x = if automatic { 136 } else { 15 };
            let mut items = vec![
                (x, 125, Action::FinishScroll, "Скопировать", Style::Primary),
                (x + 130, 79, Action::CancelScroll, "Отмена", Style::Plain),
            ];
            if automatic {
                items.push((15, 113, Action::ManualScroll, "Вручную", Style::Quiet));
            }
            return items
                .into_iter()
                .map(|(x, w, action, text, style)| {
                    let mut button = Button::new(
                        Rect::new(s(x), s(48), s(w), s(32)),
                        action,
                        text,
                        None,
                        style,
                    );
                    button.light = true;
                    button
                })
                .collect();
        }
        let Some(record) = self.record.as_ref().filter(|record| !record.stopping) else {
            return Vec::new();
        };
        let text = if record.started.is_none() {
            "Отмена"
        } else {
            "Стоп"
        };
        let mut stop = Button::new(
            Rect::new(s(137), s(8), s(92), s(35)),
            Action::Stop,
            text,
            Some(Icon::Stop),
            Style::Danger,
        );
        stop.light = true;
        vec![stop]
    }
    pub(super) fn preview_layout(&self) -> (Vec<Button>, Rect) {
        let s = |x| ui::scale(self.preview_scale, x);
        let item = |x, y, w, h| Rect::new(s(x), s(y), s(w), s(h));
        let Some(view) = self.preview.as_ref() else {
            return (Vec::new(), Rect::default());
        };
        let mut buttons = vec![
            Button::new(
                item(601, 17, 32, 32),
                Action::Close,
                "",
                Some(Icon::Close),
                Style::Quiet,
            ),
            Button::new(
                item(25, 395, 59, 32),
                Action::Mp4,
                "MP4",
                None,
                if view.format == Format::Mp4 {
                    Style::Active
                } else {
                    Style::Quiet
                },
            ),
            Button::new(
                item(92, 395, 59, 32),
                Action::Gif,
                "GIF",
                None,
                if view.format == Format::Gif {
                    Style::Active
                } else {
                    Style::Quiet
                },
            ),
            Button::new(
                item(450, 395, 174, 32),
                Action::Play,
                "Смотреть исходник",
                None,
                Style::Quiet,
            ),
            Button::new(
                item(25, 504, 153, 39),
                Action::CopyExport,
                "Копировать",
                Some(Icon::Copy),
                Style::Primary,
            ),
            Button::new(
                item(188, 504, 151, 39),
                Action::SaveExport,
                "Сохранить",
                Some(Icon::Save),
                Style::Quiet,
            ),
            Button::new(
                item(450, 504, 174, 39),
                Action::Reveal,
                "Показать в папке",
                None,
                Style::Quiet,
            ),
        ];
        for (i, quality) in Quality::ALL.into_iter().enumerate() {
            buttons.push(Button::new(
                item(25 + i as i32 * 114, 444, 105, 33),
                Action::Quality(i),
                quality.label(),
                None,
                if view.quality == quality {
                    Style::Active
                } else {
                    Style::Quiet
                },
            ));
        }
        (buttons, item(34, 342, 580, 26))
    }
    pub(super) fn input_layout(&self) -> Vec<Button> {
        let Some(input) = self.input.as_ref() else {
            return Vec::new();
        };
        let s = |x| ui::scale(input.scale, x);
        let is_palette = input.palette.is_some();
        let (cancel, apply, y) = if is_palette {
            (187, 299, 331)
        } else {
            (279, 391, 114)
        };
        let mut buttons = vec![
            Button::new(
                Rect::new(s(cancel), s(y), s(102), s(34)),
                Action::InputCancel,
                "Отмена",
                None,
                Style::Quiet,
            ),
            Button::new(
                Rect::new(s(apply), s(y), s(if is_palette { 99 } else { 107 }), s(34)),
                Action::InputOk,
                "Готово",
                None,
                Style::Primary,
            ),
        ];
        if is_palette {
            for button in &mut buttons {
                button.light = true;
            }
        }
        buttons
    }

    pub(super) fn draw(&self, hwnd: HWND) {
        paint(hwnd, |dc, dirty| {
            if hwnd == self.overlay {
                if let Some(view) = self.selection.as_ref() {
                    self.paint_overlay(dc, view, dirty);
                }
            } else if hwnd == self.settings {
                self.paint_settings(dc, client(hwnd));
            } else if hwnd == self.recorder {
                self.paint_recorder(dc, client(hwnd));
            } else if self.recording_shades.contains(&hwnd) {
                if let Some(record) = &self.record {
                    fill(dc, dirty, (4, 5, 8));
                    let area = window_area(hwnd);
                    let edge = record.region.inset(-3).intersect(area);
                    if edge.w > 0 && edge.h > 0 {
                        fill(dc, edge.offset(-area.x, -area.y), (255, 115, 82));
                    }
                }
            } else if hwnd == self.preview_win {
                self.paint_preview(dc, client(hwnd));
            } else if self.input.as_ref().is_some_and(|i| i.hwnd == hwnd) {
                let input = self.input.as_ref().unwrap();
                let s = |x| ui::scale(input.scale, x);
                if let Some(palette) = &input.palette {
                    self.paint_palette(dc, input, palette);
                    return;
                }
                fill(dc, client(hwnd), BACK);
                outline(dc, client(hwnd), LINE, 1);
                let caption = match input.kind {
                    InputKind::Folder => "Папка экспорта",
                    InputKind::Color => unreachable!(),
                    InputKind::Text(_) => "Текст на снимке",
                };
                label(
                    dc,
                    Rect::new(s(22), s(13), s(460), s(39)),
                    caption,
                    s(19),
                    true,
                    TEXT,
                    false,
                );
                for button in self.input_layout() {
                    button.paint(dc, self.hover, input.scale);
                }
            } else if let Some(pin) = self.pins.get(&(hwnd as isize)) {
                self.paint_pin(dc, client(hwnd), pin);
            }
        });
    }

    fn paint_palette(&self, dc: HDC, input: &Input, palette: &ColorInput) {
        use srez_ui::{ACCENT, INK, MUTED, PAPER, RULE};
        let s = |number| ui::scale(input.scale, number);
        let r = |x, y, w, h| Rect::new(s(x), s(y), s(w), s(h));
        fill(dc, client(input.hwnd), PAPER);
        outline(dc, client(input.hwnd), RULE, 1);
        label(
            dc,
            r(22, 16, 286, 35),
            "Цвет разметки",
            s(21),
            true,
            INK,
            false,
        );
        round(dc, r(346, 21, 52, 25), s(6), palette.picker.color(), RULE);
        for (surface, frame) in [
            (Surface::Plane, &palette.plane),
            (Surface::Hue, &palette.hues),
        ] {
            let rect = input.palette_region(surface);
            blit(dc, frame, rect);
            outline(dc, rect.inset(-1), RULE, 1);
            let p = palette.picker.cursor(surface, rect);
            let cursor = if surface == Surface::Plane {
                Rect::new(p.x - s(6), p.y - s(6), s(12), s(12))
            } else {
                Rect::new(p.x - s(4), rect.y - s(3), s(8), rect.h + s(6))
            };
            round(dc, cursor, s(3), (255, 255, 255), INK);
            fill(dc, cursor.inset(s(3)), palette.picker.color());
        }
        label(dc, r(22, 331, 32, 34), "HEX", s(12), true, MUTED, false);
        if palette.invalid_hex {
            label(
                dc,
                r(22, 365, 170, 17),
                "Формат #RRGGBB",
                s(11),
                false,
                ACCENT,
                false,
            );
        }
        for button in self.input_layout() {
            button.paint(dc, self.hover, input.scale);
        }
    }

    fn paint_overlay(&self, dc: HDC, sel: &Selection, dirty: Rect) {
        let sf = sel.scale;
        let s = |x| ui::scale(sf, x);
        let area = sel.shot.bounds();
        let target = sel.target;
        blit(dc, &sel.dim, area);
        if target.w > 0 && target.h > 0 {
            unsafe {
                let saved = SaveDC(dc);
                IntersectClipRect(dc, target.x, target.y, target.right(), target.bottom());
                if let Some(frame) = sel.live_blur.as_ref() {
                    blit(dc, &frame.frame, target);
                } else if let Some(drag) = sel.region_drag {
                    blit(dc, &sel.shot, area);
                    if let Some(frame) = &sel.rendered {
                        blit(dc, frame, drag.region);
                    }
                } else if let Some(frame) = &sel.rendered {
                    blit(dc, frame, target);
                } else {
                    blit(dc, &sel.shot, area);
                }
                RestoreDC(dc, saved);
            }
        }
        if target.w > 1 && target.h > 1 {
            outline(dc, target, ACCENT, s(2).max(1));
            if let Some(mark) = sel.drawing.as_ref() {
                draw_mark_preview(dc, mark, sel, dirty);
            }
            let shape = sel.editable_shape();
            if let Some(Mark::Blur(r, _)) = sel
                .blur_selection
                .filter(|&i| shape.is_none_or(|(index, _)| i != index))
                .and_then(|i| sel.edits.get(i))
            {
                outline(dc, sel.project_rect(*r).inset(-1), ACCENT, 1);
            }
            if sel.pin_target.is_none()
                && sel.anchor.is_none()
                && sel.drawing.is_none()
                && (sel.editing() || matches!(sel.mode, Mode::Video | Mode::Scroll))
            {
                let d = s(7).max(4);
                for x in [target.x, target.right()] {
                    for y in [target.y, target.bottom()] {
                        round(
                            dc,
                            Rect::new(x - d / 2, y - d / 2, d, d),
                            s(2),
                            srez_ui::WHITE,
                            srez_ui::ACCENT,
                        );
                    }
                }
            }
            if let Some((_, geometry)) = shape {
                let dark = (28, 29, 33);
                let light = srez_ui::WHITE;
                let size = s(7).max(5);
                let handle = |p: Point| {
                    round(
                        dc,
                        Rect::new(p.x - size / 2, p.y - size / 2, size, size),
                        s(2),
                        light,
                        dark,
                    );
                };
                unsafe {
                    let saved = SaveDC(dc);
                    let visible = target.inset(-size);
                    IntersectClipRect(dc, visible.x, visible.y, visible.right(), visible.bottom());
                    match sel.project_geometry(geometry) {
                        MarkGeometry::Area(rect) => {
                            outline(dc, rect.inset(-2), dark, 1);
                            outline(dc, rect.inset(-1), light, 1);
                            for (p, _) in capture::corners(rect) {
                                handle(p);
                            }
                        }
                        MarkGeometry::Segment(a, b) => {
                            handle(a);
                            handle(b);
                        }
                        MarkGeometry::Badge(p, radius) => {
                            let rect =
                                Rect::new(p.x - radius, p.y - radius, radius * 2, radius * 2);
                            ellipse(dc, rect.inset(-2), dark, 1, None);
                            ellipse(dc, rect.inset(-1), light, 1, None);
                        }
                    }
                    RestoreDC(dc, saved);
                }
            }
            if !sel.editing() && sel.mode != Mode::Video {
                let tag = Rect::new(target.right() - s(95), target.bottom() + s(8), s(95), s(24));
                if area.intersect(tag) == tag {
                    round(dc, tag, s(6), PANEL, LINE);
                    label(
                        dc,
                        tag,
                        &format!("{} × {}", target.w, target.h),
                        s(11),
                        false,
                        TEXT,
                        true,
                    );
                }
            }
        }
        if sel.drawing.is_some()
            || self
                .input
                .as_ref()
                .is_some_and(|input| matches!(input.kind, InputKind::Text(_)))
        {
            return;
        }
        let (panel, buttons) = self.overlay_layout(sel);
        let (_, bounds, sf) = self.overlay_position(sel);
        let s = |x| ui::scale(sf, x);
        let menu = Self::editor_popover(sel, panel, bounds, sf);
        round(dc, panel, s(16), srez_ui::PAPER, srez_ui::RULE);
        if let Some((popover, _)) = menu {
            round(dc, popover, s(12), srez_ui::PAPER, srez_ui::RULE);
        }
        for button in &buttons {
            if !matches!(button.action, Action::StrokeWidth | Action::BlurStrength) {
                button.paint(dc, sel.hover, sf);
            }
        }
        if sel.mode == Mode::Video {
            let caption = if sel.target.w >= 16 && sel.target.h >= 16 {
                format!("{} × {}", sel.target.w & !1, sel.target.h & !1)
            } else {
                "".into()
            };
            label(
                dc,
                Rect::new(panel.x + s(405), panel.y + s(7), s(99), s(38)),
                &caption,
                s(13),
                false,
                srez_ui::MUTED,
                false,
            );
            if !sel.area_ready() {
                let area = Rect::new(panel.x + s(406), panel.y + s(99), s(122), s(34));
                round(dc, area, s(7), srez_ui::WASH, srez_ui::RULE);
                label(dc, area, "Записать", s(13), false, srez_ui::MUTED, true);
            }
        }
        if sel.mode == Mode::Scroll {
            label(
                dc,
                Rect::new(panel.x + s(22), panel.y + s(52), s(296), s(36)),
                "Выдели видимую часть страницы",
                s(13),
                false,
                srez_ui::MUTED,
                false,
            );
        }
        if sel.editing() {
            fill(
                dc,
                Rect::new(panel.x + s(296), panel.y + s(13), 1, s(24)),
                srez_ui::RULE,
            );
            let tint = Rect::new(panel.x + s(268), panel.y + s(36), s(13), s(3));
            round(dc, tint, s(1), sel.color, sel.color);
            if let Some((popover, EditorMenu::Appearance)) = menu {
                Self::paint_appearance(dc, sel, popover, sf);
            }
        }
        if menu.is_some() {
            return;
        }
        let caption = ui::hit(&buttons, sel.hover).and_then(|action| match action {
            Action::Edit => Some("Снимок с разметкой"),
            Action::RepeatShot => Some("Снять ту же область · R"),
            Action::MovePanel => Some("Перетащить панель"),
            Action::MoveRegion => Some("Переместить область · Пробел"),
            Action::Start => Some("Начать запись · Enter"),
            Action::Tool(tool) => Some(tool.label()),
            Action::EditorMenu(EditorMenu::Tools(group)) => Some(group.label()),
            Action::EditorMenu(EditorMenu::Appearance) => Some("Цвет и толщина"),
            Action::Pin if sel.pin_target.is_some() => Some("Применить к снимку"),
            Action::Pin => Some("Закрепить поверх окон"),
            Action::Undo => Some("Отменить · Ctrl+Z"),
            Action::SaveShot => Some("Сохранить PNG · Ctrl+S"),
            Action::CopyShot => Some("Копировать · Ctrl+C"),
            Action::CustomColor => Some("Палитра цветов"),
            _ => None,
        });
        if let Some(caption) = caption {
            let below = panel.bottom() + s(7);
            let y = if below + s(28) <= bounds.bottom() {
                below
            } else {
                (panel.y - s(35)).max(bounds.y)
            };
            let bubble = Rect::new(panel.x + (panel.w - s(204)) / 2, y, s(204), s(28));
            round(dc, bubble, s(7), srez_ui::PAPER, srez_ui::RULE);
            label(dc, bubble, caption, s(12), false, srez_ui::INK, true);
        }
    }

    fn paint_appearance(dc: HDC, sel: &Selection, popover: Rect, sf: f32) {
        let s = |x| ui::scale(sf, x);
        if let Some(index) = capture::COLORS.iter().position(|color| *color == sel.color) {
            outline(
                dc,
                Rect::new(
                    popover.x + s(14 + index as i32 * 33),
                    popover.y + s(10),
                    s(25),
                    s(25),
                ),
                srez_ui::ACCENT,
                1,
            );
        }
        let (stroke_label, stroke, stroke_min, stroke_max) = sel.stroke_measure();
        for (action, name, value, min, max) in [
            (
                Action::StrokeWidth,
                stroke_label,
                stroke,
                stroke_min,
                stroke_max,
            ),
            (Action::BlurStrength, "Размытие", sel.blur, 3, 40),
        ] {
            if let Some(track) = Self::editor_slider(sel.tool, popover, sf, action) {
                let title = Rect::new(popover.x + s(13), track.y, s(99), track.h);
                label(dc, title, name, s(12), false, srez_ui::INK, false);
                ui::light_slider(dc, track, (value - min) as f64 / (max - min) as f64, sf);
                label(
                    dc,
                    Rect::new(track.right() + s(8), track.y, s(38), track.h),
                    &format!("{} px", value),
                    s(11),
                    false,
                    srez_ui::MUTED,
                    false,
                );
            }
        }
    }

    fn paint_settings(&self, dc: HDC, area: Rect) {
        use crate::settings::{self, View};
        let view = View {
            config: &self.config,
            capture: self.capture_hotkey,
            pin: self.pin_hotkey,
            listen: self.listen,
            hook_ok: self.hook_ok,
            snipping_label: self.snipping_status.label(),
            snipping_blocked: self.snipping_status == crate::snipping::Status::Blocked,
            hover: self.settings_action(self.hover, area),
            status: &self.settings_status,
            update: &self.update.label(),
            version: env!("CARGO_PKG_VERSION"),
        };
        if let Some(frame) = settings::render(&view, area.w.max(1) as u32, area.h.max(1) as u32) {
            let frame = ui::frame_from_rgba(frame);
            blit(dc, &frame, area);
        }
    }

    fn paint_recorder(&self, dc: HDC, area: Rect) {
        let sf = self.bar_scale;
        let s = |x| ui::scale(sf, x);
        if let Some(scroll) = &self.scroll {
            round(dc, area.inset(1), s(11), srez_ui::PAPER, srez_ui::RULE);
            label(
                dc,
                Rect::new(s(15), s(9), s(430), s(29)),
                scroll.status,
                s(13),
                false,
                srez_ui::INK,
                false,
            );
            let dimensions = format!("{} × {}", scroll.frames.width(), scroll.frames.height());
            label(
                dc,
                Rect::new(s(372), s(48), s(72), s(32)),
                &dimensions,
                s(11),
                false,
                srez_ui::MUTED,
                true,
            );
            for button in self.record_layout() {
                button.paint(dc, self.hover, sf);
            }
            return;
        }
        let Some(rec) = self.record.as_ref() else {
            return;
        };
        round(dc, area.inset(1), s(13), srez_ui::PAPER, srez_ui::RULE);
        let dot = Rect::new(s(14), s(21), s(9), s(9));
        round(dc, dot, s(5), (198, 50, 37), (198, 50, 37));
        let token = if rec.stopping {
            "Сохранение…".to_owned()
        } else {
            rec.started.map_or_else(
                || "Запуск…".into(),
                |time| stamp(time.elapsed().as_secs_f64(), false),
            )
        };
        label(
            dc,
            Rect::new(s(32), s(8), s(99), s(35)),
            &token,
            s(14),
            true,
            srez_ui::INK,
            false,
        );
        for button in self.record_layout() {
            button.paint(dc, self.hover, sf);
        }
    }

    fn paint_preview(&self, dc: HDC, area: Rect) {
        let sf = self.preview_scale;
        let s = |x| ui::scale(sf, x);
        let r = |x, y, w, h| Rect::new(s(x), s(y), s(w), s(h));
        let Some(view) = self.preview.as_ref() else {
            return;
        };
        fill(dc, area, BACK);
        outline(dc, area, LINE, 1);
        label(dc, r(25, 15, 500, 40), "Запись", s(23), true, TEXT, false);
        let picture = r(25, 65, 599, 262);
        round(dc, picture, s(10), (16, 16, 19), LINE);
        if let Some(poster) = view.poster.as_ref() {
            let factor = (f64::from(picture.w - 4) / f64::from(poster.w))
                .min(f64::from(picture.h - 4) / f64::from(poster.h));
            blit(
                dc,
                poster,
                center(
                    picture,
                    (f64::from(poster.w) * factor) as i32,
                    (f64::from(poster.h) * factor) as i32,
                ),
            );
        } else {
            label(
                dc,
                picture,
                if view.poster_pending {
                    "Готовим кадр записи…"
                } else {
                    "Кадр недоступен. Исходник можно открыть в плеере."
                },
                s(13),
                false,
                MUTED,
                true,
            );
        }
        let (buttons, bar) = self.preview_layout();
        let a = bar.x + (bar.w as f64 * (view.clip.from / view.record.elapsed)) as i32;
        let b = bar.x + (bar.w as f64 * (view.clip.to / view.record.elapsed)) as i32;
        let middle = bar.y + bar.h / 2;
        round(
            dc,
            Rect::new(bar.x, middle - s(2), bar.w, s(4)),
            s(2),
            LINE,
            LINE,
        );
        if b > a {
            round(
                dc,
                Rect::new(a, middle - s(2), b - a, s(4)),
                s(2),
                ACCENT,
                ACCENT,
            );
        }
        ui::thumb(dc, Point::new(a, middle), sf);
        ui::thumb(dc, Point::new(b, middle), sf);
        label(
            dc,
            r(24, 363, 598, 21),
            &format!(
                "{} — {}",
                stamp(view.clip.from, true),
                stamp(view.clip.to, true)
            ),
            s(12),
            false,
            MUTED,
            false,
        );
        let profile = view.profile();
        let meta = format!(
            "{} × {} · {} FPS · {}",
            profile.w,
            profile.h,
            profile.fps,
            stamp(view.clip.duration(), true)
        );
        label(dc, r(377, 444, 247, 33), &meta, s(12), false, MUTED, true);
        fill(dc, r(26, 490, 598, 1), LINE);
        let status = if !view.status.is_empty() {
            view.status.as_str()
        } else {
            view.record
                .note
                .as_deref()
                .unwrap_or("Исходный MP4 уже сохранён")
        };
        label(
            dc,
            r(25, 552, 597, 30),
            status,
            s(12),
            false,
            if view.busy { ACCENT } else { MUTED },
            false,
        );
        for button in buttons {
            button.paint(dc, self.hover, sf);
        }
    }
}

fn stamp(time: f64, tenths: bool) -> String {
    let n = (time.max(0.) * 10.).round() as u64;
    let (minutes, seconds) = (n / 600, n / 10 % 60);
    if tenths {
        format!("{minutes:02}:{seconds:02}.{}", n % 10)
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}
fn draw_mark_preview(dc: HDC, mark: &Mark, sel: &Selection, dirty: Rect) {
    let point = |p| sel.project_point(p);
    let scale = sel.image_scale().0;
    let width = |w: u32| (w as f32 * scale).round().max(1.) as i32;
    match mark {
        Mark::Pen(points, c, w) => {
            for pair in points.windows(2) {
                line(dc, point(pair[0]), point(pair[1]), *c, width(*w));
            }
        }
        Mark::Highlight(..) => {
            if let Some(base) = &sel.rendered {
                let viewport = dirty.intersect(sel.target);
                if viewport.w == 0 || viewport.h == 0 {
                    return;
                }
                let pixels = Rect::between(
                    sel.edit_point(Point::new(viewport.x, viewport.y)),
                    sel.edit_point(Point::new(viewport.right(), viewport.bottom())),
                )
                .inset(-2);
                let area = pixels.intersect(mark_bounds(mark)).intersect(base.bounds());
                if area.w > 0 && area.h > 0 {
                    let mut tile = base.crop(area);
                    let mut draft = mark.clone();
                    draft.translate(-area.x, -area.y);
                    capture::paint_mark(&mut tile, &draft);
                    blit(dc, &tile, sel.project_rect(area));
                }
            }
        }
        Mark::Line(a, b, c, w) => line(dc, point(*a), point(*b), *c, width(*w)),
        Mark::Arrow(a, b, c, w) => {
            let (a, b) = (point(*a), point(*b));
            line(dc, a, b, *c, width(*w));
            let (x, y) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
            let length = x.hypot(y);
            if length > 2.0 {
                let (ux, uy) = (x / length, y / length);
                let h = (length * 0.4).min((9 + *w * 2) as f64 * scale as f64);
                for side in [-0.48, 0.48] {
                    line(
                        dc,
                        b,
                        Point::new(
                            b.x + (-ux * h + uy * h * side) as i32,
                            b.y + (-uy * h - ux * h * side) as i32,
                        ),
                        *c,
                        width(*w),
                    );
                }
            }
        }
        Mark::Box(r, c, w) => {
            if r.w > 1 && r.h > 1 {
                outline(dc, sel.project_rect(*r), *c, width(*w));
            }
        }
        Mark::Ellipse(r, c, w) => {
            if r.w > 1 && r.h > 1 {
                ellipse(dc, sel.project_rect(*r), *c, width(*w), None);
            }
        }
        Mark::Badge(p, number, tint) => {
            let radius = capture::badge_radius(*number);
            let area = Rect::new(p.x - radius, p.y - radius, radius * 2, radius * 2);
            unsafe {
                let saved = SaveDC(dc);
                let target = sel.target;
                IntersectClipRect(dc, target.x, target.y, target.right(), target.bottom());
                badge(dc, sel.project_rect(area), *number, *tint);
                RestoreDC(dc, saved);
            }
        }
        Mark::Blur(r, _) | Mark::Mask(r) => {
            if r.w > 1 && r.h > 1 {
                outline(dc, sel.project_rect(*r), ACCENT, 2);
            }
        }
        Mark::BlurBrush(points, w, _) => {
            if let Some(last) = points.last() {
                let p = point(*last);
                let r = width(*w) / 2;
                unsafe {
                    let pen = CreatePen(PS_SOLID, 1, color(ACCENT));
                    let op = SelectObject(dc, pen);
                    let ob = SelectObject(dc, GetStockObject(NULL_BRUSH));
                    Ellipse(dc, p.x - r, p.y - r, p.x + r, p.y + r);
                    SelectObject(dc, ob);
                    SelectObject(dc, op);
                    DeleteObject(pen);
                }
            }
        }
        Mark::Text(..) => {}
    }
}

fn slider_row(tool: Tool, action: Action) -> Option<i32> {
    match (tool, action) {
        (Tool::BlurBrush, Action::BlurStrength) => Some(1),
        (Tool::Blur, Action::BlurStrength) => Some(0),
        (
            Tool::Pen
            | Tool::Highlight
            | Tool::Line
            | Tool::Arrow
            | Tool::Box
            | Tool::Ellipse
            | Tool::BlurBrush,
            Action::StrokeWidth,
        ) => Some(0),
        _ => None,
    }
}
