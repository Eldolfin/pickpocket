//! A minimal interleaved image container (row-major, `ch` channels per pixel) plus
//! loading/saving through the `image` crate.
//!
//! Colour images are kept in **BGR** order, like OpenCV, so the ported kernels in
//! [`crate::cv`] read exactly like their OpenCV originals.

use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Img<T> {
    pub w: usize,
    pub h: usize,
    pub ch: usize,
    pub data: Vec<T>,
}

/// 8-bit BGR image.
pub type Bgr = Img<u8>;
/// 8-bit single-channel image.
pub type Gray = Img<u8>;
/// Binary mask (one `bool` per pixel).
pub type Mask = Img<bool>;

impl<T: Copy + Default> Img<T> {
    pub fn new(w: usize, h: usize, ch: usize) -> Self {
        Self::filled(w, h, ch, T::default())
    }

    pub fn filled(w: usize, h: usize, ch: usize, v: T) -> Self {
        Self {
            w,
            h,
            ch,
            data: vec![v; w * h * ch],
        }
    }

    pub fn from_vec(w: usize, h: usize, ch: usize, data: Vec<T>) -> Self {
        assert_eq!(data.len(), w * h * ch, "image data size");
        Self { w, h, ch, data }
    }

    /// Value of channel `c` at (x, y).
    #[inline]
    pub fn at(&self, x: usize, y: usize, c: usize) -> T {
        self.data[(y * self.w + x) * self.ch + c]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, c: usize, v: T) {
        self.data[(y * self.w + x) * self.ch + c] = v;
    }

    /// Single-channel value at (x, y).
    #[inline]
    pub fn get(&self, x: usize, y: usize) -> T {
        self.data[y * self.w + x]
    }

    /// All channels of the pixel at (x, y).
    #[inline]
    pub fn px(&self, x: usize, y: usize) -> &[T] {
        let i = (y * self.w + x) * self.ch;
        &self.data[i..i + self.ch]
    }

    pub fn row(&self, y: usize) -> &[T] {
        &self.data[y * self.w * self.ch..(y + 1) * self.w * self.ch]
    }

    pub fn row_mut(&mut self, y: usize) -> &mut [T] {
        let n = self.w * self.ch;
        &mut self.data[y * n..(y + 1) * n]
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// Sub-image `[x0, x1) x [y0, y1)`, clipped to the image (like numpy slicing with
    /// non-negative bounds).
    pub fn crop(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> Self {
        let cx = |v: i64| v.clamp(0, self.w as i64) as usize;
        let cy = |v: i64| v.clamp(0, self.h as i64) as usize;
        let (x0, x1, y0, y1) = (cx(x0), cx(x1), cy(y0), cy(y1));
        let (w, h) = (x1.saturating_sub(x0), y1.saturating_sub(y0));
        let mut data = Vec::with_capacity(w * h * self.ch);
        for y in y0..y0 + h {
            data.extend_from_slice(&self.row(y)[x0 * self.ch..(x0 + w) * self.ch]);
        }
        Self::from_vec(w, h, self.ch, data)
    }

    /// Rows `[y0, y1)` (clipped), all columns.
    pub fn rows(&self, y0: i64, y1: i64) -> Self {
        self.crop(0, y0, self.w as i64, y1)
    }

    pub fn map<U: Copy + Default>(&self, f: impl Fn(T) -> U) -> Img<U> {
        Img::from_vec(
            self.w,
            self.h,
            self.ch,
            self.data.iter().map(|&v| f(v)).collect(),
        )
    }

    /// Stack images (same width and channels) vertically.
    pub fn vstack(parts: &[Self]) -> Self {
        let Some(first) = parts.first() else {
            return Self::new(0, 0, 1);
        };
        let mut data = vec![];
        for p in parts {
            assert_eq!((p.w, p.ch), (first.w, first.ch), "vstack shapes");
            data.extend_from_slice(&p.data);
        }
        let h = parts.iter().map(|p| p.h).sum();
        Self::from_vec(first.w, h, first.ch, data)
    }
}

impl Mask {
    /// Number of set pixels.
    pub fn count(&self) -> usize {
        self.data.iter().filter(|&&b| b).count()
    }

    /// Fraction of set pixels.
    pub fn mean(&self) -> f64 {
        if self.data.is_empty() {
            return f64::NAN;
        }
        self.count() as f64 / self.data.len() as f64
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ImageError {
    #[error("{path}: {source}")]
    Codec {
        path: String,
        source: image::ImageError,
    },
}

/// Load any supported image file as BGR.
pub fn load_bgr(path: &Path) -> Result<Bgr, ImageError> {
    let img = image::open(path).map_err(|source| ImageError::Codec {
        path: path.display().to_string(),
        source,
    })?;
    let rgb = img.to_rgb8();
    let (w, h) = rgb.dimensions();
    let mut data = rgb.into_raw();
    for px in data.as_chunks_mut::<3>().0 {
        px.swap(0, 2);
    }
    Ok(Bgr::from_vec(w as usize, h as usize, 3, data))
}

/// Save a BGR (or gray) image; the format follows the extension. `quality` is used
/// for JPEG.
pub fn save(img: &Img<u8>, path: &Path, quality: u8) -> Result<(), ImageError> {
    let err = |source| ImageError::Codec {
        path: path.display().to_string(),
        source,
    };
    let (w, h) = (img.w as u32, img.h as u32);
    let buf: image::DynamicImage = match img.ch {
        1 => image::GrayImage::from_raw(w, h, img.data.clone())
            .expect("size")
            .into(),
        3 => {
            let mut rgb = img.data.clone();
            for px in rgb.as_chunks_mut::<3>().0 {
                px.swap(0, 2);
            }
            image::RgbImage::from_raw(w, h, rgb).expect("size").into()
        }
        n => panic!("cannot save {n}-channel image"),
    };
    let is_jpeg = path
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg"));
    if is_jpeg {
        let file = std::fs::File::create(path).map_err(|e| err(e.into()))?;
        let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(
            std::io::BufWriter::new(file),
            quality,
        );
        buf.to_rgb8().write_with_encoder(enc).map_err(err)
    } else {
        buf.save(path).map_err(err)
    }
}

/// Python slice semantics for `seq[start:stop]` on a sequence of length `len`
/// (negative indices count from the end, out-of-range bounds are clipped). Returns the
/// half-open range, empty when `stop <= start` after normalisation.
pub fn py_slice(start: i64, stop: i64, len: usize) -> (usize, usize) {
    let n = len as i64;
    let norm = |i: i64| if i < 0 { (i + n).max(0) } else { i.min(n) };
    let (a, b) = (norm(start), norm(stop));
    (a as usize, b.max(a) as usize)
}

impl<T: Copy + Default> Img<T> {
    /// `img[y0:y1, x0:x1]` with Python slice semantics (see [`py_slice`]).
    pub fn py_crop(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> Self {
        let (x0, x1) = py_slice(x0, x1, self.w);
        let (y0, y1) = py_slice(y0, y1, self.h);
        self.crop(x0 as i64, y0 as i64, x1 as i64, y1 as i64)
    }

    /// `img[y0:y1]` with Python slice semantics.
    pub fn py_rows(&self, y0: i64, y1: i64) -> Self {
        self.py_crop(0, y0, self.w as i64, y1)
    }
}
