//! Friendly error messages: the common failures (no tab in the video, yt-dlp blocked
//! or outdated, ffmpeg/tesseract missing, ...) mapped to a short message and a hint on
//! what to do, keeping the raw error as details.
//!
//! Errors reach the CLI and the UI as text (yt-dlp's stderr, ffmpeg's, ...), so this
//! works on the message.

use serde::Serialize;
use std::fmt;

/// An error explained for humans.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Explained {
    /// What went wrong, in one sentence.
    pub message: String,
    /// What to do about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hint: Option<String>,
    /// The raw error, when it says more than the message.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
}

impl fmt::Display for Explained {
    /// Message, hint and details on separate lines.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)?;
        if let Some(h) = &self.hint {
            write!(f, "\nHint: {h}")?;
        }
        if let Some(d) = &self.details {
            write!(f, "\n\nDetails: {d}")?;
        }
        Ok(())
    }
}

/// Shown when no tab was found (error or empty page list).
pub const NO_TAB: &str = "No guitar tab found in this video.";
pub const NO_TAB_HINT: &str = "video-to-tab needs a tab (6-line staff with fret numbers) shown on screen, \
    flipping page by page. Videos with only a fretboard, standard notation or a tab shown on paper are \
    not supported.";

/// Warning for tabs that scroll instead of flipping pages.
pub const SCROLLING_TAB: &str = "The tab seems to scroll continuously instead of flipping pages: this layout \
    is not supported yet, expect duplicated or garbled bars. Fix them in the editor, or try another \
    video of the song whose tab changes page by page.";

const YTDLP_UPDATE: &str = "yt-dlp is probably outdated (YouTube changes often): update it \
    (`yt-dlp -U`, `brew upgrade yt-dlp` or `pip install -U yt-dlp`), or delete the copy in \
    ~/.cache/video-to-tab/ to fetch the latest one. Then try again.";

/// One known failure: any of `needles` (lowercase) in the lowercased error.
struct Rule {
    needles: &'static [&'static str],
    message: &'static str,
    hint: &'static str,
}

const RULES: &[Rule] = &[
    // --- missing programs
    Rule {
        needles: &["could not run ffprobe", "could not run ffmpeg"],
        message: "ffmpeg is not installed (or not on the PATH).",
        hint: "Install ffmpeg (`brew install ffmpeg` / `apt install ffmpeg`), which also provides \
               ffprobe, then try again.",
    },
    Rule {
        needles: &[
            "tesseract --list-langs",
            "could not locate tessdata",
            "could not initialise with tessdata",
        ],
        message: "Tesseract (the OCR engine) or its English data was not found.",
        hint: "Install it (`brew install tesseract` / `apt install tesseract-ocr`), or point \
               TESSDATA_PREFIX at the directory holding eng.traineddata.",
    },
    Rule {
        needles: &["no ocr engine"],
        message: "This OCR engine is not available in this build.",
        hint: "Use the default engine (tesseract), or rebuild with the matching cargo feature.",
    },
    Rule {
        needles: &["yt-dlp not found"],
        message: "yt-dlp (the YouTube downloader) is missing and could not be fetched.",
        hint: "Install it (`brew install yt-dlp` / `pip install yt-dlp`) or set VTT_YTDLP to its path; \
               fetching it automatically needs curl and network access.",
    },
    Rule {
        needles: &[
            "no supported javascript runtime",
            "js runtime",
            "install deno",
        ],
        message: "yt-dlp needs a JavaScript runtime to download from YouTube.",
        hint: "Install deno (`brew install deno` / https://deno.com), then try again.",
    },
    // --- no tab
    Rule {
        needles: &["could not find a guitar tab", "no tab found"],
        message: NO_TAB,
        hint: NO_TAB_HINT,
    },
    // --- the video itself
    Rule {
        needles: &[
            "private video",
            "video unavailable",
            "this video has been removed",
            "this video is not available",
            "members-only",
            "join this channel",
        ],
        message: "This video is not available (private, removed or members-only).",
        hint: "Check that the link opens in a browser without being signed in.",
    },
    Rule {
        needles: &[
            "confirm your age",
            "age-restricted",
            "inappropriate for some users",
        ],
        message: "This video is age-restricted: YouTube won't serve it without signing in.",
        hint: "Try another video of the song.",
    },
    Rule {
        needles: &["is not a valid url", "unsupported url"],
        message: "That doesn't look like a YouTube video link.",
        hint: "Paste the address of a video, like https://www.youtube.com/watch?v=...",
    },
    // --- YouTube blocking us
    Rule {
        needles: &[
            "sign in to confirm",
            "not a bot",
            "http error 429",
            "too many requests",
        ],
        message: "YouTube is blocking downloads from this machine for now.",
        hint: "Wait a while (YouTube rate-limits repeated requests) and update yt-dlp \
               (`yt-dlp -U`). Videos downloaded before still work offline.",
    },
    // --- yt-dlp outdated
    Rule {
        needles: &[
            "http error 403",
            "unable to extract",
            "nsig extraction failed",
            "signature extraction failed",
            "requested format is not available",
            "please report this issue",
            "update to the latest version",
            "yt-dlp -u",
            "no video info printed",
            "no file name in video info",
        ],
        message: "yt-dlp could not download the video.",
        hint: YTDLP_UPDATE,
    },
    // --- network
    Rule {
        needles: &[
            "failed to resolve",
            "name or service not known",
            "nodename nor servname",
            "temporary failure in name resolution",
            "network is unreachable",
            "connection refused",
            "timed out",
        ],
        message: "Could not reach YouTube.",
        hint: "Check the internet connection and try again.",
    },
    // --- broken video file
    Rule {
        needles: &["ffprobe:", "ffmpeg:", "no video stream"],
        message: "The downloaded video could not be decoded.",
        hint: "Delete the song and try again to download it afresh; if it persists, update ffmpeg.",
    },
];

