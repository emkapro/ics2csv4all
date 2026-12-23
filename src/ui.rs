pub mod cli {
    use chrono::{DateTime, FixedOffset, NaiveDate};
    use inquire::{validator::Validation, Text};
    use std::{error::Error, io};

    use crate::helper::calendar::get_timestamp_localized;

    pub(super) fn validate_date(input: &str) -> Validation {
        if NaiveDate::parse_from_str(input, "%Y-%m-%d").is_ok() {
            Validation::Valid
        } else {
            Validation::Invalid("Bitte ein gültiges Datum im Format JJJJ-MM-TT eingeben.".into())
        }
    }

    pub fn get_input_desired_date(prompt: &str) -> Result<DateTime<FixedOffset>, Box<dyn Error>> {
        let date = Text::new(prompt)
            .with_validator(|input: &str| Ok(validate_date(input)))
            .prompt()?;

        Ok(get_timestamp_localized(format!(
            "{}T000000Z",
            date.replace('-', "")
        ))?)
    }

    pub fn print_header() {
        println!("ics2csv4all v{}", env!("CARGO_PKG_VERSION"));
    }

    pub fn confirm_with_enter() {
        println!("Zum Beenden Eingabetaste drücken.");
        let mut input = String::new();
        let _ = io::stdin().read_line(&mut input);
    }
}

#[cfg(test)]
mod tests {
    use inquire::validator::Validation;

    use super::cli::validate_date;

    #[test]
    fn date_prompt_accepts_valid_dates_and_rejects_invalid_dates() {
        assert!(matches!(validate_date("2027-01-31"), Validation::Valid));
        assert!(matches!(
            validate_date("2027-02-30"),
            Validation::Invalid(_)
        ));
        assert!(matches!(
            validate_date("31.01.2027"),
            Validation::Invalid(_)
        ));
    }
}
