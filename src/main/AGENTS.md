# src/main — AGENTS.md

Main-process rules. Loaded automatically when working under `src/main`. The
root `AGENTS.md` holds the always-on rules (architecture, commands, conventions).

Data flow: renderer → `window.api` (preload IPC) → `main/ipc/<feature>.ts` →
`main/git/<feature>.ts` → simple-git. Never call git from the renderer.

## Layout (vertical slices)

- `main/index.ts` — composition root only: window, native menu, app lifecycle.
- `main/ipc/<feature>.ts` — one `register<Feature>Ipc()` per feature (`repo`, `history`, `changes`,
  `stash`, `branches`, `remotes`, `conflicts`, `rebase`, `commits`, `ai`, `auth`, `terminal`, `app`);
  `ipc/core.ts` owns `handle` / `handleSensitive` (+ the repo-scoped `handleRepo` /
  `handleSensitiveRepo`), `requireRepo` and the error→`{ __error }` mapping; `ipc/index.ts`
  registers every slice exactly once.
- `main/git/<feature>.ts` — the git behaviour of that feature. `git/repo.ts` is the shared kernel
  (instances, env guard, `getRepo`/`getRepoFor`, open/close, watcher); `git/state.ts` holds the
  cross-slice module state; `git/util.ts` holds blob/path helpers; `git/index.ts` is a barrel so
  callers keep importing from `./git`.
- Pure output parsers stay in `main/parsers.ts` (no electron/simple-git imports — unit-tested).
- Add a new operation to the slice that owns it, then expose it through the matching `ipc/` slice.

## Git environment (simple-git)

`src/main/git/repo.ts` injects credentials/config per command (`authGitEnv()` via `withAuthEnv`). simple-git v4
adds an environment guard that rejects any injected `git_*` key not listed in
`SAFE_UNSAFE_OPTIONS.allowEnvironment` ("blocked by the environment guard") — the older `unsafe.*` flags
cover a different check and are not a substitute. Current keys: `GIT_SSH_COMMAND`,
`GIT_CONFIG_COUNT` / `GIT_CONFIG_KEY_0` / `GIT_CONFIG_VALUE_0`, `GIT_EDITOR`,
`GIT_SEQUENCE_EDITOR` (the interactive-rebase helper), `GIT_OPTIONAL_LOCKS`. Both `createGit()` and
`plainGit()` share `SAFE_UNSAFE_OPTIONS`; when adding a new injected env var, add it there too.

`baseEnv()` forces `GIT_OPTIONAL_LOCKS=0`: the watcher's read-only refresh (`git status`, diffs) must
never take `index.lock` just to refresh the index, because it runs concurrently with pull / merge /
merge-abort. On a slow disk the two collided and the mutation failed with
`Unable to create '.git/index.lock': File exists`; required locks of real mutations are unaffected.

The guard also blocks guarded **ambient** vars (EDITOR, VISUAL, PAGER, PREFIX, GIT_CONFIG*…), and
`baseEnv()` injects the whole process env — so any of them present on the user's machine makes
`git status` throw "blocked by the environment guard" and `openRepo()` report "not a git
repository". `GUARDED_AMBIENT_ENV_KEYS` strips them before every git call; do not remove it (the
full guarded list lives in `@simple-git/argv-parser`). Keep that strip inside `baseEnv()` — without
it repos stop opening for anyone with `EDITOR`/`VISUAL` set. `baseEnv()` also deletes **every**
remaining `git*` key: the guard blocks any unknown variable with a `git` prefix (its parse-env step
collects them case-insensitively), so a stray `GITLAB_TOKEN` or `GIT_CANO_LOG_LEVEL` would break
every spawn. Keep that sweep too — the git envs we inject ourselves are added _after_ `baseEnv()`.

## Repo watcher

- `git/repo.ts` watches `.git` (dir + refs) for ref/history changes and, when Settings → General → Performance →
  "Watch working tree for changes" is on (default), the repo root recursively for worktree edits. The setting lives in
  `<userData>/settings.json` (`worktreeWatcher`, missing = on) behind `app:get/setWorktreeWatcher`; toggling applies
  immediately to every open repo — keep the separate `.git`/worktree maps so a toggle never restarts the `.git` watcher.
