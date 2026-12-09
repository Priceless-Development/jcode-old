# Jcode slash commands: where each one lives

Each entry links to the code that handles it. Items marked **Not read** still need a source read.

## Prompt-driven commands

### /improve
Resumable improvement loop for a repo with a clear focus. Has a plan-only mode.

- **Where:** [commands_improve.rs:115](../crates/jcode-tui/src/tui/app/commands_improve.rs#L115) `build_improve_prompt`, [commands_improve.rs:601](../crates/jcode-tui/src/tui/app/commands_improve.rs#L601) `handle_improve_command_local`
- **Phases:** Not read in detail
- **Assumes:** A repo with a clear focus
- **Prompt or agent:** Improve prompt from `build_improve_prompt`

### /refactor
Resumable improvement loop aimed at refactoring. Uses the same prompt builder as `/improve`.

- **Where:** [commands_improve.rs:115](../crates/jcode-tui/src/tui/app/commands_improve.rs#L115) `build_improve_prompt`, [commands_improve.rs:698](../crates/jcode-tui/src/tui/app/commands_improve.rs#L698) `handle_refactor_command_local`
- **Phases:** Not read in detail
- **Assumes:** A repo with a clear focus
- **Prompt or agent:** Improve prompt from `build_improve_prompt`

### /plan
One-shot planning. Writes a plan and never edits files.

- **Where:** [commands_plan.rs:27](../crates/jcode-tui/src/tui/app/commands_plan.rs#L27) `build_plan_prompt`, [commands_plan.rs:64](../crates/jcode-tui/src/tui/app/commands_plan.rs#L64) `handle_plan_command_local`
- **Phases:** Produce a plan, then stop
- **Assumes:** Nothing is edited
- **Prompt or agent:** Plan prompt from `build_plan_prompt`

### /test
Verification orchestrator. Builds a verification plan for a claim, then runs it.

- **Where:** [commands.rs:2467](../crates/jcode-tui/src/tui/app/commands.rs#L2467) `handle_test_command`, [commands.rs:2507](../crates/jcode-tui/src/tui/app/commands.rs#L2507) `build_test_verification_prompt`
- **Phases:** Build a plan for the claim, then run it. Remaining steps not read.
- **Assumes:** The claim can be checked by running commands
- **Prompt or agent:** Verification prompt from `build_test_verification_prompt`

### /overnight
Long unattended run driven by a coordinator prompt. Keeps a progress card and has a handoff-ready prompt.

- **Where:** [commands_overnight.rs:15](../crates/jcode-tui/src/tui/app/commands_overnight.rs#L15) `handle_overnight_command`, [prompts.rs:89](../crates/jcode-overnight-core/src/prompts.rs#L89) `build_coordinator_prompt`, [prompts.rs:220](../crates/jcode-overnight-core/src/prompts.rs#L220) `build_handoff_ready_prompt`, [overnight.rs:856](../crates/jcode-app-core/src/overnight.rs#L856) `build_progress_card`
- **Phases:** The coordinator loop calls `build_coordinator_prompt` ([overnight.rs:261](../crates/jcode-app-core/src/overnight.rs#L261)). Full phase text not read.
- **Assumes:** Unattended operation for a long run
- **Prompt or agent:** Coordinator agent, handoff prompt, progress card

### /judge
Read-only review. The judge analyzes and does not edit.

- **Where:** [commands_review.rs:1037](../crates/jcode-tui/src/tui/app/commands_review.rs#L1037) `handle_judge_command_local`, [commands_review.rs:8](../crates/jcode-tui/src/tui/app/commands_review.rs#L8) `review_session_read_only_guardrails`
- **Phases:** Not read in detail
- **Assumes:** No edits to the session's work
- **Prompt or agent:** Read-only guardrails

### /review
Read-only review of a session.

- **Where:** [commands_review.rs:962](../crates/jcode-tui/src/tui/app/commands_review.rs#L962) `handle_review_command_local`
- **Phases:** Not read in detail
- **Assumes:** No edits. Whether this handler uses the guardrails function is not confirmed.
- **Prompt or agent:** Not confirmed

### /autoreview
Probably the review version of `/autojudge`. Not verified.

- **Where:** [commands_review.rs:984](../crates/jcode-tui/src/tui/app/commands_review.rs#L984) `handle_autoreview_command_local`
- **Phases:** **Not read**
- **Assumes:** **Not read**
- **Prompt or agent:** **Not read**

### /autojudge
Judge that runs alongside a parent session and sends it `CONTINUE:` directives.

- **Where:** [commands_review.rs:516](../crates/jcode-tui/src/tui/app/commands_review.rs#L516) `build_autojudge_startup_message`
- **Phases:** The judge emits `CONTINUE:` directives to the parent session
- **Assumes:** A parent session is running and reads the directives
- **Prompt or agent:** Autojudge startup message

### /merge
Merges the current branch into `main` or `master`. Does not push.

- **Where:** [commands.rs:1991](../crates/jcode-tui/src/tui/app/commands.rs#L1991) `build_merge_prompt`, [commands.rs:2089](../crates/jcode-tui/src/tui/app/commands.rs#L2089) `handle_merge_command_local`
- **Phases:**
  1. Inspect the repo, status, worktrees, and any operation in progress
  2. Pick the destination (`main` or `master`)
  3. Record the source branch and both commit IDs
  4. Validate
  5. Recheck, switch, and run `git merge --no-edit`
  6. Validate the result and verify the source is an ancestor of HEAD
- **Assumes:** Clean tree, no operation in progress, destination not checked out in another worktree
- **Stops:** On dirty state, conflicts, or failed validation. Aborts its own merge on conflict.
- **Never:** Resets, rebases, squashes, force-updates, pushes, or deletes branches
- **Prompt or agent:** Merge prompt

### /merge-remote-release
Merge, then push, tag, and trigger a remote release.

- **Where:** [commands.rs:2008](../crates/jcode-tui/src/tui/app/commands.rs#L2008) `build_merge_remote_release_prompt`, [commands.rs:2214](../crates/jcode-tui/src/tui/app/commands.rs#L2214) `handle_merge_remote_release_command_local`, [commands_release_prompts.rs:35](../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35) `build_remote_release_prompt`
- **Phases:**
  1. Merge (same rules as `/merge`)
  2. Create logical commits
  3. Push
  4. Tag and trigger the release
- **Assumes:** A remote release pipeline exists
- **Stops:** If the merge phase stops for any reason, or if the push fails before tagging. Never force-pushes.
- **Prompt or agent:** Merge-remote-release prompt, remote release prompt

### /remote-release
Release through the remote pipeline, without a merge step.

- **Where:** [commands.rs:1542](../crates/jcode-tui/src/tui/app/commands.rs#L1542) dispatch to `handle_remote_release_command_local`, [commands_release_prompts.rs:35](../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35) `build_remote_release_prompt`
- **Phases:** Release prompt. Full text not read.
- **Assumes:** A remote release pipeline exists
- **Prompt or agent:** Remote release prompt

### /triage
Triage and fix open GitHub issues.

- **Where:** [commands.rs:2040](../crates/jcode-tui/src/tui/app/commands.rs#L2040) `build_triage_prompt`, [commands.rs:2066](../crates/jcode-tui/src/tui/app/commands.rs#L2066) `handle_triage_command_local`
- **Phases:**
  1. Collect open issues with `gh`
  2. Classify each into one bucket: auto-fix, needs-info, needs-human, duplicate, or question
  3. Fix auto-fix issues with a test and a `fix: … (fixes #n)` commit
  4. Report a table of results
- **Assumes:** `gh` is authenticated. Labels already exist. Repo norms allow the chosen branch or commit style.
- **Spawns:** Swarm workers when there are more than about 3 auto-fix issues
- **Rules:** Never closes as wontfix without confirmation. Every public reply carries an agent attribution line.
- **Prompt or agent:** Triage prompt, optional swarm workers

## State and server-driven commands

### /agents
Configures the agent for each role.

- **Where:** [commands.rs:3110](../crates/jcode-tui/src/tui/app/commands.rs#L3110) `handle_agents_command`
- **Phases:** Not applicable
- **Assumes:** Roles are `swarm`, `review`, `judge`, `memory`, or `ambient`
- **Prompt or agent:** Per-role session and global overrides

### /subagent
Starts a subagent on a prompt. Remote mode only.

- **Where:** [commands.rs:688](../crates/jcode-tui/src/tui/app/commands.rs#L688) `handle_subagent_command`
- **Phases:** Not read
- **Assumes:** Remote mode with a live server connection. Refuses otherwise.
- **Usage:** `/subagent [--type <kind>] [--model <name>] [--continue <session_id>] <prompt>`
- **Prompt or agent:** The subagent, started on the server

### /subagent-model
Sets the model used for subagents. Remote mode only.

- **Where:** [commands.rs:642](../crates/jcode-tui/src/tui/app/commands.rs#L642) `handle_subagent_model_command`
- **Phases:** Not read
- **Assumes:** Remote mode with a live server connection
- **Prompt or agent:** **Not read**

### /swarm-prompt
Overrides the swarm prompt from a file.

- **Where:** [commands.rs:2936](../crates/jcode-tui/src/tui/app/commands.rs#L2936) `handle_swarm_prompt_command`
- **Phases:** Not applicable
- **Assumes:** An override file exists in one of the locations below
- **Lookup order:**
  1. `./.jcode/swarm-prompt.md`
  2. `~/.jcode/swarm-prompt.md`
  3. Built-in default

### /catchup
Catches up on work from other sessions. Opens a picker, or takes the next candidate.

- **Where:** [commands.rs:1276](../crates/jcode-tui/src/tui/app/commands.rs#L1276) `handle_catchup_command`
- **Phases:**
  - `""`, `list`, or `show`: open a picker
  - `next`: take the first candidate
- **Assumes:** A connected shared server session. Refuses `next` while the agent is busy.
- **Subcommands beyond these:** **Not read**
- **Prompt or agent:** Picker, or the candidate session

### /transfer
Transfers the active remote session. Server side not read.

- **Where:** [commands.rs:523](../crates/jcode-tui/src/tui/app/commands.rs#L523) `handle_transfer_command_local`, [client_actions.rs:818](../crates/jcode-app-core/src/server/client_actions.rs#L818) `handle_transfer` (server)
- **Phases:** Not read
- **Assumes:** An active remote session
- **Prompt or agent:** Server handler. **Not read.**

### /initiatives
Lists, shows, and resumes initiatives.

- **Where:** [commands.rs:2351](../crates/jcode-tui/src/tui/app/commands.rs#L2351) initiatives parser
- **Subcommands:**
  - `/initiatives`: list
  - `/initiatives resume`: resume
  - `/initiatives show <id>`: show one
  - Others: **Not read**
- **Prompt or agent:** Not read

### /workspace
Workspace layout and splitting. Subcommand: `split`.

- **Where:** [commands_dispatch.rs:177](../crates/jcode-tui/src/tui/app/commands_dispatch.rs#L177) dispatch, [workspace.rs:45](../crates/jcode-tui/src/tui/app/remote/workspace.rs#L45) `handle_workspace_command` (not confirmed as the handler)
- **Phases:** Handler **not read**
- **Assumes:** **Not read**
- **Note:** The command is `/workspace`, singular.

### /remote
Access Jcode from another device through Jcode Cloud. Early access.

- **Where:** [commands_remote.rs:25](../crates/jcode-tui/src/tui/app/commands_remote.rs#L25) `handle_remote_command`, [control.rs:36](../crates/jcode-base/src/gateway/control.rs#L36) `parse_remote_command`
- **Subcommands:**
  - `/remote` or `/remote cloud`: activate or manage Jcode Cloud
  - `/remote status`: gateway state, dial address, paired devices
  - Pairing, device revocation, gateway toggle
- **Assumes:** A Jcode account. Cloud is in early access.
- **Prompt or agent:** None. Drives gateway control functions.

### /cloud
Cloud runtime and session movement, in the TUI and the CLI.

- **Where:** CLI implementation in [src/cli/](../src/cli/) (`cloud_move.rs`, `cloud_runtime.rs`, `cloud_env.rs`, `cloud_ephemeral.rs`)
- **Phases:** **Not read**
- **Assumes:** **Not read**

### /dictate
Voice dictation. Alias `/dictation`. Configured under `[dictation]` in `~/.jcode/config.toml`.

- **Where:** [commands.rs:2638](../crates/jcode-tui/src/tui/app/commands.rs#L2638) `handle_dictation_command`, [dictation.rs:53](../crates/jcode-tui/src/tui/app/dictation.rs#L53) `handle_dictation_trigger`
- **Phases:** Trigger, capture, then return text
- **Assumes:** `[dictation]` is configured: command, mode, hotkey, timeout
- **Prompt or agent:** None

## Skills

Skills are not hard-coded commands. These entries describe the sections each skill's document uses.

### /pr
Skill that writes a PR body. Has no phases. Its output is a document with three sections.

- **Where:** [SKILL.md](../../.agents/skills/pr/SKILL.md)
- **Sections:**
  - **Summary:** The smallest view that makes the key point. Options are pseudocode, call tree, component tree, file tree, Mermaid diagram, diff, or a full code block. Keep prose brief and use the domain terms from `GLOSSARY.md`.
  - **Evidence:** A before and after. Screenshots are the strongest form, then execution output such as failing and passing tests.
  - **Merge Danger:** **Door** (one-way or two-way) and **Blast Radius** (one word), with optional notes on the ramifications of merging.

### /handoff
Skill that compacts the current conversation into a handoff document for a fresh agent. Has no phases. Its output is a document saved outside the workspace.

- **Where:** [SKILL.md](../../.agents/skills/handoff/SKILL.md)
- **Output location:** The OS temp directory (`$TMPDIR`, else `/tmp`, or `%TEMP%` on Windows). Not the workspace.
- **Sections:**
  - **Conversation summary:** Enough for a fresh agent to continue the work. The skill does not fix headings for this part.
  - **Suggested skills:** Required. Names the skills the next agent should call.
  - **References:** Points to specs, plans, ADRs, issues, commits, and diffs by path or URL instead of copying them.
- **Rules:** Redact API keys, passwords, and personal data. If the user passes arguments, tailor the document to that next-session focus.
- **Trigger:** Runs only when the user invokes it (`disable-model-invocation: true`).

---

**Not read yet:** `/autoreview` body, `/subagent-model` body, `/transfer` server side, `/cloud` internals, `/workspace` handler, `/initiatives` subcommands beyond resume and show, `/catchup` subcommands beyond the basics, full `/overnight` phase text, and the bodies of `/improve`, `/judge`, `/review`, and `/remote-release`.
