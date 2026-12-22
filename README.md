# ics2csv4all

A Rust command-line tool that downloads an online ICS calendar and exports events in a selected date range to CSV and a schedule PNG.

## Configuration

The application reads `config.json` from its **current working directory**. `cal_url` is required; the remaining settings are optional. This example matches the repository's current `config.json`:

```json
{
  "cal_url": "https://<domain>/<path_to_ics_file>",
  "highlight_terms": ["Featured"],
  "highlight_color": "#4472C4",
  "line_break_chars": ["/"],
  "font_size": 31.5
}
```

- `highlight_terms`: Case-insensitive substrings in event titles to highlight. Default: `["Gottesdienst"]`.
- `highlight_color`: Highlight color in `#RRGGBB` format. Default: `"#4472C4"`.
- `line_break_chars`: Characters that split an event title into lines; the delimiter is omitted. Default: `["/"]`.
- `font_size`: Maximum table-text size, from `1` to `36`. It is reduced as needed to fit the events on the one-page template. Default: `31.5`.

## Usage

1. Download the executable from the [Releases page](https://github.com/emkadoc/ics2csv4all/releases).
2. Put `config.json` in the directory from which you will run the executable.
3. Run the executable and enter the start and end dates when prompted.

The application downloads the calendar, writes `basic.csv` and `output.png` to the current working directory, and opens both files. The CSV contains the summary, sortable start time, start and end timestamps, location, and status. After you press Enter, `basic.csv` is deleted; `output.png` remains.

The PNG overlays events on the bundled schedule template. Its heading is derived from the rendered events, uses bold table text, and the image is cropped to the rendered content.

This project is a Rust implementation of the older Windows batch exporter [ics2csv4win](https://github.com/emkadoc/ics2csv4win).
