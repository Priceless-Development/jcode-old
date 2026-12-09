# /dictate

Voice dictation. Alias `/dictation`. Configured under `[dictation]` in `~/.jcode/config.toml`.

- **Where:** [commands.rs:2638](../../../crates/jcode-tui/src/tui/app/commands.rs#L2638) `handle_dictation_command`, [dictation.rs:53](../../../crates/jcode-tui/src/tui/app/dictation.rs#L53) `handle_dictation_trigger`
- **Options:** command, mode, hotkey, timeout.

**Source: `handle_dictation_command`** ([commands.rs:2638](../../../crates/jcode-tui/src/tui/app/commands.rs#L2638))

````rust
pub(super) fn handle_dictation_command(app: &mut App, trimmed: &str) -> bool {
    if let Some(rest) = slash_command_rest(trimmed, "/voice history") {
        let notice = app.jarvis_listener.queue_history(rest);
        app.set_status_notice(notice);
        return true;
    }
    if trimmed == "/voice" {
        app.toggle_voice_input();
        return true;
    }
    if trimmed.starts_with("/voice ") {
        let key = app.voice_input_key_label().unwrap_or("unbound").to_string();
        app.push_display_message(DisplayMessage::error(format!(
            "Usage: /voice (or {key}) starts recording, run it again to send, Esc cancels.\n\
             Needs a Nari API key (NARI_API_KEY or ~/.config/jcode/nari.env)."
        )));
        return true;
    }
    if trimmed == "/dictate" || trimmed == "/dictation" {
        app.handle_dictation_trigger();
        return true;
    }

    if trimmed.starts_with("/dictate ") || trimmed.starts_with("/dictation ") {
        app.push_display_message(DisplayMessage::error(
            "Usage: /dictate\nConfigure [dictation] in ~/.jcode/config.toml to customize command, mode, hotkey, and timeout."
                .to_string(),
        ));
        return true;
    }

    false
}
````

**Source: `handle_dictation_trigger`** ([dictation.rs:53](../../../crates/jcode-tui/src/tui/app/dictation.rs#L53))

````rust
use super::*;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use tokio::io::AsyncReadExt;
use tokio::process::{Child, Command};
use tokio::sync::Mutex;
use tokio::time::{Duration, Instant, sleep};

pub(crate) struct ActiveDictation {
    #[cfg(unix)]
    pid: u32,
    #[cfg(not(unix))]
    child: Arc<Mutex<Option<Child>>>,
}
````
