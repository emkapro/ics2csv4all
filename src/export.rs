use std::{
    collections::BTreeMap,
    error::Error,
    fs::File,
    io::{self, BufWriter},
};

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
const TEMPLATE_WIDTH: u32 = 1241;
const TEMPLATE_HEIGHT: u32 = 1754;
const BODY_TOP: i32 = 208;
const DATE_X: i32 = 110;
const COLUMN_GAP: i32 = 4;
const RIGHT_PADDING: i32 = 12;
const MAX_LINE_HEIGHT: i32 = 36;
const SEPARATOR_PADDING: i32 = 4;
const GROUP_GAP: i32 = SEPARATOR_PADDING * 2 + 1;
const OUTPUT_SCALE: i32 = 2;
const MAX_OUTPUT_SIDE: u32 = 16_384;
const MAX_OUTPUT_PIXELS: u64 = 40_000_000;
const MIN_OUTPUT_SCALE: f64 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputSize {
    pub width_px: u32,
    pub dpi: u32,
}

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

pub fn output_size_from_cm(
    width_cm: Option<f32>,
    dpi: Option<u32>,
) -> Result<Option<OutputSize>, Box<dyn Error>> {
    let (Some(width_cm), Some(dpi)) = (width_cm, dpi) else {
        if width_cm.is_none() && dpi.is_none() {
            return Ok(None);
        }
        return Err(invalid_data(
            "Breite und DPI müssen gemeinsam angegeben werden",
        ));
    };

    if !width_cm.is_finite() || width_cm <= 0.0 {
        return Err(invalid_data(
            "Breite muss ein positiver Zentimeterwert sein",
        ));
    }
    if !(1..=2400).contains(&dpi) {
        return Err(invalid_data("DPI muss zwischen 1 und 2400 liegen"));
    }

    let width_px = (f64::from(width_cm) / 2.54 * f64::from(dpi)).round();
    if width_px < 1.0 || width_px > f64::from(MAX_OUTPUT_SIDE) {
        return Err(invalid_data(
            "PNG-Abmessungen überschreiten die zulässige Größe",
        ));
    }

    let width_px = width_px as u32;
    Ok(Some(OutputSize { width_px, dpi }))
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
    line_break_chars: &[String],
    font_size: f32,
    output_size: Option<OutputSize>,
) -> Result<(), Box<dyn Error>> {
    validate_font_size(font_size)?;
    let mut image = image::imageops::resize(
        &RgbImage::from_pixel(TEMPLATE_WIDTH, TEMPLATE_HEIGHT, Rgb([255, 255, 255])),
        TEMPLATE_WIDTH * OUTPUT_SCALE as u32,
        TEMPLATE_HEIGHT * OUTPUT_SCALE as u32,
        image::imageops::FilterType::Lanczos3,
    );

    let regular_font = FontArc::try_from_slice(include_bytes!(
        "../template/fonts/LiberationSans-Regular.ttf"
    ))?;
    let bold_font =
        FontArc::try_from_slice(include_bytes!("../template/fonts/LiberationSans-Bold.ttf"))?;
    let layout_scale = PxScale::from(font_size * OUTPUT_SCALE as f32);
    let date_width = layout_width(text_size(layout_scale, &regular_font, "Mi 31.12.").0);
    let time_width = layout_width(text_size(layout_scale, &regular_font, "23:59").0);
    let time_x = DATE_X + date_width + COLUMN_GAP;
    let summary_x = time_x + time_width + COLUMN_GAP;
    let max_text_width = ((TABLE_RIGHT - summary_x - RIGHT_PADDING) * OUTPUT_SCALE) as u32;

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
            render_lines(
                &event.summary,
                font,
                line_break_chars,
                font_size,
                max_text_width,
            )
            .len() as i32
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

    let range_title = template_heading(events.iter().map(|event| event.start.naive_local().date()));
    draw_text_mut(
        &mut image,
        black,
        110 * OUTPUT_SCALE,
        148 * OUTPUT_SCALE,
        PxScale::from(render_font_size * OUTPUT_SCALE as f32),
        &bold_font,
        &range_title,
    );

    let table_right = content_right(
        events,
        &range_title,
        highlight_terms,
        &regular_font,
        &bold_font,
        line_break_chars,
        font_size,
        render_font_size,
        summary_x,
        max_text_width,
    );
    if grouped.is_empty() {
        draw_text_mut(
            &mut image,
            black,
            summary_x * OUTPUT_SCALE,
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
                    max_text_width,
                );
                for (index, line) in lines.iter().enumerate() {
                    let text_y = y + ((line_height as f32 - render_font_size) / 2.0).round() as i32;
                    if index == 0 {
                        if event_index == 0 {
                            draw_text_mut(
                                &mut image,
                                black,
                                DATE_X * OUTPUT_SCALE,
                                text_y * OUTPUT_SCALE,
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
                                time_x * OUTPUT_SCALE,
                                text_y * OUTPUT_SCALE,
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
                        summary_x * OUTPUT_SCALE,
                        text_y * OUTPUT_SCALE,
                        PxScale::from(render_font_size * OUTPUT_SCALE as f32),
                        font,
                        line,
                    );
                    y += line_height;
                }
            }
            draw_horizontal_rule(
                &mut image,
                TABLE_LEFT,
                y + SEPARATOR_PADDING,
                table_right,
                black,
            );
            y += GROUP_GAP;
        }
        if y > TABLE_BOTTOM {
            return Err(invalid_data("Termine überschreiten den Tabellenbereich"));
        }
    }

    let table_x = if events.is_empty() {
        None
    } else {
        Some((
            (TABLE_LEFT * OUTPUT_SCALE) as u32,
            ((table_right + 1) * OUTPUT_SCALE) as u32,
        ))
    };
    let mut image = crop_to_content(image, table_x)?;
    if let Some(output_size) = output_size {
        image = scale_to_width(image, output_size)?;
        image = crop_vertical_to_content(image)?;
        save_png_with_dpi(&image, output_path, output_size.dpi)?;
    } else {
        image.save(output_path)?;
    }
    Ok(())
}

