use crate::error::{Error, Result};
use std::{
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};
use tokio::{
    process::{Child, Command},
    sync::Mutex,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessState {
    Stopped,
    Running,
    Exited,
}

#[derive(Debug, Clone)]
pub struct MihomoProcessConfig {
    pub binary: PathBuf,
    pub config_path: PathBuf,
    pub working_dir: Option<PathBuf>,
}

impl MihomoProcessConfig {
    pub fn new(binary: impl Into<PathBuf>, config_path: impl Into<PathBuf>) -> Self {
        Self {
            binary: binary.into(),
            config_path: config_path.into(),
            working_dir: None,
        }
    }
    pub fn working_dir(mut self, path: impl Into<PathBuf>) -> Self {
        self.working_dir = Some(path.into());
        self
    }
}

#[derive(Debug)]
pub struct MihomoProcess {
    config: MihomoProcessConfig,
    child: Arc<Mutex<Option<Child>>>,
}

impl MihomoProcess {
    pub fn new(config: MihomoProcessConfig) -> Self {
        Self {
            config,
            child: Arc::new(Mutex::new(None)),
        }
    }
    pub fn config(&self) -> &MihomoProcessConfig {
        &self.config
    }

    pub fn config_path(&self) -> &Path {
        &self.config.config_path
    }
    pub async fn state(&self) -> ProcessState {
        let mut guard = self.child.lock().await;
        match guard.as_mut() {
            None => ProcessState::Stopped,
            Some(child) => match child.try_wait() {
                Ok(Some(_)) => {
                    *guard = None;
                    ProcessState::Exited
                }
                Ok(None) => ProcessState::Running,
                Err(_) => ProcessState::Exited,
            },
        }
    }
    pub async fn start(&self) -> Result<()> {
        if self.state().await == ProcessState::Running {
            return Err(Error::AlreadyRunning);
        }
        if !Path::new(&self.config.binary).exists() {
            return Err(Error::ProcessIo(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("binary not found: {}", self.config.binary.display()),
            )));
        }
        let mut command = Command::new(&self.config.binary);
        command
            .arg("-f")
            .arg(&self.config.config_path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Some(dir) = &self.config.working_dir {
            command.current_dir(dir);
        }
        let child = command.spawn()?;
        *self.child.lock().await = Some(child);
        Ok(())
    }
    pub async fn stop(&self) -> Result<()> {
        let mut guard = self.child.lock().await;
        let Some(mut child) = guard.take() else {
            return Err(Error::NotRunning);
        };
        child.kill().await?;
        let _ = child.wait().await;
        Ok(())
    }
    pub async fn restart(&self) -> Result<()> {
        if self.state().await == ProcessState::Running {
            self.stop().await?;
        }
        self.start().await
    }
}
