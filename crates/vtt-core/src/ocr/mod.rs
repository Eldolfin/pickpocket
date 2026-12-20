//! OCR engines behind one small trait.
//!
//! The pipeline only asks an engine to read short things on clean, binarised crops:
//! single glyphs (`Psm::Char`/`Psm::Word`), bar numbers, chord names and section labels
//! (`Psm::Line`), optionally restricted to a character whitelist. Digits don't depend
//! much on the engine: OCR only seeds labels, a nearest-neighbour vote over the whole
//! video decides (see [`crate::glyphs`]).

use crate::image::Gray;

#[cfg(feature = "ocrs")]
pub mod ocrs;
#[cfg(feature = "tesseract")]
pub mod tesseract;

/// Tesseract page segmentation modes we use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Psm {
    /// A single text line (7).
    Line = 7,
    /// A single word (8).
    Word = 8,
    /// A single character (10).
    Char = 10,
}

/// A text recogniser. Implementations must be usable from several threads at once.
pub trait Ocr: Send + Sync {
    /// The text in an 8-bit grayscale image (dark text on white), trimmed.
    fn read(&self, img: &Gray, psm: Psm, whitelist: &str) -> String;
}

/// Memoises another engine: identical images are read once. Results are unchanged
/// (engines are deterministic); useful where the same image recurs, e.g. a section
/// label binarised from several frames of the same page.
pub struct Cached<'a> {
    inner: &'a dyn Ocr,
    cache: std::sync::Mutex<std::collections::HashMap<CacheKey, String>>,
}

/// (mode, whitelist, image width, image bytes).
type CacheKey = (Psm, String, usize, Vec<u8>);

impl<'a> Cached<'a> {
    pub fn new(inner: &'a dyn Ocr) -> Self {
        Self {
            inner,
            cache: Default::default(),
        }
    }
}

impl Cached<'_> {
    /// Number of distinct images read so far.
    pub fn len(&self) -> usize {
        self.cache.lock().expect("cache").len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Ocr for Cached<'_> {
    fn read(&self, img: &Gray, psm: Psm, whitelist: &str) -> String {
        let key = (psm, whitelist.to_string(), img.w, img.data.clone());
        if let Some(t) = self.cache.lock().expect("cache").get(&key) {
            return t.clone();
        }
        let t = self.inner.read(img, psm, whitelist);
        self.cache.lock().expect("cache").insert(key, t.clone());
        t
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OcrError {
    #[error("no OCR engine {0:?} in this build (features: `tesseract`, `ocrs`)")]
    NoEngine(String),
    #[error("{0}")]
    Tesseract(String),
}

/// The engine named by `$VTT_OCR` (`tesseract` or `ocrs`), else tesseract when built
/// in, else ocrs.
pub fn default_engine() -> Result<Box<dyn Ocr>, OcrError> {
    let name = std::env::var("VTT_OCR").unwrap_or_default();
    engine(&name)
}

/// An engine by name ("" = the default).
pub fn engine(name: &str) -> Result<Box<dyn Ocr>, OcrError> {
    match name {
        #[cfg(feature = "tesseract")]
        "" | "tesseract" => Ok(Box::new(tesseract::Tesseract::new()?)),
        #[cfg(feature = "ocrs")]
        "ocrs" => Ok(Box::new(ocrs::Ocrs::new()?)),
        #[cfg(all(feature = "ocrs", not(feature = "tesseract")))]
        "" => Ok(Box::new(ocrs::Ocrs::new()?)),
        other => Err(OcrError::NoEngine(other.to_string())),
    }
}
