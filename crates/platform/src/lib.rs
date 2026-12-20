//! Platform integrations for user-level system proxy takeover.

use std::path::PathBuf;
#[cfg(target_os = "linux")]
use std::{fs, path::Path};
use thiserror::Error;
use tokio::process::Command;

#[derive(Debug, Error)]
pub enum PlatformError {
    #[error("platform command failed: {0}")]
    Command(String),
    #[error("platform command could not start: {0}")]
    Io(#[from] std::io::Error),
    #[error("unsupported platform integration")]
    Unsupported,
}

pub type Result<T> = std::result::Result<T, PlatformError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProxyState {
    Enabled,
    Disabled,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct ProxyEndpoint {
    pub host: String,
    pub http_port: u16,
    pub socks_port: u16,
}

impl Default for ProxyEndpoint {
    fn default() -> Self {
        Self {
            host: "127.0.0.1".to_owned(),
            http_port: 7890,
            socks_port: 7891,
        }
    }
}

#[derive(Debug, Clone)]
pub struct SystemProxyManager {
    endpoint: ProxyEndpoint,
    service: Option<String>,
    _state_path: Option<PathBuf>,
}

impl SystemProxyManager {
    pub fn new(endpoint: ProxyEndpoint) -> Self {
        Self {
            endpoint,
            service: None,
            _state_path: None,
        }
    }

    pub fn with_service(mut self, service: impl Into<String>) -> Self {
        self.service = Some(service.into());
        self
    }

    pub fn with_state_path(mut self, path: impl Into<PathBuf>) -> Self {
        self._state_path = Some(path.into());
        self
    }

    pub async fn status(&self) -> Result<ProxyState> {
        #[cfg(target_os = "linux")]
        {
            return linux::status().await;
        }
        #[cfg(target_os = "macos")]
        {
            return macos::status(self.service.as_deref()).await;
        }
        #[cfg(target_os = "windows")]
        {
            return windows::status().await;
        }
        #[allow(unreachable_code)]
        Err(PlatformError::Unsupported)
    }

    pub async fn enable(&self) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            return linux::enable(&self.endpoint, self._state_path.as_deref()).await;
        }
        #[cfg(target_os = "macos")]
        {
            return macos::enable(&self.endpoint, self.service.as_deref()).await;
        }
        #[cfg(target_os = "windows")]
        {
            return windows::enable(&self.endpoint).await;
        }
        #[allow(unreachable_code)]
        Err(PlatformError::Unsupported)
    }

    pub async fn disable(&self) -> Result<()> {
        #[cfg(target_os = "linux")]
        {
            return linux::disable(self._state_path.as_deref()).await;
        }
        #[cfg(target_os = "macos")]
        {
            return macos::disable(self.service.as_deref()).await;
        }
        #[cfg(target_os = "windows")]
        {
            return windows::disable().await;
        }
        #[allow(unreachable_code)]
        Err(PlatformError::Unsupported)
    }

    pub async fn toggle(&self) -> Result<ProxyState> {
        match self.status().await? {
            ProxyState::Enabled => {
                self.disable().await?;
                Ok(ProxyState::Disabled)
            }
            ProxyState::Disabled | ProxyState::Unknown => {
                self.enable().await?;
                Ok(ProxyState::Enabled)
            }
        }
    }
}

