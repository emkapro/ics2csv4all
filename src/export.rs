use std::{collections::BTreeMap, error::Error, fmt::Write as FmtWrite, io};

use ab_glyph::{point, Font, FontArc, GlyphId, PxScale, ScaleFont};
use base64::{engine::general_purpose::STANDARD as BASE64, Engine};
use chrono::{DateTime, Datelike, Duration, FixedOffset, NaiveDate, NaiveDateTime, TimeZone};
use serde::Deserialize;

use crate::helper::calendar::{get_short_weekday, get_timestamp_localized};

const CANVAS_WIDTH: f32 = 1241.0;
const BODY_TOP: i32 = 208;
const WEEKDAY_X: i32 = 110;
const MAX_CONFIGURED_FONT_SIZE: f32 = 63.0;
const SEPARATOR_PADDING: i32 = 4;
const GROUP_GAP: i32 = SEPARATOR_PADDING * 2 + 1;
const EMBEDDED_FONT_FAMILY: &str = "Ics2CsvLiberationSans";
const SVG_FONT_FAMILY: &str = "Ics2CsvLiberationSans, Arial, Liberation Sans, sans-serif";

#[derive(Clone, Debug, Deserialize)]
pub struct SummaryReplacement {
    pub find: String,
    pub replace: String,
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
    uid: Option<String>,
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
) -> Result<(Vec<Event>, Vec<String>), Box<dyn Error>> {
    let start_date = range_start.naive_local().date();
    let end_date = range_end.naive_local().date();
    let mut current: Option<EventBuilder> = None;
    let mut current_error: Option<String> = None;
    let mut events = Vec::new();
    let mut warnings = Vec::new();

    for property in ical::PropertyParser::from_reader(ics.as_bytes()) {
        let property = property
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error.to_string()))?;
        let value = property.value.as_deref().unwrap_or_default();

        if property.name == "BEGIN" && value == "VEVENT" {
            current = Some(EventBuilder::default());
            current_error = None;
            continue;
        }
        if property.name == "END" && value == "VEVENT" {
            if let Some(mut builder) = current.take() {
                let uid = builder.uid.take();
                if let Some(reason) = current_error.take() {
                    warnings.push(format!(
                        "Termin übersprungen (UID {}): {reason}",
                        uid.as_deref().unwrap_or("unbekannt")
                    ));
                } else if let Some(event) = builder.finish() {
                    let date = event.start.naive_local().date();
                    if date >= start_date && date <= end_date {
                        events.push(event);
                    }
                } else {
                    warnings.push(format!(
                        "Termin übersprungen (UID {}): DTSTART fehlt",
                        uid.as_deref().unwrap_or("unbekannt")
                    ));
                }
            }
            continue;
        }

        let Some(builder) = current.as_mut() else {
            continue;
        };
        match property.name.as_str() {
            "DTSTART" => {
                if current_error.is_none() {
                    match parse_ics_timestamp(value, property.params.as_ref()) {
                        Ok((timestamp, all_day)) => {
                            builder.start = Some(timestamp);
                            builder.all_day = all_day;
                        }
                        Err(error) => {
                            current_error = Some(format!("DTSTART ungültig: {error}"));
                        }
                    }
                }
            }
            "DTEND" => {
                if current_error.is_none() {
                    match parse_ics_timestamp(value, property.params.as_ref()) {
                        Ok((timestamp, _)) => builder.end = Some(timestamp),
                        Err(error) => {
                            current_error = Some(format!("DTEND ungültig: {error}"));
                        }
                    }
                }
            }
            "SUMMARY" => builder.summary = value.to_string(),
            "LOCATION" => builder.location = value.to_string(),
            "STATUS" => builder.status = value.to_string(),
            "UID" => builder.uid = Some(value.to_string()),
            _ => {}
        }
    }

    events.sort_by(|left, right| left.start.cmp(&right.start));
    Ok((events, warnings))
}