- Settings → General → Performance → "Rendering" (`CPU render` | `GPU render`; `hardwareAcceleration` in `settings.json`,
  missing = off, Windows only) is read once at the top of `index.ts`: `app.disableHardwareAcceleration()` must run before the app is
  ready, so `app:setHardwareAcceleration` only persists and the change applies on the next launch.
  Next to it, `index.ts` appends `enable-features=NetworkServiceInProcess2`: Chromium's network service runs inside
  the main process instead of a ~13 MB utility process. Only renderer fetches and update downloads use it.
- `repo:changed` carries `(repoPath, source: 'git' | 'worktree')`. Worktree events are debounced 300ms with a 2s
  max-wait (continuous agent/build writes must not starve the panel); the renderer answers them with
  `refreshWorktreeStatus()` (status only), while `.git` events keep the full-refresh path.
- Filter only the root `.git` path in the worktree watcher. Do not reuse the `.git` watcher's `index`/`*.lock` name
  filter — worktree files can legitimately be named `index` or end in `.lock`.
- The `.git` watcher ignores `FETCH_HEAD`: every fetch rewrites it (editors autofetch in the background), and real ref updates
  still arrive through the `refs` / `packed-refs` events.
- Every watcher gets an `on('error')` handler that logs and drops it; a watcher error must never crash the main
  process. Focus refresh + the auto-refresh interval remain the fallback.

## Branch switches & local changes

- `createBranchWithOptions` / `checkoutWithOptions` / `checkoutRemoteWithOptions` all go through
  `withStashedChanges()`: one status, stash (untracked only when the status has any), checkout, reapply. It returns
  `{ stashKept }`; when `git stash pop` fails the entry stays in the stash list and the renderer warns instead of
  swallowing it. Phase timings (status/stash/checkout/reapply) are logged at debug for slow-switch reports.
- Creating a branch at a start point whose **tree equals HEAD** skips the stash entirely: `git checkout -b` only moves
  the ref, so local and staged changes stay in place. `startsAtHeadTree()` checks `git diff --name-only <start> HEAD`;
  only a differing (or unparsable) start point takes the stash path.
- **Do not trust `git stash pop`'s exit code** for that result: simple-git treats a non-zero exit with empty stderr
  as success, and pop reports conflicts on stdout. `withStashedChanges()` captures `refs/stash` after the push and
  reports `stashKept` while that same tip is still there.
- The same simple-git blind spot hits the stash list's Apply/Pop (`applyStash()` returns `{ conflicted }` from
  `git diff --diff-filter=U`) and `git commit` with nothing staged (empty `res.commit` → `commitMessage()` throws, no Undo entry).
- The renderer's `resolveCheckoutMode()` opens the dialog straight from the cached store status when it is dirty (main
  re-checks before stashing); a cached-clean tree still gets one verification `git status`.

## Logging

- Every build (dev, e2e and packaged) appends to `<userData>/logs/git-cano.log`
  (`%APPDATA%\git-cano\logs\git-cano.log` on Windows). Level: debug in dev, info otherwise, overridable
  with `GIT_CANO_LOG_LEVEL`.
- Retention is a 7-day window measured from the **first line's ISO timestamp** (`resetIfExpired()`): once
  that line is older than 7 days the file is truncated (overwritten) and the `.old` file removed. Never use
  file mtime for this — it is refreshed on every write and never ages.
- The retention check runs on the first write after launch and then at most once per hour, so a session
  left running for weeks still resets. Size is still capped at 5 MB, rotating to a single
  `git-cano.log.old` (overwritten each rotation). `emit()` swallows filesystem errors on purpose: logging
  must never take the app down.

## Push & force push

- `push()` reads the branch and upstream from one `for-each-ref` (`headBranch()`), never `git status`. Keep `%(upstream)`:
  `rev-parse @{upstream}` fails on a `[gone]` upstream, which would silently switch the push to the `--set-upstream` path.
- Force push leases on the **remote-tracking ref** (`forceLeaseFlags()`): a remote that moved since the last fetch must reject
  with "(stale info)", because that is the commits the user has not seen. The `ls-remote` tip is only for the cases with nothing
  to protect: no tracking ref (lease = live tip) or a branch gone from the remote (lease = empty). Never lease on the live tip
  when a tracking ref exists — that turns the lease into a plain `--force`.

