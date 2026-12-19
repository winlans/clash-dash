use std::{env, path::PathBuf};

use anyhow::Result;
use clash_dash_mihomo::{ControllerConfig, MihomoClient, MihomoProcess, MihomoProcessConfig};
use clash_dash_platform::{ProxyEndpoint, SystemProxyManager};
use clash_dash_storage::Store;
use clash_dash_tui::{run, App};

#[tokio::main]
async fn main() -> Result<()> {
    let controller = env::var("CLASH_DASH_CONTROLLER")
        .or_else(|_| env::var("CLASH_DASH_CONTROLLER_UNIX").map(|path| format!("unix://{path}")))
        .unwrap_or_else(|_| {
            discover_controller().unwrap_or_else(|| "http://127.0.0.1:9090".to_owned())
        });
    let mut app = App::default();
    let config = ControllerConfig::new(controller)?;
    app = app.with_client(MihomoClient::new(config)?);

    let binary = env::var_os("CLASH_DASH_MIHOMO_BIN")
        .map(PathBuf::from)
        .or_else(discover_mihomo_binary);
    let config_path = env::var_os("CLASH_DASH_MIHOMO_CONFIG")
        .map(PathBuf::from)
        .or_else(default_config_path);
    if let (Some(binary), Some(config_path)) = (binary, config_path) {
        if binary.exists() && config_path.exists() {
            let config_path = PathBuf::from(config_path);
            app = app
                .with_config_path(config_path.clone())
                .with_process(MihomoProcess::new(MihomoProcessConfig::new(
                    binary,
                    config_path,
                )));
        }
    }

    let data_dir = env::var_os("CLASH_DASH_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data"));
    let http_port = env::var("CLASH_DASH_HTTP_PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(7890);
    let socks_port = env::var("CLASH_DASH_SOCKS_PORT")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(7891);
    let proxy = SystemProxyManager::new(ProxyEndpoint {
        host: "127.0.0.1".to_owned(),
        http_port,
        socks_port,
    })
    .with_state_path(data_dir.join("system-proxy.json"));
    app = app.with_proxy_manager(proxy);
    let store = Store::open(data_dir.join("clash-dash.db"))?;
    app = app.with_store(store);

    let _ = run(app).await?;
    Ok(())
}

fn discover_controller() -> Option<String> {
    let home = env::var_os("HOME").map(PathBuf::from)?;
    let candidates = [
        home.join(".config/bowel/core/mihomo.sock"),
        env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/run/user"))
            .join("mihomo.sock"),
    ];
    candidates
        .into_iter()
        .find(|path| path.exists())
        .map(|path| format!("unix://{}", path.display()))
}

fn discover_mihomo_binary() -> Option<PathBuf> {
    let current = std::env::current_exe().ok()?;
    let candidates = [
        current.parent()?.join("mihomo"),
        current.parent()?.join("../lib/clash-dash/mihomo"),
        PathBuf::from("/usr/lib/clash-dash/mihomo"),
        PathBuf::from("/usr/local/lib/clash-dash/mihomo"),
    ];
    candidates.into_iter().find(|path| path.is_file())
}

fn default_config_path() -> Option<PathBuf> {
    Some(PathBuf::from(env::var_os("HOME")?).join(".config/clash-dash/config.yaml"))
}
