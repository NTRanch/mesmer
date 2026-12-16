//! XDG config file: `$XDG_CONFIG_HOME/mesmer/mesmer.toml`
//! (env-first; `~/.config` when `XDG_CONFIG_HOME` is unset or
//! empty), overridable by `--config <path>` or `$MESMER_CONFIG`.
//!
//! Precedence for every setting: explicit flag/env override >
//! config file > compiled-in default. A missing file is not an
//! error — the compiled-in defaults apply, exactly the behaviour
//! the server had before the file existed. A present file that
//! cannot be parsed, or that carries an unknown key or a
//! wrongly-typed or out-of-bounds value, is a startup error
//! (fail closed): a config the operator wrote must never be
//! silently half-read.

use std::path::{Path, PathBuf};

/// The env var naming an explicit config file path.
pub const CONFIG_ENV: &str = "MESMER_CONFIG";

/// Compiled-in defaults — the values the server ran with before
/// the config file existed.
pub const DEFAULT_DUPLEX_BUFFER_BYTES: usize = 1024 * 1024;
pub const DEFAULT_PUMP_DRAIN_SECS: u64 = 2;
pub const DEFAULT_WORKER_THREADS: usize = 2;
pub const DEFAULT_PROFILE_FILE_BYTES_MAX: u64 = 64 * 1024;
pub const DEFAULT_PLAYLIST_FILE_BYTES_MAX: u64 = 64 * 1024;

/// Bounds: config values are operator input, so each numeric
/// setting carries an explicit sane range.
const DUPLEX_BUFFER_BYTES_MIN: usize = 1024;
const DUPLEX_BUFFER_BYTES_MAX: usize = 64 * 1024 * 1024;
const PUMP_DRAIN_SECS_MAX: u64 = 600;
const WORKER_THREADS_MAX: usize = 64;
const FILE_BYTES_MAX_LIMIT: u64 = 1024 * 1024 * 1024;

/// The server's behaviour settings, resolved from the config
/// file over the compiled-in defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Data root (profiles, playlists). `None` keeps the
    /// historical contract: `$MESMER_DATA_DIR` must name it.
    pub data_dir: Option<PathBuf>,
    /// State root (the disclosure log). `None` = the data root.
    pub state_dir: Option<PathBuf>,
    /// Duplex buffer between the era guard and the SDK service.
    pub duplex_buffer_bytes: usize,
    /// Bound on the pump drain at shutdown, in seconds.
    pub pump_drain_secs: u64,
    /// Tokio runtime worker threads.
    pub worker_threads: usize,
    /// Largest profile file the store will read.
    pub profile_file_bytes_max: u64,
    /// Largest playlist file the store will read.
    pub playlist_file_bytes_max: u64,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            data_dir: None,
            state_dir: None,
            duplex_buffer_bytes: DEFAULT_DUPLEX_BUFFER_BYTES,
            pump_drain_secs: DEFAULT_PUMP_DRAIN_SECS,
            worker_threads: DEFAULT_WORKER_THREADS,
            profile_file_bytes_max: DEFAULT_PROFILE_FILE_BYTES_MAX,
            playlist_file_bytes_max: DEFAULT_PLAYLIST_FILE_BYTES_MAX,
        }
    }
}

/// The config home: `$XDG_CONFIG_HOME` when set and non-empty,
/// else `$HOME/.config`, else a relative `.config` (the same
/// shape as the fathom resolver).
pub fn config_home(
    xdg: Option<std::ffi::OsString>,
    home: Option<std::ffi::OsString>,
) -> PathBuf {
    if let Some(xdg) = xdg {
        if !xdg.is_empty() {
            return PathBuf::from(xdg);
        }
    }
    if let Some(home) = home {
        if !home.is_empty() {
            return PathBuf::from(home).join(".config");
        }
    }
    PathBuf::from(".config")
}

/// The default config file path: `$MESMER_CONFIG` when set and
/// non-empty, else `<config home>/mesmer/mesmer.toml`.
pub fn default_config_path() -> PathBuf {
    if let Some(path) = std::env::var_os(CONFIG_ENV) {
        if !path.is_empty() {
            return PathBuf::from(path);
        }
    }
    config_home(std::env::var_os("XDG_CONFIG_HOME"), std::env::var_os("HOME"))
        .join("mesmer")
        .join("mesmer.toml")
}

fn get_string(table: &toml::Table, key: &str) -> Result<Option<String>, String> {
    match table.get(key) {
        None => Ok(None),
        Some(toml::Value::String(value)) => Ok(Some(value.clone())),
        Some(other) => Err(format!("config key `{key}` must be a string, got {other:?}")),
    }
}

fn get_u64(table: &toml::Table, key: &str) -> Result<Option<u64>, String> {
    match table.get(key) {
        None => Ok(None),
        Some(toml::Value::Integer(value)) if *value >= 0 => Ok(Some(*value as u64)),
        Some(other) => Err(format!(
            "config key `{key}` must be a non-negative integer, got {other:?}"
        )),
    }
}