## Ref names (ambiguous short names)

When a branch and a tag share a name (e.g. `backup`), Git's short ref names get ambiguous, and that leaks
into every command fed a name from the UI:

- `%(refname:short)` stops being the bare name — the tag comes back as `tags/backup` (branch `heads/backup`).
  `listTags()` must use `%(refname:lstrip=2)` so the name always strips exactly `refs/tags/` and round-trips
  through `git tag -d` / `git push refs/tags/<name>`. Never feed a `refname:short` result back to Git as a name.
- Qualify branch refs with `refs/heads/<name>` in `rev-parse`, `merge-base`, and push refspecs — a bare
  `backup` warns `refname 'backup' is ambiguous`, and `git push origin backup` fails with "matches more than one".
- Do NOT qualify `@{upstream}`: `refs/heads/<name>@{upstream}` is a fatal "no such branch". `@{upstream}`
  resolves through `branch.<name>.*` config and only accepts the bare branch name (it is not ambiguous on its own).

## Memory-conscious payloads

- `getLog()` / `getSoloLog()` ship only a body **presence marker** (`%<(1,trunc)%b`, parsed into `CommitNode.hasBody`) —
  never the full `%b`. The graph's message popover fetches the body lazily via `commit:body` → `getCommitBody(hash, dir?)`
  (repo-pinned). Do not put `%b` back into `logArgs()`/`soloLogArgs()`.
- Every log loader (`getLog` / `getLogPage` / `getSoloLog` / `getSoloLogPage`) runs `orderParentsAfterChildren()` (`parsers.ts`)
  on the parsed window: plain `git log` sorts by commit date only, so same-second commits or a skewed clock listed a parent above
  its child and the graph drew wrong lanes. Do not swap it for `--date-order` / `--topo-order` — both walk the whole history
  first (~1s vs ~0.1s for 500 commits of a 200k-commit repo without a commit-graph file).
- `getCommitDetails()` deliberately runs no full `git diff`: the Changes panel only needs files + message, and per-file
  diffs come from `file:commitDiffWithMeta` / `file:stashDiff`. Adding the diff back doubles peak memory for a discarded payload.
- Commit browsing is one git spawn per click: `getCommitDetails()` is a single `git show -m --first-parent --no-renames --raw
  --numstat` (`parseCommitShow`), and DiffView's `getCommitFileDiffWithMeta()` reads the binary/image meta off the same
  `git show` as the diff (`commitDiffMeta`) — no `show -s --format=%P` parent lookup, no `cat-file` probe. Spawns cost tens
  of ms each on Windows and far more on slow machines; do not split these back into separate calls.
- `capDiffLines()` (`MAX_DIFF_LINES` 20k) truncates every diff/snapshot payload with a visible marker; whole-file views
  and untracked files are the reason it exists.
- `logCache` / `branchCache` are MRU-bounded to 6 repos (`cacheLog`, `listBranches`) and survive `closeRepo` only within
  that bound; `getCachedLog` touches the entry. Keep new per-repo caches bounded the same way. Each log entry also keeps at most
  `LOG_CACHE_MAX_COMMITS` (1000) commits — the cache only paints the first page, so a load-more-deep log must not stay resident.
- Size before you read (`git/util.ts`): whole-file views go through `readFileUnder` / `readBlobUnder` (`fs.stat` /
  `git cat-file -s` first) with `MAX_SNAPSHOT_BYTES` (8 MB → "too large to display" marker) and previews with `PREVIEW_MAX_BYTES`;
  binary probes read only the 8 KB window (`isBinaryFile` for worktree files, `gitBlobHead` for blobs). `textToDiffLines`
  (`parsers.ts`) stops at `MAX_DIFF_LINES` while building, so don't wrap its result in `capDiffLines` again (it would re-cut the
  marker). Never go back to reading a whole file/blob just to sniff it or to reject it as too large.
- `hasRemoteCache` answers the per-refresh `remote:has` question without a `git remote` spawn. It is
  invalidated when the repo watcher sees `.git/config`, when `addRemote`/`setRemoteUrl` run, and on
  `closeRepo` (reopen re-checks). Any new remote mutation must invalidate it too.
