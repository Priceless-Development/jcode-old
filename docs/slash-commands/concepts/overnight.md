# Overnight runs

This page explains how an overnight run works. It does not list command syntax beyond what is needed to follow the flow.

## Purpose

An overnight run gives Jcode a fixed window, ending at a target wake time, to keep working on a mission while the user is away. The coordinator picks bounded, verifiable tasks, records each one as a task card, and keeps a review page current. The review page must explain what happened by the wake time ([prompts.rs:100](../../../crates/jcode-overnight-core/src/prompts.rs#L100)). The coordinator is told to prefer verified, low-risk progress ([prompts.rs:106](../../../crates/jcode-overnight-core/src/prompts.rs#L106)).

A run is driven in one of two ways.

| Path | Started from | Turns run in | What keeps it going |
| --- | --- | --- | --- |
| Visible current session | TUI `/overnight` ([commands_overnight.rs:43](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L43)) | The session the user is looking at | The TUI auto-poke guard ([commands_overnight.rs:313](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L313)) |
| Supervised coordinator | Server `overnight` command ([runtime_special_commands.rs:343](../../../crates/jcode-app-core/src/server/runtime_special_commands.rs#L343)) | A new child session | The supervisor loop ([overnight.rs:231](../../../crates/jcode-app-core/src/overnight.rs#L231)) |

## Manifest

Each run has one manifest, `manifest.json`. It holds the run identity, the coordinator session, the timing, the status, and the paths to every other run file ([lib.rs:48](../../../crates/jcode-overnight-core/src/lib.rs#L48)). Both paths build it with the same function ([overnight.rs:55](../../../crates/jcode-app-core/src/overnight.rs#L55)).

- Target wake: start time plus the requested duration ([overnight.rs:59](../../../crates/jcode-app-core/src/overnight.rs#L59)).
- Handoff: starts at the smaller of 30 minutes and a quarter of the duration before the target ([overnight.rs:60](../../../crates/jcode-app-core/src/overnight.rs#L60)).
- Post-wake grace: lasts two hours past the target ([overnight.rs:61](../../../crates/jcode-app-core/src/overnight.rs#L61)).
- Duration: a bare number means hours ([lib.rs:344](../../../crates/jcode-overnight-core/src/lib.rs#L344)). The accepted range is one minute to 72 hours ([lib.rs:361](../../../crates/jcode-overnight-core/src/lib.rs#L361), [lib.rs:362](../../../crates/jcode-overnight-core/src/lib.rs#L362)).
- Status: `running`, `cancel requested`, `completed`, or `failed` ([lib.rs:29](../../../crates/jcode-overnight-core/src/lib.rs#L29)).

The manifest is saved when the run starts ([overnight.rs:130](../../../crates/jcode-app-core/src/overnight.rs#L130)). Later status changes save it again through [save_manifest](../../../crates/jcode-app-core/src/overnight.rs#L732).

## Run loop

### Entry points

The TUI handler parses the command and dispatches it ([commands_overnight.rs:15](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L15)). A start call sets `use_current_session` to true ([commands_overnight.rs:43](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L43)). The launch returns an initial prompt, which is sent as a visible turn in the current session ([commands_overnight.rs:50](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L50), [commands_overnight.rs:54](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L54)). In remote mode the prompt is queued instead ([commands_overnight.rs:73](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L73)).

The server handler refuses to start a second run while one is active in the same session ([runtime_special_commands.rs:325](../../../crates/jcode-app-core/src/server/runtime_special_commands.rs#L325)). It then starts a supervised coordinator in a child session ([runtime_special_commands.rs:343](../../../crates/jcode-app-core/src/server/runtime_special_commands.rs#L343)).

### Supervised coordinator (server path)

The supervisor runs these steps in order.

1. Preflight: it records a start event, gathers the preflight, writes `preflight.json`, and records a completion event ([overnight.rs:238](../../../crates/jcode-app-core/src/overnight.rs#L238) to [overnight.rs:253](../../../crates/jcode-app-core/src/overnight.rs#L253)).
2. Coordinator: it creates the agent and sends the coordinator prompt as the first turn ([overnight.rs:260](../../../crates/jcode-app-core/src/overnight.rs#L260), [overnight.rs:261](../../../crates/jcode-app-core/src/overnight.rs#L261)). The prompt sets the mission, the operating contract, and the first steps ([prompts.rs:89](../../../crates/jcode-overnight-core/src/prompts.rs#L89)).
3. Loop top: the manifest is reloaded from disk on every pass ([overnight.rs:267](../../../crates/jcode-app-core/src/overnight.rs#L267)). A cancel request seen here ends the run before the next turn ([overnight.rs:268](../../../crates/jcode-app-core/src/overnight.rs#L268) to [overnight.rs:281](../../../crates/jcode-app-core/src/overnight.rs#L281)).
4. Handoff: once handoff time is reached and the target has not passed, the handoff prompt is sent one time ([overnight.rs:285](../../../crates/jcode-app-core/src/overnight.rs#L285) to [overnight.rs:295](../../../crates/jcode-app-core/src/overnight.rs#L295)). The handoff prompt asks for a clear state of the current task, validation, risks, and next steps ([prompts.rs:220](../../../crates/jcode-overnight-core/src/prompts.rs#L220)).
5. Turn: one coordinator turn runs with resource samples and long-turn notices ([overnight.rs:306](../../../crates/jcode-app-core/src/overnight.rs#L306), [overnight.rs:384](../../../crates/jcode-app-core/src/overnight.rs#L384)).
6. After the turn: the manifest is reloaded again. A cancel request ends the run here too ([overnight.rs:317](../../../crates/jcode-app-core/src/overnight.rs#L317) to [overnight.rs:325](../../../crates/jcode-app-core/src/overnight.rs#L325)).
7. Target reached: the supervisor first requests the morning report and stamps `morning_report_posted_at` ([overnight.rs:328](../../../crates/jcode-app-core/src/overnight.rs#L328) to [overnight.rs:343](../../../crates/jcode-app-core/src/overnight.rs#L343)). It then allows post-wake continuation until the grace window ends ([overnight.rs:345](../../../crates/jcode-app-core/src/overnight.rs#L345) to [overnight.rs:355](../../../crates/jcode-app-core/src/overnight.rs#L355)). It sends one final wrap-up ([overnight.rs:357](../../../crates/jcode-app-core/src/overnight.rs#L357) to [overnight.rs:368](../../../crates/jcode-app-core/src/overnight.rs#L368)). Then it marks the run completed ([overnight.rs:370](../../../crates/jcode-app-core/src/overnight.rs#L370) to [overnight.rs:375](../../../crates/jcode-app-core/src/overnight.rs#L375)).
8. Before the target: each finished turn gets the continuation prompt ([overnight.rs:378](../../../crates/jcode-app-core/src/overnight.rs#L378)). That prompt tells the coordinator to pick another verifiable task if the current one is done ([prompts.rs:214](../../../crates/jcode-overnight-core/src/prompts.rs#L214)).

The loop does not sleep between turns. Its only timers are the resource sample every five minutes ([overnight.rs:31](../../../crates/jcode-app-core/src/overnight.rs#L31)) and the long-turn notice every thirty minutes ([overnight.rs:32](../../../crates/jcode-app-core/src/overnight.rs#L32)), both checked while a turn is running ([overnight.rs:390](../../../crates/jcode-app-core/src/overnight.rs#L390) to [overnight.rs:427](../../../crates/jcode-app-core/src/overnight.rs#L427)).

If the supervisor returns an error, the run is marked failed and a failure event is recorded ([overnight.rs:203](../../../crates/jcode-app-core/src/overnight.rs#L203) to [overnight.rs:213](../../../crates/jcode-app-core/src/overnight.rs#L213)).

The morning report stamp is written when the request is sent, not when the coordinator finishes the report ([overnight.rs:331](../../../crates/jcode-app-core/src/overnight.rs#L331)).

### Visible current session (TUI path)

The current session becomes the coordinator. The visible-session prompt states that no hidden supervisor loop runs, so the coordinator must check the wake time itself, post the morning report, and check for cancellation before each new task ([prompts.rs:161](../../../crates/jcode-overnight-core/src/prompts.rs#L161)). The prompt names the manifest path for that check ([prompts.rs:182](../../../crates/jcode-overnight-core/src/prompts.rs#L182)).

The TUI supplies the loop instead. After each response, it checks whether to send another poke, in remote mode ([input.rs:1449](../../../crates/jcode-tui/src/tui/app/input.rs#L1449)) and in local mode ([input.rs:1453](../../../crates/jcode-tui/src/tui/app/input.rs#L1453)).

### Auto-poke guard

- Start: the guard is enabled with fresh counters ([commands_overnight.rs:282](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L282) to [commands_overnight.rs:296](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L296)).
- Run status: it stops when the run is no longer running ([commands_overnight.rs:330](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L330) to [commands_overnight.rs:341](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L341)) or when cancellation is requested ([commands_overnight.rs:342](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L342) to [commands_overnight.rs:348](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L348)).
- Progress: a fingerprint covers the manifest, events, task cards, session message count, review notes time, and validation file count ([commands_overnight.rs:508](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L508) to [commands_overnight.rs:528](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L528)). A turn that leaves it unchanged counts as stalled ([commands_overnight.rs:350](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L350) to [commands_overnight.rs:356](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L356)).
- Stall limit: three stalled turns stop the guard ([commands_overnight.rs:11](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L11), [commands_overnight.rs:359](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L359)).
- Budget: see [unattended limits](#unattended-limits).
- Phase: each poke is chosen by phase ([commands_overnight.rs:384](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L384), [commands_overnight.rs:432](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L432)). A stall triggers one diagnostic poke first ([commands_overnight.rs:437](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L437)). After the grace window the guard sends the final wrap-up once ([commands_overnight.rs:440](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L440) to [commands_overnight.rs:446](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L446)).
- Message: each poke names the run ID and the manifest, review notes, task cards, and validation paths ([commands_overnight.rs:481](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L481) to [commands_overnight.rs:493](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L493)).
- Error limit: the guard checks `error_turns` against a limit of two ([commands_overnight.rs:368](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L368)). Current behavior: the counter is only reset to zero and never incremented ([commands_overnight.rs:291](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L291), [commands_overnight.rs:627](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L627)), so this limit does not trip.
- Non-retryable errors: a provider error that retrying will not fix stops the guard ([commands_overnight.rs:299](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L299) to [commands_overnight.rs:310](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L310)). The callers are [model_context.rs:1339](../../../crates/jcode-tui/src/tui/app/model_context.rs#L1339) and [server_events.rs:1411](../../../crates/jcode-tui/src/tui/app/remote/server_events.rs#L1411). The status in the manifest does not change.

## Progress card

The progress card is rebuilt from disk each time it is needed. It reads the events, the preflight, and the task cards ([overnight.rs:856](../../../crates/jcode-app-core/src/overnight.rs#L856) to [overnight.rs:867](../../../crates/jcode-app-core/src/overnight.rs#L867)), then serializes them as JSON ([overnight.rs:846](../../../crates/jcode-app-core/src/overnight.rs#L846) to [overnight.rs:848](../../../crates/jcode-app-core/src/overnight.rs#L848)).

The TUI keeps one card per run and replaces it in place ([state_ui_messages.rs:502](../../../crates/jcode-tui/src/tui/app/state_ui_messages.rs#L502) to [state_ui_messages.rs:521](../../../crates/jcode-tui/src/tui/app/state_ui_messages.rs#L521)). It refreshes on a five second interval ([state_ui_messages.rs:18](../../../crates/jcode-tui/src/tui/app/state_ui_messages.rs#L18), [state_ui_messages.rs:523](../../../crates/jcode-tui/src/tui/app/state_ui_messages.rs#L523)).

Fields include:

- Phase, from [overnight_phase](../../../crates/jcode-overnight-core/src/prompts.rs#L7). It returns completed, failed, cancelling, running, wind-down, morning report, post-wake, or finalizing ([prompts.rs:9](../../../crates/jcode-overnight-core/src/prompts.rs#L9) to [prompts.rs:22](../../../crates/jcode-overnight-core/src/prompts.rs#L22)). The card reads it at [lib.rs:834](../../../crates/jcode-overnight-core/src/lib.rs#L834).
- Progress percent: elapsed time over target time, capped at 100 ([lib.rs:798](../../../crates/jcode-overnight-core/src/lib.rs#L798)).
- Time relation, last activity, and next prompt ([lib.rs:841](../../../crates/jcode-overnight-core/src/lib.rs#L841) to [lib.rs:843](../../../crates/jcode-overnight-core/src/lib.rs#L843)).
- Usage risk, usage projection, and resources summary ([lib.rs:844](../../../crates/jcode-overnight-core/src/lib.rs#L844) to [lib.rs:851](../../../crates/jcode-overnight-core/src/lib.rs#L851)).
- Latest meaningful event ([lib.rs:799](../../../crates/jcode-overnight-core/src/lib.rs#L799) to [lib.rs:803](../../../crates/jcode-overnight-core/src/lib.rs#L803)).
- Task counts and the active task title ([lib.rs:854](../../../crates/jcode-overnight-core/src/lib.rs#L854), [lib.rs:855](../../../crates/jcode-overnight-core/src/lib.rs#L855)).
- Paths to the review page, log, and run folder ([lib.rs:856](../../../crates/jcode-overnight-core/src/lib.rs#L856) to [lib.rs:858](../../../crates/jcode-overnight-core/src/lib.rs#L858)).

Without a preflight or a resource sample, the resources and usage rows read pending ([lib.rs:813](../../../crates/jcode-overnight-core/src/lib.rs#L813), [lib.rs:822](../../../crates/jcode-overnight-core/src/lib.rs#L822)). Only the supervisor writes resource samples ([overnight.rs:407](../../../crates/jcode-app-core/src/overnight.rs#L407) to [overnight.rs:415](../../../crates/jcode-app-core/src/overnight.rs#L415)). Reading the code, a TUI-started run therefore keeps those two rows at pending. This is an inference from the code paths, not a tested result.

## Preflight

The preflight is gathered once, when the supervisor starts ([overnight.rs:245](../../../crates/jcode-app-core/src/overnight.rs#L245), [overnight.rs:433](../../../crates/jcode-app-core/src/overnight.rs#L433)). It has three parts.

- Usage: provider usage reports, and a projection for the run window ([overnight.rs:434](../../../crates/jcode-app-core/src/overnight.rs#L434), [overnight.rs:446](../../../crates/jcode-app-core/src/overnight.rs#L446)).
- Resources: memory, load, battery, and free disk ([overnight.rs:530](../../../crates/jcode-app-core/src/overnight.rs#L530), [overnight.rs:561](../../../crates/jcode-app-core/src/overnight.rs#L561), [overnight.rs:600](../../../crates/jcode-app-core/src/overnight.rs#L600), [overnight.rs:620](../../../crates/jcode-app-core/src/overnight.rs#L620), [overnight.rs:648](../../../crates/jcode-app-core/src/overnight.rs#L648)).
- Git: a snapshot of the working tree ([overnight.rs:666](../../../crates/jcode-app-core/src/overnight.rs#L666)).

The result is saved to `preflight.json` ([overnight.rs:246](../../../crates/jcode-app-core/src/overnight.rs#L246)). Its summary goes into the coordinator prompt ([prompts.rs:123](../../../crates/jcode-overnight-core/src/prompts.rs#L123), [prompts.rs:147](../../../crates/jcode-overnight-core/src/prompts.rs#L147)).

The TUI path does not gather a preflight. It starts the run and skips that step ([commands_overnight.rs:45](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L45)).

## Stop conditions

Supervised coordinator:

- Cancel seen before a turn: the run completes with "Cancelled before next turn" ([overnight.rs:268](../../../crates/jcode-app-core/src/overnight.rs#L268) to [overnight.rs:281](../../../crates/jcode-app-core/src/overnight.rs#L281)).
- Cancel seen after a turn: the run completes ([overnight.rs:318](../../../crates/jcode-app-core/src/overnight.rs#L318) to [overnight.rs:324](../../../crates/jcode-app-core/src/overnight.rs#L324)).
- Morning report sent, grace expired, final wrap-up sent: the run completes ([overnight.rs:370](../../../crates/jcode-app-core/src/overnight.rs#L370) to [overnight.rs:375](../../../crates/jcode-app-core/src/overnight.rs#L375)).
- Supervisor error: the run is marked failed ([overnight.rs:204](../../../crates/jcode-app-core/src/overnight.rs#L204)).

The supervisor does not interrupt a running turn. The cancel message says the coordinator stops at a safe boundary ([commands_overnight.rs:232](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L232)). The supervisor checks for cancellation only between turns ([overnight.rs:268](../../../crates/jcode-app-core/src/overnight.rs#L268), [overnight.rs:318](../../../crates/jcode-app-core/src/overnight.rs#L318)).

Visible current session:

- Cancel command: it requests cancellation and clears the guard ([commands_overnight.rs:226](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L226) to [commands_overnight.rs:229](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L229)). The request is written to the manifest ([overnight.rs:770](../../../crates/jcode-app-core/src/overnight.rs#L770)).
- Interrupt: an interrupt also requests cancellation ([commands_overnight.rs:246](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L246)). Its callers are [input.rs:2766](../../../crates/jcode-tui/src/tui/app/input.rs#L2766), [input.rs:2949](../../../crates/jcode-tui/src/tui/app/input.rs#L2949), and [commands.rs:738](../../../crates/jcode-tui/src/tui/app/commands.rs#L738).
- Stall limit reached: the guard stops ([commands_overnight.rs:359](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L359)).
- Poke budget reached: the guard stops ([commands_overnight.rs:375](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L375)).
- Final wrap-up requested and sent: the guard stops with "complete" ([commands_overnight.rs:385](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L385) to [commands_overnight.rs:392](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L392)).

Current behavior: the TUI path never writes a completed status. Only the supervisor marks a run completed ([overnight.rs:276](../../../crates/jcode-app-core/src/overnight.rs#L276)), so a TUI run's manifest keeps its running or cancel requested status after the guard stops.

## Unattended limits

The coordinator prompt lists the forbidden actions in one line:

> Avoid taste-based work, vague product decisions, broad rewrites, risky migrations, payments, sending email, pushing to remotes, deleting data, or other external side effects unless explicitly allowed by the user. ([prompts.rs:108](../../../crates/jcode-overnight-core/src/prompts.rs#L108))

Other limits stated in the prompt:

- Helpers: one coordinator plus at most one helper. No reviewer, auditor, or verifier agents ([prompts.rs:111](../../../crates/jcode-overnight-core/src/prompts.rs#L111)).
- Resources: avoid running several heavy jobs at once ([prompts.rs:112](../../../crates/jcode-overnight-core/src/prompts.rs#L112)).
- User input: the coordinator must not wait for the user ([prompts.rs:113](../../../crates/jcode-overnight-core/src/prompts.rs#L113)).

These are prompt instructions. Searching the crates for the forbidden terms outside `prompts.rs` finds no code that enforces them. The code limits that are enforced are the timing window ([overnight.rs:59](../../../crates/jcode-app-core/src/overnight.rs#L59) to [overnight.rs:61](../../../crates/jcode-app-core/src/overnight.rs#L61)), the duration cap ([lib.rs:361](../../../crates/jcode-overnight-core/src/lib.rs#L361)), the stall limit ([commands_overnight.rs:359](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L359)), and the poke budget below.

Poke budget: four follow-ups per started hour of run time, with a floor of four and a cap of 48 ([commands_overnight.rs:531](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L531) to [commands_overnight.rs:539](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L539), [commands_overnight.rs:13](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L13)).

The manifest stores a helper guidance value of 2 ([overnight.rs:116](../../../crates/jcode-app-core/src/overnight.rs#L116)). The code reads it only in the usage projection ([overnight.rs:484](../../../crates/jcode-app-core/src/overnight.rs#L484)). The helper limit in the prompt is fixed text, not read from the manifest ([prompts.rs:111](../../../crates/jcode-overnight-core/src/prompts.rs#L111)).

## On-disk state

The run root is `overnight` under the Jcode home ([overnight.rs:716](../../../crates/jcode-app-core/src/overnight.rs#L716)). The Jcode home is `JCODE_HOME` when set, and `~/.jcode` otherwise ([jcode-storage lib.rs:167](../../../crates/jcode-storage/src/lib.rs#L167) to [jcode-storage lib.rs:174](../../../crates/jcode-storage/src/lib.rs#L174)). Each run has its own folder under `runs/<run_id>` ([overnight.rs:720](../../../crates/jcode-app-core/src/overnight.rs#L720) to [overnight.rs:726](../../../crates/jcode-app-core/src/overnight.rs#L726)).

Files in a run folder:

- `manifest.json`: the manifest ([overnight.rs:728](../../../crates/jcode-app-core/src/overnight.rs#L728)).
- `events.jsonl`: one JSON event per line, appended by every event ([overnight.rs:63](../../../crates/jcode-app-core/src/overnight.rs#L63), [overnight.rs:893](../../../crates/jcode-app-core/src/overnight.rs#L893) to [overnight.rs:900](../../../crates/jcode-app-core/src/overnight.rs#L900)).
- `run.log`: one readable line per event ([overnight.rs:64](../../../crates/jcode-app-core/src/overnight.rs#L64), [overnight.rs:902](../../../crates/jcode-app-core/src/overnight.rs#L902) to [overnight.rs:915](../../../crates/jcode-app-core/src/overnight.rs#L915)).
- `review.html`: the review page, regenerated from the logs ([overnight.rs:65](../../../crates/jcode-app-core/src/overnight.rs#L65), [overnight.rs:1020](../../../crates/jcode-app-core/src/overnight.rs#L1020)).
- `review-notes.md`: the running notes the coordinator updates ([overnight.rs:66](../../../crates/jcode-app-core/src/overnight.rs#L66), [overnight.rs:957](../../../crates/jcode-app-core/src/overnight.rs#L957)).
- `preflight.json`: the preflight ([overnight.rs:67](../../../crates/jcode-app-core/src/overnight.rs#L67)).
- `task-cards/`: one JSON card per task, plus `task-card-schema.md` ([overnight.rs:68](../../../crates/jcode-app-core/src/overnight.rs#L68), [overnight.rs:970](../../../crates/jcode-app-core/src/overnight.rs#L970), [overnight.rs:795](../../../crates/jcode-app-core/src/overnight.rs#L795)).
- `issue-drafts/`: drafts for issues the coordinator does not fix ([overnight.rs:69](../../../crates/jcode-app-core/src/overnight.rs#L69), [prompts.rs:110](../../../crates/jcode-overnight-core/src/prompts.rs#L110)).
- `validation/`: command output kept as evidence ([overnight.rs:70](../../../crates/jcode-app-core/src/overnight.rs#L70), [prompts.rs:120](../../../crates/jcode-overnight-core/src/prompts.rs#L120)).

The latest run is found by scanning the runs folder and sorting manifests by start time, newest last ([overnight.rs:740](../../../crates/jcode-app-core/src/overnight.rs#L740), [overnight.rs:758](../../../crates/jcode-app-core/src/overnight.rs#L758)). Manifests that fail to parse are skipped ([overnight.rs:752](../../../crates/jcode-app-core/src/overnight.rs#L752) to [overnight.rs:756](../../../crates/jcode-app-core/src/overnight.rs#L756)).

## How a user starts, checks, stops

Start with `/overnight <hours>[h|m] [mission]`. A bare number is hours ([lib.rs:291](../../../crates/jcode-overnight-core/src/lib.rs#L291), [lib.rs:326](../../../crates/jcode-overnight-core/src/lib.rs#L326)). Help and usage text are in [lib.rs:329](../../../crates/jcode-overnight-core/src/lib.rs#L329) and [commands_overnight.rs:120](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L120).

Check with:

- `/overnight status`: the latest run status ([commands_overnight.rs:22](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L22)).
- `/overnight log`: recent events ([commands_overnight.rs:23](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L23)).
- `/overnight review`, or `/overnight open`: the review page ([commands_overnight.rs:24](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L24), [lib.rs:300](../../../crates/jcode-overnight-core/src/lib.rs#L300)).

Stop with `/overnight cancel`, or `/overnight stop` ([lib.rs:301](../../../crates/jcode-overnight-core/src/lib.rs#L301), [commands_overnight.rs:25](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L25)). Cancellation takes effect at the next safe boundary, not in the middle of a turn ([commands_overnight.rs:232](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L232)).
