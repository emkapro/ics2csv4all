# ics2csv4all

A Rust command-line tool that downloads an online ICS calendar and exports events in a selected date range to CSV and a schedule SVG.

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
  "column_gap_cm": 0.5,
  "right_padding_cm": 2.0,
  "summary_replacements": [
    { "find": "", "replace": "" },
    { "find": "", "replace": "" }
  ]
}
```

- `highlight_terms`: Case-insensitive substrings in event titles to highlight. Default: `["Featured"]`.
- `highlight_color`: Highlight color in `#RRGGBB` format. Default: `"#4472C4"`.
- `line_break_chars`: Literal strings that split an event title into lines; the delimiter is omitted. Existing single-character values still work. Default: `["/"]`. For example: `["/", " I "]`.
- `font_size`: Maximum table-text size, from `1` to `36`. It is reduced as needed to fit the events in the one-page layout. Default: `31.5`.
- `output_width_cm`: Physical SVG width; default: `21` cm. The height follows the schedule content, with no extra space above the heading or below the last separator.
- `column_gap_cm`: Physical gap between the date, time, and title columns; default: `0.5` cm. Set to `0` for no extra gap.
- `right_padding_cm`: Minimum physical clearance between title text and the right SVG edge; default: `2` cm. Set to `0` to disable it.
- `summary_replacements`: Optional ordered, case-sensitive literal replacements in event titles; each non-empty `find` is replaced everywhere with `replace`. Applied to both CSV and SVG. Empty `find` entries are ignored. Example: `[{"find":"Youth activity","replace":"Jugendprogramm"}]`.
  Example with a wider column gap:
  ```json
  {
    "output_width_cm": 21,
    "column_gap_cm": 0.8
  }
  ```

## Usage

1. Download the executable from the [Releases page](https://github.com/emkapro/ics2csv4all/releases).
2. Put `config.json` in the directory from which you will run the executable.
3. Run the executable and enter the start and end dates when prompted.

The application prompts for a start and end date, then downloads the calendar, writes `calendar.csv` and `calendar.svg` to the current working directory, and opens both files. Invalid dates are rejected directly in the prompt. The CSV contains the summary, sortable start time, start and end timestamps, location, and status. After you press Enter, `calendar.csv` is deleted; `calendar.svg` remains.

The SVG contains selectable text in embedded Liberation Sans (with Arial and system sans-serif fallbacks), black date separators, and the month with the most selected events spelled out with its year (for example, `Januar 2027`).

This project is a Rust implementation of the older Windows batch exporter [ics2csv4win](https://github.com/emkapro/ics2csv4win).
