use std::{collections::BTreeMap, error::Error, io};

use ab_glyph::{FontArc, PxScale};
use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDate, NaiveDateTime, TimeZone};
use image::{Rgb, RgbImage};
use imageproc::{
    drawing::{draw_filled_rect_mut, draw_text_mut, text_size},
    rect::Rect,
};

use crate::helper::calendar::{get_short_weekday, get_timestamp_localized};

const TABLE_LEFT: i32 = 105;
const TABLE_RIGHT: i32 = 1131;
const TABLE_TOP: i32 = 202;
const TABLE_BOTTOM: i32 = 1140;
const BODY_TOP: i32 = 208;
const DATE_X: i32 = 110;
const TIME_X: i32 = 250;
const SUMMARY_X: i32 = 340;
const MAX_LINE_HEIGHT: i32 = 36;
const GROUP_GAP: i32 = 3;
const MAX_TEXT_WIDTH: u32 = (TABLE_RIGHT - SUMMARY_X - 12) as u32;
const OUTPUT_SCALE: i32 = 2;

#[derive(Clone, Debug)]
pub struct Event {
    pub summary: String,
    pub start: DateTime<FixedOffset>,
    pub end: DateTime<FixedOffset>,
    pub all_day: bool,
    pub location: String,
    pub status: String,
}

#[derive(Default)]
struct EventBuilder {
    start: Option<DateTime<FixedOffset>>,
    end: Option<DateTime<FixedOffset>>,
    all_day: bool,
    summary: String,
    location: String,
    status: String,
}

impl EventBuilder {
    fn finish(self) -> Option<Event> {
        let start = self.start?;
        let end = self.end.unwrap_or_else(|| {
            start.clone()
                + if self.all_day {
                    Duration::days(1)
                } else {
                    Duration::hours(1)
                }
        });
        Some(Event {
            summary: unescape_text(&self.summary),
            start,
            end,
            all_day: self.all_day,
            location: unescape_text(&self.location),
            status: unescape_text(&self.status),
        })
    }
}

pub fn events_in_range(
    ics: &str,
    range_start: &DateTime<FixedOffset>,
    range_end: &DateTime<FixedOffset>,
) -> Result<Vec<Event>, Box<dyn Error>> {
    let start_date = range_start.naive_local().date();
    let end_date = range_end.naive_local().date();
    let mut current: Option<EventBuilder> = None;
    let mut events = Vec::new();

    for property in ical::PropertyParser::from_reader(ics.as_bytes()) {
        let property = property
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        let value = property.value.as_deref().unwrap_or_default();

        if property.name == "BEGIN" && value == "VEVENT" {
            current = Some(EventBuilder::default());
            continue;
        }
        if property.name == "END" && value == "VEVENT" {
            if let Some(event) = current.take().and_then(EventBuilder::finish) {
                let date = event.start.naive_local().date();
                if date >= start_date && date <= end_date {
                    events.push(event);
                }
            }
            continue;
        }

        let Some(builder) = current.as_mut() else {
            continue;
        };
        match property.name.as_str() {
            "DTSTART" => {
                let (timestamp, all_day) = parse_ics_timestamp(value, property.params.as_ref())?;
                builder.start = Some(timestamp);
                builder.all_day = all_day;
            }
            "DTEND" => {
                builder.end = Some(parse_ics_timestamp(value, property.params.as_ref())?.0);
            }
            "SUMMARY" => builder.summary = value.to_string(),
            "LOCATION" => builder.location = value.to_string(),
            "STATUS" => builder.status = value.to_string(),
            _ => {}
        }
    }

    events.sort_by(|left, right| left.start.cmp(&right.start));
    Ok(events)
}

