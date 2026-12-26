use crate::error::{CpError, Result};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Terminal;
use serde_json::{json, Value};
use std::io::{self, Stdout};
use std::time::{Duration, Instant};

const GREEN: Color = Color::Rgb(0, 230, 118);
const AMBER: Color = Color::Rgb(255, 179, 0);
const RED: Color = Color::Rgb(255, 82, 82);
const GRAY: Color = Color::Rgb(90, 90, 90);
const WHITE: Color = Color::Rgb(220, 220, 220);

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Fleet,
    Tasker,
    Qa,
    Roles,
}

struct App {
    api: String,
    http: reqwest::Client,
    runners: Vec<Value>,
    selected: usize,
    table: TableState,
    view: View,
    stream: String,
    report: String,
    roles: String,
    status: String,
    popup: Option<Popup>,
    engagement: String,
    last_refresh: Instant,
}

enum Popup {
    Dispatch { task: String },
    Tasker { objective: String },
    Message(String),
}

impl App {
    fn new(api: String) -> Self {
        let mut table = TableState::default();
        table.select(Some(0));
        Self {
            api: api.trim_end_matches('/').to_string(),
            http: reqwest::Client::new(),
            runners: Vec::new(),
            selected: 0,
            table,
            view: View::Fleet,
            stream: String::new(),
            report: String::new(),
            roles: String::new(),
            status: "connecting".into(),
            popup: None,
            engagement: "default".into(),
            last_refresh: Instant::now() - Duration::from_secs(10),
        }
    }

    fn selected_runner(&self) -> Option<&Value> {
        self.runners.get(self.selected)
    }

    fn selected_name(&self) -> Option<String> {
        self.selected_runner()
            .and_then(|r| r.get("name"))
            .and_then(Value::as_str)
            .map(str::to_string)
    }

    async fn refresh(&mut self) {
        match self.http.get(format!("{}/api/runners", self.api)).send().await {
            Ok(resp) => match resp.json::<Vec<Value>>().await {
                Ok(runners) => {
                    self.runners = runners;
                    if self.selected >= self.runners.len() && !self.runners.is_empty() {
                        self.selected = self.runners.len() - 1;
                    }
                    self.table.select(Some(self.selected));
                    self.status = format!("{} runners", self.runners.len());
                }
                Err(e) => self.status = format!("decode runners: {e}"),
            },
            Err(e) => self.status = format!("api unreachable: {e}"),
        }
        if let Ok(resp) = self.http.get(format!("{}/api/config", self.api)).send().await {
            if let Ok(v) = resp.json::<Value>().await {
                if let Some(e) = v.get("engagement").and_then(Value::as_str) {
                    self.engagement = e.to_string();
                }
            }
        }
        if let Ok(resp) = self.http.get(format!("{}/api/runs", self.api)).send().await {
            if let Ok(jobs) = resp.json::<Vec<Value>>().await {
                if let Some(job) = jobs.first() {
                    self.stream = format_events(job.get("events").and_then(Value::as_array));
                    self.report = job
                        .get("report")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                }
            }
        }
        if self.view == View::Roles {
            if let Ok(resp) = self.http.get(format!("{}/api/roles", self.api)).send().await {
                if let Ok(v) = resp.json::<Value>().await {
                    self.roles = format_roles(&v);
                }
            }
        }
        if self.view == View::Qa {
            if let Ok(resp) = self
                .http
                .get(format!(
                    "{}/api/qa/deliverable/{}",
                    self.api, self.engagement
                ))
                .send()
                .await
            {
                if let Ok(v) = resp.json::<Value>().await {
                    if let Some(r) = v.get("report").and_then(Value::as_str) {
                        self.report = r.to_string();
                    }
                }
            }
        }
        self.last_refresh = Instant::now();
    }

    async fn post(&mut self, path: &str, body: Value) -> Result<Value> {
        let resp = self
            .http
            .post(format!("{}{path}", self.api))
            .json(&body)
            .send()
            .await
            .map_err(|e| CpError::Other(e.to_string()))?;
        let status = resp.status();
        let v: Value = resp.json().await.unwrap_or(json!({}));
        if !status.is_success() {
            return Err(CpError::Other(
                v.get("error")
                    .and_then(Value::as_str)
                    .unwrap_or("request failed")
                    .to_string(),
            ));
        }
        Ok(v)
    }
}

