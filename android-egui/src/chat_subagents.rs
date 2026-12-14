//! Sub-agent partitioning, summary metadata, and fold header for chat messages.


use crate::chat_fold::{self, FoldBadge};
use crate::fx::Fx;
use crate::icons::Icon;
use crate::style::Palette;
use egui::Ui;
use naron_proto::{ToolCallItem, ToolStatus, types::Permission};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Maximum number of nested child tool calls shown directly inside a sub-agent card before
/// earlier finished child calls fold behind a compact nested pill.
const DIRECT_CHILD_LIMIT: usize = 3;

/// Builds a parent -> children adjacency list for `calls`, guarding against cycles.
/// Index `calls.len()` holds root indices (calls with no parent in `calls`).
pub fn tool_tree(calls: &[ToolCallItem]) -> Vec<Vec<usize>> {
    let by_id: HashMap<_, _> = calls.iter().enumerate().map(|(i, tool)| (tool.id.as_str(), i)).collect();
    let parents: Vec<_> = calls.iter().map(|tool| tool.parent_id.as_deref().and_then(|id| by_id.get(id).copied())).collect();
    let root = calls.len();
    let mut tree = vec![Vec::new(); root + 1];
    for (index, &parent) in parents.iter().enumerate() {
        let mut next = parent;
        for _ in 0..8 {
            match next {
                Some(i) if i != index => next = parents[i],
                _ => break,
            }
        }
        let parent = if next.is_none() { parent.unwrap_or(root) } else { root };
        tree[parent].push(index);
    }
    tree
}

/// Controls which sub-agents are shown when their section follows the settings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubagentVisibility {
    ActiveOnly,
    #[default]
    ActiveOrIdle,
    Collapsed,
}

/// Use the existing tool statuses for card styling: Pending is Idle, InProgress is Active,
/// and both terminal statuses are Finished (with failures still marked).
fn tool_activity(
    calls: &[ToolCallItem],
    tree: &[Vec<usize>],
    permissions: &[Permission],
    statuses: &mut [ToolStatus],
    index: usize,
) -> (bool, bool) {
    let tool = &calls[index];
    let mut running = false;
    let mut waiting = false;
    for &child in &tree[index] {
        let (child_running, child_waiting) = tool_activity(calls, tree, permissions, statuses, child);
        running |= child_running;
        waiting |= child_waiting;
    }
    let own = if tool.status.is_active() && awaits_approval(tool, permissions) {
        ToolStatus::Pending
    } else {
        tool.status
    };
    if tool.is_sub_agent() {
        statuses[index] = if running {
            ToolStatus::InProgress
        } else if waiting {
            ToolStatus::Pending
        } else {
            own
        };
        (statuses[index] == ToolStatus::InProgress, statuses[index] == ToolStatus::Pending)
    } else {
        (running || own == ToolStatus::InProgress, waiting || own == ToolStatus::Pending)
    }
}

fn awaits_approval(tool: &ToolCallItem, permissions: &[Permission]) -> bool {
    permissions.iter().any(|p| p.tool_call.tool_call_id == tool.id)
}

fn collect_subtree(tree: &[Vec<usize>], index: usize, depth: usize, out: &mut Vec<usize>) {
    if depth > 8 {
        return;
    }
    out.push(index);
    if let Some(children) = tree.get(index) {
        for &child in children {
            collect_subtree(tree, child, depth + 1, out);
        }
    }
}

/// Whether this is a shell command the agent left running in the background: Claude Code's
/// `Bash`/`PowerShell` with `run_in_background` (or moved there later) and its `Monitor`,
/// Kimi's `Shell`, or an agy command that went asynchronous. Kept in step with Acrux.
pub fn is_background_shell(tool: &ToolCallItem) -> bool {
    let title = tool.title.to_ascii_lowercase();
    let shell = tool.kind.as_deref() == Some("execute")
        || matches!(title.as_str(), "bash" | "powershell" | "shell" | "run_command" | "monitor")
        || title.starts_with("shell:");
    if !shell || tool.is_sub_agent() {
        return false;
    }
    if title == "monitor" {
        return true;
    }
    let asked = tool.input.as_deref().is_some_and(|input| {
        input.contains("run_in_background")
            && serde_json::from_str::<serde_json::Value>(input).is_ok_and(|v| v["run_in_background"] == true)
    });
    asked || tool.output.as_deref().is_some_and(launched_in_background)
}

