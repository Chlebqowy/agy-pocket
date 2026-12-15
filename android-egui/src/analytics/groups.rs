//! Categories, Subagents and Over time: the breakdowns that need to know which agent made a call.
//! Classification happens on the bridge (`bridge/telemetry.mjs`, ported from Acrux's
//! `src/telemetry`); this file only groups what the reply carries. Replies from an older bridge
//! have no agents, and these views then say so instead of showing zeros.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::Deserialize;

use super::{GroupRow, Provider, TelemetryCall, Totals, UsageAnalytics, format_date};
use crate::usage::format_tokens;

/// One agent of the reply's optional `agents` table: a main thread or a subagent.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub(crate) struct AgentInfo {
    pub id: String,
    pub sub: bool,
    #[serde(rename = "type")]
    pub kind: String,
    pub description: String,
    pub category: String,
    /// "tag", "keyword", "agent type" or "main thread".
    pub category_source: String,
    pub depth: u32,
}

/// What a call is attributed to. Direct API chats have no transcript agents: each is a main thread.
struct AgentView<'a> {
    id: &'a str,
    sub: bool,
    kind: &'a str,
    description: &'a str,
    category: &'a str,
    source: &'a str,
    depth: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Group {
    #[default]
    Category,
    Provider,
    AgentType,
    Model,
    Project,
    Chat,
    Agent,
}

impl Group {
    pub const LIST: [Self; 7] = [Self::Category, Self::Provider, Self::AgentType, Self::Model, Self::Project, Self::Chat, Self::Agent];

