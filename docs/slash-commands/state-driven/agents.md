# /agents

Sets which agent handles each role: swarm, review, judge, memory, or ambient.

- **Where:** [commands.rs:3110](../../../crates/jcode-tui/src/tui/app/commands.rs#L3110) `handle_agents_command`
- **Overrides:** Session and global. Session overrides win over global. An unset role uses the built-in default.

**Source: `handle_agents_command`** ([commands.rs:3110](../../../crates/jcode-tui/src/tui/app/commands.rs#L3110))

````rust
pub(super) fn handle_agents_command(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/agents") {
        return false;
    }

    let rest = trimmed.strip_prefix("/agents").unwrap_or_default().trim();
    let (global, rest) = match rest.split_once(' ') {
        Some(("global" | "default", tail)) => (true, tail.trim()),
        _ if matches!(rest, "global" | "default") => (true, ""),
        _ => (false, rest),
    };
    app.agent_models_global_scope = global;
    if rest.is_empty() {
        app.open_agents_picker();
        return true;
    }

    let Some(target) = parse_agents_target(rest) else {
        app.push_display_message(DisplayMessage::error(
            "Usage: /agents [default|global] [swarm|review|judge|memory|ambient]".to_string(),
        ));
        return true;
    };

    app.open_agent_model_picker(target);
    true
}
````
