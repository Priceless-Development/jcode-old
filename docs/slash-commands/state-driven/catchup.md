# /catchup

Catches up on work from other sessions. Opens a picker, or takes the next candidate.

- **Where:** [commands.rs:1276](../../../crates/jcode-tui/src/tui/app/commands.rs#L1276) `handle_catchup_command`
- **Subcommands:** `""`, `list`, `show`: open the picker. `next`: take the first candidate.
- **Assumes:** A connected shared server session. `next` refuses while the agent is busy.

**Source: `handle_catchup_command`** ([commands.rs:1276](../../../crates/jcode-tui/src/tui/app/commands.rs#L1276))

````rust
fn handle_catchup_command(app: &mut App, trimmed: &str) -> bool {
    if !trimmed.starts_with("/catchup") {
        return false;
    }
    if !app.is_remote {
        app.push_display_message(DisplayMessage::error(
            "/catchup currently requires a connected shared server session.".to_string(),
        ));
        return true;
    }

    let rest = trimmed.strip_prefix("/catchup").unwrap_or_default().trim();
    match rest {
        "" | "list" | "show" => {
            app.open_catchup_picker();
            true
        }
        "next" => {
            if app.is_processing {
                app.set_status_notice("Finish current work before Catch Up");
                return true;
            }
            let candidates = load_catchup_candidates(app);
            let total = candidates.len();
            let Some(target) = candidates.first() else {
                app.push_display_message(DisplayMessage::system(
                    "No sessions currently need catch up.".to_string(),
                ));
                app.set_status_notice("Catch Up: none waiting");
                return true;
            };

            let source_session_id = active_session_id(app);
            let target_name = crate::id::extract_session_name(&target.id)
                .map(|name| name.to_string())
                .unwrap_or_else(|| target.id.clone());
            app.queue_catchup_resume(
                target.id.clone(),
                Some(source_session_id),
                Some((1, total)),
                true,
            );
            app.push_display_message(DisplayMessage::system(format!(
                "Queued Catch Up for {}.",
                target_name,
            )));
            app.set_status_notice(format!("Catch Up → {}", target_name));
            true
        }
        _ => {
            app.push_display_message(DisplayMessage::error(
                "Usage: /catchup [next|list]".to_string(),
            ));
            true
        }
    }
}
````
