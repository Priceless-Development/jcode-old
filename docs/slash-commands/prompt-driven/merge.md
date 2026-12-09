# /merge

Merges the current branch into `main` or `master`. Does not push.

- **Where:** [commands.rs:1991](../../../crates/jcode-tui/src/tui/app/commands.rs#L1991) `build_merge_prompt`, [commands.rs:2089](../../../crates/jcode-tui/src/tui/app/commands.rs#L2089) `handle_merge_command_local`
- **Phases:** 1. Inspect the repo, status, worktrees, and any operation in progress. 2. Pick the destination (`main` or `master`). 3. Record the source branch and both commit IDs. 4. Validate. 5. Recheck, switch, and run `git merge --no-edit`. 6. Validate the result and confirm the source is an ancestor of HEAD.
- **Assumes:** Clean tree, no operation in progress, destination exists and is not checked out in another worktree.
- **Stops:** On a dirty tree, conflicts, or failed validation. On conflict it aborts its own merge.
- **Never:** Reset, rebase, squash, force-update refs, push, delete branches, bypass hooks, or include unrelated branches.

**Source: `build_merge_prompt`** ([commands.rs:1991](../../../crates/jcode-tui/src/tui/app/commands.rs#L1991))

````rust
pub(super) fn build_merge_prompt() -> String {
    String::from(
        "Merge the current Git branch into the repository's main or master branch, then leave HEAD attached to that destination branch in the session's working directory. \
        This is an explicit request to integrate this branch and switch to the destination, not merely to reset HEAD. \
        First inspect the repository, current branch, git status (including staged, unstaged, and untracked files), worktrees, and any merge/rebase/cherry-pick/revert in progress. \
        If there are uncommitted changes, an operation in progress, or a detached/unborn HEAD, stop and explain without changing anything. Do not auto-commit, stash, clean, or discard work. \
        Select an existing local main or master branch. If both exist, use the configured remote default only when it unambiguously names one of them; otherwise ask which to use. If neither exists, stop rather than inventing a destination. \
        If already on the destination branch, report that and do nothing. If the destination is checked out in another worktree, stop rather than forcing a checkout or modifying that worktree. \
        Record the source branch and both commit IDs, inspect the commits and diff being integrated, and honor the repository's validation requirements before merging. Stop if validation fails. \
        Recheck that the worktree is clean and both branch tips are unchanged before switching. Use git switch to the destination and a normal non-interactive git merge --no-edit of the recorded source commit, allowing a fast-forward when possible. \
        Never reset, rebase, squash, force-update refs, bypass hooks, push, delete branches, or include unrelated branches. \
        If this merge conflicts, do not resolve conflicts automatically: abort only the merge you just started and return to the original branch when safe. If recovery fails, stop and report the exact state without destructive cleanup. \
        After a successful merge, rerun the appropriate validation against the combined result. If it fails, report the failure and leave the completed merge intact rather than resetting it or claiming success. \
        Verify the final branch, clean status, and that the source commit is an ancestor of HEAD before claiming success. Report the source, destination, resulting commit, validation, and that nothing was pushed.",
    )
}
````

**Source: `handle_merge_command_local`** ([commands.rs:2089](../../../crates/jcode-tui/src/tui/app/commands.rs#L2089))

````rust
fn handle_merge_command_local(app: &mut App) {
    let prompt = build_merge_prompt();
    if app.is_processing {
        super::commands_improve::interrupt_and_queue_synthetic_message(
            app,
            prompt,
            "Interrupting for /merge...",
            merge_launch_notice(true),
        );
    } else {
        app.push_display_message(DisplayMessage::system(merge_launch_notice(false)));
        super::commands_improve::start_synthetic_user_turn(app, prompt);
    }
}
````

**Prompt: merge prompt**

````text
Merge the current Git branch into the repository's main or master branch, then leave HEAD attached to that destination branch in the session's working directory. This is an explicit request to integrate this branch and switch to the destination, not merely to reset HEAD. First inspect the repository, current branch, git status (including staged, unstaged, and untracked files), worktrees, and any merge/rebase/cherry-pick/revert in progress. If there are uncommitted changes, an operation in progress, or a detached/unborn HEAD, stop and explain without changing anything. Do not auto-commit, stash, clean, or discard work. Select an existing local main or master branch. If both exist, use the configured remote default only when it unambiguously names one of them; otherwise ask which to use. If neither exists, stop rather than inventing a destination. If already on the destination branch, report that and do nothing. If the destination is checked out in another worktree, stop rather than forcing a checkout or modifying that worktree. Record the source branch and both commit IDs, inspect the commits and diff being integrated, and honor the repository's validation requirements before merging. Stop if validation fails. Recheck that the worktree is clean and both branch tips are unchanged before switching. Use git switch to the destination and a normal non-interactive git merge --no-edit of the recorded source commit, allowing a fast-forward when possible. Never reset, rebase, squash, force-update refs, bypass hooks, push, delete branches, or include unrelated branches. If this merge conflicts, do not resolve conflicts automatically: abort only the merge you just started and return to the original branch when safe. If recovery fails, stop and report the exact state without destructive cleanup. After a successful merge, rerun the appropriate validation against the combined result. If it fails, report the failure and leave the completed merge intact rather than resetting it or claiming success. Verify the final branch, clean status, and that the source commit is an ancestor of HEAD before claiming success. Report the source, destination, resulting commit, validation, and that nothing was pushed.
````
