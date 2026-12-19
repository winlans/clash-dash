//! Configuration models and safe YAML persistence for Clash Dash.

use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("configuration I/O failed: {0}")]
    Io(#[from] std::io::Error),
    #[error("configuration YAML is invalid: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("configuration validation failed: {0}")]
    Validation(String),
}

/// A permissive Mihomo configuration model. Unknown fields are preserved by
/// callers that keep the original YAML, while common fields are available for
/// management screens and validation.
#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct MihomoConfig {
    #[serde(default)]
    #[serde(rename = "mixed-port")]
    pub mixed_port: Option<u16>,
    #[serde(default)]
    pub port: Option<u16>,
    #[serde(default)]
    #[serde(rename = "socks-port")]
    pub socks_port: Option<u16>,
    #[serde(default)]
    #[serde(rename = "redir-port")]
    pub redir_port: Option<u16>,
    #[serde(default)]
    #[serde(rename = "tproxy-port")]
    pub tproxy_port: Option<u16>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    #[serde(rename = "allow-lan")]
    pub allow_lan: Option<bool>,
    #[serde(default)]
    pub tun: Option<TunConfig>,
    #[serde(default)]
    #[serde(rename = "external-controller")]
    pub external_controller: Option<String>,
    #[serde(default)]
    pub secret: Option<String>,
    #[serde(default)]
    pub ipv6: Option<bool>,
    #[serde(default)]
    pub dns: Option<serde_yaml::Value>,
    #[serde(default)]
    pub proxies: Option<serde_yaml::Value>,
    #[serde(default)]
    #[serde(rename = "proxy-groups")]
    pub proxy_groups: Option<serde_yaml::Value>,
    #[serde(default)]
    pub rules: Option<Vec<String>>,
    #[serde(default)]
    #[serde(flatten)]
    pub(crate) extra: std::collections::BTreeMap<String, serde_yaml::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
pub struct TunConfig {
    #[serde(default)]
    pub enable: bool,
    #[serde(default)]
    pub stack: Option<String>,
    #[serde(default, rename = "auto-route")]
    pub auto_route: Option<bool>,
}

impl MihomoConfig {
    pub fn from_yaml_str(input: &str) -> Result<Self, ConfigError> {
        let config: Self = serde_yaml::from_str(input)?;
        config.validate()?;
        Ok(config)
    }

    pub fn to_yaml_string(&self) -> Result<String, ConfigError> {
        self.validate()?;
        Ok(serde_yaml::to_string(self)?)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, ConfigError> {
        Self::from_yaml_str(&fs::read_to_string(path)?)
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), ConfigError> {
        self.validate()?;
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let tmp = temporary_path(path);
        fs::write(&tmp, self.to_yaml_string()?)?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if let Some(mode) = &self.mode {
            if !matches!(mode.as_str(), "rule" | "global" | "direct") {
                return Err(ConfigError::Validation(format!("unsupported mode: {mode}")));
            }
        }
        for (name, port) in [
            ("port", self.port),
            ("socks-port", self.socks_port),
            ("mixed-port", self.mixed_port),
            ("redir-port", self.redir_port),
            ("tproxy-port", self.tproxy_port),
        ] {
            if let Some(port) = port {
                if port == 0 {
                    return Err(ConfigError::Validation(format!(
                        "{name} must be between 1 and 65535"
                    )));
                }
            }
        }
        Ok(())
    }
}

fn temporary_path(path: &Path) -> PathBuf {
    let mut temp = path.to_path_buf();
    let suffix = format!("{}.{}.tmp", std::process::id(), unique_hint());
    let name = format!(
        "{}.{}",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("config"),
        suffix
    );
    temp.set_file_name(name);
    temp
}

fn unique_hint() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_and_validates_common_config() {
        let c =
            MihomoConfig::from_yaml_str("mode: rule\nmixed-port: 7890\nallow-lan: true\n").unwrap();
        assert_eq!(c.mode.as_deref(), Some("rule"));
        assert_eq!(c.mixed_port, Some(7890));
    }
    #[test]
    fn rejects_unknown_mode() {
        assert!(MihomoConfig::from_yaml_str("mode: nope").is_err());
    }
    #[test]
    fn saves_atomically() {
        let dir = tempfile_dir();
        let path = dir.join("config.yaml");
        MihomoConfig {
            mode: Some("direct".into()),
            ..Default::default()
        }
        .save(&path)
        .unwrap();
        assert!(path.exists());
        assert_eq!(
            MihomoConfig::load(path).unwrap().mode.as_deref(),
            Some("direct")
        );
        let _ = fs::remove_dir_all(dir);
    }
    fn tempfile_dir() -> PathBuf {
        let p = std::env::temp_dir().join(format!("clash-dash-config-{}", unique_hint()));
        fs::create_dir_all(&p).unwrap();
        p
    }
}
