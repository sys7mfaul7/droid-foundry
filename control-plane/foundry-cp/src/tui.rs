use crate::error::{CpError, Result};
use crate::theme::{product_title, Palette};
use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use crossterm::execute;
use crossterm::style::{Color as CtColor, SetBackgroundColor, SetForegroundColor};
use crossterm::terminal::{
    disable_raw_mode, enable_raw_mode, Clear as TermClear, ClearType, EnterAlternateScreen,
    LeaveAlternateScreen,
};
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Clear, Paragraph, Row, Table, TableState, Wrap};
use ratatui::Terminal;
use serde_json::{json, Value};
use std::io::{self, Stdout};
use std::time::{Duration, Instant};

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
    palette: Palette,
    title: String,
    help_open: bool,
    load_error: Option<String>,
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
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(20))
                .build()
                .unwrap_or_else(|_| reqwest::Client::new()),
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
            palette: Palette::foundry_dark(),
            title: product_title("droid"),
            help_open: false,
            load_error: None,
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
        if let Ok(v) = get_json(&self.http, &format!("{}/api/naming", self.api)).await {
            if let Some(theme) = v.get("theme").and_then(Value::as_str) {
                self.palette = Palette::for_theme(theme);
                self.title = product_title(theme);
            }
        }
        match get_json(&self.http, &format!("{}/api/config", self.api)).await {
            Ok(v) => {
                if let Some(e) = v.get("engagement").and_then(Value::as_str) {
                    self.engagement = e.to_string();
                }
            }
            Err(e) => {
                self.status = format!("config: {e}");
            }
        }
        match get_json(&self.http, &format!("{}/api/runners", self.api)).await {
            Ok(v) => match v.as_array() {
                Some(runners) => {
                    self.runners = runners.clone();
                    if self.selected >= self.runners.len() && !self.runners.is_empty() {
                        self.selected = self.runners.len() - 1;
                    }
                    if self.runners.is_empty() {
                        self.table.select(None);
                        self.status = "0 runners in inventory".into();
                    } else {
                        self.table.select(Some(self.selected));
                        self.status = format!("{} runners", self.runners.len());
                    }
                    self.load_error = None;
                }
                None => {
                    let msg = api_error_message(&v)
                        .unwrap_or_else(|| "runners response was not a JSON array".into());
                    self.status = format!("runners: {msg}");
                    self.load_error = Some(msg);
                }
            },
            Err(e) => {
                self.status = format!("runners: {e}");
                self.load_error = Some(e);
            }
        }
        if let Ok(v) = get_json(&self.http, &format!("{}/api/runs", self.api)).await {
            if let Some(jobs) = v.as_array() {
                if let Some(job) = jobs.first() {
                    self.stream = format_events(job.get("events").and_then(Value::as_array));
                    self.report = job
                        .get("report")
                        .and_then(Value::as_str)
                        .unwrap_or("")
                        .to_string();
                } else if self.stream.is_empty() {
                    self.stream = "No live jobs yet. Dispatch a scoped task with d.".into();
                }
            }
        }
        if self.view == View::Roles {
            match get_json(&self.http, &format!("{}/api/roles", self.api)).await {
                Ok(v) => {
                    let formatted = format_roles(&v);
                    self.roles = if formatted.trim().is_empty() {
                        "Role catalog is empty.".into()
                    } else {
                        formatted
                    };
                }
                Err(e) => self.roles = format!("Could not load roles: {e}"),
            }
        }
        if self.view == View::Qa {
            match get_json(
                &self.http,
                &format!("{}/api/qa/deliverable/{}", self.api, self.engagement),
            )
            .await
            {
                Ok(v) => {
                    if let Some(r) = v.get("report").and_then(Value::as_str) {
                        self.report = r.to_string();
                    } else if self.report.is_empty() {
                        self.report = "No L3 deliverable yet.".into();
                    }
                }
                Err(e) => self.report = format!("Could not load QA deliverable: {e}"),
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
        let text = resp
            .text()
            .await
            .map_err(|e| CpError::Other(e.to_string()))?;
        let v: Value = serde_json::from_str(&text).unwrap_or(json!({ "text": text }));
        if !status.is_success() {
            return Err(CpError::Other(
                api_error_message(&v).unwrap_or_else(|| format!("HTTP {status}")),
            ));
        }
        Ok(v)
    }
}

