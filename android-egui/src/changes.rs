use std::collections::HashMap;

use naron_core::files::{self, FileTouch, ToolCall};
use naron_proto::{ChatMessage, Role, ToolStatus};
use serde_json::Value;

use crate::composer::SLASH_COMMANDS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ToolUse {
    pub name: String,
    pub count: usize,
    pub failed: usize,
}

#[derive(Debug, Default)]
pub(crate) struct ChangesPanel {
    pub open: bool,
    pub whole: bool,
}

#[derive(Debug, Default)]
pub(crate) struct ChangeSummary {
    pub skills: Vec<String>,
    pub tools: Vec<ToolUse>,
    pub files: Vec<FileTouch>,
}

fn push_unique(out: &mut Vec<String>, value: String) {
    if !value.is_empty() && !out.iter().any(|item| item == &value) {
        out.push(value);
    }
}

fn input_field(input: Option<&str>, keys: &[&str]) -> Option<String> {
    let input: Value = serde_json::from_str(input?).ok()?;
    keys.iter()
        .find_map(|key| input.get(key)?.as_str().map(str::to_owned))
}

fn skill_file(text: &str) -> Option<String> {
    let before = &text[..text.find("SKILL.md")?];
    if !before.ends_with(['/', '\\']) {
        return None;
    }
    let folder = before
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\', '"', ' '])
        .next()?;
    (!folder.is_empty()).then(|| folder.to_owned())
}

fn prompt_skill(prompt: &str, known: &[String]) -> Option<String> {
    if let Some((name, _)) = prompt
        .strip_prefix("Use the `")
        .and_then(|rest| rest.split_once("` skill"))
    {
        return Some(name.to_owned());
    }
    let first = prompt.split_whitespace().next().unwrap_or_default();
    let name = first.strip_prefix(['/', '$'])?;
    let native_shortcut = matches!(
        name,
        "plan" | "goal" | "compact" | "boost" | "grill-me" | "teamwork" | "swarm"
            | "browser" | "schedule" | "learn" | "handoff" | "pickup"
    );
    let local = SLASH_COMMANDS
        .iter()
        .any(|command| command.name.trim_start_matches('/') == name);
    (first.starts_with('$') || native_shortcut || known.iter().any(|skill| skill == name) || !local)
        .then(|| name.to_owned())
}

