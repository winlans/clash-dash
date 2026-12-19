use crate::error::{Error, Result};
use futures_util::StreamExt;
use reqwest::{Client, Method, RequestBuilder};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;
use tokio::process::Command;
use tokio_tungstenite::connect_async;
use url::Url;

#[derive(Debug, Clone)]
pub struct ControllerConfig {
    pub base_url: Url,
    pub secret: Option<String>,
    pub timeout: Duration,
    pub unix_socket: Option<PathBuf>,
}

impl ControllerConfig {
    pub fn new(base_url: impl AsRef<str>) -> Result<Self> {
        let parsed = Url::parse(base_url.as_ref())?;
        let unix_socket = if parsed.scheme() == "unix" {
            Some(PathBuf::from(parsed.path()))
        } else {
            None
        };
        let base_url = if unix_socket.is_some() {
            Url::parse("http://localhost")?
        } else {
            parsed
        };
        Ok(Self {
            base_url,
            secret: None,
            timeout: Duration::from_secs(10),
            unix_socket,
        })
    }

    pub fn with_secret(mut self, secret: impl Into<String>) -> Self {
        self.secret = Some(secret.into());
        self
    }

    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

#[derive(Debug, Clone)]
pub struct MihomoClient {
    http: Client,
    config: ControllerConfig,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct RuntimeInfo {
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub premium: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct ProxyGroup {
    pub name: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub now: Option<String>,
    #[serde(default)]
    pub all: Vec<String>,
}

impl MihomoClient {
    pub fn new(config: ControllerConfig) -> Result<Self> {
        let http = Client::builder().timeout(config.timeout).build()?;
        Ok(Self { http, config })
    }

    pub fn controller_config(&self) -> &ControllerConfig {
        &self.config
    }

    pub async fn health(&self) -> Result<()> {
        self.request::<Value, ()>(Method::GET, "", None::<&()>)
            .await
            .map(|_| ())
    }

    pub async fn version(&self) -> Result<RuntimeInfo> {
        self.request(Method::GET, "/version", None::<&()>).await
    }

    pub async fn proxies(&self) -> Result<Value> {
        self.request(Method::GET, "/proxies", None::<&()>).await
    }

    pub async fn proxy_groups(&self) -> Result<Vec<ProxyGroup>> {
        #[derive(Deserialize)]
        struct Response {
            #[serde(default)]
            proxies: std::collections::HashMap<String, ProxyGroup>,
        }
        let response: Response = self.request(Method::GET, "/proxies", None::<&()>).await?;
        Ok(response.proxies.into_values().collect())
    }

    pub async fn select_proxy(&self, group: &str, proxy: &str) -> Result<()> {
        let path = format!("/proxies/{group}");
        self.request::<Value, _>(
            Method::PUT,
            &path,
            Some(&serde_json::json!({"name": proxy})),
        )
        .await
        .map(|_| ())
    }

    pub async fn set_mode(&self, mode: &str) -> Result<()> {
        self.request::<Value, _>(
            Method::PUT,
            "/configs",
            Some(&serde_json::json!({"mode": mode})),
        )
        .await
        .map(|_| ())
    }

    pub async fn connections(&self) -> Result<Value> {
        self.request(Method::GET, "/connections", None::<&()>).await
    }

    pub async fn close_connection(&self, id: &str) -> Result<()> {
        let path = format!("/connections/{id}");
        self.request::<Value, _>(Method::DELETE, &path, None::<&()>)
            .await
            .map(|_| ())
    }

    pub async fn logs(&self, limit: usize) -> Result<Vec<String>> {
        let mut url = self.config.base_url.clone();
        let scheme = match url.scheme() {
            "https" => "wss",
            _ => "ws",
        };
        url.set_scheme(scheme)
            .map_err(|_| Error::InvalidState("invalid websocket scheme".to_owned()))?;
        url.set_path("/logs");
        let mut request =
            tokio_tungstenite::tungstenite::http::Request::builder().uri(url.as_str());
        if let Some(secret) = &self.config.secret {
            request = request.header("Authorization", format!("Bearer {secret}"));
        }
        let request = request
            .body(())
            .map_err(|error| Error::InvalidState(error.to_string()))?;
        let (mut socket, _) = connect_async(request)
            .await
            .map_err(|error| Error::InvalidState(error.to_string()))?;
        let mut lines = Vec::new();
        while lines.len() < limit {
            let message = tokio::time::timeout(Duration::from_millis(250), socket.next()).await;
            let Some(Ok(message)) = message.ok().flatten() else {
                break;
            };
            if let Ok(text) = message.into_text() {
                lines.push(text.to_string());
            }
        }
        Ok(lines)
    }

    pub async fn config(&self) -> Result<Value> {
        self.request(Method::GET, "/configs", None::<&()>).await
    }

    pub async fn reload_config(&self, path: &str, force: bool) -> Result<()> {
        self.request::<Value, _>(
            Method::PUT,
            "/configs",
            Some(&serde_json::json!({"path": path, "force": force})),
        )
        .await
        .map(|_| ())
    }

    async fn request<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<T> {
        if let Some(socket) = &self.config.unix_socket {
            return self.request_unix(socket, method, path, body).await;
        }
        let mut url = self.config.base_url.clone();
        let endpoint = path.trim_start_matches('/');
        if !endpoint.is_empty() {
            url.set_path(&format!(
                "{}/{}",
                url.path().trim_end_matches('/'),
                endpoint
            ));
        }
        let mut request: RequestBuilder = self.http.request(method, url);
        if let Some(secret) = &self.config.secret {
            request = request.bearer_auth(secret);
        }
        if let Some(body) = body {
            request = request.json(body);
        }
        let response = request.send().await?;
        let status = response.status();
        let bytes = response.bytes().await?;
        if !status.is_success() {
            return Err(Error::Controller {
                status: status.as_u16(),
                body: String::from_utf8_lossy(&bytes).into_owned(),
            });
        }
        if bytes.is_empty() {
            return serde_json::from_value(Value::Null)
                .map_err(|e| Error::InvalidState(e.to_string()));
        }
        serde_json::from_slice(&bytes).map_err(|e| Error::InvalidState(e.to_string()))
    }

    async fn request_unix<T: DeserializeOwned, B: Serialize + ?Sized>(
        &self,
        socket: &PathBuf,
        method: Method,
        path: &str,
        body: Option<&B>,
    ) -> Result<T> {
        let endpoint = format!("http://localhost/{}", path.trim_start_matches('/'));
        let mut command = Command::new("curl");
        command.args([
            "--silent",
            "--show-error",
            "--fail-with-body",
            "--unix-socket",
        ]);
        command.arg(socket);
        command.args(["-X", method.as_str(), "-H", "Accept: application/json"]);
        if let Some(secret) = &self.config.secret {
            command.args(["-H", &format!("Authorization: Bearer {secret}")]);
        }
        let body = body
            .map(serde_json::to_vec)
            .transpose()
            .map_err(|error| Error::InvalidState(error.to_string()))?;
        if let Some(body) = body {
            command.args(["-H", "Content-Type: application/json", "--data-binary"]);
            command.arg(String::from_utf8_lossy(&body).into_owned());
        }
        command.arg(endpoint);
        let output = command.output().await?;
        if !output.status.success() {
            return Err(Error::Controller {
                status: output.status.code().unwrap_or(500) as u16,
                body: String::from_utf8_lossy(&output.stderr).into_owned(),
            });
        }
        if output.stdout.is_empty() {
            return serde_json::from_value(Value::Null)
                .map_err(|error| Error::InvalidState(error.to_string()));
        }
        serde_json::from_slice(&output.stdout)
            .map_err(|error| Error::InvalidState(error.to_string()))
    }
}