async fn get_json(http: &reqwest::Client, url: &str) -> std::result::Result<Value, String> {
    let resp = http
        .get(url)
        .send()
        .await
        .map_err(|e| format!("api unreachable: {e}"))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .map_err(|e| format!("could not read body: {e}"))?;
    let value: Value = serde_json::from_str(&text).map_err(|e| {
        format!(
            "HTTP {status}: invalid JSON ({e}): {}",
            truncate_body(&text)
        )
    })?;
    if !status.is_success() {
        return Err(api_error_message(&value)
            .unwrap_or_else(|| format!("HTTP {status}: {}", truncate_body(&text))));
    }
    Ok(value)
}

fn api_error_message(v: &Value) -> Option<String> {
    v.get("error")
        .and_then(Value::as_str)
        .map(str::to_string)
        .or_else(|| v.get("text").and_then(Value::as_str).map(str::to_string))
}

fn truncate_body(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.len() <= 160 {
        trimmed.to_string()
    } else {
        format!("{}…", &trimmed[..160])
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
    if let Some(err) = api_error_message(v) {
        lines.push(format!("error: {err}"));
    }
    lines.join("\n")
}

pub async fn run(api: String) -> Result<()> {
    enable_raw_mode().map_err(|e| CpError::Other(e.to_string()))?;
    let mut stdout = io::stdout();
    execute!(
        stdout,
        EnterAlternateScreen,
        SetBackgroundColor(CtColor::Rgb { r: 0, g: 0, b: 0 }),
        SetForegroundColor(CtColor::Rgb {
            r: 232,
            g: 232,
            b: 232
        }),
        TermClear(ClearType::All)
    )
    .map_err(|e| CpError::Other(e.to_string()))?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend).map_err(|e| CpError::Other(e.to_string()))?;
    let mut app = App::new(api);
    let result = event_loop(&mut terminal, &mut app).await;
    disable_raw_mode().ok();
    execute!(
        terminal.backend_mut(),
        LeaveAlternateScreen,
        crossterm::style::ResetColor
    )
    .ok();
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
    if app.help_open {
        match code {
            KeyCode::Esc | KeyCode::Char('?') | KeyCode::Char('q') => app.help_open = false,
            _ => {}
        }
        return Ok(false);
    }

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
        KeyCode::Char('?') => app.help_open = true,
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
                let name = r
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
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
                let name = r
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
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
    let p = app.palette;
    f.render_widget(
        Block::default().style(Style::default().bg(p.bg).fg(p.fg)),
        area,
    );

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Length(10),
            Constraint::Min(8),
            Constraint::Length(2),
        ])
        .split(area);

    let status_style = if app.load_error.is_some() {
        Style::default().fg(p.red).bg(p.bg)
    } else {
        Style::default().fg(p.fg).bg(p.bg)
    };
    let header = Paragraph::new(Line::from(vec![
        Span::styled(
            format!(" {} ", app.title),
            Style::default()
                .fg(p.accent)
                .bg(p.bg)
                .add_modifier(Modifier::BOLD),
        ),
        Span::styled(
            format!(" | Engagement: {} | {} ", app.engagement, app.status),
            status_style,
        ),
    ]))
    .style(Style::default().fg(p.fg).bg(p.bg))
    .block(pane("foundry-cp", true, p));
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
        View::Roles => {
            if app.roles.is_empty() {
                "Press r to load the role catalog."
            } else {
                app.roles.as_str()
            }
        }
        _ => {
            if app.stream.is_empty() {
                "No events yet."
            } else {
                app.stream.as_str()
            }
        }
    };
    f.render_widget(
        Paragraph::new(left_body)
            .wrap(Wrap { trim: false })
            .style(Style::default().fg(p.fg).bg(p.bg))
            .block(pane(left_title, app.view != View::Fleet, p)),
        lower[0],
    );
    let report_body = if app.report.is_empty() {
        "No report yet."
    } else {
        app.report.as_str()
    };
    f.render_widget(
        Paragraph::new(report_body)
            .wrap(Wrap { trim: false })
            .style(Style::default().fg(p.fg).bg(p.bg))
            .block(pane("REPORT.MD", false, p)),
        lower[1],
    );

    let footer = Paragraph::new(
        " j/k select | m mode | d dispatch | s start/stop | c collect | r roles | t tasker | y qa | p promote | ? help | q quit ",
    )
    .style(Style::default().fg(p.accent).bg(p.bg));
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
                .style(Style::default().fg(p.fg).bg(p.bg))
                .block(pane(title, true, p)),
            popup_area,
        );
    }

    if app.help_open {
        let popup_area = centered(area, 80, 70);
        f.render_widget(Clear, popup_area);
        f.render_widget(
            Paragraph::new(help_text())
                .wrap(Wrap { trim: false })
                .style(Style::default().fg(p.fg).bg(p.bg))
                .block(pane("HELP  ·  Esc or ? to close", true, p)),
            popup_area,
        );
    }
}

