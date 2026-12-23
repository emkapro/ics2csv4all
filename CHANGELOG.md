# Changelog

All notable changes to this project are documented in this file. The format
is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/);
versions follow the date-based scheme of this project.

## [2026.12.8]

### Changed

- macOS release builds now run on the pinned `macos-26` GitHub-hosted
  runner instead of the moving `macos-latest` label.

## [2026.12.7]

### Fixed

- Daylight-saving offsets are now decided by the exact UTC transition
  instants (01:00 UTC on the last Sunday in March/October) instead of a
  shifted calendar date; events in the first or last UTC hour on
  transition days no longer receive the wrong offset.
- ICS text unescaping runs in a single pass; a literal backslash followed
  by `n` no longer turns into a newline.
- Unparseable events (unsupported time zone, malformed or ambiguous
  timestamps, missing `DTSTART`) are skipped with a warning instead of
  aborting the whole export.
- Failures now exit with status code 1 so scripts and CI can detect them.

### Changed

- Tests no longer depend on the repository's `config.json` and no longer
  write a generated `output.svg` into the repository root.
- Removed the unused `error` module and the unused `json` feature of
  `reqwest`.
- Replaced `imageproc` text measurement with a small `ab_glyph`-based
  helper; the `image`, `nalgebra`, `num`, and `rand` dependency tree is
  gone.
- Updated dependencies: `reqwest` 0.13, `inquire` 0.9, `ical` 0.11,
  `base64` 0.23.
- macOS releases are now native Apple Silicon (aarch64) builds published as
  `ics2csv4all-macos-aarch64`; there is no Intel Mac asset. The CI toolchain
  action was replaced with `dtolnay/rust-toolchain@1.85`, pinned to the dev
  container version.

### Docs

- Corrected the documented `font_size` range (1–63); the README example no
  longer claims to match `config.json`.
- `CHANGELOG.md` now documents the actual release history.

## [2026.12.5]

### Added

- Configurable summary replacements (`summary_replacements`) applied to
  event titles in CSV and SVG.
- Configurable right padding (`right_padding_cm`) between title text and
  the right SVG edge.

### Fixed

- Eliminated remaining SVG title clipping by embedding Liberation Sans in
  the output and preserving the configured font size.

### Changed

- Improved CLI prompts; output files are now `calendar.csv` and
  `calendar.svg`.

## [2026.12.4]

### Added

- Schedule SVG output replaces the PNG export, rendered on a
  width-configured canvas.
- Mock calendar sample (`mock/mock.ics`) and export documentation.

### Changed

- macOS releases temporarily disabled; release job optimized.

### Fixed

- Preserved the configured font size and reduced title clipping in the
  schedule.

## [2026.12.1]

### Added

- PNG schedule output (first schedule rendering).
- Dev container setup with Rust and the cross-compilation toolchain.

### Fixed

- Unix editor handling when opening the exported files.

## [2024.10.1]

First release (package version `0.1.0`): downloads an ICS calendar and
exports the events of a chosen date range to CSV. Rust implementation of
the older Windows batch exporter [ics2csv4win](https://github.com/emkapro/ics2csv4win).