impl ChangeSummary {
    pub(crate) fn from_messages(messages: &[ChatMessage], whole: bool, known: &[String]) -> Self {
        let start = if whole {
            0
        } else {
            messages.iter().rposition(|message| message.role == Role::User).unwrap_or(0)
        };
        let messages = &messages[start..];
        let mut summary = Self::default();
        let mut tools: HashMap<String, usize> = HashMap::new();
        let mut touched: HashMap<String, usize> = HashMap::new();

        for message in messages {
            if message.role == Role::User
                && let Some(skill) = prompt_skill(message.text.trim_start(), known)
            {
                push_unique(&mut summary.skills, skill);
            }
            for call in &message.tool_calls {
                if let Some(index) = tools.get(&call.title).copied() {
                    summary.tools[index].count += 1;
                    summary.tools[index].failed += usize::from(call.status == ToolStatus::Failed);
                } else {
                    tools.insert(call.title.clone(), summary.tools.len());
                    summary.tools.push(ToolUse {
                        name: call.title.clone(),
                        count: 1,
                        failed: usize::from(call.status == ToolStatus::Failed),
                    });
                }
                if call.title.eq_ignore_ascii_case("skill") {
                    if let Some(skill) = input_field(call.input.as_deref(), &["skill", "command", "name"]) {
                        push_unique(&mut summary.skills, skill.trim_start_matches(['/', '$']).to_owned());
                    }
                }
                if let Some(input) = call.input.as_deref()
                    && let Some(skill) = skill_file(input)
                {
                    push_unique(&mut summary.skills, skill);
                }
            }
            let calls: Vec<ToolCall<'_>> = message
                .tool_calls
                .iter()
                .filter(|call| call.status != ToolStatus::Failed)
                .map(|call| ToolCall {
                    title: &call.title,
                    input: call.input.as_deref().unwrap_or_default(),
                    output: call.output.as_deref().unwrap_or_default(),
                })
                .collect();
            for file in files::extract(&calls, "", &message.changed_files)
                .into_iter()
                .filter(|file| file.is_changed())
            {
                let key = file.path.to_lowercase();
                if let Some(index) = touched.get(&key).copied() {
                    let previous = &mut summary.files[index];
                    previous.added += file.added;
                    previous.removed += file.removed;
                    if file.action != "Changed" {
                        previous.action = file.action;
                    }
                } else {
                    touched.insert(key, summary.files.len());
                    summary.files.push(file);
                }
            }
        }
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use naron_proto::{ChatModel, ServerEvent};

    fn message(chat: &ChatModel, index: usize) -> ChatMessage {
        chat.messages[index].clone()
    }

    #[test]
    fn summarizes_skills_tools_and_modified_files_for_each_scope() {
        let mut chat = ChatModel::new("claude-test");
        chat.apply(&ServerEvent::PromptStarted { session_id: "claude-test".into(), text: "/handoff first".into() });
        chat.apply(&ServerEvent::PromptFinished { session_id: "claude-test".into(), stop_reason: "end_turn".into() });
        chat.messages[1].tool_calls.push(naron_proto::ToolCallItem {
            id: "edit-1".into(),
            title: "Edit".into(),
            kind: Some("edit".into()),
            status: ToolStatus::Completed,
            input: Some(r#"{"file_path":"/p/first.rs","old_string":"a\n","new_string":"b\nc\n"}"#.into()),
            output: None,
            parent_id: None,
            agent_text: None,
        });
        chat.apply(&ServerEvent::PromptStarted { session_id: "claude-test".into(), text: "next".into() });
        chat.messages[2].tool_calls.extend([
            naron_proto::ToolCallItem {
                id: "skill-2".into(),
                title: "Skill".into(),
                kind: None,
                status: ToolStatus::Completed,
                input: Some(r#"{"skill":"music"}"#.into()),
                output: None,
                parent_id: None,
                agent_text: None,
            },
            naron_proto::ToolCallItem {
                id: "edit-2".into(),
                title: "Edit".into(),
                kind: Some("edit".into()),
                status: ToolStatus::Completed,
                input: Some(r#"{"file_path":"/p/second.rs","old_string":"x","new_string":"y"}"#.into()),
                output: None,
                parent_id: None,
                agent_text: None,
            },
            naron_proto::ToolCallItem {
                id: "read-2".into(),
                title: "Read".into(),
                kind: Some("read".into()),
                status: ToolStatus::Completed,
                input: Some(r#"{"file_path":"/p/readme.md"}"#.into()),
                output: None,
                parent_id: None,
                agent_text: None,
            },
        ]);
        chat.messages[2].changed_files.push("/p/shell.txt".into());
        chat.apply(&ServerEvent::PromptFinished { session_id: "claude-test".into(), stop_reason: "end_turn".into() });

        let all = ChangeSummary::from_messages(&chat.messages, true, &[]);
        assert_eq!(all.skills, ["handoff", "music"]);
        assert_eq!(all.tools.iter().map(|tool| (&tool.name, tool.count)).collect::<Vec<_>>(), [(&"Edit".into(), 2), (&"Skill".into(), 1), (&"Read".into(), 1)]);
        assert_eq!(all.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["/p/first.rs", "/p/second.rs", "/p/shell.txt"]);
        assert_eq!(all.files[0].added, 2);

        let turn = ChangeSummary::from_messages(&chat.messages, false, &[]);
        assert_eq!(turn.skills, ["music"]);
        assert_eq!(turn.files.iter().map(|file| file.path.as_str()).collect::<Vec<_>>(), ["/p/second.rs", "/p/shell.txt"]);
        assert!(!turn.files.iter().any(|file| file.path == "/p/readme.md"));
        assert_eq!(message(&chat, 2).role, Role::User);
    }
}
