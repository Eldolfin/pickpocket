# `just` lists the recipes

[private]
default:
    @just --list --unsorted

# Web UI from source on http://localhost:8737 (args: serve options)
run *args:
    cargo run --release -p vtt-cli -- serve {{args}}

# Turn one video into a tab, in work/<id>/
tab url:
    cargo run --release -p vtt-cli -- '{{url}}'

# UI with hot reload (Vite), against a server on port 8738
dev:
    #!/bin/sh
    set -eu
    cargo build --release -p vtt-cli
    "${CARGO_TARGET_DIR:-target}/release/pickpocket" serve --port 8738 --no-browser &
    trap "kill $!" EXIT
    cd ui && VTT_API=http://127.0.0.1:8738 npm run dev

# Rebuild the UI embedded in the binary
ui-build:
    cd ui && npm run build

# Tests (offline)
test:
    cargo test --release

# Format check, clippy, tests and UI type check
check:
    cargo fmt --all --check
    cargo clippy --all-targets -- -D warnings
    cargo test --release
    cd ui && npm run check

# Check real videos in real-cases/ (all, or one id)
test-real id="":
    cargo run --release -p vtt-pipeline --example real_cases -- {{id}}

# Add a real case from a video (then fix its tab.txt by hand)
new-case url:
    cargo run --release -p vtt-pipeline --example real_cases -- new '{{url}}'

# Redraw the synthetic test cases (all, or by name)
synth-cases *names:
    cargo run --release -p vtt-pipeline --example synth_cases -- {{names}}

# Geometry snapshot of vtt-strip for one test case
strips name:
    cargo run --release -p vtt-bars --example dump_strips -- tests/cases/{{name}} > crates/vtt-strip/tests/data/strips/{{name}}.json

# Time the bars of processed songs again (work/<id>...)
retime *songs:
    cargo run --release -p vtt-cli -- retime {{songs}}

# Record the demo video into docs/demo/ (url: the tutorial on YouTube)
demo url="":
    cd scripts/demo && npm install && npx playwright install chromium
    cd scripts/demo && {{ if url == "" { "" } else { "DEMO_VIDEO='" + url + "'" } }} npm run demo

# Draw the synthetic tutorial video, with sound
tutorial out="work/tutorial.mp4":
    cargo run --release -p vtt-pipeline --example synth_cases -- tutorial '{{out}}'

# Rebuild the demo's sample song from the tutorial video
demo-sample:
    scripts/demo/make-sample.sh

# Build and run the Docker image, songs in ./work
docker:
    docker build -t pickpocket .
    docker run --rm -p 8737:8737 -v ./work:/work pickpocket
