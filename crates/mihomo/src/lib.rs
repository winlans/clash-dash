//! Mihomo process lifecycle and External Controller client.

mod client;
mod error;
mod process;

pub use client::{ControllerConfig, MihomoClient, ProxyGroup, RuntimeInfo};
pub use error::{Error, Result};
pub use process::{MihomoProcess, MihomoProcessConfig, ProcessState};
