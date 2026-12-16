//! A small drawing toolkit shared by the switch overlay and the tray menu.
//!
//! Shapes, gradients and shadows are computed here, pixel by pixel, on a premultiplied 32-bit bitmap: rounded corners are
//! anti-aliased from a distance function (GDI+ clip regions are not anti-aliased), and shadows are real Gaussian blurs, which is
//! what a web page's `box-shadow` is. GDI+ is used only for what it does well: smooth text and scaled images.
use std::{ptr::null_mut, sync::Once};
use windows::{
    core::PCWSTR,
    Win32::{
        Foundation::{COLORREF, HWND, POINT, SIZE},
        Graphics::{Gdi::*, GdiPlus::*},
        UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA},
    },
};

pub const PARGB: i32 = 0x000E_200B; // PixelFormat32bppPARGB
pub type Rgb = [f32; 3];

pub fn gdip_start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| unsafe {
        let mut token = 0usize;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        let _ = GdiplusStartup(&mut token, &input, null_mut());
    });
}

pub const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 { (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32 }

// ---------------------------------------------------------------- bitmap
/// A 32-bit bitmap we can both draw on (GDI+) and hand to a window (GDI). Pixels are premultiplied ARGB.
pub struct Dib { pub dc: HDC, bmp: HBITMAP, old: HGDIOBJ, pub bits: *mut u32, pub w: i32, pub h: i32 }

impl Dib {
    pub unsafe fn new(w: i32, h: i32) -> Option<Dib> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() },
            ..Default::default()
        };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        let old = SelectObject(dc, bmp.into());
        Some(Dib { dc, bmp, old, bits: bits as *mut u32, w, h })
    }
    pub fn pixels(&mut self) -> &mut [u32] { unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) } }
}
impl Drop for Dib {
    fn drop(&mut self) { unsafe { SelectObject(self.dc, self.old); let _ = DeleteObject(self.bmp.into()); let _ = DeleteDC(self.dc); } }
}

/// Put a finished bitmap on a layered window (per-pixel alpha, plus an overall `alpha`).
pub unsafe fn present(h: HWND, src: &Dib, pos: POINT, alpha: u8) {
    let size = SIZE { cx: src.w, cy: src.h };
    let from = POINT::default();
    let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: alpha, AlphaFormat: AC_SRC_ALPHA as u8 };
    let _ = UpdateLayeredWindow(h, None, Some(&pos), Some(&size), Some(src.dc), Some(&from), COLORREF(0), Some(&blend), ULW_ALPHA);
}

// ---------------------------------------------------------------- pixels
#[inline]
fn pack(a: f32, r: f32, g: f32, b: f32) -> u32 {
    let q = |v: f32| (v + 0.5).clamp(0.0, 255.0) as u32;
    q(a) << 24 | q(r) << 16 | q(g) << 8 | q(b)
}

/// Source-over: the straight colour `c` (0..255) at opacity `a` onto a premultiplied pixel.
#[inline]
pub fn blend(px: &mut u32, c: Rgb, a: f32) {
    if a <= 0.0 { return; }
    let a = a.min(1.0);
    let d = *px;
    let (da, dr, dg, db) = ((d >> 24 & 255) as f32, (d >> 16 & 255) as f32, (d >> 8 & 255) as f32, (d & 255) as f32);
    let k = 1.0 - a;
    *px = pack(255.0 * a + da * k, c[0] * a + dr * k, c[1] * a + dg * k, c[2] * a + db * k);
}

/// Mix `src` into the opaque colour `c`.
#[inline]
pub fn over(c: &mut Rgb, src: Rgb, a: f32) {
    if a <= 0.0 { return; }
    for i in 0..3 { c[i] += (src[i] - c[i]) * a; }
}

pub fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb { [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t] }

// ---------------------------------------------------------------- rounded rectangles
#[derive(Clone, Copy, Debug)]
pub struct RRect { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub r: f32 }