    pub fn label(self) -> &'static str {
        match self {
            Self::Category => "Category",
            Self::Provider => "Provider",
            Self::AgentType => "Agent type",
            Self::Model => "Model",
            Self::Project => "Project",
            Self::Chat => "Chat",
            Self::Agent => "Agent",
        }
    }

    fn needs_agents(self) -> bool {
        matches!(self, Self::Category | Self::AgentType | Self::Agent)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Period {
    Hour,
    #[default]
    Day,
    Week,
}

impl Period {
    pub const OPTIONS: [(Self, &'static str); 3] = [(Self::Hour, "Hour"), (Self::Day, "Day"), (Self::Week, "Week")];

    /// Start of the UTC hour, day or Monday-based week holding `seconds`.
    fn start(self, seconds: i64) -> i64 {
        match self {
            Self::Hour => seconds.div_euclid(3600) * 3600,
            Self::Day => seconds.div_euclid(86_400) * 86_400,
            Self::Week => (seconds + 3 * 86_400).div_euclid(7 * 86_400) * (7 * 86_400) - 3 * 86_400,
        }
    }

    fn label(self, start: i64) -> String {
        match self {
            Self::Hour => format!("{} {:02}:00", format_date(start), start.rem_euclid(86_400) / 3600),
            Self::Day => format_date(start),
            Self::Week => format!("Week of {}", format_date(start)),
        }
    }
}

const BRIDGE_TOO_OLD: &str = "This view needs a newer bridge: the connected one does not report which agent made each call. Update the bridge on the host device, then refresh.";

/// One subagent with the usage that passed the filters.
struct SubagentRow<'a> {
    agent: AgentView<'a>,
    provider: Provider,
    chat: String,
    project: &'a str,
    models: BTreeSet<&'a str>,
    first: i64,
    last: i64,
    total: Totals,
}

fn chat_label(call: &TelemetryCall) -> String {
    let short: String = call.session_id.chars().take(8).collect();
    if call.title.is_empty() { format!("({short})") } else { format!("{} ({short})", call.title) }
}

fn project_name(call: &TelemetryCall) -> &str {
    if call.project.is_empty() { "Unknown project" } else { &call.project }
}

impl UsageAnalytics {
    fn agent_of<'a>(&'a self, call: &'a TelemetryCall) -> Option<AgentView<'a>> {
        if let Some(info) = call.agent.and_then(|i| self.agents.get(i as usize)) {
            return Some(AgentView {
                id: &info.id,
                sub: info.sub,
                kind: &info.kind,
                description: &info.description,
                category: &info.category,
                source: &info.category_source,
                depth: info.depth,
            });
        }
        (call.provider == Provider::DirectApi).then_some(AgentView {
            id: &call.session_id,
            sub: false,
            kind: "main",
            description: "",
            category: "main thread",
            source: "main thread",
            depth: 0,
        })
    }

    /// Whether every call says which agent made it (Direct API calls always do).
    fn agents_known(&self, calls: &[&TelemetryCall]) -> bool {
        calls.iter().all(|call| self.agent_of(call).is_some())
    }

    fn group_key(&self, group: Group, call: &TelemetryCall) -> String {
        let agent = self.agent_of(call);
        match group {
            Group::Category => agent.map_or_else(String::new, |a| a.category.to_owned()),
            Group::Provider => call.provider.label().into(),
            Group::AgentType => agent.map_or_else(String::new, |a| a.kind.to_owned()),
            Group::Model => call.model.clone(),
            Group::Project => project_name(call).to_owned(),
            Group::Chat => chat_label(call),
            Group::Agent => agent.map_or_else(String::new, |a| a.id.to_owned()),
        }
    }

    /// Categories: the filtered calls grouped by one key, then optionally by a second.
    pub(super) fn category_rows(&self, calls: &[&TelemetryCall]) -> Result<Vec<GroupRow>, &'static str> {
        let (group, split) = (self.group, self.split.filter(|split| *split != self.group));
        if (group.needs_agents() || split.is_some_and(Group::needs_agents)) && !self.agents_known(calls) {
            return Err(BRIDGE_TOO_OLD);
        }
        let mut rows = BTreeMap::<(String, Option<String>), Totals>::new();
        for call in calls {
            rows.entry((self.group_key(group, call), split.map(|split| self.group_key(split, call)))).or_default().add(call);
        }
        let mut rows: Vec<_> = rows
            .into_iter()
            .map(|((group, split), total)| GroupRow {
                label: split.map_or_else(|| group.clone(), |split| format!("{group} · {split}")),
                detail: String::new(),
                total,
            })
            .collect();
        rows.sort_by(|a, b| b.total.total_tokens().cmp(&a.total.total_tokens()).then_with(|| b.total.total_cost().total_cmp(&a.total.total_cost())));
        Ok(rows)
    }

    fn subagent_rows<'a>(&'a self, calls: &[&'a TelemetryCall]) -> Result<Vec<SubagentRow<'a>>, &'static str> {
        if !self.agents_known(calls) {
            return Err(BRIDGE_TOO_OLD);
        }
        // One row per subagent entry of the table (calls name it by index).
        let mut rows = BTreeMap::<u32, SubagentRow>::new();
        for call in calls {
            let (Some(index), Some(agent)) = (call.agent, self.agent_of(call)) else { continue };
            if !agent.sub {
                continue;
            }
            let row = rows.entry(index).or_insert_with(|| SubagentRow {
                agent,
                provider: call.provider,
                chat: chat_label(call),
                project: &call.project,
                models: BTreeSet::new(),
                first: call.timestamp,
                last: call.timestamp,
                total: Totals::default(),
            });
            row.total.add(call);
            row.first = row.first.min(call.timestamp);
            row.last = row.last.max(call.timestamp);
            row.models.insert(&call.model);
        }
        let mut rows: Vec<_> = rows.into_values().collect();
        rows.sort_by(|a, b| b.total.total_cost().total_cmp(&a.total.total_cost()).then_with(|| b.total.total_tokens().cmp(&a.total.total_tokens())));
        Ok(rows)
    }

    /// Subagents: one card per subagent, most expensive first.
    pub(super) fn subagent_cards(&self, calls: &[&TelemetryCall]) -> Result<Vec<GroupRow>, &'static str> {
        Ok(self
            .subagent_rows(calls)?
            .into_iter()
            .map(|row| {
                let models: Vec<_> = row.models.iter().copied().collect();
                GroupRow {
                    label: if row.agent.description.is_empty() { row.agent.id.to_owned() } else { row.agent.description.to_owned() },
                    detail: format!(
                        "{} ({}) · depth {} · {}\n{} · {}\nChat: {}\nModels: {} · active {} s",
                        row.agent.category,
                        row.agent.source,
                        row.agent.depth,
                        row.agent.kind,
                        row.provider.label(),
                        if row.project.is_empty() { "Unknown project" } else { row.project },
                        row.chat,
                        models.join(", "),
                        row.last - row.first,
                    ),
                    total: row.total,
                }
            })
            .collect())
    }

    /// The Subagents view as CSV (Acrux's columns), or `None` when it has no rows to export.
    pub(crate) fn subagent_csv(&self, direct: &[TelemetryCall]) -> Option<String> {
        let calls = self.selected(direct).ok()?;
        let rows = self.subagent_rows(&calls).ok()?;
        if rows.is_empty() {
            return None;
        }
        let mut csv = String::from(
            "provider,category,description,model,chat,project,tokens,records,duration_seconds,estimated_usd,unpriced_records\r\n",
        );
        for row in rows {
            let models: Vec<_> = row.models.iter().copied().collect();
            let cost = if row.total.unpriced_calls == row.total.calls { String::new() } else { format!("{:.6}", row.total.total_cost()) };
            let _ = write!(
                csv,
                "{},{},{},{},{},{},{},{},{},{},{}\r\n",
                csv_cell(row.provider.label()),
                csv_cell(row.agent.category),
                csv_cell(row.agent.description),
                csv_cell(&models.join(", ")),
                csv_cell(&row.chat),
                csv_cell(row.project),
                row.total.total_tokens(),
                row.total.calls,
                row.last - row.first,
                cost,
                row.total.unpriced_calls,
            );
        }
        Some(csv)
    }

    /// Over time: UTC hours, days or Monday-based weeks, newest first, each with its categories
    /// when the bridge reports them.
    pub(super) fn timeline_rows(&self, calls: &[&TelemetryCall]) -> Vec<GroupRow> {
        let with_categories = self.agents_known(calls);
        let mut buckets = BTreeMap::<i64, (Totals, BTreeMap<&str, Totals>)>::new();
        for call in calls {
            let (total, categories) = buckets.entry(self.period.start(call.timestamp)).or_default();
            total.add(call);
            if let Some(agent) = with_categories.then(|| self.agent_of(call)).flatten() {
                categories.entry(agent.category).or_default().add(call);
            }
        }
        buckets
            .into_iter()
            .rev()
            .map(|(start, (total, categories))| GroupRow {
                label: self.period.label(start),
                detail: categories
                    .into_iter()
                    .map(|(category, total)| format!("{category}: {} tokens · {}", format_tokens(total.total_tokens()), total.money()))
                    .collect::<Vec<_>>()
                    .join("\n"),
                total,
            })
            .collect()
    }
}

