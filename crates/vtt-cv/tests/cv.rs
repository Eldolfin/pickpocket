//! The OpenCV ports in `vtt_core::cv` against values dumped from OpenCV 5
//! (`tests/data/cv.json`, frozen: made by the former Python tool's
//! `scripts/dump_cv_vectors.py`, see the git history).

use serde_json::Value;
use std::sync::LazyLock;
use vtt_core::cv;
use vtt_core::image::Img;

static DATA: LazyLock<Value> = LazyLock::new(|| {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/cv.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
});

fn arr(v: &Value) -> (Vec<usize>, Vec<f64>) {
    let shape = v["shape"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_u64().unwrap() as usize)
        .collect();
    let data = v["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect();
    (shape, data)
}

fn img<T: Copy + Default>(v: &Value, conv: impl Fn(f64) -> T) -> Img<T> {
    let (s, d) = arr(v);
    let ch = if s.len() == 3 { s[2] } else { 1 };
    Img::from_vec(s[1], s[0], ch, d.into_iter().map(conv).collect())
}

fn u8img(v: &Value) -> Img<u8> {
    img(v, |x| x as u8)
}

fn mask(v: &Value) -> Img<bool> {
    img(v, |x| x != 0.0)
}

/// Number of differing values (and the max abs difference).
fn mismatches(a: &Img<u8>, b: &Img<u8>) -> (usize, i32) {
    assert_eq!((a.w, a.h, a.ch), (b.w, b.h, b.ch), "shape");
    let n = a.data.iter().zip(&b.data).filter(|(x, y)| x != y).count();
    let m = a
        .data
        .iter()
        .zip(&b.data)
        .map(|(&x, &y)| (x as i32 - y as i32).abs())
        .max()
        .unwrap_or(0);
    (n, m)
}

#[test]
fn gray_and_hsv() {
    let bgr = u8img(&DATA["bgr"]);
    assert_eq!(cv::gray(&bgr), u8img(&DATA["gray"]));
    for (src, want) in [("bgr", "hsv"), ("hsv_all_src", "hsv_all")] {
        let src = u8img(&DATA[src]);
        let (got, want) = (cv::hsv(&src), u8img(&DATA[want]));
        let bad: Vec<_> = (0..src.data.len() / 3)
            .filter(|i| got.data[3 * i..3 * i + 3] != want.data[3 * i..3 * i + 3])
            .map(|i| {
                (
                    &src.data[3 * i..3 * i + 3],
                    &got.data[3 * i..3 * i + 3],
                    &want.data[3 * i..3 * i + 3],
                )
            })
            .take(5)
            .collect();
        assert!(bad.is_empty(), "(bgr, got, want): {bad:?}");
    }
}

#[test]
fn resize_area() {
    for case in DATA["area"].as_array().unwrap() {
        let src = u8img(&case["src"]);
        let got = cv::resize_area_u8(
            &src,
            case["dw"].as_u64().unwrap() as usize,
            case["dh"].as_u64().unwrap() as usize,
        );
        assert_eq!(
            mismatches(&got, &u8img(&case["out"])),
            (0, 0),
            "{}x{}",
            src.w,
            src.h
        );
    }
}

#[test]
fn resize_area_up_float() {
    for case in DATA["area_up"].as_array().unwrap() {
        let src = img(&case["src"], |x| x as f32);
        let want = img(&case["out"], |x| x as f32);
        let got = cv::resize_area_up_f32(&src, 20, 26);
        let err = got
            .data
            .iter()
            .zip(&want.data)
            .map(|(a, b)| (a - b).abs())
            .fold(0f32, f32::max);
        assert!(err < 1e-3, "{}x{}: max error {err}", src.w, src.h);
    }
}

#[test]
fn resize_cubic() {
    for case in DATA["cubic"].as_array().unwrap() {
        let src = u8img(&case["src"]);
        let got = cv::resize_cubic_u8(&src, case["f"].as_f64().unwrap());
        assert_eq!(
            mismatches(&got, &u8img(&case["out"])),
            (0, 0),
            "{}x{}x{} f={}",
            src.w,
            src.h,
            src.ch,
            case["f"]
        );
    }
}

#[test]
fn otsu() {
    for case in DATA["otsu"].as_array().unwrap() {
        let src = u8img(&case["src"]);
        assert_eq!(cv::otsu_threshold(&src) as f64, case["t"].as_f64().unwrap());
        assert_eq!(cv::threshold_otsu(&src), u8img(&case["out"]));
    }
}

#[test]
fn morphology() {
    let m = mask(&DATA["mask"]);
    assert_eq!(cv::open(&m, 4, 1), mask(&DATA["open_h"]));
    assert_eq!(cv::open(&m, 1, 3), mask(&DATA["open_v"]));
    assert_eq!(cv::close(&m, 1, 3), mask(&DATA["close_31"]));
    assert_eq!(cv::dilate(&m, 3, 3), mask(&DATA["dilate_33"]));
    let g = img(&DATA["g16"], |x| x as i16);
    assert_eq!(
        cv::morph_rect(&g, 9, 9, true),
        img(&DATA["dilate_99"], |x| x as i16)
    );
}

#[test]
fn connected_components() {
    let m = mask(&DATA["mask"]);
    for (conn, key) in [(false, "cc4"), (true, "cc8")] {
        let (_, d) = arr(&DATA[key]);
        let mut want: Vec<[i32; 5]> = d
            .chunks(5)
            .map(|c| {
                [
                    c[0] as i32,
                    c[1] as i32,
                    c[2] as i32,
                    c[3] as i32,
                    c[4] as i32,
                ]
            })
            .collect();
        let (comps, _) = cv::components(&m, conn);
        let mut got: Vec<[i32; 5]> = comps.iter().map(|c| [c.x, c.y, c.w, c.h, c.area]).collect();
        want.sort();
        got.sort();
        assert_eq!(got, want, "{key}");
    }
}