pub fn apply_summary_replacements(events: &mut [Event], replacements: &[SummaryReplacement]) {
    for event in events {
        for replacement in replacements {
            if !replacement.find.is_empty() {
                event.summary = event
                    .summary
                    .replace(&replacement.find, &replacement.replace);
            }
        }
    }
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
    let mut unescaped = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            unescaped.push(character);
            continue;
        }
        match characters.next() {
            Some('n') | Some('N') => unescaped.push('\n'),
            Some(',') => unescaped.push(','),
            Some(';') => unescaped.push(';'),
            Some('\\') => unescaped.push('\\'),
            Some(other) => {
                unescaped.push('\\');
                unescaped.push(other);
            }
            None => unescaped.push('\\'),
        }
    }
    unescaped
}

fn text_width(scale: PxScale, font: &FontArc, text: &str) -> u32 {
    let scaled_font = font.as_scaled(scale);
    let mut width = 0f32;
    let mut last_glyph: Option<GlyphId> = None;
    for character in text.chars() {
        let glyph_id = scaled_font.glyph_id(character);
        let glyph = glyph_id.with_scale_and_position(scale, point(width, scaled_font.ascent()));
        width += scaled_font.h_advance(glyph_id);
        if scaled_font.outline_glyph(glyph).is_some() {
            if let Some(last_glyph) = last_glyph {
                width += scaled_font.kern(glyph_id, last_glyph);
            }
            last_glyph = Some(glyph_id);
        }
    }
    width as u32
}

fn invalid_data(message: impl Into<String>) -> Box<dyn Error> {
    Box::new(io::Error::new(io::ErrorKind::InvalidData, message.into()))
}

