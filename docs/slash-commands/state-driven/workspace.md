# /workspace

Shows and changes workspace mode for the connected remote session. Remote only.

- **Where:** [workspace.rs:45](../../../crates/jcode-tui/src/tui/app/remote/workspace.rs#L45) `handle_workspace_command`, [key_handling.rs:1418](../../../crates/jcode-tui/src/tui/app/remote/key_handling.rs#L1418) `remote input path call`
- **Remote only:** Works only in connected remote mode. The handler takes a `RemoteConnection` ([workspace.rs:45](../../../crates/jcode-tui/src/tui/app/remote/workspace.rs#L45)) and is called only from the remote input path ([key_handling.rs:1418](../../../crates/jcode-tui/src/tui/app/remote/key_handling.rs#L1418)).
- **Subcommands:** `/workspace` or `/workspace status` (the default): show the workspace status. `/workspace on` or `/workspace import`: enable workspace mode and import current remote sessions. `/workspace off`: disable workspace mode. `/workspace add` or `/workspace add right`: create a new session to the right of the current one in the current workspace row. `/workspace add up`: create one in the workspace above. `/workspace add down`: create one in the workspace below.
- **Queueing:** While the agent is busy, an add is queued and runs when the agent is idle. Workspace navigation is refused while the agent is busy.
- **Not a subcommand:** There is no `split` subcommand. Any other `/workspace` text, including `/workspace split`, prints the usage text ([workspace.rs:112](../../../crates/jcode-tui/src/tui/app/remote/workspace.rs#L112)). `/workspace split` appears only in a list of commands that SSH mode refuses ([commands_dispatch.rs:426](../../../crates/jcode-tui/src/tui/app/commands_dispatch.rs#L426)).

**Source: `handle_workspace_command`** ([workspace.rs:45](../../../crates/jcode-tui/src/tui/app/remote/workspace.rs#L45))

````rust
pub(super) async fn handle_workspace_command(
    app: &mut App,
    remote: &mut RemoteConnection,
    trimmed: &str,
) -> Result<bool> {
    if !trimmed.starts_with("/workspace") {
        return Ok(false);
    }

    let current_session = app
        .remote_session_id
        .as_deref()
        .or(app.resume_session_id.as_deref())
        .or(Some(app.session.id.as_str()));

    match trimmed {
        "/workspace" | "/workspace status" => {
            app.push_display_message(DisplayMessage::system(
                app.workspace_client.status_summary(),
            ));
            return Ok(true);
        }
        "/workspace on" | "/workspace import" => {
            app.workspace_client
                .enable(current_session, &app.remote_sessions);
            app.set_status_notice("Workspace mode enabled");
            app.push_display_message(DisplayMessage::system(
                app.workspace_client.status_summary(),
            ));
            return Ok(true);
        }
        "/workspace off" => {
            app.workspace_client.disable();
            app.set_status_notice("Workspace mode disabled");
            app.push_display_message(DisplayMessage::system("Workspace mode: off".to_string()));
            return Ok(true);
        }
        _ => {}
    }

    let target = match trimmed {
        "/workspace add" | "/workspace add right" => {
            Some(crate::tui::workspace_client::WorkspaceSplitTarget::Right)
        }
        "/workspace add up" => Some(crate::tui::workspace_client::WorkspaceSplitTarget::Up),
        "/workspace add down" => Some(crate::tui::workspace_client::WorkspaceSplitTarget::Down),
        _ => None,
    };

    if let Some(target) = target {
        app.workspace_client
            .enable(current_session, &app.remote_sessions);
        app.workspace_client.queue_split_target(target);
        app.pending_split_label = Some("Workspace".to_string());
        if app.is_processing {
            app.pending_split_request = true;
            app.push_display_message(DisplayMessage::system(
                "Workspace add queued - new session will be created when idle.".to_string(),
            ));
            app.set_status_notice("Workspace add queued");
        } else {
            begin_remote_split_launch(app, "Workspace");
            remote.split().await?;
        }
        return Ok(true);
    }

    app.push_display_message(DisplayMessage::system(
        "/workspace\n  Show workspace status.\n\n/workspace on\n  Enable/import workspace mode for current remote sessions.\n\n/workspace off\n  Disable workspace mode.\n\n/workspace add\n  Split current session and add it to the right in the current workspace row.\n\n/workspace add up\n  Split current session into the workspace above.\n\n/workspace add down\n  Split current session into the workspace below."
            .to_string(),
    ));
    Ok(true)
}
````

**Source: `remote input path call`** ([key_handling.rs:1418](../../../crates/jcode-tui/src/tui/app/remote/key_handling.rs#L1418))

````rust
        }

        if handle_workspace_command(app, remote, trimmed).await? {
            return Ok(());
        }

````
