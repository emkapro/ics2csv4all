# About "ics2csv4all"
This is an exporter for online ics calendars written in Rust[^1]. 
It downloads all appointments by the given time period and transfers the results into character/tab separated values (csv).

# Background | Intention
This is the Rust-Implementation of the older plain Windows Batch-Exporter [ics2csv4win](https://github.com/emkadoc/ics2csv4win).

# Configuration
1. Download executable file from [Releases-Page](https://github.com/emkadoc/ics2csv4all/releases)
1. Create a configuration file named _**config.json**_ with the following initial content:
   ```json
   {
    "cal_url" : "https://<domain>/<path_to_ics_file>"
   }
   ```
1. Place the _**config.json**_ beside the executable file

Optional `highlight_terms` entries are case-insensitive substrings in event titles rendered in `highlight_color` (`#RRGGBB`). Each character in `line_break_chars` starts a new title line; the delimiter itself is omitted. For example:

```json
{
  "cal_url": "https://<domain>/<path_to_ics_file>",
  "highlight_terms": ["Gottesdienst", "Youth service"],
  "highlight_color": "#4472C4",
  "line_break_chars": ["/", "|"],
  "font_size": 31.5
}
```

All four options are optional; when omitted, highlighting defaults to `Gottesdienst` in `#4472C4`, line breaks to `/`, and `font_size` to `31.5`. `font_size` sets the maximum table-text size and accepts values from `1` to `36`; it is reduced automatically when needed to fit all events on the page.

The generated `output.png` is cropped tightly to the schedule table with no outer white margins; its width is 2054 pixels and its height depends on the rendered events. Its month heading uses the table font and size and is derived from the rendered events.

# Usage
1. Start the executable by double-klick executable file or run inside the terminal
1. Please enter the time period to be exported by
   1. Entering the start date and
   2. Entering the end date
1. The online ICS is downloaded; matching appointments are exported to `basic.csv` and overlaid on the bundled `template/template.png` as `output.png`.
1. The CSV opens in the system editor; the PNG opens in the default image viewer. The CSV is removed after confirmation, while `output.png` remains available.

# Miscellaneous 

[^1]: https://www.rust-lang.org/
