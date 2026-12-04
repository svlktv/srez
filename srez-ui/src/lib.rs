use ab_glyph::{Font, FontRef, PxScale, ScaleFont, VariableFont, point};
use std::sync::OnceLock;
use tiny_skia::{Color, FillRule, Paint, PathBuilder, Pixmap, PixmapPaint, Stroke, Transform};

pub type Rgb = (u8, u8, u8);
pub const PAPER: Rgb = (248, 245, 239);
pub const INK: Rgb = (35, 29, 26);
pub const MUTED: Rgb = (107, 96, 89);
pub const RULE: Rgb = (223, 215, 205);
pub const FIELD: Rgb = (253, 250, 246);
pub const WASH: Rgb = (240, 234, 225);
pub const ACCENT: Rgb = (174, 53, 30);
pub const ACCENT_HOVER: Rgb = (145, 39, 20);
pub const WHITE: Rgb = (255, 251, 245);

#[derive(Clone, Copy)]
pub struct Area(pub i32, pub i32, pub i32, pub i32);
impl Area {
    pub fn contains(self, x: i32, y: i32) -> bool {
        (self.0..self.0 + self.2).contains(&x) && (self.1..self.1 + self.3).contains(&y)
    }
}
#[derive(Clone, Copy)]
pub enum Weight {
    Regular,
    Medium,
    Demi,
}

fn font(weight: Weight) -> &'static FontRef<'static> {
    static REGULAR: OnceLock<FontRef<'static>> = OnceLock::new();
    static MEDIUM: OnceLock<FontRef<'static>> = OnceLock::new();
    static DEMI: OnceLock<FontRef<'static>> = OnceLock::new();
    let (slot, weight) = match weight {
        Weight::Regular => (&REGULAR, 400.0),
        Weight::Medium => (&MEDIUM, 500.0),
        Weight::Demi => (&DEMI, 600.0),
    };
    slot.get_or_init(|| {
        let mut face =
            FontRef::try_from_slice(include_bytes!("../assets/fonts/GolosText-Variable.ttf"))
                .expect("bundled Golos Text is a valid font");
        face.set_variation(b"wght", weight);
        face
    })
}
pub struct Canvas {
    image: Pixmap,
    sx: f32,
    sy: f32,
    matrix: Transform,
}
#[derive(Clone, Copy)]
pub enum Align {
    Left,
    Center,
}

fn rgb((r, g, b): Rgb) -> Color {
    Color::from_rgba8(r, g, b, 255)
}
fn paint(color: Rgb) -> Paint<'static> {
    let mut out = Paint::default();
    out.set_color(rgb(color));
    out
}

impl Canvas {
    pub fn new(width: u32, height: u32, logical_width: i32, logical_height: i32) -> Option<Self> {
        Self::with_background(width, height, logical_width, logical_height, PAPER)
    }

    pub fn with_background(
        width: u32,
        height: u32,
        logical_width: i32,
        logical_height: i32,
        background: Rgb,
    ) -> Option<Self> {
        let sx = width as f32 / logical_width as f32;
        let sy = height as f32 / logical_height as f32;
        let mut image = Pixmap::new(width, height)?;
        image.fill(rgb(background));
        Some(Self {
            image,
            sx,
            sy,
            matrix: Transform::from_scale(sx, sy),
        })
    }

    pub fn finish(self) -> Pixmap {
        self.image
    }

    pub fn picture(&mut self, area: Area, artwork: &Pixmap) {
        let layer = PixmapPaint {
            quality: tiny_skia::FilterQuality::Bicubic,
            ..PixmapPaint::default()
        };
        let matrix = Transform::from_scale(
            area.2 as f32 / artwork.width() as f32,
            area.3 as f32 / artwork.height() as f32,
        )
        .post_translate(area.0 as f32, area.1 as f32)
        .post_concat(self.matrix);
        self.image
            .draw_pixmap(0, 0, artwork.as_ref(), &layer, matrix, None);
    }

    pub fn rounded(&mut self, area: Area, radius: f32, fill: Rgb, edge: Option<Rgb>) {
        let Area(x, y, w, h) = area;
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let r = radius.min(w / 2.).min(h / 2.);
        let k = r * 0.5522848;
        let mut path = PathBuilder::new();
        path.move_to(x + r, y);
        path.line_to(x + w - r, y);
        path.cubic_to(x + w - r + k, y, x + w, y + r - k, x + w, y + r);
        path.line_to(x + w, y + h - r);
        path.cubic_to(x + w, y + h - r + k, x + w - r + k, y + h, x + w - r, y + h);
        path.line_to(x + r, y + h);
        path.cubic_to(x + r - k, y + h, x, y + h - r + k, x, y + h - r);
        path.line_to(x, y + r);
        path.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
        path.close();
        let path = path.finish().expect("rounded rectangle");
        self.image
            .fill_path(&path, &paint(fill), FillRule::Winding, self.matrix, None);
        if let Some(edge) = edge {
            self.image.stroke_path(
                &path,
                &paint(edge),
                &Stroke {
                    width: 0.85,
                    ..Stroke::default()
                },
                self.matrix,
                None,
            );
        }
    }
    pub fn line(&mut self, points: &[(f32, f32)], color: Rgb, width: f32) {
        let mut path = PathBuilder::new();
        let (x, y) = points[0];
        path.move_to(x, y);
        for &(x, y) in &points[1..] {
            path.line_to(x, y);
        }
        let Some(path) = path.finish() else { return };
        let stroke = Stroke {
            width,
            line_cap: tiny_skia::LineCap::Round,
            line_join: tiny_skia::LineJoin::Round,
            ..Stroke::default()
        };
        self.image
            .stroke_path(&path, &paint(color), &stroke, self.matrix, None);
    }