fn format_events(events: Option<&Vec<Value>>) -> String {
    let Some(events) = events else {
        return String::new();
    };
    events
        .iter()
        .map(|e| {
            format!(
                "[{}] {}  {}",
                e.get("seq").and_then(Value::as_u64).unwrap_or(0),
                e.get("kind").and_then(Value::as_str).unwrap_or("event"),
                e.get("summary").and_then(Value::as_str).unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn format_roles(v: &Value) -> String {
    let mut lines = Vec::new();
    for key in ["roles", "custom_roles"] {
        if let Some(arr) = v.get(key).and_then(Value::as_array) {
            lines.push(format!("# {key}"));
            for r in arr {
                lines.push(format!(
                    "{:<12} {:<22} prefix={:<6} enabled={}",
                    r.get("id").and_then(Value::as_str).unwrap_or("-"),
                    r.get("display_name").and_then(Value::as_str).unwrap_or("-"),
                    r.get("droid_prefix").and_then(Value::as_str).unwrap_or("-"),
                    r.get("enabled").and_then(Value::as_bool).unwrap_or(false)
                ));
            }
        }
    }
    lines.join("\n")
}

pub async fn run(api: String) -> Result<()> {
    enable_raw_mode().map_err(|e| CpError::Other(e.to_string()))?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen).map_err(|e| CpError::Other(e.to_string()))?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).map_err(|e| CpError::Other(e.to_string()))?;
    let mut app = App::new(api);
    let result = event_loop(&mut terminal, &mut app).await;
    disable_raw_mode().ok();
    execute!(terminal.backend_mut(), LeaveAlternateScreen).ok();
    terminal.show_cursor().ok();
    result
}

async fn event_loop(
    terminal: &mut Terminal<CrosstermBackend<Stdout>>,
    app: &mut App,
) -> Result<()> {
    loop {
        if app.last_refresh.elapsed() > Duration::from_secs(2) {
            app.refresh().await;
        }
        terminal
            .draw(|f| draw(f, app))
            .map_err(|e| CpError::Other(e.to_string()))?;
        if event::poll(Duration::from_millis(150)).map_err(|e| CpError::Other(e.to_string()))? {
            if let Event::Key(key) = event::read().map_err(|e| CpError::Other(e.to_string()))? {
                if key.kind != KeyEventKind::Press {
                    continue;
                }
                if handle_key(app, key.code).await? {
                    break;
                }
            }
        }
    }
    Ok(())
}

async fn handle_key(app: &mut App, code: KeyCode) -> Result<bool> {
    if let Some(popup) = app.popup.take() {
        match popup {
            Popup::Dispatch { mut task } => match code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    if let Some(name) = app.selected_name() {
                        match app
                            .post(
                                "/api/dispatch",
                                json!({"runner": name, "engagement": app.engagement, "task": task}),
                            )
                            .await
                        {
                            Ok(v) => {
                                app.popup = Some(Popup::Message(format!(
                                    "dispatched job {}",
                                    v.get("id").and_then(Value::as_str).unwrap_or("?")
                                )));
                            }
                            Err(e) => app.popup = Some(Popup::Message(e.to_string())),
                        }
                    }
                }
                KeyCode::Backspace => {
                    task.pop();
                    app.popup = Some(Popup::Dispatch { task });
                }
                KeyCode::Char(c) => {
                    task.push(c);
                    app.popup = Some(Popup::Dispatch { task });
                }
                _ => app.popup = Some(Popup::Dispatch { task }),
            },
            Popup::Tasker { mut objective } => match code {
                KeyCode::Esc => {}
                KeyCode::Enter => {
                    match app
                        .post(
                            "/api/tasker/sessions",
                            json!({
                                "objective": objective,
                                "targets": [],
                                "constraints": "Stay within operator-declared engagement scope.",
                                "engagement": app.engagement,
                                "autonomous": false
                            }),
                        )
                        .await
                    {
                        Ok(v) => {
                            app.view = View::Tasker;
                            app.stream = serde_json::to_string_pretty(&v).unwrap_or_default();
                        }
                        Err(e) => app.popup = Some(Popup::Message(e.to_string())),
                    }
                }
                KeyCode::Backspace => {
                    objective.pop();
                    app.popup = Some(Popup::Tasker { objective });
                }
                KeyCode::Char(c) => {
                    objective.push(c);
                    app.popup = Some(Popup::Tasker { objective });
                }
                _ => app.popup = Some(Popup::Tasker { objective }),
            },
            Popup::Message(_) => {}
        }
        return Ok(false);
    }

    match code {
        KeyCode::Char('q') => return Ok(true),
        KeyCode::Char('j') | KeyCode::Down => {
            if !app.runners.is_empty() {
                app.selected = (app.selected + 1).min(app.runners.len() - 1);
                app.table.select(Some(app.selected));
            }
        }
        KeyCode::Char('k') | KeyCode::Up => {
            app.selected = app.selected.saturating_sub(1);
            app.table.select(Some(app.selected));
        }
        KeyCode::Tab | KeyCode::Char('l') | KeyCode::Char('h') => {
            app.view = match app.view {
                View::Fleet => View::Tasker,
                View::Tasker => View::Qa,
                View::Qa => View::Roles,
                View::Roles => View::Fleet,
            };
        }
        KeyCode::Char('m') => {
            if let Some(r) = app.selected_runner() {
                let name = r.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                let mode = r
                    .pointer("/live/mode")
                    .and_then(Value::as_str)
                    .unwrap_or("human");
                let next = match mode {
                    "human" => "assist",
                    "assist" => "bot",
                    _ => "human",
                };
                match app
                    .post(&format!("/api/runners/{name}/mode"), json!({"mode": next}))
                    .await
                {
                    Ok(_) => app.status = format!("{name} mode -> {next}"),
                    Err(e) => app.popup = Some(Popup::Message(e.to_string())),
                }
            }
        }
        KeyCode::Char('d') => {
            app.popup = Some(Popup::Dispatch {
                task: String::new(),
            });
        }
        KeyCode::Char('s') => {
            if let Some(r) = app.selected_runner() {
                let name = r.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                let running = r.pointer("/vm/state").and_then(Value::as_str) == Some("running");
                let path = if running {
                    format!("/api/runners/{name}/vm/stop")
                } else {
                    format!("/api/runners/{name}/vm/start")
                };
                match app.post(&path, json!({})).await {
                    Ok(_) => app.status = format!("vm action on {name}"),
                    Err(e) => app.popup = Some(Popup::Message(e.to_string())),
                }
            }
        }
        KeyCode::Char('c') => {
            if let Some(name) = app.selected_name() {
                match app
                    .post(
                        "/api/collect",
                        json!({"runner": name, "run_id": "all", "engagement": app.engagement}),
                    )
                    .await
                {
                    Ok(_) => app.status = format!("collected {name}"),
                    Err(e) => app.popup = Some(Popup::Message(e.to_string())),
                }
            }
        }
        KeyCode::Char('r') => app.view = View::Roles,
        KeyCode::Char('t') => {
            app.popup = Some(Popup::Tasker {
                objective: String::new(),
            });
        }
        KeyCode::Char('y') => {
            match app
                .post("/api/qa/review", json!({"engagement": app.engagement}))
                .await
            {
                Ok(v) => {
                    app.view = View::Qa;
                    app.report = serde_json::to_string_pretty(&v).unwrap_or_default();
                }
                Err(e) => app.popup = Some(Popup::Message(e.to_string())),
            }
        }
        KeyCode::Char('p') => {
            match app
                .post(
                    "/api/qa/promote",
                    json!({"engagement": app.engagement, "confirm": true}),
                )
                .await
            {
                Ok(_) => app.status = "promoted L3 deliverable".into(),
                Err(e) => app.popup = Some(Popup::Message(e.to_string())),
            }
        }
        _ => {}
    }
    Ok(false)
}

