# run-reasoning-effort Specification

## Purpose

TBD - created by archiving change session-title-and-run-effort. Update Purpose after archive.

## Requirements

### Requirement: Per-run reasoning effort flag
`jcode run` SHALL accept `--effort <LEVEL>` and apply it through `Agent::set_reasoning_effort` after the provider is set up and any `--resume` session is restored, before the first turn. A level the active provider rejects SHALL make the command exit non-zero with the provider's error before any model request. Jcode SHALL NOT add a separate validation table.

#### Scenario: Valid level
- **WHEN** the user runs `jcode run --effort medium "<msg>"` on a route whose ladder contains `medium`
- **THEN** the request is sent with reasoning effort `medium`

#### Scenario: Invalid level
- **WHEN** the user runs `jcode run --effort xhigh "<msg>"` on a route whose ladder lacks `xhigh`
- **THEN** the command exits non-zero with the provider's error and sends no request

### Requirement: Effort reported in machine output
The `jcode run --json` result and the `--ndjson` `done` event SHALL contain `reasoning_effort`, the provider's effective effort for the run, or `null` when the provider has none.

#### Scenario: JSON result with flag
- **WHEN** the user runs `jcode run --effort medium --json "<msg>"` and the run succeeds
- **THEN** the result contains `"reasoning_effort": "medium"`

#### Scenario: Configured default without flag
- **WHEN** the user runs `jcode run --ndjson "<msg>"` on a route with configured effort `high`
- **THEN** the `done` event contains `"reasoning_effort": "high"`
