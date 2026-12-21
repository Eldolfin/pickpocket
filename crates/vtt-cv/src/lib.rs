//! Ports of the few OpenCV primitives the pipeline uses.
//!
//! The thresholds of the algorithms were tuned on OpenCV output, so these follow
//! OpenCV's arithmetic (fixed-point colour conversion, resize coefficient tables and
//! rounding, Otsu, morphology border rules) rather than "equivalent" library
//! functions. They are unit-tested against values dumped from OpenCV
//! (`tests/data/cv.json`, dumped from OpenCV 5 by the former Python tool).

pub mod draw;
pub mod geometry;
pub mod image;
pub mod ink;

use crate::image::{Bgr, Gray, Img, Mask};

/// `cvRound` for floats: round half to even (what `saturate_cast` does).
#[inline]
fn round_even_f32(v: f32) -> i32 {
    v.round_ties_even() as i32
}

#[inline]
fn round_even_f64(v: f64) -> i64 {
    v.round_ties_even() as i64
}

#[inline]
fn sat_u8(v: i64) -> u8 {
    v.clamp(0, 255) as u8
}

// ------------------------------------------------------------------ colour

/// `cv2.cvtColor(bgr, COLOR_BGR2GRAY)`: fixed-point 0.299 R + 0.587 G + 0.114 B.
pub fn gray(bgr: &Bgr) -> Gray {
    const SHIFT: u32 = 14;
    let (r2y, g2y, b2y) = (4899u32, 9617u32, 1868u32);
    let data = bgr
        .data
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            ((p[0] as u32 * b2y + p[1] as u32 * g2y + p[2] as u32 * r2y + (1 << (SHIFT - 1)))
                >> SHIFT) as u8
        })
        .collect();
    Gray::from_vec(bgr.w, bgr.h, 1, data)
}

/// Gray value of one BGR pixel (same arithmetic as [`gray`]).
#[inline]
pub fn gray_px(p: &[u8]) -> u8 {
    ((p[0] as u32 * 1868 + p[1] as u32 * 9617 + p[2] as u32 * 4899 + (1 << 13)) >> 14) as u8
}

struct HsvTables {
    sdiv: [i32; 256],
    hdiv180: [i32; 256],
}

static HSV_TABLES: std::sync::LazyLock<HsvTables> = std::sync::LazyLock::new(|| {
    let mut t = HsvTables {
        sdiv: [0; 256],
        hdiv180: [0; 256],
    };
    for i in 1..256 {
        t.sdiv[i] = round_even_f64((255 << 12) as f64 / i as f64) as i32;
        t.hdiv180[i] = round_even_f64((180 << 12) as f64 / (6.0 * i as f64)) as i32;
    }
    // OpenCV 5's vectorised saturation differs from the classic table for a few V
    // values; these entries are fitted to reproduce its output for every (V, V - min).
    for (v, x) in [
        (2, 522220),
        (4, 261100),
        (14, 74594),
        (18, 58007),
        (118, 8851),
        (209, 4997),
    ] {
        t.sdiv[v] = x;
    }
    t
});

/// `cv2.cvtColor(bgr, COLOR_BGR2HSV)` for 8-bit images: H in 0..180, S and V in 0..256.
/// Returns an image with 3 channels (H, S, V).
///
/// OpenCV (5.x, NEON build) converts each row in runs of 16 pixels with SIMD code and
/// the remaining pixels with scalar code, and the two compute the saturation slightly
/// differently; both are reproduced (see [`hsv_px`]).
pub fn hsv(bgr: &Bgr) -> Img<u8> {
    let mut out = Img::new(bgr.w, bgr.h, 3);
    let simd_end = bgr.w / 16 * 16;
    for y in 0..bgr.h {
        let (src, dst) = (bgr.row(y), out.row_mut(y));
        for (x, (p, o)) in src
            .as_chunks::<3>()
            .0
            .iter()
            .zip(dst.as_chunks_mut::<3>().0)
            .enumerate()
        {
            o.copy_from_slice(&hsv_px(p, x < simd_end));
        }
    }
    out
}