- Image IPC (`getImageVersion` / `getCommitImageVersion` / `getStashImageVersion`) returns `GitImage` raw bytes, never a
  base64 data URL; the renderer wraps them in blob URLs. Base64 here kept a ~1.37x string per image side on both ends.
- `getChangesContext()` caps each prompt section (`capContextSection`, 20k chars) before joining — the prompt is
  truncated to 16k in `opencode.ts` anyway.

## AI commit messages

All AI logic lives in `src/main/opencode.ts` (renderer never calls model APIs directly;
it goes through the `ai:*` IPC handlers in `main/ipc/ai.ts` → `preload/index.ts`, typed via
`shared/types.ts`).

- `callModel()` is the single HTTP entry point. It talks to three API "families"
  (`responses` for `gpt-*`/`grok-*`/`muse-*`, `messages` for `minimax-*`/`qwen-*`,
  `chat` for everything else incl. all of OpenRouter) selected by `familyOf()`.
- **Reasoning effort**: requests send `effort: 'minimal'` (OpenRouter uses
  `reasoning.effort`, OpenCode Go chat uses `reasoning_effort`, `messages` family
  omits thinking entirely). If the endpoint rejects it with a 400 mentioning
  effort/reasoning, `callModel()` retries `low`, then with no reasoning param.
  Do not raise this for commit messages — the point is speed and not burning the
  small output budget on thinking (`finish_reason=length`).
- **Context scope** (`AiContextScope` in `shared/types.ts`): `generateCommitMessage()`
  forwards it to `getChangesContext()` in `git/changes.ts`.
    - `'staged'` → staged file list + `git diff --cached` only
    - `'all'` → staged + unstaged diff + untracked file previews
    - Rule: `FilePanel.vue` picks `'staged'` when `ui.aiCommitMode === 'off'`
      (Generate only) and `'all'` for auto commit / auto commit + push, because those
      modes run `stageAll()` before committing — the message must match what gets committed.
    - Default at every layer is `'staged'`; never change that silently.
- **Repo pinning**: the AI flow (`generate → stageAll → commit → push`) is slow, so
  `FilePanel.vue` pins `repoStore.repo.path` at the start and passes it through every
  IPC call (`ai:generateCommitMessage`, `file:stageAll`, `commit:message`,
  `remote:push`). The main process resolves those via `getRepoFor(dir)` — never the
  mutable global active repo — so a tab switch mid-flight can't stage/commit/push the
  wrong repo. If the tab changed while generating, the renderer discards the message
  (it describes the old repo) with a warning instead of filling the new repo's box.
  New repo-scoped git operations must follow this pattern (optional `dir` param →
  `getRepoFor`), not `getRepo()`.
- **Availability gate**: `canGenerate` in `FilePanel.vue` is false during merge/rebase/cherry-pick
  conflict flows (the panel shows conflict actions then) — the command-palette one-shot
  path shares this gate.
- **Commit-box indicator**: `FilePanel.vue` shows the short model name plus a mode dot
  (green = Generate only, orange = Auto Commit, red = Auto Commit & Push); the full
  `provider: model` label lives in the `title` tooltip.
- **Conflict labels + view**: `repoStore.oursLabel` is the current branch during any conflict
  flow, `theirsLabel` is the merge source or cherry-picked short hash (fallbacks
  `current`/`incoming`); any conflict state clears `selectedCommit`/`selectedStash`/
  `selectedFile` so `FilePanel` returns to workdir Changes. Continue/abort buttons
  share equal width and truncate long labels via `.conflict-label` ellipsis.
- **Cancellation**: while generating, the AI button doubles as Cancel. The renderer
  calls `ai:cancelGenerate` (keyed by pinned repo path); the main process aborts the
  in-flight `fetch` via a per-key `AbortController` (`cancelModelCall`). A cancelled
  run surfaces a warning toast, never the error dialog.
- **Provider families**: `familyOf()` matches on the bare model id (any `provider/`
  prefix is stripped). All three families authenticate with `Bearer` only.
  `callModel()` logs the chosen family/endpoint at debug level (never the token).
  `extractContent()` for `responses` prefers the `type: 'message'` output item so a
  reasoning summary can't become the commit message.
