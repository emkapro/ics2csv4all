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
- `template/template.png`: schedule background embedded in the executable; keep its dimensions and layout unchanged.
- `template/fonts/`: bundled Liberation Sans fonts embedded in the executable.
- `.github/workflows/build.yml`: release build and upload for x86_64 Linux, macOS, and Windows when a `v*` tag is pushed.

## Development

Run all Rust checks from the repository root inside the configured Dev Container in `.devcontainer/devcontainer.json` (Rust 1.85.0). Do not run Cargo on the host. Missing host `cargo` or `rustfmt` is expected and is not a reason to stop; start or attach to the configured container first. If the container cannot be used, report the checks as blocked instead of switching to the host.

Run:

```sh
cargo fmt --check
cargo test
cargo build --release
```

The output image overlays the date range's events onto the template. Keep the template coordinates, blue service text, gray date separators, and CSV columns consistent. `Cargo.lock` is intentionally ignored by `.gitignore`; never force-add or commit it, including when dependencies change. Cargo may regenerate it while running checks; leave it ignored.

## Runtime behavior

- `config.json` is read relative to the current working directory; its required key is `cal_url`.
- The app writes `basic.csv` and `output.png` in the current working directory. It opens both outputs and deletes only `basic.csv` after the user presses Enter.
- `template/template.png` and the font files are embedded at compile time.
- The template is one page. If selected events do not fit legibly, rendering returns an error instead of silently clipping them.