fn parse_ics_timestamp(
    value: &str,
    params: Option<&Vec<(String, Vec<String>)>>,
) -> Result<(DateTime<FixedOffset>, bool), Box<dyn Error>> {
    let is_date = value.len() == 8
        || params.is_some_and(|params| {
            params
                .iter()
                .any(|(name, values)| name == "VALUE" && values.iter().any(|value| value == "DATE"))
        });
    if is_date || value.ends_with('Z') {
        return Ok((get_timestamp_localized(value.to_string())?, is_date));
    }

    if value.len() > 15 {
        return Ok((DateTime::parse_from_str(value, "%Y%m%dT%H%M%S%z")?, false));
    }

    let timezone = params
        .and_then(|params| {
            params
                .iter()
                .find(|(name, _)| name == "TZID")
                .and_then(|(_, values)| values.first())
        })
        .map(String::as_str)
        .unwrap_or("Europe/Berlin");
    if !matches!(timezone, "Europe/Berlin" | "CET" | "CEST") {
        return Err(invalid_data(format!(
            "Nicht unterstützte ICS-Zeitzone: {timezone}"
        )));
    }

    let local = NaiveDateTime::parse_from_str(value, "%Y%m%dT%H%M%S")?;
    let offset = get_timestamp_localized(format!("{value}Z"))?
        .offset()
        .local_minus_utc();
    let timezone =
        FixedOffset::east_opt(offset).ok_or_else(|| invalid_data("Ungültiger UTC-Offset"))?;
    let timestamp = timezone
        .from_local_datetime(&local)
        .single()
        .ok_or_else(|| invalid_data("Lokale ICS-Zeit ist mehrdeutig"))?;
    Ok((timestamp, false))
}

fn unescape_text(value: &str) -> String {
    value
        .replace("\\n", "\n")
        .replace("\\N", "\n")
        .replace("\\,", ",")
        .replace("\\;", ";")
        .replace("\\\\", "\\")
}

fn invalid_data(message: impl Into<String>) -> Box<dyn Error> {
    Box::new(io::Error::new(io::ErrorKind::InvalidData, message.into()))
}

pub fn write_csv(path: &str, events: &[Event]) -> Result<(), Box<dyn Error>> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(b',')
        .quote(b'\'')
        .quote_style(csv::QuoteStyle::NonNumeric)
        .from_path(path)?;
    writer.write_record([
        "SUMMARY",
        "DTSTART (sortable)",
        "DTSTART",
        "DTEND",
        "LOCATION",
        "STATUS",
    ])?;

    for event in events {
        let sortable = event.start.format("%Y%m%d%H").to_string();
        let start = format!(
            "{} {}",
            get_short_weekday(event.start.clone()),
            event.start.format("%d.%m.%Y %H:%M")
        );
        let end = format!(
            "{} {}",
            get_short_weekday(event.end.clone()),
            event.end.format("%d.%m.%Y %H:%M")
        );
        writer.write_record([
            event.summary.as_str(),
            sortable.as_str(),
            start.as_str(),
            end.as_str(),
            event.location.as_str(),
            event.status.as_str(),
        ])?;
    }
    writer.flush()?;
    Ok(())
}

