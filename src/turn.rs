//! One page of a window turns into another. The pages are whole pictures here: mixed shape by shape, both of them
//! would show through each other.
//!
//! Everything depends on one number, how deep the window is: 0 on the upper page and 1 on the one that opened from
//! it. So the way back is the same way, and it can begin in the middle of the way there.

use crate::anim::Tween;
use crate::gfx::{Canvas, Color, Rect};

type Pixel = [u8; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// The old page goes out, the new one comes in with a short move.
    Slide,
    /// The new page lies down over the old one from the side.
    Push,
    /// The new page grows out of the button that opens it.
    Grow,
    /// The new page comes closer.
    Depth,
    /// One melts into the other in its place.
    Melt,
}

impl Way {
    pub fn ms(self) -> f32 {
        match self {
            Self::Slide | Self::Depth => 300.0,
            Self::Push | Self::Grow => 380.0,
            Self::Melt => 220.0,
        }
    }
}

/// Where things are on the canvas. Both pages stand on its bottom edge.
#[derive(Clone, Copy)]
pub struct Place {
    /// The color under the pages.
    pub ground: Color,
    /// Goes along the edge of a page over another one: in the dark a shadow is not enough.
    pub line: Color,
    /// The part that the window shows now, from the bottom up.
    pub height: f32,
    /// How tall the deeper page is.
    pub deeper: f32,
    /// A strip at the bottom that both pages have. It stays in its place.
    pub footer: f32,
    /// The button that opens the deeper page.
    pub opener: Rect,
}

pub struct Turn {
    way: Way,
    deep: Tween,
    /// The page that leaves.
    old: Vec<Pixel>,
}

impl Turn {
    /// `old` is what the canvas shows before the turn.
    pub fn new(way: Way, deeper: bool, old: &Canvas) -> Self {
        let mut deep = Tween::at(!deeper as u8 as f32);
        deep.glide(deeper as u8 as f32, way.ms());
        Self { way, deep, old: copy(old) }
    }

    /// Turns around halfway without a jump. The page that was coming leaves now, `old` is its picture.
    pub fn reverse(&mut self, old: &Canvas) {
        self.deep.glide(1.0 - self.deep.target(), self.way.ms());
        self.old = copy(old);
    }

    pub fn running(&self) -> bool {
        self.deep.running()
    }

    pub fn ms(&self) -> f32 {
        self.way.ms()
    }

    /// The canvas has the new page, this makes a frame of the turn out of it.
    pub fn over(&self, canvas: &mut Canvas, place: &Place) {
        if self.running() && self.old.len() == canvas.pixels().len() / 4 {
            let new = copy(canvas);
            let deeper = self.deep.target() == 1.0;
            let (upper, deep) = if deeper { (&self.old, &new) } else { (&new, &self.old) };
            frame(canvas, self.way, self.deep.value(), [upper, deep], place);
        }
    }
}

fn copy(canvas: &Canvas) -> Vec<Pixel> {
    canvas.pixels().as_chunks().0.to_vec()
}

