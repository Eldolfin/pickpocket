//! [ocrs](https://github.com/robertknight/ocrs): pure Rust OCR with neural models
//! (run with `rten`). The models (~12 MB) are fetched into the cache directory on first
//! use, or taken from `$VTT_OCRS_MODELS` (a directory with `text-recognition.onnx`).
//!
//! Our images are already single lines/glyphs, so text detection is skipped: the whole
//! image is recognised as one line. Whitelists map to ocrs' `allowed_chars` (one engine
//! per whitelist). ocrs has no page segmentation modes; to keep the "two readings must
//! agree" seeding of digit templates meaningful, [`Psm::Word`] reads the image with a
//! wider margin than [`Psm::Char`].

use super::{Ocr, OcrError, Psm};
use ocrs::{ImageSource, OcrEngine, OcrEngineParams};
use rten_imageproc::{RectF, RotatedRect};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use vtt_cv as cv;
use vtt_cv::image::Gray;

pub struct Ocrs {
    model: PathBuf,
    engines: Mutex<HashMap<String, std::sync::Arc<OcrEngine>>>,
}

impl Ocrs {
    pub fn new() -> Result<Self, OcrError> {
        let model = model_path()?;
        let me = Self {
            model,
            engines: Mutex::new(HashMap::new()),
        };
        me.engine("")?;
        Ok(me)
    }

    fn engine(&self, whitelist: &str) -> Result<std::sync::Arc<OcrEngine>, OcrError> {
        if let Some(e) = self.engines.lock().expect("engines").get(whitelist) {
            return Ok(e.clone());
        }
        let err = |e: &dyn std::fmt::Display| OcrError::Tesseract(format!("ocrs: {e}"));
        let model = rten::Model::load_file(&self.model).map_err(|e| err(&e))?;
        let engine = OcrEngine::new(OcrEngineParams {
            recognition_model: Some(model),
            allowed_chars: (!whitelist.is_empty()).then(|| whitelist.to_string()),
            ..Default::default()
        })
        .map_err(|e| err(&e))?;
        let engine = std::sync::Arc::new(engine);
        self.engines
            .lock()
            .expect("engines")
            .insert(whitelist.to_string(), engine.clone());
        Ok(engine)
    }
}

impl Ocr for Ocrs {
    fn read(&self, img: &Gray, psm: Psm, whitelist: &str) -> String {
        let img = if psm == Psm::Word {
            cv::pad_constant(img, 20, 255)
        } else {
            img.clone()
        };
        if img.is_empty() {
            return String::new();
        }
        let Ok(engine) = self.engine(whitelist) else {
            return String::new();
        };
        let Ok(source) = ImageSource::from_bytes(&img.data, (img.w as u32, img.h as u32)) else {
            return String::new();
        };
        let Ok(input) = engine.prepare_input(source) else {
            return String::new();
        };
        let line = vec![RotatedRect::from_rect(RectF::from_tlbr(
            0.0,
            0.0,
            img.h as f32,
            img.w as f32,
        ))];
        match engine.recognize_text(&input, &[line]) {
            Ok(lines) => lines
                .into_iter()
                .flatten()
                .map(|l| l.to_string())
                .collect::<Vec<_>>()
                .join(" ")
                .trim()
                .to_string(),
            Err(_) => String::new(),
        }
    }
}

/// `text-recognition.onnx`, fetched with curl on first use.
fn model_path() -> Result<PathBuf, OcrError> {
    let dir = std::env::var_os("VTT_OCRS_MODELS")
        .map(PathBuf::from)
        .unwrap_or_else(|| vtt_download::cache_dir().join("ocrs"));
    let path = dir.join("text-recognition.onnx");
    if !path.exists() {
        std::fs::create_dir_all(&dir).map_err(|e| OcrError::Tesseract(e.to_string()))?;
        let url = "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx";
        let tmp = path.with_extension("part");
        let ok = std::process::Command::new("curl")
            .args(["-fsSL", "-o"])
            .arg(&tmp)
            .arg(url)
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            return Err(OcrError::Tesseract(format!("could not download {url}")));
        }
        std::fs::rename(&tmp, &path).map_err(|e| OcrError::Tesseract(e.to_string()))?;
    }
    Ok(path)
}
