pub mod json {
    use crate::export::SummaryReplacement;
    use serde::Deserialize;
    use std::{
        error::Error,
        fs::{self, File},
        io::BufReader,
    };

    #[derive(Deserialize, Debug)]
    pub struct Config {
        pub cal_url: String,
        #[serde(default = "default_highlight_terms")]
        pub highlight_terms: Vec<String>,
        #[serde(default = "default_highlight_color")]
        pub highlight_color: String,
        #[serde(default = "default_line_break_chars")]
        pub line_break_chars: Vec<String>,
        #[serde(default = "default_font_size")]
        pub font_size: f32,
        #[serde(default = "default_output_width_cm")]
        pub output_width_cm: f32,
        #[serde(default = "default_column_gap_cm")]
        pub column_gap_cm: f32,
        #[serde(default = "default_right_padding_cm")]
        pub right_padding_cm: f32,
        #[serde(default)]
        pub summary_replacements: Vec<SummaryReplacement>,
    }

    fn default_highlight_terms() -> Vec<String> {
        vec!["Featured".to_string()]
    }

    fn default_highlight_color() -> String {
        "#4472C4".to_string()
    }

    fn default_line_break_chars() -> Vec<String> {
        vec!["/".to_string()]
    }

    fn default_font_size() -> f32 {
        31.5
    }

    fn default_output_width_cm() -> f32 {
        21.0
    }

    fn default_column_gap_cm() -> f32 {
        0.5
    }

    fn default_right_padding_cm() -> f32 {
        2.0
    }

    pub fn read_config() -> Result<Config, Box<dyn Error>> {
        let filename = "config.json";
        let reader = BufReader::new(File::open(filename)?);
        Ok(serde_json::from_reader(reader)?)
    }

    pub fn delete(file: &str) -> std::io::Result<()> {
        fs::remove_file(file)?;
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::Config;

        #[test]
        fn config_options_have_defaults_and_accept_overrides() {
            let config: Config =
                serde_json::from_str(r#"{"cal_url":"https://example.invalid"}"#).unwrap();
            assert_eq!(config.highlight_terms, ["Featured"]);
            assert_eq!(config.highlight_color, "#4472C4");
            assert_eq!(config.line_break_chars, ["/"]);
            assert_eq!(config.font_size, 31.5);
            assert_eq!(config.output_width_cm, 21.0);
            assert_eq!(config.column_gap_cm, 0.5);
            assert_eq!(config.right_padding_cm, 2.0);
            assert!(config.summary_replacements.is_empty());

            let config: Config = serde_json::from_str(
                r##"{"cal_url":"https://example.invalid","highlight_terms":["Meeting"],"highlight_color":"#12aBcD","line_break_chars":["|"," I "],"font_size":24.0,"output_width_cm":20.0,"column_gap_cm":0.7,"right_padding_cm":1.25,"summary_replacements":[{"find":"Youth activity","replace":"Jugendprogramm"}]}"##,
            )
            .unwrap();
            assert_eq!(config.highlight_terms, ["Meeting"]);
            assert_eq!(config.highlight_color, "#12aBcD");
            assert_eq!(config.line_break_chars, ["|", " I "]);
            assert_eq!(config.output_width_cm, 20.0);
            assert_eq!(config.column_gap_cm, 0.7);
            assert_eq!(config.right_padding_cm, 1.25);
            assert_eq!(config.summary_replacements.len(), 1);
            assert_eq!(config.summary_replacements[0].find, "Youth activity");
            assert_eq!(config.summary_replacements[0].replace, "Jugendprogramm");
            assert_eq!(config.font_size, 24.0);
        }
    }
}
