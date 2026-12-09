# Ambient mode

This page explains the concept. It does not list commands.

Source snapshot: working tree on 2026-12-09, branch `main`.

Claim tags:

- **Confirmed**: the linked line shows the behavior.
- **Unconfirmed**: the doc or a comment says it, but this pass found no source line that proves it.
- **Inferred**: a conclusion from linked lines that was not run.

Design intent lives in [AMBIENT_MODE.md, Overview](../../AMBIENT_MODE.md#overview). Where this page and that design doc differ, this page follows the source.

## What it is

Ambient mode is a background loop inside the jcode server. When it is allowed to run, it starts an unattended agent cycle. Each cycle is a fresh agent with an ambient system prompt and a set of ambient tools. The cycle can end with a summary, schedule its own next wake, and request permission for risky actions.

- **Confirmed.** The server creates one runner handle at construction and keeps it in the server struct ([server.rs:662](../../../crates/jcode-app-core/src/server.rs#L662) to [server.rs:667](../../../crates/jcode-app-core/src/server.rs#L667)).
- **Confirmed.** The server spawns the loop as a Tokio task ([server.rs:1081](../../../crates/jcode-app-core/src/server.rs#L1081) to [server.rs:1088](../../../crates/jcode-app-core/src/server.rs#L1088)).
- **Confirmed.** The loop module is `ambient::runner`, declared public in the module root ([ambient.rs:11](../../../crates/jcode-app-core/src/ambient.rs#L11)). Its private siblings are `directives`, `manager`, `paths`, `persistence`, and `prompt`, declared at [ambient.rs:6](../../../crates/jcode-app-core/src/ambient.rs#L6) to [ambient.rs:10](../../../crates/jcode-app-core/src/ambient.rs#L10). `scheduler` is also public at [ambient.rs:12](../../../crates/jcode-app-core/src/ambient.rs#L12).
- **Confirmed.** The status enum has five states: `Idle`, `Running`, `Scheduled`, `Paused`, `Disabled` ([ambient.rs:70](../../../crates/jcode-app-core/src/ambient.rs#L70) to [ambient.rs:83](../../../crates/jcode-app-core/src/ambient.rs#L83)).
- **Confirmed.** The shared types crate holds only usage accounting records: a `UsageSource` enum of `User` or `Ambient`, and a `UsageRecord` with token counts ([lib.rs:6](../../../crates/jcode-ambient-types/src/lib.rs#L6), [lib.rs:12](../../../crates/jcode-ambient-types/src/lib.rs#L12)). It contains no loop logic.
- **Unconfirmed.** Which code reads `UsageRecord` for the adaptive interval was not traced in this pass.

## Enabling and configuration

Ambient mode is off by default. The keys live in the `[ambient]` table of the config file.

- **Confirmed.** `enabled` defaults to `false` ([lib.rs:1334](../../../crates/jcode-config-types/src/lib.rs#L1334)). The struct is at [lib.rs:1306](../../../crates/jcode-config-types/src/lib.rs#L1306).
- **Confirmed.** The environment variable `JCODE_AMBIENT_ENABLED` overrides the file value ([env_overrides.rs:687](../../../crates/jcode-base/src/config/env_overrides.rs#L687)).
- **Confirmed.** A cycle may run only when config `enabled` is true and the status is not `Disabled` ([runner.rs:33](../../../crates/jcode-app-core/src/ambient/runner.rs#L33) to [runner.rs:34](../../../crates/jcode-app-core/src/ambient/runner.rs#L34)).
- **Confirmed.** The server always creates the runner and always spawns the loop, even when ambient is disabled. The comment says this keeps session-targeted scheduled tasks working ([server.rs:660](../../../crates/jcode-app-core/src/server.rs#L660) to [server.rs:661](../../../crates/jcode-app-core/src/server.rs#L661)).
- **Confirmed.** Scheduled items that target a session are still delivered when ambient is disabled. Ready direct items are delivered before the cycle gate, and the cycle gate also requires `ambient_allowed` ([runner.rs:678](../../../crates/jcode-app-core/src/ambient/runner.rs#L678) to [runner.rs:681](../../../crates/jcode-app-core/src/ambient/runner.rs#L681), [runner.rs:667](../../../crates/jcode-app-core/src/ambient/runner.rs#L667)). This is separate from the ambient cycle, which stays off.
- **Confirmed.** A gate test covers the toggle. It writes `enabled` into config, reloads, and checks `ambient_allowed` for each value, and the test's name says it preserves the `Disabled` override ([runner_tests.rs:58](../../../crates/jcode-app-core/src/ambient/runner_tests.rs#L58), [runner_tests.rs:84](../../../crates/jcode-app-core/src/ambient/runner_tests.rs#L84)).

The default config file template lists the same keys ([default_file.rs:842](../../../crates/jcode-base/src/config/default_file.rs#L842) to [default_file.rs:855](../../../crates/jcode-base/src/config/default_file.rs#L855)).

| Key | Default | Where read | Status |
|---|---|---|---|
| `enabled` | `false` | [runner.rs:33](../../../crates/jcode-app-core/src/ambient/runner.rs#L33) | **Confirmed.** Gates every cycle. |
| `provider` | unset | none found | **Unconfirmed.** Only the config struct, the env override ([env_overrides.rs:692](../../../crates/jcode-base/src/config/env_overrides.rs#L692)), and the display summary ([display_summary.rs:315](../../../crates/jcode-base/src/config/display_summary.rs#L315)) touch it. |
| `model` | unset | [runner.rs:437](../../../crates/jcode-app-core/src/ambient/runner.rs#L437) | **Confirmed.** Read only on the scheduled-session path. See Model used. |
| `allow_api_keys` | `false` | none found | **Unconfirmed.** No runtime reader found. The doc describes an opt-in rule that no code enforces ([lib.rs:1314](../../../crates/jcode-config-types/src/lib.rs#L1314)). |
| `api_daily_budget` | unset | none found | **Unconfirmed.** No runtime reader found ([lib.rs:1316](../../../crates/jcode-config-types/src/lib.rs#L1316)). |
| `min_interval_minutes` | `5` | [runner.rs:586](../../../crates/jcode-app-core/src/ambient/runner.rs#L586) | **Confirmed.** Passed to the scheduler. |
| `max_interval_minutes` | `120` | [runner.rs:587](../../../crates/jcode-app-core/src/ambient/runner.rs#L587) | **Confirmed.** Passed to the scheduler. |
| `pause_on_active_session` | `true` | [runner.rs:588](../../../crates/jcode-app-core/src/ambient/runner.rs#L588) | **Confirmed.** Used by [scheduler.rs:250](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L250). |
| `proactive_work` | `true` | none found | **Unconfirmed.** The only runtime field with this name is free text in the cycle result ([ambient.rs:152](../../../crates/jcode-app-core/src/ambient.rs#L152)). The config flag has no reader. |
| `work_branch_prefix` | `"ambient/"` | none found | **Unconfirmed.** The doc says ambient work lands on this branch prefix. No reader found. |
| `visible` | `true` | [runner.rs:880](../../../crates/jcode-app-core/src/ambient/runner.rs#L880) | **Confirmed.** Selects a visible kitty window per cycle. |

Defaults are set at [lib.rs:1339](../../../crates/jcode-config-types/src/lib.rs#L1339) to [lib.rs:1344](../../../crates/jcode-config-types/src/lib.rs#L1344).

Whether a config file edit takes effect without a restart was not checked in this pass. **Unconfirmed.**

## What it runs and when

### The loop

- **Confirmed.** `run_loop` is the loop entry ([runner.rs:555](../../../crates/jcode-app-core/src/ambient/runner.rs#L555)). It marks itself running. If config `enabled` is true, it also starts the IMAP reply loop, but only when email reply, the IMAP host, and email are all set ([runner.rs:565](../../../crates/jcode-app-core/src/ambient/runner.rs#L565) to [runner.rs:570](../../../crates/jcode-app-core/src/ambient/runner.rs#L570)).
- **Confirmed.** Each pass reads state and checks `ambient_allowed` ([runner.rs:600](../../../crates/jcode-app-core/src/ambient/runner.rs#L600) to [runner.rs:602](../../../crates/jcode-app-core/src/ambient/runner.rs#L602)).
- **Confirmed.** If an active user session pauses the scheduler, the status becomes `Paused` and the loop sleeps up to 60 seconds, or until nudged ([runner.rs:604](../../../crates/jcode-app-core/src/ambient/runner.rs#L604) to [runner.rs:621](../../../crates/jcode-app-core/src/ambient/runner.rs#L621)). The pause check is [scheduler.rs:250](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L250) to [scheduler.rs:252](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L252).
- **Confirmed.** Before the run decision, expired permission requests from dead sessions are cleared ([runner.rs:623](../../../crates/jcode-app-core/src/ambient/runner.rs#L623) to [runner.rs:627](../../../crates/jcode-app-core/src/ambient/runner.rs#L627)).
- **Confirmed.** The run decision is `ambient_allowed` and (the manager says to run, or there are pending email directives) ([runner.rs:667](../../../crates/jcode-app-core/src/ambient/runner.rs#L667)). The manager says to run when the status is `Idle`, or when `Scheduled` and the wake time has passed ([manager.rs:36](../../../crates/jcode-app-core/src/ambient/manager.rs#L36) to [manager.rs:47](../../../crates/jcode-app-core/src/ambient/manager.rs#L47)). It never runs when `Disabled` or `Paused` ([manager.rs:41](../../../crates/jcode-app-core/src/ambient/manager.rs#L41) to [manager.rs:42](../../../crates/jcode-app-core/src/ambient/manager.rs#L42)).
- **Confirmed.** When not due, the loop sleeps for the scheduler interval, capped by the next direct-delivery item. It wakes early on a nudge ([runner.rs:683](../../../crates/jcode-app-core/src/ambient/runner.rs#L683) to [runner.rs:712](../../../crates/jcode-app-core/src/ambient/runner.rs#L712)). The interval comes from [scheduler.rs:188](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L188).
- **Confirmed.** A single-cycle lock prevents two instances from running cycles at once ([runner.rs:715](../../../crates/jcode-app-core/src/ambient/runner.rs#L715) to [runner.rs:727](../../../crates/jcode-app-core/src/ambient/runner.rs#L727), [persistence.rs:204](../../../crates/jcode-app-core/src/ambient/persistence.rs#L204), [persistence.rs:212](../../../crates/jcode-app-core/src/ambient/persistence.rs#L212)).
- **Confirmed.** A manual trigger sets an `Idle` or `Scheduled` state back to `Idle` and wakes the loop ([runner.rs:139](../../../crates/jcode-app-core/src/ambient/runner.rs#L139) to [runner.rs:150](../../../crates/jcode-app-core/src/ambient/runner.rs#L150)).

### One cycle

- **Confirmed.** The loop awaits `run_cycle` inline ([runner.rs:733](../../../crates/jcode-app-core/src/ambient/runner.rs#L733)).
- **Confirmed.** `run_cycle` runs in a visible kitty window when `visible` is true ([runner.rs:880](../../../crates/jcode-app-core/src/ambient/runner.rs#L880)). The window runs `jcode ambient run-visible`, titled `🤖 jcode ambient cycle`, with stdin and stdout and stderr discarded ([runner.rs:884](../../../crates/jcode-app-core/src/ambient/runner.rs#L884) to [runner.rs:895](../../../crates/jcode-app-core/src/ambient/runner.rs#L895)). If kitty fails to start, the cycle falls back to headless with a warning ([runner.rs:1088](../../../crates/jcode-app-core/src/ambient/runner.rs#L1088) to [runner.rs:1093](../../../crates/jcode-app-core/src/ambient/runner.rs#L1093)).
- **Confirmed.** Headless, the cycle forks the server's provider ([runner.rs:934](../../../crates/jcode-app-core/src/ambient/runner.rs#L934)), registers the ambient tools ([runner.rs:936](../../../crates/jcode-app-core/src/ambient/runner.rs#L936)), sets the system prompt ([runner.rs:940](../../../crates/jcode-app-core/src/ambient/runner.rs#L940)), and runs once ([runner.rs:955](../../../crates/jcode-app-core/src/ambient/runner.rs#L955)).
- **Confirmed.** The system prompt comes from `build_ambient_system_prompt` ([prompt.rs:276](../../../crates/jcode-app-core/src/ambient/prompt.rs#L276)).
- **Confirmed.** The ambient tools are `end_ambient_cycle` ([tool/ambient.rs:151](../../../crates/jcode-app-core/src/tool/ambient.rs#L151)), `schedule_ambient` ([tool/ambient.rs:303](../../../crates/jcode-app-core/src/tool/ambient.rs#L303)), and `request_permission` ([tool/ambient.rs:553](../../../crates/jcode-app-core/src/tool/ambient.rs#L553)). They are registered in [tool/mod.rs:1681](../../../crates/jcode-app-core/src/tool/mod.rs#L1681).
- **Confirmed.** A cycle is meant to end with `end_ambient_cycle`. If the agent stops without it, the runner sends one continuation message asking it to finish ([runner.rs:970](../../../crates/jcode-app-core/src/ambient/runner.rs#L970) to [runner.rs:982](../../../crates/jcode-app-core/src/ambient/runner.rs#L982)). Then it checks again ([runner.rs:985](../../../crates/jcode-app-core/src/ambient/runner.rs#L985)).
- **Confirmed.** If the continuation also fails to end the cycle, the runner forces an end after two attempts. It unregisters the session and records a fixed summary with zero memories modified ([runner.rs:997](../../../crates/jcode-app-core/src/ambient/runner.rs#L997) to [runner.rs:1005](../../../crates/jcode-app-core/src/ambient/runner.rs#L1005)).
- **Confirmed.** A completed result is recorded to the manager, which enqueues `next_schedule` if present ([runner.rs:749](../../../crates/jcode-app-core/src/ambient/runner.rs#L749) to [runner.rs:751](../../../crates/jcode-app-core/src/ambient/runner.rs#L751), [manager.rs:49](../../../crates/jcode-app-core/src/ambient/manager.rs#L49) to [manager.rs:56](../../../crates/jcode-app-core/src/ambient/manager.rs#L56)). The state is updated and saved ([runner.rs:752](../../../crates/jcode-app-core/src/ambient/runner.rs#L752) to [runner.rs:754](../../../crates/jcode-app-core/src/ambient/runner.rs#L754)).
- **Confirmed.** The cycle then writes a transcript and dispatches a summary through the notifier ([runner.rs:779](../../../crates/jcode-app-core/src/ambient/runner.rs#L779), [runner.rs:782](../../../crates/jcode-app-core/src/ambient/runner.rs#L782)).

The queue of scheduled items, including how `schedule_ambient` fills it and how due items are picked, is described in [schedule.md](schedule.md). This page does not restate it.

### What the cycle is asked to do

- **Unconfirmed.** The doc lists memory gardening, scouting recent sessions, and proactive work ([AMBIENT_MODE.md, Ambient Cycle](../../AMBIENT_MODE.md#ambient-cycle), [AMBIENT_MODE.md, Proactive Work](../../AMBIENT_MODE.md#proactive-work)). The task list lives in the prompt text, which was not read in full. Only the builder signature was confirmed.

## Model used

- **Confirmed.** The server passes its own provider into the loop ([server.rs:1084](../../../crates/jcode-app-core/src/server.rs#L1084)).
- **Confirmed.** A headless cycle forks that provider ([runner.rs:934](../../../crates/jcode-app-core/src/ambient/runner.rs#L934)). The model recorded in the transcript is that provider's current model ([runner.rs:771](../../../crates/jcode-app-core/src/ambient/runner.rs#L771)).
- **Confirmed.** No ambient-specific provider selection was found. The doc's priority chain (OpenAI OAuth, then Anthropic OAuth, then opt-in API keys) is in [AMBIENT_MODE.md, Provider and Model Selection](../../AMBIENT_MODE.md#provider--model-selection). No code implementing that chain was found in this pass. **Unconfirmed.**
- **Confirmed.** The `ambient.model` setting is read in one place: when a scheduled item spawns a child session, its model is `effective_agent_model("ambient", config.ambient.model)` ([runner.rs:436](../../../crates/jcode-app-core/src/ambient/runner.rs#L436) to [runner.rs:439](../../../crates/jcode-app-core/src/ambient/runner.rs#L439)).
- **Inferred.** The main cycle does not read `ambient.model`. Its model is the forked server provider's model. This is the most important open question on this page.

### The `/agents ambient` picker

- **Confirmed.** The `/agents` command parses `ambient` into the Ambient target ([commands.rs:2889](../../../crates/jcode-tui/src/tui/app/commands.rs#L2889), [commands.rs:2901](../../../crates/jcode-tui/src/tui/app/commands.rs#L2901)).
- **Confirmed.** `ambient` is a valid override target for the session ([agent_models.rs:64](../../../crates/jcode-base/src/session/agent_models.rs#L64)). Session overrides are written by [client_actions.rs:256](../../../crates/jcode-app-core/src/server/client_actions.rs#L256) and [client_actions.rs:260](../../../crates/jcode-app-core/src/server/client_actions.rs#L260).
- **Confirmed.** Resolution is session over global ([agent_models.rs:85](../../../crates/jcode-base/src/session/agent_models.rs#L85) to [agent_models.rs:87](../../../crates/jcode-base/src/session/agent_models.rs#L87)).
- **Confirmed.** The global picker path writes the config field `ambient.model` ([helpers.rs:101](../../../crates/jcode-tui/src/tui/app/inline_interactive/helpers.rs#L101)).
- **Unconfirmed.** Which scope the picker uses for each action, and whether a session override reaches the main cycle. The main cycle does not read the session override in the code read here.

Interactive status: the TUI picker is for session and global model choice. Its effect on ambient cycles is not settled by this pass.

## Safety and permissions

Ambient runs under the safety layer. The design overview is in [SAFETY_SYSTEM.md](../../SAFETY_SYSTEM.md). The source behavior below covers only the ambient path.

- **Confirmed.** Every action name is classed into one of two tiers. Names in the auto-allowed list are `AutoAllowed`. Every other name is `RequiresPermission` ([safety.rs:184](../../../crates/jcode-base/src/safety.rs#L184), [safety.rs:229](../../../crates/jcode-base/src/safety.rs#L229) to [safety.rs:236](../../../crates/jcode-base/src/safety.rs#L236)).
- **Confirmed.** The auto-allowed list includes read, glob, grep, ls, memory, todo, conversation search, and session search ([safety.rs:185](../../../crates/jcode-base/src/safety.rs#L185) to [safety.rs:194](../../../crates/jcode-base/src/safety.rs#L194)).
- **Unconfirmed.** The doc's third tier, "always denied" (force push, remote branch delete), has no counterpart in `classify`, and no deny rule was found in `safety.rs`. See [AMBIENT_MODE.md, Safety](../../AMBIENT_MODE.md#safety).
- **Confirmed.** A `request_permission` call queues a request, sends a notification, and marks the session as waiting ([safety.rs:239](../../../crates/jcode-base/src/safety.rs#L239) to [safety.rs:253](../../../crates/jcode-base/src/safety.rs#L253)).
- **Confirmed.** A decision is recorded with `record_decision` ([safety.rs:297](../../../crates/jcode-base/src/safety.rs#L297)). A denial can carry a reason ([safety.rs:123](../../../crates/jcode-base/src/safety.rs#L123)).
- **Confirmed.** The debug socket can approve ([debug_ambient.rs:97](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L97) to [debug_ambient.rs:111](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L111)) or deny ([debug_ambient.rs:113](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L113)) a request. Both record the decision with the source `debug_socket` ([debug_ambient.rs:105](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L105)).
- **Confirmed.** Cycle summaries are dispatched through the notifier ([runner.rs:782](../../../crates/jcode-app-core/src/ambient/runner.rs#L782), [notifications.rs:122](../../../crates/jcode-app-core/src/notifications.rs#L122)). The channels are built from the config, so the enabled set depends on the user's settings. **Unconfirmed.**
- **Unconfirmed.** The doc says ambient commits to a separate branch, never pushes to main, and makes code changes only through a worktree and PR. No code enforcing these rules was found. The `work_branch_prefix` key has no reader. These rules are prompt guidance at best in this pass.
- **Unconfirmed.** The doc says ambient respects `.gitignore` and sensitive-file rules. Not checked.

## Transcripts and state on disk

Ambient storage lives under `~/.jcode/ambient/`.

- **Confirmed.** The directory is created on manager construction ([manager.rs:20](../../../crates/jcode-app-core/src/ambient/manager.rs#L20) to [manager.rs:23](../../../crates/jcode-app-core/src/ambient/manager.rs#L23)). Its path is set at [paths.rs:10](../../../crates/jcode-app-core/src/ambient/paths.rs#L10) to [paths.rs:14](../../../crates/jcode-app-core/src/ambient/paths.rs#L14).

| File | Path defined | What it holds |
|---|---|---|
| `state.json` | [paths.rs:16](../../../crates/jcode-app-core/src/ambient/paths.rs#L16) | Status, last run, last summary, last compactions, last memories modified, and total cycles ([ambient.rs:137](../../../crates/jcode-app-core/src/ambient.rs#L137) to [ambient.rs:144](../../../crates/jcode-app-core/src/ambient.rs#L144)). Loaded at [persistence.rs:19](../../../crates/jcode-app-core/src/ambient/persistence.rs#L19), saved at [persistence.rs:28](../../../crates/jcode-app-core/src/ambient/persistence.rs#L28). |
| `queue.json` | [paths.rs:20](../../../crates/jcode-app-core/src/ambient/paths.rs#L20) | Scheduled queue. See [schedule.md](schedule.md). |
| `ambient.lock` | [paths.rs:24](../../../crates/jcode-app-core/src/ambient/paths.rs#L24) | Single-cycle lock. See [persistence.rs:204](../../../crates/jcode-app-core/src/ambient/persistence.rs#L204). |
| `transcripts/` | [paths.rs:28](../../../crates/jcode-app-core/src/ambient/paths.rs#L28) | One JSON file per completed cycle. |
| `visible_cycle.json` | [ambient.rs:42](../../../crates/jcode-app-core/src/ambient.rs#L42) | Context handed to the visible window. The CLI error for a missing context is at [commands/ambient.rs:30](../../../src/cli/commands/ambient.rs#L30). |
| `usage.json` | [scheduler.rs:52](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L52) | **Confirmed.** Path under `$JCODE_HOME/ambient/`, falling back to the temp dir if the home path fails. `UsageLog` loads it at startup and saves it every `SAVE_INTERVAL` records ([scheduler.rs:36](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L36), [scheduler.rs:56](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L56)). |

Transcripts:

- **Confirmed.** A transcript is written after each completed cycle ([runner.rs:759](../../../crates/jcode-app-core/src/ambient/runner.rs#L759) to [runner.rs:779](../../../crates/jcode-app-core/src/ambient/runner.rs#L779)).
- **Confirmed.** The file is `<timestamp>.json` in the `transcripts` directory, named `%Y-%m-%d-%H%M%S` ([safety.rs:392](../../../crates/jcode-base/src/safety.rs#L392) to [safety.rs:398](../../../crates/jcode-base/src/safety.rs#L398)).
- **Confirmed.** The session id is `ambient_` plus a timestamp ([runner.rs:760](../../../crates/jcode-app-core/src/ambient/runner.rs#L760)).
- **Confirmed.** Fields: session id, start and end times, status, provider, model, actions, pending permission count, summary, compactions, memories modified, and an optional markdown conversation ([safety.rs:161](../../../crates/jcode-base/src/safety.rs#L161) to [safety.rs:177](../../../crates/jcode-base/src/safety.rs#L177)). The conversation field is skipped when absent.
- **Confirmed.** `actions` is always empty when the runner saves ([runner.rs:772](../../../crates/jcode-app-core/src/ambient/runner.rs#L772)). The doc's claim of a full action log in each transcript is not met by this path. See [AMBIENT_MODE.md, Safety](../../AMBIENT_MODE.md#safety).
- **Confirmed.** The transcript status maps the cycle outcome one to one: `Complete`, `Interrupted`, or `Incomplete` ([runner.rs:763](../../../crates/jcode-app-core/src/ambient/runner.rs#L763) to [runner.rs:769](../../../crates/jcode-app-core/src/ambient/runner.rs#L769)).
- **Confirmed.** The conversation markdown is written to disk with the transcript. It can contain anything the agent read during the cycle. This is a privacy consideration, not a bug.
- **Confirmed.** The debug log lists the newest 20 transcripts ([runner.rs:340](../../../crates/jcode-app-core/src/ambient/runner.rs#L340) to [runner.rs:344](../../../crates/jcode-app-core/src/ambient/runner.rs#L344)).
- **Confirmed.** No transcript retention or pruning code was found. The only file removals in the ambient module delete the lock file ([persistence.rs:237](../../../crates/jcode-app-core/src/ambient/persistence.rs#L237), [persistence.rs:246](../../../crates/jcode-app-core/src/ambient/persistence.rs#L246)) and visible-cycle result files ([runner.rs:1040](../../../crates/jcode-app-core/src/ambient/runner.rs#L1040)). Old usage records are pruned on save ([scheduler.rs:133](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L133) to [scheduler.rs:135](../../../crates/jcode-app-core/src/ambient/scheduler.rs#L135)). Transcripts are kept.

Safety state, separate from ambient:

- **Confirmed.** The safety permission queue and decision history are stored under `~/.jcode/safety/` as `queue.json` and `history.json` ([safety.rs:412](../../../crates/jcode-base/src/safety.rs#L412) to [safety.rs:418](../../../crates/jcode-base/src/safety.rs#L418)).

Logs:

- **Unconfirmed.** The doc lists `logs/ambient-YYYY-MM-DD.log` ([AMBIENT_MODE.md, Storage](../../AMBIENT_MODE.md#storage)). This pass did not check the logging module, so the file name and rotation are not confirmed.

## How a user observes or stops it

### Observe

- **Confirmed.** CLI subcommands are `status`, `log`, `trigger`, `stop`, and a hidden `run-visible` ([args_management.rs:170](../../../src/cli/args_management.rs#L170) to [args_management.rs:182](../../../src/cli/args_management.rs#L182)).
- **Confirmed.** CLI subcommands `status`, `log`, `trigger`, and `stop` forward to a debug socket command ([commands/ambient.rs:15](../../../src/cli/commands/ambient.rs#L15) to [commands/ambient.rs:18](../../../src/cli/commands/ambient.rs#L18)). The hidden `run-visible` subcommand does not use the debug socket. It calls `run_ambient_visible` ([commands/ambient.rs:19](../../../src/cli/commands/ambient.rs#L19)).
- **Confirmed.** Debug socket commands: `ambient:status` ([debug_ambient.rs:11](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L11)), `ambient:queue` ([debug_ambient.rs:25](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L25)), `ambient:trigger` ([debug_ambient.rs:34](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L34)), `ambient:log` ([debug_ambient.rs:44](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L44)), `ambient:permissions` ([debug_ambient.rs:53](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L53)), `ambient:start` ([debug_ambient.rs:145](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L145)), `ambient:stop` ([debug_ambient.rs:135](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L135)), and `ambient:help` ([debug_ambient.rs:158](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L158)).
- **Confirmed.** The TUI info widget reads ambient status through `gather_ambient_info` ([tui_state.rs:1815](../../../crates/jcode-tui/src/tui/app/tui_state.rs#L1815)). Widget layout was not checked.
- **Confirmed.** Pending permission requests can be listed, approved, or denied from the debug socket (see Safety).

### Stop and start

- **Confirmed.** Stop sets the status to `Disabled`, saves state, and wakes the loop ([runner.rs:153](../../../crates/jcode-app-core/src/ambient/runner.rs#L153) to [runner.rs:158](../../../crates/jcode-app-core/src/ambient/runner.rs#L158)). The debug socket calls it at [debug_ambient.rs:135](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L135). An e2e test asserts that stop sets `Disabled` and leaves no active runner ([tests/e2e/ambient.rs:436](../../../tests/e2e/ambient.rs#L436) to [tests/e2e/ambient.rs:445](../../../tests/e2e/ambient.rs#L445)).
- **Inferred.** Stop does not cancel a cycle already running. The loop awaits `run_cycle` inline ([runner.rs:733](../../../crates/jcode-app-core/src/ambient/runner.rs#L733)), so it sees the new state only after the cycle returns. Not tested at runtime.
- **Confirmed.** Start resets the status to `Idle` and spawns a new loop, unless one is already running ([runner.rs:163](../../../crates/jcode-app-core/src/ambient/runner.rs#L163) to [runner.rs:177](../../../crates/jcode-app-core/src/ambient/runner.rs#L177)). The debug socket calls it at [debug_ambient.rs:147](../../../crates/jcode-app-core/src/server/debug_ambient.rs#L147).
- **Inferred.** The loop does not return when the status is `Disabled`. No `break` or `return` on that path was found, and the loop sleeps instead ([runner.rs:602](../../../crates/jcode-app-core/src/ambient/runner.rs#L602), [runner.rs:683](../../../crates/jcode-app-core/src/ambient/runner.rs#L683) to [runner.rs:712](../../../crates/jcode-app-core/src/ambient/runner.rs#L712)). A runner test starts the loop with ambient disabled and expects it to run idle ([runner_tests.rs:113](../../../crates/jcode-app-core/src/ambient/runner_tests.rs#L113) to [runner_tests.rs:114](../../../crates/jcode-app-core/src/ambient/runner_tests.rs#L114)). This supports the reading but does not prove it. The comment on `start` says the loop exits on `Disabled` ([runner.rs:161](../../../crates/jcode-app-core/src/ambient/runner.rs#L161) to [runner.rs:162](../../../crates/jcode-app-core/src/ambient/runner.rs#L162)). That comment does not match the code.
- **Confirmed.** State is loaded from disk when the runner is constructed, with no status reset on that path ([runner.rs:67](../../../crates/jcode-app-core/src/ambient/runner.rs#L67)). A persisted `Disabled` therefore loads back as `Disabled`. Startup does not call `start()`, so nothing resets it there. No restart was run to confirm this.

## Open questions

1. Does `[ambient] model` reach main cycles, or only scheduled child sessions ([runner.rs:437](../../../crates/jcode-app-core/src/ambient/runner.rs#L437))? The source says the latter. This matters for the `/agents ambient` picker.
2. Five config keys have no runtime reader: `allow_api_keys`, `api_daily_budget`, `provider`, `proactive_work`, and `work_branch_prefix`. Either wire them or document them as inert.
3. The provider priority chain and API-key opt-in in the design doc have no matching code in this pass.
4. The "always denied" safety tier and the branch and PR rules have no matching code.
5. Saved transcripts never fill `actions` ([runner.rs:772](../../../crates/jcode-app-core/src/ambient/runner.rs#L772)).
6. The `start` comment says the loop exits on `Disabled`, but it does not ([runner.rs:161](../../../crates/jcode-app-core/src/ambient/runner.rs#L161)).
7. Stop during a running cycle: the code suggests the cycle completes first. Needs a runtime test.
8. `logs/ambient-*.log`: no writer found in the ambient or logging modules. The file name and rotation stay **Unconfirmed**.