impl RRect {
    pub fn new(x: f32, y: f32, w: f32, h: f32, r: f32) -> RRect { RRect { x, y, w, h, r } }
    pub fn shift(self, dx: f32, dy: f32) -> RRect { RRect { x: self.x + dx, y: self.y + dy, ..self } }
    pub fn grow(self, d: f32) -> RRect { RRect { x: self.x - d, y: self.y - d, w: self.w + 2.0 * d, h: self.h + 2.0 * d, r: (self.r + d).max(0.0) } }
    /// How much of the pixel centred at (px, py) lies inside the shape (0..1): an anti-aliased edge.
    pub fn cov(&self, px: f32, py: f32) -> f32 {
        let r = self.r.min(self.w / 2.0).min(self.h / 2.0).max(0.0);
        let (cx, cy) = (self.x + self.w / 2.0, self.y + self.h / 2.0);
        let (qx, qy) = ((px - cx).abs() - (self.w / 2.0 - r), (py - cy).abs() - (self.h / 2.0 - r));
        let sd = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r;
        (0.5 - sd).clamp(0.0, 1.0)
    }
}

fn bounds(d: &Dib, x: f32, y: f32, w: f32, h: f32) -> (i32, i32, i32, i32) {
    ((x.floor() as i32 - 1).max(0), (y.floor() as i32 - 1).max(0), ((x + w).ceil() as i32 + 1).min(d.w), ((y + h).ceil() as i32 + 1).min(d.h))
}

pub fn fill_rrect(d: &mut Dib, s: RRect, c: Rgb, alpha: f32) {
    let (x0, y0, x1, y1) = bounds(d, s.x, s.y, s.w, s.h);
    let w = d.w;
    let px = d.pixels();
    for j in y0..y1 { for i in x0..x1 { blend(&mut px[(j * w + i) as usize], c, alpha * s.cov(i as f32 + 0.5, j as f32 + 0.5)); } }
}

/// The band between `outer` and `inner` (a border, or a spread shadow).
pub fn ring(d: &mut Dib, outer: RRect, inner: RRect, c: Rgb, alpha: f32) {
    let (x0, y0, x1, y1) = bounds(d, outer.x, outer.y, outer.w, outer.h);
    let w = d.w;
    let px = d.pixels();
    for j in y0..y1 {
        for i in x0..x1 {
            let (fx, fy) = (i as f32 + 0.5, j as f32 + 0.5);
            blend(&mut px[(j * w + i) as usize], c, alpha * (outer.cov(fx, fy) - inner.cov(fx, fy)).max(0.0));
        }
    }
}

// ---------------------------------------------------------------- shadows
/// Three box blurs of these widths approximate a Gaussian of the given sigma.
fn box_sizes(sigma: f32) -> [usize; 3] {
    let n = 3.0f32;
    let ideal = (12.0 * sigma * sigma / n + 1.0).sqrt();
    let mut lo = ideal.floor() as i32;
    if lo % 2 == 0 { lo -= 1; }
    let lo = lo.max(1);
    let m = ((12.0 * sigma * sigma - n * (lo * lo) as f32 - 4.0 * n * lo as f32 - 3.0 * n) / (-4.0 * lo as f32 - 4.0)).round() as i32;
    let size = |i: i32| (if i < m { lo } else { lo + 2 }).max(1) as usize;
    [size(0), size(1), size(2)]
}

fn box_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let inv = 1.0 / (2 * r + 1) as f32;
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let out = &mut dst[y * w..(y + 1) * w];
        let mut acc: f32 = row.iter().take(r + 1).sum();
        for x in 0..w {
            out[x] = acc * inv;
            if x + r + 1 < w { acc += row[x + r + 1]; }
            if x >= r { acc -= row[x - r]; }
        }
    }
}

fn box_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let inv = 1.0 / (2 * r + 1) as f32;
    for x in 0..w {
        let mut acc = 0.0f32;
        for y in 0..=r.min(h - 1) { acc += src[y * w + x]; }
        for y in 0..h {
            dst[y * w + x] = acc * inv;
            if y + r + 1 < h { acc += src[(y + r + 1) * w + x]; }
            if y >= r { acc -= src[(y - r) * w + x]; }
        }
    }
}

