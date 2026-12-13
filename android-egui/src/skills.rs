use std::time::{Duration, Instant};

use naron_proto::{Backend, ClientEvent, ServerEvent, request};
use serde::Deserialize;

use crate::composer::SLASH_COMMANDS;
use crate::{NaronApp, connection::Status};

const REQUEST_TIMEOUT: Duration = Duration::from_secs(12);

#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Skill {
    pub name: String,
    pub description: String,
    pub path: String,
    pub project: bool,
}

impl Skill {
    pub(crate) fn invocation(&self, backend: Backend, advertised: bool) -> String {
        let name = self.name.as_str();
        let taken = SLASH_COMMANDS
            .iter()
            .any(|command| command.name.trim_start_matches('/') == name);
        match backend {
            Backend::Codex => format!("${name} "),
            Backend::Claude if !taken => format!("/{name} "),
            Backend::Agy if !taken && advertised => format!("/{name} "),
            _ => format!("Use the `{name}` skill ({}). ", self.path),
        }
    }
}

impl NaronApp {
    pub(crate) fn open_skills(&mut self, ctx: &egui::Context) {
        if self.composer.show_skills {
            self.composer.show_skills = false;
            return;
        }
        if self.conn.status() != Status::Connected {
            self.toast("Connect to a bridge to discover skills");
            return;
        }
        self.composer.close_popups();
        self.composer.skills.clear();
        self.composer.skills_loading = true;
        self.composer.show_skills = true;
        let cwd = self.current_cwd();
        let msg = request::skills_list(self.settings.agent, &cwd);
        self.skill_request = self.conn.send(msg).map(|id| (id, Instant::now()));
        if self.skill_request.is_none() {
            self.composer.skills_loading = false;
            self.composer.show_skills = false;
            self.toast("Could not reach the bridge");
            return;
        }
        ctx.request_repaint_after(REQUEST_TIMEOUT);
    }

    pub(crate) fn ingest_skills(&mut self, events: &[ClientEvent], ctx: &egui::Context) {
        let pending = self.skill_request.map(|(id, _)| id);
        for event in events {
            match event {
                ClientEvent::Event {
                    event: ServerEvent::Other { kind, value },
                    req_id,
                } if kind == "skills:list" && pending == *req_id => {
                    self.skill_request = None;
                    self.composer.skills_loading = false;
                    match serde_json::from_value::<Vec<Skill>>(
                        value.get("skills").cloned().unwrap_or_default(),
                    ) {
                        Ok(skills) if !skills.is_empty() => self.composer.skills = skills,
                        Ok(_) => {
                            self.composer.show_skills = false;
                            self.toast(format!(
                                "No skills found for {}",
                                crate::composer::agent_full_name(self.settings.agent)
                            ));
                        }
                        Err(error) => {
                            self.composer.show_skills = false;
                            self.toast(format!("Could not read skills: {error}"));
                        }
                    }
                }
                ClientEvent::Event {
                    event: ServerEvent::Error { message },
                    req_id,
                } if pending == *req_id => {
                    self.skill_request = None;
                    self.composer.skills_loading = false;
                    self.composer.show_skills = false;
                    self.toast(format!("Could not discover skills: {message}"));
                }
                ClientEvent::SendFailed { req_id } if pending == Some(*req_id) => {
                    self.skill_request = None;
                    self.composer.skills_loading = false;
                    self.composer.show_skills = false;
                    self.toast("Could not reach the bridge");
                }
                _ => {}
            }
        }
        if let Some((_, started)) = self.skill_request {
            let left = REQUEST_TIMEOUT.saturating_sub(started.elapsed());
            if left.is_zero() {
                self.skill_request = None;
                self.composer.skills_loading = false;
                self.composer.show_skills = false;
                self.toast("Skill discovery timed out");
            } else {
                ctx.request_repaint_after(left);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_invocations_and_command_collisions() {
        let skill = Skill {
            name: "ship".into(),
            path: "/project/.claude/skills/ship/SKILL.md".into(),
            ..Skill::default()
        };
        assert_eq!(skill.invocation(Backend::Claude, false), "/ship ");
        assert_eq!(skill.invocation(Backend::Codex, false), "$ship ");
        assert_eq!(skill.invocation(Backend::Agy, true), "/ship ");
        assert!(
            skill
                .invocation(Backend::Agy, false)
                .starts_with("Use the `ship` skill")
        );
        let new = Skill {
            name: "new".into(),
            ..skill
        };
        assert!(
            new.invocation(Backend::Claude, false)
                .starts_with("Use the `new` skill")
        );
    }

    #[test]
    fn correlated_replies_populate_the_picker_and_errors_close_it() {
        let ctx = egui::Context::default();
        let mut app = NaronApp::for_tests();
        app.composer.show_skills = true;
        app.composer.skills_loading = true;
        app.skill_request = Some((7, Instant::now()));
        let skill = Skill {
            name: "ship".into(),
            description: "Ship it.".into(),
            path: "/tmp/ship/SKILL.md".into(),
            project: true,
        };
        let reply = ClientEvent::Event {
            event: ServerEvent::Other {
                kind: "skills:list".into(),
                value: serde_json::json!({"skills": [{
                    "name": skill.name,
                    "description": skill.description,
                    "path": skill.path,
                    "project": skill.project,
                }]}),
            },
            req_id: Some(7),
        };
        app.ingest_skills(&[reply], &ctx);
        assert_eq!(app.composer.skills, vec![skill]);
        assert!(app.composer.show_skills);
        assert!(!app.composer.skills_loading);
        assert!(app.skill_request.is_none());

        app.skill_request = Some((8, Instant::now()));
        app.ingest_skills(
            &[ClientEvent::Event {
                event: ServerEvent::Error { message: "bad cwd".into() },
                req_id: Some(8),
            }],
            &ctx,
        );
        assert!(!app.composer.show_skills);
        assert!(app.skill_request.is_none());
        assert!(app.toast.is_some());
    }

    #[test]
    fn discovery_timeout_closes_the_picker() {
        let mut app = NaronApp::for_tests();
        app.composer.show_skills = true;
        app.composer.skills_loading = true;
        app.skill_request = Some((9, Instant::now() - REQUEST_TIMEOUT));
        app.ingest_skills(&[], &egui::Context::default());
        assert!(!app.composer.show_skills);
        assert!(!app.composer.skills_loading);
        assert!(app.skill_request.is_none());
    }
}
