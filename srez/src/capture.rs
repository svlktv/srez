use tiny_skia::{LineCap, LineJoin, Paint, PathBuilder, PixmapMut, Stroke, Transform};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Point {
    pub x: i32,
    pub y: i32,
}
impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}
impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn between(a: Point, b: Point) -> Self {
        Self::new(
            a.x.min(b.x),
            a.y.min(b.y),
            (a.x - b.x).abs(),
            (a.y - b.y).abs(),
        )
    }
    pub fn right(self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(self) -> i32 {
        self.y + self.h
    }
    pub fn contains(self, point: Point) -> bool {
        (self.x..self.right()).contains(&point.x) && (self.y..self.bottom()).contains(&point.y)
    }
    pub fn offset(self, x: i32, y: i32) -> Self {
        Self::new(self.x + x, self.y + y, self.w, self.h)
    }
    pub fn intersect(self, other: Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Self::new(
            x,
            y,
            (self.right().min(other.right()) - x).max(0),
            (self.bottom().min(other.bottom()) - y).max(0),
        )
    }
    pub fn inset(self, margin: i32) -> Self {
        Self::new(
            self.x + margin,
            self.y + margin,
            self.w - 2 * margin,
            self.h - 2 * margin,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegionHandle {
    Move,
    Corner { left: bool, top: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkGeometry {
    Area(Rect),
    Segment(Point, Point),
    Badge(Point, i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkHandle {
    Move,
    Corner { left: bool, top: bool },
    Endpoint { start: bool },
}

impl MarkGeometry {
    pub fn hit(self, point: Point, edge: i32) -> Option<MarkHandle> {
        match self {
            Self::Area(rect) => rectangle_handle(rect, point, edge).map(|handle| match handle {
                RegionHandle::Move => MarkHandle::Move,
                RegionHandle::Corner { left, top } => MarkHandle::Corner { left, top },
            }),
            Self::Segment(a, b) => {
                for (p, start) in [(a, true), (b, false)] {
                    if (p.x - point.x).abs() <= edge && (p.y - point.y).abs() <= edge {
                        return Some(MarkHandle::Endpoint { start });
                    }
                }
                let (dx, dy) = (f64::from(b.x - a.x), f64::from(b.y - a.y));
                let (x, y) = (f64::from(point.x - a.x), f64::from(point.y - a.y));
                let length_squared = dx * dx + dy * dy;
                let projection = ((x * dx + y * dy) / length_squared.max(1.)).clamp(0., 1.);
                ((x - dx * projection).hypot(y - dy * projection) <= f64::from(edge))
                    .then_some(MarkHandle::Move)
            }
            Self::Badge(center, radius) => (f64::from(point.x - center.x)
                .hypot(f64::from(point.y - center.y))
                <= f64::from(radius + 2))
            .then_some(MarkHandle::Move),
        }
    }

    pub fn adjusted(self, handle: MarkHandle, dx: i32, dy: i32, bounds: Rect) -> Self {
        let inside = |p: Point| {
            Point::new(
                (p.x + dx).clamp(bounds.x.min(p.x), (bounds.right() - 1).max(p.x)),
                (p.y + dy).clamp(bounds.y.min(p.y), (bounds.bottom() - 1).max(p.y)),
            )
        };
        match (self, handle) {
            (Self::Area(rect), MarkHandle::Move | MarkHandle::Corner { .. }) => {
                let x = bounds.x.min(rect.x);
                let y = bounds.y.min(rect.y);
                let limits = Rect::new(
                    x,
                    y,
                    bounds.right().max(rect.right()) - x,
                    bounds.bottom().max(rect.bottom()) - y,
                );
                let handle = match handle {
                    MarkHandle::Corner { left, top } => RegionHandle::Corner { left, top },
                    _ => RegionHandle::Move,
                };
                Self::Area(adjust_rectangle(rect, handle, dx, dy, limits, 2))
            }
            (Self::Segment(a, b), MarkHandle::Endpoint { start: true }) => {
                Self::Segment(inside(a), b)
            }
            (Self::Segment(a, b), MarkHandle::Endpoint { start: false }) => {
                Self::Segment(a, inside(b))
            }
            (Self::Segment(a, b), MarkHandle::Move) => {
                let r = Rect::between(a, b);
                let dx = dx.clamp(
                    (bounds.x - r.x).min(0),
                    (bounds.right() - 1 - r.right()).max(0),
                );
                let dy = dy.clamp(
                    (bounds.y - r.y).min(0),
                    (bounds.bottom() - 1 - r.bottom()).max(0),
                );
                Self::Segment(
                    Point::new(a.x + dx, a.y + dy),
                    Point::new(b.x + dx, b.y + dy),
                )
            }
            (Self::Badge(p, radius), MarkHandle::Move) => Self::Badge(inside(p), radius),
            _ => self,
        }
    }
}

pub fn snapped_segment(origin: Point, end: Point) -> Point {
    let (dx, dy) = (end.x - origin.x, end.y - origin.y);
    if dy.abs() as f64 <= 0.414 * dx.abs() as f64 {
        return Point::new(end.x, origin.y);
    }
    if dx.abs() as f64 <= 0.414 * dy.abs() as f64 {
        return Point::new(origin.x, end.y);
    }
    let side = dx.abs().min(dy.abs());
    Point::new(origin.x + dx.signum() * side, origin.y + dy.signum() * side)
}

pub fn square_between(origin: Point, end: Point) -> Rect {
    let side = (end.x - origin.x).abs().min((end.y - origin.y).abs());
    Rect::between(
        origin,
        Point::new(
            origin.x + (end.x - origin.x).signum() * side,
            origin.y + (end.y - origin.y).signum() * side,
        ),
    )
}

pub fn corners(rect: Rect) -> [(Point, RegionHandle); 4] {
    [(true, true), (true, false), (false, true), (false, false)].map(|(left, top)| {
        let x = if left { rect.x } else { rect.right() };
        let y = if top { rect.y } else { rect.bottom() };
        (Point::new(x, y), RegionHandle::Corner { left, top })
    })
}

pub fn rectangle_handle(rect: Rect, point: Point, tolerance: i32) -> Option<RegionHandle> {
    let edge = tolerance.min(rect.w / 3).min(rect.h / 3).max(1);
    for (corner, handle) in corners(rect) {
        if (point.x - corner.x).abs() <= edge && (point.y - corner.y).abs() <= edge {
            return Some(handle);
        }
    }
    (rect.inset(-edge).contains(point) && !rect.inset(edge).contains(point))
        .then_some(RegionHandle::Move)
}

pub fn adjust_region(origin: Rect, handle: RegionHandle, dx: i32, dy: i32, bounds: Rect) -> Rect {
    adjust_rectangle(origin, handle, dx, dy, bounds, 16)
}

pub fn adjust_rectangle(
    origin: Rect,
    handle: RegionHandle,
    dx: i32,
    dy: i32,
    bounds: Rect,
    min_size: i32,
) -> Rect {
    if handle == RegionHandle::Move {
        return Rect::new(
            (origin.x + dx).clamp(bounds.x, (bounds.right() - origin.w).max(bounds.x)),
            (origin.y + dy).clamp(bounds.y, (bounds.bottom() - origin.h).max(bounds.y)),
            origin.w,
            origin.h,
        );
    }
    let RegionHandle::Corner { left, top } = handle else {
        unreachable!()
    };
    let min_w = origin.w.min(min_size);
    let min_h = origin.h.min(min_size);
    let (x, right) = if left {
        (
            (origin.x + dx).clamp(bounds.x, origin.right() - min_w),
            origin.right(),
        )
    } else {
        (
            origin.x,
            (origin.right() + dx).clamp(origin.x + min_w, bounds.right()),
        )
    };
    let (y, bottom) = if top {
        (
            (origin.y + dy).clamp(bounds.y, origin.bottom() - min_h),
            origin.bottom(),
        )
    } else {
        (
            origin.y,
            (origin.bottom() + dy).clamp(origin.y + min_h, bounds.bottom()),
        )
    };
    Rect::new(x, y, right - x, bottom - y)
}

#[derive(Clone)]
pub struct Frame {
    pub w: i32,
    pub h: i32,
    pub data: Vec<u8>,
}
impl Frame {
    pub fn new(w: i32, h: i32) -> Self {
        let mut data = vec![0; w.max(0) as usize * h.max(0) as usize * 4];
        for pixel in data.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
        Self { w, h, data }
    }
    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.w, self.h)
    }
    pub fn crop(&self, area: Rect) -> Self {
        let area = self.bounds().intersect(area);
        let mut frame = Self::new(area.w, area.h);
        for (row, dst) in frame
            .data
            .chunks_mut((area.w.max(1) * 4) as usize)
            .enumerate()
        {
            let at = ((area.y + row as i32) * self.w + area.x) as usize * 4;
            dst.copy_from_slice(&self.data[at..at + dst.len()]);
        }
        frame
    }
    pub fn darken(&self) -> Self {
        let mut result = self.clone();
        for pixel in result.data.chunks_exact_mut(4) {
            for color in &mut pixel[..3] {
                *color = (u16::from(*color) * 114 / 256) as u8;
            }
        }
        result
    }
    pub fn set_opaque(&mut self) {
        for pixel in self.data.chunks_exact_mut(4) {
            pixel[3] = 255;
        }
    }
    pub fn save_png(&self, path: &std::path::Path) -> Result<(), String> {
        let mut rgba = self.data.clone();
        for pixel in rgba.chunks_exact_mut(4) {
            pixel.swap(0, 2);
        }
        let file = std::fs::File::create(path).map_err(|err| err.to_string())?;
        let mut encoder =
            png::Encoder::new(std::io::BufWriter::new(file), self.w as u32, self.h as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        encoder
            .write_header()
            .and_then(|mut writer| writer.write_image_data(&rgba))
            .map_err(|err| err.to_string())
    }
}

#[derive(Clone)]
pub enum Mark {
    Pen(Vec<Point>, Color, u32),
    Highlight(Vec<Point>, Color, u32),
    Line(Point, Point, Color, u32),
    Arrow(Point, Point, Color, u32),
    Box(Rect, Color, u32),
    Ellipse(Rect, Color, u32),
    Badge(Point, u32, Color),
    Text(Point, String, Color),
    Blur(Rect, u32),
    BlurBrush(Vec<Point>, u32, u32),
    Mask(Rect),
}

impl Mark {
    pub fn rectangle(&self) -> Option<Rect> {
        match self {
            Self::Box(rect, ..)
            | Self::Ellipse(rect, ..)
            | Self::Blur(rect, ..)
            | Self::Mask(rect) => Some(*rect),
            _ => None,
        }
    }

    pub fn set_rectangle(&mut self, area: Rect) {
        if let Self::Box(rect, ..)
        | Self::Ellipse(rect, ..)
        | Self::Blur(rect, ..)
        | Self::Mask(rect) = self
        {
            *rect = area;
        }
    }

    pub fn geometry(&self) -> Option<MarkGeometry> {
        match self {
            Self::Line(a, b, ..) | Self::Arrow(a, b, ..) => Some(MarkGeometry::Segment(*a, *b)),
            Self::Badge(p, number, _) => Some(MarkGeometry::Badge(*p, badge_radius(*number))),
            _ => self.rectangle().map(MarkGeometry::Area),
        }
    }

    pub fn set_geometry(&mut self, geometry: MarkGeometry) {
        match (self, geometry) {
            (mark, MarkGeometry::Area(rect)) => mark.set_rectangle(rect),
            (Self::Line(a, b, ..) | Self::Arrow(a, b, ..), MarkGeometry::Segment(start, end)) => {
                (*a, *b) = (start, end);
            }
            (Self::Badge(p, ..), MarkGeometry::Badge(center, _)) => *p = center,
            _ => {}
        }
    }

    pub fn translate(&mut self, x: i32, y: i32) {
        let shift = |point: &mut Point| {
            point.x += x;
            point.y += y;
        };
        match self {
            Self::Pen(points, ..) | Self::BlurBrush(points, ..) | Self::Highlight(points, ..) => {
                points.iter_mut().for_each(shift)
            }
            Self::Arrow(a, b, ..) | Self::Line(a, b, ..) => {
                shift(a);
                shift(b);
            }
            Self::Box(rect, ..)
            | Self::Ellipse(rect, ..)
            | Self::Blur(rect, ..)
            | Self::Mask(rect) => *rect = rect.offset(x, y),
            Self::Text(point, ..) | Self::Badge(point, ..) => shift(point),
        }
    }
}

pub fn badge_radius(number: u32) -> i32 {
    16 + (number.max(1).ilog10() as i32).saturating_sub(1) * 4
}

pub fn latest_editable_mark(marks: &[Mark]) -> Option<(usize, MarkGeometry)> {
    let index = marks.iter().rposition(|mark| {
        !matches!(
            mark,
            Mark::Pen(..) | Mark::BlurBrush(..) | Mark::Highlight(..)
        )
    })?;
    Some((index, marks[index].geometry()?))
}

pub type Color = (u8, u8, u8);
pub const LEGACY_COLORS: [Color; 5] = [
    (251, 99, 106),
    (255, 190, 92),
    (118, 224, 195),
    (100, 163, 251),
    (249, 249, 250),
];
pub const COLORS: [Color; 5] = [
    (248, 25, 30),
    (255, 216, 0),
    (0, 201, 88),
    (0, 101, 255),
    (255, 255, 255),
];

pub fn paint_mark(frame: &mut Frame, mark: &Mark) {
    match mark {
        Mark::Blur(rect, radius) => blur(frame, *rect, *radius),
        Mark::BlurBrush(points, width, radius) => blur_brush(frame, points, *width, *radius),
        Mark::Mask(rect) => {
            let rect = frame.bounds().intersect(*rect);
            if rect.w == 0 || rect.h == 0 {
                return;
            }
            for y in rect.y..rect.bottom() {
                let row = ((y * frame.w + rect.x) * 4) as usize;
                for p in frame.data[row..row + rect.w as usize * 4].chunks_exact_mut(4) {
                    p.copy_from_slice(&[21, 20, 19, 255]);
                }
            }
        }
        Mark::Text(..) | Mark::Badge(..) => {}
        _ => {
            let mut path = PathBuilder::new();
            let (color, width) = match mark {
                Mark::Pen(points, color, width) | Mark::Highlight(points, color, width) => {
                    let Some(first) = points.first() else { return };
                    path.move_to(first.x as f32, first.y as f32);
                    for p in points {
                        path.line_to(p.x as f32, p.y as f32);
                    }
                    if points.len() == 1 {
                        path.line_to(first.x as f32 + 0.1, first.y as f32);
                    }
                    (*color, *width)
                }
                Mark::Line(a, b, color, width) => {
                    path.move_to(a.x as f32, a.y as f32);
                    path.line_to(b.x as f32, b.y as f32);
                    (*color, *width)
                }
                Mark::Arrow(a, b, color, width) => {
                    let x = (b.x - a.x) as f32;
                    let y = (b.y - a.y) as f32;
                    let length = x.hypot(y);
                    if length < 1.0 {
                        return;
                    }
                    let (ux, uy) = (x / length, y / length);
                    let head = (length * 0.40).min(9.0 + *width as f32 * 2.0);
                    let (bx, by) = (b.x as f32, b.y as f32);
                    path.move_to(a.x as f32, a.y as f32);
                    path.line_to(bx, by);
                    path.move_to(
                        bx - ux * head + uy * head * 0.48,
                        by - uy * head - ux * head * 0.48,
                    );
                    path.line_to(bx, by);
                    path.line_to(
                        bx - ux * head - uy * head * 0.48,
                        by - uy * head + ux * head * 0.48,
                    );
                    (*color, *width)
                }
                Mark::Box(rect, color, width) | Mark::Ellipse(rect, color, width) => {
                    if let Some(rect) = tiny_skia::Rect::from_xywh(
                        rect.x as f32,
                        rect.y as f32,
                        rect.w as f32,
                        rect.h as f32,
                    ) {
                        if matches!(mark, Mark::Ellipse(..)) {
                            path.push_oval(rect);
                        } else {
                            path.push_rect(rect);
                        }
                    }
                    (*color, *width)
                }
                _ => return,
            };
            let Some(path) = path.finish() else { return };
            let Some(mut bitmap) =
                PixmapMut::from_bytes(&mut frame.data, frame.w as u32, frame.h as u32)
            else {
                return;
            };
            let mut paint = Paint::default();
            let alpha = if matches!(mark, Mark::Highlight(..)) {
                105
            } else {
                255
            };
            paint.set_color_rgba8(color.2, color.1, color.0, alpha);
            let stroke = Stroke {
                width: width as f32,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            bitmap.stroke_path(&path, &paint, &stroke, Transform::identity(), None);
        }
    }
}

pub fn placed_toolbar(
    target: Option<Rect>,
    screen: Rect,
    size: (i32, i32),
    margin: i32,
    dragged: Option<Point>,
) -> Rect {
    let (w, h) = size;
    let (x, y) = if let Some(pos) = dragged {
        (pos.x, pos.y)
    } else if let Some(target) = target {
        let visible = target.intersect(screen);
        let x = visible.x + (visible.w - w) / 2;
        let y = if target.bottom() + margin + h <= screen.bottom() {
            target.bottom() + margin
        } else if target.y - h - margin >= screen.y {
            target.y - h - margin
        } else {
            visible.bottom() - margin - h
        };
        (x, y)
    } else {
        (screen.x + (screen.w - w) / 2, screen.y + margin)
    };
    Rect::new(
        x.clamp(screen.x, (screen.right() - w).max(screen.x)),
        y.clamp(screen.y, (screen.bottom() - h).max(screen.y)),
        w,
        h,
    )
}

pub fn recording_shades(desk: Rect, region: Rect) -> [Rect; 4] {
    let region = desk.intersect(region);
    [
        Rect::new(desk.x, desk.y, desk.w, region.y - desk.y),
        Rect::new(
            desk.x,
            region.bottom(),
            desk.w,
            desk.bottom() - region.bottom(),
        ),
        Rect::new(desk.x, region.y, region.x - desk.x, region.h),
        Rect::new(
            region.right(),
            region.y,
            desk.right() - region.right(),
            region.h,
        ),
    ]
}

pub fn recording_bar(region: Rect, work: Rect, size: (i32, i32), gap: i32) -> Option<Rect> {
    let (w, h) = size;
    let x = (region.x + (region.w - w) / 2).clamp(work.x, (work.right() - w).max(work.x));
    let y = (region.y + (region.h - h) / 2).clamp(work.y, (work.bottom() - h).max(work.y));
    [
        Rect::new(x, region.y - gap - h, w, h),
        Rect::new(x, region.bottom() + gap, w, h),
        Rect::new(region.right() + gap, y, w, h),
        Rect::new(region.x - gap - w, y, w, h),
    ]
    .into_iter()
    .find(|&bar| {
        let overlap = region.intersect(bar);
        work.intersect(bar) == bar && (overlap.w == 0 || overlap.h == 0)
    })
}

pub fn stroke_bounds(points: &[Point], width: u32) -> Rect {
    let Some(first) = points.first() else {
        return Rect::default();
    };
    let (x0, y0, x1, y1) = points.iter().fold(
        (first.x, first.y, first.x, first.y),
        |(x0, y0, x1, y1), p| (x0.min(p.x), y0.min(p.y), x1.max(p.x), y1.max(p.y)),
    );
    let pad = width.div_ceil(2) as i32 + 2;
    Rect::new(
        x0 - pad,
        y0 - pad,
        x1 - x0 + 1 + 2 * pad,
        y1 - y0 + 1 + 2 * pad,
    )
}

pub fn parse_color(value: &str) -> Option<Color> {
    let value = value.trim().trim_start_matches('#');
    if value.len() != 6 || !value.bytes().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let rgb = u32::from_str_radix(value, 16).ok()?;
    Some(((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8))
}

pub struct LiveBlur {
    pub frame: Frame,
    coverage: Vec<u8>,
}

impl LiveBlur {
    pub fn new(source: &Frame) -> Self {
        Self {
            frame: source.clone(),
            coverage: vec![0; source.w as usize * source.h as usize],
        }
    }

    pub fn segment(&mut self, source: &Frame, from: Point, to: Point, width: u32, radius: u32) {
        let span = (to.x - from.x).abs().max((to.y - from.y).abs());
        let steps = ((span + 95) / 96).max(1);
        let mut start = from;
        for i in 1..=steps {
            let end = Point::new(
                from.x + (to.x - from.x) * i / steps,
                from.y + (to.y - from.y) * i / steps,
            );
            self.stamp(source, start, end, width, radius);
            start = end;
        }
    }

    fn stamp(&mut self, source: &Frame, from: Point, to: Point, width: u32, radius: u32) {
        let area = source.bounds().intersect(stroke_bounds(&[from, to], width));
        if area.w == 0 || area.h == 0 {
            return;
        }
        let radius = radius.clamp(1, 60);
        let tile_area = source.bounds().intersect(area.inset(-(2 * radius as i32)));
        let mut tile = source.crop(tile_area);
        blur_tile(&mut tile, radius);
        let Some(mut mask) = tiny_skia::Pixmap::new(area.w as u32, area.h as u32) else {
            return;
        };
        let mut path = PathBuilder::new();
        path.move_to((from.x - area.x) as f32, (from.y - area.y) as f32);
        path.line_to(
            (to.x - area.x) as f32 + if from == to { 0.1 } else { 0. },
            (to.y - area.y) as f32,
        );
        let Some(path) = path.finish() else { return };
        let mut solid = Paint::default();
        solid.set_color_rgba8(255, 255, 255, 255);
        let stroke = Stroke {
            width: width as f32,
            line_cap: LineCap::Round,
            ..Stroke::default()
        };
        mask.stroke_path(&path, &solid, &stroke, Transform::identity(), None);
        for y in 0..area.h {
            for x in 0..area.w {
                let weight = mask.data()[((y * area.w + x) * 4 + 3) as usize];
                let pixel = ((area.y + y) * source.w + area.x + x) as usize;
                if weight <= self.coverage[pixel] {
                    continue;
                }
                self.coverage[pixel] = weight;
                let dst = pixel * 4;
                let src =
                    (((area.y + y - tile_area.y) * tile.w + area.x + x - tile_area.x) * 4) as usize;
                let weight = u16::from(weight);
                for c in 0..3 {
                    let old = u16::from(source.data[dst + c]);
                    let new = u16::from(tile.data[src + c]);
                    self.frame.data[dst + c] =
                        ((old * (255 - weight) + new * weight + 127) / 255) as u8;
                }
            }
        }
    }
}

fn blur_brush(frame: &mut Frame, points: &[Point], width: u32, radius: u32) {
    let Some(&first) = points.first() else { return };
    let mut stroke = LiveBlur::new(frame);
    stroke.segment(frame, first, first, width, radius);
    for pair in points.windows(2) {
        stroke.segment(frame, pair[0], pair[1], width, radius);
    }
    *frame = stroke.frame;
}

fn blur(frame: &mut Frame, rect: Rect, radius: u32) {
    let area = frame.bounds().intersect(rect);
    if area.w == 0 || area.h == 0 {
        return;
    }
    let mut tile = frame.crop(area);
    blur_tile(&mut tile, radius);
    for (row, src) in tile.data.chunks_exact(tile.w as usize * 4).enumerate() {
        let at = ((area.y + row as i32) * frame.w + area.x) as usize * 4;
        frame.data[at..at + src.len()].copy_from_slice(src);
    }
}

fn blur_tile(tile: &mut Frame, radius: u32) {
    let mut buffer = vec![0; tile.data.len()];
    let width = tile.w as usize;
    let height = tile.h as usize;
    let radius = (radius as usize).clamp(1, 60);
    for _ in 0..2 {
        blur_axis(&tile.data, &mut buffer, height, width, width * 4, 4, radius);
        blur_axis(&buffer, &mut tile.data, width, height, 4, width * 4, radius);
    }
}

fn blur_axis(
    input: &[u8],
    output: &mut [u8],
    lines: usize,
    len: usize,
    line_stride: usize,
    pixel_stride: usize,
    radius: usize,
) {
    let span = 2 * radius + 1;
    for line in 0..lines {
        let start = line * line_stride;
        let mut sum = [0_usize; 3];
        for i in 0..span {
            let pixel = start + i.saturating_sub(radius).min(len - 1) * pixel_stride;
            for c in 0..3 {
                sum[c] += input[pixel + c] as usize;
            }
        }
        for index in 0..len {
            let pixel = start + index * pixel_stride;
            for c in 0..3 {
                output[pixel + c] = (sum[c] / span) as u8;
            }
            output[pixel + 3] = 255;
            let left = start + index.saturating_sub(radius) * pixel_stride;
            let right = start + (index + radius + 1).min(len - 1) * pixel_stride;
            for c in 0..3 {
                sum[c] = sum[c] + input[right + c] as usize - input[left + c] as usize;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_shades_leave_an_exact_hole_on_a_negative_origin_desktop() {
        let desk = Rect::new(-1440, -180, 4000, 1440);
        let region = Rect::new(-900, 0, 600, 450);
        let shades = recording_shades(desk, region);
        let area = |r: Rect| r.w * r.h;
        assert_eq!(
            shades.into_iter().map(area).sum::<i32>(),
            area(desk) - area(region)
        );
        for (i, shade) in shades.into_iter().enumerate() {
            assert_eq!(area(shade.intersect(region)), 0);
            assert_eq!(shade.intersect(desk), shade);
            for other in &shades[..i] {
                assert_eq!(area(shade.intersect(*other)), 0);
            }
        }
    }

    #[test]
    fn recorder_controls_never_place_a_stop_button_in_the_recorded_region() {
        let work = Rect::new(0, 0, 1024, 720);
        let tall_crop = Rect::new(0, 0, 700, 720);
        let bar = recording_bar(tall_crop, work, (238, 51), 8).unwrap();
        assert!(bar.x >= tall_crop.right());
        assert_eq!(work.intersect(bar), bar);
        assert_eq!(recording_bar(work, work, (238, 51), 8), None);
    }
    #[test]
    fn move_and_resize_stay_within_capture_bounds() {
        let bounds = Rect::new(-200, 30, 400, 270);
        let crop = Rect::new(-100, 100, 80, 60);
        let moved = adjust_region(crop, RegionHandle::Move, 999, -999, bounds);
        assert_eq!(moved, Rect::new(120, 30, 80, 60));
        let resized = adjust_region(
            crop,
            RegionHandle::Corner {
                left: true,
                top: false,
            },
            90,
            90,
            bounds,
        );
        assert_eq!(resized, Rect::new(-36, 100, 16, 150));
    }

    #[test]
    fn rectangle_remains_editable_through_brush_strokes_until_the_next_object() {
        let rect = Rect::new(8, 10, 30, 20);
        let newer = Rect::new(14, 16, 9, 12);
        let mut marks = vec![Mark::Box(rect, COLORS[0], 3)];
        marks.push(Mark::Pen(vec![], COLORS[1], 3));
        marks.push(Mark::BlurBrush(vec![], 12, 8));
        assert_eq!(
            latest_editable_mark(&marks),
            Some((0, MarkGeometry::Area(rect)))
        );
        marks[0].set_rectangle(newer);
        assert_eq!(
            latest_editable_mark(&marks),
            Some((0, MarkGeometry::Area(newer)))
        );
        marks.push(Mark::Blur(rect, 5));
        assert_eq!(
            latest_editable_mark(&marks),
            Some((3, MarkGeometry::Area(rect)))
        );
        marks.push(Mark::Mask(newer));
        assert_eq!(
            latest_editable_mark(&marks),
            Some((4, MarkGeometry::Area(newer)))
        );
        marks.push(Mark::Text(Point::default(), "test".into(), COLORS[2]));
        assert_eq!(latest_editable_mark(&marks), None);
        marks.pop();
        assert_eq!(
            latest_editable_mark(&marks),
            Some((4, MarkGeometry::Area(newer)))
        );
    }

    #[test]
    fn straight_marks_move_as_a_unit_or_by_one_endpoint_across_a_highlight() {
        let a = Point::new(10, 10);
        let b = Point::new(70, 10);
        let marks = [
            Mark::Line(a, b, COLORS[0], 3),
            Mark::Highlight(vec![Point::new(24, 44)], COLORS[1], 16),
        ];
        let (index, line) = latest_editable_mark(&marks).unwrap();
        assert_eq!(index, 0);
        assert_eq!(line.hit(Point::new(40, 12), 5), Some(MarkHandle::Move));
        assert_eq!(line.hit(Point::new(40, 30), 5), None);
        let bounds = Rect::new(0, 0, 100, 100);
        assert_eq!(
            line.adjusted(MarkHandle::Move, 100, -90, bounds),
            MarkGeometry::Segment(Point::new(39, 0), Point::new(99, 0))
        );
        let handle = line.hit(b, 5).unwrap();
        assert_eq!(
            line.adjusted(handle, -40, 15, bounds),
            MarkGeometry::Segment(a, Point::new(30, 25))
        );
    }

    #[test]
    fn snaps_round_shapes_and_segments_in_any_drag_direction() {
        let origin = Point::new(50, 50);
        assert_eq!(
            square_between(origin, Point::new(10, 80)),
            Rect::new(20, 50, 30, 30)
        );
        assert_eq!(
            snapped_segment(origin, Point::new(10, 45)),
            Point::new(10, 50)
        );
        assert_eq!(
            snapped_segment(origin, Point::new(56, 20)),
            Point::new(50, 20)
        );
        assert_eq!(
            snapped_segment(origin, Point::new(10, 80)),
            Point::new(20, 80)
        );
    }

    #[test]
    fn ellipse_preserves_its_interior_and_highlighter_blends_over_the_image() {
        let mut frame = Frame::new(80, 60);
        frame.data.fill(255);
        let pixel = |frame: &Frame, x: usize, y: usize| {
            let at = (y * 80 + x) * 4;
            <[u8; 4]>::try_from(&frame.data[at..at + 4]).unwrap()
        };
        paint_mark(
            &mut frame,
            &Mark::Ellipse(Rect::new(20, 10, 40, 30), (255, 0, 0), 4),
        );
        assert_eq!(pixel(&frame, 40, 25), [255, 255, 255, 255]);
        assert_eq!(pixel(&frame, 40, 10), [0, 0, 255, 255]);
        paint_mark(
            &mut frame,
            &Mark::Highlight(
                vec![Point::new(10, 50), Point::new(65, 50)],
                (255, 255, 0),
                8,
            ),
        );
        assert_eq!(pixel(&frame, 40, 50), [150, 255, 255, 255]);
        assert_eq!(pixel(&frame, 40, 58), [255, 255, 255, 255]);
    }

    #[test]
    fn rectangle_edge_moves_corners_resize_and_interior_can_start_a_new_mark() {
        let rect = Rect::new(10, 10, 40, 30);
        let bounds = Rect::new(0, 0, 80, 80);
        assert!(rectangle_handle(rect, Point::new(30, 25), 5).is_none());
        let edge = rectangle_handle(rect, Point::new(30, 10), 5).unwrap();
        assert_eq!(
            adjust_rectangle(rect, edge, 100, 10, bounds, 2),
            Rect::new(40, 20, 40, 30)
        );
        let corner = rectangle_handle(rect, Point::new(50, 40), 5).unwrap();
        assert_eq!(
            adjust_rectangle(rect, corner, -80, -80, bounds, 2),
            Rect::new(10, 10, 2, 2)
        );
    }

    #[test]
    fn mask_outside_the_crop_does_not_change_pixels() {
        let mut frame = Frame::new(80, 40);
        let original = frame.data.clone();
        paint_mark(&mut frame, &Mark::Mask(Rect::new(240, 32, 20, 20)));
        assert_eq!(frame.data, original);
    }

    #[test]
    fn live_blur_changes_first_segment_and_does_not_stack_on_overlap() {
        let mut source = Frame::new(350, 60);
        for (i, p) in source.data.chunks_exact_mut(4).enumerate() {
            p[..3].fill(if i % 2 == 0 { 0 } else { 255 });
        }
        let start = Point::new(5, 30);
        let end = Point::new(331, 31);
        let mut live = LiveBlur::new(&source);
        live.segment(&source, start, start, 14, 8);
        assert_ne!(live.frame.data, source.data);
        live.segment(&source, start, end, 14, 8);
        let before = live.frame.data.clone();
        live.segment(&source, start, end, 14, 8);
        assert_eq!(live.frame.data, before);
        assert_eq!(&live.frame.data[..350 * 4], &source.data[..350 * 4]);
    }

    #[test]
    fn editor_toolbar_uses_room_below_then_above_then_inside_the_screen() {
        let screen = Rect::new(-1440, 0, 1440, 900);
        let size = (630, 94);
        let selected = Rect::new(-1100, 120, 700, 400);
        assert_eq!(
            placed_toolbar(Some(selected), screen, size, 13, None).y,
            533
        );
        let near_bottom = Rect::new(-1100, 450, 700, 440);
        assert_eq!(
            placed_toolbar(Some(near_bottom), screen, size, 13, None).y,
            343
        );
        let full = placed_toolbar(Some(screen), screen, size, 13, None);
        assert_eq!(full, Rect::new(-1035, 793, 630, 94));
        assert_eq!(
            placed_toolbar(Some(screen), screen, size, 13, Some(Point::new(100, -100))),
            Rect::new(-630, 0, 630, 94)
        );
    }

    #[test]
    fn blur_brush_only_changes_pixels_under_the_stroke() {
        let mut frame = Frame::new(31, 31);
        let center = (15 * 31 + 15) * 4;
        let outside = (15 * 31 + 2) * 4;
        frame.data[center] = 255;
        frame.data[outside] = 170;
        paint_mark(
            &mut frame,
            &Mark::BlurBrush(vec![Point::new(14, 15), Point::new(17, 15)], 6, 5),
        );
        assert!(frame.data[center] < 40);
        assert_eq!(frame.data[outside], 170);
        assert!(frame.data.chunks_exact(4).all(|p| p[3] == 255));
        assert_eq!(parse_color("#AE351E"), Some((174, 53, 30)));
        assert_eq!(parse_color("#f3"), None);
    }

    #[test]
    fn negative_desktop_origin_and_reverse_drag() {
        let bounds = Rect::new(-1920, -180, 4480, 1620);
        let selection = Rect::between(Point::new(100, 300), Point::new(-120, 10));
        assert_eq!(
            bounds.intersect(selection).offset(-bounds.x, -bounds.y),
            Rect::new(1800, 190, 220, 290)
        );
    }
    #[test]
    fn blur_preserves_alpha_and_pixels_outside_its_bounds() {
        let mut frame = Frame::new(12, 12);
        frame.data[4 * (5 * 12 + 5)..4 * (5 * 12 + 5) + 4].copy_from_slice(&[240, 240, 240, 255]);
        let outside = 4 * (5 * 12 + 3);
        frame.data[outside] = 100;
        paint_mark(&mut frame, &Mark::Blur(Rect::new(4, 4, 4, 4), 2));
        assert_eq!(frame.data[outside], 100);
        assert!(frame.data[4 * (5 * 12 + 5)] < 240);
        assert!(frame.data.chunks_exact(4).all(|p| p[3] == 255));
    }
}
