//! One page of a window turns into another. The pages are whole pictures here: mixed shape by shape, both of them
//! would show through each other.
//!
//! Everything depends on one number, how deep the window is: 0 on the upper page and 1 on the one that opened from
//! it. So the way back is the same way, and it can begin in the middle of the way there.

use crate::anim::Tween;
use crate::gfx::{Canvas, Color};

type Pixel = [u8; 4];

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// The old page goes out, the new one comes in with a short move.
    Slide,
    /// One melts into the other in its place.
    Melt,
}

impl Way {
    pub const fn ms(self) -> f32 {
        match self {
            Self::Slide => 300.0,
            Self::Melt => 220.0,
        }
    }
}

/// Where things are on the canvas.
#[derive(Clone, Copy)]
pub struct Place {
    /// The color under the pages.
    pub ground: Color,
    /// The part that the window shows now, from the bottom up.
    pub height: f32,
    /// A strip at the bottom that both pages have. It stays in its place.
    pub footer: f32,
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

/// A frame of a turn, `d` from the upper page to the deeper one. Both pictures are as large as the canvas.
pub fn frame(canvas: &mut Canvas, way: Way, d: f32, [upper, deep]: [&[Pixel]; 2], place: &Place) {
    let (width, height, scale) = (canvas.width as usize, canvas.height as usize, canvas.scale);
    let px = |v: f32| (v * scale).round() as i32;
    let ground = canvas_color(place.ground);
    let top = (height as i32 - px(place.height)).max(0) as usize;
    let foot = height - px(place.footer).max(0) as usize;
    // The old page is gone when the new one starts to be seen, on the way back too: never two texts in one place.
    let (gone, come) = (share(1.0 - d / 0.34), share((d - 0.32) / 0.68));
    let (left, right) = (px(24.0 * d), px(40.0 * (1.0 - d)));
    let rows = canvas.bytes().as_chunks_mut::<4>().0.chunks_exact_mut(width);
    let pages = upper.chunks_exact(width).zip(deep.chunks_exact(width));
    for (y, (strip, (a, b))) in rows.zip(pages).enumerate().skip(top) {
        if way == Way::Melt {
            for (pixel, (a, b)) in strip.iter_mut().zip(a.iter().zip(b)) {
                *pixel = mix(*a, *b, share(d));
            }
            continue;
        }
        // The strip itself is the same on both pages, only what is written on it goes. Nothing is written at its end.
        let (under, left, right) = if y < foot { (ground, left, right) } else { (a[width - 1], 0, 0) };
        let at = |page: &[Pixel], x: i32| page.get(x as usize).copied().unwrap_or(under);
        for (x, pixel) in strip.iter_mut().enumerate() {
            *pixel = mix(mix(under, at(a, x as i32 + left), gone), at(b, x as i32 - right), come);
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

/// `part` of 256 is the second color. Two channels are counted in one number, each has 16 bits for itself.
#[inline(always)]
pub fn mix(a: Pixel, b: Pixel, part: u32) -> Pixel {
    const HALF: u32 = 0x00FF_00FF;
    let (a, b, rest) = (u32::from_le_bytes(a), u32::from_le_bytes(b), 256 - part);
    let even = ((a & HALF) * rest + (b & HALF) * part + 0x0080_0080) >> 8 & HALF;
    let odd = ((a >> 8 & HALF) * rest + (b >> 8 & HALF) * part + 0x0080_0080) & !HALF;
    (even | odd).to_le_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Gfx;

    #[test]
    fn channels_do_not_touch_each_other() {
        for part in 0..=256 {
            for v in 0..=255u8 {
                let (a, b) = ([v, 255, 255 - v, 0], [255 - v, 0, 7, 255]);
                let one = |i: usize| ((a[i] as u32 * (256 - part) + b[i] as u32 * part + 128) >> 8) as u8;
                assert_eq!(mix(a, b, part), std::array::from_fn(one), "{part} of 256");
            }
        }
    }

    fn turned(way: Way, d: f32, pages: [&[Pixel]; 2]) -> Vec<Pixel> {
        let mut c = Canvas::new(&Gfx::new("en").unwrap(), 40, 30, 1.0).unwrap();
        let ground = Color(0.0, 0.0, 0.0, 0.0);
        frame(&mut c, way, d, pages, &Place { ground, height: 30.0, footer: 8.0 });
        copy(&c)
    }

    #[test]
    fn a_turn_begins_and_ends_with_a_page() {
        let page = |k: usize| (0..1200).map(|i| [(i * k % 251) as u8, (i % 7) as u8, 9, 255]).collect::<Vec<_>>();
        let (upper, deep) = (page(3), page(5));
        for way in [Way::Slide, Way::Melt] {
            assert!(turned(way, 0.0, [&upper, &deep]) == upper, "{way:?} begins");
            assert!(turned(way, 1.0, [&upper, &deep]) == deep, "{way:?} ends");
        }
    }

    #[test]
    fn a_footer_stays() {
        // A column of the footer that both pages have.
        let page: Vec<_> = (0..1200).map(|i| if i % 40 == 33 && i / 40 >= 22 { [255; 4] } else { [0; 4] }).collect();
        let strip = vec![[7, 7, 7, 200]; 1200];
        for d in [0.1, 0.33, 0.7] {
            let out = turned(Way::Slide, d, [&page, &page]);
            assert!((0..40).all(|x| x == 33 || out[25 * 40 + x] == [0; 4]), "the footer moves");
            assert_eq!(turned(Way::Slide, d, [&strip, &strip])[25 * 40 + 9], [7, 7, 7, 200], "the footer blinks");
        }
    }

    #[test]
    fn two_pages_are_never_seen_together() {
        let (upper, deep) = (vec![[200, 0, 0, 255]; 1200], vec![[0, 200, 0, 255]; 1200]);
        for i in 1..100 {
            let pixel = turned(Way::Slide, i as f32 / 100.0, [&upper, &deep])[10 * 40 + 20];
            assert!(pixel[0].min(pixel[1]) < 16, "{pixel:?}");
        }
    }
}
