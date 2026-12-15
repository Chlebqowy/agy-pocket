//! A failed read has no editable buffer. Never interpret a missing payload as an empty file.
use super::{EditorMode, EditorState, hex_editor::MAX_HEX_BYTES};
use naron_proto::{
    ServerEvent,
    pty::{decode_base64, encode_base64},
};

impl EditorState {
    pub(super) fn load_text(&mut self, text: &str) {
        self.endings = super::endings::LineEndings::detect(text);
        let normalized = text.replace("\r\n", "\n");
        self.reset_history(&normalized);
        self.draft.clone_from(&normalized);
        self.saved_content = normalized;
    }

    pub(super) fn read_failed(&mut self, message: String) {
        self.clear_document();
        self.unreadable = true;
        self.file_error = Some(message);
    }

    pub(super) fn finish_read(&mut self, event: &ServerEvent) -> Result<(), String> {
        self.read_req = None;
        self.loading_file = false;
        let value = match event {
            ServerEvent::Other { kind, value } if kind == "file:content" => value,
            ServerEvent::Error { message } if message.starts_with("Unknown message type") => {
                return Err("Update the bridge to use hex mode.".into());
            }
            ServerEvent::Error { message } if !message.is_empty() => return Err(message.clone()),
            _ => return Err("Could not read file".into()),
        };
        if self.mode == EditorMode::Hex {
            let encoded = value["contentBase64"].as_str().ok_or("Missing byte content")?;
            let bytes = decode_base64(encoded);
            if bytes.len() > MAX_HEX_BYTES {
                return Err(format!(
                    "Too large for hex editor (max {} MB).",
                    MAX_HEX_BYTES / (1024 * 1024)
                ));
            }
            if encode_base64(&bytes) != encoded {
                return Err("Invalid byte content".into());
            }
            self.hex.load(bytes);
        } else {
            let text = value["content"].as_str().ok_or("Missing text content")?;
            // Older bridges can send binary data that the native text field cannot display.
            if text.contains('\0') {
                return Err("Not a text file, so the editor cannot open it.".into());
            }
            self.load_text(text);
        }
        if let Some(path) = value["path"].as_str().filter(|s| !s.is_empty()) {
            self.open_path = Some(path.to_owned());
            if self.files.iter().any(|file| file.path == path) {
                self.selected_file = Some(path.to_owned());
            }
        }
        self.unreadable = false;
        self.file_error = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use naron_proto::{ClientEvent, ConnState};

    #[test]
    fn failed_reloads_drop_old_undo_and_unlock_retry() {
        for mode in [EditorMode::Visual, EditorMode::Hex] {
            for event in [
                ClientEvent::SendFailed { req_id: 1 },
                ClientEvent::State(ConnState::Disconnected { error: "lost".into() }),
                ClientEvent::Event {
                    req_id: Some(1),
                    event: ServerEvent::Error {
                        message: "missing".into(),
                    },
                },
                ClientEvent::Event {
                    req_id: Some(1),
                    event: ServerEvent::Other {
                        kind: "file:content".into(),
                        value: serde_json::json!({}),
                    },
                },
            ] {
                let mut ed = EditorState::default();
                ed.demo_open("file", mode, "original");
                ed.set_draft("other".into());
                ed.read_req = Some(1);
                ed.loading_file = true;
                ed.ingest(&[event]);
                assert!(ed.locked() && !ed.loading_file && ed.file_error.is_some());
                assert!(!ed.can_undo() && !ed.can_redo());
                assert!(ed.draft.is_empty() && ed.hex.bytes.is_empty());
                ed.read_req = Some(2);
                ed.ingest(&[ClientEvent::Event {
                    req_id: Some(2),
                    event: ServerEvent::Other {
                        kind: "file:content".into(),
                        value: serde_json::json!({"content":"","contentBase64":""}),
                    },
                }]);
                assert!(!ed.locked());
            }
        }
    }
}
