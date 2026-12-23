pub mod export;
pub mod file;
pub mod helper;
pub mod ui;

use std::error::Error;

use file::json::{delete, read_config};
use reqwest::blocking;
use ui::cli::{confirm_with_enter, get_input_desired_date, print_header};

fn main() {
    if let Err(error) = run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let config = read_config()
        .map_err(|error| format!("Konfiguration konnte nicht gelesen werden: {error}"))?;
    export::validate_font_size(config.font_size)
        .map_err(|error| format!("Ungültige Schriftgröße in config.json: {error}"))?;
    export::validate_output_dimensions(
        config.output_width_cm,
        config.column_gap_cm,
        config.right_padding_cm,
    )
    .map_err(|error| format!("Ungültige SVG-Abmessungen in config.json: {error}"))?;
    let highlight_color = export::parse_highlight_color(&config.highlight_color)
        .map_err(|error| format!("Ungültige Highlight-Farbe in config.json: {error}"))?;
    print_header();

    let desired_date_start = get_input_desired_date("Startdatum (JJJJ-MM-TT)")
        .map_err(|error| format!("Startdatum-Eingabe abgebrochen: {error}"))?;
    let desired_date_end = get_input_desired_date("Enddatum (JJJJ-MM-TT)")
        .map_err(|error| format!("Enddatum-Eingabe abgebrochen: {error}"))?;

    println!("Kalender wird heruntergeladen...");
    let response = blocking::get(&config.cal_url)
        .and_then(|response| response.error_for_status())
        .map_err(|error| format!("ICS konnte nicht heruntergeladen werden: {error}"))?;
    let ics = response
        .text()
        .map_err(|error| format!("ICS konnte nicht gelesen werden: {error}"))?;
    let (mut events, warnings) =
        export::events_in_range(&ics, &desired_date_start, &desired_date_end)
            .map_err(|error| format!("ICS konnte nicht verarbeitet werden: {error}"))?;
    for warning in &warnings {
        eprintln!("Warnung: {warning}");
    }
    export::apply_summary_replacements(&mut events, &config.summary_replacements);

    export::write_csv("calendar.csv", &events)
        .map_err(|error| format!("CSV konnte nicht geschrieben werden: {error}"))?;
    export::write_schedule_svg(
        "calendar.svg",
        &events,
        &config.highlight_terms,
        highlight_color,
        &config.line_break_chars,
        config.font_size,
        config.output_width_cm,
        config.column_gap_cm,
        config.right_padding_cm,
    )
    .map_err(|error| format!("SVG konnte nicht erstellt werden: {error}"))?;

    let csv_app = if cfg!(unix) { "vim" } else { "notepad" };
    match open::with("calendar.csv", csv_app) {
        Ok(result) if result.success() => println!("CSV-Datei geöffnet."),
        Err(error) => eprintln!("CSV konnte nicht geöffnet werden: {error}"),
        _ => {}
    }
    match open::that("calendar.svg") {
        Ok(status) if status.success() => println!("SVG-Datei geöffnet."),
        Ok(status) => eprintln!("SVG viewer exited with status {status}"),
        Err(error) => eprintln!("SVG konnte nicht geöffnet werden: {error}"),
    }

    confirm_with_enter();
    match delete("calendar.csv") {
        Ok(_) => println!("CSV-Datei gelöscht."),
        Err(error) => eprintln!("CSV konnte nicht gelöscht werden: {error}"),
    }
    Ok(())
}
