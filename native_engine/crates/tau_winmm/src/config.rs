use std::{fs, io, path::Path};
use tau_bridge_api::{EngineConfig, EngineMode};

#[derive(Debug)]
pub(crate) struct Config {
    pub enabled: bool,
    pub engine: EngineConfig,
}

impl Config {
    pub fn load(directory: &Path) -> io::Result<Self> {
        match fs::read_to_string(directory.join("tau_native.ini")) {
            Ok(contents) => Self::parse(&contents)
                .map_err(|message| io::Error::new(io::ErrorKind::InvalidData, message)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Self::defaults()),
            Err(error) => Err(error),
        }
    }

    fn defaults() -> Self {
        Self {
            enabled: true,
            engine: EngineConfig::default(),
        }
    }

    fn parse(contents: &str) -> Result<Self, String> {
        let mut config = Self::defaults();
        let mut active_section = true;
        for (line_no, line) in contents.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with([';', '#']) {
                continue;
            }
            if let Some(section) = line.strip_prefix('[').and_then(|line| line.split_once(']')) {
                active_section = section.0.trim().eq_ignore_ascii_case("tau_native");
                continue;
            }
            if !active_section {
                continue;
            }
            let (key, value) = line
                .split_once('=')
                .ok_or_else(|| format!("missing '=' on INI line {}", line_no + 1))?;
            let key = key.trim().to_ascii_lowercase();
            let value = value.trim();
            let scalar = value.split([';', '#']).next().unwrap_or_default().trim();
            let boolean = || match scalar.to_ascii_lowercase().as_str() {
                "1" | "true" | "yes" | "on" => Ok(true),
                "0" | "false" | "no" | "off" => Ok(false),
                _ => Err(format!(
                    "invalid boolean for {key} on INI line {}",
                    line_no + 1
                )),
            };
            match key.as_str() {
                "enabled" => config.enabled &= boolean()?,
                "mode" => config.engine.mode = EngineMode::from_str(scalar),
                "log_perf" => config.engine.log_perf = boolean()?,
                "write_gameplay_feedback" => config.engine.write_gameplay_feedback = boolean()?,
                "lazy_ui_projection" => config.engine.lazy_ui_projection = boolean()?,
                "data_dir" => config.engine.data_dir = path_value(value),
                "state_dir" => config.engine.state_dir = path_value(value),
                _ => {}
            }
        }
        Ok(config)
    }
}

fn path_value(value: &str) -> Option<String> {
    let value = value
        .strip_prefix('"')
        .and_then(|value| value.strip_suffix('"'))
        .unwrap_or(value);
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_defaults_and_overrides() {
        let config = Config::parse("").unwrap();
        assert!(
            config.enabled
                && config.engine.log_perf
                && config.engine.write_gameplay_feedback
                && config.engine.lazy_ui_projection
        );
        assert_eq!(config.engine.mode, EngineMode::MtEcon);
        let config_mt = Config::parse("mode=mt").unwrap();
        assert_eq!(config_mt.engine.mode, EngineMode::MtEcon);
        let config_v3 = Config::parse("mode=vic3").unwrap();
        assert_eq!(config_v3.engine.mode, EngineMode::Vic3);
        let config = Config::parse("\u{feff}[tau_native]\nenabled=0 # pass-through\nenabled=1\nMODE=DryRun\nlog_perf=off\nwrite_gameplay_feedback=no\nlazy_ui_projection=false\ndata_dir=\"C:\\EU4;data\"\n[other]\nmode=vic3").unwrap();
        assert!(!config.enabled || config.engine.mode == EngineMode::Disabled);
        assert_eq!(config.engine.mode, EngineMode::DryRun);
        assert!(
            !config.engine.log_perf
                && !config.engine.write_gameplay_feedback
                && !config.engine.lazy_ui_projection
        );
        assert_eq!(config.engine.data_dir.as_deref(), Some(r"C:\EU4;data"));
        assert!(Config::parse("enabled=maybe").is_err());
    }
}
