use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ParsedEvent {
    pub seq: u64,
    pub kind: String,
    pub timestamp: Option<i64>,
    pub session_id: Option<String>,
    pub summary: String,
    pub tool: Option<String>,
    pub tool_status: Option<String>,
    pub tool_input: Option<Value>,
    pub tool_output: Option<String>,
    pub text: Option<String>,
    pub tokens_input: Option<u64>,
    pub tokens_output: Option<u64>,
    pub tokens_reasoning: Option<u64>,
    pub finish_reason: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EventStats {
    pub events: u64,
    pub tool_calls: u64,
    pub text_chunks: u64,
    pub tokens_input: u64,
    pub tokens_output: u64,
    pub tokens_reasoning: u64,
    pub errors: u64,
}

pub fn parse_jsonl(text: &str) -> Vec<ParsedEvent> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        out.push(parse_line(i as u64 + 1, line));
    }
    out
}

pub fn parse_line(seq: u64, line: &str) -> ParsedEvent {
    match serde_json::from_str::<Value>(line) {
        Ok(v) => parse_value(seq, &v),
        Err(e) => ParsedEvent {
            seq,
            kind: "parse_error".into(),
            timestamp: None,
            session_id: None,
            summary: format!("unparsed JSONL line: {e}"),
            tool: None,
            tool_status: None,
            tool_input: None,
            tool_output: None,
            text: Some(line.to_string()),
            tokens_input: None,
            tokens_output: None,
            tokens_reasoning: None,
            finish_reason: None,
            error: Some(e.to_string()),
        },
    }
}

pub fn parse_value(seq: u64, v: &Value) -> ParsedEvent {
    let kind = v
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or("unknown")
        .to_string();
    let timestamp = v.get("timestamp").and_then(Value::as_i64);
    let session_id = v
        .get("sessionID")
        .or_else(|| v.get("session_id"))
        .and_then(Value::as_str)
        .map(str::to_string);
    let part = v.get("part").cloned().unwrap_or(Value::Null);

    let mut ev = ParsedEvent {
        seq,
        kind: kind.clone(),
        timestamp,
        session_id,
        summary: String::new(),
        tool: None,
        tool_status: None,
        tool_input: None,
        tool_output: None,
        text: None,
        tokens_input: None,
        tokens_output: None,
        tokens_reasoning: None,
        finish_reason: None,
        error: None,
    };

    match kind.as_str() {
        "step_start" => {
            ev.summary = "step start".into();
        }
        "step_finish" => {
            let tokens = part.get("tokens").cloned().unwrap_or(Value::Null);
            ev.tokens_input = tokens.get("input").and_then(Value::as_u64);
            ev.tokens_output = tokens.get("output").and_then(Value::as_u64);
            ev.tokens_reasoning = tokens.get("reasoning").and_then(Value::as_u64);
            ev.finish_reason = part
                .get("reason")
                .and_then(Value::as_str)
                .map(str::to_string);
            ev.summary = format!(
                "step finish reason={} tokens in={} out={} reasoning={}",
                ev.finish_reason.as_deref().unwrap_or("-"),
                ev.tokens_input.unwrap_or(0),
                ev.tokens_output.unwrap_or(0),
                ev.tokens_reasoning.unwrap_or(0)
            );
        }
        "text" => {
            let text = part
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            ev.summary = truncate(&text, 160);
            ev.text = Some(text);
        }
        "reasoning" => {
            let text = part
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            ev.summary = format!("reasoning: {}", truncate(&text, 140));
            ev.text = Some(text);
        }
        "tool_use" | "tool_call" | "tool" => {
            ev.kind = "tool_use".into();
            let tool = part
                .get("tool")
                .or_else(|| v.get("tool"))
                .and_then(Value::as_str)
                .unwrap_or("tool")
                .to_string();
            let state = part.get("state").cloned().unwrap_or(Value::Null);
            let status = state
                .get("status")
                .and_then(Value::as_str)
                .unwrap_or("completed")
                .to_string();
            let input = state.get("input").cloned();
            let output = state
                .get("output")
                .and_then(Value::as_str)
                .map(str::to_string)
                .or_else(|| {
                    state
                        .get("error")
                        .and_then(Value::as_str)
                        .map(str::to_string)
                });
            let title = state
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string();
            ev.summary = if title.is_empty() {
                format!("tool {tool} ({status})")
            } else {
                format!("tool {tool}: {title} ({status})")
            };
            ev.tool = Some(tool);
            ev.tool_status = Some(status);
            ev.tool_input = input;
            ev.tool_output = output;
        }
        "error" => {
            let msg = v
                .pointer("/error/data/message")
                .and_then(Value::as_str)
                .or_else(|| v.pointer("/error/name").and_then(Value::as_str))
                .or_else(|| v.get("message").and_then(Value::as_str))
                .unwrap_or("error")
                .to_string();
            ev.summary = format!("error: {msg}");
            ev.error = Some(msg);
        }
        other => {
            ev.summary = format!("{other} event");
        }
    }
    ev
}