fn blur(m: &mut Vec<f32>, w: usize, h: usize, sigma: f32) {
    if sigma < 0.4 || w == 0 || h == 0 { return; }
    let mut t = vec![0f32; w * h];
    for size in box_sizes(sigma) {
        let r = (size - 1) / 2;
        box_h(m, &mut t, w, h, r);
        box_v(&t, m, w, h, r);
    }
}

/// What CSS calls `box-shadow: <dx> <dy> <blur> color`, for the shape already moved by its offset: a Gaussian-blurred copy of the
/// shape (sigma = half the CSS blur radius). `hole` is the element itself: a box shadow is never painted underneath its own box.
pub fn shadow(d: &mut Dib, shape: RRect, sigma: f32, c: Rgb, alpha: f32, hole: Option<RRect>) {
    let pad = (sigma * 3.0).ceil() + 2.0;
    let x0 = ((shape.x - pad).floor().max(0.0)) as i32;
    let y0 = ((shape.y - pad).floor().max(0.0)) as i32;
    let x1 = ((shape.x + shape.w + pad).ceil().min(d.w as f32)) as i32;
    let y1 = ((shape.y + shape.h + pad).ceil().min(d.h as f32)) as i32;
    if x1 <= x0 || y1 <= y0 { return; }
    let (bw, bh) = ((x1 - x0) as usize, (y1 - y0) as usize);
    let mut m = vec![0f32; bw * bh];
    for y in 0..bh { for x in 0..bw { m[y * bw + x] = shape.cov((x0 + x as i32) as f32 + 0.5, (y0 + y as i32) as f32 + 0.5); } }
    blur(&mut m, bw, bh, sigma);
    let w = d.w;
    let px = d.pixels();
    for y in 0..bh {
        for x in 0..bw {
            let (i, j) = (x0 + x as i32, y0 + y as i32);
            let mut a = m[y * bw + x] * alpha;
            if a < 0.0004 { continue; }
            if let Some(hole) = hole { a *= 1.0 - hole.cov(i as f32 + 0.5, j as f32 + 0.5); }
            blend(&mut px[(j * w + i) as usize], c, a);
        }
    }
}

// ---------------------------------------------------------------- GDI+ drawing surface
/// A GDI+ drawing surface over a Dib, in device-independent units (`s` = device pixels per unit).
pub unsafe fn surface(d: &mut Dib, s: f32) -> (*mut GpBitmap, *mut GpGraphics) {
    let mut bm: *mut GpBitmap = null_mut();
    let _ = GdipCreateBitmapFromScan0(d.w, d.h, d.w * 4, PARGB, Some(d.bits as *const u8), &mut bm);
    let mut g: *mut GpGraphics = null_mut();
    let _ = GdipGetImageGraphicsContext(bm as *mut GpImage, &mut g);
    let _ = GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    // Grey-scale anti-aliasing without grid fitting: the same smooth, un-snapped glyphs a browser draws on a transparent window.
    let _ = GdipSetTextRenderingHint(g, TextRenderingHintAntiAlias);
    let _ = GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
    let _ = GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
    let _ = GdipScaleWorldTransform(g, s, s, MatrixOrderPrepend);
    (bm, g)
}
pub unsafe fn finish(bm: *mut GpBitmap, g: *mut GpGraphics) {
    let _ = GdipDeleteGraphics(g);
    let _ = GdipDisposeImage(bm as *mut GpImage);
}

pub unsafe fn solid(color: u32) -> *mut GpBrush {
    let mut b: *mut GpSolidFill = null_mut();
    let _ = GdipCreateSolidFill(color, &mut b);
    b as *mut GpBrush
}

