use crate::capture::{Color, Frame, Point, Rect};

pub const WIDTH: i32 = 420;
pub const HEIGHT: i32 = 386;
pub const PLANE: Rect = Rect {
    x: 22,
    y: 62,
    w: 376,
    h: 202,
};
pub const HUE: Rect = Rect {
    x: 22,
    y: 282,
    w: 376,
    h: 20,
};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Surface {
    Plane,
    Hue,
}

#[derive(Clone, Copy)]
pub struct Picker {
    hue: f64,
    saturation: f64,
    value: f64,
}

impl Picker {
    pub fn from_rgb((r, g, b): Color) -> Self {
        let [r, g, b] = [r, g, b].map(|channel| f64::from(channel) / 255.);
        let max = r.max(g).max(b);
        let delta = max - r.min(g).min(b);
        let hue = if delta == 0. {
            0.
        } else if max == r {
            (g - b) / delta
        } else if max == g {
            (b - r) / delta + 2.
        } else {
            (r - g) / delta + 4.
        };
        Self {
            hue: hue.rem_euclid(6.) / 6.,
            saturation: if max == 0. { 0. } else { delta / max },
            value: max,
        }
    }

    pub fn color(&self) -> Color {
        rgb(self.hue, self.saturation, self.value)
    }

    pub fn hex(&self) -> String {
        let (r, g, b) = self.color();
        format!("#{r:02X}{g:02X}{b:02X}")
    }

    pub fn set_rgb(&mut self, color: Color) {
        let next = Self::from_rgb(color);
        *self = Self {
            hue: if next.saturation == 0. {
                self.hue
            } else {
                next.hue
            },
            ..next
        };
    }

    pub fn hue(&self) -> f64 {
        self.hue
    }

    pub fn pick(&mut self, surface: Surface, rect: Rect, point: Point) {
        let x = ratio(point.x - rect.x, rect.w);
        match surface {
            Surface::Plane => {
                self.saturation = x;
                self.value = 1. - ratio(point.y - rect.y, rect.h);
            }
            Surface::Hue => self.hue = x,
        }
    }

    pub fn cursor(&self, surface: Surface, r: Rect) -> Point {
        let (x, y) = match surface {
            Surface::Plane => (self.saturation, 1. - self.value),
            Surface::Hue => (self.hue, 0.5),
        };
        Point::new(
            r.x + (x * f64::from(r.w - 1)).round() as i32,
            r.y + (y * f64::from(r.h - 1)).round() as i32,
        )
    }

    pub fn plane(&self) -> Frame {
        gradient(PLANE.w, PLANE.h, |x, y| rgb(self.hue, x, 1. - y))
    }
}

pub fn hue_strip() -> Frame {
    gradient(HUE.w, 1, |x, _| rgb(x, 1., 1.))
}

fn ratio(coord: i32, length: i32) -> f64 {
    let last = (length - 1).max(1);
    f64::from(coord.clamp(0, last)) / f64::from(last)
}

fn gradient(w: i32, h: i32, color: impl Fn(f64, f64) -> Color) -> Frame {
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        let y = ratio(y, h);
        for x in 0..w {
            let (r, g, b) = color(ratio(x, w), y);
            data.extend_from_slice(&[b, g, r, 255]);
        }
    }
    Frame { w, h, data }
}

fn rgb(hue: f64, saturation: f64, value: f64) -> Color {
    let h = hue.rem_euclid(1.) * 6.;
    let c = value * saturation;
    let x = c * (1. - ((h % 2.) - 1.).abs());
    let m = value - c;
    let levels = match h as u8 {
        0 => [c, x, 0.],
        1 => [x, c, 0.],
        2 => [0., c, x],
        3 => [0., x, c],
        4 => [x, 0., c],
        _ => [c, 0., x],
    };
    let [r, g, b] = levels.map(|v| ((v + m) * 255.).round() as u8);
    (r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_rgb_round_trip() {
        for r in (0..=255).step_by(7) {
            for g in (0..=255).step_by(13) {
                for b in (0..=255).step_by(17) {
                    assert_eq!(Picker::from_rgb((r, g, b)).color(), (r, g, b));
                }
            }
        }
        let mut picker = Picker::from_rgb((0, 0, 255));
        picker.set_rgb((255, 255, 255));
        picker.pick(
            Surface::Plane,
            PLANE,
            Point::new(PLANE.right() - 1, PLANE.y),
        );
        assert_eq!(picker.color(), (0, 0, 255));
    }

    #[test]
    fn hue_and_extremes_are_clickable() {
        let mut picker = Picker::from_rgb((0, 255, 255));
        picker.pick(Surface::Hue, HUE, Point::new(HUE.right() + 200, HUE.y));
        picker.pick(
            Surface::Plane,
            PLANE,
            Point::new(PLANE.right() - 1, PLANE.y),
        );
        assert_eq!(picker.color(), (255, 0, 0));
        picker.pick(Surface::Plane, PLANE, Point::new(PLANE.x, PLANE.y));
        assert_eq!(picker.color(), (255, 255, 255));
        picker.pick(Surface::Plane, PLANE, Point::new(PLANE.x, PLANE.bottom()));
        assert_eq!(picker.color(), (0, 0, 0));
    }
}
