# session-title-display Specification

## Purpose

TBD - created by archiving change session-title-and-run-effort. Update Purpose after archive.

## Requirements

### Requirement: Session title source
Jcode SHALL resolve a session title with the precedence user rename (`custom_title`), then the todo-derived title (`derive_session_title`), then the first-prompt title, as `terminal_display_title_for_id` does today. Jcode SHALL NOT make a model call for the title and SHALL NOT write a derived title into `custom_title`. The TodoWrite `plan.title` guidance SHALL ask for a `<topic>: <activity>` form of about 30 display cells or less, updated when the session focus changes.

#### Scenario: Plan title wins over the first prompt
- **WHEN** a session has first-prompt title `Find benchmarks comparing harnesses efficacy with claude llm`, plan title `terminal-bench: setup`, and no rename
- **THEN** the resolved title is `terminal-bench: setup`

#### Scenario: Rename wins and stays
- **WHEN** the user renamed the session to `bench notes` and the agent later sends a new plan title
- **THEN** the resolved title is `bench notes` and `custom_title` is unchanged

### Requirement: Display-cell title truncation
One shared helper SHALL fit a title to a maximum number of Unicode display cells, ending with a single `…` when it cuts. `prompt_title` and the `process_title` labels SHALL use it instead of char counts, keeping their current limits (64 and 48) as cell limits.

#### Scenario: Wide characters
- **WHEN** a title of 40 CJK characters (80 cells) is fitted to 48 cells
- **THEN** the output is at most 48 cells wide and ends with `…`

#### Scenario: Short title unchanged
- **WHEN** a title already fits the limit
- **THEN** it is returned unchanged, with no `…`

### Requirement: Read-only session title command
`jcode session title <SESSION> [--json] [--max-cells <N>]` SHALL print the resolved title for a session id or short name without changing session state. With `--json` it SHALL print `session_id`, `title` and `description` (`plan.user_intention`), each absent value as `null`. `--max-cells` SHALL fit the title with the shared helper.

#### Scenario: JSON output
- **WHEN** the user runs `jcode session title <id> --json` for a session with plan title `terminal-bench: setup` and user intention `Compare harness efficacy`
- **THEN** stdout is JSON with `title` `terminal-bench: setup` and `description` `Compare harness efficacy`

#### Scenario: No plan
- **WHEN** the session has no todo plan
- **THEN** `title` is the first-prompt title and `description` is `null`

#### Scenario: Unknown session
- **WHEN** no session matches `<SESSION>`
- **THEN** the command exits non-zero with an error on stderr and prints nothing on stdout

### Requirement: Herdr tab label uses the resolved title
The dots `to-mux-lib` `session_title` SHALL take the title from `jcode session title <id> --max-cells 30`, and SHALL fall back to the current `meta.title` jq path when the command is missing or fails. `session_label` SHALL print the title alone when a title exists, else the animal name (decision D1).

#### Scenario: Title available
- **WHEN** the command prints `terminal-bench: setup` for session `session_chick_…`
- **THEN** the tab label is `terminal-bench: setup`

#### Scenario: Command fails
- **WHEN** `jcode` is not on `PATH` or the command exits non-zero
- **THEN** the label uses today's `meta.title` value and the `to-herdr` pass still succeeds