/// Left-to-right gradient through aqua, violet and rose; the violet stop sits at `mid` (0..1) of the way.
pub unsafe fn brand_brush(x: f32, w: f32, mid: f32) -> *mut GpLineGradient {
    let (a, z) = (PointF { X: x - 1.0, Y: 0.0 }, PointF { X: x + w + 1.0, Y: 0.0 });
    let mut b: *mut GpLineGradient = null_mut();
    let _ = GdipCreateLineBrush(&a, &z, argb(255, 62, 230, 211), argb(255, 255, 111, 174), WrapModeTileFlipX, &mut b);
    let colors = [argb(255, 62, 230, 211), argb(255, 138, 123, 255), argb(255, 255, 111, 174)];
    let stops = [0.0f32, mid, 1.0];
    let _ = GdipSetLinePresetBlend(b, colors.as_ptr(), stops.as_ptr(), 3);
    b
}

/// One font at one size, with the text layout we want: no extra padding around the text, one line, "…" when it does not fit.
pub struct Face { family: *mut GpFontFamily, font: *mut GpFont, format: *mut GpStringFormat, ascent: f32, descent: f32 }

impl Face {
    pub unsafe fn new(size: f32, bold: bool) -> Option<Face> {
        let mut family: *mut GpFontFamily = null_mut();
        for name in [windows::core::w!("Segoe UI Variable Text"), windows::core::w!("Segoe UI"), windows::core::w!("Tahoma")] {
            if GdipCreateFontFamilyFromName(name, null_mut(), &mut family) == Ok && !family.is_null() { break; }
        }
        if family.is_null() { return None; }
        let style = if bold { FontStyleBold.0 } else { FontStyleRegular.0 };
        let mut font: *mut GpFont = null_mut();
        let _ = GdipCreateFont(family, size, style, UnitPixel, &mut font);
        let mut typographic: *mut GpStringFormat = null_mut();
        let _ = GdipStringFormatGetGenericTypographic(&mut typographic);
        let mut format: *mut GpStringFormat = null_mut();
        let _ = GdipCloneStringFormat(typographic, &mut format);
        let _ = GdipSetStringFormatFlags(format, StringFormatFlagsNoFitBlackBox.0 | StringFormatFlagsLineLimit.0 | StringFormatFlagsNoWrap.0);
        let _ = GdipSetStringFormatTrimming(format, StringTrimmingEllipsisCharacter);
        let (mut em, mut asc, mut desc) = (0u16, 0u16, 0u16);
        let _ = GdipGetEmHeight(family, style, &mut em);
        let _ = GdipGetCellAscent(family, style, &mut asc);
        let _ = GdipGetCellDescent(family, style, &mut desc);
        let em = if em == 0 { 2048.0 } else { em as f32 };
        Some(Face { family, font, format, ascent: asc as f32 / em * size, descent: desc as f32 / em * size })
    }

    /// Height of the font's text line (ascent + descent), in the unit the size was given in.
    pub fn cell(&self) -> f32 { self.ascent + self.descent }

    /// Draw one line. `top` is where a web page's line box of height `line` would start: the text is placed inside it the way
    /// a browser centres a font's ascent and descent in the line height.
    pub unsafe fn draw(&self, g: *mut GpGraphics, text: &str, x: f32, top: f32, line: f32, width: f32, brush: *mut GpBrush) {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let y = top + (line - self.cell()) / 2.0;
        let r = RectF { X: x, Y: y, Width: width.max(1.0), Height: self.cell() + 4.0 };
        let _ = GdipDrawString(g, PCWSTR(wide.as_ptr()), wide.len() as i32, self.font, &r, self.format, brush);
    }

    pub unsafe fn measure(&self, g: *mut GpGraphics, text: &str) -> f32 {
        let wide: Vec<u16> = text.encode_utf16().collect();
        let layout = RectF { X: 0.0, Y: 0.0, Width: 4000.0, Height: self.cell() + 4.0 };
        let mut out = RectF::default();
        let _ = GdipMeasureString(g, PCWSTR(wide.as_ptr()), wide.len() as i32, self.font, &layout, self.format, &mut out, null_mut(), null_mut());
        out.Width
    }
}
impl Drop for Face {
    fn drop(&mut self) {
        unsafe {
            let _ = GdipDeleteStringFormat(self.format);
            let _ = GdipDeleteFont(self.font);
            let _ = GdipDeleteFontFamily(self.family);
        }
    }
}

