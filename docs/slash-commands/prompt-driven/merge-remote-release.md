# /merge-remote-release

Merge, then logical commits, push, tag, and trigger the remote release.

- **Where:** [commands.rs:2008](../../../crates/jcode-tui/src/tui/app/commands.rs#L2008) `build_merge_remote_release_prompt`, [commands.rs:2214](../../../crates/jcode-tui/src/tui/app/commands.rs#L2214) `handle_merge_remote_release_command_local`, [commands_release_prompts.rs:35](../../../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35) `build_remote_release_prompt`
- **Phases:** 1. Merge, under the same rules as `/merge`. 2. Create logical commits. 3. Push. 4. Tag and trigger the release.
- **Assumes:** A remote release pipeline exists.
- **Stops:** If the merge phase stops for any reason, or the push fails before tagging. Never force-pushes.

**Source: `build_merge_remote_release_prompt`** ([commands.rs:2008](../../../crates/jcode-tui/src/tui/app/commands.rs#L2008))

````rust
pub(super) fn build_merge_remote_release_prompt() -> String {
    format!(
        "Merge the current branch and then cut a remote release from the destination branch. Execute these two phases in order. \
        Phase 1 (merge only, no push or release): {} \
        Gate: proceed to Phase 2 only after Phase 1 successfully merges the source and all post-merge validation passes, \
        HEAD is attached to the selected destination, the worktree is clean, and the recorded source commit is an ancestor of HEAD. \
        If Phase 1 stops for any reason (including already being on the destination branch), has conflicts, fails validation, \
        or needs clarification, stop the entire workflow without pushing, tagging, or releasing. \
        The no-push rule and nothing-pushed report above apply to Phase 1 only. \
        Phase 2 (remote release): stay on the verified destination branch and release its merged HEAD, never the original feature branch. \
        Do not auto-commit any unexpected work that appears between phases. Stop if the destination branch or HEAD changes unexpectedly. \
        Stop on any push failure before creating a tag or triggering a release. {} \
        Finally report the merge source and destination, validation results, release version, push result, and remote release status. \
        Distinguish a triggered remote workflow from a completed publication.",
        build_merge_prompt(),
        build_remote_release_prompt(),
    )
}
````

**Source: `handle_merge_remote_release_command_local`** ([commands.rs:2214](../../../crates/jcode-tui/src/tui/app/commands.rs#L2214))

````rust
fn handle_merge_remote_release_command_local(app: &mut App) {
    let prompt = build_merge_remote_release_prompt();
    if app.is_processing {
        super::commands_improve::interrupt_and_queue_synthetic_message(
            app,
            prompt,
            "Interrupting for /merge-remote-release...",
            merge_remote_release_launch_notice(true),
        );
    } else {
        app.push_display_message(DisplayMessage::system(merge_remote_release_launch_notice(
            false,
        )));
        super::commands_improve::start_synthetic_user_turn(app, prompt);
    }
}
````

**Source: `build_remote_release_prompt`** ([commands_release_prompts.rs:35](../../../crates/jcode-tui/src/tui/app/commands_release_prompts.rs#L35))

````rust
pub(in crate::tui::app) fn build_remote_release_prompt() -> String {
    let jcode_release = build_release_prompt(
        "",
        "Then run scripts/quick-release.sh --remote v<version> only after the pushed release-metadata exact-SHA CI gate is green, without any local build. Let the release workflow build, sign, checksum, and publish every platform, and leave publication gated on those remote checks.",
    );
    format!(
        "First identify the repository in the current working directory from its git remote, release documentation, package manifests, existing tags, and CI workflows. Only use the following Jcode-specific procedure when this is the Jcode self-development repository and scripts/quick-release.sh exists: {jcode_release} Otherwise, use the repository's own established release conventions. Inspect its release documentation, workflows, scripts, manifests, tag format, and recent releases before changing anything. Make logical commits for current work without disturbing unrelated changes and push them normally. Determine the next version from this repository's versioning scheme and user-visible changes, update only the version files and changelog formats it actually uses, validate the metadata, commit and push it, verify successful exact-SHA CI with every mandatory job green for that pushed release-metadata commit, then trigger the repository's documented remote release mechanism. Wait for full publication and verify published downloads and installer smoke checks before claiming success. Prefer a tag-triggered or workflow-dispatch CI release that performs builds and publication remotely. Do not assume the project uses Cargo, changelog JSON, v-prefixed tags, or scripts/quick-release.sh. Do not build release artifacts locally unless this repository explicitly requires it and no remote release path exists. Never force-push, move an existing tag, bypass remote release gates, or invent a release process. Report the detected release convention, version, commits, tag or workflow invocation, and remote release status."
    )
}
````

**Prompt: merge-remote-release prompt**

````text
Merge the current branch and then cut a remote release from the destination branch. Execute these two phases in order. Phase 1 (merge only, no push or release): Merge the current Git branch into the repository's main or master branch, then leave HEAD attached to that destination branch in the session's working directory. This is an explicit request to integrate this branch and switch to the destination, not merely to reset HEAD. First inspect the repository, current branch, git status (including staged, unstaged, and untracked files), worktrees, and any merge/rebase/cherry-pick/revert in progress. If there are uncommitted changes, an operation in progress, or a detached/unborn HEAD, stop and explain without changing anything. Do not auto-commit, stash, clean, or discard work. Select an existing local main or master branch. If both exist, use the configured remote default only when it unambiguously names one of them; otherwise ask which to use. If neither exists, stop rather than inventing a destination. If already on the destination branch, report that and do nothing. If the destination is checked out in another worktree, stop rather than forcing a checkout or modifying that worktree. Record the source branch and both commit IDs, inspect the commits and diff being integrated, and honor the repository's validation requirements before merging. Stop if validation fails. Recheck that the worktree is clean and both branch tips are unchanged before switching. Use git switch to the destination and a normal non-interactive git merge --no-edit of the recorded source commit, allowing a fast-forward when possible. Never reset, rebase, squash, force-update refs, bypass hooks, push, delete branches, or include unrelated branches. If this merge conflicts, do not resolve conflicts automatically: abort only the merge you just started and return to the original branch when safe. If recovery fails, stop and report the exact state without destructive cleanup. After a successful merge, rerun the appropriate validation against the combined result. If it fails, report the failure and leave the completed merge intact rather than resetting it or claiming success. Verify the final branch, clean status, and that the source commit is an ancestor of HEAD before claiming success. Report the source, destination, resulting commit, validation, and that nothing was pushed. Gate: proceed to Phase 2 only after Phase 1 successfully merges the source and all post-merge validation passes, HEAD is attached to the selected destination, the worktree is clean, and the recorded source commit is an ancestor of HEAD. If Phase 1 stops for any reason (including already being on the destination branch), has conflicts, fails validation, or needs clarification, stop the entire workflow without pushing, tagging, or releasing. The no-push rule and nothing-pushed report above apply to Phase 1 only. Phase 2 (remote release): stay on the verified destination branch and release its merged HEAD, never the original feature branch. Do not auto-commit any unexpected work that appears between phases. Stop if the destination branch or HEAD changes unexpectedly. Stop on any push failure before creating a tag or triggering a release. First identify the repository in the current working directory from its git remote, release documentation, package manifests, existing tags, and CI workflows. Only use the following Jcode-specific procedure when this is the Jcode self-development repository and scripts/quick-release.sh exists: {jcode_release} Otherwise, use the repository's own established release conventions. Inspect its release documentation, workflows, scripts, manifests, tag format, and recent releases before changing anything. Make logical commits for current work without disturbing unrelated changes and push them normally. Determine the next version from this repository's versioning scheme and user-visible changes, update only the version files and changelog formats it actually uses, validate the metadata, commit and push it, verify successful exact-SHA CI with every mandatory job green for that pushed release-metadata commit, then trigger the repository's documented remote release mechanism. Wait for full publication and verify published downloads and installer smoke checks before claiming success. Prefer a tag-triggered or workflow-dispatch CI release that performs builds and publication remotely. Do not assume the project uses Cargo, changelog JSON, v-prefixed tags, or scripts/quick-release.sh. Do not build release artifacts locally unless this repository explicitly requires it and no remote release path exists. Never force-push, move an existing tag, bypass remote release gates, or invent a release process. Report the detected release convention, version, commits, tag or workflow invocation, and remote release status. Finally report the merge source and destination, validation results, release version, push result, and remote release status. Distinguish a triggered remote workflow from a completed publication.
````

**Prompt: remote release prompt**

````text
First identify the repository in the current working directory from its git remote, release documentation, package manifests, existing tags, and CI workflows. Only use the following Jcode-specific procedure when this is the Jcode self-development repository and scripts/quick-release.sh exists: {jcode_release} Otherwise, use the repository's own established release conventions. Inspect its release documentation, workflows, scripts, manifests, tag format, and recent releases before changing anything. Make logical commits for current work without disturbing unrelated changes and push them normally. Determine the next version from this repository's versioning scheme and user-visible changes, update only the version files and changelog formats it actually uses, validate the metadata, commit and push it, verify successful exact-SHA CI with every mandatory job green for that pushed release-metadata commit, then trigger the repository's documented remote release mechanism. Wait for full publication and verify published downloads and installer smoke checks before claiming success. Prefer a tag-triggered or workflow-dispatch CI release that performs builds and publication remotely. Do not assume the project uses Cargo, changelog JSON, v-prefixed tags, or scripts/quick-release.sh. Do not build release artifacts locally unless this repository explicitly requires it and no remote release path exists. Never force-push, move an existing tag, bypass remote release gates, or invent a release process. Report the detected release convention, version, commits, tag or workflow invocation, and remote release status.
````
