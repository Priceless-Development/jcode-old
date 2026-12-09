# /todos

Shows the session todo list and toggles the side-panel todo screen. Unverified against the handler.

- **Where:** [todos_view.rs:474](../../../crates/jcode-tui/src/tui/app/todos_view.rs#L474) `handle_todos_view_command`
- **Status:** Unverified. No handler source was confirmed for this command. The code anchor is `handle_todos_view_command` in `todos_view.rs`.
- **Help text, not confirmed against the handler:** `/todos`, `/todos panel`, `/todos pin`, `/todos on`, `/todos off`, `/todos status`.

**Source: `handle_todos_view_command`** ([todos_view.rs:474](../../../crates/jcode-tui/src/tui/app/todos_view.rs#L474))

````rust
pub(super) fn handle_todos_view_command(app: &mut App, trimmed: &str) -> bool {
    let arg = if matches!(trimmed, "/todo" | "/todos") {
        ""
    } else if let Some(rest) = trimmed.strip_prefix("/todos ") {
        rest.trim()
    } else {
        return false;
    };

    match arg {
        // Default: show the todo list as an inline chat card (toggles off when
        // the card is already the latest message).
        "" | "card" => {
            app.toggle_todo_card();
        }
        // Legacy side-panel screen, now behind an explicit subcommand.
        "panel" => {
            let enabled = !app.todos_view_enabled();
            app.set_todos_view_enabled(enabled, true);
            if enabled {
                app.set_status_notice("Todos panel: ON");
                app.push_display_message(crate::tui::DisplayMessage::system(
                    "Todo screen enabled. The side panel now shows only this session's todo list."
                        .to_string(),
                ));
            } else {
                app.set_status_notice("Todos panel: OFF");
                app.push_display_message(crate::tui::DisplayMessage::system(
                    "Todo screen disabled.".to_string(),
                ));
            }
        }
        "on" | "panel on" => {
            app.set_todos_view_enabled(true, true);
            app.set_status_notice("Todos panel: ON");
            app.push_display_message(crate::tui::DisplayMessage::system(
                "Todo screen enabled. The side panel now shows only this session's todo list."
                    .to_string(),
            ));
        }
        "off" | "panel off" => {
            app.set_todos_view_enabled(false, false);
            app.set_status_notice("Todos panel: OFF");
            app.push_display_message(crate::tui::DisplayMessage::system(
                "Todo screen disabled.".to_string(),
            ));
        }
        // Pin the full todo list to the top of the chat transcript.
        "pin" | "pin on" | "pin off" => {
            let enabled = match arg {
                "pin on" => true,
                "pin off" => false,
                _ => !crate::config::config().display.pin_todos,
            };
            app.set_status_notice(if enabled {
                "Pinned todos: ON"
            } else {
                "Pinned todos: OFF"
            });
            match crate::config::Config::set_pin_todos(enabled) {
                Ok(()) => app.push_display_message(crate::tui::DisplayMessage::system(
                    if enabled {
                        "Pinned todo band enabled. The todo list stays pinned to the top of the transcript while it scrolls."
                    } else {
                        "Pinned todo band disabled."
                    }
                    .to_string(),
                )),
                Err(error) => app.push_display_message(crate::tui::DisplayMessage::error(
                    format!("Failed to save display.pin_todos: {}", error),
                )),
            }
            app.refresh_pinned_todos_now();
        }
        "status" => {
            app.push_display_message(crate::tui::DisplayMessage::system(
                todos_view_status_message(app),
            ));
        }
        _ => {
            app.push_display_message(crate::tui::DisplayMessage::error(
                "Usage: /todos [card|panel|pin|on|off|status]".to_string(),
            ));
        }
    }

    true
}
````
