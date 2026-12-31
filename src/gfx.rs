//! The canvas: a plain bitmap in memory. Shapes come from `raster`, letters from DirectWrite.

use crate::raster::{self, Area, Part, Piece};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};
use windows::core::{BOOL, HSTRING, IUnknown, Interface, PCWSTR, Ref, Result, implement, w};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

impl Color {
    pub const fn hex(rgb: u32, alpha: f32) -> Self {
        Self((rgb >> 16 & 0xFF) as f32 / 255.0, (rgb >> 8 & 0xFF) as f32 / 255.0, (rgb & 0xFF) as f32 / 255.0, alpha)
    }

    pub fn fade(self, by: f32) -> Self {
        Self(self.0, self.1, self.2, self.3 * by)
    }

    pub fn mix(self, to: Self, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Self(m(self.0, to.0), m(self.1, to.1), m(self.2, to.2), m(self.3, to.3))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    pub fn inflate(self, by: f32) -> Self {
        Self::new(self.x - by, self.y - by, self.w + 2.0 * by, self.h + 2.0 * by)
    }
}

#[derive(Clone, Copy)]
pub struct Font {
    family: PCWSTR,
    size: f32,
    weight: i32,
}

impl Font {
    pub const fn text(size: f32) -> Self {
        Self { family: w!("Segoe UI Variable Text"), size, weight: 400 }
    }

    pub const fn small(size: f32) -> Self {
        Self { family: w!("Segoe UI Variable Small"), size, weight: 400 }
    }

    pub const fn display(size: f32) -> Self {
        Self { family: w!("Segoe UI Variable Display"), size, weight: 600 }
    }

    /// The system icon set of Windows 11.
    pub const fn icon(size: f32) -> Self {
        Self { family: w!("Segoe Fluent Icons"), size, weight: 400 }
    }

    pub fn scaled(self, by: f32) -> Self {
        Self { size: self.size * by, ..self }
    }