fn layout_width(width_px: u32) -> i32 {
    width_px.div_ceil(OUTPUT_SCALE as u32) as i32
}

fn content_right(
    events: &[Event],
    heading: &str,
    highlight_terms: &[String],
    regular_font: &FontArc,
    bold_font: &FontArc,
    line_break_chars: &[String],
    font_size: f32,
    render_font_size: f32,
    summary_x: i32,
    max_text_width: u32,
) -> i32 {
    let scale = PxScale::from(render_font_size * OUTPUT_SCALE as f32);
    let heading_right = 110 + layout_width(text_size(scale, bold_font, heading).0);
    let summary_right = events
        .iter()
        .flat_map(|event| {
            let font = if is_highlighted(&event.summary, highlight_terms) {
                bold_font
            } else {
                regular_font
            };
            render_lines(
                &event.summary,
                font,
                line_break_chars,
                font_size,
                max_text_width,
            )
            .into_iter()
            .map(move |line| summary_x + layout_width(text_size(scale, font, &line).0))
        })
        .max()
        .unwrap_or(summary_x);
    (heading_right.max(summary_right).max(summary_x) + RIGHT_PADDING).min(TABLE_RIGHT)
}

fn scale_to_width(image: RgbImage, output_size: OutputSize) -> Result<RgbImage, Box<dyn Error>> {
    let scale = f64::from(output_size.width_px) / f64::from(image.width());
    if scale < MIN_OUTPUT_SCALE {
        return Err(invalid_data(
            "PNG-Zielformat ist für lesbare Termine zu klein",
        ));
    }
    let width = output_size.width_px;
    let height = (f64::from(image.height()) * scale).round();
    if height < 1.0
        || height > f64::from(MAX_OUTPUT_SIDE)
        || f64::from(width) * height > MAX_OUTPUT_PIXELS as f64
    {
        return Err(invalid_data(
            "PNG-Abmessungen überschreiten die zulässige Größe",
        ));
    }
    let height = height as u32;
    let resized =
        image::imageops::resize(&image, width, height, image::imageops::FilterType::Lanczos3);
    Ok(resized)
}

fn crop_vertical_to_content(image: RgbImage) -> Result<RgbImage, Box<dyn Error>> {
    let mut top = image.height();
    let mut bottom = 0;
    for y in 0..image.height() {
        if (0..image.width()).any(|x| *image.get_pixel(x, y) != Rgb([255, 255, 255])) {
            top = top.min(y);
            bottom = y;
        }
    }
    if top == image.height() {
        return Err(invalid_data("PNG-Tabelle enthält keine sichtbaren Inhalte"));
    }
    Ok(image::imageops::crop_imm(&image, 0, top, image.width(), bottom - top + 1).to_image())
}

