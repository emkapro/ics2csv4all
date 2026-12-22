# Repository guide

## Project

`ics2csv4all` is a Rust 2021 command-line tool. It downloads an ICS calendar for a user-entered date range and creates a CSV plus `output.png` from the schedule template.

## Structure

- `src/main.rs`: prompts, download, and export orchestration.
- `src/export.rs`: ICS event parsing/filtering, CSV output, and PNG template rendering.
- `src/file.rs`: JSON configuration loading and file deletion.
- `src/ui.rs`: prompts and terminal header.
- `src/helper.rs`: calendar timestamp conversion and weekday formatting.
- `mock/mock.ics`: local ICS fixture used by tests.
- `src/export.rs`: defines the fixed logical canvas dimensions and schedule layout.
- `template/fonts/`: bundled Liberation Sans fonts embedded in the executable.
- `.github/workflows/build.yml`: release build and upload for x86_64 Linux and Windows when a `v*` tag is pushed; macOS releases are temporarily disabled.

## Development

Run all Rust checks from the repository root inside the configured Dev Container in `.devcontainer/devcontainer.json` (Rust 1.85.0). Do not run Cargo on the host. Missing host `cargo` or `rustfmt` is expected and is not a reason to stop; start or attach to the configured container first. If the container cannot be used, report the checks as blocked instead of switching to the host.

Run:

```sh
cargo fmt --check
cargo test
cargo build --release
```

The output image renders the date range's events onto a white canvas. Keep the canvas dimensions, template coordinates, highlighted event text, black date separators, and CSV columns consistent. Keep `Cargo.lock` tracked and commit it with dependency changes; update it whenever dependencies change.

## Runtime behavior

- `config.json` is read relative to the current working directory; its required key is `cal_url`.
- The app writes `basic.csv` and `output.png` in the current working directory. It opens both outputs and deletes only `basic.csv` after the user presses Enter.
- Font files are embedded at compile time; the renderer creates its white canvas in code.
- The schedule layout is one page. If selected events do not fit legibly, rendering returns an error instead of silently clipping them.