fn draw(f: &mut ratatui::Frame, app: &mut App) {
    let area = f.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(10),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(area);

    let header = Paragraph::new(Line::from(vec![
        Span::styled(" DROID-FOUNDRY CONTROL PLANE ", Style::default().fg(GREEN).add_modifier(Modifier::BOLD)),
        Span::styled(
            format!(" | Engagement: {} | {} ", app.engagement, app.status),
            Style::default().fg(WHITE),
        ),
    ]))
    .block(pane("foundry-cp", true));
    f.render_widget(header, chunks[0]);

    draw_fleet(f, app, chunks[1]);

    let lower = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[2]);

    let left_title = match app.view {
        View::Fleet => "LIVE STREAM (parsed events.jsonl)",
        View::Tasker => "TASKER",
        View::Qa => "QA / REPORTING",
        View::Roles => "ROLE CATALOG",
    };
    let left_body = match app.view {
        View::Roles => app.roles.as_str(),
        _ => app.stream.as_str(),
    };
    f.render_widget(
        Paragraph::new(left_body)
            .wrap(Wrap { trim: false })
            .style(Style::default().fg(WHITE).bg(Color::Black))
            .block(pane(left_title, app.view != View::Fleet)),
        lower[0],
    );
    f.render_widget(
        Paragraph::new(app.report.as_str())
            .wrap(Wrap { trim: false })
            .style(Style::default().fg(WHITE).bg(Color::Black))
            .block(pane("REPORT.MD", false)),
        lower[1],
    );

    let footer = Paragraph::new(" j/k select | m mode | d dispatch | s start/stop | c collect | r roles | t tasker | y qa | p promote | q quit ")
        .style(Style::default().fg(GREEN).bg(Color::Black));
    f.render_widget(footer, chunks[3]);

    if let Some(popup) = &app.popup {
        let popup_area = centered(area, 70, 20);
        f.render_widget(Clear, popup_area);
        let (title, body) = match popup {
            Popup::Dispatch { task } => ("DISPATCH", task.as_str()),
            Popup::Tasker { objective } => ("TASKER OBJECTIVE", objective.as_str()),
            Popup::Message(msg) => ("NOTICE", msg.as_str()),
        };
        f.render_widget(
            Paragraph::new(body)
                .wrap(Wrap { trim: false })
                .block(pane(title, true)),
            popup_area,
        );
    }
}