/// A frame of a turn, `d` from the upper page to the deeper one.
pub fn frame(canvas: &mut Canvas, way: Way, d: f32, [upper, deep]: [&[Pixel]; 2], place: &Place) {
    let (width, height, scale) = (canvas.width as usize, canvas.height as usize, canvas.scale);
    let px = |v: f32| (v * scale).round() as i32;
    let ground = canvas_color(place.ground);
    let top = (height as i32 - px(place.height)).max(0) as usize;
    let foot = height - px(place.footer).max(0) as usize;
    // The old page is gone when the new one starts to be seen, on the way back too: never two texts in one place.
    let (gone, come) = (share(1.0 - d / 0.34), share((d - 0.32) / 0.68));
    let Color(r, g, b, seam) = place.line;
    let line = canvas_color(Color(r, g, b, 1.0));
    let hair = scale.round().max(1.0);
    let out = canvas.bytes().as_chunks_mut::<4>().0;
    // The corners of a growing page stay round to the very end: there they are the corners of the window.
    if d <= 0.0 || d >= 1.0 {
        return out.copy_from_slice(if d <= 0.0 { upper } else { deep });
    }
    let rows = out.chunks_exact_mut(width).enumerate().skip(top);
    let row = |page: &'_ [Pixel], y: usize| -> std::ops::Range<usize> {
        debug_assert!(page.len() >= (y + 1) * width);
        y * width..(y + 1) * width
    };
    let through = |ground: Pixel, a: Pixel, b: Pixel| mix(mix(ground, a, gone), b, come);
    // The strip itself is the same on both pages, only what is written on it goes. Nothing is written at its end.
    let under = |y: usize| if y < foot { ground } else { upper[(y + 1) * width - 1] };

    match way {
        Way::Melt => {
            for (y, strip) in rows {
                let (a, b) = (&upper[row(upper, y)], &deep[row(deep, y)]);
                for (x, pixel) in strip.iter_mut().enumerate() {
                    *pixel = mix(a[x], b[x], share(d));
                }
            }
        }
        Way::Slide => {
            let (left, right) = (px(24.0 * d), px(40.0 * (1.0 - d)));
            for (y, strip) in rows {
                let (a, b) = (&upper[row(upper, y)], &deep[row(deep, y)]);
                let (left, right) = if y < foot { (left, right) } else { (0, 0) };
                for (x, pixel) in strip.iter_mut().enumerate() {
                    let at = |page: &[Pixel], x: i32| page.get(x as usize).copied().unwrap_or(ground);
                    *pixel = through(under(y), at(a, x as i32 + left), at(b, x as i32 - right));
                }
            }
        }
        Way::Push => {
            let edge = px(width as f32 / scale * (1.0 - d));
            let (left, soft) = (px(width as f32 / scale * 0.25 * d), 24.0 * scale);
            let (dim, dark) = (share(0.45 * d), 0.2 * (d * 8.0).min(1.0));
            for (y, strip) in rows {
                let (a, b) = (&upper[row(upper, y)], &deep[row(deep, y)]);
                for (x, pixel) in strip.iter_mut().enumerate() {
                    let at = x as i32;
                    *pixel = if y >= foot {
                        through(under(y), a[x], b[x])
                    } else if at >= edge {
                        let on = if at < edge + hair as i32 { share(seam) } else { 0 };
                        mix(b[(at - edge) as usize], line, on)
                    } else {
                        let below = a.get((at + left) as usize).copied().unwrap_or(ground);
                        let near = (1.0 - (edge - at) as f32 / soft).max(0.0);
                        shade(mix(below, ground, dim), dark * near * near)
                    };
                }
            }
        }
        Way::Grow => {
            let between = |a: f32, b: f32| (a + (b - a) * d) * scale;
            let (o, tall) = (place.opener, height as f32 / scale);
            let [x0, x1] = [between(o.x, 0.0), between(o.x + o.w, width as f32 / scale)];
            let [y0, y1] = [between(o.y, tall - place.deeper), between(o.y + o.h, tall)];
            let radius = between(o.h.min(o.w).min(34.0) / 2.0, 8.0);
            let (mid, half) = (((x0 + x1) / 2.0, (y0 + y1) / 2.0), ((x1 - x0) / 2.0, (y1 - y0) / 2.0));
            let soft = 28.0 * scale;
            // The shadow comes with the first steps and goes with the last ones.
            let dark = 0.22 * (d * 6.0).min(1.0) * ((1.0 - d) * 6.0).min(1.0);
            let (dim, own, seen) = (share(0.6 * d), share(1.0 - d / 0.25), share((d - 0.05) / 0.35));
            for (y, strip) in rows {
                let (a, b) = (&upper[row(upper, y)], &deep[row(deep, y)]);
                let down = (y as f32 + 0.5 - mid.1).abs() - half.1 + radius;
                for (x, pixel) in strip.iter_mut().enumerate() {
                    let side = (x as f32 + 0.5 - mid.0).abs() - half.0 + radius;
                    // How far the pixel is from the edge, less than zero inside.
                    let far = if side > 0.0 && down > 0.0 { side.hypot(down) } else { side.max(down) } - radius;
                    let cover = share(0.5 - far);
                    let near = (1.0 - far.max(0.0) / soft).max(0.0);
                    let inside = if cover > 0 { mix(mix(ground, a[x], own), b[x], seen) } else { ground };
                    let rim = seam * (far + hair + 0.5).clamp(0.0, 1.0) * (d * 6.0).min(1.0);
                    let inside = mix(inside, line, share(rim));
                    *pixel = if cover == 256 {
                        inside
                    } else {
                        mix(shade(mix(a[x], ground, dim), dark * near * near), inside, cover)
                    };
                }
            }
        }
        Way::Depth => {
            let middle = (width as f32 / 2.0, (top + foot) as f32 / 2.0);
            // Only one of the pages is seen at a time.
            let (page, seen, size) =
                if gone > 0 { (upper, gone, 1.0 + 0.07 * d) } else { (deep, come, 0.92 + 0.08 * d) };
            let near = |v: usize, middle: f32| {
                let v = (v as f32 + 0.5 - middle) / size + middle - 0.5;
                (v.floor() as i32, share(v - v.floor()))
            };
            let columns: Vec<_> = (0..width).map(|x| near(x, middle.0)).collect();
            for (y, strip) in rows {
                if y >= foot {
                    for (x, pixel) in strip.iter_mut().enumerate() {
                        *pixel = through(under(y), upper[y * width + x], deep[y * width + x]);
                    }
                    continue;
                }
                let (first, lower) = near(y, middle.1);
                let line = |y: i32| if (0..foot as i32).contains(&y) { &page[row(page, y as usize)] } else { &[] };
                let (above, below) = (line(first), line(first + 1));
                for (pixel, &(left, right)) in strip.iter_mut().zip(&columns) {
                    let at = |line: &[Pixel], x: i32| line.get(x as usize).copied().unwrap_or(ground);
                    let between = |line: &[Pixel]| mix(at(line, left), at(line, left + 1), right);
                    *pixel = mix(ground, mix(between(above), between(below), lower), seen);
                }
            }
        }
    }
}

