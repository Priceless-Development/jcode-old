# /plan

One-shot planning. Presents a plan card and waits for approval. Makes no edits.

- **Where:** [commands_plan.rs:27](../../../crates/jcode-tui/src/tui/app/commands_plan.rs#L27) `build_plan_prompt`, [commands_plan.rs:64](../../../crates/jcode-tui/src/tui/app/commands_plan.rs#L64) `handle_plan_command_local`
- **Phases:** 1. Read and search the codebase without edits. 2. Present a `plan` code block with Goal, Scope, Approach, Validation, and Open questions. 3. Stop and wait. 4. After approval, turn the plan into todos with the `todo` tool and start the work.
- **Assumes:** A goal in the command, or the task in focus in the session. If the goal is ambiguous, the agent states its assumption.

**Source: `build_plan_prompt`** ([commands_plan.rs:27](../../../crates/jcode-tui/src/tui/app/commands_plan.rs#L27))

````rust
pub(super) fn build_plan_prompt(goal: Option<&str>) -> String {
    let goal_line = match goal.map(str::trim).filter(|goal| !goal.is_empty()) {
        Some(goal) => format!("Goal: {}\n\n", goal),
        None => "Goal: produce a plan for the task or request currently in focus in this session. If the goal is ambiguous, infer the most useful interpretation from the recent conversation and repo state, and state your assumption.\n\n".to_string(),
    };

    format!(
        "You are entering planning mode.\n\
\n\
{}\
Your job is to produce a clear, concrete, actionable plan. Do NOT implement anything yet: do not edit files, write patches, or change git state. You may freely read, search, run read-only commands, and analyze the codebase so the plan is grounded in how things actually work.\n\
\n\
When the plan is ready, present it directly in your reply inside a fenced code block whose language is `plan` (```plan ... ```). The UI renders that block as a dedicated plan card. Structure the plan inside the block with these sections: a top-level `# <short plan title>` heading, then Goal, Scope / affected areas, Approach (concrete ordered steps), Validation (how each part will be verified), and Open questions / decisions.\n\
\n\
Keep it tight and high-signal. Avoid speculative rewrites and busywork. After presenting the plan card, stop and wait for the user. Do not start implementing.\n\
\n\
Only once the user approves, use the `todo` tool to turn the plan into an executable todo list and then begin the work.",
        goal_line,
    )
}
````

**Source: `handle_plan_command_local`** ([commands_plan.rs:64](../../../crates/jcode-tui/src/tui/app/commands_plan.rs#L64))

````rust
pub(super) fn handle_plan_command_local(app: &mut App, command: PlanCommand) {
    let prompt = build_plan_prompt(command.goal.as_deref());
    if app.is_processing {
        interrupt_and_queue_synthetic_message(
            app,
            prompt,
            "Interrupting for /plan...",
            plan_launch_notice(command.goal.as_deref(), true),
        );
    } else {
        app.push_display_message(DisplayMessage::system(plan_launch_notice(
            command.goal.as_deref(),
            false,
        )));
        start_synthetic_user_turn(app, prompt);
    }
}
````

**Prompt: planning prompt**

````text
You are entering planning mode.

[goal line]Your job is to produce a clear, concrete, actionable plan. Do NOT implement anything yet: do not edit files, write patches, or change git state. You may freely read, search, run read-only commands, and analyze the codebase so the plan is grounded in how things actually work.

When the plan is ready, present it directly in your reply inside a fenced code block whose language is `plan` (```plan ... ```). The UI renders that block as a dedicated plan card. Structure the plan inside the block with these sections: a top-level `# <short plan title>` heading, then Goal, Scope / affected areas, Approach (concrete ordered steps), Validation (how each part will be verified), and Open questions / decisions.

Keep it tight and high-signal. Avoid speculative rewrites and busywork. After presenting the plan card, stop and wait for the user. Do not start implementing.

Only once the user approves, use the `todo` tool to turn the plan into an executable todo list and then begin the work.
````