pub fn write_template_png(
    output_path: &str,
    events: &[Event],
    highlight_terms: &[String],
    highlight_color: Rgb<u8>,
    line_break_chars: &[char],
    font_size: f32,
) -> Result<(), Box<dyn Error>> {
    validate_font_size(font_size)?;
    let template = image::load_from_memory(include_bytes!("../template/template.png"))?.to_rgb8();
    if template.width() < TABLE_RIGHT as u32 || template.height() < TABLE_BOTTOM as u32 {
        return Err(invalid_data("PNG-Vorlage hat unerwartete Abmessungen"));
    }
    let mut image = image::imageops::resize(
        &template,
        template.width() * OUTPUT_SCALE as u32,
        template.height() * OUTPUT_SCALE as u32,
        image::imageops::FilterType::Lanczos3,
    );

    let regular_font = FontArc::try_from_slice(include_bytes!(
        "../template/fonts/LiberationSans-Regular.ttf"
    ))?;
    let bold_font =
        FontArc::try_from_slice(include_bytes!("../template/fonts/LiberationSans-Bold.ttf"))?;

    let mut grouped: BTreeMap<NaiveDate, Vec<&Event>> = BTreeMap::new();
    for event in events {
        grouped
            .entry(event.start.naive_local().date())
            .or_default()
            .push(event);
    }

    draw_filled_rect_mut(
        &mut image,
        Rect::at(103 * OUTPUT_SCALE, 140 * OUTPUT_SCALE)
            .of_size((250 * OUTPUT_SCALE) as u32, (40 * OUTPUT_SCALE) as u32),
        Rgb([255, 255, 255]),
    );
    draw_filled_rect_mut(
        &mut image,
        Rect::at(
            (TABLE_LEFT - 2) * OUTPUT_SCALE,
            (TABLE_TOP - 3) * OUTPUT_SCALE,
        )
        .of_size(
            ((TABLE_RIGHT - TABLE_LEFT + 4) * OUTPUT_SCALE) as u32,
            ((TABLE_BOTTOM - TABLE_TOP + 6) * OUTPUT_SCALE) as u32,
        ),
        Rgb([255, 255, 255]),
    );

    let groups = grouped.len().max(1) as i32;
    let lines = grouped
        .values()
        .flat_map(|day| day.iter())
        .map(|event| {
            let font = if is_highlighted(&event.summary, highlight_terms) {
                &bold_font
            } else {
                &regular_font
            };
            render_lines(&event.summary, font, line_break_chars, font_size).len() as i32
        })
        .sum::<i32>()
        .max(1);
    let available_height = TABLE_BOTTOM - BODY_TOP - 8;
    let line_height = MAX_LINE_HEIGHT.min((available_height - groups * GROUP_GAP) / lines);
    if line_height < 17 {
        return Err(invalid_data(
            "Zu viele Termine für die einseitige PNG-Vorlage; bitte Zeitraum verkleinern",
        ));
    }
    let render_font_size = font_size.min(line_height as f32);
    let black = Rgb([0, 0, 0]);
    let separator = Rgb([165, 165, 165]);

    let range_title = template_heading(grouped.keys().copied());
    draw_text_mut(
        &mut image,
        black,
        110 * OUTPUT_SCALE,
        148 * OUTPUT_SCALE,
        PxScale::from(render_font_size * OUTPUT_SCALE as f32),
        &bold_font,
        &range_title,
    );

    if grouped.is_empty() {
        draw_text_mut(
            &mut image,
            black,
            SUMMARY_X * OUTPUT_SCALE,
            BODY_TOP * OUTPUT_SCALE,
            PxScale::from(render_font_size * OUTPUT_SCALE as f32),
            &regular_font,
            "Keine Termine im gewählten Zeitraum.",
        );
    } else {
        let mut y = BODY_TOP;
        for (date, day_events) in grouped {
            for (event_index, event) in day_events.iter().enumerate() {
                let is_highlighted = is_highlighted(&event.summary, highlight_terms);
                let lines = render_lines(
                    &event.summary,
                    if is_highlighted {
                        &bold_font
                    } else {
                        &regular_font
                    },
                    line_break_chars,
                    font_size,
                );
                for (index, line) in lines.iter().enumerate() {
                    if index == 0 {
                        if event_index == 0 {
                            draw_text_mut(
                                &mut image,
                                black,
                                DATE_X * OUTPUT_SCALE,
                                y * OUTPUT_SCALE,
                                PxScale::from(render_font_size * OUTPUT_SCALE as f32),
                                &regular_font,
                                &format!(
                                    "{} {}.",
                                    get_short_weekday(event.start.clone()),
                                    date.format("%d.%m")
                                ),
                            );
                        }
                        if !event.all_day {
                            draw_text_mut(
                                &mut image,
                                black,
                                TIME_X * OUTPUT_SCALE,
                                y * OUTPUT_SCALE,
                                PxScale::from(render_font_size * OUTPUT_SCALE as f32),
                                &regular_font,
                                &event.start.format("%H:%M").to_string(),
                            );
                        }
                    }
                    let color = if is_highlighted {
                        highlight_color
                    } else {
                        black
                    };
                    let font = if is_highlighted {
                        &bold_font
                    } else {
                        &regular_font
                    };
                    draw_text_mut(
                        &mut image,
                        color,
                        SUMMARY_X * OUTPUT_SCALE,
                        y * OUTPUT_SCALE,
                        PxScale::from(render_font_size * OUTPUT_SCALE as f32),
                        font,
                        line,
                    );
                    y += line_height;
                }
            }
            draw_horizontal_rule(&mut image, TABLE_LEFT, y - 2, TABLE_RIGHT, separator);
            y += GROUP_GAP;
        }
        if y > TABLE_BOTTOM {
            return Err(invalid_data("Termine überschreiten den Tabellenbereich"));
        }
    }

    let table_x = Some((
        (TABLE_LEFT * OUTPUT_SCALE) as u32,
        ((TABLE_RIGHT + 1) * OUTPUT_SCALE) as u32,
    ));
    let image = crop_to_content(image, if events.is_empty() { None } else { table_x })?;
    image.save(output_path)?;
    Ok(())
}