    pub const fn bold(self) -> Self {
        Self { weight: 600, ..self }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// A drawn line of text: how much ink every pixel gets. Positions are in pixels from the top left corner.
struct Ink {
    left: i32,
    top: i32,
    width: usize,
    alpha: Vec<u8>,
}

struct Line {
    size: (f32, f32),
    ink: Vec<Ink>,
}

/// Text, family, size, weight, scale and language.
type Key = (String, usize, u32, i32, u32, &'static str);

fn key(text: &str, font: Font, scale: f32, tag: &'static str) -> Key {
    (text.to_owned(), font.family.0 as usize, font.size.to_bits(), font.weight, scale.to_bits(), tag)
}

#[derive(Clone)]
pub struct Gfx {
    dwrite: IDWriteFactory3,
    params: IDWriteRenderingParams,
    /// How much DirectWrite is asked to thicken light text, set by the ClearType tuner.
    contrast: f32,
    /// The same character is drawn differently in Chinese, Japanese and Korean, so fonts have to know the language.
    /// A BCP 47 tag.
    pub tag: &'static str,
    /// Lines that are on the screen now: an animation needs them on every frame.
    lines: Rc<RefCell<BTreeMap<Key, Rc<Line>>>>,
    /// Widths that were asked for: DirectWrite takes longer to measure a line than we take to draw it.
    widths: Rc<RefCell<BTreeMap<Key, f32>>>,
    bounds: Rc<RefCell<Vec<(*const Part, Area)>>>,
}

impl Gfx {
    pub fn new(tag: &'static str) -> Result<Self> {
        unsafe {
            let dwrite: IDWriteFactory3 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let params = dwrite.CreateRenderingParams()?;
            let contrast = params.cast::<IDWriteRenderingParams1>()?.GetGrayscaleEnhancedContrast();
            Ok(Self {
                dwrite,
                params,
                contrast,
                tag,
                lines: Rc::default(),
                widths: Rc::default(),
                bounds: Rc::default(),
            })
        }
    }

    fn layout(&self, text: &str, font: Font) -> Result<IDWriteTextLayout> {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            let format = self.dwrite.CreateTextFormat(
                font.family,
                None,
                DWRITE_FONT_WEIGHT(font.weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font.size,
                &HSTRING::from(self.tag),
            )?;
            format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            self.dwrite.CreateTextLayout(&text, &format, 4096.0, 4096.0)
        }
    }

    fn line(&self, text: &str, font: Font, scale: f32) -> Result<Rc<Line>> {
        let key = key(text, font, scale, self.tag);
        if let Some(line) = self.lines.borrow().get(&key) {
            return Ok(line.clone());
        }
        let layout = self.layout(text, font)?;
        let ink = Arc::default();
        let (dwrite, params) = (self.dwrite.clone(), self.params.clone());
        let pen: IDWriteTextRenderer = Pen { dwrite, params, scale, ink: Arc::clone(&ink) }.into();
        unsafe { layout.Draw(None, &pen, 0.0, 0.0)? };
        let line = Rc::new(Line { size: size_of_layout(&layout), ink: std::mem::take(&mut ink.lock().unwrap()) });
        self.lines.borrow_mut().insert(key, line.clone());
        Ok(line)
    }

    /// Lets go of lines that are no longer needed.
    pub fn forget(&self) {
        self.lines.borrow_mut().clear();
        self.widths.borrow_mut().clear();
    }

    /// What the parts take together.
    pub fn bounds(&self, parts: &'static [Part]) -> Area {
        let key = parts.as_ptr();
        if let Some((_, area)) = self.bounds.borrow().iter().find(|(k, _)| *k == key) {
            return *area;
        }
        let area = raster::bounds(&parts.iter().map(|p| p.piece()).collect::<Vec<_>>());
        self.bounds.borrow_mut().push((key, area));
        area
    }

    pub fn has_font(&self, font: Font) -> bool {
        unsafe {
            let mut fonts = None;
            let (mut index, mut found) = (0, false.into());
            let _ = IDWriteFactory::GetSystemFontCollection(&self.dwrite, &mut fonts, false);
            fonts.is_some_and(|f| f.FindFamilyName(font.family, &mut index, &mut found).is_ok()) && found.as_bool()
        }
    }

    pub fn width(&self, text: &str, font: Font) -> f32 {
        // It doesn't depend on the scale.
        let key = key(text, font, 1.0, self.tag);
        if let Some(width) = self.widths.borrow().get(&key) {
            return *width;
        }
        let width = self.layout(text, font).map_or(0.0, |l| size_of_layout(&l).0);
        self.widths.borrow_mut().insert(key, width);
        width
    }
}

fn size_of_layout(layout: &IDWriteTextLayout) -> (f32, f32) {
    let mut m = DWRITE_TEXT_METRICS::default();
    let _ = unsafe { layout.GetMetrics(&mut m) };
    (m.widthIncludingTrailingWhitespace, m.height)
}

/// DirectWrite chooses glyphs and their places, the pen turns them into ink.
#[implement(IDWriteTextRenderer)]
struct Pen {
    dwrite: IDWriteFactory3,
    params: IDWriteRenderingParams,
    scale: f32,
    ink: Arc<Mutex<Vec<Ink>>>,
}

impl IDWritePixelSnapping_Impl for Pen_Impl {
    fn IsPixelSnappingDisabled(&self, _: *const c_void) -> Result<BOOL> {
        Ok(false.into())
    }

    fn GetCurrentTransform(&self, _: *const c_void, transform: *mut DWRITE_MATRIX) -> Result<()> {
        unsafe { *transform = DWRITE_MATRIX { m11: 1.0, m22: 1.0, ..Default::default() } };
        Ok(())
    }

    fn GetPixelsPerDip(&self, _: *const c_void) -> Result<f32> {
        Ok(self.scale)
    }
}

impl IDWriteTextRenderer_Impl for Pen_Impl {
    fn DrawGlyphRun(
        &self,
        _: *const c_void,
        x: f32,
        y: f32,
        measuring: DWRITE_MEASURING_MODE,
        run: *const DWRITE_GLYPH_RUN,
        _: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        unsafe {
            let run = &*run;
            let Some(face) = run.fontFace.as_ref() else { return Ok(()) };
            let (mut mode, mut fit) = (DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC, DWRITE_GRID_FIT_MODE_DEFAULT);
            let _ = face.cast::<IDWriteFontFace3>()?.GetRecommendedRenderingMode(
                run.fontEmSize,
                96.0 * self.scale,
                96.0 * self.scale,
                None,
                run.isSideways.as_bool(),
                DWRITE_OUTLINE_THRESHOLD_ANTIALIASED,
                measuring,
                &self.params,
                &mut mode,
                &mut fit,
            );
            // Modes for large letters are made for outlines or save on quality.
            if mode.0 > DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC.0 {
                mode = DWRITE_RENDERING_MODE1_NATURAL_SYMMETRIC;
            }
            let transform = DWRITE_MATRIX { m11: self.scale, m22: self.scale, ..Default::default() };
            let analysis = self.dwrite.CreateGlyphRunAnalysis(
                run,
                Some(&transform),
                mode,
                measuring,
                fit,
                DWRITE_TEXT_ANTIALIAS_MODE_GRAYSCALE,
                x,
                y,
            )?;
            let area = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)?;
            let (width, height) = ((area.right - area.left).max(0) as usize, (area.bottom - area.top).max(0) as usize);
            if width * height > 0 {
                let mut alpha = vec![0; width * height];
                analysis.CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &area, &mut alpha)?;
                self.ink.lock().unwrap().push(Ink { left: area.left, top: area.top, width, alpha });
            }
        }
        Ok(())
    }

    fn DrawUnderline(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_UNDERLINE,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: *const DWRITE_STRIKETHROUGH,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        _: *const c_void,
        _: f32,
        _: f32,
        _: Ref<IDWriteInlineObject>,
        _: BOOL,
        _: BOOL,
        _: Ref<IUnknown>,
    ) -> Result<()> {
        Ok(())
    }
}

/// A picture: BGRA pixels with premultiplied alpha, rows from the top down.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

/// How much of the color a pixel with this much ink gets, for all 256 amounts of ink.
/// Plain coverage makes light letters look too thin and dark ones too heavy. The numbers are fitted to what
/// Direct2D draws in five shades of gray, so that text looks the same as in the rest of Windows.
fn ink_curve(color: Color, contrast: f32) -> [f32; 256] {
    const G: [f32; 4] = [0.0992, -0.8738, 1.4849, -0.3352];
    let luma = 0.30 * color.0 + 0.59 * color.1 + 0.11 * color.2;
    let k = contrast * (3.0 - 4.0 * luma).clamp(0.0, 1.0);
    let light = 0.25 * color.0 + 0.5 * color.1 + 0.25 * color.2;
    std::array::from_fn(|i| {
        let a = i as f32 / 255.0;
        let a = a * (k + 1.0) / (a * k + 1.0);
        (a + a * (1.0 - a) * ((G[0] * light + G[1]) * a + (G[2] * light + G[3]))).clamp(0.0, 1.0)
    })
}

pub struct Canvas {
    gfx: Gfx,
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u8,
    pub width: i32,
    pub height: i32,
    pub scale: f32,
    /// Common opacity and shift for transitions between pages.
    pub opacity: f32,
    pub shift: f32,
    /// How far below the top of the canvas the page begins, whole pixels. `paint` leaves it as it is.
    pub drop: f32,
    clip: Area,
}

impl Canvas {
    /// Size in pixels, `scale` is 1.0 at 96 dpi.
    pub fn new(gfx: &Gfx, width: i32, height: i32, scale: f32) -> Result<Self> {
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut::<c_void>();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            let dc = CreateCompatibleDC(None);
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self {
                gfx: gfx.clone(),
                dc,
                bitmap,
                previous,
                bits: bits as *mut u8,
                width,
                height,
                scale,
                opacity: 1.0,
                shift: 0.0,
                drop: 0.0,
                clip: Area { left: 0.0, top: 0.0, right: width as f32, bottom: height as f32 },
            })
        }
    }