pub fn validate_output_dimensions(
    width_cm: f32,
    column_gap_cm: f32,
    right_padding_cm: f32,
) -> Result<(), Box<dyn Error>> {
    if !width_cm.is_finite() || width_cm <= 0.0 {
        return Err(invalid_data("SVG-Breite muss positiv und endlich sein"));
    }
    if !column_gap_cm.is_finite() || column_gap_cm < 0.0 || column_gap_cm >= width_cm {
        return Err(invalid_data(
            "Spaltenabstand muss mindestens 0 und kleiner als die SVG-Breite sein",
        ));
    }
    if !right_padding_cm.is_finite() || right_padding_cm < 0.0 || right_padding_cm >= width_cm {
        return Err(invalid_data(
            "Rechter Sicherheitsabstand muss mindestens 0 und kleiner als die SVG-Breite sein",
        ));
    }
    Ok(())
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

pub fn write_schedule_svg(
    output_path: &str,
    events: &[Event],
    highlight_terms: &[String],
    highlight_color: [u8; 3],
    line_break_chars: &[String],
    font_size: f32,
    output_width_cm: f32,
    column_gap_cm: f32,
    right_padding_cm: f32,
) -> Result<(), Box<dyn Error>> {
    validate_font_size(font_size)?;
    validate_output_dimensions(output_width_cm, column_gap_cm, right_padding_cm)?;

    // Liberation Sans is metrically compatible with Arial and can be bundled for stable layout.
    let regular_font = FontArc::try_from_slice(include_bytes!(
        "../template/fonts/LiberationSans-Regular.ttf"
    ))?;
    let bold_font =
        FontArc::try_from_slice(include_bytes!("../template/fonts/LiberationSans-Bold.ttf"))?;
    let layout_scale = PxScale::from(font_size);
    let gap = centimeters_to_svg_units(column_gap_cm, output_width_cm);
    let configured_weekday_width = text_width(layout_scale, &regular_font, "Mi") as f32;
    let configured_date_x = WEEKDAY_X as f32 + configured_weekday_width + gap;
    let configured_date_width = text_width(layout_scale, &regular_font, "31.12") as f32;
    let configured_time_width = text_width(layout_scale, &regular_font, "23:59") as f32;
    let configured_time_x = configured_date_x + configured_date_width + gap;
    let configured_summary_x = configured_time_x + configured_time_width + gap;
    let configured_max_text_width =
        max_summary_width(configured_summary_x, output_width_cm, right_padding_cm);
    if configured_max_text_width == 0 {
        return Err(invalid_data("Spaltenabstand lässt keinen Platz für Titel"));
    }

    let mut grouped: BTreeMap<NaiveDate, Vec<&Event>> = BTreeMap::new();
    for event in events {
        grouped
            .entry(event.start.naive_local().date())
            .or_default()
            .push(event);
    }

    let font_height_ratio = [&regular_font, &bold_font]
        .into_iter()
        .map(|font| {
            let metrics = font.as_scaled(layout_scale);
            (metrics.ascent() - metrics.descent()) / font_size
        })
        .fold(1.0_f32, f32::max);
    let render_font_size = font_size;
    let line_height = (render_font_size * font_height_ratio).ceil().max(17.0) as i32;
    let render_scale = PxScale::from(render_font_size);
    let weekday_width = text_width(render_scale, &regular_font, "Mi") as f32;
    let date_x = WEEKDAY_X as f32 + weekday_width + gap;
    let date_width = text_width(render_scale, &regular_font, "31.12") as f32;
    let time_width = text_width(render_scale, &regular_font, "23:59") as f32;
    let time_x = date_x + date_width + gap;
    let summary_x = time_x + time_width + gap;
    let max_text_width = max_summary_width(summary_x, output_width_cm, right_padding_cm);
    let black = "#000000";
    let highlight_color = svg_color(highlight_color);

    let range_title = template_heading(events.iter().map(|event| event.start.naive_local().date()));
    let title_top = 148.0;
    let mut contents = String::new();
    append_svg_text(
        &mut contents,
        WEEKDAY_X as f32,
        title_top,
        render_font_size,
        &bold_font,
        "700",
        black,
        &range_title,
    )?;

    let view_bottom;
    if grouped.is_empty() {
        let message_top = BODY_TOP as f32;
        let message = "Keine Termine im gewählten Zeitraum.";
        append_svg_text(
            &mut contents,
            summary_x,
            message_top,
            render_font_size,
            &regular_font,
            "400",
            black,
            message,
        )?;
        view_bottom = text_bottom(message_top, render_font_size, &regular_font);
    } else {
        let mut y = BODY_TOP;
        for (date, day_events) in grouped {
            for (event_index, event) in day_events.iter().enumerate() {
                let is_highlighted = is_highlighted(&event.summary, highlight_terms);
                let font = if is_highlighted {
                    &bold_font
                } else {
                    &regular_font
                };
                let lines = render_lines(
                    &event.summary,
                    font,
                    line_break_chars,
                    render_font_size,
                    max_text_width,
                );
                if lines
                    .iter()
                    .any(|line| text_width(render_scale, font, line) > max_text_width)
                {
                    return Err(invalid_data(
                        "Einzelnes Wort passt nicht in die Titelspalte",
                    ));
                }
                for (index, line) in lines.iter().enumerate() {
                    let line_y = y as f32;
                    if index == 0 {
                        if event_index == 0 {
                            append_svg_text(
                                &mut contents,
                                WEEKDAY_X as f32,
                                centered_text_top(
                                    line_y,
                                    line_height as f32,
                                    render_font_size,
                                    &regular_font,
                                ),
                                render_font_size,
                                &regular_font,
                                "400",
                                black,
                                &get_short_weekday(event.start.clone()),
                            )?;
                            append_svg_text(
                                &mut contents,
                                date_x,
                                centered_text_top(
                                    line_y,
                                    line_height as f32,
                                    render_font_size,
                                    &regular_font,
                                ),
                                render_font_size,
                                &regular_font,
                                "400",
                                black,
                                &date.format("%d.%m").to_string(),
                            )?;
                        }
                        if !event.all_day {
                            append_svg_text(
                                &mut contents,
                                time_x,
                                centered_text_top(
                                    line_y,
                                    line_height as f32,
                                    render_font_size,
                                    &regular_font,
                                ),
                                render_font_size,
                                &regular_font,
                                "400",
                                black,
                                &event.start.format("%H:%M").to_string(),
                            )?;
                        }
                    }
                    let (color, weight, font) = if is_highlighted {
                        (highlight_color.as_str(), "700", &bold_font)
                    } else {
                        (black, "400", &regular_font)
                    };
                    append_svg_text(
                        &mut contents,
                        summary_x,
                        centered_text_top(line_y, line_height as f32, render_font_size, font),
                        render_font_size,
                        font,
                        weight,
                        color,
                        line,
                    )?;
                    y = y
                        .checked_add(line_height)
                        .ok_or_else(|| invalid_data("SVG-Höhe ist zu groß"))?;
                }
            }
            let rule_y = y
                .checked_add(SEPARATOR_PADDING)
                .ok_or_else(|| invalid_data("SVG-Höhe ist zu groß"))?;
            writeln!(
                contents,
                "<line x1=\"{WEEKDAY_X}\" y1=\"{rule_y}\" x2=\"{:.2}\" y2=\"{rule_y}\" stroke=\"{black}\" stroke-width=\"1\" />",
                CANVAS_WIDTH + WEEKDAY_X as f32 - 0.5,
            )?;
            y = y
                .checked_add(GROUP_GAP)
                .ok_or_else(|| invalid_data("SVG-Höhe ist zu groß"))?;
        }
        view_bottom = (y - GROUP_GAP + SEPARATOR_PADDING + 1) as f32;
    }

    let view_top = title_top;
    let view_height = view_bottom - view_top;
    let output_height_cm = view_height * output_width_cm / CANVAS_WIDTH;
    let mut svg = String::new();
    writeln!(
        svg,
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{output_width_cm:.3}cm\" height=\"{output_height_cm:.3}cm\" viewBox=\"0 {view_top:.2} {CANVAS_WIDTH:.0} {view_height:.2}\" version=\"1.1\">"
    )?;
    writeln!(
        svg,
        "<metadata id=\"embedded-font-license\">{}</metadata>",
        escape_xml(include_str!("../template/fonts/OFL.txt"))
    )?;
    let regular_font_data = BASE64.encode(include_bytes!(
        "../template/fonts/LiberationSans-Regular.ttf"
    ));
    let bold_font_data = BASE64.encode(include_bytes!("../template/fonts/LiberationSans-Bold.ttf"));
    writeln!(
        svg,
        "<style>@font-face{{font-family:'{EMBEDDED_FONT_FAMILY}';font-style:normal;font-weight:400;src:url(data:font/ttf;base64,{regular_font_data}) format('truetype')}}@font-face{{font-family:'{EMBEDDED_FONT_FAMILY}';font-style:normal;font-weight:700;src:url(data:font/ttf;base64,{bold_font_data}) format('truetype')}}</style>"
    )?;
    writeln!(svg, "<rect x=\"0\" y=\"{view_top:.2}\" width=\"{CANVAS_WIDTH:.0}\" height=\"{view_height:.2}\" fill=\"#ffffff\" />")?;
    writeln!(svg, "<g transform=\"translate(-{WEEKDAY_X} 0)\">")?;
    svg.push_str(&contents);
    svg.push_str("</g>\n");
    svg.push_str("</svg>\n");
    std::fs::write(output_path, svg)?;
    Ok(())
}

fn append_svg_text(
    svg: &mut String,
    x: f32,
    top: f32,
    font_size: f32,
    font: &FontArc,
    weight: &str,
    color: &str,
    text: &str,
) -> Result<(), std::fmt::Error> {
    let scaled_font = font.as_scaled(PxScale::from(font_size));
    let baseline = top + scaled_font.ascent();
    let length_attributes = if text.is_empty() {
        String::new()
    } else {
        format!(
            " textLength=\"{}\" lengthAdjust=\"spacingAndGlyphs\"",
            text_width(PxScale::from(font_size), font, text)
        )
    };
    writeln!(
        svg,
        "<text x=\"{x:.2}\" y=\"{baseline:.2}\" font-family=\"{SVG_FONT_FAMILY}\" font-size=\"{font_size:.2}\" font-weight=\"{weight}\" fill=\"{color}\"{length_attributes}>{}</text>",
        escape_xml(text)
    )
}

fn text_bottom(top: f32, font_size: f32, font: &FontArc) -> f32 {
    let metrics = font.as_scaled(PxScale::from(font_size));
    top + metrics.ascent() - metrics.descent()
}

fn centimeters_to_svg_units(distance_cm: f32, output_width_cm: f32) -> f32 {
    distance_cm * CANVAS_WIDTH / output_width_cm
}

fn max_summary_width(summary_x: f32, output_width_cm: f32, right_padding_cm: f32) -> u32 {
    (CANVAS_WIDTH + WEEKDAY_X as f32
        - summary_x
        - centimeters_to_svg_units(right_padding_cm, output_width_cm))
    .max(0.0)
    .floor() as u32
}

fn centered_text_top(line_top: f32, line_height: f32, font_size: f32, font: &FontArc) -> f32 {
    let metrics = font.as_scaled(PxScale::from(font_size));
    line_top + (line_height - metrics.ascent() + metrics.descent()) / 2.0
}

fn escape_xml(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            character if !character.is_control() || matches!(character, '\t' | '\n' | '\r') => {
                escaped.push(character)
            }
            _ => escaped.push('\u{fffd}'),
        }
    }
    escaped
}