/// Whether a shell call's result is the launch note of a background command. Only its start is
/// checked, so a command that merely prints these words isn't one.
fn launched_in_background(output: &str) -> bool {
    let block = output.starts_with('[').then(|| serde_json::from_str::<serde_json::Value>(output).ok()).flatten();
    let text = block.as_ref().and_then(|v| v[0]["text"].as_str()).unwrap_or(output);
    [
        "Command running in background with ID",
        "Command was manually backgrounded",
        "Tool is running as a background",
        "Background command ID",
    ]
    .iter()
    .any(|note| text.starts_with(note))
}

/// Partition of an assistant message's `tool_calls` into regular tools and sub-agents.
#[derive(Debug, Clone)]
pub struct ToolPartition {
    pub tree: Vec<Vec<usize>>,
    /// Root indices of non-subagent tool calls.
    pub regular_roots: Vec<usize>,
    /// All indices belonging to non-subagent tool subtrees (for accurate tool counts).
    pub regular_all: Vec<usize>,
    /// Root indices of shell commands left running in the background.
    pub background_roots: Vec<usize>,
    statuses: Vec<ToolStatus>,
    /// Root indices of active sub-agents.
    pub active_subagents: Vec<usize>,
    /// Root indices of idle sub-agents.
    pub idle_subagents: Vec<usize>,
    /// Root indices of finished sub-agents.
    pub finished_subagents: Vec<usize>,
}

impl ToolPartition {
    pub fn partition(calls: &[ToolCallItem], permissions: &[Permission]) -> Self {
        let tree = tool_tree(calls);
        let mut regular_roots = Vec::new();
        let mut regular_all = Vec::new();
        let mut background_roots = Vec::new();
        let mut active_subagents = Vec::new();
        let mut idle_subagents = Vec::new();
        let mut finished_subagents = Vec::new();
        let mut statuses: Vec<_> = calls.iter().map(|tool| tool.status).collect();

        for &root in &tree[calls.len()] {
            tool_activity(calls, &tree, permissions, &mut statuses, root);
            if calls[root].is_sub_agent() {
                match statuses[root] {
                    ToolStatus::InProgress => active_subagents.push(root),
                    ToolStatus::Pending => idle_subagents.push(root),
                    ToolStatus::Completed | ToolStatus::Failed => finished_subagents.push(root),
                }
            } else if is_background_shell(&calls[root]) {
                background_roots.push(root);
            } else {
                regular_roots.push(root);
                collect_subtree(&tree, root, 0, &mut regular_all);
            }
        }

        Self { tree, regular_roots, regular_all, background_roots, statuses, active_subagents, idle_subagents, finished_subagents }
    }

    pub fn has_regular_tools(&self) -> bool {
        !self.regular_roots.is_empty()
    }

    pub fn has_subagents(&self) -> bool {
        !self.active_subagents.is_empty() || !self.idle_subagents.is_empty() || !self.finished_subagents.is_empty()
    }

    pub fn status(&self, index: usize) -> ToolStatus {
        self.statuses[index]
    }

    /// Show active cards first, followed by idle and finished cards when allowed.
    pub fn visible_subagents(&self, mode: SubagentVisibility, expanded: bool) -> impl Iterator<Item = usize> + '_ {
        let active = expanded || mode != SubagentVisibility::Collapsed;
        let idle = expanded || mode == SubagentVisibility::ActiveOrIdle;
        self.active_subagents.iter().copied().filter(move |_| active)
            .chain(self.idle_subagents.iter().copied().filter(move |_| idle))
            .chain(self.finished_subagents.iter().copied().filter(move |_| expanded))
    }
}