fn draw_fleet(f: &mut ratatui::Frame, app: &mut App, area: Rect) {
    let header = Row::new(["NAME", "ROLE", "MODE", "VM", "STATUS"]).style(Style::default().fg(GREEN));
    let rows = app.runners.iter().map(|r| {
        let name = r.get("name").and_then(Value::as_str).unwrap_or("-");
        let role = r.get("role").and_then(Value::as_str).unwrap_or("-");
        let mode = r.pointer("/live/mode").and_then(Value::as_str).unwrap_or("n/a");
        let vm = r.pointer("/vm/state").and_then(Value::as_str).unwrap_or("-");
        let reachable = r.pointer("/live/reachable").and_then(Value::as_bool).unwrap_or(false);
        let status = if reachable { "active" } else { "inactive" };
        let status_style = if reachable {
            Style::default().fg(GREEN)
        } else {
            Style::default().fg(GRAY)
        };
        let mode_style = match mode {
            "bot" => Style::default().fg(GREEN),
            "assist" => Style::default().fg(AMBER),
            _ => Style::default().fg(WHITE),
        };
        Row::new(vec![
            Cell::from(name.to_string()).style(Style::default().fg(GREEN)),
            Cell::from(format!("[{}]", role.to_uppercase())),
            Cell::from(mode.to_string()).style(mode_style),
            Cell::from(vm.to_string()),
            Cell::from(status.to_string()).style(status_style),
        ])
    });
    let table = Table::new(
        rows,
        [
            Constraint::Percentage(24),
            Constraint::Percentage(18),
            Constraint::Percentage(16),
            Constraint::Percentage(20),
            Constraint::Percentage(22),
        ],
    )
    .header(header)
    .block(pane("RUNNER FLEET", app.view == View::Fleet))
    .row_highlight_style(Style::default().fg(Color::Black).bg(GREEN))
    .highlight_symbol("▶ ");
    f.render_stateful_widget(table, area, &mut app.table);
}

fn pane(title: &str, active: bool) -> Block<'_> {
    let color = if active { GREEN } else { GRAY };
    Block::default()
        .title(Span::styled(
            format!(" {title} "),
            Style::default().fg(color).add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(color))
        .style(Style::default().bg(Color::Black).fg(WHITE))
}

fn centered(area: Rect, pct_x: u16, pct_y: u16) -> Rect {
    let v = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Percentage((100 - pct_y) / 2),
            Constraint::Percentage(pct_y),
            Constraint::Percentage((100 - pct_y) / 2),
        ])
        .split(area);
    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - pct_x) / 2),
            Constraint::Percentage(pct_x),
            Constraint::Percentage((100 - pct_x) / 2),
        ])
        .split(v[1])[1]
}

#[allow(dead_code)]
fn _colors() -> (Color, Color) {
    (AMBER, RED)
}