/// The error explained. Unknown errors are passed through as the message.
pub fn explain(raw: &str) -> Explained {
    let raw = raw.trim();
    let lower = raw.to_lowercase();
    match RULES
        .iter()
        .find(|r| r.needles.iter().any(|n| lower.contains(n)))
    {
        Some(r) => Explained {
            message: r.message.to_string(),
            hint: Some(r.hint.to_string()),
            details: (!raw.is_empty() && raw != r.message).then(|| raw.to_string()),
        },
        None if lower.starts_with("yt-dlp failed") => Explained {
            message: "yt-dlp could not download the video.".into(),
            hint: Some(YTDLP_UPDATE.into()),
            details: Some(raw.to_string()),
        },
        None => Explained {
            message: raw.to_string(),
            hint: None,
            details: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message(raw: &str) -> String {
        explain(raw).message
    }

    #[test]
    fn known_failures() {
        assert_eq!(
            message(
                "could not run ffprobe (is ffmpeg installed and on the PATH?): No such file or directory (os error 2)"
            ),
            "ffmpeg is not installed (or not on the PATH)."
        );
        assert_eq!(
            message(
                "could not run `tesseract --list-langs` (No such file or directory (os error 2)); set TESSDATA_PREFIX"
            ),
            "Tesseract (the OCR engine) or its English data was not found."
        );
        assert_eq!(
            message("Could not find a guitar tab (6-line staff) in the video"),
            NO_TAB
        );
        assert_eq!(
            message(
                "yt-dlp failed: ERROR: [youtube] abc: Sign in to confirm you’re not a bot. Use --cookies-from-browser"
            ),
            "YouTube is blocking downloads from this machine for now."
        );
        assert_eq!(
            message(
                "yt-dlp failed: ERROR: unable to download video data: HTTP Error 403: Forbidden"
            ),
            "yt-dlp could not download the video."
        );
        assert_eq!(
            message(
                "yt-dlp failed: ERROR: [youtube] abc: Private video. Sign in if you've been granted access"
            ),
            "This video is not available (private, removed or members-only)."
        );
        assert_eq!(
            message("yt-dlp failed: something new"),
            "yt-dlp could not download the video."
        );
    }

    #[test]
    fn details_and_passthrough() {
        let e = explain("ffprobe: Invalid data found when processing input");
        assert_eq!(e.message, "The downloaded video could not be decoded.");
        assert!(e.hint.is_some());
        assert_eq!(
            e.details.as_deref(),
            Some("ffprobe: Invalid data found when processing input")
        );
        let e = explain("something odd");
        assert_eq!(
            e,
            Explained {
                message: "something odd".into(),
                hint: None,
                details: None
            }
        );
        assert_eq!(e.to_string(), "something odd");
        let text = explain("Could not find a guitar tab (6-line staff) in the video").to_string();
        assert!(text.starts_with(NO_TAB));
        assert!(text.contains("\nHint: "));
        assert!(text.contains("\n\nDetails: Could not find a guitar tab"));
    }
}