pub fn stats(events: &[ParsedEvent]) -> EventStats {
    let mut s = EventStats {
        events: events.len() as u64,
        ..EventStats::default()
    };
    for ev in events {
        match ev.kind.as_str() {
            "tool_use" => s.tool_calls += 1,
            "text" => s.text_chunks += 1,
            "error" | "parse_error" => s.errors += 1,
            "step_finish" => {
                s.tokens_input += ev.tokens_input.unwrap_or(0);
                s.tokens_output += ev.tokens_output.unwrap_or(0);
                s.tokens_reasoning += ev.tokens_reasoning.unwrap_or(0);
            }
            _ => {}
        }
    }
    s
}

pub fn report_from_events(events: &[ParsedEvent]) -> String {
    let mut chunks = Vec::new();
    for ev in events {
        if ev.kind == "text" {
            if let Some(text) = &ev.text {
                if !text.trim().is_empty() {
                    chunks.push(text.clone());
                }
            }
        }
    }
    chunks.join("\n\n")
}

fn truncate(s: &str, max: usize) -> String {
    let flat: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        let cut: String = flat.chars().take(max.saturating_sub(1)).collect();
        format!("{cut}…")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"
{"type":"step_start","timestamp":1767036059338,"sessionID":"ses_494719016ffe85dkDMj0FPRbHK","part":{"id":"prt_b6b8e7ec7001qAZUB7eTENxPpI","sessionID":"ses_494719016ffe85dkDMj0FPRbHK","messageID":"msg_b6b8e702b0012XuEC4bGe0XhKa","type":"step-start","snapshot":"71db24a798b347669c0ebadb2dfad238f991753d"}}
{"type":"tool_use","timestamp":1767036061199,"sessionID":"ses_494719016ffe85dkDMj0FPRbHK","part":{"id":"prt_b6b8e85bb001CzBoN2dDlEZJnP","sessionID":"ses_494719016ffe85dkDMj0FPRbHK","messageID":"msg_b6b8e702b0012XuEC4bGe0XhKa","type":"tool","callID":"r9bQWsNLvOrJGIOz","tool":"bash","state":{"status":"completed","input":{"command":"echo hello","description":"Print hello to stdout"},"output":"hello\n","title":"Print hello to stdout","metadata":{"output":"hello\n","exit":0,"description":"Print hello to stdout"},"time":{"start":1767036061123,"end":1767036061173}}}}
{"type":"text","timestamp":1767036064268,"sessionID":"ses_494719016ffe85dkDMj0FPRbHK","part":{"id":"prt_b6b8e8ff2002mxSx9LtvAlf8Ng","sessionID":"ses_494719016ffe85dkDMj0FPRbHK","messageID":"msg_b6b8e8627001yM4qKJCXdC7W1L","type":"text","text":"```\nhello\n```","time":{"start":1767036064265,"end":1767036064265}}}
{"type":"step_finish","timestamp":1767036064273,"sessionID":"ses_494719016ffe85dkDMj0FPRbHK","part":{"id":"prt_b6b8e9209001ojZ4ECN1geZISm","sessionID":"ses_494719016ffe85dkDMj0FPRbHK","messageID":"msg_b6b8e8627001yM4qKJCXdC7W1L","type":"step-finish","reason":"stop","snapshot":"09dd05d11a4ac013136c1df10932efc0ad9116e8","cost":0.001,"tokens":{"input":671,"output":8,"reasoning":0,"cache":{"read":21415,"write":0}}}}
{"type":"error","timestamp":1767036065000,"sessionID":"ses_494719016ffe85dkDMj0FPRbHK","error":{"name":"UnknownError","data":{"message":"model endpoint unavailable"}}}
"#;

    #[test]
    fn parses_real_world_opencode_records() {
        let events = parse_jsonl(SAMPLE);
        assert_eq!(events.len(), 5);
        assert_eq!(events[0].kind, "step_start");
        assert_eq!(events[1].kind, "tool_use");
        assert_eq!(events[1].tool.as_deref(), Some("bash"));
        assert_eq!(events[1].tool_status.as_deref(), Some("completed"));
        assert_eq!(events[2].kind, "text");
        assert!(events[2].text.as_deref().unwrap().contains("hello"));
        assert_eq!(events[3].kind, "step_finish");
        assert_eq!(events[3].tokens_input, Some(671));
        assert_eq!(events[3].tokens_output, Some(8));
        assert_eq!(events[3].finish_reason.as_deref(), Some("stop"));
        assert_eq!(events[4].kind, "error");
        assert_eq!(
            events[4].error.as_deref(),
            Some("model endpoint unavailable")
        );

        let s = stats(&events);
        assert_eq!(s.tool_calls, 1);
        assert_eq!(s.text_chunks, 1);
        assert_eq!(s.tokens_input, 671);
        assert_eq!(s.tokens_output, 8);
        assert_eq!(s.errors, 1);

        let report = report_from_events(&events);
        assert!(report.contains("hello"));
    }
}
