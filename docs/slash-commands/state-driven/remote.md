# /remote

Access Jcode from another device through Jcode Cloud. Early access.

- **Where:** [commands_remote.rs:25](../../../crates/jcode-tui/src/tui/app/commands_remote.rs#L25) `handle_remote_command`, [control.rs:36](../../../crates/jcode-base/src/gateway/control.rs#L36) `parse_remote_command`
- **Subcommands:** `/remote` or `/remote cloud` (manage Jcode Cloud). `/remote status` (gateway state, dial address, paired devices). Pairing, device revocation, gateway toggle.
- **Assumes:** A Jcode account.

**Source: `handle_remote_command`** ([commands_remote.rs:25](../../../crates/jcode-tui/src/tui/app/commands_remote.rs#L25))

````rust
pub(super) fn handle_remote_command(app: &mut App, trimmed: &str) -> bool {
    let Some(parsed) = parse_remote_command(trimmed) else {
        return false;
    };

    match parsed {
        Err(message) => app.push_display_message(DisplayMessage::error(message)),
        Ok(RemoteCommand::Help) => {
            app.push_display_message(DisplayMessage::system(REMOTE_HELP.to_string()));
            app.set_status_notice("Remote help");
        }
        Ok(RemoteCommand::Cloud) => activate_cloud(app),
        Ok(RemoteCommand::Status) => show_status(app),
        Ok(RemoteCommand::On) => toggle(app, true),
        Ok(RemoteCommand::Off) => toggle(app, false),
        Ok(RemoteCommand::Pair) => show_pairing_invite(app),
        Ok(RemoteCommand::Revoke(target)) => revoke(app, &target),
    }

    true
}
````

**Source: `parse_remote_command`** ([control.rs:36](../../../crates/jcode-base/src/gateway/control.rs#L36))

````rust
pub fn parse_remote_command(input: &str) -> Option<Result<RemoteCommand, String>> {
    let trimmed = input.trim();
    let rest = trimmed
        .strip_prefix("/remote")
        .filter(|rest| rest.is_empty() || rest.starts_with(char::is_whitespace))?;

    let mut parts = rest.split_whitespace();
    let Some(sub) = parts.next() else {
        return Some(Ok(RemoteCommand::Cloud));
    };

    let command = match sub.to_ascii_lowercase().as_str() {
        "cloud" | "setup" => RemoteCommand::Cloud,
        "status" | "local" => RemoteCommand::Status,
        "on" | "enable" => RemoteCommand::On,
        "off" | "disable" => RemoteCommand::Off,
        "pair" => RemoteCommand::Pair,
        "help" => RemoteCommand::Help,
        "revoke" | "unpair" => {
            let target = parts.clone().collect::<Vec<_>>().join(" ");
            if target.trim().is_empty() {
                return Some(Err("Usage: /remote revoke <device-id-or-name>".to_string()));
            }
            RemoteCommand::Revoke(target.trim().to_string())
        }
        other => {
            return Some(Err(format!(
                "Unknown /remote subcommand: {other}\nUsage: /remote [cloud|status|on|off|pair|revoke <device>]"
            )));
        }
    };

    // Only `revoke` takes an argument.
    if !matches!(command, RemoteCommand::Revoke(_)) && parts.next().is_some() {
        return Some(Err(format!(
            "/remote {sub} takes no arguments\nUsage: /remote [cloud|status|on|off|pair|revoke <device>]"
        )));
    }

    Some(Ok(command))
}
````
