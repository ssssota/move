use crate::Result;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::PathBuf,
};

pub const DEFAULT_PATTERN: &str = "{CREATED_YYYY}/{CREATED_MM}{CREATED_DD}/{FILE_NAME}";

#[derive(Serialize, Deserialize)]
#[serde(tag = "version")]
enum ConfigFile {
    V0 {
        source: PathBuf,
        target: PathBuf,
        pattern: String,
    },
}

pub struct Config {
    pub source: PathBuf,
    pub target: PathBuf,
    pub pattern: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            source: PathBuf::new(),
            target: PathBuf::new(),
            pattern: DEFAULT_PATTERN.into(),
        }
    }
}

impl Config {
    pub fn read() -> Result<Self> {
        let bytes = match fs::read(config_dir()?.join("config.json")) {
            Ok(bytes) => bytes,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(err) => return Err(err.to_string()),
        };
        let ConfigFile::V0 {
            source,
            target,
            pattern,
        } = serde_json::from_slice(&bytes).map_err(|err| err.to_string())?;
        let pattern = if pattern.is_empty() {
            DEFAULT_PATTERN.into()
        } else {
            pattern
        };
        Ok(Self {
            source,
            target,
            pattern,
        })
    }

    pub fn save(&self) -> Result<()> {
        let bytes = serde_json::to_vec(&ConfigFile::V0 {
            source: self.source.clone(),
            target: self.target.clone(),
            pattern: self.pattern.clone(),
        })
        .map_err(|err| err.to_string())?;
        let dir = config_dir()?;
        fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
        let mut file = tempfile::NamedTempFile::new_in(&dir).map_err(|err| err.to_string())?;
        file.write_all(&bytes).map_err(|err| err.to_string())?;
        file.persist(dir.join("config.json"))
            .map_err(|err| err.to_string())?;
        Ok(())
    }
}

fn config_dir() -> Result<PathBuf> {
    dirs::config_dir()
        .map(|dir| dir.join("dev.ssssota.move"))
        .ok_or_else(|| "Could not find the configuration directory".into())
}