/// HSV of one BGR pixel (see [`hsv`]); `simd`: whether OpenCV would convert this pixel
/// in its vectorised loop (x < width / 16 * 16).
#[inline]
pub fn hsv_px(p: &[u8], simd: bool) -> [u8; 3] {
    const SHIFT: i32 = 12;
    let t = &*HSV_TABLES;
    let (b, g, r) = (p[0] as i32, p[1] as i32, p[2] as i32);
    let v = b.max(g).max(r);
    let vmin = b.min(g).min(r);
    let diff = v - vmin;
    let vr = if v == r { -1 } else { 0 };
    let vg = if v == g { -1 } else { 0 };
    let s = if simd {
        (diff * t.sdiv[v as usize] + (1 << (SHIFT - 1))) >> SHIFT
    } else if v == 0 {
        0
    } else {
        ((diff as f32 * 255.0) * (1.0 / v as f32) + 0.5).floor() as i32
    };
    let mut h = (vr & (g - b)) + (!vr & ((vg & (b - r + 2 * diff)) + ((!vg) & (r - g + 4 * diff))));
    h = (h * t.hdiv180[diff as usize] + (1 << (SHIFT - 1))) >> SHIFT;
    if h < 0 {
        h += 180;
    }
    [h.clamp(0, 255) as u8, s.clamp(0, 255) as u8, v as u8]
}

