//! Terminal user interface for Clash Dash.
//!
//! The TUI is deliberately independent from the Mihomo adapter. Runtime state is
//! supplied through [`AppState`], which lets the UI run with a disconnected core
//! and makes it straightforward to add an API-backed state provider later.

use std::io::{self, Stdout};
use std::time::{Duration, Instant};

use anyhow::Result;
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
            last_error: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent {
    Tick,
    Key(KeyCode),
}

#[derive(Debug)]
pub struct App {
    pub state: AppState,
    pub page: Page,
    pub should_quit: bool,
    pub last_refresh: Instant,
    pub status_message: String,
}

impl Default for App {
    fn default() -> Self {
        Self {
            state: AppState::default(),
            page: Page::Overview,
            should_quit: false,
            last_refresh: Instant::now(),
            status_message: "按 q 退出，Tab 切换页面，r 刷新".to_owned(),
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
            _ => {}
        }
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
            Page::Providers => {
                self.render_placeholder(frame, area, "订阅管理将在核心服务接入后启用")
            }
            Page::Connections => {
                self.render_placeholder(frame, area, "连接实时流将在核心服务接入后启用")
            }
            Page::Logs => self.render_placeholder(frame, area, "日志流将在核心服务接入后启用"),
            Page::Settings => {
                self.render_placeholder(frame, area, "设置管理将在核心服务接入后启用")
            }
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
            .map(|route| {
                let marker = if route.healthy { "●" } else { "○" };
                ListItem::new(format!("{marker}  {}  →  {}", route.name, route.node))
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
            .map(|route| {
                let marker = if route.healthy { "●" } else { "○" };
                ListItem::new(format!("{marker}  {}  →  {}", route.name, route.node))
            })
            .collect::<Vec<_>>();
        frame.render_widget(
            List::new(routes).block(Block::default().borders(Borders::ALL).title("路由组与节点")),
            area,
        );
    }

    fn render_placeholder(&self, frame: &mut Frame<'_>, area: Rect, message: &str) {
        let paragraph = Paragraph::new(message)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(self.page.title()),
            )
            .wrap(Wrap { trim: true });
        frame.render_widget(paragraph, area);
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
            Span::styled(message, Style::default().fg(Color::Gray)),
        ]);
        frame.render_widget(Paragraph::new(line), area);
    }
}

/// Runs the TUI until the user presses `q` or `Esc`.
pub async fn run(mut app: App) -> Result<App> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;
    let result = run_loop(&mut terminal, &mut app).await;
    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;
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
            _ = ticker.tick() => app.handle_event(AppEvent::Tick),
            Some(event) = rx.recv() => {
                app.handle_event(event);
                if app.should_quit { break; }
            }
        }
    }
    Ok(())
}

fn app_quit_requested() -> bool {
    false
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
}
