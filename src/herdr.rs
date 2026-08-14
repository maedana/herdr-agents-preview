use std::process::Command;

use serde::Deserialize;

use crate::state::AgentStatus;

#[derive(Deserialize)]
struct CliResponse {
    result: ResultPayload,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ResultPayload {
    AgentList { agents: Vec<RawAgentInfo> },
}

#[derive(Deserialize)]
struct RawAgentInfo {
    terminal_id: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    agent: Option<String>,
    #[serde(default)]
    agent_status: String,
    #[serde(default)]
    cwd: Option<String>,
    pane_id: String,
    #[serde(default)]
    focused: bool,
    #[serde(default)]
    revision: u64,
    #[serde(default)]
    terminal_title_stripped: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AgentInfo {
    pub terminal_id: String,
    pub pane_id: String,
    pub display_name: String,
    pub status: AgentStatus,
    pub cwd: Option<String>,
    pub focused: bool,
    pub revision: u64,
    pub terminal_title_stripped: Option<String>,
}

fn parse_status(s: &str) -> AgentStatus {
    match s {
        "idle" => AgentStatus::Idle,
        "working" => AgentStatus::Working,
        "blocked" => AgentStatus::Blocked,
        "done" => AgentStatus::Done,
        _ => AgentStatus::Unknown,
    }
}

pub fn parse_agent_list(json: &str) -> Result<Vec<AgentInfo>, String> {
    let resp: CliResponse = serde_json::from_str(json).map_err(|e| e.to_string())?;
    match resp.result {
        ResultPayload::AgentList { agents } => Ok(agents
            .into_iter()
            .map(|a| {
                let display_name = a
                    .name
                    .or(a.agent.clone())
                    .unwrap_or_else(|| a.terminal_id.clone());
                AgentInfo {
                    terminal_id: a.terminal_id,
                    pane_id: a.pane_id,
                    display_name,
                    status: parse_status(&a.agent_status),
                    cwd: a.cwd,
                    focused: a.focused,
                    revision: a.revision,
                    terminal_title_stripped: a.terminal_title_stripped,
                }
            })
            .collect()),
    }
}

pub fn herdr_bin() -> String {
    std::env::var("HERDR_BIN_PATH").unwrap_or_else(|_| "herdr".into())
}

pub fn fetch_agents(herdr: &str) -> Option<Vec<AgentInfo>> {
    let output = Command::new(herdr).args(["agent", "list"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let json = String::from_utf8_lossy(&output.stdout);
    parse_agent_list(&json).ok()
}

/// Read a pane's recent output. `lines` selects how far back to reach; herdr
/// defaults to 80 rows, which is far less than its scrollback holds.
pub fn fetch_pane_content(herdr: &str, pane_id: &str, lines: u32) -> Option<String> {
    let lines = lines.to_string();
    let output = Command::new(herdr)
        .args([
            "pane", "read", pane_id, "--lines", &lines, "--format", "ansi", "--raw",
        ])
        .output()
        .ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        None
    }
}

/// Focus an agent by its pane id. `agent focus` resolves a pane id or an agent
/// name, but not a terminal id, and the output is captured so the JSON reply
/// never lands on our TUI screen.
pub fn focus_agent(herdr: &str, pane_id: &str) {
    let _ = Command::new(herdr)
        .args(["agent", "focus", pane_id])
        .output();
}

pub fn git_branch(cwd: &str) -> Option<String> {
    let output = Command::new("git")
        .args(["-C", cwd, "rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()?;
    if output.status.success() {
        Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
    } else {
        None
    }
}

pub fn project_name(cwd: &str) -> String {
    std::path::Path::new(cwd)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("?")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_agent_list_basic() {
        let json = r#"{
            "id": "cli:agent:list",
            "result": {
                "type": "agent_list",
                "agents": [
                    {
                        "terminal_id": "term_1",
                        "name": "my-agent",
                        "agent": "claude",
                        "agent_status": "working",
                        "cwd": "/home/user/herdr",
                        "pane_id": "w1:p1",
                        "focused": true,
                        "revision": 42,
                        "terminal_title_stripped": "Fix bug"
                    },
                    {
                        "terminal_id": "term_2",
                        "agent_status": "idle",
                        "pane_id": "w2:p1",
                        "revision": 10
                    }
                ]
            }
        }"#;

        let agents = parse_agent_list(json).unwrap();
        assert_eq!(agents.len(), 2);

        assert_eq!(agents[0].terminal_id, "term_1");
        assert_eq!(agents[0].display_name, "my-agent");
        assert_eq!(agents[0].status, AgentStatus::Working);
        assert_eq!(agents[0].cwd.as_deref(), Some("/home/user/herdr"));
        assert_eq!(agents[0].pane_id, "w1:p1");
        assert!(agents[0].focused);
        assert_eq!(agents[0].revision, 42);
        assert_eq!(
            agents[0].terminal_title_stripped.as_deref(),
            Some("Fix bug")
        );

        assert_eq!(agents[1].terminal_id, "term_2");
        assert_eq!(agents[1].display_name, "term_2");
        assert_eq!(agents[1].status, AgentStatus::Idle);
        assert!(agents[1].cwd.is_none());
        assert!(!agents[1].focused);
    }

    #[test]
    fn parse_agent_list_falls_back_to_agent_then_terminal_id() {
        let json = r#"{
            "id": "x",
            "result": {
                "type": "agent_list",
                "agents": [
                    {
                        "terminal_id": "term_1",
                        "agent": "codex",
                        "agent_status": "idle",
                        "pane_id": "w1:p1"
                    }
                ]
            }
        }"#;

        let agents = parse_agent_list(json).unwrap();
        assert_eq!(agents[0].display_name, "codex");
    }

    #[test]
    fn parse_status_variants() {
        assert_eq!(parse_status("idle"), AgentStatus::Idle);
        assert_eq!(parse_status("working"), AgentStatus::Working);
        assert_eq!(parse_status("blocked"), AgentStatus::Blocked);
        assert_eq!(parse_status("done"), AgentStatus::Done);
        assert_eq!(parse_status("something_else"), AgentStatus::Unknown);
    }

    #[test]
    fn parse_agent_list_invalid_json() {
        assert!(parse_agent_list("not json").is_err());
    }

    #[test]
    fn project_name_extracts_basename() {
        assert_eq!(project_name("/home/user/herdr"), "herdr");
        assert_eq!(project_name("/home/user/ga-pms"), "ga-pms");
        assert_eq!(project_name("/"), "?");
    }
}