- **OpenCode Go session header**: every Go request sends `x-opencode-session` (one
  `randomUUID()` per generate call, reused across the effort-fallback retries) plus a
  `git-cano/<version>` user agent — Go's docs require non-OpenCode clients to identify
  the conversation for routing and prompt caching. Dropping either one makes Go fail with
  "Request is missing x-opencode-session". OpenRouter requests keep their own
  `HTTP-Referer` / `X-Title` headers instead.
- **Budgets**: commit generation uses 512 output tokens; on a persistent length cutoff
  (after the `minimal → low → none` effort fallbacks) it retries once with a doubled
  budget (cap 2048). `testConnection()` uses production-like conditions (128 tokens,
  empty replies rejected) so a pass means real generation likely works.
- **Context hygiene** (`getChangesContext()`): untracked previews skip binary files
  (NUL-byte probe) and files >256KB with an `(content omitted)` marker; prompt
  truncation (`truncateForPrompt()`) cuts on a line boundary. Empty model replies are
  logged raw to the log file but shown to the user as a clean message.
  `cleanModelMessage()` strips fences plus one layer of surrounding quotes/backticks.
- **Model catalogs**: OpenCode Go lists exactly the Go catalog (`GO_MODELS_URL`); the Zen
  catalog is deliberately never merged in — its free lineup is blocked for third-party
  clients (403 "only from within OpenCode") and would not route through the Go endpoint.
  Free-tier detection (`-free` suffix) lives only in `isFreeZenId()` (`shared/models.ts`)
  — never re-implement it. Offline fallback is per-provider (`lastKnownModels(provider)` —
  OpenRouter falls back to its own persisted list, not `[]`).
- `COMMIT_SYSTEM_PROMPT` enforces one-line Conventional Commits output; keep it terse.

## Undo journaling

Undo toasts (`utils/undo.ts` → `notifyUndoable` in the renderer) journal their pre-op state in
`main/git/` slices (`commits.ts`, `conflicts.ts`, `rebase.ts`, `stash.ts`): commit/amend, revert,
squash, soft/mixed reset, rebase (native + interactive), cherry-pick, merge, and stash delete.
State is kept in per-repo stacks, cap 10, cleared on `closeRepo`. Undo resolves through an id-guarded
`git:undo` IPC call so a stale toast can't undo a newer action.

Rules: journal only fully recoverable ops — hard reset and anything already pushed are excluded
(no entry = no Undo button, plain toast); history-rewriting ops journal only from a clean tree
(dirty tree = plain toast, and interactive rebase refuses to start dirty); destructive restores
re-check dirtiness at undo time so a retry stays possible; cross-branch fast-forward merges use a
`branchTip` entry restored via compare-and-swap `update-ref`; undo paths must `bumpStashList()`
because `StashPanel` loads outside `refresh()`. Squash reuses the `commit` undo kind (`reset --soft
headBefore` restores the range, the tree is identical) — do not add a new undo kind for it. Conflict
flows (merge/cherry-pick/rebase continuations) are owned by abort — never journal them.

## Reflog

- Recovery net beyond the undo toast window: `listReflog(limit)` / `restoreReflog(ref)` in
  `main/git/history.ts` (`reflog:list` / `reflog:restore` IPC, `window.api.reflog` / `restoreReflog`,
  `ReflogEntry` in `shared/types.ts`). Unborn branches have no reflog — git exits non-zero,
  so `listReflog` catches and returns `[]` (modal shows "No reflog entries", never a raw fatal).
- Modal (`ReflogModal.vue`, styles in `modern-ui.css` `.reflog-*`, design 3A): a segmented
  filter (All / Commits / Checkouts / Resets & rebases), a round icon chip per action via
  `actionKind()` (commit/reset/checkout/rebase/merge/cherry/revert/branch), day labels,
  relative time (`formatCommitDate`), and a Restore pill behind
  `confirmDialog`. Opened from the command palette (`Reflog` item,
  repo-gated); visibility flag is `repoStore.reflogOpen`.
- Rules: restore requires a clean tree (dirty = disabled buttons + warning, no auto-stash);
  the restore itself journals a hard `reset` entry so it stays undoable (with the usual
  dirty-tree retry guard).

## Interactive rebase