fn save_png_with_dpi(image: &RgbImage, output_path: &str, dpi: u32) -> Result<(), Box<dyn Error>> {
    let file = BufWriter::new(File::create(output_path)?);
    encode_png_with_dpi(image, file, dpi)
}

fn encode_png_with_dpi<W: std::io::Write>(
    image: &RgbImage,
    writer: W,
    dpi: u32,
) -> Result<(), Box<dyn Error>> {
    let mut encoder = png::Encoder::new(writer, image.width(), image.height());
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let pixels_per_meter = (f64::from(dpi) / 0.0254).round() as u32;
    encoder.set_pixel_dims(Some(png::PixelDimensions {
        xppu: pixels_per_meter,
        yppu: pixels_per_meter,
        unit: png::Unit::Meter,
    }));
    encoder.write_header()?.write_image_data(image.as_raw())?;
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
    line_break_chars: &[String],
    font_size: f32,
    max_text_width: u32,
) -> Vec<String> {
    let scale = PxScale::from(font_size * OUTPUT_SCALE as f32);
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

fn summary_parts(summary: &str, line_break_chars: &[String]) -> Vec<String> {
    let markers = line_break_chars
        .iter()
        .filter(|marker| !marker.is_empty())
        .collect::<Vec<_>>();
    let mut parts = Vec::new();
    let mut remaining = summary;
    while let Some((index, marker_length)) = markers
        .iter()
        .filter_map(|marker| {
            remaining
                .find(marker.as_str())
                .map(|index| (index, marker.len()))
        })
        .min_by(|(left_index, left_length), (right_index, right_length)| {
            left_index
                .cmp(right_index)
                .then_with(|| right_length.cmp(left_length))
        })
    {
        let (part, rest) = remaining.split_at(index);
        parts.push(part.trim().to_string());
        remaining = &rest[marker_length..];
    }
    parts.push(remaining.trim().to_string());
    parts.retain(|part| !part.is_empty());
    if parts.is_empty() {
        vec![String::new()]
    } else {
        parts
    }
}

fn template_heading(mut dates: impl Iterator<Item = NaiveDate>) -> String {
    let mut counts = BTreeMap::new();
    for date in dates.by_ref() {
        *counts.entry((date.year(), date.month())).or_insert(0usize) += 1;
    }
    let Some((&(year, month), &count)) = counts.iter().next() else {
        return "Keine Termine".to_string();
    };
    let mut selected = (year, month);
    let mut selected_count = count;
    for (&year_month, &month_count) in counts.iter().skip(1) {
        if month_count > selected_count {
            selected = year_month;
            selected_count = month_count;
        }
    }
    format!("{} {}", german_month(selected.1), selected.0)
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
    fn template_heading_uses_month_with_most_events_and_breaks_ties_early() {
        let january = NaiveDate::from_ymd_opt(2027, 1, 3).unwrap();
        let february = NaiveDate::from_ymd_opt(2027, 2, 2).unwrap();
        assert_eq!(
            template_heading([january, february, january].into_iter()),
            "Januar 2027"
        );
        assert_eq!(
            template_heading([january, february, february].into_iter()),
            "Februar 2027"
        );
        assert_eq!(
            template_heading([february, january].into_iter()),
            "Januar 2027"
        );
        assert_eq!(template_heading([].into_iter()), "Keine Termine");
    }

    #[test]
    fn output_width_converts_centimeters_and_dpi_to_pixels() {
        assert_eq!(
            output_size_from_cm(Some(20.0), Some(300)).unwrap(),
            Some(OutputSize {
                width_px: 2362,
                dpi: 300,
            })
        );
        assert_eq!(
            output_size_from_cm(Some(21.0), Some(600)).unwrap(),
            Some(OutputSize {
                width_px: 4961,
                dpi: 600,
            })
        );
        assert_eq!(output_size_from_cm(None, None).unwrap(), None);
        assert!(output_size_from_cm(Some(20.0), None).is_err());
        assert!(output_size_from_cm(Some(0.0), Some(300)).is_err());
        assert!(output_size_from_cm(Some(f32::INFINITY), Some(300)).is_err());
        assert!(output_size_from_cm(Some(20.0), Some(0)).is_err());
        assert!(output_size_from_cm(Some(100.0), Some(600)).is_err());
    }

    #[test]
    fn output_width_scales_content_without_distorting_it() {
        let image = RgbImage::from_pixel(4, 2, Rgb([0, 0, 0]));
        let scaled = scale_to_width(
            image,
            OutputSize {
                width_px: 6,
                dpi: 300,
            },
        )
        .unwrap();
        assert_eq!(scaled.dimensions(), (6, 3));
        assert_eq!(scaled.get_pixel(0, 0), &Rgb([0, 0, 0]));
    }

    #[test]
    fn vertical_crop_removes_only_outer_white_rows() {
        let mut image = RgbImage::from_pixel(5, 8, Rgb([255, 255, 255]));
        image.put_pixel(1, 2, Rgb([0, 0, 0]));
        image.put_pixel(3, 5, Rgb([0, 0, 0]));
        let cropped = crop_vertical_to_content(image).unwrap();
        assert_eq!(cropped.dimensions(), (5, 4));
        assert_eq!(cropped.get_pixel(1, 0), &Rgb([0, 0, 0]));
        assert_eq!(cropped.get_pixel(3, 3), &Rgb([0, 0, 0]));
    }

    #[test]
    fn renderer_crops_unused_width_and_honors_configured_width() {
        let start = get_timestamp_localized("20270103T093000Z".to_string()).unwrap();
        let event = Event {
            summary: "Short title".to_string(),
            start: start.clone(),
            end: start + Duration::hours(1),
            all_day: false,
            location: String::new(),
            status: String::new(),
        };
        let path =
            std::env::temp_dir().join(format!("ics2csv4all-render-{}.png", std::process::id()));
        let path = path.to_string_lossy().into_owned();
        write_template_png(
            &path,
            std::slice::from_ref(&event),
            &[],
            Rgb([68, 114, 196]),
            &["/".to_string()],
            31.5,
            None,
        )
        .unwrap();
        let cropped = image::open(&path).unwrap();
        assert!(cropped.width() < ((TABLE_RIGHT - TABLE_LEFT) * OUTPUT_SCALE) as u32);
        std::fs::remove_file(&path).unwrap();

        write_template_png(
            &path,
            &[event],
            &[],
            Rgb([68, 114, 196]),
            &["/".to_string()],
            31.5,
            Some(OutputSize {
                width_px: 2000,
                dpi: 300,
            }),
        )
        .unwrap();
        let rendered = image::open(&path).unwrap().to_rgb8();
        assert_eq!(rendered.width(), 2000);
        assert!((0..rendered.width()).any(|x| *rendered.get_pixel(x, 0) != Rgb([255, 255, 255])));
        assert!((0..rendered.width())
            .any(|x| { *rendered.get_pixel(x, rendered.height() - 1) != Rgb([255, 255, 255]) }));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn png_stores_requested_dpi_metadata() {
        let image = RgbImage::from_pixel(2, 1, Rgb([0, 0, 0]));
        let mut encoded = Vec::new();
        encode_png_with_dpi(&image, &mut encoded, 300).unwrap();
        let decoder = png::Decoder::new(std::io::Cursor::new(encoded));
        let reader = decoder.read_info().unwrap();
        let dimensions = reader.info().pixel_dims.unwrap();
        assert_eq!(dimensions.xppu, 11_811);
        assert_eq!(dimensions.yppu, 11_811);
        assert_eq!(dimensions.unit, png::Unit::Meter);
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
    fn configured_strings_split_event_titles_literally() {
        assert_eq!(
            summary_parts("Featured event / Topic", &["/".to_string()]),
            vec!["Featured event".to_string(), "Topic".to_string()]
        );
        assert_eq!(
            summary_parts("Name I Topic", &[" I ".to_string()]),
            ["Name", "Topic"]
        );
        assert_eq!(
            summary_parts("A - B/C", &["-".to_string(), "/".to_string()]),
            ["A", "B", "C"]
        );
        assert_eq!(summary_parts("/", &["/".to_string()]), [""]);
        assert_eq!(summary_parts("A", &[String::new()]), ["A"]);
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
