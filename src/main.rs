pub mod error;
pub mod export;
pub mod file;
pub mod helper;
pub mod ui;

use file::json::{delete, read_config};
use reqwest::blocking;
use ui::cli::{confirm_with_enter, get_header, get_input_desired_date};

fn main() {
    let config = match read_config() {
        Ok(config) => config,
        Err(error) => {
            eprintln!("Konfiguration konnte nicht gelesen werden: {error}");
            return;
        }
    };
    if let Err(error) = export::validate_font_size(config.font_size) {
        eprintln!("Ungültige Schriftgröße in config.json: {error}");
        return;
    }
    if let Err(error) = export::validate_output_dimensions(
        config.output_width_cm,
        config.column_gap_cm,
        config.right_padding_cm,
    ) {
        eprintln!("Ungültige SVG-Abmessungen in config.json: {error}");
        return;
    };
    let highlight_color = match export::parse_highlight_color(&config.highlight_color) {
        Ok(color) => color,
        Err(error) => {
            eprintln!("Ungültige Highlight-Farbe in config.json: {error}");
            return;
        }
    };
    get_header(config.cal_url.clone());

    let desired_date_start =
        match get_input_desired_date("1. Startdatum (Schema: JJJJ-MM-TT):".to_string()) {
            Ok(date) => date,
            Err(_) => return,
        };
    let desired_date_end =
        match get_input_desired_date("2. Endedatum (Schema: JJJJ-MM-TT):".to_string()) {
            Ok(date) => date,
            Err(_) => return,
        };

    println!("Downloading...");
    let response =
        match blocking::get(&config.cal_url).and_then(|response| response.error_for_status()) {
            Ok(response) => response,
            Err(error) => {
                eprintln!("ICS konnte nicht heruntergeladen werden: {error}");
                return;
            }
        };
    let ics = match response.text() {
        Ok(ics) => ics,
        Err(error) => {
            eprintln!("ICS konnte nicht gelesen werden: {error}");
            return;
        }
    };
    let mut events = match export::events_in_range(&ics, &desired_date_start, &desired_date_end) {
        Ok(events) => events,
        Err(error) => {
            eprintln!("ICS konnte nicht verarbeitet werden: {error}");
            return;
        }
    };
    export::apply_summary_replacements(&mut events, &config.summary_replacements);

    if let Err(error) = export::write_csv("basic.csv", &events) {
        eprintln!("CSV konnte nicht geschrieben werden: {error}");
        return;
    }
    if let Err(error) = export::write_schedule_svg(
        "output.svg",
        &events,
        &config.highlight_terms,
        highlight_color,
        &config.line_break_chars,
        config.font_size,
        config.output_width_cm,
        config.column_gap_cm,
        config.right_padding_cm,
    ) {
        eprintln!("SVG konnte nicht erstellt werden: {error}");
        return;
    }

    let csv_app = if cfg!(unix) { "vim" } else { "notepad" };
    match open::with("basic.csv", csv_app) {
        Ok(result) if result.success() => println!("CSV file opened."),
        Err(error) => eprintln!("CSV konnte nicht geöffnet werden: {error}"),
        _ => {}
    }
    match open::that("output.svg") {
        Ok(status) if status.success() => println!("SVG file opened."),
        Ok(status) => eprintln!("SVG viewer exited with status {status}"),
        Err(error) => eprintln!("SVG konnte nicht geöffnet werden: {error}"),
    }

    confirm_with_enter();
    match delete("basic.csv") {
        Ok(_) => println!("CSV file deleted."),
        Err(error) => eprintln!("CSV konnte nicht gelöscht werden: {error}"),
    }
}