- The engine is the real `git rebase -i` (`startInteractiveRebase(baseRef, entries)` in
  `main/git/rebase.ts`, `rebase:start` IPC → `window.api.rebaseStart`). Do NOT go back to replaying
  commits with `cherry-pick` — that could not squash/fixup and replayed the whole plan on resume.
- Repo pinning: `RebaseEditor.vue` captures `repoStore.repo?.path` when it opens and passes it to
  `rebase:plan` / `rebase:start`; main resolves it via `getRepoFor(dir)`. The modal can outlive a
  tab switch, so the rebase must never target whichever repo is active at Start time.
- `startInteractiveRebase` refuses to run while another rebase/merge/cherry-pick is open
  (`rebase-merge`/`rebase-apply`/`MERGE_HEAD`/`CHERRY_PICK_HEAD`) — otherwise `git rebase -i`
  fails and the pause-detection would misreport it as a paused rebase.
- The todo is written by us: a Node helper runs through `ELECTRON_RUN_AS_NODE` as both
  `GIT_SEQUENCE_EDITOR` (writes `git-rebase-todo`) and `GIT_EDITOR` (writes the reword/squash
  message). It reads the plan JSON (`.git/git-cano-rebase-plan.json`) via the `GITCANO_REBASE_PLAN`
  env var — never name it `GIT_*`, simple-git's environment guard strips/blocks those.
  `GIT_SEQUENCE_EDITOR` must stay in `SAFE_UNSAFE_OPTIONS.allowEnvironment`.
- The message helper parses COMMIT_EDITMSG's "Last command(s) done" block and keeps the last
  `reword|squash` line: a squash followed by fixup(s) opens the editor once and the block ends with
  the fixup, so the last command is not the one carrying the message.
- Conflict and `edit` pauses are detected by `rebase-merge`/`rebase-apply` existing after the call;
  they are NOT an error — the rebase stays in progress and the Changes panel (`FilePanel.vue`,
  which already handles `repoState.rebasing`) resolves/continues/aborts it. A failure with no rebase
  state is a real error (plan cleaned up + thrown).
- `edit` pauses with no conflicts: `FilePanel.vue` shows the commit box plus an Amend button
  (`amendStoppedCommit` → `commitWithAmend(msg, true)`), because `git rebase --continue` on staged
  changes makes a new commit, not an amend.
- `split` was removed — `git rebase -i` has no such command. Offered commands: pick / reword /
  squash / fixup / edit / drop.
- `getRebasePlan` lists `--no-merges baseRef..HEAD`; merges are dropped by the rebase, matching
  git's default (no `--rebase-merges`).
- Undo is journaled only on completion: the interactive rebase records `origHead` in
  `interactiveRebases` and pushes a hard `reset` entry when it finishes (in `start` or in
  `rebase:continue`). `rebaseContinue` returns `{ completed, undoable }` so FilePanel offers Undo
  only for the interactive rebase, never for a pull-rebase completion.
- `RebaseEditor.vue` (design 1B) shows the plan beside a live Result preview
  (`utils/rebaseResult.ts` `previewRebase()`: what the branch looks like after squash/fixup/drop).
  No per-command shortcut keys — commands change through the select only.
- `RebaseEditor.vue` is a planner only: it emits `done` (completed → App shows the Undo toast) or
  `paused` (conflicts/edit → modal closes, warning toast, FilePanel takes over).

## Squash

- Squash is HEAD-range only: `getSquashPlan(target)` / `squashCommits(base, message)` in
  `main/git/rebase.ts` via `reset --soft base` + one commit (`squash:plan` / `squash:run` IPC,
  `squashPlan` / `squashCommits` on `window.api`, `SquashPlan` in `shared/types.ts`; its `stats`
  is `git diff --shortstat base HEAD` for the After card of `SquashModal.vue`, design 2B).
  Middle-slice squash is deliberately unsupported — it would need commit replay.
- Selection (`GraphView.vue`): `Shift+click` extends a range from the last pick (or the open
  commit); plain click / `Esc` / right-click elsewhere clears. The scope is always
  HEAD..oldest pick with gaps auto-filled, so skipping is structurally impossible — never add
  a control that breaks contiguity. The context menu (`CommitContextMenu.vue`,
  `squashCount`) only shows Squash when the scope has ≥2 commits.
