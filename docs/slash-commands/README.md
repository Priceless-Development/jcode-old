# Jcode slash commands: where each one lives

Each command has four parts: a description, facts about its phases and assumptions, the source that builds it, and the prompt the model receives. Prompts are rendered from the Rust string literals. Format placeholders are filled in. Values that exist only at runtime are shown as `[runtime value]`.

Source snippets are cut at 90 lines. Each link goes to the exact line in the code.

## Command groups

- [Prompt-driven commands](prompt-driven/README.md): commands that send a prompt to the model.
- [State-driven commands](state-driven/README.md): commands that read or change session, server, or config state.

## Concepts

- [Schedule](concepts/schedule.md)
- [Overnight](concepts/overnight.md)
- [Ambient](concepts/ambient.md)