    pub fn shorten_path(&self, value: &str, limit: f32, font_size: f32) -> String {
        let face = font(Weight::Regular).as_scaled(PxScale::from(font_size * self.sy));
        if measure(&face, value) <= limit * self.sx {
            return value.to_owned();
        }
        let chars: Vec<char> = value.chars().collect();
        let leading = chars.len().min(3);
        let left: String = chars[..leading].iter().collect();
        for begin in leading..=chars.len() {
            let tail: String = chars[begin..].iter().collect();
            let candidate = format!("{left}…{tail}");
            if measure(&face, &candidate) <= limit * self.sx {
                return candidate;
            }
        }
        "…".into()
    }
    pub fn paragraph(&mut self, area: Area, words: &str, size: f32, color: Rgb) {
        let face = font(Weight::Regular).as_scaled(PxScale::from(size * self.sy));
        let max = area.2 as f32 * self.sx;
        let line_height = (size * 1.52).round() as i32;
        let mut current = String::new();
        let mut y = area.1;
        for word in words.split_whitespace() {
            let joined = if current.is_empty() {
                word.to_owned()
            } else {
                format!("{current} {word}")
            };
            if !current.is_empty() && measure(&face, &joined) > max {
                if y + line_height > area.1 + area.3 {
                    return;
                }
                self.text(
                    Area(area.0, y, area.2, line_height),
                    &current,
                    size,
                    Weight::Regular,
                    color,
                    Align::Left,
                );
                y += line_height;
                current = word.to_owned();
            } else {
                current = joined;
            }
        }
        if !current.is_empty() && y + line_height <= area.1 + area.3 {
            self.text(
                Area(area.0, y, area.2, line_height),
                &current,
                size,
                Weight::Regular,
                color,
                Align::Left,
            );
        }
    }
    pub fn text(
        &mut self,
        area: Area,
        value: &str,
        size: f32,
        weight: Weight,
        color: Rgb,
        align: Align,
    ) {
        let scale = PxScale::from(size * self.sy);
        let font = font(weight);
        let face = font.as_scaled(scale);
        let (x, y, w, h) = (
            area.0 as f32 * self.sx,
            area.1 as f32 * self.sy,
            area.2 as f32 * self.sx,
            area.3 as f32 * self.sy,
        );
        let avail = w;
        let cut = ellipsis(&face, value, avail);
        let mut x = match align {
            Align::Left => x,
            Align::Center => x + (w - measure(&face, &cut)) / 2.,
        };
        let baseline = (y + (h - (face.ascent() - face.descent())) / 2. + face.ascent()).round();
        let stride = self.image.width() as usize;
        let height = self.image.height() as i32;
        let data = self.image.data_mut();
        let mut prior = None;
        for ch in cut.chars() {
            let id = face.glyph_id(ch);
            if let Some(previous) = prior {
                x += face.kern(previous, id);
            }
            if let Some(glyph) =
                font.outline_glyph(id.with_scale_and_position(scale, point(x, baseline)))
            {
                let clip = glyph.px_bounds();
                glyph.draw(|gx, gy, coverage| {
                    let py = clip.min.y as i32 + gy as i32;
                    let px = clip.min.x as i32 + gx as i32;
                    if px >= 0 && py >= 0 && px < stride as i32 && py < height {
                        let offset = (py as usize * stride + px as usize) * 4;
                        let alpha = (coverage * 255.).round() as u16;
                        for (i, c) in [color.0, color.1, color.2].iter().enumerate() {
                            data[offset + i] = ((u16::from(data[offset + i]) * (255 - alpha)
                                + u16::from(*c) * alpha
                                + 127)
                                / 255) as u8;
                        }
                    }
                });
            }
            x += face.h_advance(id);
            prior = Some(id);
        }
    }
}

fn measure<F: Font>(face: &impl ScaleFont<F>, text: &str) -> f32 {
    let mut width = 0.;
    let mut prior = None;
    for ch in text.chars() {
        let id = face.glyph_id(ch);
        if let Some(prev) = prior {
            width += face.kern(prev, id);
        }
        width += face.h_advance(id);
        prior = Some(id);
    }
    width
}

fn ellipsis<F: Font>(face: &impl ScaleFont<F>, value: &str, limit: f32) -> String {
    if measure(face, value) <= limit {
        return value.to_owned();
    }
    let mut out = String::new();
    for ch in value.chars() {
        out.push(ch);
        let test = format!("{out}…");
        if measure(face, &test) > limit {
            out.pop();
            break;
        }
    }
    if measure(face, "…") <= limit {
        out.push('…');
    }
    out
}