/// An image file (an app's icon), shrunk or stretched to fit inside the box without changing its proportions.
pub unsafe fn draw_file_image(g: *mut GpGraphics, path: &std::path::Path, x: f32, y: f32, w: f32, h: f32) -> bool {
    let wide: Vec<u16> = path.to_string_lossy().encode_utf16().chain(Some(0)).collect();
    let mut img: *mut GpBitmap = null_mut();
    if GdipCreateBitmapFromFile(PCWSTR(wide.as_ptr()), &mut img) != Ok || img.is_null() { return false; }
    let (mut iw, mut ih) = (0u32, 0u32);
    let _ = GdipGetImageWidth(img as *mut GpImage, &mut iw);
    let _ = GdipGetImageHeight(img as *mut GpImage, &mut ih);
    let (dx, dy, dw, dh) = contain(iw as f32, ih as f32, x, y, w, h);
    let _ = GdipDrawImageRect(g, img as *mut GpImage, dx, dy, dw, dh);
    let _ = GdipDisposeImage(img as *mut GpImage);
    true
}

/// A decoded RGBA image (straight alpha), same fitting.
pub unsafe fn draw_rgba(g: *mut GpGraphics, rgba: &[u8], iw: u32, ih: u32, x: f32, y: f32, w: f32, h: f32) {
    let mut px: Vec<u32> = rgba.chunks_exact(4).map(|p| {
        let a = p[3] as u32;
        let m = |c: u8| (c as u32 * a + 127) / 255;
        a << 24 | m(p[0]) << 16 | m(p[1]) << 8 | m(p[2])
    }).collect();
    if px.len() < (iw * ih) as usize { return; }
    let mut bm: *mut GpBitmap = null_mut();
    if GdipCreateBitmapFromScan0(iw as i32, ih as i32, (iw * 4) as i32, PARGB, Some(px.as_mut_ptr() as *const u8), &mut bm) != Ok || bm.is_null() { return; }
    let (dx, dy, dw, dh) = contain(iw as f32, ih as f32, x, y, w, h);
    let _ = GdipDrawImageRect(g, bm as *mut GpImage, dx, dy, dw, dh);
    let _ = GdipDisposeImage(bm as *mut GpImage);
}

fn contain(iw: f32, ih: f32, x: f32, y: f32, w: f32, h: f32) -> (f32, f32, f32, f32) {
    if iw <= 0.0 || ih <= 0.0 { return (x, y, w, h); }
    let k = (w / iw).min(h / ih);
    let (dw, dh) = (iw * k, ih * k);
    (x + (w - dw) / 2.0, y + (h - dh) / 2.0, dw, dh)
}

// ---------------------------------------------------------------- DirectWrite text (what a browser uses)
use windows::Win32::Graphics::{
    Direct2D::{Common::*, *},
    DirectWrite::*,
    Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
};

pub enum Fill { Solid(Rgb), Brand { x: f32, w: f32, mid: f32 } }

/// One line of text in device pixels. `top`/`line` describe the line box it is centred in (like CSS line-height).
pub struct TextLine<'a> { pub text: &'a str, pub x: f32, pub top: f32, pub line: f32, pub width: f32, pub size: f32, pub bold: bool, pub fill: Fill }

thread_local! { static FACTORIES: std::cell::RefCell<Option<(ID2D1Factory, IDWriteFactory)>> = const { std::cell::RefCell::new(None) }; }

unsafe fn factories() -> windows::core::Result<(ID2D1Factory, IDWriteFactory)> {
    use std::result::Result::Ok;
    FACTORIES.with(|c| {
        if let Some(f) = c.borrow().as_ref() { return Ok(f.clone()); }
        let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        *c.borrow_mut() = Some((d2d.clone(), dw.clone()));
        Ok((d2d, dw))
    })
}