fn draw_fleet(f: &mut ratatui::Frame, app: &mut App, area: Rect) {
    let p = app.palette;
    let header = Row::new(["NAME", "ROLE", "MODE", "VM", "STATUS"])
        .style(Style::default().fg(p.accent).bg(p.bg));
    let rows: Vec<Row> = if app.runners.is_empty() {
        let msg = app.load_error.clone().unwrap_or_else(|| {
            "No runners loaded. Check inventory and API errors in the header.".into()
        });
        vec![Row::new(vec![
            Cell::from(msg).style(Style::default().fg(p.amber).bg(p.bg)),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
            Cell::from(""),
        ])]
    } else {
        app.runners
            .iter()
            .map(|r| {
                let name = r.get("name").and_then(Value::as_str).unwrap_or("-");
                let role = r.get("role").and_then(Value::as_str).unwrap_or("-");
                let mode = r
                    .pointer("/live/mode")
                    .and_then(Value::as_str)
                    .unwrap_or("n/a");
                let vm = r
                    .pointer("/vm/state")
                    .and_then(Value::as_str)
                    .unwrap_or("-");
                let reachable = r
                    .pointer("/live/reachable")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let status = if reachable { "active" } else { "inactive" };
                let status_style = if reachable {
                    Style::default().fg(p.accent).bg(p.bg)
                } else {
                    Style::default().fg(p.muted).bg(p.bg)
                };
                let mode_style = match mode {
                    "bot" => Style::default().fg(p.accent).bg(p.bg),
                    "assist" => Style::default().fg(p.amber).bg(p.bg),
                    _ => Style::default().fg(p.fg).bg(p.bg),
                };
                Row::new(vec![
                    Cell::from(name.to_string()).style(Style::default().fg(p.accent).bg(p.bg)),
                    Cell::from(format!("[{}]", role.to_uppercase()))
                        .style(Style::default().fg(p.fg).bg(p.bg)),
                    Cell::from(mode.to_string()).style(mode_style),
                    Cell::from(vm.to_string()).style(Style::default().fg(p.fg).bg(p.bg)),
                    Cell::from(status.to_string()).style(status_style),
                ])
                .style(Style::default().fg(p.fg).bg(p.bg))
            })
            .collect()
    };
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
    .style(Style::default().fg(p.fg).bg(p.bg))
    .block(pane("RUNNER FLEET", app.view == View::Fleet, p))
    .row_highlight_style(
        Style::default()
            .fg(p.highlight_fg)
            .bg(p.accent)
            .add_modifier(Modifier::BOLD),
    )
    .highlight_symbol("▶ ");
    f.render_stateful_widget(table, area, &mut app.table);
}

fn pane(title: &str, active: bool, p: Palette) -> Block<'_> {
    let border = if active { p.accent } else { p.border_idle };
    let title_color = if active { p.accent } else { p.accent_dim };
    Block::default()
        .title(Span::styled(
            format!(" {title} "),
            Style::default()
                .fg(title_color)
                .bg(p.bg)
                .add_modifier(Modifier::BOLD),
        ))
        .borders(Borders::ALL)
        .border_style(Style::default().fg(border).bg(p.bg))
        .style(Style::default().bg(p.bg).fg(p.fg))
}

fn help_text() -> &'static str {
    "\
Operator workflow
  1. Confirm engagement, inventory, and runner reachability.
  2. Start local QEMU runners if needed, then set human / assist / bot mode.
  3. Dispatch a scoped task, or plan with Tasker.
  4. Watch parsed events and the live report.
  5. Collect L2 artifacts, run QA, then promote an approved L3 deliverable.

Keys
  j/k or arrows   select runner
  Tab / h / l     cycle Fleet, Tasker, QA, Roles
  m               cycle selected runner mode
  d               dispatch a scoped task
  s               start or stop a local QEMU VM
  c               collect runner artifacts
  r               role catalog
  t               Tasker objective
  y               QA review
  p               promote L3 after approval
  ?               this help
  q               quit

