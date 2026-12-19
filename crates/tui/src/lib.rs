//! Terminal user interface for Clash Dash.
//!
//! The TUI is deliberately independent from the Mihomo adapter. Runtime state is
//! supplied through [`AppState`], which lets the UI run with a disconnected core
//! and makes it straightforward to add an API-backed state provider later.

use std::io::{self, Stdout};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use anyhow::{anyhow, Result};
use clash_dash_config::{MihomoConfig, TunConfig};
use clash_dash_mihomo::{MihomoClient, MihomoProcess, ProxyGroup};
use clash_dash_platform::{ProxyState, SystemProxyManager};
use clash_dash_storage::{Store, Subscription};
use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::execute;
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, List, ListItem, Paragraph, Tabs, Wrap};
use ratatui::{Frame, Terminal};
use tokio::sync::mpsc;

pub type TuiTerminal = Terminal<CrosstermBackend<Stdout>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Routes,
    Providers,
    Connections,
    Logs,
    Settings,
}

impl Page {
    pub const ALL: [Page; 6] = [
        Page::Overview,
        Page::Routes,
        Page::Providers,
        Page::Connections,
        Page::Logs,
        Page::Settings,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Page::Overview => "概览",
            Page::Routes => "路由",
            Page::Providers => "订阅",
            Page::Connections => "连接",
            Page::Logs => "日志",
            Page::Settings => "设置",
        }
    }

    fn index(self) -> usize {
        Self::ALL.iter().position(|page| *page == self).unwrap_or(0)
    }
}

#[derive(Debug, Clone)]
pub struct RouteSummary {
    pub name: String,
    pub node: String,
    pub healthy: bool,
    pub nodes: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ConnectionSummary {
    pub id: String,
    pub host: String,
    pub rule: String,
    pub chains: String,
    pub download: u64,
    pub upload: u64,
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub connected: bool,
    pub mode: String,
    pub system_proxy: bool,
    pub tun: bool,
    pub download_bytes_per_second: u64,
    pub upload_bytes_per_second: u64,
    pub routes: Vec<RouteSummary>,
    pub subscriptions: Vec<Subscription>,
    pub connections: Vec<ConnectionSummary>,
    pub version: String,
    pub log_lines: Vec<String>,
    pub last_error: Option<String>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            connected: false,
            mode: "rule".to_owned(),
            system_proxy: false,
            tun: false,
            download_bytes_per_second: 0,
            upload_bytes_per_second: 0,
            routes: Vec::new(),
            subscriptions: Vec::new(),
            connections: Vec::new(),
            version: String::new(),
            log_lines: Vec::new(),
            last_error: None,
        }
    }
}

#[derive(Default)]
pub struct Runtime {
    pub client: Option<MihomoClient>,
    pub store: Option<Store>,
    pub process: Option<MihomoProcess>,
    pub config_path: Option<PathBuf>,
    pub proxy_manager: Option<SystemProxyManager>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    Tick,
    Key(KeyCode),
}

pub struct App {
    pub state: AppState,
    pub page: Page,
    pub should_quit: bool,
    pub last_refresh: Instant,
    pub status_message: String,
    pub selected_route: usize,
    pub selected_node: usize,
    pub selected_connection: usize,
    pub selected_subscription: usize,
    pub runtime: Runtime,
}

impl Default for App {
    fn default() -> Self {
        Self {
            state: AppState::default(),
            page: Page::Overview,
            should_quit: false,
            last_refresh: Instant::now(),
            status_message: "按 q 退出，Tab 切换页面，r 刷新".to_owned(),
            selected_route: 0,
            selected_node: 0,
            selected_connection: 0,
            selected_subscription: 0,
            runtime: Runtime::default(),
        }
    }
}

