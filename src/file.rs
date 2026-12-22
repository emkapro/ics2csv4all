pub mod json {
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
        pub output_width_cm: Option<f32>,
        pub output_height_cm: Option<f32>,
        pub output_dpi: Option<u32>,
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
            assert_eq!(config.output_width_cm, None);
            assert_eq!(config.output_height_cm, None);
            assert_eq!(config.output_dpi, None);

            let config: Config = serde_json::from_str(
                r##"{"cal_url":"https://example.invalid","highlight_terms":["Meeting"],"highlight_color":"#12aBcD","line_break_chars":["|"," I "],"font_size":24.0,"output_width_cm":20.0,"output_height_cm":12.0,"output_dpi":300}"##,
            )
            .unwrap();
            assert_eq!(config.highlight_terms, ["Meeting"]);
            assert_eq!(config.highlight_color, "#12aBcD");
            assert_eq!(config.line_break_chars, ["|", " I "]);
            assert_eq!(config.output_width_cm, Some(20.0));
            assert_eq!(config.output_height_cm, Some(12.0));
            assert_eq!(config.output_dpi, Some(300));
            assert_eq!(config.font_size, 24.0);
        }
    }
}