async fn command(program: &str, args: &[&str]) -> Result<String> {
    let output = Command::new(program).args(args).output().await?;
    if !output.status.success() {
        return Err(PlatformError::Command(format!(
            "{program} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;

    const MODE: &str = "org.gnome.system.proxy";

    async fn snapshot(path: &Path) -> Result<()> {
        let values = serde_json::json!({
            "mode": command("gsettings", &["get", MODE, "mode"]).await?,
            "http_host": command("gsettings", &["get", "org.gnome.system.proxy.http", "host"]).await?,
            "http_port": command("gsettings", &["get", "org.gnome.system.proxy.http", "port"]).await?,
            "https_host": command("gsettings", &["get", "org.gnome.system.proxy.https", "host"]).await?,
            "https_port": command("gsettings", &["get", "org.gnome.system.proxy.https", "port"]).await?,
            "socks_host": command("gsettings", &["get", "org.gnome.system.proxy.socks", "host"]).await?,
            "socks_port": command("gsettings", &["get", "org.gnome.system.proxy.socks", "port"]).await?,
        });
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(
            path,
            serde_json::to_vec_pretty(&values)
                .map_err(|e| PlatformError::Command(e.to_string()))?,
        )?;
        Ok(())
    }

    async fn restore(path: &Path) -> Result<()> {
        let bytes = fs::read(path)?;
        let values: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| PlatformError::Command(e.to_string()))?;
        for (schema, key) in [
            (MODE, "mode"),
            ("org.gnome.system.proxy.http", "host"),
            ("org.gnome.system.proxy.http", "port"),
            ("org.gnome.system.proxy.https", "host"),
            ("org.gnome.system.proxy.https", "port"),
            ("org.gnome.system.proxy.socks", "host"),
            ("org.gnome.system.proxy.socks", "port"),
        ] {
            let field = match (schema, key) {
                (MODE, "mode") => "mode",
                ("org.gnome.system.proxy.http", "host") => "http_host",
                ("org.gnome.system.proxy.http", "port") => "http_port",
                ("org.gnome.system.proxy.https", "host") => "https_host",
                ("org.gnome.system.proxy.https", "port") => "https_port",
                ("org.gnome.system.proxy.socks", "host") => "socks_host",
                _ => "socks_port",
            };
            if let Some(value) = values.get(field).and_then(|value| value.as_str()) {
                command("gsettings", &["set", schema, key, value]).await?;
            }
        }
        let _ = fs::remove_file(path);
        Ok(())
    }

    pub async fn status() -> Result<ProxyState> {
        if let Ok(mode) = command("gsettings", &["get", "org.gnome.system.proxy", "mode"]).await {
            return Ok(if mode.contains("manual") {
                ProxyState::Enabled
            } else {
                ProxyState::Disabled
            });
        }
        if let Ok(value) = command(
            "kreadconfig6",
            &[
                "--file",
                "kioslaverc",
                "--group",
                "Proxy Settings",
                "--key",
                "ProxyType",
            ],
        )
        .await
        {
            return Ok(if value.trim() == "1" {
                ProxyState::Enabled
            } else {
                ProxyState::Disabled
            });
        }
        Err(PlatformError::Command(
            "neither gsettings nor KDE proxy tools are available".to_owned(),
        ))
    }

    pub async fn enable(endpoint: &ProxyEndpoint, state_path: Option<&Path>) -> Result<()> {
        if command("gsettings", &["get", "org.gnome.system.proxy", "mode"])
            .await
            .is_ok()
        {
            if let Some(path) = state_path {
                if !path.exists() {
                    snapshot(path).await?;
                }
            }
            command(
                "gsettings",
                &["set", "org.gnome.system.proxy", "mode", "manual"],
            )
            .await?;
            command(
                "gsettings",
                &["set", "org.gnome.system.proxy.http", "host", &endpoint.host],
            )
            .await?;
            command(
                "gsettings",
                &[
                    "set",
                    "org.gnome.system.proxy.http",
                    "port",
                    &endpoint.http_port.to_string(),
                ],
            )
            .await?;
            command(
                "gsettings",
                &[
                    "set",
                    "org.gnome.system.proxy.https",
                    "host",
                    &endpoint.host,
                ],
            )
            .await?;
            command(
                "gsettings",
                &[
                    "set",
                    "org.gnome.system.proxy.https",
                    "port",
                    &endpoint.http_port.to_string(),
                ],
            )
            .await?;
            command(
                "gsettings",
                &[
                    "set",
                    "org.gnome.system.proxy.socks",
                    "host",
                    &endpoint.host,
                ],
            )
            .await?;
            command(
                "gsettings",
                &[
                    "set",
                    "org.gnome.system.proxy.socks",
                    "port",
                    &endpoint.socks_port.to_string(),
                ],
            )
            .await?;
            return Ok(());
        }
        command(
            "kwriteconfig6",
            &[
                "--file",
                "kioslaverc",
                "--group",
                "Proxy Settings",
                "--key",
                "ProxyType",
                "1",
            ],
        )
        .await?;
        command(
            "kwriteconfig6",
            &[
                "--file",
                "kioslaverc",
                "--group",
                "Proxy Settings",
                "--key",
                "httpProxy",
                &format!("{} {}", endpoint.host, endpoint.http_port),
            ],
        )
        .await?;
        command(
            "kwriteconfig6",
            &[
                "--file",
                "kioslaverc",
                "--group",
                "Proxy Settings",
                "--key",
                "httpsProxy",
                &format!("{} {}", endpoint.host, endpoint.http_port),
            ],
        )
        .await?;
        command(
            "kwriteconfig6",
            &[
                "--file",
                "kioslaverc",
                "--group",
                "Proxy Settings",
                "--key",
                "socksProxy",
                &format!("{} {}", endpoint.host, endpoint.socks_port),
            ],
        )
        .await?;
        Ok(())
    }

    pub async fn disable(state_path: Option<&Path>) -> Result<()> {
        if command("gsettings", &["get", "org.gnome.system.proxy", "mode"])
            .await
            .is_ok()
        {
            if let Some(path) = state_path {
                if path.exists() {
                    return restore(path).await;
                }
            }
            command(
                "gsettings",
                &["set", "org.gnome.system.proxy", "mode", "none"],
            )
            .await
            .map(|_| ())
        } else {
            command(
                "kwriteconfig6",
                &[
                    "--file",
                    "kioslaverc",
                    "--group",
                    "Proxy Settings",
                    "--key",
                    "ProxyType",
                    "0",
                ],
            )
            .await
            .map(|_| ())
        }
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    async fn service(explicit: Option<&str>) -> Result<String> {
        if let Some(service) = explicit {
            return Ok(service.to_owned());
        }
        let list = command("networksetup", &["-listallnetworkservices"]).await?;
        list.lines()
            .find(|line| !line.starts_with('*') && (*line == "Wi-Fi" || *line == "Ethernet"))
            .map(str::to_owned)
            .ok_or_else(|| PlatformError::Command("no Wi-Fi or Ethernet service found".to_owned()))
    }

    pub async fn status(configured_service: Option<&str>) -> Result<ProxyState> {
        let service_name = service(configured_service).await?;
        let value = command("networksetup", &["-getwebproxy", &service_name]).await?;
        Ok(if value.contains("Enabled: Yes") {
            ProxyState::Enabled
        } else {
            ProxyState::Disabled
        })
    }

    pub async fn enable(endpoint: &ProxyEndpoint, configured_service: Option<&str>) -> Result<()> {
        let service_name = service(configured_service).await?;
        command(
            "networksetup",
            &[
                "-setwebproxy",
                &service_name,
                &endpoint.host,
                &endpoint.http_port.to_string(),
            ],
        )
        .await?;
        command(
            "networksetup",
            &[
                "-setsecurewebproxy",
                &service_name,
                &endpoint.host,
                &endpoint.http_port.to_string(),
            ],
        )
        .await?;
        command(
            "networksetup",
            &[
                "-setsocksfirewallproxy",
                &service_name,
                &endpoint.host,
                &endpoint.socks_port.to_string(),
            ],
        )
        .await?;
        command("networksetup", &["-setwebproxystate", &service_name, "on"])
            .await
            .map(|_| ())
    }

    pub async fn disable(configured_service: Option<&str>) -> Result<()> {
        let service_name = service(configured_service).await?;
        command("networksetup", &["-setwebproxystate", &service_name, "off"])
            .await
            .map(|_| ())
    }
}

#[cfg(target_os = "windows")]
mod windows {
    use super::*;

    const PS: &str = "powershell";

    pub async fn status() -> Result<ProxyState> {
        let output = command(PS, &["-NoProfile", "-Command", "(Get-ItemProperty 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings').ProxyEnable"]).await?;
        Ok(if output.trim() == "1" {
            ProxyState::Enabled
        } else {
            ProxyState::Disabled
        })
    }

    pub async fn enable(endpoint: &ProxyEndpoint) -> Result<()> {
        let proxy = format!(
            "http={}:{};https={}:{}",
            endpoint.host, endpoint.http_port, endpoint.host, endpoint.http_port
        );
        let script = format!("Set-ItemProperty -Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings' -Name ProxyServer -Value '{proxy}'; Set-ItemProperty -Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings' -Name ProxyEnable -Value 1");
        command(PS, &["-NoProfile", "-Command", &script])
            .await
            .map(|_| ())
    }

    pub async fn disable() -> Result<()> {
        command(PS, &["-NoProfile", "-Command", "Set-ItemProperty -Path 'HKCU:\\Software\\Microsoft\\Windows\\CurrentVersion\\Internet Settings' -Name ProxyEnable -Value 0"]).await.map(|_| ())
    }
}