/// Renders the status counts and lets the user reveal every card that the settings hide.
pub fn show_subagents_fold_header(
    ui: &mut Ui,
    pal: &Palette,
    part: &ToolPartition,
    mode: SubagentVisibility,
    fx_clock: Fx,
) -> bool {
    let active = part.active_subagents.len();
    let idle = part.idle_subagents.len();
    let finished = part.finished_subagents.len();
    let failed = part.finished_subagents.iter().filter(|&&i| part.status(i) == ToolStatus::Failed).count();
    let total = active + idle + finished;
    let label = if total == 1 { "1 sub-agent".to_owned() } else { format!("{total} sub-agents") };
    let tone = pal.agent[1];
    let pulse = (active > 0).then_some((pal.info, fx_clock));
    let tags = [
        (active, "active", pal.info),
        (idle, "idle", pal.text_muted),
        (finished - failed, "finished", pal.text_muted),
        (failed, "failed", pal.danger),
    ];
    let tags: Vec<_> = tags.into_iter().filter(|(count, _, _)| *count > 0)
        .map(|(count, status, color)| (format!("{count} {status}"), color)).collect();
    let badges: Vec<_> = tags.iter().map(|(text, color)| FoldBadge { text, color: *color }).collect();

    if part.visible_subagents(mode, false).count() == total {
        chat_fold::show_status_pill(ui, Icon::Spark, tone, &label, &badges, pulse);
        return false;
    }

    // Remember the manual expansion only for the current visibility setting.
    let id = ui.make_persistent_id("subagents-open");
    let mut expanded = chat_fold::fold_value(ui.ctx(), id, (mode, false)).1;
    if chat_fold::show_fold_pill(ui, expanded, Icon::Spark, tone, &label, &badges, pulse)
        || crate::keyboard::fold_request(ui.ctx(), expanded).is_some_and(|want| want != expanded)
    {
        expanded = !expanded;
        chat_fold::set_fold_value(ui.ctx(), id, (mode, false), (mode, expanded));
    }
    expanded
}

/// Split of a sub-agent's nested child tool calls so long-running sub-agents stay compact on
/// mobile: earlier finished child calls fold behind a compact pill while active calls and the
/// latest call stay directly visible.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubagentChildrenSplit {
    pub earlier_finished: Vec<usize>,
    pub visible_direct: Vec<usize>,
}