/// Invert the lightness of a BGR image, keeping its colours (OpenCV's 8-bit Lab
/// round trip with `L = 255 - L`). Floating point, not bit-exact with OpenCV (only used
/// for light-on-dark tabs, which no test case has).
pub fn invert_lightness(bgr: &Bgr) -> Bgr {
    fn to_lin(c: f64) -> f64 {
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    fn to_srgb(c: f64) -> f64 {
        if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    }
    fn f(t: f64) -> f64 {
        if t > 0.008856 {
            t.cbrt()
        } else {
            7.787 * t + 16.0 / 116.0
        }
    }
    fn finv(t: f64) -> f64 {
        if t > 0.206_893 {
            t * t * t
        } else {
            (t - 16.0 / 116.0) / 7.787
        }
    }
    let (xn, zn) = (0.950456, 1.088754);
    let mut out = bgr.clone();
    for p in out.data.as_chunks_mut::<3>().0 {
        let (b, g, r) = (
            to_lin(p[0] as f64 / 255.0),
            to_lin(p[1] as f64 / 255.0),
            to_lin(p[2] as f64 / 255.0),
        );
        let x = (0.412453 * r + 0.357580 * g + 0.180423 * b) / xn;
        let y = 0.212671 * r + 0.715160 * g + 0.072169 * b;
        let z = (0.019334 * r + 0.119193 * g + 0.950227 * b) / zn;
        let l = if y > 0.008856 {
            116.0 * y.cbrt() - 16.0
        } else {
            903.3 * y
        };
        let (a, bb) = (500.0 * (f(x) - f(y)), 200.0 * (f(y) - f(z)));
        // 8-bit L is scaled to 0..255: invert there
        let l8 = (l * 255.0 / 100.0).round().clamp(0.0, 255.0);
        let l = (255.0 - l8) * 100.0 / 255.0;
        let fy = (l + 16.0) / 116.0;
        let (fx, fz) = (fy + a / 500.0, fy - bb / 200.0);
        let y = if l > 7.9996 { fy * fy * fy } else { l / 903.3 };
        let (x, z) = (finv(fx) * xn, finv(fz) * zn);
        let r = 3.240479 * x - 1.537150 * y - 0.498535 * z;
        let g = -0.969256 * x + 1.875992 * y + 0.041556 * z;
        let b = 0.055648 * x - 0.204043 * y + 1.057311 * z;
        for (o, c) in p.iter_mut().zip([b, g, r]) {
            *o = (to_srgb(c.clamp(0.0, 1.0)) * 255.0)
                .round()
                .clamp(0.0, 255.0) as u8;
        }
    }
    out
}

// ------------------------------------------------------------------ resize

/// One entry of OpenCV's area-resize tables: source index `si` contributes `alpha` to
/// destination index `di`.
struct DecimateAlpha {
    si: usize,
    di: usize,
    alpha: f32,
}

/// OpenCV's `computeResizeAreaTab`.
fn area_tab(ssize: usize, dsize: usize, scale: f64) -> Vec<DecimateAlpha> {
    let mut tab = vec![];
    for dx in 0..dsize {
        let fsx1 = dx as f64 * scale;
        let fsx2 = fsx1 + scale;
        let cell = scale.min(ssize as f64 - fsx1);
        let mut sx1 = fsx1.ceil() as i64;
        let mut sx2 = fsx2.floor() as i64;
        sx2 = sx2.min(ssize as i64 - 1);
        sx1 = sx1.min(sx2);
        if sx1 as f64 - fsx1 > 1e-3 {
            tab.push(DecimateAlpha {
                di: dx,
                si: (sx1 - 1) as usize,
                alpha: ((sx1 as f64 - fsx1) / cell) as f32,
            });
        }
        for sx in sx1..sx2 {
            tab.push(DecimateAlpha {
                di: dx,
                si: sx as usize,
                alpha: (1.0 / cell) as f32,
            });
        }
        if fsx2 - sx2 as f64 > 1e-3 {
            tab.push(DecimateAlpha {
                di: dx,
                si: sx2 as usize,
                alpha: ((fsx2 - sx2 as f64).min(1.0).min(cell) / cell) as f32,
            });
        }
    }
    tab
}

/// `cv2.resize(img, (dw, dh), interpolation=INTER_AREA)` for 8-bit images (any number
/// of channels). Only downscaling (or equal size) is supported, which is all we need.
pub fn resize_area_u8(src: &Img<u8>, dw: usize, dh: usize) -> Img<u8> {
    if (dw, dh) == (src.w, src.h) {
        return src.clone();
    }
    let scale_x = 1.0 / (dw as f64 / src.w as f64);
    let scale_y = 1.0 / (dh as f64 / src.h as f64);
    assert!(
        scale_x >= 1.0 && scale_y >= 1.0,
        "resize_area_u8 only downscales"
    );
    let cn = src.ch;
    let (isx, isy) = (round_even_f64(scale_x), round_even_f64(scale_y));
    if (scale_x - isx as f64).abs() < f64::EPSILON && (scale_y - isy as f64).abs() < f64::EPSILON {
        return resize_area_fast_u8(src, dw, dh, isx as usize, isy as usize);
    }
    let xtab = area_tab(src.w, dw, scale_x);
    let ytab = area_tab(src.h, dh, scale_y);
    let width = dw * cn;
    let mut out = Img::new(dw, dh, cn);
    let mut buf = vec![0f32; width];
    let mut sum = vec![0f32; width];
    let mut prev_dy = ytab[0].di;
    for yt in &ytab {
        let s = src.row(yt.si);
        buf.iter_mut().for_each(|v| *v = 0.0);
        for xt in &xtab {
            for c in 0..cn {
                buf[xt.di * cn + c] += s[xt.si * cn + c] as f32 * xt.alpha;
            }
        }
        if yt.di != prev_dy {
            let d = out.row_mut(prev_dy);
            for x in 0..width {
                d[x] = sat_u8(round_even_f32(sum[x]) as i64);
                sum[x] = yt.alpha * buf[x];
            }
            prev_dy = yt.di;
        } else {
            for x in 0..width {
                sum[x] += yt.alpha * buf[x];
            }
        }
    }
    let d = out.row_mut(prev_dy);
    for x in 0..width {
        d[x] = sat_u8(round_even_f32(sum[x]) as i64);
    }
    out
}

/// OpenCV's integer-factor area resize (`resizeAreaFast`).
fn resize_area_fast_u8(src: &Img<u8>, dw: usize, dh: usize, sx: usize, sy: usize) -> Img<u8> {
    let cn = src.ch;
    let mut out = Img::new(dw, dh, cn);
    if (sx, sy) == (2, 2) {
        // the SIMD-specialised 2x2 case: (a + b + c + d + 2) >> 2
        for y in 0..dh {
            let (r0, r1) = (src.row(2 * y), src.row(2 * y + 1));
            let d = out.row_mut(y);
            for x in 0..dw {
                for c in 0..cn {
                    let i = 2 * x * cn + c;
                    let s = r0[i] as u32 + r0[i + cn] as u32 + r1[i] as u32 + r1[i + cn] as u32;
                    d[x * cn + c] = ((s + 2) >> 2) as u8;
                }
            }
        }
        return out;
    }
    let scale = 1.0f32 / (sx * sy) as f32;
    for y in 0..dh {
        for x in 0..dw {
            for c in 0..cn {
                let mut s = 0u32;
                for yy in 0..sy {
                    for xx in 0..sx {
                        s += src.at(x * sx + xx, y * sy + yy, c) as u32;
                    }
                }
                out.set(x, y, c, sat_u8(round_even_f32(s as f32 * scale) as i64));
            }
        }
    }
    out
}

/// `cv2.resize(f32_img, (dw, dh), interpolation=INTER_AREA)` for single-channel float
/// images when the result is not smaller (OpenCV then uses bilinear interpolation with
/// area-style coefficients). Used for glyph feature windows.
pub fn resize_area_up_f32(src: &Img<f32>, dw: usize, dh: usize) -> Img<f32> {
    assert_eq!(src.ch, 1);
    if (dw, dh) == (src.w, src.h) {
        return src.clone();
    }
    let inv_x = dw as f64 / src.w as f64;
    let inv_y = dh as f64 / src.h as f64;
    let (scale_x, scale_y) = (1.0 / inv_x, 1.0 / inv_y);
    assert!(
        scale_x <= 1.0 + 1e-12 || scale_y <= 1.0 + 1e-12,
        "resize_area_up_f32 is for enlarging"
    );
    if scale_x >= 1.0 && scale_y >= 1.0 {
        unreachable!("area downscale of float images is not needed");
    }
    // coefficients (OpenCV resize(), area_mode branch)
    let coefs = |dsize: usize, ssize: usize, scale: f64, inv: f64| {
        let mut ofs = Vec::with_capacity(dsize);
        let mut alpha = Vec::with_capacity(dsize);
        let mut xmax = dsize;
        for d in 0..dsize {
            let mut s = (d as f64 * scale).floor() as i64;
            let mut f = ((d + 1) as f64 - (s + 1) as f64 * inv) as f32;
            f = if f <= 0.0 { 0.0 } else { f - f.floor() };
            if s < 0 {
                f = 0.0;
                s = 0;
            }
            if s + 1 >= ssize as i64 {
                xmax = xmax.min(d);
                if s >= ssize as i64 - 1 {
                    f = 0.0;
                    s = ssize as i64 - 1;
                }
            }
            ofs.push(s as usize);
            alpha.push([1.0 - f, f]);
        }
        (ofs, alpha, xmax)
    };
    let (xofs, xalpha, xmax) = coefs(dw, src.w, scale_x, inv_x);
    let (yofs, yalpha, _) = coefs(dh, src.h, scale_y, inv_y);
    let hresize = |y: usize| -> Vec<f32> {
        let s = src.row(y);
        (0..dw)
            .map(|dx| {
                let sx = xofs[dx];
                if dx < xmax {
                    s[sx] * xalpha[dx][0] + s[sx + 1] * xalpha[dx][1]
                } else {
                    s[sx]
                }
            })
            .collect()
    };
    let mut out = Img::new(dw, dh, 1);
    for dy in 0..dh {
        let sy = yofs[dy];
        let r0 = hresize(sy);
        let r1 = hresize((sy + 1).min(src.h - 1));
        let [b0, b1] = yalpha[dy];
        for (o, (a, b)) in out.row_mut(dy).iter_mut().zip(r0.iter().zip(&r1)) {
            *o = a * b0 + b * b1;
        }
    }
    out
}

/// OpenCV's `interpolateCubic` (A = -0.75).
fn cubic_coeffs(x: f32) -> [f32; 4] {
    const A: f32 = -0.75;
    let c0 = ((A * (x + 1.0) - 5.0 * A) * (x + 1.0) + 8.0 * A) * (x + 1.0) - 4.0 * A;
    let c1 = ((A + 2.0) * x - (A + 3.0)) * x * x + 1.0;
    let c2 = ((A + 2.0) * (1.0 - x) - (A + 3.0)) * (1.0 - x) * (1.0 - x) + 1.0;
    [c0, c1, c2, 1.0 - c0 - c1 - c2]
}

/// Output size of `cv2.resize(img, None, fx=f, fy=f)`.
pub fn scaled_size(w: usize, h: usize, f: f64) -> (usize, usize) {
    (
        round_even_f64(w as f64 * f) as usize,
        round_even_f64(h as f64 * f) as usize,
    )
}

/// `cv2.resize(img, None, fx=f, fy=f, interpolation=INTER_CUBIC)` for 8-bit images:
/// fixed-point coefficients (scale 2048), replicated borders.
///
/// The vertical pass mirrors OpenCV's NEON build (arm64 wheels): runs of 16 values
/// are computed in `f32` and rounded half-to-even, the remainder of each row with the
/// scalar fixed-point formula. Differences between the two are rare ±1 grey levels.
pub fn resize_cubic_u8(src: &Img<u8>, f: f64) -> Img<u8> {
    let (dw, dh) = scaled_size(src.w, src.h, f);
    resize_cubic_u8_to(src, dw, dh, f, f)
}

/// [`resize_cubic_u8`] with explicit output size and inverse scales.
pub fn resize_cubic_u8_to(src: &Img<u8>, dw: usize, dh: usize, inv_x: f64, inv_y: f64) -> Img<u8> {
    const COEF_SCALE: f32 = 2048.0;
    let cn = src.ch;
    if (dw, dh) == (src.w, src.h) {
        return src.clone();
    }
    let (scale_x, scale_y) = (1.0 / inv_x, 1.0 / inv_y);
    let fixed = |c: [f32; 4]| c.map(|v| round_even_f32(v * COEF_SCALE).clamp(-32768, 32767));
    // horizontal coefficients
    let swidth = (src.w * cn) as i64;
    let mut xofs = vec![0i64; dw];
    let mut xalpha = vec![[0i32; 4]; dw];
    let (mut xmin, mut xmax) = (0usize, dw);
    for dx in 0..dw {
        let fx = ((dx as f64 + 0.5) * scale_x - 0.5) as f32;
        let sx = fx.floor() as i64;
        let fx = fx - sx as f32;
        if sx < 1 {
            xmin = dx + 1;
        }
        if sx + 2 >= src.w as i64 {
            xmax = xmax.min(dx);
        }
        xofs[dx] = sx;
        xalpha[dx] = fixed(cubic_coeffs(fx));
    }
    let hresize = |y: usize, out: &mut [i32]| {
        let s = src.row(y);
        for dx in 0..dw {
            let a = xalpha[dx];
            for c in 0..cn {
                let base = (xofs[dx] - 1) * cn as i64 + c as i64;
                let v = if dx >= xmin && dx < xmax {
                    let b = base as usize;
                    s[b] as i32 * a[0]
                        + s[b + cn] as i32 * a[1]
                        + s[b + 2 * cn] as i32 * a[2]
                        + s[b + 3 * cn] as i32 * a[3]
                } else {
                    (0..4)
                        .map(|j| {
                            let mut sxj = base + j as i64 * cn as i64;
                            while sxj < 0 {
                                sxj += cn as i64;
                            }
                            while sxj >= swidth {
                                sxj -= cn as i64;
                            }
                            s[sxj as usize] as i32 * a[j]
                        })
                        .sum()
                };
                out[dx * cn + c] = v;
            }
        }
    };
    let width = dw * cn;
    let mut out = Img::new(dw, dh, cn);
    let mut rows = vec![vec![0i32; width]; 4];
    let vec_end = width / 16 * 16;
    let fscale = 1.0f32 / (COEF_SCALE * COEF_SCALE);
    for dy in 0..dh {
        let fy = ((dy as f64 + 0.5) * scale_y - 0.5) as f32;
        let sy = fy.floor() as i64;
        let beta = fixed(cubic_coeffs(fy - sy as f32));
        for (k, row) in rows.iter_mut().enumerate() {
            let y = (sy - 1 + k as i64).clamp(0, src.h as i64 - 1) as usize;
            hresize(y, row);
        }
        let bf = beta.map(|b| b as f32 * fscale);
        let d = out.row_mut(dy);
        for x in 0..width {
            d[x] = if x < vec_end {
                let v = rows[0][x] as f32 * bf[0]
                    + rows[1][x] as f32 * bf[1]
                    + rows[2][x] as f32 * bf[2]
                    + rows[3][x] as f32 * bf[3];
                sat_u8(round_even_f32(v) as i64)
            } else {
                let v = rows[0][x] as i64 * beta[0] as i64
                    + rows[1][x] as i64 * beta[1] as i64
                    + rows[2][x] as i64 * beta[2] as i64
                    + rows[3][x] as i64 * beta[3] as i64;
                sat_u8((v + (1 << 21)) >> 22)
            };
        }
    }
    out
}

// ------------------------------------------------------------------ threshold

/// Otsu's threshold of an 8-bit image (OpenCV's `getThreshVal_Otsu_8u`).
pub fn otsu_threshold(img: &Gray) -> u8 {
    let mut hist = [0u64; 256];
    for &v in &img.data {
        hist[v as usize] += 1;
    }
    let scale = 1.0 / img.data.len() as f64;
    let mu = hist
        .iter()
        .enumerate()
        .map(|(i, &h)| i as f64 * h as f64)
        .sum::<f64>()
        * scale;
    let (mut mu1, mut q1) = (0.0f64, 0.0f64);
    let (mut max_sigma, mut max_val) = (0.0f64, 0u8);
    let eps = f32::EPSILON as f64;
    for (i, &h) in hist.iter().enumerate() {
        let p_i = h as f64 * scale;
        mu1 *= q1;
        q1 += p_i;
        let q2 = 1.0 - q1;
        if q1.min(q2) < eps || q1.max(q2) > 1.0 - eps {
            continue;
        }
        mu1 = (mu1 + i as f64 * p_i) / q1;
        let mu2 = (mu - q1 * mu1) / q2;
        let sigma = q1 * q2 * (mu1 - mu2) * (mu1 - mu2);
        if sigma > max_sigma {
            max_sigma = sigma;
            max_val = i as u8;
        }
    }
    max_val
}

/// `cv2.threshold(img, 0, 255, THRESH_BINARY | THRESH_OTSU)[1]`.
pub fn threshold_otsu(img: &Gray) -> Gray {
    let t = otsu_threshold(img);
    img.map(|v| if v > t { 255 } else { 0 })
}

// ------------------------------------------------------------------ borders

/// `cv2.copyMakeBorder(img, n, n, n, n, BORDER_CONSTANT, value=v)`.
pub fn pad_constant<T: Copy + Default>(img: &Img<T>, n: usize, v: T) -> Img<T> {
    let mut out = Img::filled(img.w + 2 * n, img.h + 2 * n, img.ch, v);
    for y in 0..img.h {
        let ch = img.ch;
        out.row_mut(y + n)[n * ch..(n + img.w) * ch].copy_from_slice(img.row(y));
    }
    out
}

/// Pixel at (x, y) with `BORDER_REPLICATE` semantics for out-of-range coordinates.
#[inline]
pub fn at_replicate<T: Copy + Default>(img: &Img<T>, x: i64, y: i64) -> T {
    let x = x.clamp(0, img.w as i64 - 1) as usize;
    let y = y.clamp(0, img.h as i64 - 1) as usize;
    img.get(x, y)
}

// ------------------------------------------------------------------ morphology

/// Pixel types morphology works on, with the identity elements of max and min.
pub trait MorphValue: Copy + Ord + Default + Send + Sync {
    const LOWEST: Self;
    const HIGHEST: Self;
}

impl MorphValue for bool {
    const LOWEST: Self = false;
    const HIGHEST: Self = true;
}

impl MorphValue for u8 {
    const LOWEST: Self = u8::MIN;
    const HIGHEST: Self = u8::MAX;
}

impl MorphValue for i16 {
    const LOWEST: Self = i16::MIN;
    const HIGHEST: Self = i16::MAX;
}

#[inline]
fn pick<T: Ord>(max: bool, a: T, b: T) -> T {
    if max { a.max(b) } else { a.min(b) }
}

/// Sliding max/min of `line` over windows `[i - anchor, i - anchor + k)`; pixels outside
/// the line are ignored (OpenCV's default morphology border). Van Herk / Gil-Werman:
/// O(1) per pixel whatever `k`.
fn morph_1d<T: MorphValue>(line: &[T], k: usize, anchor: usize, max: bool, out: &mut [T]) {
    let n = line.len();
    let id = if max { T::LOWEST } else { T::HIGHEST };
    // padded line: anchor identities before, k - 1 - anchor after
    let len = n + k - 1;
    let ext = |i: usize| -> T {
        if i < anchor || i >= anchor + n {
            id
        } else {
            line[i - anchor]
        }
    };
    let mut g = vec![id; len]; // prefix op within blocks of k
    let mut h = vec![id; len]; // suffix op within blocks of k
    for i in 0..len {
        g[i] = if i % k == 0 {
            ext(i)
        } else {
            pick(max, g[i - 1], ext(i))
        };
    }
    for i in (0..len).rev() {
        h[i] = if i % k == k - 1 || i == len - 1 {
            ext(i)
        } else {
            pick(max, h[i + 1], ext(i))
        };
    }
    for (i, o) in out.iter_mut().enumerate().take(n) {
        *o = pick(max, h[i], g[i + k - 1]);
    }
}

/// Dilate (`max = true`) or erode a single-channel image with a `kw` x `kh` rectangle
/// anchored at its centre (`k / 2`), like `cv2.dilate` / `cv2.erode`.
pub fn morph_rect<T: MorphValue>(img: &Img<T>, kw: usize, kh: usize, max: bool) -> Img<T> {
    assert_eq!(img.ch, 1);
    let (w, h) = (img.w, img.h);
    let mut tmp = img.clone();
    if kw > 1 {
        for y in 0..h {
            morph_1d(img.row(y), kw, kw / 2, max, tmp.row_mut(y));
        }
    }
    if kh <= 1 || h == 0 {
        return tmp;
    }
    // vertical pass, row-vectorised van Herk / Gil-Werman over padded rows
    let (k, anchor) = (kh, kh / 2);
    let id = if max { T::LOWEST } else { T::HIGHEST };
    let len = h + k - 1;
    let row =
        |i: usize| -> Option<&[T]> { (i >= anchor && i < anchor + h).then(|| tmp.row(i - anchor)) };
    let mut g = vec![id; len * w];
    let mut hh = vec![id; len * w];
    for i in 0..len {
        let start = i % k == 0;
        let (before, cur) = g.split_at_mut(i * w);
        let cur = &mut cur[..w];
        match (row(i), start) {
            (Some(r), true) => cur.copy_from_slice(r),
            (None, true) => {}
            (Some(r), false) => {
                let prev = &before[(i - 1) * w..];
                for x in 0..w {
                    cur[x] = pick(max, prev[x], r[x]);
                }
            }
            (None, false) => cur.copy_from_slice(&before[(i - 1) * w..i * w]),
        }
    }
    for i in (0..len).rev() {
        let end = i % k == k - 1 || i == len - 1;
        let (cur, after) = hh.split_at_mut((i + 1) * w);
        let cur = &mut cur[i * w..];
        match (row(i), end) {
            (Some(r), true) => cur.copy_from_slice(r),
            (None, true) => {}
            (Some(r), false) => {
                for x in 0..w {
                    cur[x] = pick(max, after[x], r[x]);
                }
            }
            (None, false) => cur.copy_from_slice(&after[..w]),
        }
    }
    let mut out = Img::new(w, h, 1);
    for y in 0..h {
        let (a, b) = (&hh[y * w..(y + 1) * w], &g[(y + k - 1) * w..(y + k) * w]);
        for (x, o) in out.row_mut(y).iter_mut().enumerate() {
            *o = pick(max, a[x], b[x]);
        }
    }
    out
}

/// `cv2.dilate(mask, np.ones((kh, kw)))`.
pub fn dilate(mask: &Mask, kw: usize, kh: usize) -> Mask {
    morph_rect(mask, kw, kh, true)
}

/// Morphological opening (erode then dilate) with a `kw` x `kh` rectangle.
pub fn open(mask: &Mask, kw: usize, kh: usize) -> Mask {
    morph_rect(&morph_rect(mask, kw, kh, false), kw, kh, true)
}

/// Morphological closing (dilate then erode) with a `kw` x `kh` rectangle.
pub fn close(mask: &Mask, kw: usize, kh: usize) -> Mask {
    morph_rect(&morph_rect(mask, kw, kh, true), kw, kh, false)
}

// ------------------------------------------------------------------ components

/// Statistics of one connected component (`cv2.connectedComponentsWithStats`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Component {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub area: i32,
}

