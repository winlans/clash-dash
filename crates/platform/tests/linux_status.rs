#![cfg(target_os = "linux")]

use clash_dash_platform::{ProxyEndpoint, ProxyState, SystemProxyManager};

#[tokio::test]
async fn reads_linux_proxy_status_without_mutating_it() {
    let manager = SystemProxyManager::new(ProxyEndpoint::default());
    let state = manager.status().await.unwrap();
    assert!(matches!(
        state,
        ProxyState::Enabled | ProxyState::Disabled | ProxyState::Unknown
    ));
}