pub fn split_subagent_children(calls: &[ToolCallItem], children: &[usize]) -> SubagentChildrenSplit {
    if children.len() <= DIRECT_CHILD_LIMIT {
        return SubagentChildrenSplit {
            earlier_finished: Vec::new(),
            visible_direct: children.to_vec(),
        };
    }
    let last_pos = children.len() - 1;
    let mut earlier_finished = Vec::new();
    let mut visible_direct = Vec::new();
    for (pos, &idx) in children.iter().enumerate() {
        let is_active = calls.get(idx).is_some_and(|c| c.status.is_active());
        if is_active || pos == last_pos {
            visible_direct.push(idx);
        } else {
            earlier_finished.push(idx);
        }
    }
    SubagentChildrenSplit { earlier_finished, visible_direct }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(id: &str, title: &str, kind: Option<&str>, status: ToolStatus, parent_id: Option<&str>) -> ToolCallItem {
        ToolCallItem {
            id: id.into(),
            title: title.into(),
            kind: kind.map(str::to_owned),
            status,
            input: None,
            output: None,
            parent_id: parent_id.map(str::to_owned),
            agent_text: None,
        }
    }

    #[test]
    fn partitions_regular_tools_and_subagents_cleanly() {
        let calls = [
            call("r1", "Read a.rs", Some("read"), ToolStatus::Completed, None),
            call("s1", "Sub-agent (Explore): scan", Some("agent"), ToolStatus::InProgress, None),
            call("s1-c1", "Grep TODO", None, ToolStatus::Completed, Some("s1")),
            call("s2", "Sub-agent (Build): test", Some("agent"), ToolStatus::Completed, None),
            call("s3", "Sub-agent: lint", Some("agent"), ToolStatus::Failed, None),
            call("r2", "Edit b.rs", Some("edit"), ToolStatus::Completed, None),
        ];

        let part = ToolPartition::partition(&calls, &[]);
        assert_eq!(part.regular_roots, [0, 5]);
        assert_eq!(part.regular_all, [0, 5]);
        assert_eq!(part.tree[1], [2]);
        assert_eq!(part.active_subagents, [1]);
        assert!(part.idle_subagents.is_empty());
        assert_eq!(part.finished_subagents, [3, 4]);
    }

    #[test]
    fn visibility_selects_active_idle_or_finished_cards() {
        let calls = [
            call("active", "Sub-agent: work", Some("agent"), ToolStatus::Completed, None),
            call("child", "Run cargo test", None, ToolStatus::InProgress, Some("active")),
            call("idle", "Sub-agent: queued", Some("agent"), ToolStatus::Pending, None),
            call("done", "Sub-agent: finished", Some("agent"), ToolStatus::Completed, None),
        ];
        let part = ToolPartition::partition(&calls, &[]);
        let visible = |mode, expanded| part.visible_subagents(mode, expanded).collect::<Vec<_>>();
        assert_eq!(visible(SubagentVisibility::ActiveOnly, false), [0]);
        assert_eq!(visible(SubagentVisibility::ActiveOrIdle, false), [0, 2]);
        assert!(visible(SubagentVisibility::Collapsed, false).is_empty());
        assert_eq!(visible(SubagentVisibility::Collapsed, true), [0, 2, 3]);
    }

    #[test]
    fn subagent_waits_for_nested_tool_approval_then_resumes() {
        let calls = [
            call("agent", "Sub-agent: work", Some("agent"), ToolStatus::InProgress, None),
            call("child", "Run cargo test", None, ToolStatus::InProgress, Some("agent")),
        ];
        let mut permission = Permission::default();
        permission.tool_call.tool_call_id = "child".into();
        assert_eq!(ToolPartition::partition(&calls, &[permission]).idle_subagents, [0]);
        assert_eq!(ToolPartition::partition(&calls, &[]).active_subagents, [0]);
    }

    #[test]
    fn split_subagent_children_keeps_active_and_latest_visible() {
        let calls = [
            call("c0", "cmd 0", None, ToolStatus::Completed, Some("s")),
            call("c1", "cmd 1", None, ToolStatus::Completed, Some("s")),
            call("c2", "cmd 2", None, ToolStatus::InProgress, Some("s")),
            call("c3", "cmd 3", None, ToolStatus::Completed, Some("s")),
            call("c4", "cmd 4", None, ToolStatus::Completed, Some("s")),
        ];
        let split = split_subagent_children(&calls, &[0, 1, 2, 3, 4]);
        assert_eq!(split.earlier_finished, [0, 1, 3]);
        assert_eq!(split.visible_direct, [2, 4]);

        let small = split_subagent_children(&calls, &[0, 1, 2]);
        assert!(small.earlier_finished.is_empty());
        assert_eq!(small.visible_direct, [0, 1, 2]);
    }
}

#[cfg(test)]
mod background_shell_tests {
    use super::*;

    fn call(title: &str, kind: Option<&str>, input: &str, output: &str) -> ToolCallItem {
        ToolCallItem {
            id: "t".into(),
            title: title.into(),
            kind: kind.map(str::to_owned),
            status: ToolStatus::Completed,
            input: Some(input.into()),
            output: Some(output.into()),
            parent_id: None,
            agent_text: None,
        }
    }

    #[test]
    fn only_shell_commands_left_running_are_background() {
        let asked = r#"{"command":"cargo run","run_in_background":true}"#;
        assert!(is_background_shell(&call("Bash", None, asked, "")));
        assert!(is_background_shell(&call("Monitor", None, r#"{"command":"tail -f log"}"#, "")));
        let moved = r#"[{"type":"text","text":"Command running in background with ID: b1"}]"#;
        assert!(is_background_shell(&call("sleep 900", Some("execute"), "{}", moved)));
        let printed = "notes: Command running in background with ID: b1";
        assert!(!is_background_shell(&call("Bash", None, r#"{"command":"cat notes"}"#, printed)));
        assert!(!is_background_shell(&call("Read", Some("read"), asked, "")));
    }
}
