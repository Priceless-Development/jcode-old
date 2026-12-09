# /subagent-model

Sets the model used by subagents. Remote mode only.

- **Where:** [commands.rs:642](../../../crates/jcode-tui/src/tui/app/commands.rs#L642) `handle_subagent_model_command`
- **Assumes:** A live server connection.

**Source: `handle_subagent_model_command`** ([commands.rs:642](../../../crates/jcode-tui/src/tui/app/commands.rs#L642))

````rust
fn handle_subagent_model_command(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/subagent-model") {
        return false;
    }

    if app.is_remote {
        app.push_display_message(DisplayMessage::error(
            "/subagent-model requires a live jcode server connection in remote mode.".to_string(),
        ));
        return true;
    }

    let rest = trimmed
        .strip_prefix("/subagent-model")
        .unwrap_or_default()
        .trim();

    if rest.is_empty() || matches!(rest, "show" | "status") {
        app.push_display_message(DisplayMessage::system(format!(
            "Subagent model for this session: {}\n\nUse /subagent-model <name> to pin a model, or /subagent-model inherit to use the current model.",
            current_subagent_model_summary(app)
        )));
        return true;
    }

    if matches!(rest, "inherit" | "reset" | "clear") {
        app.session.subagent_model = None;
        let _ = app.session.save();
        app.push_display_message(DisplayMessage::system(format!(
            "Subagent model reset to inherit the current model ({}).",
            app.provider.model()
        )));
        app.set_status_notice("Subagent model: inherit");
        return true;
    }

    app.session.subagent_model = Some(rest.to_string());
    let _ = app.session.save();
    app.push_display_message(DisplayMessage::system(format!(
        "Subagent model pinned to {} for this session.",
        rest
    )));
    app.set_status_notice(format!("Subagent model → {}", rest));
    true
}
````