- The scope is measured on the current branch's **HEAD chain** (`headChain` / `chainIndex` in
  `GraphView.vue`: from HEAD following `parents[0]`), never the raw graph index. `getLog` lists
  every ref (`--branches --remotes --tags`), so row 0 is not necessarily HEAD — index-based
  counting let HEAD / other-branch rows offer Squash, which then failed in `getSquashPlan`
  ("Select an older commit" / "Only commits on the current branch can be squashed"). Commits
  off the chain (including merged-branch commits) get no Squash, matching the merge rejection.
- Modal (`SquashModal.vue`, styles in `modern-ui.css` `.squash-*`): lists the exact range
  newest-first with HEAD / keeps-message badges, defaults the message to the oldest subject
  with the FilePanel-style soft length counter, and blocks on a dirty worktree.

## Open in external apps

- `runCmd()` (`src/main/openIn.ts`) launches every "Open in" target (VS Code, Terminal, Kiro, Rider,
  Visual Studio). It must spawn with `detached: true` + `unref()`: libuv puts every non-detached
  child in a kill-on-close Windows job, so quitting git-cano would terminate the launched app
  (VS Code closed along with it). Never couple the launched app's lifetime to git-cano.
- The promise resolves the moment the OS created the process and rejects only when spawning
  fails (exe missing / no permission). Never treat the launcher's exit code as the operation's
  result — JetBrains launchers hand the path to an already-running IDE and exit with the handoff
  status, which is non-zero while the IDE is starting, updating or closing (observed codes
  1/2/6/16 against a running Rider) even though nothing is wrong here. Non-zero exits are logged
  (warn) for diagnosis only; what happens after the process exists is the OS/app's job to surface.
- `openFileInEditor()` (`app:openFileInEditor`) opens one working-tree file, not the repo: it resolves
  `repoPath + file`, checks the file exists, and passes that absolute file path to the editor.
  Commit/stash views use the same current worktree copy. `repoPath` is only the launcher cwd.
  Rider's C# solution picker (`csharpOpenTarget`) must never
  run for this path; `editorOpenTarget()` keeps the file as-is. The `default` target is Notepad on
  Windows, the system default text editor on macOS (`open -t`) and the OS file association on Linux;
  `notepadpp` is Notepad++ on Windows and Nextpad++ (the macOS port) when installed.

## Terminal panel (PTY)

- `src/main/terminal.ts` owns one PTY per terminal id and nothing else. It must stay free of any
  coupling to repo lifetime: `disposeTerminalsForRepo` is called by the renderer's "close repo tab"
  action only, because `switchWorkspace` closes git instances too and its shells have to survive.
  `disposeAllTerminals` runs on `before-quit`/`quit`; a session must never outlive the app.
- `node-pty` is loaded lazily with `require` inside a try/catch (a missing/mismatched native module
  must degrade to an "unavailable" message, never crash the app), and it must stay in
  `rollupOptions.external` — bundling it breaks the relative `require` of its own prebuilt `.node`
  files. It is N-API, so no `@electron/rebuild` step exists or is needed.
- **Windows shells must force UTF-8 as their first action** (`shellCommand()`): ConPTY opens the
  pseudo-console with codepage 437, so anything writing raw bytes (`type`, `git log`, most CLI tools)
  comes out as mojibake. `cmd.exe` gets `/k "chcp 65001 >nul"` and both PowerShell flavours get
  `-NoExit -Command "chcp 65001 > $null; [Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)"`
  (`POWER_SHELL_ARGS`). The BOM-less `UTF8Encoding($false)` matters on Windows PowerShell 5.1:
  `[System.Text.Encoding]::UTF8` (BOM-emitting) tears the whole process group down under ConPTY —
  Electron's main process exits code 0 the moment the shell runs it, so picking Windows PowerShell
  closed the app. Setting `CHCP` in the spawn env does NOT work — only the in-session `chcp`
  call does.
- Shell choices are `cmd | powershell | pwsh`, and **`pwsh` (PowerShell 7) is the default** — it is an
  optional install, so `shellCommand()` resolves it through a cached PATH scan (`hasPwsh()`, no
  subprocess) and silently falls back to Command Prompt when pwsh.exe is missing. The settings hint
  says so, and the resolved label is what the tab shows (`pwsh 1` vs `cmd 1`). `powershell` is the
  in-box Windows PowerShell 5.1.
