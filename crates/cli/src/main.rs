use std::{env, path::PathBuf};

use anyhow::Result;
use clash_dash_mihomo::{ControllerConfig, MihomoClient, MihomoProcess, MihomoProcessConfig};
use clash_dash_storage::Store;
use clash_dash_tui::{run, App};

#[tokio::main]
async fn main() -> Result<()> {
    let controller =
        env::var("CLASH_DASH_CONTROLLER").unwrap_or_else(|_| "http://127.0.0.1:9090".to_owned());
    let mut app = App::default();
    let config = ControllerConfig::new(controller)?;
    app = app.with_client(MihomoClient::new(config)?);

    if let (Some(binary), Some(config_path)) = (
        env::var_os("CLASH_DASH_MIHOMO_BIN"),
        env::var_os("CLASH_DASH_MIHOMO_CONFIG"),
    ) {
        let config_path = PathBuf::from(config_path);
        app = app
            .with_config_path(config_path.clone())
            .with_process(MihomoProcess::new(MihomoProcessConfig::new(
                PathBuf::from(binary),
                config_path,
            )));
    }

    let data_dir = env::var_os("CLASH_DASH_DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data"));
    let store = Store::open(data_dir.join("clash-dash.db"))?;
    app = app.with_store(store);

    let _ = run(app).await?;
    Ok(())
}