pub fn validate_font_size(font_size: f32) -> Result<(), Box<dyn Error>> {
    if !(1.0..=MAX_LINE_HEIGHT as f32).contains(&font_size) {
        return Err(invalid_data("Schriftgröße muss zwischen 1 und 36 liegen"));
    }
    Ok(())
}

pub fn parse_highlight_color(value: &str) -> Result<Rgb<u8>, Box<dyn Error>> {
    let Some(hex) = value.strip_prefix('#') else {
        return Err(invalid_data(
            "Farbe muss im Format #RRGGBB angegeben werden",
        ));
    };
    if hex.len() != 6 || !hex.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(invalid_data(
            "Farbe muss im Format #RRGGBB angegeben werden",
        ));
    }
    Ok(Rgb([
        u8::from_str_radix(&hex[0..2], 16)?,
        u8::from_str_radix(&hex[2..4], 16)?,
        u8::from_str_radix(&hex[4..6], 16)?,
    ]))
}

fn draw_horizontal_rule(image: &mut RgbImage, left: i32, y: i32, right: i32, color: Rgb<u8>) {
    draw_filled_rect_mut(
        image,
        Rect::at(left * OUTPUT_SCALE, y * OUTPUT_SCALE).of_size(
            ((right - left + 1) * OUTPUT_SCALE) as u32,
            OUTPUT_SCALE as u32,
        ),
        color,
    );
}

fn crop_to_content(
    image: RgbImage,
    fixed_x: Option<(u32, u32)>,
) -> Result<RgbImage, Box<dyn Error>> {
    let (scan_left, scan_right) = fixed_x.unwrap_or((0, image.width()));
    if scan_right > image.width() || scan_left >= scan_right {
        return Err(invalid_data("Ungültiger PNG-Zuschnitt"));
    }
    let mut content_left = image.width();
    let mut top = image.height();
    let mut content_right = 0;
    let mut bottom = 0;

    for y in 0..image.height() {
        for x in scan_left..scan_right {
            if *image.get_pixel(x, y) != Rgb([255, 255, 255]) {
                content_left = content_left.min(x);
                top = top.min(y);
                content_right = content_right.max(x);
                bottom = bottom.max(y);
            }
        }
    }

    if top == image.height() {
        return Err(invalid_data("PNG-Tabelle enthält keine sichtbaren Inhalte"));
    }
    let (left, right) = fixed_x.unwrap_or((content_left, content_right + 1));
    Ok(image::imageops::crop_imm(&image, left, top, right - left, bottom - top + 1).to_image())
}

fn is_highlighted(summary: &str, terms: &[String]) -> bool {
    let summary = summary.to_lowercase();
    terms
        .iter()
        .filter(|term| !term.is_empty())
        .any(|term| summary.contains(&term.to_lowercase()))
}

