# src/renderer/src/stores — AGENTS.md

Pinia store rules. Loaded automatically when working under
`src/renderer/src/stores`. Overall architecture lives in the root `AGENTS.md`;
app-level UI rules live in `src/renderer/AGENTS.md`.

## Store responsibilities

- `repo.ts` — repo tabs, selected commit/file/stash, commit files, branches/tags,
  solo state, and all repository loading.
- `ui.ts` — persisted UI state (theme, interface font family, font size, zoom, panel widths/heights,
  shortcut overrides, update cadence, AI mode, blame lens). Panel sizes persist to
  localStorage; new resizable regions follow the same pattern (`ref` + `persist.pick`
    - mousedown drag handler).
- `updater.ts` — shared update-check state (NOT persisted: every launch starts `idle`
  so the sidebar update button stays hidden until a check finds a newer release).
- `workspace.ts` — named workspaces, each with its own persisted repo-tab session
  (paths + active tab).
- `uiTransient.ts` — the single owner of ALL toast/error feedback (see
  `src/renderer/AGENTS.md`).
- `terminal.ts` — the terminal panel's shells, keyed by repo path (memory-only, never persisted):
  a flat `tabs` list (all live shells, single and grouped), `groups` (`TerminalGroup`: id, name,
  bound number, binary `PaneLayout` with >= 2 leaves, remembered `activeId`), `entryOrder` (strip
  order of single tab ids and group ids), `activeEntryId`, and `activeId` (always a member of the
  active entry). Invariants: every shell belongs to exactly one entry, every entry is in
  `entryOrder`, a group left with one leaf collapses to a single tab, and each group's `activeId`
  stays a member. Actions: `openTerminalTab` (always a new single entry; cap still counts shells),
  `setActiveEntry` / `setActiveTerminal`, `dropTerminalPane` (single tab pill onto a pane edge
  creates/joins a group; pane chip moves inside its group), `removeTerminalPane` (detaches a pane as
  a single tab after the group and collapses when one remains), `dissolveTerminalGroup` (replaces the
  group entry with its members in reading order), `renameTerminalGroup` / `renameTerminalTab` /
  `entryLabel` / `tabLabel`, `closeTerminalGroup` (disposes each member individually),
  `closeTerminalTab` (group-aware, collapses per the rule above), `reorderEntries` (strip order only),
  `swapTerminalPanes` / `setSplitRatio` inside the active group, hidden/expanded state and panel
  height, plus the close / kill-all actions that ask the main process to kill PTYs. Hiding is not resizing:
  `hideTerminals(path)` keeps `expanded` and only flips `hidden`, so every hide gesture (the header
  chevron, Ctrl+`/ the palette) brings the overlay back as it was — the minimize button is the only
  way out of full mode. Panel lifetime rules are load
  bearing: closing the REPO TAB always asks through`ConfirmDialog`first (the ✕ and Ctrl+W share`repo.ts closeTab`), then kills that repo's shells (`closeRepoTerminals`); a workspace switch must
  not confirm or kill — it only recycles git instances.
  Terminal preferences (`ui.terminalShell`, `ui.terminalFontSize`, `ui.terminalFontFamily`, `ui.terminalMaxTabs`,
  `ui.terminalFullWidth`, `ui.terminalBackground` + `ui.terminalBackgroundColor`) are persisted in `ui.ts`, but
  live terminal sessions are not.

## Repository loading and performance

- `repo.ts` loads local repository data (status, history, branches, and remote existence) before
  marking the repo as loaded. Local tags + remote tag status are opt-in (`refresh(..., withTags)`
  via `refreshWithTags()`): tab switches always reload local tags, and tag mutations, fetch/pull and
  the TAGS refresh button reload both — everything else skips them so routine refreshes spawn no tag
  commands.
- Remote tag status is network-bound and must stay outside the awaited refresh batch.
  `loadRemoteTags()` runs it in the background, keeps a loading state for the TAGS section, and
  ignores results from an inactive repo.
- `listRemoteTags()` uses a separate `plainGit()` instance so the background network request does
  not block local Git commands. Do not put this request back into the main refresh `Promise.all()`
  without a deliberate product decision.
- A tab switch never goes to the network for remote tags (product decision): `remoteTagsByRepo`
  (memory-only, keyed by repo path) keeps each repo's last `ls-remote` list, and the switch paints it.
  Only `refreshWithTags()` callers (fetch/pull, tag actions, the TAGS refresh button) check the
  remote again; a repo never checked this session is checked once on open. Tags pushed from another
  machine therefore show up after the next fetch or refresh — that staleness is accepted. Never
  paint `[]` for a repo that has a remembered list: the tag menu would offer Push for tags already on
  the remote.
- Workspace switches close only repositories that are not present in the destination workspace,
  open target repositories concurrently, and pass the already-computed active-repo status into
  `selectTab()` to avoid a duplicate `git status`.
- Index/worktree-only actions (`markResolved`, stage/unstage, discard) go through
  `refreshIndexStatus()` — status + repo state only, never the log/branch/remote spawns, because
  none of those can change without a ref update. It runs inside `withBusy()` and deliberately has
  no busy guard and no escalation (unlike `refreshStatusOnly()`); anything that touches HEAD, refs
  or tags must keep the full `refresh()`.
- The repo-changed watcher echo is deduped by time: `refresh()` records `lastRefreshAt`, and
  `App.vue`'s `debouncedRefresh()` calls `refreshStatusOnly()` instead of a second full refresh
  when `refreshAge()` is under the dedupe window. Do not drop that verification step — it is what
  escalates a genuine external change that happens to land inside the window.
- Worktree watcher events (`source === 'worktree'`) take `refreshWorktreeStatus()` — one status
  spawn, swap only on a changed signature, **never** escalate to `refresh()` (worktree edits cannot
  move refs/branches/remotes; the `.git` watcher owns those). `App.vue` ignores them while
  `document.hidden` and for repos that are not active; focus/auto-refresh stay the fallback when the
  watcher setting is off.
- Keep the local loading indicators honest: local tags and remote tag status have separate loading
  states, and local tags should remain visible while remote status is loading.

## Renderer performance invariants

- Heavy overlays (`DiffView` + the syntax tokenizer, `FilePreviewModal` → marked/DOMPurify,
  `ToolsModal`, `CommandPalette`, the blame/history/reflog/rebase modals) are `defineAsyncComponent`
  chunks in `App.vue` and are prefetched through `requestIdleCallback` after boot. Keep the boot
  bundle free of them — a static import puts them back in the 600 KB+ main chunk.
- Persisted splitters (sidebar section handles, `summaryHeight`, `conflictOutputHeight`, panel widths)
  wrap their mousemove gesture in `beginPersistenceBurst()` / `endPersistenceBurst()`
  (`utils/persistStorage.ts`): the persistedstate plugin writes the whole picked state per mutation,
  so a drag would otherwise hit localStorage every frame. Outside a burst writes stay write-through —
  never reintroduce a timed debounce, it can clobber an external localStorage edit on reload.
- Big payloads that are only ever replaced wholesale stay out of deep reactivity: `commits` entries are `markRaw`, each tab's
  `status` is assigned as `markRaw(status)`, `branchList` / `tagList` and DiffView's `lines` / blame maps are `shallowRef`.
  Mutating any of them in place would no longer re-render — replace the value instead.
- Commit details (`repo.ts`) are cached per hash (MRU, 30 entries — a hash names immutable content) and loaded one request
  at a time: while one is in flight a new selection only waits, and the finished request moves straight on to whatever is
  selected then, so holding an arrow key through the graph never queues a spawn per row.
- `refresh()` keeps the current `commits` array when the fetched log has the same hashes and refs (`sameLog`), so watcher/focus
  refreshes don't make GraphView rebuild its per-commit indexes. GraphView sizes the author/date columns from the whole log, not
  the search-filtered rows.
- Watchers in a component must be created synchronously in setup — one created after an `await` (e.g. inside an async
  `onMounted`) has no component scope and is never stopped on unmount (this leaked one closure per closed terminal).
- The sidebar TAGS list is windowed (`Sidebar.vue`, `uniformWindow()` in `utils/virtual.ts`): only the rows in view plus 8 rows of
  overscan are rendered between two spacers, with the row pitch read from the rendered rows. git/git's ~1000 tags were ~6000 elements that
  every repo switch tore down and rebuilt (a full-document style recalc each time) — never go back to `v-for` over the whole list.
  Home/End go through `onTagListKeydown`, which scrolls to the end of the list first, so they still reach the first/last tag.
  See `docs/repo-switch-perf.md`.
- The Changes panel's row groups (all files, staged, unstaged, ignored, commit) are windowed the same way (`FilePanel.vue`,
  `windowRows()` over `buildPrefix`/`windowFor`): each group renders only the rows in view between its own two spacers, inside the one
  `.file-groups` scroller — except Ignored, which lives in its own resizable `.ignored-box` (`ui.ignoredHeight`) under the list and
  windows against that box's scroller. Row pitch is measured per group and per row kind (folder vs file) from the rendered rows. A branch switch
  that un-ignores a build folder (14k untracked files) built ~174k elements and froze the window for 4+ s — never render a whole
  group again. The conflicted group stays plain (it is always short). Home/End go through `onFileListKeydown`.
- `GraphView` keeps a per-commit lowercase search haystack (`searchHaystack`) and `DiffView` keeps
  `searchableLines` per diff; do not go back to building/lowercasing those strings inside the filter
  on every keystroke.
