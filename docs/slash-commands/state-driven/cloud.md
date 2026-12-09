# /cloud

Cloud session commands. On the CLI, these are exposed as `jcode cloud`.

- **Where:** [dispatch.rs:714](../../../src/cli/dispatch.rs#L714) `CLI dispatch for jcode cloud`
- **Note:** The snippet shows the CLI dispatch arm. The cloud internals were not read.

**Source: `CLI dispatch for jcode cloud`** ([dispatch.rs:714](../../../src/cli/dispatch.rs#L714))

````rust
        Some(Command::Cloud(CloudCommand::Sessions { action })) => {
            commands::run_cloud_command(commands::CloudSubcommand::Sessions(
                map_cloud_sessions_subcommand(action),
            ))?;
        }
        Some(Command::Cloud(subcmd)) => {
            super::cloud_move::run_cli(subcmd)?;
        }
        Some(Command::Pair { list, revoke }) => {
            commands::run_pair_command(list, revoke)?;
        }
        Some(Command::Permissions) => {
            tui::permissions::run_permissions()?;
        }
        Some(Command::Transcript {
            text,
            mode,
            session,
        }) => {
````