fn render_lines(
    summary: &str,
    font: &FontArc,
    line_break_chars: &[char],
    font_size: f32,
) -> Vec<String> {
    let scale = PxScale::from(font_size * OUTPUT_SCALE as f32);
    let max_text_width = MAX_TEXT_WIDTH * OUTPUT_SCALE as u32;
    let mut lines = Vec::new();
    for text in summary_parts(summary, line_break_chars) {
        let mut current = String::new();
        for word in text.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if text_size(scale, font, &candidate).0 <= max_text_width {
                current = candidate;
                continue;
            }
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            for character in word.chars() {
                let candidate = format!("{current}{character}");
                if !current.is_empty() && text_size(scale, font, &candidate).0 > max_text_width {
                    lines.push(std::mem::take(&mut current));
                }
                current.push(character);
            }
        }
        if !current.is_empty() {
            lines.push(current);
        }
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

fn summary_parts(summary: &str, line_break_chars: &[char]) -> Vec<String> {
    let parts = summary
        .split(|character| line_break_chars.contains(&character))
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(str::to_string)
        .collect::<Vec<_>>();
    if parts.is_empty() {
        vec![String::new()]
    } else {
        parts
    }
}

fn template_heading(mut dates: impl Iterator<Item = NaiveDate>) -> String {
    let Some(first_date) = dates.next() else {
        return "Keine Termine".to_string();
    };
    let last_date = dates.last().unwrap_or(first_date);
    if first_date.year() == last_date.year() && first_date.month() == last_date.month() {
        format!("{} {}", german_month(first_date.month()), first_date.year())
    } else {
        format!(
            "{} - {}",
            first_date.format("%d.%m.%Y"),
            last_date.format("%d.%m.%Y")
        )
    }
}

fn german_month(month: u32) -> &'static str {
    match month {
        1 => "Januar",
        2 => "Februar",
        3 => "März",
        4 => "April",
        5 => "Mai",
        6 => "Juni",
        7 => "Juli",
        8 => "August",
        9 => "September",
        10 => "Oktober",
        11 => "November",
        12 => "Dezember",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_mock_calendar_and_includes_end_date() {
        let ics = include_str!("../mock/mock.ics");
        let start = get_timestamp_localized("20270101T000000Z".to_string()).unwrap();
        let end = get_timestamp_localized("20270131T000000Z".to_string()).unwrap();
        let events = events_in_range(ics, &start, &end).unwrap();

        assert_eq!(events.len(), 27);
        assert!(events.iter().any(|event| {
            event.start.naive_local().date() == NaiveDate::from_ymd_opt(2027, 1, 31).unwrap()
        }));
        assert!(events.iter().any(|event| event.all_day));
        assert!(events
            .iter()
            .all(|event| !event.summary.contains("<Reference>")
                && !event.summary.contains("<Topic>")));
    }

    #[test]
    fn template_heading_uses_dates_of_rendered_events() {
        let january = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
        assert_eq!(template_heading([january].into_iter()), "Januar 2027");
        assert_eq!(
            template_heading([january, NaiveDate::from_ymd_opt(2027, 2, 2).unwrap()].into_iter()),
            "03.01.2027 - 02.02.2027"
        );
        assert_eq!(template_heading([].into_iter()), "Keine Termine");
    }

    #[test]
    fn font_size_must_fit_the_template() {
        assert!(validate_font_size(1.0).is_ok());
        assert!(validate_font_size(31.5).is_ok());
        assert!(validate_font_size(36.0).is_ok());
        assert!(validate_font_size(0.0).is_err());
        assert!(validate_font_size(36.1).is_err());
        assert!(validate_font_size(f32::NAN).is_err());
    }

    #[test]
    fn crop_to_content_removes_white_margins() {
        let mut image = RgbImage::from_pixel(10, 8, Rgb([255, 255, 255]));
        image.put_pixel(3, 2, Rgb([0, 0, 0]));
        image.put_pixel(7, 6, Rgb([165, 165, 165]));

        let cropped = crop_to_content(image.clone(), None).unwrap();
        assert_eq!(cropped.dimensions(), (5, 5));
        assert_eq!(cropped.get_pixel(0, 0), &Rgb([0, 0, 0]));
        assert_eq!(cropped.get_pixel(4, 4), &Rgb([165, 165, 165]));
        let table = crop_to_content(image, Some((2, 8))).unwrap();
        assert_eq!(table.dimensions(), (6, 5));
        assert!(crop_to_content(RgbImage::from_pixel(1, 1, Rgb([255, 255, 255])), None).is_err());
    }

    #[test]
    fn configured_characters_split_event_titles() {
        assert_eq!(
            summary_parts("Featured event / Topic", &['/']),
            vec!["Featured event".to_string(), "Topic".to_string()]
        );
        assert_eq!(summary_parts("A - B/C", &['-', '/']), ["A", "B", "C"]);
        assert_eq!(summary_parts("/", &['/']), [""]);
    }

    #[test]
    fn configured_highlight_terms_match_case_insensitively() {
        let terms = vec!["service".to_string()];
        assert!(is_highlighted("Youth SERVICE", &terms));
        assert!(is_highlighted("Featured event", &["Featured".to_string()]));
        assert!(!is_highlighted("Planning meeting", &terms));
        assert!(!is_highlighted("Planning meeting", &[String::new()]));
    }

    #[test]
    fn parses_hex_highlight_colors_and_rejects_invalid_values() {
        assert_eq!(
            parse_highlight_color("#4472C4").unwrap(),
            Rgb([68, 114, 196])
        );
        assert!(parse_highlight_color("4472C4").is_err());
        assert!(parse_highlight_color("#12FG00").is_err());
    }
}