/// Connected components of a mask (8- or 4-connectivity), background excluded. Also
/// returns the label image (0 = background, component `i` of the result has label
/// `i + 1`).
///
/// Components are ordered like OpenCV's block-based labelling (Spaghetti/BBDT scan the
/// image in 2x2 blocks): by the first 2x2 block, in raster order, that holds one of
/// their pixels. The order matters a little (ties when sorting glyphs by x).
pub fn components(mask: &Mask, eight: bool) -> (Vec<Component>, Img<u32>) {
    let (w, h) = (mask.w, mask.h);
    let mut labels = Img::<u32>::new(w, h, 1);
    let mut parent: Vec<u32> = vec![0];
    fn find(p: &mut [u32], mut x: u32) -> u32 {
        while p[x as usize] != x {
            p[x as usize] = p[p[x as usize] as usize];
            x = p[x as usize];
        }
        x
    }
    fn union(p: &mut [u32], a: u32, b: u32) -> u32 {
        let (ra, rb) = (find(p, a), find(p, b));
        let (lo, hi) = if ra < rb { (ra, rb) } else { (rb, ra) };
        p[hi as usize] = lo;
        lo
    }
    for y in 0..h {
        for x in 0..w {
            if !mask.data[y * w + x] {
                continue;
            }
            let mut neigh = [0u32; 4];
            let mut n = 0;
            let mut push = |l: u32| {
                if l != 0 {
                    neigh[n] = l;
                    n += 1;
                }
            };
            if x > 0 {
                push(labels.data[y * w + x - 1]);
            }
            if y > 0 {
                push(labels.data[(y - 1) * w + x]);
                if eight {
                    if x > 0 {
                        push(labels.data[(y - 1) * w + x - 1]);
                    }
                    if x + 1 < w {
                        push(labels.data[(y - 1) * w + x + 1]);
                    }
                }
            }
            let l = if n == 0 {
                let l = parent.len() as u32;
                parent.push(l);
                l
            } else {
                let mut l = neigh[0];
                for &m in &neigh[1..n] {
                    l = union(&mut parent, l, m);
                }
                find(&mut parent, l)
            };
            labels.data[y * w + x] = l;
        }
    }
    // flatten: consecutive labels
    let mut remap = vec![0u32; parent.len()];
    let mut next = 0;
    for i in 1..parent.len() {
        let r = find(&mut parent, i as u32) as usize;
        if r == i {
            next += 1;
            remap[i] = next;
        } else {
            remap[i] = remap[r];
        }
    }
    let mut stats = vec![(i32::MAX, i32::MAX, -1, -1, 0); next as usize];
    let mut first_block = vec![(usize::MAX, usize::MAX); next as usize];
    for y in 0..h {
        for x in 0..w {
            let l = &mut labels.data[y * w + x];
            if *l == 0 {
                continue;
            }
            *l = remap[*l as usize];
            let s = &mut stats[*l as usize - 1];
            s.0 = s.0.min(x as i32);
            s.1 = s.1.min(y as i32);
            s.2 = s.2.max(x as i32);
            s.3 = s.3.max(y as i32);
            s.4 += 1;
            let fb = &mut first_block[*l as usize - 1];
            *fb = (*fb).min((y / 2, x / 2));
        }
    }
    // reorder by first block
    let mut order: Vec<usize> = (0..next as usize).collect();
    order.sort_by_key(|&i| first_block[i]);
    let mut rank = vec![0u32; next as usize + 1];
    for (r, &i) in order.iter().enumerate() {
        rank[i + 1] = r as u32 + 1;
    }
    for l in labels.data.iter_mut().filter(|l| **l != 0) {
        *l = rank[*l as usize];
    }
    let comps = order
        .into_iter()
        .map(|i| stats[i])
        .map(|(x0, y0, x1, y1, area)| Component {
            x: x0,
            y: y0,
            w: x1 - x0 + 1,
            h: y1 - y0 + 1,
            area,
        })
        .collect();
    (comps, labels)
}

