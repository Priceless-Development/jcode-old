# /overnight

Long unattended run. Two paths exist: the current session becomes the overnight session (the default for `/overnight`), or a hidden supervisor runs a separate coordinator session.

- **Where:** [commands_overnight.rs:15](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L15) `handle_overnight_command`, [commands_overnight.rs:43](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L43) `use_current_session: true (default path)`, [overnight.rs:151](../../../crates/jcode-app-core/src/overnight.rs#L151) `initial prompt selection (default path)`, [prompts.rs:151](../../../crates/jcode-overnight-core/src/prompts.rs#L151) `build_visible_current_session_prompt`, [commands_overnight.rs:481](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L481) `build_overnight_poke_message`, [prompts.rs:89](../../../crates/jcode-overnight-core/src/prompts.rs#L89) `build_coordinator_prompt`, [overnight.rs:261](../../../crates/jcode-app-core/src/overnight.rs#L261) `hidden path: build_coordinator_prompt call`, [prompts.rs:220](../../../crates/jcode-overnight-core/src/prompts.rs#L220) `build_handoff_ready_prompt`, [overnight.rs:293](../../../crates/jcode-app-core/src/overnight.rs#L293) `hidden path: handoff-ready call`, [runtime_special_commands.rs:343](../../../crates/jcode-app-core/src/server/runtime_special_commands.rs#L343) `server start: use_current_session false`, [overnight.rs:856](../../../crates/jcode-app-core/src/overnight.rs#L856) `build_progress_card`
- **Default path: current session:** The TUI command sets `use_current_session: true` ([commands_overnight.rs:43](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L43)). The first turn is the visible current-session prompt, sent as the initial prompt ([commands_overnight.rs:50](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L50), built at [overnight.rs:152](../../../crates/jcode-app-core/src/overnight.rs#L152)). The auto-poke follow-up message comes from `build_overnight_poke_message` ([commands_overnight.rs:481](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L481)), called at [commands_overnight.rs:405](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L405).
- **Hidden supervisor path:** Used when `use_current_session` is false. The server-side `/overnight` handler passes false ([runtime_special_commands.rs:343](../../../crates/jcode-app-core/src/server/runtime_special_commands.rs#L343)). A separate coordinator session is created. The supervisor loop sends the coordinator prompt first ([overnight.rs:261](../../../crates/jcode-app-core/src/overnight.rs#L261)), then the handoff-ready prompt when the handoff time arrives ([overnight.rs:293](../../../crates/jcode-app-core/src/overnight.rs#L293)). It also sends the morning report, post-wake continuation, and final wrap-up prompts when their conditions hold.
- **Assumes:** Unattended operation for a long run. Both paths tell the agent to avoid broad rewrites, taste-based decisions, risky migrations, payments, sending email, pushing to remotes, deleting data, and other external side effects unless the user explicitly allowed them. The hidden coordinator path also says to avoid vague product decisions.

**Source: `handle_overnight_command`** ([commands_overnight.rs:15](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L15))

````rust
pub(super) fn handle_overnight_command(app: &mut App, trimmed: &str) -> bool {
    let Some(command) = crate::overnight::parse_overnight_command(trimmed) else {
        return false;
    };

    match command {
        Ok(OvernightCommand::Help) => show_overnight_help(app),
        Ok(OvernightCommand::Status) => show_overnight_status(app),
        Ok(OvernightCommand::Log) => show_overnight_log(app),
        Ok(OvernightCommand::Review) => open_overnight_review(app),
        Ok(OvernightCommand::Cancel) => cancel_overnight(app),
        Ok(OvernightCommand::Start { duration, mission }) => {
            let working_dir = app
                .session
                .working_dir
                .as_deref()
                .map(std::path::PathBuf::from)
                .filter(|path| path.is_dir())
                .or_else(|| std::env::current_dir().ok());
            let provider = overnight_provider_for_app(app);
            let visible_provider = provider.clone();
            let options = OvernightStartOptions {
                duration,
                mission,
                parent_session: app.session.clone(),
                provider,
                registry: app.registry.clone(),
                working_dir,
                use_current_session: true,
            };
            match crate::overnight::start_overnight_run(options) {
                Ok(launch) => {
                    let manifest = launch.manifest;
                    app.enable_overnight_auto_poke(&manifest);
                    app.upsert_overnight_display_card(&manifest);
                    if let Some(prompt) = launch.initial_prompt {
                        if !app.is_remote {
                            app.provider = visible_provider;
                        }
                        start_visible_overnight_turn(app, prompt);
                        app.set_status_notice("Overnight started in current session");
                    } else {
                        app.set_status_notice("Overnight started");
                    }
                }
                Err(error) => app.push_display_message(DisplayMessage::error(format!(
                    "Failed to start overnight run: {}",
                    crate::util::format_error_chain(&error)
                ))),
            }
        }
        Err(error) => app.push_display_message(DisplayMessage::error(error)),
    }

    true
}
````

**Source: `use_current_session: true (default path)`** ([commands_overnight.rs:43](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L43))

````rust
            let options = OvernightStartOptions {
                duration,
                mission,
                parent_session: app.session.clone(),
                provider,
                registry: app.registry.clone(),
                working_dir,
                use_current_session: true,
            };
            match crate::overnight::start_overnight_run(options) {
````

**Source: `initial prompt selection (default path)`** ([overnight.rs:151](../../../crates/jcode-app-core/src/overnight.rs#L151))

````rust
    let initial_prompt = if options.use_current_session {
        Some(build_visible_current_session_prompt(&manifest))
    } else {
        spawn_supervisor(
            manifest.clone(),
            child,
            options.provider,
            options.registry,
            child_is_canary,
        );
        None
    };
````

**Source: `build_visible_current_session_prompt`** ([prompts.rs:151](../../../crates/jcode-overnight-core/src/prompts.rs#L151))

````rust
pub fn build_visible_current_session_prompt(manifest: &OvernightManifest) -> String {
    let mission = manifest
        .mission
        .as_deref()
        .unwrap_or("Continue the current session's highest-value work, prioritizing verified, low-risk progress.");
    format!(
        r#"You are now the visible Overnight Coordinator for Jcode run `{run_id}`.

The user expects this current session to become the overnight session. Keep all work visible here: your normal tool calls, any spawned/swarm helper agents, their reports, and validation should be observable from this session like a normal interactive run.

Important: because this is the visible current-session mode, there is no separate hidden supervisor loop running additional turns for you. You must self-manage the overnight lifecycle from this visible turn: check the target wake time yourself, post a morning report when it is reached, avoid continuing past the grace window except for a bounded safe wrap-up, and check the manifest for cancellation before starting each major new task.

Target wake/report time: `{target_wake_at}`
Soft post-wake grace window ends: `{post_wake_grace_until}`

Mission:
{mission}

Operating contract:
- Do not wait for the user. If you need user judgment/credentials/taste, record it and switch to another useful task.
- Optimize for verified, low-risk progress. Prefer objective bugs, repros, regression tests, bounded quality fixes, and clear validation.
- Avoid broad rewrites, taste-based decisions, risky migrations, payments, sending email, pushing to remotes, deleting data, or external side effects unless explicitly allowed.
- Spawn helper/swarm agents only when valuable, and keep their work headed/visible from this session. Use helpers for scoped implementation work, not reviewers, auditors, or verifiers. Verify their work yourself.
- Watch RAM/load/battery and avoid concurrent heavy builds or tests unless resources are clearly healthy.

Review/log requirements:
- Keep `{review_notes}` updated as you work.
- For each meaningful task, maintain one task-card JSON in `{task_cards}` using `{task_card_schema}`.
- Task cards should include Before/After, evidence, validation, files changed, risk, status, and outcome.
- Put useful command outputs in `{validation}`.
- The generated review page is `{review_html}`.
- Manifest path: `{manifest_path}`. If cancellation is requested or the run completes, update the manifest/status consistently when safe.

Initial steps:
1. Inspect current repo/session state, including git status and current todos.
2. Build a ranked queue of verifiable candidate tasks.
3. Pick the highest-confidence bounded task.
4. Prove/reproduce before fixing.
5. Validate, update review notes/task cards, and continue with the next bounded task until the target wake/report time.
"#,
        run_id = manifest.run_id,
        target_wake_at = manifest.target_wake_at.to_rfc3339(),
        post_wake_grace_until = manifest.post_wake_grace_until.to_rfc3339(),
        mission = mission,
        review_notes = manifest.review_notes_path.display(),
        task_cards = manifest.task_cards_dir.display(),
        task_card_schema = manifest
            .task_cards_dir
            .join("task-card-schema.md")
            .display(),
        validation = manifest.validation_dir.display(),
        review_html = manifest.review_path.display(),
        manifest_path = manifest.run_dir.join("manifest.json").display(),
    )
}
````

**Source: `build_overnight_poke_message`** ([commands_overnight.rs:481](../../../crates/jcode-tui/src/tui/app/commands_overnight.rs#L481))

````rust
fn build_overnight_poke_message(
    manifest: &crate::overnight::OvernightManifest,
    phase: OvernightPokePhase,
    stalled_turns: u8,
) -> String {
    let prefix = format!(
        "Overnight auto-poke for run `{}`. First inspect manifest `{}`, review notes `{}`, task cards `{}`, validation `{}`, and git/todo state. Keep artifacts current before stopping. ",
        manifest.run_id,
        manifest.run_dir.join("manifest.json").display(),
        manifest.review_notes_path.display(),
        manifest.task_cards_dir.display(),
        manifest.validation_dir.display(),
    );
    let body = match phase {
        OvernightPokePhase::Diagnostic => format!(
            "The auto-poke guard detected {} no-progress turn(s). Do not continue blindly. Diagnose why progress stalled: blocked task, missing credentials, failing tool, context/model issue, or unclear next step. Either recover with one small verifiable task, or mark the run/task blocked and stop.",
            stalled_turns
        ),
        OvernightPokePhase::Handoff => "Enter handoff-ready mode. Update review notes, task cards, validation evidence, dirty repo state, risks, skipped work, and next steps. Avoid starting large or risky new work.".to_string(),
        OvernightPokePhase::MorningReport => "Target wake time reached. Post the morning report now before starting any new work. Include completed work, current state, validation, files changed, risks, and next steps. Set `morning_report_posted_at` in the manifest when done.".to_string(),
        OvernightPokePhase::PostWake => "Post-wake continuation. Continue only bounded, safe, verifiable work that is in progress or clearly high-value. Do not start broad/risky new changes. Keep artifacts current.".to_string(),
        OvernightPokePhase::FinalWrap | OvernightPokePhase::FinalDone => "Final wrap-up. Stop starting new work. Finish immediate cleanup only, update review notes/task cards/review page with final evidence and risks, then mark the manifest completed.".to_string(),
        OvernightPokePhase::Continue => "Continue the overnight run. If the previous task is done, choose the next highest-confidence bounded task. If blocked, record why and switch to another useful task. Prove/reproduce before fixing, validate after, and update task cards/review notes.".to_string(),
    };
    format!("{}{}", prefix, body)
}
````

**Source: `build_coordinator_prompt`** ([prompts.rs:89](../../../crates/jcode-overnight-core/src/prompts.rs#L89))

````rust
pub fn build_coordinator_prompt(
    manifest: &OvernightManifest,
    preflight: &OvernightPreflight,
) -> String {
    let mission = manifest
        .mission
        .as_deref()
        .unwrap_or("Continue the current session's highest-value work, prioritizing verified, low-risk progress.");
    format!(
        r#"You are the Overnight Coordinator for Jcode run `{run_id}`.

The user expects to be away until approximately `{target_wake_at}`. This is a target wake/report time, not a hard stop. By that time, the run must be handoff-ready and the review page must explain what happened. You may continue past the target only to finish a bounded, safe, verifiable chunk. The default soft post-wake grace window ends at `{post_wake_grace_until}`.

Mission:
{mission}

Operating contract:
- Optimize for verified, low-risk progress.
- Prefer GH bug issues with objective reproduction, failing tests, static-analysis findings, regression tests, bounded code-quality fixes, and clear crash/panic/wrong-output bugs.
- Avoid taste-based work, vague product decisions, broad rewrites, risky migrations, payments, sending email, pushing to remotes, deleting data, or other external side effects unless explicitly allowed by the user.
- If a bug is found, reproduce/prove it before fixing it.
- Only fix issues that are important, bounded, and verifiable. Otherwise draft a high-quality issue in `{issue_drafts}`.
- You own the run. Spawn swarm/helper agents only if the expected value exceeds usage/resource cost. Default to one coordinator plus at most one helper. Helpers should implement scoped, verifiable changes with clear file ownership. Do not spawn reviewer, auditor, or verifier agents. Verify helper work yourself.
- Be aware of RAM/load/battery, especially around compiles, browser automation, indexing, and full test suites. Do not run multiple heavy activities at once unless resources are clearly healthy.
- Do not wait for the user. If you need user judgment/credentials/taste, record it and switch to another useful task.
- Continue finding useful verified work until the target wake/report time unless usage/resources make that unreasonable.

Review/log requirements:
- Keep `{review_notes}` updated as you work.
- For each meaningful task, maintain one structured JSON task card in `{task_cards}` using the schema in `{task_card_schema}`. These cards drive the live TUI progress card and the generated review page.
- Each task card must include clear Before/After, evidence, validation, files changed, risk, status, and outcome. Keep the current task marked `active`, completed verified work marked `completed`, user/taste/credential stalls marked `blocked`, and considered-but-not-pursued work marked `deferred` or `skipped`.
- Put reproduction/test/command outputs in `{validation}` when useful.
- The generated review page is `{review_html}` and will be regenerated from logs plus your review notes.

Preflight summary:
{preflight_summary}

Initial steps:
1. Inspect current repo/session state and git status.
2. Build a ranked queue of verifiable candidate tasks.
3. Pick the highest-confidence bounded task.
4. Prove/reproduce before fixing.
5. Validate and update review notes.
6. If done early, repeat discovery and continue.
"#,
        run_id = manifest.run_id,
        target_wake_at = manifest.target_wake_at.to_rfc3339(),
        post_wake_grace_until = manifest.post_wake_grace_until.to_rfc3339(),
        mission = mission,
        issue_drafts = manifest.issue_drafts_dir.display(),
        review_notes = manifest.review_notes_path.display(),
        task_cards = manifest.task_cards_dir.display(),
        task_card_schema = manifest
            .task_cards_dir
            .join("task-card-schema.md")
            .display(),
        validation = manifest.validation_dir.display(),
        review_html = manifest.review_path.display(),
        preflight_summary = preflight_summary(preflight),
    )
}
````

**Source: `hidden path: build_coordinator_prompt call`** ([overnight.rs:261](../../../crates/jcode-app-core/src/overnight.rs#L261))

````rust

    if child_is_canary {
        registry.register_selfdev_tools().await;
    }

    let mut agent = Agent::new_with_session(provider, registry, child, None);
    let mut next_prompt = build_coordinator_prompt(&manifest, &preflight);
    let mut handoff_notice_sent = false;
    let mut morning_report_prompt_sent = false;
    let mut final_wrapup_prompt_sent = false;

````

**Source: `build_handoff_ready_prompt`** ([prompts.rs:220](../../../crates/jcode-overnight-core/src/prompts.rs#L220))

````rust
pub fn build_handoff_ready_prompt(manifest: &OvernightManifest) -> String {
    format!(
        "Handoff-ready reminder: target wake/report time is in about 30 minutes. Do not abandon useful work, but make the run easy to understand. Update `{}` and task-card JSON with current task, completed work, validation state, files changed, risks, skipped work, and next steps. Avoid starting large/risky new changes unless they are isolated and clearly verifiable.",
        manifest.review_notes_path.display()
    )
}
````

**Source: `hidden path: handoff-ready call`** ([overnight.rs:293](../../../crates/jcode-app-core/src/overnight.rs#L293))

````rust
                "Entering handoff-ready mode".to_string(),
                json!({ "target_wake_at": current.target_wake_at }),
                true,
            )?;
            next_prompt = build_handoff_ready_prompt(&current);
            handoff_notice_sent = true;
        }

````

**Source: `server start: use_current_session false`** ([runtime_special_commands.rs:343](../../../crates/jcode-app-core/src/server/runtime_special_commands.rs#L343))

````rust
        let launch = overnight::start_overnight_run(overnight::OvernightStartOptions {
            duration,
            mission,
            parent_session: agent.session_for_split().clone(),
            provider: agent.provider_fork(),
            registry: agent.registry(),
            working_dir: agent.working_dir().map(std::path::PathBuf::from),
            use_current_session: false,
        })?;
````

**Source: `build_progress_card`** ([overnight.rs:856](../../../crates/jcode-app-core/src/overnight.rs#L856))

````rust
pub fn build_progress_card(manifest: &OvernightManifest) -> OvernightProgressCard {
    let events = read_events(manifest).unwrap_or_default();
    let preflight = read_preflight(manifest);
    let task_cards = read_task_cards(manifest).unwrap_or_default();
    build_progress_card_from_parts(
        manifest,
        &events,
        preflight.as_ref(),
        &task_cards,
        Utc::now(),
    )
}
````

**Prompt: default path, visible current-session prompt**

````text
You are now the visible Overnight Coordinator for Jcode run `{run_id}`.

The user expects this current session to become the overnight session. Keep all work visible here: your normal tool calls, any spawned/swarm helper agents, their reports, and validation should be observable from this session like a normal interactive run.

Important: because this is the visible current-session mode, there is no separate hidden supervisor loop running additional turns for you. You must self-manage the overnight lifecycle from this visible turn: check the target wake time yourself, post a morning report when it is reached, avoid continuing past the grace window except for a bounded safe wrap-up, and check the manifest for cancellation before starting each major new task.

Target wake/report time: `{target_wake_at}`
Soft post-wake grace window ends: `{post_wake_grace_until}`

Mission:
{mission}

Operating contract:
- Do not wait for the user. If you need user judgment/credentials/taste, record it and switch to another useful task.
- Optimize for verified, low-risk progress. Prefer objective bugs, repros, regression tests, bounded quality fixes, and clear validation.
- Avoid broad rewrites, taste-based decisions, risky migrations, payments, sending email, pushing to remotes, deleting data, or external side effects unless explicitly allowed.
- Spawn helper/swarm agents only when valuable, and keep their work headed/visible from this session. Use helpers for scoped implementation work, not reviewers, auditors, or verifiers. Verify their work yourself.
- Watch RAM/load/battery and avoid concurrent heavy builds or tests unless resources are clearly healthy.

Review/log requirements:
- Keep `{review_notes}` updated as you work.
- For each meaningful task, maintain one task-card JSON in `{task_cards}` using `{task_card_schema}`.
- Task cards should include Before/After, evidence, validation, files changed, risk, status, and outcome.
- Put useful command outputs in `{validation}`.
- The generated review page is `{review_html}`.
- Manifest path: `{manifest_path}`. If cancellation is requested or the run completes, update the manifest/status consistently when safe.

Initial steps:
1. Inspect current repo/session state, including git status and current todos.
2. Build a ranked queue of verifiable candidate tasks.
3. Pick the highest-confidence bounded task.
4. Prove/reproduce before fixing.
5. Validate, update review notes/task cards, and continue with the next bounded task until the target wake/report time.

````

**Prompt: hidden path, coordinator prompt**

````text
You are the Overnight Coordinator for Jcode run `{run_id}`.

The user expects to be away until approximately `{target_wake_at}`. This is a target wake/report time, not a hard stop. By that time, the run must be handoff-ready and the review page must explain what happened. You may continue past the target only to finish a bounded, safe, verifiable chunk. The default soft post-wake grace window ends at `{post_wake_grace_until}`.

Mission:
{mission}

Operating contract:
- Optimize for verified, low-risk progress.
- Prefer GH bug issues with objective reproduction, failing tests, static-analysis findings, regression tests, bounded code-quality fixes, and clear crash/panic/wrong-output bugs.
- Avoid taste-based work, vague product decisions, broad rewrites, risky migrations, payments, sending email, pushing to remotes, deleting data, or other external side effects unless explicitly allowed by the user.
- If a bug is found, reproduce/prove it before fixing it.
- Only fix issues that are important, bounded, and verifiable. Otherwise draft a high-quality issue in `{issue_drafts}`.
- You own the run. Spawn swarm/helper agents only if the expected value exceeds usage/resource cost. Default to one coordinator plus at most one helper. Helpers should implement scoped, verifiable changes with clear file ownership. Do not spawn reviewer, auditor, or verifier agents. Verify helper work yourself.
- Be aware of RAM/load/battery, especially around compiles, browser automation, indexing, and full test suites. Do not run multiple heavy activities at once unless resources are clearly healthy.
- Do not wait for the user. If you need user judgment/credentials/taste, record it and switch to another useful task.
- Continue finding useful verified work until the target wake/report time unless usage/resources make that unreasonable.

Review/log requirements:
- Keep `{review_notes}` updated as you work.
- For each meaningful task, maintain one structured JSON task card in `{task_cards}` using the schema in `{task_card_schema}`. These cards drive the live TUI progress card and the generated review page.
- Each task card must include clear Before/After, evidence, validation, files changed, risk, status, and outcome. Keep the current task marked `active`, completed verified work marked `completed`, user/taste/credential stalls marked `blocked`, and considered-but-not-pursued work marked `deferred` or `skipped`.
- Put reproduction/test/command outputs in `{validation}` when useful.
- The generated review page is `{review_html}` and will be regenerated from logs plus your review notes.

Preflight summary:
{preflight_summary}

Initial steps:
1. Inspect current repo/session state and git status.
2. Build a ranked queue of verifiable candidate tasks.
3. Pick the highest-confidence bounded task.
4. Prove/reproduce before fixing.
5. Validate and update review notes.
6. If done early, repeat discovery and continue.

````

**Prompt: hidden path, handoff ready prompt**

````text
Handoff-ready reminder: target wake/report time is in about 30 minutes. Do not abandon useful work, but make the run easy to understand. Update `<review notes path>` and task-card JSON with current task, completed work, validation state, files changed, risks, skipped work, and next steps. Avoid starting large/risky new changes unless they are isolated and clearly verifiable.
````
