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
  "font_size": 31.5,
  "output_width_cm": 21,
  "output_height_cm": 29.7,
  "output_dpi": 600
}
```

- `highlight_terms`: Case-insensitive substrings in event titles to highlight. Default: `["Featured"]`.
- `highlight_color`: Highlight color in `#RRGGBB` format. Default: `"#4472C4"`.
- `line_break_chars`: Literal strings that split an event title into lines; the delimiter is omitted. Existing single-character values still work. Default: `["/"]`. For example: `["/", " I "]`.
- `font_size`: Maximum table-text size, from `1` to `36`. It is reduced as needed to fit the events on the one-page template. Default: `31.5`.
- `output_width_cm`, `output_height_cm`, `output_dpi`: PNG page size and resolution. The supplied configuration defaults to DIN A4 portrait at 600 DPI, about 4961 × 7016 pixels. Set all three fields together. If omitted, older configurations keep the previous output sizing.
  Example for a different physical size:
  ```json
  {
    "output_width_cm": 20,
    "output_height_cm": 12,
    "output_dpi": 300
  }
  ```
  Pixel dimensions are calculated from centimeters and DPI. The image keeps its proportions and is padded rather than stretched when its aspect ratio differs from the rendered schedule. DPI metadata is stored in the PNG. DPI must be between 1 and 2400; output is limited to 16,384 pixels per side and 40 million pixels total. A target that would shrink the schedule below half size is rejected to keep text legible.

## Usage

1. Download the executable from the [Releases page](https://github.com/emkapro/ics2csv4all/releases).
2. Put `config.json` in the directory from which you will run the executable.
3. Run the executable and enter the start and end dates when prompted.

The application downloads the calendar, writes `basic.csv` and `output.png` to the current working directory, and opens both files. The CSV contains the summary, sortable start time, start and end timestamps, location, and status. After you press Enter, `basic.csv` is deleted; `output.png` remains.

The PNG overlays events on the bundled schedule template. Its heading shows the month containing the most selected events, spelled out with its year (for example, `Januar 2027`). The image is cropped to the rendered content.

This project is a Rust implementation of the older Windows batch exporter [ics2csv4win](https://github.com/emkapro/ics2csv4win).
