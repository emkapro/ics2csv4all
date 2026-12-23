pub mod calendar {
    use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, NaiveDateTime, ParseError};

    fn is_dst(utc: NaiveDateTime, year: i32) -> bool {
        // EU daylight saving time runs from 01:00 UTC on the last Sunday in March
        // to 01:00 UTC on the last Sunday in October.
        let dst_start = get_last_sunday_in_march(year).and_hms_opt(1, 0, 0).unwrap();
        let dst_end = get_last_sunday_in_october(year)
            .and_hms_opt(1, 0, 0)
            .unwrap();
        utc >= dst_start && utc < dst_end
    }
    pub fn get_short_weekday(timestamp: DateTime<FixedOffset>) -> String {
        let weekday_as_number = timestamp.naive_local().weekday().num_days_from_monday();
        match weekday_as_number {
            0 => return "Mo".to_string(),
            1 => return "Di".to_string(),
            2 => return "Mi".to_string(),
            3 => return "Do".to_string(),
            4 => return "Fr".to_string(),
            5 => return "Sa".to_string(),
            6 => return "So".to_string(),
            _ => return "??".to_string(),
        }
    }
    fn get_last_sunday_in_october(year: i32) -> NaiveDate {
        let date_of_last_day_in_october = NaiveDate::from_ymd_opt(year, 10, 31).unwrap();
        // calc last sunday
        let last_sunday = date_of_last_day_in_october
            - chrono::Duration::days(
                (date_of_last_day_in_october.weekday().num_days_from_sunday()) as i64,
            );
        last_sunday
    }

    fn get_last_sunday_in_march(year: i32) -> NaiveDate {
        let date_of_last_day_in_march = NaiveDate::from_ymd_opt(year, 3, 31).unwrap();
        // calc last sunday
        let last_sunday = date_of_last_day_in_march
            - chrono::Duration::days(
                (date_of_last_day_in_march.weekday().num_days_from_sunday()) as i64,
            );
        last_sunday
    }
    pub fn get_timestamp_localized(timestamp: String) -> Result<DateTime<FixedOffset>, ParseError> {
        let mut timezone: FixedOffset = FixedOffset::east_opt(1 * 3600).unwrap();

        //20241027T100000Z
        let mut fullfillment = "".to_string();

        // for whole day events fullfill the time
        if timestamp.len() == 8 {
            fullfillment = "T000000Z".to_owned();
        }

        let timestamp_utc = match NaiveDateTime::parse_from_str(
            (timestamp + &fullfillment).as_str(),
            "%Y%m%dT%H%M%SZ",
        ) {
            Ok(timestamp_utc) => timestamp_utc.and_utc(),
            Err(error) => return Err(error),
        };

        if is_dst(timestamp_utc.naive_utc(), timestamp_utc.year()) {
            timezone = FixedOffset::east_opt(2 * 3600).unwrap();
        }

        // it's an whole day event, no timezone change since it was already fullfilled
        if fullfillment.len() > 0 {
            timezone = FixedOffset::east_opt(0 * 3600).unwrap();
        }

        return Ok(timestamp_utc.with_timezone(&timezone));
    }
}

#[cfg(test)]
mod tests {
    use super::calendar::get_timestamp_localized;
    use chrono::NaiveDate;

    #[test]
    fn dst_offsets_switch_at_the_exact_utc_transition_instants() {
        // 2027: last Sunday in March is the 28th, last Sunday in October is the 31st.
        assert_eq!(offset_of("20270115T120000Z"), "+0100");
        assert_eq!(offset_of("20270328T005959Z"), "+0100");
        assert_eq!(offset_of("20270328T010000Z"), "+0200");
        assert_eq!(offset_of("20270701T120000Z"), "+0200");
        assert_eq!(offset_of("20271031T005959Z"), "+0200");
        assert_eq!(offset_of("20271031T010000Z"), "+0100");
    }

    #[test]
    fn whole_day_timestamps_keep_utc_and_the_calendar_date() {
        let date = get_timestamp_localized("20270103".to_string()).unwrap();
        assert_eq!(date.format("%z").to_string(), "+0000");
        assert_eq!(
            date.naive_local().date(),
            NaiveDate::from_ymd_opt(2027, 1, 3).unwrap()
        );
    }

    fn offset_of(timestamp: &str) -> String {
        get_timestamp_localized(timestamp.to_string())
            .unwrap()
            .format("%z")
            .to_string()
    }
}
