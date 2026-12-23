# Repository guide

## Project

`ics2csv4all` is a Rust 2021 command-line tool. It downloads an ICS calendar for a user-entered date range and creates a CSV plus schedule SVG.

## Structure

- `src/main.rs`: prompts, download, and export orchestration.
- `src/export.rs`: ICS event parsing/filtering, CSV output, and SVG schedule rendering.
- `src/file.rs`: JSON configuration loading and file deletion.
- `src/ui.rs`: date prompts and terminal header.
- `src/helper.rs`: calendar timestamp conversion and weekday formatting.
- `mock/mock.ics`: local ICS fixture used by tests.
- `template/fonts/`: bundled Liberation Sans fonts embedded in the executable.
- `.github/workflows/build.yml`: release build and upload for Linux x86_64, Windows x86_64, and macOS Apple Silicon (aarch64) when a `v*` tag is pushed. The macOS build is an optional job on `macos-latest`: if it cannot acquire a runner or times out, the release still ships the Linux and Windows assets.

## Development

Run all Rust checks from the repository root inside the configured Dev Container in `.devcontainer/devcontainer.json` (Rust 1.85.0). Do not run Cargo on the host. Missing host `cargo` or `rustfmt` is expected and is not a reason to stop; start or attach to the configured container first. If the container cannot be used, report the checks as blocked instead of switching to the host.

Run:

```sh
cargo fmt --check
cargo test
cargo build --release
```

The SVG renders the date range's events onto a white canvas. Keep the canvas dimensions, layout coordinates, selectable Arial text, black date separators, and CSV columns consistent. Keep `Cargo.lock` tracked and commit it with dependency changes; update it whenever dependencies change.

## Runtime behavior

- `config.json` is read relative to the current working directory; its required key is `cal_url`.
- The app writes `calendar.csv` and `calendar.svg` in the current working directory. It opens both outputs and deletes only `calendar.csv` after the user presses Enter.
- Bundled Liberation Sans fonts are used for layout measurement; SVG text uses Arial and remains selectable.
- The schedule layout is one page. If selected events do not fit legibly, rendering returns an error instead of silently clipping them.
