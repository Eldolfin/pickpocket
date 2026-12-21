//! Tesseract through its C API, in-process (no subprocess per glyph): a pool of engines per configuration (engines are neither
//! thread-safe nor cheap to initialise), with adaptive learning off so results don't
//! depend on the order in which images are read.
//!
//! Note: results depend slightly on the tesseract version (e.g. 5.5.4, which made the
//! test cases' expected outputs, and 5.5.5 read a few glyphs differently).

use super::{Ocr, OcrError, Psm};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::sync::Mutex;
use vtt_cv::image::Gray;

#[allow(non_camel_case_types)]
type TessBaseAPI = c_void;

unsafe extern "C" {
    fn TessBaseAPICreate() -> *mut TessBaseAPI;
    fn TessBaseAPIDelete(handle: *mut TessBaseAPI);
    fn TessBaseAPIInit3(
        handle: *mut TessBaseAPI,
        datapath: *const c_char,
        language: *const c_char,
    ) -> c_int;
    fn TessBaseAPISetPageSegMode(handle: *mut TessBaseAPI, mode: c_int);
    fn TessBaseAPISetVariable(
        handle: *mut TessBaseAPI,
        name: *const c_char,
        value: *const c_char,
    ) -> c_int;
    fn TessBaseAPISetImage(
        handle: *mut TessBaseAPI,
        imagedata: *const u8,
        width: c_int,
        height: c_int,
        bytes_per_pixel: c_int,
        bytes_per_line: c_int,
    );
    fn TessBaseAPIGetUTF8Text(handle: *mut TessBaseAPI) -> *mut c_char;
    fn TessDeleteText(text: *const c_char);
    fn TessVersion() -> *const c_char;
}

/// The linked libtesseract's version, e.g. "5.5.5".
pub fn version() -> String {
    // SAFETY: returns a pointer to a static NUL-terminated string.
    unsafe { CStr::from_ptr(TessVersion()).to_string_lossy().into_owned() }
}

/// The tessdata directory, checked to hold usable `eng` data (what [`Tesseract::new`]
/// needs).
pub fn eng_data() -> Result<String, OcrError> {
    let dir = tessdata()?;
    let datapath = CString::new(dir.clone()).map_err(|e| OcrError::Tesseract(e.to_string()))?;
    Engine::new(&datapath, Psm::Line, "")?;
    Ok(dir)
}

/// An initialised engine (used by one thread at a time).
struct Engine(*mut TessBaseAPI);

// SAFETY: a TessBaseAPI may move between threads as long as it is not used
// concurrently, which the pool guarantees (an engine is checked out while in use).
unsafe impl Send for Engine {}

impl Engine {
    fn new(datapath: &CStr, psm: Psm, whitelist: &str) -> Result<Self, OcrError> {
        // SAFETY: plain C API calls on a handle we own; strings outlive the calls.
        unsafe {
            let h = TessBaseAPICreate();
            let engine = Engine(h);
            if TessBaseAPIInit3(h, datapath.as_ptr(), c"eng".as_ptr()) != 0 {
                return Err(OcrError::Tesseract(format!(
                    "could not initialise with tessdata {datapath:?}"
                )));
            }
            TessBaseAPISetPageSegMode(h, psm as c_int);
            TessBaseAPISetVariable(h, c"classify_enable_learning".as_ptr(), c"0".as_ptr());
            // no debug chatter ("Image too small to scale!!") on stderr
            let null = if cfg!(windows) { c"NUL" } else { c"/dev/null" };
            TessBaseAPISetVariable(h, c"debug_file".as_ptr(), null.as_ptr());
            if !whitelist.is_empty() {
                let wl = CString::new(whitelist).expect("whitelist without NUL");
                TessBaseAPISetVariable(h, c"tessedit_char_whitelist".as_ptr(), wl.as_ptr());
            }
            Ok(engine)
        }
    }

    fn read(&self, img: &Gray) -> String {
        assert_eq!(img.ch, 1);
        if img.is_empty() {
            return String::new();
        }
        // SAFETY: the image buffer outlives the recognition (GetUTF8Text runs it).
        unsafe {
            TessBaseAPISetImage(
                self.0,
                img.data.as_ptr(),
                img.w as c_int,
                img.h as c_int,
                1,
                img.w as c_int,
            );
            let p = TessBaseAPIGetUTF8Text(self.0);
            if p.is_null() {
                return String::new();
            }
            let text = CStr::from_ptr(p).to_string_lossy().trim().to_string();
            TessDeleteText(p);
            text
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        // SAFETY: the handle came from TessBaseAPICreate and is dropped once.
        unsafe { TessBaseAPIDelete(self.0) }
    }
}

type Key = (Psm, String);

/// Tesseract with the `eng` model of the installed tessdata.
pub struct Tesseract {
    datapath: CString,
    /// Idle engines per configuration.
    pool: Mutex<HashMap<Key, Vec<Engine>>>,
}

impl Tesseract {
    pub fn new() -> Result<Self, OcrError> {
        let datapath = CString::new(tessdata()?).map_err(|e| OcrError::Tesseract(e.to_string()))?;
        // fail early (and once) if the language data is missing
        let probe = Engine::new(&datapath, Psm::Line, "")?;
        let pool = HashMap::from([((Psm::Line, String::new()), vec![probe])]);
        Ok(Self {
            datapath,
            pool: Mutex::new(pool),
        })
    }
}

impl Ocr for Tesseract {
    fn read(&self, img: &Gray, psm: Psm, whitelist: &str) -> String {
        let key = (psm, whitelist.to_string());
        let idle = self
            .pool
            .lock()
            .expect("pool")
            .get_mut(&key)
            .and_then(Vec::pop);
        let engine = match idle {
            Some(e) => e,
            None => {
                Engine::new(&self.datapath, psm, whitelist).expect("tesseract initialised before")
            }
        };
        let text = engine.read(img);
        self.pool
            .lock()
            .expect("pool")
            .entry(key)
            .or_default()
            .push(engine);
        text
    }
}

/// `TESSDATA_PREFIX`, or the language data directory of the installed `tesseract` CLI.
fn tessdata() -> Result<String, OcrError> {
    if let Ok(p) = std::env::var("TESSDATA_PREFIX") {
        return Ok(p);
    }
    let out = std::process::Command::new("tesseract")
        .arg("--list-langs")
        .output()
        .map_err(|e| {
            OcrError::Tesseract(format!(
                "could not run `tesseract --list-langs` ({e}); set TESSDATA_PREFIX"
            ))
        })?;
    let text = String::from_utf8_lossy(&out.stdout);
    let start = text.find('"').ok_or_else(|| {
        OcrError::Tesseract("could not locate tessdata; set TESSDATA_PREFIX".into())
    })?;
    let rest = &text[start + 1..];
    let end = rest
        .find('"')
        .ok_or_else(|| OcrError::Tesseract("could not locate tessdata".into()))?;
    Ok(rest[..end].to_string())
}
