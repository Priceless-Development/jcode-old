# /swarm-prompt

Overrides the swarm prompt from a file.

- **Where:** [commands.rs:2936](../../../crates/jcode-tui/src/tui/app/commands.rs#L2936) `handle_swarm_prompt_command`
- **Lookup order:** 1. `./.jcode/swarm-prompt.md`. 2. `~/.jcode/swarm-prompt.md`. 3. The built-in default.

**Source: `handle_swarm_prompt_command`** ([commands.rs:2936](../../../crates/jcode-tui/src/tui/app/commands.rs#L2936))

````rust
pub(super) fn handle_swarm_prompt_command(app: &mut App, trimmed: &str) -> bool {
    if trimmed != "/swarm-prompt"
        && trimmed != "/swarm-prompt edit"
        && trimmed != "/swarm-prompt open"
    {
        if trimmed.starts_with("/swarm-prompt ") {
            app.push_display_message(DisplayMessage::error("Usage: /swarm-prompt".to_string()));
            return true;
        }
        return false;
    }

    let jcode_dir = match crate::storage::jcode_dir() {
        Ok(path) => path,
        Err(error) => {
            app.push_display_message(DisplayMessage::error(format!(
                "Failed to locate the Jcode config directory: {}",
                error
            )));
            return true;
        }
    };
    let path = match ensure_swarm_prompt_edit_path(app.session.working_dir.as_deref(), &jcode_dir) {
        Ok(path) => path,
        Err(error) => {
            app.push_display_message(DisplayMessage::error(format!(
                "Failed to prepare the swarm prompt file: {}",
                error
            )));
            return true;
        }
    };

    let editor = jcode_env::var("VISUAL")
        .or_else(|_| jcode_env::var("EDITOR"))
        .unwrap_or_else(|_| "nano".to_string());
    let mut parts = editor.split_whitespace();
    let Some(bin) = parts.next() else {
        app.push_display_message(DisplayMessage::error(
            "$VISUAL/$EDITOR is empty; cannot open the swarm prompt.".to_string(),
        ));
        return true;
    };
    let extra: Vec<&str> = parts.collect();
    let mut command = jcode_env::command(bin);
    command.args(&extra).arg(&path);
    match run_interactive_editor(&mut command) {
        Ok(status) if status.success() => {
            app.push_display_message(DisplayMessage::system(format!(
                "Edited the active swarm routing prompt in {}:\n{}\n\nNew agents will use this prompt immediately. Existing agents retain their current prompt to preserve their context cache.",
                editor,
                path.display()
            )));
            app.set_status_notice("Edited swarm prompt");
        }
        Ok(status) => app.push_display_message(DisplayMessage::error(format!(
            "Editor '{}' exited with status {} while editing {}",
            editor,
            status,
            path.display()
        ))),
        Err(error) => app.push_display_message(DisplayMessage::error(format!(
            "Failed to launch editor '{}' for {}: {}",
            editor,
            path.display(),
            error
        ))),
    }
    true
}
````