fn svg_color(color: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", color[0], color[1], color[2])
}

pub fn validate_font_size(font_size: f32) -> Result<(), Box<dyn Error>> {
    if !(1.0..=MAX_CONFIGURED_FONT_SIZE).contains(&font_size) {
        return Err(invalid_data("Schriftgröße muss zwischen 1 und 63 liegen"));
    }
    Ok(())
}

pub fn parse_highlight_color(value: &str) -> Result<[u8; 3], Box<dyn Error>> {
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
    Ok([
        u8::from_str_radix(&hex[0..2], 16)?,
        u8::from_str_radix(&hex[2..4], 16)?,
        u8::from_str_radix(&hex[4..6], 16)?,
    ])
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
    let scale = PxScale::from(font_size);
    let mut lines = Vec::new();
    for text in summary_parts(summary, line_break_chars) {
        let mut current = String::new();
        for word in text.split_whitespace() {
            let candidate = if current.is_empty() {
                word.to_string()
            } else {
                format!("{current} {word}")
            };
            if text_width(scale, font, &candidate) <= max_text_width {
                current = candidate;
                continue;
            }
            if !current.is_empty() {
                lines.push(std::mem::take(&mut current));
            }
            current = word.to_string();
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
        let (events, warnings) = events_in_range(ics, &start, &end).unwrap();
        assert!(warnings.is_empty());

        assert_eq!(events.len(), 31);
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
    fn unparseable_events_are_skipped_with_a_warning() {
        let ics = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:bad-event\nDTSTART;TZID=Europe/Paris:20270103T090000\nSUMMARY:Bad event\nEND:VEVENT\nBEGIN:VEVENT\nUID:good-event\nDTSTART:20270103T090000Z\nSUMMARY:Good event\nEND:VEVENT\nBEGIN:VEVENT\nSUMMARY:Without start\nEND:VEVENT\nEND:VCALENDAR\n";
        let start = get_timestamp_localized("20270101T000000Z".to_string()).unwrap();
        let end = get_timestamp_localized("20270131T235959Z".to_string()).unwrap();
        let (events, warnings) = events_in_range(ics, &start, &end).unwrap();

        assert_eq!(events.len(), 1);
        assert_eq!(events[0].summary, "Good event");
        assert_eq!(warnings.len(), 2);
        assert!(warnings[0].contains("bad-event"));
        assert!(warnings[0].contains("Europe/Paris"));
        assert!(warnings[1].contains("unbekannt"));
        assert!(warnings[1].contains("DTSTART fehlt"));
    }

    #[test]
    fn escaped_sequences_are_unescaped_in_a_single_pass() {
        assert_eq!(unescape_text(r"line\nbreak"), "line\nbreak");
        assert_eq!(unescape_text(r"backslash\\n"), "backslash\\n");
        assert_eq!(unescape_text(r"semi\;colon\,comma"), "semi;colon,comma");
        assert_eq!(unescape_text("dangling\\"), "dangling\\");
    }

    #[test]
    fn summary_replacements_are_ordered_literal_and_replace_all_occurrences() {
        let start = get_timestamp_localized("20270103T093000Z".to_string()).unwrap();
        let mut events = vec![Event {
            summary: "Meeting with Meeting and meeting".to_string(),
            start: start.clone(),
            end: start + Duration::hours(1),
            all_day: false,
            location: "Office".to_string(),
            status: String::new(),
        }];
        let replacements = vec![
            SummaryReplacement {
                find: String::new(),
                replace: "ignored".to_string(),
            },
            SummaryReplacement {
                find: "Meeting".to_string(),
                replace: "Sync".to_string(),
            },
            SummaryReplacement {
                find: "Sync".to_string(),
                replace: "Stand-up".to_string(),
            },
        ];

        apply_summary_replacements(&mut events, &replacements);

        assert_eq!(events[0].summary, "Stand-up with Stand-up and meeting");
        assert_eq!(events[0].location, "Office");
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
    fn svg_width_and_spacing_are_validated_in_centimeters() {
        assert!(validate_output_dimensions(21.0, 0.5, 2.0).is_ok());
        assert!(validate_output_dimensions(21.0, 0.0, 0.0).is_ok());
        assert!(validate_output_dimensions(0.0, 0.5, 2.0).is_err());
        assert!(validate_output_dimensions(f32::INFINITY, 0.5, 2.0).is_err());
        assert!(validate_output_dimensions(21.0, -0.1, 2.0).is_err());
        assert!(validate_output_dimensions(21.0, f32::NAN, 2.0).is_err());
        assert!(validate_output_dimensions(21.0, 0.5, -0.1).is_err());
        assert!(validate_output_dimensions(21.0, 0.5, f32::NAN).is_err());
        assert!(validate_output_dimensions(1.0, 1.0, 0.0).is_err());
        assert!(validate_output_dimensions(21.0, 0.5, 21.0).is_err());
    }

    #[test]
    fn configured_column_gap_maps_to_the_requested_physical_distance() {
        let user_units = centimeters_to_svg_units(0.5, 21.0);
        let physical_gap_cm = user_units * 21.0 / CANVAS_WIDTH;
        assert!((physical_gap_cm - 0.5).abs() < 0.00001);
    }

    #[test]
    fn configured_right_padding_maps_to_physical_distance() {
        let output_width_cm = 21.0;
        let requested_padding_cm = 2.0;
        let summary_x = 300.0;
        let text_width = max_summary_width(summary_x, output_width_cm, requested_padding_cm) as f32;
        let right_padding_cm = (CANVAS_WIDTH + WEEKDAY_X as f32 - summary_x - text_width)
            * output_width_cm
            / CANVAS_WIDTH;

        assert!(right_padding_cm >= requested_padding_cm);
        assert!(right_padding_cm - requested_padding_cm < output_width_cm / CANVAS_WIDTH);
    }

    #[test]
    fn text_is_centered_with_equal_clearance_above_and_below_separator() {
        let font = FontArc::try_from_slice(include_bytes!(
            "../template/fonts/LiberationSans-Regular.ttf"
        ))
        .unwrap();
        let line_top = 100.0;
        let line_height = 36.0;
        let font_size = 28.0;
        let text_top = centered_text_top(line_top, line_height, font_size, &font);
        let text_bottom = text_bottom(text_top, font_size, &font);
        assert!((text_top - line_top - (line_top + line_height - text_bottom)).abs() < 0.001);
    }

    #[test]
    fn separator_keeps_clearance_from_text_at_different_font_sizes() {
        let regular = FontArc::try_from_slice(include_bytes!(
            "../template/fonts/LiberationSans-Regular.ttf"
        ))
        .unwrap();
        let bold =
            FontArc::try_from_slice(include_bytes!("../template/fonts/LiberationSans-Bold.ttf"))
                .unwrap();

        for font_size in [1.0, 31.5, 36.0] {
            let scale = PxScale::from(font_size);
            let font_height_ratio = [&regular, &bold]
                .into_iter()
                .map(|font| {
                    let metrics = font.as_scaled(scale);
                    (metrics.ascent() - metrics.descent()) / font_size
                })
                .fold(1.0_f32, f32::max);

            for line_height in [17.0, 36.0] {
                let render_font_size = font_size.min(line_height / font_height_ratio);
                for font in [&regular, &bold] {
                    let text_top = centered_text_top(100.0, line_height, render_font_size, font);
                    let text_bottom = text_bottom(text_top, render_font_size, font);
                    let separator_y = 100.0 + line_height + SEPARATOR_PADDING as f32;
                    assert!(separator_y - text_bottom >= SEPARATOR_PADDING as f32 - 0.001);
                }
            }
        }
    }

    #[test]
    fn renderer_writes_selectable_embedded_font_svg_with_configured_dimensions() {
        let start = get_timestamp_localized("20270103T093000Z".to_string()).unwrap();
        let event = Event {
            summary: "Featured & <Topic>".to_string(),
            start: start.clone(),
            end: start + Duration::hours(1),
            all_day: false,
            location: String::new(),
            status: String::new(),
        };
        let path =
            std::env::temp_dir().join(format!("ics2csv4all-render-{}.svg", std::process::id()));
        let path = path.to_string_lossy().into_owned();
        write_schedule_svg(
            &path,
            &[event],
            &["Featured".to_string()],
            [68, 114, 196],
            &["/".to_string()],
            31.5,
            21.0,
            0.5,
            2.0,
        )
        .unwrap();
        let svg = std::fs::read_to_string(&path).unwrap();
        assert!(svg
            .starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"21.000cm\" height=\""));
        assert!(svg.contains("viewBox=\"0 148.00 1241 "));
        assert!(svg.contains("<g transform=\"translate(-110 0)\">"));
        assert!(svg.contains("x1=\"110\" y1=\""));
        assert!(svg.contains("x2=\"1350.50\""));
        assert!(svg.contains(&format!("font-family=\"{SVG_FONT_FAMILY}\"")));
        assert_eq!(svg.matches("@font-face").count(), 2);
        assert!(svg.contains("data:font/ttf;base64,"));
        assert!(svg.contains("SIL OPEN FONT LICENSE Version 1.1"));
        assert!(svg.contains("lengthAdjust=\"spacingAndGlyphs\""));
        assert!(svg.contains("<text "));
        assert!(svg.contains("Januar 2027"));
        assert!(svg.contains(">So</text>"));
        assert!(svg.contains(">03.01</text>"));
        assert!(!svg.contains("So 03.01."));
        assert!(svg.contains("Featured &amp; &lt;Topic&gt;"));
        assert!(svg.contains("stroke=\"#000000\""));
        assert!(svg.contains("fill=\"#4472C4\""));
        assert!(svg.ends_with("</svg>\n"));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn mock_titles_of_different_lengths_use_the_full_summary_column() {
        let ics = include_str!("../mock/mock.ics");
        let start = get_timestamp_localized("20270101T000000Z".to_string()).unwrap();
        let end = get_timestamp_localized("20270131T235959Z".to_string()).unwrap();
        let (all_events, _) = events_in_range(ics, &start, &end).unwrap();
        let events = all_events
            .iter()
            .filter(|event| event.summary.starts_with("Width probe"))
            .collect::<Vec<_>>();
        assert_eq!(events.len(), 4);

        let regular = FontArc::try_from_slice(include_bytes!(
            "../template/fonts/LiberationSans-Regular.ttf"
        ))
        .unwrap();
        let config: crate::file::json::Config =
            serde_json::from_str(r#"{"cal_url":"https://example.invalid"}"#).unwrap();
        let highlight_color = parse_highlight_color(&config.highlight_color).unwrap();
        let font_size = config.font_size;
        let gap = centimeters_to_svg_units(config.column_gap_cm, config.output_width_cm);
        let configured_date_x =
            WEEKDAY_X as f32 + text_width(PxScale::from(font_size), &regular, "Mi") as f32 + gap;
        let configured_time_x = configured_date_x
            + text_width(PxScale::from(font_size), &regular, "31.12") as f32
            + gap;
        let configured_summary_x = configured_time_x
            + text_width(PxScale::from(font_size), &regular, "23:59") as f32
            + gap;
        let configured_max_text_width = max_summary_width(
            configured_summary_x,
            config.output_width_cm,
            config.right_padding_cm,
        );
        let former_width = (1131.0 - configured_summary_x - 12.0).floor() as u32;
        let too_long_word = "W".repeat(configured_max_text_width as usize + 1);
        assert_eq!(
            render_lines(
                &too_long_word,
                &regular,
                &config.line_break_chars,
                font_size,
                configured_max_text_width
            ),
            vec![too_long_word.clone()]
        );
        assert!(configured_max_text_width > former_width);
        let output_path =
            std::env::temp_dir().join(format!("ics2csv4all-mock-{}.svg", std::process::id()));
        let output_path = output_path.to_string_lossy().into_owned();
        write_schedule_svg(
            &output_path,
            &all_events,
            &config.highlight_terms,
            highlight_color,
            &config.line_break_chars,
            config.font_size,
            config.output_width_cm,
            config.column_gap_cm,
            config.right_padding_cm,
        )
        .unwrap();
        let svg = std::fs::read_to_string(&output_path).unwrap();
        let rendered_font_size = svg
            .lines()
            .find(|line| line.contains("Width probe - exceptionally"))
            .and_then(|line| line.split("font-size=\"").nth(1))
            .and_then(|value| value.split('\"').next())
            .and_then(|value| value.parse::<f32>().ok())
            .unwrap();
        assert_eq!(rendered_font_size, config.font_size);

        let render_scale = PxScale::from(rendered_font_size);
        let date_x = WEEKDAY_X as f32 + text_width(render_scale, &regular, "Mi") as f32 + gap;
        let time_x = date_x + text_width(render_scale, &regular, "31.12") as f32 + gap;
        let summary_x = time_x + text_width(render_scale, &regular, "23:59") as f32 + gap;
        let max_text_width =
            max_summary_width(summary_x, config.output_width_cm, config.right_padding_cm);
        assert_eq!(max_text_width, configured_max_text_width);

        for event in &events {
            let lines = render_lines(
                &event.summary,
                &regular,
                &config.line_break_chars,
                rendered_font_size,
                max_text_width,
            );
            assert!(lines
                .iter()
                .all(|line| svg.contains(&format!(">{line}</text>"))));
            assert_eq!(lines.join(" "), event.summary);
            for pair in lines.windows(2) {
                let next_word = pair[1].split_whitespace().next().unwrap();
                let candidate = format!("{} {next_word}", pair[0]);
                assert!(text_width(render_scale, &regular, &candidate) as u32 > max_text_width);
            }
        }
        let actual_lines = render_lines(
            &events[3].summary,
            &regular,
            &config.line_break_chars,
            rendered_font_size,
            max_text_width,
        );
        let configured_size_lines = render_lines(
            &events[3].summary,
            &regular,
            &config.line_break_chars,
            font_size,
            configured_max_text_width,
        );
        assert_eq!(actual_lines, configured_size_lines);
        assert!(
            render_lines(
                &events[0].summary,
                &regular,
                &config.line_break_chars,
                rendered_font_size,
                max_text_width,
            )
            .len()
                < render_lines(
                    &events[3].summary,
                    &regular,
                    &config.line_break_chars,
                    rendered_font_size,
                    max_text_width,
                )
                .len()
        );
        let oversized_event = Event {
            summary: too_long_word,
            start: events[0].start.clone(),
            end: events[0].end.clone(),
            all_day: false,
            location: String::new(),
            status: String::new(),
        };
        assert!(write_schedule_svg(
            &output_path,
            &[oversized_event],
            &config.highlight_terms,
            highlight_color,
            &config.line_break_chars,
            config.font_size,
            config.output_width_cm,
            config.column_gap_cm,
            config.right_padding_cm,
        )
        .is_err());
        assert_eq!(std::fs::read_to_string(&output_path).unwrap(), svg);
        std::fs::remove_file(&output_path).unwrap();
    }

    #[test]
    fn font_size_must_fit_the_svg_layout() {
        assert!(validate_font_size(1.0).is_ok());
        assert!(validate_font_size(31.5).is_ok());
        assert!(validate_font_size(36.0).is_ok());
        assert!(validate_font_size(36.1).is_ok());
        assert!(validate_font_size(63.0).is_ok());
        assert!(validate_font_size(0.0).is_err());
        assert!(validate_font_size(63.1).is_err());
        assert!(validate_font_size(f32::NAN).is_err());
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
        assert_eq!(parse_highlight_color("#4472C4").unwrap(), [68, 114, 196]);
        assert!(parse_highlight_color("4472C4").is_err());
        assert!(parse_highlight_color("#12FG00").is_err());
    }
}