impl App {
    pub fn handle_event(&mut self, event: AppEvent) {
        match event {
            AppEvent::Tick => self.last_refresh = Instant::now(),
            AppEvent::Key(KeyCode::Char('q')) | AppEvent::Key(KeyCode::Esc) => {
                self.should_quit = true
            }
            AppEvent::Key(KeyCode::Tab) | AppEvent::Key(KeyCode::Right) => self.next_page(),
            AppEvent::Key(KeyCode::BackTab) | AppEvent::Key(KeyCode::Left) => self.previous_page(),
            AppEvent::Key(KeyCode::Char('r')) => {
                self.last_refresh = Instant::now();
                self.status_message = "已请求刷新".to_owned();
            }
            AppEvent::Key(KeyCode::Down) => {
                if self.page == Page::Connections {
                    if !self.state.connections.is_empty() {
                        self.selected_connection =
                            (self.selected_connection + 1) % self.state.connections.len();
                    }
                } else if self.page == Page::Providers {
                    if !self.state.subscriptions.is_empty() {
                        self.selected_subscription =
                            (self.selected_subscription + 1) % self.state.subscriptions.len();
                    }
                } else if !self.state.routes.is_empty() {
                    self.selected_route = (self.selected_route + 1) % self.state.routes.len();
                    self.selected_node = 0;
                }
            }
            AppEvent::Key(KeyCode::Up) => {
                if self.page == Page::Connections {
                    if !self.state.connections.is_empty() {
                        self.selected_connection = self
                            .selected_connection
                            .checked_sub(1)
                            .unwrap_or(self.state.connections.len() - 1);
                    }
                } else if self.page == Page::Providers {
                    if !self.state.subscriptions.is_empty() {
                        self.selected_subscription = self
                            .selected_subscription
                            .checked_sub(1)
                            .unwrap_or(self.state.subscriptions.len() - 1);
                    }
                } else if !self.state.routes.is_empty() {
                    self.selected_route = self
                        .selected_route
                        .checked_sub(1)
                        .unwrap_or(self.state.routes.len() - 1);
                    self.selected_node = 0;
                }
            }
            _ => {}
        }
    }

    pub fn with_client(mut self, client: MihomoClient) -> Self {
        self.runtime.client = Some(client);
        self
    }

    pub fn with_store(mut self, store: Store) -> Self {
        self.runtime.store = Some(store);
        self
    }

    pub fn with_process(mut self, process: MihomoProcess) -> Self {
        self.runtime.config_path = Some(process.config_path().to_path_buf());
        self.runtime.process = Some(process);
        self
    }