- **The `pwsh` probe must match both install flavours**: MSI installs a real file at
  `%ProgramFiles%\PowerShell\7\pwsh.exe`; the Microsoft Store installs an AppExecLink alias at
  `%LOCALAPPDATA%\Microsoft\WindowsApps\pwsh.exe`. `fs.existsSync` FOLLOWS that alias into the
  locked `Program Files\WindowsApps` package folder and fails with EACCES, so Store installs looked
  "not installed" and every terminal silently fell back to cmd. The PATH scan therefore uses
  `shellFileExists()` (`fs.lstatSync`, accepting `isFile()` or `isSymbolicLink()`) — do not
  "simplify" it back to `existsSync`. Spawning the alias works fine; only the probe was broken.
  PowerShell 7.7+ is MSIX-only, so this path matters more over time, and when both flavours are
  installed whichever is first on PATH (Machine before User — normally the MSI) wins.
- `createTerminal` is idempotent per id (a remounted panel re-sends the same id and gets its live
  shell back) and clamps cols/rows, because xterm briefly reports 0 while a panel is hidden.
- **Shell PATH is augmented with user bins** (`terminalEnv()`): a GUI launch inherits a login-time
  PATH snapshot, so CLIs in npm-global/Scoop/WinGet/`~/.opencode/bin` resolve outside the app but
  not inside it. Only dirs that exist and are missing are prepended (pure merge in
  `shared/terminalPath.ts`, never replacing existing entries). The PATH key is resolved
  case-insensitively (`Path` on Windows) — `hasPwsh()` reads it the same way, do not revert it to
  `process.env.PATH` alone.
- **Always spawn with `useConptyDll: true` on Windows.** The OS ConPTY (Win11 26200) corrupts Thai
  in TUI redraws: typing `สวัสดี ยังทำงานอยู่ไหม` into opencode's prompt rendered
  `สวัสดี ยังานอยู่ไ` plus a stale fragment of the previous placeholder — the same input renders
  exactly with node-pty's bundled `conpty.dll`. That is the opposite trade-off from speed: the
  bundled DLL withholds the first screen for ~3 s (measured 3018 ms vs 18 ms, resizes do not help),
  then streams normally (echo latency 1 ms), so `TerminalView` shows its "Starting shell…" hint until
  the first chunk. Never drop the DLL to make startup faster — it silently mangles Thai in TUIs.

## Updates & releases (main process)

- In-app download/install (`downloading` → `downloaded`) works only in the installed
  Windows build: `src/main/updater.ts` wraps `electron-updater` (`autoDownload: false`,
  progress/error events forwarded as `update:progress` / `update:downloaded` /
  `update:error`), exposed via `update:*` IPC (`preload/index.ts`, typed in
  `shared/types.ts`). `isAutoUpdateSupported()` is win32 + packaged;
  everything else falls back to `update:openRelease`.
  `electron-updater` is loaded lazily (`loadUpdater()`, a dynamic `import()`) on the first download/install, never at
  startup — it drags in ~150 modules, and update checks run in the renderer. Keep it out of every static import.
- Windows/Linux have **no menu bar** (`Menu.setApplicationMenu(null)` in `setupMenu()`,
  `main/index.ts`): nothing in it was used, so there is no Reload / DevTools / zoom /
  close-window accelerator either. What's new lives in the Tools modal. macOS keeps a
  menu (the screen-top bar always shows one, and Cmd+C/V/A need the Edit menu): a
  hand-written app menu with `{ role: 'about', visible: false }` to hide the stock About
  dialog, File → Close on Cmd+Shift+W, Edit, View → fullscreen only, and a hand-written
  Window menu (the stock `windowMenu` role can't be extended) with What's new and About
  Git Cano → the repo. The Tauri build (`src-tauri/src/menu.rs`) mirrors this.
- Release flow & checklist live in the root `AGENTS.md` → Releasing. Per version the
  Setup `.exe` comes from `pnpm dist:win` (NSIS) and the Mac arm64 dmg from
  `pnpm dist:mac`; the `latest.yml` next to the Setup `.exe` is required — it is the
  electron-updater feed. `release/` is gitignored, never committed. Unsigned macOS
  builds stay manual-download (SmartScreen/Gatekeeper bypass stays in README).