/// A color as `Canvas::paint` lays it.
fn canvas_color(Color(r, g, b, a): Color) -> Pixel {
    [b * a, g * a, r * a, a].map(|v| (v * 255.0 + 0.5) as u8)
}

/// Parts of 256: whole numbers are several times faster here.
fn share(v: f32) -> u32 {
    (v.clamp(0.0, 1.0) * 256.0 + 0.5) as u32
}

fn mix(a: Pixel, b: Pixel, part: u32) -> Pixel {
    match part {
        0 => a,
        256 => b,
        _ => std::array::from_fn(|i| ((a[i] as u32 * (256 - part) + b[i] as u32 * part + 128) >> 8) as u8),
    }
}

/// Lays black over a pixel.
fn shade(pixel: Pixel, dark: f32) -> Pixel {
    if dark <= 0.0 { pixel } else { mix(pixel, [0, 0, 0, 255], share(dark)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Gfx;

    const WAYS: [Way; 5] = [Way::Slide, Way::Push, Way::Grow, Way::Depth, Way::Melt];

    fn turned(way: Way, d: f32, pages: [&[Pixel]; 2]) -> Vec<Pixel> {
        let mut c = Canvas::new(&Gfx::new("en").unwrap(), 40, 30, 1.0).unwrap();
        let opener = Rect::new(30.0, 22.0, 6.0, 6.0);
        let ground = Color(0.0, 0.0, 0.0, 0.0);
        frame(&mut c, way, d, pages, &Place { ground, line: ground, height: 30.0, deeper: 30.0, footer: 8.0, opener });
        copy(&c)
    }

    #[test]
    fn a_turn_begins_and_ends_with_a_page() {
        let page = |k: usize| (0..1200).map(|i| [(i * k % 251) as u8, (i % 7) as u8, 9, 255]).collect::<Vec<_>>();
        let (upper, deep) = (page(3), page(5));
        for way in WAYS {
            assert!(turned(way, 0.0, [&upper, &deep]) == upper, "{way:?} begins");
            assert!(turned(way, 1.0, [&upper, &deep]) == deep, "{way:?} ends");
        }
    }

    #[test]
    fn a_footer_stays() {
        // A column of the footer that both pages have.
        let page = |x: usize| {
            (0..1200).map(|i| if i % 40 == x && i / 40 >= 22 { [255; 4] } else { [0; 4] }).collect::<Vec<_>>()
        };
        for way in [Way::Slide, Way::Push, Way::Depth, Way::Melt] {
            for d in [0.1, 0.33, 0.7] {
                let out = turned(way, d, [&page(33), &page(33)]);
                assert!((0..40).all(|x| x == 33 || out[25 * 40 + x] == [0; 4]), "{way:?} moves the footer");
                let strip = vec![[7, 7, 7, 200]; 1200];
                assert_eq!(turned(way, d, [&strip, &strip])[25 * 40 + 9], [7, 7, 7, 200], "{way:?} blinks");
            }
        }
    }
}