fn colour(c: Rgb) -> D2D1_COLOR_F { D2D1_COLOR_F { r: c[0] / 255.0, g: c[1] / 255.0, b: c[2] / 255.0, a: 1.0 } }

unsafe fn has_family(dw: &IDWriteFactory, name: PCWSTR) -> bool {
    let mut coll: Option<IDWriteFontCollection> = None;
    if dw.GetSystemFontCollection(&mut coll, false).is_err() { return false; }
    let Some(coll) = coll else { return false };
    let (mut index, mut exists) = (0u32, windows::core::BOOL(0));
    coll.FindFamilyName(name, &mut index, &mut exists).is_ok() && exists.as_bool()
}

unsafe fn draw_lines_inner(d: &Dib, lines: &[TextLine]) -> windows::core::Result<()> {
    let (f2d, dw) = factories()?;
    let props = D2D1_RENDER_TARGET_PROPERTIES {
        r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
        pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED },
        dpiX: 96.0,
        dpiY: 96.0,
        usage: D2D1_RENDER_TARGET_USAGE_NONE,
        minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
    };
    let rt = f2d.CreateDCRenderTarget(&props)?;
    let rc = windows::Win32::Foundation::RECT { left: 0, top: 0, right: d.w, bottom: d.h };
    rt.BindDC(d.dc, &rc)?;
    // grey-scale anti-aliasing, glyphs placed at fractional positions: the same text a browser draws on a transparent surface
    rt.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
    let family = if has_family(&dw, windows::core::w!("Segoe UI Variable Text")) { windows::core::w!("Segoe UI Variable Text") } else { windows::core::w!("Segoe UI") };
    rt.BeginDraw();
    let mut result: windows::core::Result<()> = std::result::Result::Ok(());
    for l in lines {
        let weight = if l.bold { DWRITE_FONT_WEIGHT_BOLD } else { DWRITE_FONT_WEIGHT_NORMAL };
        let fmt = dw.CreateTextFormat(family, None, weight, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, l.size, windows::core::w!("en-us"))?;
        let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
        if let std::result::Result::Ok(sign) = dw.CreateEllipsisTrimmingSign(&fmt) {
            let trim = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
            let _ = fmt.SetTrimming(&trim, &sign);
        }
        let brush: ID2D1Brush = match &l.fill {
            Fill::Solid(c) => rt.CreateSolidColorBrush(&colour(*c), None)?.into(),
            Fill::Brand { x, w, mid } => {
                let stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: colour([62.0, 230.0, 211.0]) },
                    D2D1_GRADIENT_STOP { position: *mid, color: colour([138.0, 123.0, 255.0]) },
                    D2D1_GRADIENT_STOP { position: 1.0, color: colour([255.0, 111.0, 174.0]) },
                ];
                let coll = rt.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
                let gp = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: windows_numerics::Vector2 { X: *x, Y: 0.0 }, endPoint: windows_numerics::Vector2 { X: *x + *w, Y: 0.0 } };
                rt.CreateLinearGradientBrush(&gp, None, &coll)?.into()
            }
        };
        let wide: Vec<u16> = l.text.encode_utf16().collect();
        let r = D2D_RECT_F { left: l.x, top: l.top, right: l.x + l.width.max(1.0), bottom: l.top + l.line };
        rt.DrawText(&wide, &fmt, &r, &brush, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
    }
    if let Err(e) = rt.EndDraw(None, None) { result = Err(e); }
    result
}

/// Draw lines of text with DirectWrite onto a bitmap. False if it could not (the caller then falls back to GDI+).
pub unsafe fn draw_lines(d: &Dib, lines: &[TextLine]) -> bool {
    let _ = GdiFlush();
    let ok = draw_lines_inner(d, lines).is_ok();
    let _ = GdiFlush();
    ok
}
