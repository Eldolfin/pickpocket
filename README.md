# <img src="ui/public/logo.svg" width="40" align="top" alt=""> Pickpocket

Turns a YouTube guitar tutorial with tab on screen into a printable PDF, and helps you
fix and practise it. Runs on your machine.

https://github.com/user-attachments/assets/0c9c85d9-afb4-44a9-ae11-e43b95ef63ab

- Paste a link, get an engraved tab: notes, chords, sections, repeats, slides,
  hammer-ons and pull-offs
- Edit the tab as text, checked against the video
- Practise: loops, slow-down, synth, fretboard, teleprompter

## Run it

With Docker ([details](docs/docker.md)):

    docker build -t pickpocket .
    docker run -p 8737:8737 -v ./work:/work pickpocket

From source (Rust 1.92+, `ffmpeg`, `tesseract` with English data, `deno`):

    cargo run --release -- serve

Then open http://localhost:8737. The System page tells you if something is missing.

## Limitations

- Rhythm is not read: every note is an eighth note
- Continuously scrolling tab is not supported
- Some digits and chord names are misread: check the result

## More

[Usage and `tab.txt` format](docs/usage.md) · [How it works](docs/pipeline.md) ·
`just` lists the development commands

## Licence

[MIT](LICENSE). The bundled
[`fretwork`](crates/vtt-typst/vendor/fretwork-0.2.0) package is
[EUPL-1.2](crates/vtt-typst/vendor/fretwork-0.2.0/LICENSE).
