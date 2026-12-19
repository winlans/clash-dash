#![cfg(target_os = "linux")]

use std::path::Path;

use clash_dash_mihomo::{ControllerConfig, MihomoClient};
use clash_dash_storage::Store;
use clash_dash_tui::App;

#[tokio::test]
async fn refreshes_app_from_local_mihomo_socket() {
    let socket = Path::new("/home/winlans/.config/bowel/core/mihomo.sock");
    if !socket.exists() {
        return;
    }
    let config = ControllerConfig::new(format!("unix://{}", socket.display())).unwrap();
    let client = MihomoClient::new(config).unwrap();
    let mut app = App::default()
        .with_client(client)
        .with_store(Store::open_memory().unwrap());
    app.refresh().await;
    assert!(
        app.state.connected,
        "Mihomo refresh failed: {:?}",
        app.state.last_error
    );
    assert!(!app.state.version.is_empty());
}