    pub fn paint(&mut self, background: Color, draw: impl FnOnce(&mut Self)) {
        let _ = unsafe { GdiFlush() };
        let Color(r, g, b, a) = background;
        let pixel = [b * a, g * a, r * a, a].map(byte);
        self.bytes().as_chunks_mut::<4>().0.fill(pixel);
        (self.opacity, self.shift) = (1.0, 0.0);
        draw(self);
    }

    pub(crate) fn bytes(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize) }
    }

    /// Aligns a coordinate to pixels to keep edges sharp.
    pub fn snap(&self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }

    fn draw(&mut self, pieces: impl Iterator<Item = Piece>, color: Color) {
        let Color(r, g, b, a) = color.fade(self.opacity);
        if a <= 0.0 {
            return;
        }
        let ink = [b * a, g * a, r * a, a].map(|v| v * 255.0);
        let (clip, stride) = (self.clip, self.width as usize);
        let pixels = self.bytes().as_chunks_mut::<4>().0;
        raster::cover(pieces, clip, |y, x, row| {
            let start = y as usize * stride + x as usize;
            for (pixel, &share) in pixels[start..].iter_mut().zip(row) {
                blend(pixel, &ink, a, share);
            }
        });
    }

    fn block(&self, r: Rect, radius: f32) -> Piece {
        let x = r.x + self.shift + r.w / 2.0;
        Piece::block(x, r.y + self.drop + r.h / 2.0, r.w, r.h, radius).place((0.0, 0.0), self.scale, None)
    }

    pub fn fill(&mut self, r: Rect, radius: f32, color: Color) {
        self.draw([self.block(r, radius)].into_iter(), color);
    }

    /// Draws pieces with their top left corner at `x`, `y` and a unit equal to `k`.
    /// `mirror` flips them within the width `mirror`.
    pub fn shape(&mut self, pieces: &[Piece], (x, y): (f32, f32), k: f32, mirror: Option<f32>, color: Color) {
        let (at, k) = (((x + self.shift) * self.scale, (y + self.drop) * self.scale), k * self.scale);
        self.draw(pieces.iter().map(|p| p.place(at, k, mirror)), color);
    }

    /// A picture with round corners, pixel for pixel: whoever makes it knows the scale and gives it the right size.
    pub fn image(&mut self, image: &Image, r: Rect, radius: f32) {
        let piece = self.block(r, radius);
        let pixel = |v: f32| (v * self.scale).round() as i32;
        let (left, top) = (pixel(r.x + self.shift), pixel(r.y) + pixel(self.drop));
        let (clip, stride, opacity) = (self.clip, self.width as usize, self.opacity);
        let pixels = self.bytes().as_chunks_mut::<4>().0;
        raster::cover([piece].into_iter(), clip, |y, x, row| {
            // The place may be larger than the picture on any side.
            let line = (y - top) as usize;
            if line >= image.height {
                return;
            }
            let (skip, column) = ((left - x).max(0) as usize, (x - left).max(0) as usize);
            let start = y as usize * stride + x as usize + skip;
            let source = image.pixels[line * image.width..][..image.width].iter().skip(column);
            let shares = row.iter().skip(skip);
            for ((pixel, &share), from) in pixels[start..].iter_mut().zip(shares).zip(source) {
                if opacity == 1.0 && share == 1.0 && from[3] == 255 {
                    *pixel = *from;
                } else {
                    let ink = from.map(|v| v as f32 * opacity);
                    blend(pixel, &ink, ink[3] / 255.0, share);
                }
            }
        });
    }

    pub fn stroke(&mut self, r: Rect, radius: f32, thickness: f32, color: Color) {
        let inner = self.block(r.inflate(-thickness), radius - thickness).cut();
        self.draw([self.block(r, radius), inner].into_iter(), color);
    }

    /// Fills everything from a curve down to the bottom of `r`. `curve` tells the height for every `x`.
    pub fn under(&mut self, r: Rect, curve: impl Fn(f32) -> f32, color: Color) {
        self.columns(r, |x| (curve(x), r.y + r.h), color);
    }

    /// A line along a curve.
    pub fn trace(&mut self, r: Rect, curve: impl Fn(f32) -> f32, thickness: f32, color: Color) {
        let near = 0.5 / self.scale;
        let span = |x: f32| {
            let slope = (curve(x + near) - curve(x - near)) * self.scale;
            // A steep line crosses more of every column.
            let half = thickness / 2.0 * (1.0 + slope * slope).sqrt();
            (curve(x) - half, curve(x) + half)
        };
        let spans: Vec<_> = self.middles(r).map(span).collect();
        let mut spans = spans.into_iter();
        self.columns(r, |_| spans.next().unwrap_or_default(), color);
    }

    /// The middles of the columns of pixels in `r`.
    fn middles(&self, r: Rect) -> impl Iterator<Item = f32> + use<> {
        let (from, to, scale) =
            ((r.x * self.scale).round() as i32, ((r.x + r.w) * self.scale).round() as i32, self.scale);
        (from..to).map(move |x| (x as f32 + 0.5) / scale)
    }

    /// Paints a piece of every column of pixels in `r`, from the first number down to the second.
    fn columns(&mut self, r: Rect, mut span: impl FnMut(f32) -> (f32, f32), color: Color) {
        let Color(red, green, blue, a) = color.fade(self.opacity);
        if a <= 0.0 {
            return;
        }
        let ink = [blue * a, green * a, red * a, a].map(|v| v * 255.0);
        let (clip, scale, stride, drop) = (self.clip, self.scale, self.width as usize, self.drop);
        let first = (r.x * scale).round() as i32 + (self.shift * scale).round() as i32;
        let columns: Vec<_> = self.middles(r).collect();
        let pixels = self.bytes().as_chunks_mut::<4>().0;
        for (i, middle) in columns.into_iter().enumerate() {
            let x = first + i as i32;
            let (from, to) = span(middle);
            let (from, to) = (((from + drop) * scale).max(clip.top), ((to + drop) * scale).min(clip.bottom));
            if (x as f32) < clip.left || x as f32 >= clip.right || from >= to {
                continue;
            }
            for y in from.floor() as i32..to.ceil() as i32 {
                let share = to.min(y as f32 + 1.0) - from.max(y as f32);
                blend(&mut pixels[y as usize * stride + x as usize], &ink, a, share);
            }
        }
    }

    /// Clips everything that `draw` draws, text to whole pixels.
    pub fn clipped(&mut self, clip: Rect, draw: impl FnOnce(&mut Self)) {
        let before = self.clip;
        let (x, y) = (clip.x + self.shift, clip.y + self.drop);
        let area = Area { left: x, top: y, right: x + clip.w, bottom: y + clip.h };
        let [left, top, right, bottom] = [area.left, area.top, area.right, area.bottom].map(|v| v * self.scale);
        self.clip = Area { left, top, right, bottom }.within(before);
        draw(self);
        self.clip = before;
    }

    pub fn gfx(&self) -> &Gfx {
        &self.gfx
    }

    pub fn measure(&self, text: &str, font: Font) -> f32 {
        self.gfx.width(text, font)
    }

    /// `y` is the vertical middle of the line. Returns the width of the text.
    pub fn text(&mut self, text: &str, font: Font, x: f32, y: f32, align: Align, color: Color) -> f32 {
        let Ok(line) = self.gfx.line(text, font, self.scale) else { return 0.0 };
        let (w, h) = line.size;
        let left = match align {
            Align::Left => x,
            Align::Center => x - w / 2.0,
            Align::Right => x - w,
        };
        let pixel = |v: f32| (v * self.scale).round() as i32;
        let (left, top) = (pixel(left) + pixel(self.shift), pixel(y - h / 2.0) + pixel(self.drop));
        let curve = ink_curve(color, self.gfx.contrast);
        let Color(r, g, b, a) = color.fade(self.opacity);
        let paint = [b * a, g * a, r * a, a].map(|v| v * 255.0);
        let width = self.width;
        let [from_x, to_x, from_y, to_y] =
            [self.clip.left, self.clip.right, self.clip.top, self.clip.bottom].map(|v| v.round() as i32);
        let pixels = self.bytes().as_chunks_mut::<4>().0;
        for ink in &line.ink {
            for (row, alpha) in ink.alpha.chunks(ink.width).enumerate() {
                let y = top + ink.top + row as i32;
                if !(from_y..to_y).contains(&y) {
                    continue;
                }
                for (i, &alpha) in alpha.iter().enumerate().filter(|(_, alpha)| **alpha > 0) {
                    let x = left + ink.left + i as i32;
                    if (from_x..to_x).contains(&x) {
                        blend(&mut pixels[(y * width + x) as usize], &paint, a, curve[alpha as usize]);
                    }
                }
            }
        }
        w
    }

    /// Shows the canvas in a layered window together with its transparency.
    pub fn present_layered(&self, window: HWND) -> Result<()> {
        let size = SIZE { cx: self.width, cy: self.height };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
            ..Default::default()
        };
        unsafe {
            UpdateLayeredWindow(
                window,
                None,
                None,
                Some(&size),
                Some(self.dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    /// BGRA pixels with premultiplied alpha, rows from the top down.
    pub fn pixels(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize) }
    }

    /// The same to change them in place.
    pub fn pixels_mut(&mut self) -> &mut [u8] {
        let _ = unsafe { GdiFlush() };
        self.bytes()
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn byte(v: f32) -> u8 {
    (v * 255.0 + 0.5) as u8
}

/// `ink` is multiplied by its own opacity `a` already, `share` is how much of the pixel it covers.
/// Most of the time of a frame goes here, so all four colors are counted at once. Every x64 processor has SSE2.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
fn blend(pixel: &mut [u8; 4], ink: &[f32; 4], a: f32, share: f32) {
    use std::arch::x86_64::*;
    unsafe {
        let zero = _mm_setzero_si128();
        let bytes = _mm_cvtsi32_si128(i32::from_ne_bytes(*pixel));
        let old = _mm_cvtepi32_ps(_mm_unpacklo_epi16(_mm_unpacklo_epi8(bytes, zero), zero));
        let old = _mm_mul_ps(old, _mm_set1_ps(1.0 - a * share));
        let new = _mm_mul_ps(_mm_loadu_ps(ink.as_ptr()), _mm_set1_ps(share));
        let sum = _mm_cvttps_epi32(_mm_add_ps(_mm_add_ps(old, new), _mm_set1_ps(0.5)));
        let words = _mm_packs_epi32(sum, sum);
        *pixel = _mm_cvtsi128_si32(_mm_packus_epi16(words, words)).to_ne_bytes();
    }
}

#[cfg(not(target_arch = "x86_64"))]
fn blend(pixel: &mut [u8; 4], ink: &[f32; 4], a: f32, share: f32) {
    blend_plainly(pixel, ink, a, share);
}

/// The same one color after another.
#[cfg(any(test, not(target_arch = "x86_64")))]
fn blend_plainly(pixel: &mut [u8; 4], ink: &[f32; 4], a: f32, share: f32) {
    let rest = 1.0 - a * share;
    for (v, ink) in pixel.iter_mut().zip(ink) {
        *v = (*v as f32 * rest + ink * share + 0.5) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canvas() -> Canvas {
        Canvas::new(&Gfx::new("en").unwrap(), 20, 10, 1.0).unwrap()
    }

    fn alpha(c: &Canvas, x: usize, y: usize) -> u8 {
        c.pixels()[(y * 20 + x) * 4 + 3]
    }

    #[test]
    fn colors_blend_the_same_at_once_and_one_by_one() {
        let steps = || (0..=20).map(|i| i as f32 / 20.0);
        for (old, share) in (0..=255u8).flat_map(|old| steps().map(move |share| (old, share))) {
            for a in steps() {
                let ink = [0.0, 0.3, 0.77, 1.0].map(|v| v * a * 255.0);
                let (mut at_once, mut plain) = ([old, 255 - old, old / 2, 255], [old, 255 - old, old / 2, 255]);
                blend(&mut at_once, &ink, a, share);
                blend_plainly(&mut plain, &ink, a, share);
                assert_eq!(at_once, plain, "{old} under {ink:?}, {a} and {share}");
            }
        }
    }

    #[test]
    fn a_width_is_remembered_until_it_is_forgotten() {
        let gfx = Gfx::new("en").unwrap();
        let (small, large) = (gfx.width("Text", Font::text(10.0)), gfx.width("Text", Font::text(20.0)));
        assert!(small < large && small == gfx.width("Text", Font::text(10.0)));
        assert_eq!(gfx.widths.borrow().len(), 2);
        gfx.forget();
        assert!(gfx.widths.borrow().is_empty());
    }

    #[test]
    fn curves_cover_what_they_should() {
        let white = Color(1.0, 1.0, 1.0, 1.0);
        let whole = Rect::new(0.0, 0.0, 20.0, 10.0);
        let mut c = canvas();
        c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| c.under(whole, |_| 4.5, white));
        assert_eq!([3, 4, 5, 9].map(|y| alpha(&c, 7, y)), [0, 128, 255, 255]);
        c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| c.trace(whole, |_| 5.0, 2.0, white));
        assert_eq!([3, 4, 5, 6].map(|y| alpha(&c, 7, y)), [0, 255, 255, 0]);
        // A curve that leaves the canvas doesn't write outside of it.
        c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| c.trace(whole, |x| x * 9.0 - 40.0, 3.0, white));
    }

    #[test]
    fn pictures_keep_their_pixels() {
        let image = Image { width: 4, height: 4, pixels: vec![[10, 20, 30, 255]; 16] };
        let mut c = canvas();
        c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| c.image(&image, Rect::new(2.0, 3.0, 6.0, 4.0), 0.0));
        assert_eq!(c.pixels()[(3 * 20 + 2) * 4..][..4], [10, 20, 30, 255]);
        // The picture ends before the place for it does, and nothing is read outside of it.
        assert_eq!([1, 2, 5, 6].map(|x| alpha(&c, x, 4)), [0, 255, 255, 0]);
        c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| c.image(&image, Rect::new(-2.0, -3.0, 4.0, 4.0), 2.0));
    }

    #[test]
    fn a_page_can_begin_lower() {
        let white = Color(1.0, 1.0, 1.0, 1.0);
        let image = Image { width: 2, height: 1, pixels: vec![[255; 4]; 2] };
        let mut c = canvas();
        let mut draw = |drop| {
            c.drop = drop;
            c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
                c.fill(Rect::new(0.0, 0.0, 2.0, 1.0), 0.0, white);
                c.image(&image, Rect::new(3.0, 1.0, 2.0, 1.0), 0.0);
                c.under(Rect::new(6.0, 0.0, 2.0, 3.0), |_| 2.0, white);
                c.clipped(Rect::new(9.0, 0.0, 11.0, 6.0), |c| {
                    c.text("M", Font::text(8.0), 10.0, 3.0, Align::Left, white);
                });
            });
            c.pixels().to_vec()
        };
        let (high, low) = (draw(0.0), draw(4.0));
        // Four rows of twenty pixels.
        assert!(high[..6 * 80] == low[4 * 80..] && low[..4 * 80].iter().all(|v| *v == 0));
    }

    #[test]
    fn text_is_clipped() {
        let mut c = canvas();
        let white = Color(1.0, 1.0, 1.0, 1.0);
        c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
            c.clipped(Rect::new(0.0, 0.0, 6.0, 10.0), |c| {
                c.text("MMMM", Font::text(10.0), 0.0, 5.0, Align::Left, white);
            });
        });
        let ink = |from: usize, to: usize| (0..10).any(|y| (from..to).any(|x| alpha(&c, x, y) > 0));
        assert!(ink(0, 6) && !ink(6, 20));
    }
}
