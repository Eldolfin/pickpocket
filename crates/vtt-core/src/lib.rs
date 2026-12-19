//! video-to-tab core: a YouTube guitar tutorial with an on-screen tab -> tab text ->
//! Typst/PDF.
//!
//! Every stage is a function over plain data, as in the Python implementation:
//! `download -> extract_pages -> read_strips -> merge_bars -> format_tab -> to_typst -> compile`.

pub mod model;
pub mod tabtext;
pub mod typst;