Panes stay readable when unfocused. Focus is the brighter green border.
If the header shows an API error, fix inventory/roles paths or FOUNDRY_ROOT
and keep foundry-cp serve running."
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

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::backend::TestBackend;
    use ratatui::buffer::Buffer;

    fn render(app: &mut App, w: u16, h: u16) -> Buffer {
        let backend = TestBackend::new(w, h);
        let mut terminal = Terminal::new(backend).unwrap();
        terminal.draw(|f| draw(f, app)).unwrap();
        terminal.backend().buffer().clone()
    }

    fn assert_black_canvas(buf: &Buffer) {
        let area = buf.area;
        let p = Palette::foundry_dark();
        let mut checked = 0usize;
        let mut black = 0usize;
        for y in 0..area.height {
            for x in 0..area.width {
                let cell = &buf[(x, y)];
                assert!(
                    cell.bg == p.bg || cell.bg == p.accent,
                    "cell ({x},{y}) bg {:?} symbol {:?}",
                    cell.bg,
                    cell.symbol()
                );
                if cell.bg == p.bg {
                    black += 1;
                    if !cell.symbol().trim().is_empty() {
                        assert!(
                            Palette::contrast_ratio(cell.fg, cell.bg) >= 3.0,
                            "low contrast at ({x},{y}) fg {:?} symbol {:?}",
                            cell.fg,
                            cell.symbol()
                        );
                    }
                } else {
                    assert_eq!(cell.fg, p.highlight_fg);
                }
                checked += 1;
            }
        }
        assert!(checked > 0);
        assert!(black * 2 > checked, "most of the canvas should stay black");
    }

    fn find_symbol(buf: &Buffer, needle: &str) -> Option<(u16, u16)> {
        let area = buf.area;
        for y in 0..area.height {
            let mut row = String::new();
            for x in 0..area.width {
                row.push_str(buf[(x, y)].symbol());
            }
            if let Some(idx) = row.find(needle) {
                let x = row[..idx].chars().count() as u16;
                return Some((x, y));
            }
        }
        None
    }

    #[test]
    fn renders_black_background_in_every_pane() {
        let mut app = App::new("http://127.0.0.1:8787".into());
        app.status = "2 runners".into();
        app.runners = vec![json!({
            "name": "hk-99-test",
            "role": "red",
            "live": {"mode": "bot", "reachable": false},
            "vm": {"state": "stopped"}
        })];
        app.stream = "no events".into();
        app.report = "report body".into();
        let buf = render(&mut app, 120, 36);
        assert_black_canvas(&buf);
        let p = Palette::foundry_dark();
        if let Some((x, y)) = find_symbol(&buf, "REPORT.MD") {
            let cell = &buf[(x, y)];
            assert_eq!(cell.bg, p.bg);
            assert!(
                Palette::contrast_ratio(cell.fg, cell.bg) >= 4.5,
                "inactive title contrast too low: {:?}",
                cell.fg
            );
        } else {
            panic!("REPORT.MD title missing");
        }
        if let Some((x, y)) = find_symbol(&buf, "help") {
            let cell = &buf[(x, y)];
            assert_eq!(cell.bg, p.bg);
            assert!(Palette::contrast_ratio(cell.fg, cell.bg) >= 4.5);
        }
    }

    #[test]
    fn help_overlay_and_popup_keep_black_high_contrast() {
        let mut app = App::new("http://127.0.0.1:8787".into());
        app.help_open = true;
        let buf = render(&mut app, 120, 36);
        assert_black_canvas(&buf);
        assert!(find_symbol(&buf, "Operator workflow").is_some());

        app.help_open = false;
        app.popup = Some(Popup::Dispatch {
            task: "map in-scope hosts".into(),
        });
        let buf = render(&mut app, 120, 36);
        assert_black_canvas(&buf);
        assert!(find_symbol(&buf, "DISPATCH").is_some());
    }

    #[test]
    fn decode_error_body_surfaces_api_message() {
        let v = json!({"error":"cannot read inventory /missing: No such file or directory"});
        assert_eq!(
            api_error_message(&v).as_deref(),
            Some("cannot read inventory /missing: No such file or directory")
        );
        assert!(v.as_array().is_none());
    }
}
