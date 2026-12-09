# /subagent

Starts a subagent on a prompt. Remote mode only.

- **Where:** [commands.rs:688](../../../crates/jcode-tui/src/tui/app/commands.rs#L688) `handle_subagent_command`
- **Usage:** `/subagent [--type <kind>] [--model <name>] [--continue <session_id>] <prompt>`
- **Assumes:** A live server connection. Refuses otherwise.

**Source: `handle_subagent_command`** ([commands.rs:688](../../../crates/jcode-tui/src/tui/app/commands.rs#L688))

````rust
fn handle_subagent_command(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/subagent") || trimmed.starts_with("/subagent-model") {
        return false;
    }

    if app.is_remote {
        app.push_display_message(DisplayMessage::error(
            "/subagent requires a live jcode server connection in remote mode.".to_string(),
        ));
        return true;
    }

    let rest = trimmed.strip_prefix("/subagent").unwrap_or_default().trim();
    if rest.is_empty() {
        app.push_display_message(DisplayMessage::error(
            "Usage: /subagent [--type <kind>] [--model <name>] [--continue <session_id>] <prompt>"
                .to_string(),
        ));
        return true;
    }

    match parse_manual_subagent_spec(rest) {
        Ok(spec) => launch_manual_subagent(app, spec),
        Err(error) => {
            app.push_display_message(DisplayMessage::error(format!(
                "{}\nUsage: /subagent [--type <kind>] [--model <name>] [--continue <session_id>] <prompt>",
                error
            )));
        }
    }
    true
}
````