/// A quoted CSV cell. Text that starts like a spreadsheet formula gets a leading `'`.
fn csv_cell(text: &str) -> String {
    let prefix = if text.trim_start_matches(' ').starts_with(['=', '+', '-', '@', '\r', '\n', '\t']) { "'" } else { "" };
    format!("\"{prefix}{}\"", text.replace('"', "\"\""))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(timestamp: i64, agent: Option<u32>, input: u64) -> TelemetryCall {
        TelemetryCall { timestamp, provider: Provider::Claude, model: "claude-sonnet-5-5".into(), input_tokens: input, agent, session_id: "abcdef123456".into(), title: "Fix \"x\"".into(), ..Default::default() }
    }

    fn agents() -> Vec<AgentInfo> {
        let agent = |id: &str, sub, description: &str, category: &str| AgentInfo {
            id: id.into(),
            sub,
            kind: if sub { "Explore".into() } else { "main".into() },
            description: description.into(),
            category: category.into(),
            category_source: if sub { "tag".into() } else { "main thread".into() },
            depth: u32::from(sub),
        };
        vec![agent("s1", false, "", "main thread"), agent("a1", true, "=Review: code", "review")]
    }

    #[test]
    fn weeks_start_on_monday_and_hours_are_labelled() {
        // 2026-12-13 is a Sunday: its week began on Monday 2026-12-07.
        assert_eq!(format_date(Period::Week.start(1_797_170_400)), "2026-12-07");
        assert_eq!(Period::Hour.label(Period::Hour.start(1_797_170_400)), "2026-12-13 14:00");
        assert_eq!(Period::Day.label(Period::Day.start(1_797_170_400)), "2026-12-13");
    }

    #[test]
    fn categories_subagents_and_csv_follow_acrux() {
        let mut analytics = UsageAnalytics { agents: agents(), now: 1_797_170_400, ..Default::default() };
        analytics.calls = vec![call(100, Some(0), 10), call(200, Some(1), 20), call(260, Some(1), 5)];
        let calls: Vec<_> = analytics.calls.iter().collect();
        let rows = analytics.category_rows(&calls).unwrap();
        assert_eq!(rows[0].label, "review");
        assert_eq!(rows[0].total.total_tokens(), 25);
        analytics.split = Some(Group::Model);
        assert_eq!(analytics.category_rows(&calls).unwrap()[0].label, "review · claude-sonnet-5-5");
        let csv = analytics.subagent_csv(&[]).unwrap();
        let lines: Vec<_> = csv.split("\r\n").collect();
        assert_eq!(lines[0], "provider,category,description,model,chat,project,tokens,records,duration_seconds,estimated_usd,unpriced_records");
        assert_eq!(lines[1], "\"Claude Code\",\"review\",\"'=Review: code\",\"claude-sonnet-5-5\",\"Fix \"\"x\"\" (abcdef12)\",\"\",25,2,60,0.000050,0");
    }

    #[test]
    fn old_bridge_replies_report_unavailable_instead_of_zeros() {
        let mut analytics = UsageAnalytics { calls: vec![call(1, None, 10)], ..Default::default() };
        let calls: Vec<_> = analytics.calls.iter().collect();
        assert!(analytics.category_rows(&calls).is_err());
        assert!(analytics.subagent_cards(&calls).is_err());
        assert!(analytics.subagent_csv(&[]).is_none());
        analytics.group = Group::Model;
        assert!(analytics.category_rows(&calls).is_ok());
        assert_eq!(analytics.timeline_rows(&calls)[0].detail, "");
    }
}