// ------------------------------------------------------------------ statistics

/// `np.median` of values (mean of the two middle values for an even count).
pub fn median<T: Copy + Into<f64>>(values: &[T]) -> f64 {
    let mut v: Vec<f64> = values.iter().map(|&x| x.into()).collect();
    median_mut(&mut v)
}

/// `np.median`, sorting the given buffer in place. NaN for an empty slice.
pub fn median_mut(v: &mut [f64]) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    let n = v.len();
    v.sort_by(f64::total_cmp);
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

/// Median of 8-bit values via a histogram (fast path for large images).
pub fn median_u8(values: impl IntoIterator<Item = u8>) -> f64 {
    let mut hist = [0usize; 256];
    let mut n = 0;
    for v in values {
        hist[v as usize] += 1;
        n += 1;
    }
    if n == 0 {
        return f64::NAN;
    }
    let nth = |k: usize| {
        let mut acc = 0;
        for (i, &c) in hist.iter().enumerate() {
            acc += c;
            if acc > k {
                return i as f64;
            }
        }
        255.0
    };
    if n % 2 == 1 {
        nth(n / 2)
    } else {
        (nth(n / 2 - 1) + nth(n / 2)) / 2.0
    }
}

/// `np.diff` of a slice.
pub fn diff(v: &[f64]) -> Vec<f64> {
    v.windows(2).map(|w| w[1] - w[0]).collect()
}