impl Config {
    /// Load the config at `path`. A missing file yields the
    /// compiled-in defaults; any other read or parse failure is
    /// an error naming the path.
    pub fn load(path: &Path) -> Result<Config, String> {
        let contents = match std::fs::read_to_string(path) {
            Ok(contents) => contents,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Config::default());
            }
            Err(error) => {
                return Err(format!("cannot read config at {}: {error}", path.display()));
            }
        };
        Config::parse(&contents).map_err(|error| format!("config at {}: {error}", path.display()))
    }

    /// Parse config file contents. Unknown keys are refused:
    /// the file's schema is exactly the keys read here.
    pub fn parse(contents: &str) -> Result<Config, String> {
        let table: toml::Table = contents
            .parse()
            .map_err(|error| format!("unparseable TOML: {error}"))?;
        const KNOWN_KEYS: [&str; 7] = [
            "data_dir",
            "state_dir",
            "duplex_buffer_bytes",
            "pump_drain_secs",
            "worker_threads",
            "profile_file_bytes_max",
            "playlist_file_bytes_max",
        ];
        for key in table.keys() {
            if !KNOWN_KEYS.contains(&key.as_str()) {
                return Err(format!("unknown config key `{key}`"));
            }
        }
        let mut config = Config::default();
        if let Some(value) = get_string(&table, "data_dir")? {
            config.data_dir = Some(PathBuf::from(value));
        }
        if let Some(value) = get_string(&table, "state_dir")? {
            config.state_dir = Some(PathBuf::from(value));
        }
        if let Some(value) = get_u64(&table, "duplex_buffer_bytes")? {
            let value = usize::try_from(value)
                .map_err(|_| "config key `duplex_buffer_bytes` is too large".to_string())?;
            if !(DUPLEX_BUFFER_BYTES_MIN..=DUPLEX_BUFFER_BYTES_MAX).contains(&value) {
                return Err(format!(
                    "config key `duplex_buffer_bytes` out of bounds ({DUPLEX_BUFFER_BYTES_MIN}..={DUPLEX_BUFFER_BYTES_MAX}): {value}"
                ));
            }
            config.duplex_buffer_bytes = value;
        }
        if let Some(value) = get_u64(&table, "pump_drain_secs")? {
            if value > PUMP_DRAIN_SECS_MAX {
                return Err(format!(
                    "config key `pump_drain_secs` out of bounds (0..={PUMP_DRAIN_SECS_MAX}): {value}"
                ));
            }
            config.pump_drain_secs = value;
        }
        if let Some(value) = get_u64(&table, "worker_threads")? {
            let value = usize::try_from(value)
                .map_err(|_| "config key `worker_threads` is too large".to_string())?;
            if value == 0 || value > WORKER_THREADS_MAX {
                return Err(format!(
                    "config key `worker_threads` out of bounds (1..={WORKER_THREADS_MAX}): {value}"
                ));
            }
            config.worker_threads = value;
        }
        if let Some(value) = get_u64(&table, "profile_file_bytes_max")? {
            if value == 0 || value > FILE_BYTES_MAX_LIMIT {
                return Err(format!(
                    "config key `profile_file_bytes_max` out of bounds (1..={FILE_BYTES_MAX_LIMIT}): {value}"
                ));
            }
            config.profile_file_bytes_max = value;
        }
        if let Some(value) = get_u64(&table, "playlist_file_bytes_max")? {
            if value == 0 || value > FILE_BYTES_MAX_LIMIT {
                return Err(format!(
                    "config key `playlist_file_bytes_max` out of bounds (1..={FILE_BYTES_MAX_LIMIT}): {value}"
                ));
            }
            config.playlist_file_bytes_max = value;
        }
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::OsString;

    #[test]
    fn config_home_prefers_xdg() {
        let home = config_home(
            Some(OsString::from("/xdg")),
            Some(OsString::from("/home/u")),
        );
        assert_eq!(home, PathBuf::from("/xdg"));
    }

    #[test]
    fn config_home_falls_back_to_home_dot_config() {
        let home = config_home(None, Some(OsString::from("/home/u")));
        assert_eq!(home, PathBuf::from("/home/u/.config"));
        let home = config_home(Some(OsString::new()), Some(OsString::from("/home/u")));
        assert_eq!(home, PathBuf::from("/home/u/.config"));
    }

    #[test]
    fn config_home_relative_fallback() {
        assert_eq!(config_home(None, None), PathBuf::from(".config"));
    }

    #[test]
    fn parse_empty_is_defaults() {
        assert_eq!(Config::parse("").unwrap(), Config::default());
    }

    #[test]
    fn parse_full_seed() {
        let config = Config::parse(
            "data_dir = \"/data\"\nstate_dir = \"/state\"\nduplex_buffer_bytes = 2097152\npump_drain_secs = 5\nworker_threads = 4\nprofile_file_bytes_max = 131072\nplaylist_file_bytes_max = 32768\n",
        )
        .unwrap();
        assert_eq!(config.data_dir, Some(PathBuf::from("/data")));
        assert_eq!(config.state_dir, Some(PathBuf::from("/state")));
        assert_eq!(config.duplex_buffer_bytes, 2097152);
        assert_eq!(config.pump_drain_secs, 5);
        assert_eq!(config.worker_threads, 4);
        assert_eq!(config.profile_file_bytes_max, 131072);
        assert_eq!(config.playlist_file_bytes_max, 32768);
    }

    #[test]
    fn parse_rejects_unknown_key() {
        assert!(Config::parse("bogus = 1\n").is_err());
    }

    #[test]
    fn parse_rejects_wrong_type_and_out_of_bounds() {
        assert!(Config::parse("worker_threads = \"two\"\n").is_err());
        assert!(Config::parse("worker_threads = 0\n").is_err());
        assert!(Config::parse("duplex_buffer_bytes = 16\n").is_err());
        assert!(Config::parse("pump_drain_secs = -1\n").is_err());
    }

    #[test]
    fn load_missing_file_is_defaults() {
        let config = Config::load(Path::new("/nonexistent/mesmer.toml")).unwrap();
        assert_eq!(config, Config::default());
    }
}
