# State-driven commands

Commands that read or change session, server, or config state. Each bullet links to its command page.

## Commands

- [/agents](agents.md): Sets which agent handles each role: swarm, review, judge, memory, or ambient.
- [/subagent](subagent.md): Starts a subagent on a prompt. Remote mode only.
- [/subagent-model](subagent-model.md): Sets the model used by subagents. Remote mode only.
- [/swarm-prompt](swarm-prompt.md): Overrides the swarm prompt from a file.
- [/catchup](catchup.md): Catches up on work from other sessions. Opens a picker, or takes the next candidate.
- [/transfer](transfer.md): Moves the active remote session. The TUI command sends the request, and the server handler does the move.
- [/remote](remote.md): Access Jcode from another device through Jcode Cloud. Early access.
- [/cloud](cloud.md): Cloud session commands. On the CLI, these are exposed as `jcode cloud`.
- [/workspace](workspace.md): Shows and changes workspace mode for the connected remote session. Remote only.
- [/dictate](dictate.md): Voice dictation. Alias `/dictation`. Configured under `[dictation]` in `~/.jcode/config.toml`.
- [/initiatives](../prompt-driven/initiatives.md): Lists, shows, and resumes initiatives.

## Concepts

- [Schedule](../concepts/schedule.md)
- [Overnight](../concepts/overnight.md)
- [Ambient](../concepts/ambient.md)
