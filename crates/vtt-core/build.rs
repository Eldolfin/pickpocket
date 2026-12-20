//! Links libtesseract (found with pkg-config) when the `tesseract` feature is on.

fn main() {
    if std::env::var_os("CARGO_FEATURE_TESSERACT").is_some() {
        pkg_config::Config::new()
            .atleast_version("4.0")
            .probe("tesseract")
            .expect("libtesseract not found (install tesseract, e.g. `brew install tesseract` or `apt install libtesseract-dev`), or build without the `tesseract` feature");
    }
}