    pub fn with_config_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.runtime.config_path = Some(path.into());
        self
    }

    pub fn with_proxy_manager(mut self, manager: SystemProxyManager) -> Self {
        self.runtime.proxy_manager = Some(manager);
        self
    }

    pub async fn refresh(&mut self) {
        self.state.last_error = None;
        if let Some(store) = self.runtime.store.as_ref() {
            match store.subscriptions() {
                Ok(items) => self.state.subscriptions = items,
                Err(error) => self.state.last_error = Some(error.to_string()),
            }
        }
        if let Some(manager) = self.runtime.proxy_manager.as_ref() {
            match manager.status().await {
                Ok(ProxyState::Enabled) => self.state.system_proxy = true,
                Ok(ProxyState::Disabled) => self.state.system_proxy = false,
                Ok(ProxyState::Unknown) => {}
                Err(error) => self.set_error(error.to_string()),
            }
        }
        let Some(client) = self.runtime.client.clone() else {
            self.status_message = "未连接 Mihomo，按 r 重试".to_owned();
            return;
        };
        if let Err(error) = self.refresh_from_client(&client).await {
            self.state.connected = false;
            self.set_error(error.to_string());
        } else {
            self.state.connected = true;
            self.status_message = "已刷新 Mihomo 状态".to_owned();
        }
        self.last_refresh = Instant::now();
    }

    fn set_error(&mut self, error: String) {
        self.state.log_lines.push(error.clone());
        if self.state.log_lines.len() > 200 {
            let excess = self.state.log_lines.len() - 200;
            self.state.log_lines.drain(0..excess);
        }
        self.state.last_error = Some(error);
    }

    pub async fn cycle_mode(&mut self) -> Result<()> {
        let next = match self.state.mode.as_str() {
            "rule" => "global",
            "global" => "direct",
            _ => "rule",
        };
        let Some(client) = self.runtime.client.clone() else {
            return Err(anyhow!("Mihomo 未连接"));
        };
        client.set_mode(next).await?;
        self.status_message = format!("代理模式已切换为 {next}");
        self.refresh().await;
        Ok(())
    }

    pub async fn toggle_tun(&mut self) -> Result<()> {
        let Some(path) = self.runtime.config_path.clone() else {
            return Err(anyhow!("未配置 Mihomo 配置文件路径"));
        };
        let mut config = MihomoConfig::load(&path)?;
        let enabled = config.tun.as_ref().map(|tun| tun.enable).unwrap_or(false);
        config.tun = Some(TunConfig {
            enable: !enabled,
            ..config.tun.clone().unwrap_or_default()
        });
        config.save(&path)?;
        if let Some(process) = self.runtime.process.as_ref() {
            process.restart().await?;
        } else if let Some(client) = self.runtime.client.clone() {
            client
                .reload_config(path.to_string_lossy().as_ref(), true)
                .await?;
        }
        self.status_message = format!("TUN 已{}", if !enabled { "开启" } else { "关闭" });
        self.refresh().await;
        Ok(())
    }

    pub async fn toggle_system_proxy(&mut self) -> Result<()> {
        let Some(manager) = self.runtime.proxy_manager.clone() else {
            return Err(anyhow!("当前平台没有可用的系统代理适配器"));
        };
        let state = manager.toggle().await?;
        self.state.system_proxy = state == ProxyState::Enabled;
        self.status_message = if self.state.system_proxy {
            "系统代理已开启".to_owned()
        } else {
            "系统代理已关闭".to_owned()
        };
        Ok(())
    }

    pub async fn close_selected_connection(&mut self) -> Result<()> {
        let Some(connection) = self.state.connections.get(self.selected_connection) else {
            return Err(anyhow!("没有可关闭的连接"));
        };
        let Some(client) = self.runtime.client.clone() else {
            return Err(anyhow!("Mihomo 未连接"));
        };
        client.close_connection(&connection.id).await?;
        self.status_message = format!("已关闭连接 {}", connection.host);
        self.refresh().await;
        Ok(())
    }

    pub fn delete_selected_subscription(&mut self) -> Result<()> {
        let Some(subscription) = self.state.subscriptions.get(self.selected_subscription) else {
            return Err(anyhow!("没有可删除的订阅"));
        };
        let Some(store) = self.runtime.store.as_ref() else {
            return Err(anyhow!("本地存储未连接"));
        };
        store.delete_subscription(&subscription.id)?;
        self.status_message = format!("已删除订阅 {}", subscription.name);
        self.state.subscriptions.remove(self.selected_subscription);
        self.selected_subscription = self
            .selected_subscription
            .min(self.state.subscriptions.len().saturating_sub(1));
        Ok(())
    }

    async fn refresh_from_client(&mut self, client: &MihomoClient) -> Result<()> {
        let version = client.version().await?;
        self.state.version = version.version;
        let config = client.config().await?;
        self.state.mode = config
            .get("mode")
            .and_then(|value| value.as_str())
            .unwrap_or("rule")
            .to_owned();
        self.state.tun = config
            .get("tun")
            .and_then(|value| value.get("enable"))
            .and_then(|value| value.as_bool())
            .unwrap_or(false);
        self.state.routes = client
            .proxy_groups()
            .await?
            .into_iter()
            .filter(is_route_group)
            .map(route_from_group)
            .collect();
        let connections = client.connections().await?;
        self.state.connections = parse_connections(&connections);
        if self.state.connections.len() <= self.selected_connection {
            self.selected_connection = self.state.connections.len().saturating_sub(1);
        }
        if self.page == Page::Logs && client.controller_config().unix_socket.is_none() {
            let lines = client.logs(80).await?;
            if !lines.is_empty() {
                self.state.log_lines = lines;
            }
        }
        Ok(())
    }

    pub async fn select_current_route(&mut self) -> Result<()> {
        let Some(client) = self.runtime.client.as_ref() else {
            return Err(anyhow!("Mihomo 未连接"));
        };
        let Some(route) = self.state.routes.get(self.selected_route) else {
            return Err(anyhow!("没有可用路由组"));
        };
        let node = route
            .nodes
            .get(self.selected_node % route.nodes.len().max(1))
            .or_else(|| (!route.node.is_empty()).then_some(&route.node));
        let Some(node) = node else {
            return Err(anyhow!("当前路由组没有可用节点"));
        };
        client.select_proxy(&route.name, node).await?;
        self.status_message = format!("{} 已切换到 {}", route.name, node);
        if !route.nodes.is_empty() {
            self.selected_node = (self.selected_node + 1) % route.nodes.len();
        }
        self.refresh().await;
        Ok(())
    }

    pub fn next_page(&mut self) {
        self.page = Page::ALL[(self.page.index() + 1) % Page::ALL.len()];
    }

    pub fn previous_page(&mut self) {
        let index = self.page.index();
        self.page = Page::ALL[(index + Page::ALL.len() - 1) % Page::ALL.len()];
    }

    pub fn render(&self, frame: &mut Frame<'_>) {
        let area = frame.area();
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(5),
                Constraint::Length(2),
            ])
            .split(area);
        self.render_header(frame, chunks[0]);
        self.render_page(frame, chunks[1]);
        self.render_footer(frame, chunks[2]);
    }

    fn render_header(&self, frame: &mut Frame<'_>, area: Rect) {
        let titles: Vec<Line<'_>> = Page::ALL
            .iter()
            .map(|page| Line::from(page.title()))
            .collect();
        let tabs = Tabs::new(titles)
            .select(self.page.index())
            .block(Block::default().borders(Borders::ALL).title("Clash Dash"))
            .highlight_style(
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            )
            .divider("│");
        frame.render_widget(tabs, area);
    }

    fn render_page(&self, frame: &mut Frame<'_>, area: Rect) {
        match self.page {
            Page::Overview => self.render_overview(frame, area),
            Page::Routes => self.render_routes(frame, area),
            Page::Providers => self.render_providers(frame, area),
            Page::Connections => self.render_connections(frame, area),
            Page::Logs => self.render_logs(frame, area),
            Page::Settings => self.render_settings(frame, area),
        }
    }

    fn render_overview(&self, frame: &mut Frame<'_>, area: Rect) {
        let columns = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(55), Constraint::Percentage(45)])
            .split(area);
        let status = if self.state.connected {
            "已连接"
        } else {
            "未连接"
        };
        let items = vec![
            ListItem::new(Line::from(vec![
                Span::styled("核心状态  ", Style::default().fg(Color::Gray)),
                Span::raw(status),
            ])),
            ListItem::new(Line::from(vec![
                Span::styled("代理模式  ", Style::default().fg(Color::Gray)),
                Span::raw(&self.state.mode),
            ])),
            ListItem::new(Line::from(vec![
                Span::styled("系统代理  ", Style::default().fg(Color::Gray)),
                Span::raw(if self.state.system_proxy {
                    "开启"
                } else {
                    "关闭"
                }),
            ])),
            ListItem::new(Line::from(vec![
                Span::styled("TUN       ", Style::default().fg(Color::Gray)),
                Span::raw(if self.state.tun { "开启" } else { "关闭" }),
            ])),
        ];
        frame.render_widget(
            List::new(items).block(Block::default().borders(Borders::ALL).title("运行状态")),
            columns[0],
        );

        let routes = self
            .state
            .routes
            .iter()
            .take(6)
            .enumerate()
            .map(|(index, route)| {
                let marker = if route.healthy { "●" } else { "○" };
                let selected = if index == self.selected_route {
                    ">"
                } else {
                    " "
                };
                ListItem::new(format!(
                    "{selected}{marker}  {}  →  {}",
                    route.name, route.node
                ))
            })
            .collect::<Vec<_>>();
        let route_widget = List::new(routes)
            .block(Block::default().borders(Borders::ALL).title("路由组"))
            .highlight_style(Style::default().fg(Color::Cyan));
        frame.render_widget(route_widget, columns[1]);
    }

    fn render_routes(&self, frame: &mut Frame<'_>, area: Rect) {
        let routes = self
            .state
            .routes
            .iter()
            .enumerate()
            .map(|(index, route)| {
                let marker = if route.healthy { "●" } else { "○" };
                let selected = if index == self.selected_route {
                    ">"
                } else {
                    " "
                };
                ListItem::new(format!(
                    "{selected}{marker}  {}  →  {}",
                    route.name, route.node
                ))
            })
            .collect::<Vec<_>>();
        frame.render_widget(
            List::new(routes).block(Block::default().borders(Borders::ALL).title("路由组与节点")),
            area,
        );
    }

    fn render_providers(&self, frame: &mut Frame<'_>, area: Rect) {
        let items = self
            .state
            .subscriptions
            .iter()
            .enumerate()
            .map(|(index, subscription)| {
                let state = if subscription.enabled {
                    "启用"
                } else {
                    "停用"
                };
                let selected = if index == self.selected_subscription {
                    ">"
                } else {
                    " "
                };
                ListItem::new(format!(
                    "{selected}[{state}]  {}  {}",
                    subscription.name, subscription.updated_at
                ))
            })
            .collect::<Vec<_>>();
        let message = if items.is_empty() {
            "暂无本地订阅记录"
        } else {
            ""
        };
        let widget = if items.is_empty() {
            List::new(vec![ListItem::new(message)])
        } else {
            List::new(items)
        };
        frame.render_widget(
            widget.block(Block::default().borders(Borders::ALL).title("订阅")),
            area,
        );
    }

    fn render_connections(&self, frame: &mut Frame<'_>, area: Rect) {
        let items = self
            .state
            .connections
            .iter()
            .enumerate()
            .map(|(index, connection)| {
                let selected = if index == self.selected_connection {
                    ">"
                } else {
                    " "
                };
                ListItem::new(format!(
                    "{selected}{}  {}  ← {}  {}",
                    connection.host, connection.rule, connection.chains, connection.id
                ))
            })
            .collect::<Vec<_>>();
        let items = if items.is_empty() {
            vec![ListItem::new("暂无活动连接")]
        } else {
            items
        };
        frame.render_widget(
            List::new(items).block(Block::default().borders(Borders::ALL).title("实时连接")),
            area,
        );
    }

    fn render_logs(&self, frame: &mut Frame<'_>, area: Rect) {
        let text = if self.state.log_lines.is_empty() {
            "暂无日志".to_owned()
        } else {
            self.state.log_lines.join("\n")
        };
        frame.render_widget(
            Paragraph::new(text)
                .block(Block::default().borders(Borders::ALL).title("日志"))
                .wrap(Wrap { trim: true }),
            area,
        );
    }

    fn render_settings(&self, frame: &mut Frame<'_>, area: Rect) {
        let text = format!(
            "代理模式  {}\n系统代理  {}\nTUN       {}\n\n按 m 切换代理模式\n按 r 刷新状态",
            self.state.mode,
            if self.state.system_proxy {
                "开启"
            } else {
                "关闭"
            },
            if self.state.tun { "开启" } else { "关闭" },
        );
        frame.render_widget(
            Paragraph::new(text)
                .block(Block::default().borders(Borders::ALL).title("设置"))
                .wrap(Wrap { trim: true }),
            area,
        );
    }

    fn render_footer(&self, frame: &mut Frame<'_>, area: Rect) {
        let message = self
            .state
            .last_error
            .as_deref()
            .unwrap_or(&self.status_message);
        let line = Line::from(vec![
            Span::styled(
                " q ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("退出   "),
            Span::styled(
                "Tab ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("切换页面   "),
            Span::styled(
                "r ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("刷新   "),
            Span::styled(
                "m ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("模式   "),
            Span::styled(
                "p ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("系统代理   "),
            Span::styled(
                "Enter ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("切换节点   "),
            Span::styled(
                "x ",
                Style::default()
                    .fg(Color::Yellow)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::raw("关闭连接   "),
            Span::styled(message, Style::default().fg(Color::Gray)),
        ]);
        frame.render_widget(Paragraph::new(line), area);
    }
}

/// Runs the TUI until the user presses `q` or `Esc`.
pub async fn run(mut app: App) -> Result<App> {
    if let Some(process) = app.runtime.process.as_ref() {
        process.start().await?;
    }
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let result = run_loop(&mut terminal, &mut app).await;
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
    if let Some(process) = app.runtime.process.as_ref() {
        let _ = process.stop().await;
    }
    result.map(|_| app)
}

async fn run_loop(terminal: &mut TuiTerminal, app: &mut App) -> Result<()> {
    let (tx, mut rx) = mpsc::channel::<AppEvent>(32);
    let input_tx = tx.clone();
    tokio::task::spawn_blocking(move || -> Result<()> {
        while !app_quit_requested() {
            if event::poll(Duration::from_millis(100))? {
                if let Event::Key(key) = event::read()? {
                    if key.kind == KeyEventKind::Press {
                        input_tx.blocking_send(AppEvent::Key(normalize_key(key)))?;
                        if matches!(key.code, KeyCode::Char('q') | KeyCode::Esc) {
                            break;
                        }
                    }
                }
            }
        }
        Ok(())
    });
    let mut ticker = tokio::time::interval(Duration::from_secs(1));
    loop {
        terminal.draw(|frame| app.render(frame))?;
        tokio::select! {
            _ = ticker.tick() => {
                app.handle_event(AppEvent::Tick);
                app.refresh().await;
            }
            Some(event) = rx.recv() => {
                app.handle_event(event);
                match event {
                    AppEvent::Key(KeyCode::Char('r')) => app.refresh().await,
                    AppEvent::Key(KeyCode::Char('m')) => {
                        if let Err(error) = app.cycle_mode().await {
                            app.set_error(error.to_string());
                        }
                    }
                    AppEvent::Key(KeyCode::Char('t')) => {
                        if let Err(error) = app.toggle_tun().await {
                            app.set_error(error.to_string());
                        }
                    }
                    AppEvent::Key(KeyCode::Char('p')) => {
                        if let Err(error) = app.toggle_system_proxy().await {
                            app.set_error(error.to_string());
                        }
                    }
                    AppEvent::Key(KeyCode::Enter) if app.page == Page::Routes => {
                        if let Err(error) = app.select_current_route().await {
                            app.set_error(error.to_string());
                        }
                    }
                    AppEvent::Key(KeyCode::Char('x')) if app.page == Page::Connections => {
                        if let Err(error) = app.close_selected_connection().await {
                            app.set_error(error.to_string());
                        }
                    }
                    AppEvent::Key(KeyCode::Char('d')) if app.page == Page::Providers => {
                        if let Err(error) = app.delete_selected_subscription() {
                            app.set_error(error.to_string());
                        }
                    }
                    _ => {}
                }
                if app.should_quit { break; }
            }
        }
    }
    Ok(())
}

fn app_quit_requested() -> bool {
    false
}

fn is_route_group(group: &ProxyGroup) -> bool {
    matches!(
        group.kind.to_ascii_lowercase().as_str(),
        "select" | "url-test" | "fallback" | "load-balance" | "relay" | "smart"
    ) || group.now.is_some()
}

fn route_from_group(group: ProxyGroup) -> RouteSummary {
    let node = group.now.clone().unwrap_or_else(|| "未选择".to_owned());
    RouteSummary {
        name: group.name,
        node,
        healthy: !group.all.is_empty(),
        nodes: group.all,
    }
}

fn parse_connections(value: &serde_json::Value) -> Vec<ConnectionSummary> {
    value
        .get("connections")
        .and_then(|value| value.as_array())
        .into_iter()
        .flatten()
        .filter_map(|connection| {
            let id = connection.get("id")?.as_str()?.to_owned();
            let metadata = connection.get("metadata");
            let host = metadata
                .and_then(|value| value.get("host"))
                .and_then(|value| value.as_str())
                .or_else(|| {
                    metadata
                        .and_then(|value| value.get("destination"))
                        .and_then(|value| value.as_str())
                })
                .unwrap_or("未知目标")
                .to_owned();
            let rule = connection
                .get("rule")
                .and_then(|value| value.as_str())
                .unwrap_or("-")
                .to_owned();
            let chains = connection
                .get("chains")
                .and_then(|value| value.as_array())
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|value| value.as_str())
                        .collect::<Vec<_>>()
                        .join(" → ")
                })
                .unwrap_or_else(|| "-".to_owned());
            Some(ConnectionSummary {
                id,
                host,
                rule,
                chains,
                download: connection
                    .get("download")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(0),
                upload: connection
                    .get("upload")
                    .and_then(|value| value.as_u64())
                    .unwrap_or(0),
            })
        })
        .collect()
}

fn normalize_key(key: KeyEvent) -> KeyCode {
    if key.modifiers.contains(KeyModifiers::SHIFT) && key.code == KeyCode::Tab {
        KeyCode::BackTab
    } else {
        key.code
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_navigation_wraps() {
        let mut app = App::default();
        app.previous_page();
        assert_eq!(app.page, Page::Settings);
        app.next_page();
        assert_eq!(app.page, Page::Overview);
    }

    #[test]
    fn quit_keys_set_flag() {
        let mut app = App::default();
        app.handle_event(AppEvent::Key(KeyCode::Char('q')));
        assert!(app.should_quit);
    }

    #[test]
    fn parses_connections_from_controller_payload() {
        let value = serde_json::json!({
            "connections": [{
                "id": "abc",
                "metadata": {"host": "example.com"},
                "rule": "MATCH",
                "chains": ["Proxy"],
                "download": 42,
                "upload": 7
            }]
        });
        let connections = parse_connections(&value);
        assert_eq!(connections.len(), 1);
        assert_eq!(connections[0].host, "example.com");
        assert_eq!(connections[0].chains, "Proxy");
    }

    #[test]
    fn route_group_is_mapped_to_selectable_nodes() {
        let group = ProxyGroup {
            name: "AI".to_owned(),
            kind: "Selector".to_owned(),
            now: Some("node-a".to_owned()),
            all: vec!["node-a".to_owned(), "node-b".to_owned()],
        };
        let route = route_from_group(group);
        assert_eq!(route.node, "node-a");
        assert_eq!(route.nodes.len(), 2);
        assert!(route.healthy);
    }
}
