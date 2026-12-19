# src/renderer/src/components — AGENTS.md

Panel/modal component patterns. Loaded automatically when working under
`src/renderer/src/components`. App-level UI rules live in
`src/renderer/AGENTS.md`; store rules live in
`src/renderer/src/stores/AGENTS.md`.

## Context menus

- **Keyboard behaviour is shared**: every menu root is `role="menu"` and calls
  `useMenuKeyboard` (`utils/menuKeyboard.ts`) — no local document Escape listeners. The
  composable focuses the first item, cycles with Arrow Up/Down + Home/End, closes on
  Escape/Tab and restores focus. Submenu triggers need `aria-haspopup="menu"`,
  `:aria-expanded="submenuOpen"` and a `.keyboard-open` class (alongside `:hover`);
  ArrowRight opens/focuses the submenu, ArrowLeft/Escape closes it back to the trigger.
- **Context menus are per-feature SFCs**: `CommitContextMenu.vue` (graph commits),
  `LocalBranchContextMenu.vue` (local branches), `TagContextMenu.vue`,
  `StashContextMenu.vue`, `RepoTabContextMenu.vue`, `FileContextMenu.vue`. The shared
  `ContextMenu.vue` is only for generic dropdown menus (e.g. remote branches in the
  sidebar and the `OpenInButton.vue` short-label menu: Folder / Terminal / VS Code,
  plus Kiro / Visual Studio / Rider when installed). The command palette mirrors
  it through a repo-gated `Open in…` drill-in mode (same options/conditions, `ExternalLink`
  chip) rather than flattened rows
  and the same conditions; availability is cached per repo path for the session in
  `utils/openIn.ts` (`peekOpenInTargets` / `fetchOpenInTargets`) and shared with
  `OpenInButton.vue`, so the main-process scan runs once per repo.
  Open-in Folder /
  Terminal use the codicon `folder` and `terminal` icons in both places.
  Palette command items must `close()` before acting/emitting (mode switches like
  Repo…/Branch…/AI…/Open in… excepted) — otherwise the palette stays open over the next dialog.
  AI actions live behind an `AI…` drill-in mode (`Sparkles` chip), gated by `aiCanRun`.
  Typing at the outermost level additionally surfaces query-driven `Open in` / `Repositories` /
  `Branches` / `Workspaces` / `AI` / `Settings` sections (top hits only — the full lists stay in
  their drill-in modes; Settings is flat by design). The repo, branch and workspace rows mark the one
  already in use with green `current` text at the row's end (`.palette-badge`, `current` flag) — the checked-out
  branch is included in the list, leads it, and picking it only closes the palette (never re-checkouts);
  detached HEAD stays out. The Settings rows are the Tools modal's tabs
  by name (`SETTINGS_TABS` in `utils/settingsTabs.ts`) and open it straight on the picked tab — the
  modal watches `props.initialTab` so an already-open modal follows a palette pick (the palette z-95
  opens over the modal). Each row also carries a `search: 'settings'` text, so typing setting(s)
  lists every tab.
  **Palette layout (design B "detail on focus", picked from a mockup — keep it quiet)**: a borderless
  filled pill field on top (`--surface-2`, design C's field), holding the drill-in breadcrumb (`.palette-chip`, `‹ <icon> <mode>`)
  and, at its end, `repo · branch` as muted text (`.palette-context`; branch dropped on a detached HEAD).
  Idle commands are grouped Sync / Go to / Actions / App (`group` on each base item; `Stash changes` is
  offered only while the tree has changes, it emits `create-stash` for App's `StashCreateModal`); typing
  folds them back into one Commands section ahead of the query-driven ones. Section headers are small
  blue chips (a 14% `--teal` pill with `--teal` text, `.palette-section-header`; `--teal` is the true blue in dark, `--blue` is sky) — no count. A 1px `--line-soft`
  hairline (`.palette-section-divider`, rendered before every header except the first) separates the groups. Rows are **one line**, 32px pills: a bare 15px muted icon (no
  circle tile — only the Pull/Push/Fetch and AI-mode icons keep their toolbar colour via `accent`), the
  label (typed text in green via `splitLabelMatch` in `utils/palette.ts` — never the teal/blue the user
  found hard to read), and a muted end slot: green `current` text, `.palette-hint` (repo workspace — e2e
  asserts its exact text), the shortcut as plain text (`ui.getShortcut`, `⌘` on macOS, no key caps) or
  a chevron for drill-in rows. Hover and the active row share one faint tint (35% `--surface-selected`).
  The `description` (branch rows: short hash + ↑↓ from `BranchInfo`; repo rows: the path) is shown
  **only for the active row**, in the `.palette-detail` bar at the bottom with `↵ open` / `↵ run` — do not
  bring back a second line on every row, the context strip, key caps or the footer. Descriptions are
  static text: keep them free of the labels e2e locates by `hasText` on `.palette-item`.
  Follow the stash pattern: export a `*MenuState` interface from the component, pass it
  through a single `menu` prop, emit a typed event per action, and import icons directly
  inside the SFC — never grow `ContextMenu.vue`'s icon registry for feature-specific items.
- **Menu roots are `<Teleport to="body">`**: the mini sidebar clips its subtree with
  `clip-path` (the wipe reveal), which also cuts a `position: fixed` menu mounted inside
  `.sidebar` at the panel's right edge. Keep the teleport in every menu SFC — the
  branch/tag/stash menus and the shared `ContextMenu.vue` (remote branches) all live in
  the sidebar. `useMenuKeyboard` and the document mousedown close work unchanged through it.
- **One shared menu look (`.ctx-*` in `modern-ui.css`)**: every menu SFC keeps its own root/item
  classes (`.commit-menu-item`, `.file-context-menu-item`, … — e2e locators and theme overrides hook
  on them) and adds the shared ones: `.ctx-menu` root, `MenuHeader.vue` identity row (round tone
  chip + title + subtitle: hash/subject, branch + ↑↓, file + folder, tag, stash), `.ctx-label`
  section labels (CHECKOUT / SYNC / …), `.ctx-item` rows (30px, **pill radius** like every other row —
  user decision), `.ctx-hint` muted right-edge text, `.ctx-desc` second line for risky actions, a
  `.ctx-danger` zone (red-tinted top rule + DANGER label) holding destructive rows above the copy
  row, `.ctx-wrap`/`.ctx-sub` submenus and the file menu's `.ctx-strip` of round Open-in buttons
  (the real editor icons from `EDITOR_ICONS`, never letter badges). Do not add new per-menu
  item/separator/submenu CSS — extend `.ctx-*`. Hints are `aria-hidden="true"` so accessible names
  stay the plain label (e2e matches `Checkout dev` exactly).
- **Tab color menu** (`RepoTabContextMenu.vue`, design A "Swatch grid", picked from a mockup): the
  `.ctx-menu` shell with a `MenuHeader` whose chip takes the tab's color (`--tone`), an 8×2 grid of 24px
  round swatches from `REPO_TAB_COLOR_OPTIONS` (16 colors, green and pink first; the original seven keep
  their hex so earlier picks still show as active), a caption naming the hovered/focused or picked color
  with its hex, then `Custom color…` (a hidden native `input[type=color]` inside a `ctx-item` label),
  `Clear color`, and `Kill all terminals` in `.ctx-danger`. Light swatches take a dark check
  (`--on-accent-dark`). e2e locates `.repo-tab-color-option[title=…]`, `.repo-tab-menu-clear` and
  `.repo-tab-menu-action` — keep those classes.
- **Icons sit in circles; labels are hover-only**: `.ctx-ic` is a 22px circle (`border-radius: 50%`)
  tinted with the row's tone at rest — semantic classes (`.green`, `.orange`, `.blue`, `.pink`,
  `.purple`, `.accent` teal, `.danger` red) set `--tone`. The label stays neutral
  (`--text-secondary`) at rest and takes the tone plus a 12% row tint on `:hover` /
  `:focus-visible`; `:disabled` rules stay last so locked rows never take the color. Do not
  reintroduce a permanently colored menu label, and keep icon chips round (never rounded squares).

## DiffView & diff rendering

- **DiffView overlay**: opens as a floating card over the tab bar + sidebar + graph when a
  file row is clicked (right pane stays interactive for switching files). It is rendered as a
  direct child of `.app` — **not** inside `.app-body` — because `.app-body` has
  `overflow: hidden` and would clip anything extending above it. Has fullscreen toggle and
  close (✕). **DiffView and `FilePreviewModal` share one fullscreen flag** (`uiTransient.overlayFullscreen`):
  a preview opened from a fullscreen diff opens fullscreen, toggling either toggles both, so the two
  never sit in different modes. `App.vue` resets it once both are closed, so the next diff opens
  windowed — keep that reset. In split and compare mode each pane keeps its own horizontal scrollbar, synced both ways
  via `onPaneScrollX` — do not hide one side again.
- **DiffView header is two rows**: `.diff-header` (row 1, the class the other overlays share) says
  which file — dimmed folder + bold name (`.diff-path`, the folder truncates first; `.diff-header strong`
  stays the bare file name), the source as a teal `.diff-source-chip`, `+N −M` (`diffStats`, hidden
  for loading/binary/image/full-file) — and holds the file-level actions (editor buttons, Preview,
  fullscreen, ✕). `.diff-toolbar` (row 2, DiffView only, wraps when narrow) holds how/where: labeled
  `.segmented-btn.labeled` view modes `Inline | Split | Compare`, the icon-only display options
  `Headers | Wrap | Hide whitespace | Blame | Full file` (plain 24px `.segmented-btn`, the name lives in
  the title only), then find-in-diff pushed right with the change counter after it. Button titles are e2e
  locators — keep them.
- **Headers toggle** (`ui.diffShowHeaders`, persisted, **off by default**): hides the `diff --git` /
  `snapshot` file header and the `@@` hunk rows (`isHeaderRow`). DiffView keeps the IPC payload in
  `loadedLines` and derives the on-screen `lines` from it, so plans, tokenizer contexts, search and
  change navigation all index the filtered array; other meta rows (the `capDiffLines` truncation
  marker, `\ No newline…`, too-large/binary notices) are never hidden, and `fullFileView` reads the
  snapshot marker from `loadedLines`. Hunk staging counts ordinals on `loadedLines`: the inline
  `+ Stage hunk` button sits on the `@@` row when headers show, else on the hunk's first changed line
  (`hunkOfFirstChange`). While the headers are hidden, the first row of each hunk carries a 12px band
  with a dashed divider and a `⋯ N unchanged lines` badge (`hiddenGaps`, from the `@@` new-side
  ranges; `.diff-line.gap-before` + `pre[data-gap]`) — `GAP_BAND_PX` and the CSS padding must match.
- **Variable row heights** (`layoutPrefix`): the scroller counts **visual rows** of `rowHeight`
  through a prefix over the layout rows (inline: lines, split/compare: split-plan rows). It is null
  — every row exactly one visual row, the old arithmetic — unless Wrap is on or a hidden-lines band
  exists. Anything that turns a row index into pixels (`rowTop` / `rowAt` / `visualRowCount`:
  virtual window, spacers, change/search scroll, counter sync, minimap) must go through it; compare
  adds per-pane item prefixes (`compareGeometry`), and `compareSideOffset` takes segment prefixes in
  whatever unit the caller uses. Rows get explicit heights (`rowStyle`) so split panes stay level.
- **Wrap** (`ui.diffWrap`, persisted, off by default): `utils/wrapRows.ts` counts each line's
  visual rows from the measured monospace cell and code-column width (`measureWrapColumns`, re-read
  on resize/layout change) — exact because the wrap CSS breaks at any character
  (`white-space: break-spaces; line-break: anywhere`) and nothing else shares the code column (mark
  padding is dropped, the `ws` badge and the stage button go absolute). Header/notice rows never
  wrap. Do not swap in word-boundary wrapping without measuring rows instead.
- **Hide whitespace** (`ui.diffIgnoreWhitespace`, persisted, off by default): reloads the diff with
  `git diff -w` (`ignoreWhitespace` on `diff` / `commitFileDiff` / `stashFileDiff`, via
  `rawDiffText` in `main/git/util.ts`). A file whose changes are all whitespace comes back empty
  (never the unchanged-file snapshot) and the body says so. Hunk staging is off meanwhile — the `-w`
  hunks do not match the real patch's ordinals.
- **Compare view** (`ui.diffViewMode === 'compare'`, SmartGit style, the default via
  `DEFAULT_DIFF_VIEW_MODE` — a persisted choice still wins): each pane lists only its own
  side's lines (no blank padding) and a 48px gutter draws a ribbon per change segment between the
  two sides (`.compare-ribbon.change/.add/.del`, red→green gradient for a modification). Highlighting is
  hover-only (product decision — a permanent highlight on the counter's change was rejected): the
  segment under the pointer (`hoveredSegment`, set by a changed row on either side or its ribbon,
  cleared on a context row or leaving `.compare-stage`) only gets a stronger band. Change blocks are
  design E "borderless wash" (picked from a mockup — it replaced the outlined "halo" boxes): one flat
  band per block runs across the old pane, the gutter and the new pane, with **no outline, glow or
  accent bar**. Each pane draws it as `.compare-wash` behind its rows (inside `.pane-frame`, so it
  covers the side padding and meets the ribbon without a seam; no DOM measuring), red on the old side
  and green on the new, one colour for a pure add/delete; a side with no lines gets a dashed
  `.empty` line. Add/del rows are transparent over it, only the sticky `.ln` repaints the same colour opaque
  (`.segment-hovered` for the hover strength; `--compare-hover-tint` is lower on the paper themes for
  contrast). Layout (design B "even margins", picked from a mockup —
  it replaced design C's inset cards): flat panes with dividers, the ribbon gutter carries the heads'
  surface and a divider on each side (the heads draw the same two lines over their 48px gap), and the
  minimap is the plain strip. Each pane sits in a `.pane-frame` whose padding (8px left, 12px right)
  keeps the code off the edges, outside the pane's horizontal scroller. Split uses
  the same `.pane-frame` (plus 4px top / 8px bottom padding) and inline puts that room on `.diff-body`
  itself, so the three modes share one set of margins. Rows start `COMPARE_PAD_TOP` (4px) below the
  stage top, and the spacer adds `COMPARE_PAD_BOTTOM` (8px) plus `paneChromeH` (stage height minus the
  pane's `clientHeight`, i.e. the horizontal scrollbar) — the stage is a fixed viewport-tall box, so
  without that the scrollbar covered the last line at the end of the file. `paneChromeH` is re-read
  after every render (virtualized rows decide whether the scrollbar shows). The pane shift, ribbons and
  washes add `COMPARE_PAD_TOP`; ribbons and washes both start below a hidden-lines band. Rows come from `buildComparePlan` /
  `compareRowAt` / `compareSideOffset` in `utils/diffPlan.ts`: the body still scrolls over the **split
  plan's rows** (a viewport-tall sticky `.compare-stage` + a spacer), and inside a change segment each
  side advances in proportion to its own line count, so the panes never drift apart. Change
  navigation, search rows and the minimap therefore reuse the split plan unchanged (`usesPlan`).
  The gutter carries no stage button (tried and removed on request) — hunk staging lives in inline.
  Jumping with the change counter flashes the target block once (`flashChange`, `.change-flash` /
  `.compare-ribbon.flash`, 900ms).
- **Open in editor**: the DiffView header shows one-click editor buttons (the OS default —
  Notepad / system text editor — plus VS Code; Rider, Kiro and Notepad++/Nextpad++ when detected) for
  workdir, commit and stash diffs; `FileContextMenu` mirrors them as flat items. Both call
  `openFileInEditor`, which opens the single file (the repo path is only the launcher cwd),
  never the repo folder or a C# solution. Commit/stash views open the current working-tree copy,
  so the entries are hidden only when that file is known to be deleted from the worktree.
- **File preview** (`FilePreviewModal.vue`): read-only rendered view for `.md/.markdown/.mdown`
  (via `marked` + `DOMPurify`-sanitized `v-html`) and pretty-printed `.json` (regex token colors,
  raw fallback on parse failure). Opened from the file context menu (`Preview` item in
  `FileContextMenu.vue`) and from the **DiffView header** (`Preview` text button next to the editor
  buttons) — both gate on the shared `isPreviewablePath()` (`utils/preview.ts`), and the DiffView
  button additionally hides when the viewed revision no longer has the file (all-`del` diff body).
  Untracked files are previewable — the content comes from the working tree. The modal is mounted
  exactly like `DiffView` (direct child of
  `.app` with `diff-overlay` + fullscreen toggle). Content comes from the `file:content` /
  `file:commitContent` / `stash:fileContent` IPC trio in `main/git.ts` (1 MB cap, binary guard) —
  never from the diff lines. The modal stays mounted while open and reloads on any
  `file`/`commitHash`/`stashHash` prop change (seq-guarded); markdown links never navigate the app
  window — http(s) opens via `app:openExternal` in the OS browser, everything else stays inert.
  **HTML and PDF are not rendered in the modal**: `.html/.htm/.pdf` (`isBrowserPreviewPath()` in
  `utils/preview.ts`) get an `Open in browser` item in `FileContextMenu.vue` and a `Browser` button
  (`.diff-browser-btn`) in the DiffView header instead, which call `app:openFileInBrowser` →
  `openFileInBrowser()` (`main/openIn.ts`) → `shell.openPath` (the OS default browser for HTML, the
  default PDF handler — usually the browser — for PDF). Both gate on the worktree file
  existing (same condition as the editor entries), so commit/stash views open the current
  working-tree copy and hide the action when that copy is gone. For HTML the browser renders the
  page's own CSS, scripts and relative assets — never move this back into the sanitized `v-html` path.
- **Diff line highlighting** (`utils/highlight.ts` + `DiffView.vue`): word-level marks come
  from `markChangedLines()`, which pairs each `del` with its most similar `add` inside one
  block via weighted token LCS (letters/digits weigh 1, punctuation/whitespace 0.3) and only
  marks pairs above `MIN_LINE_SIMILARITY` 0.4 — do not drop the threshold or unrelated rows
  like `Memo = dto.memo` next to `PayDate = dto.paydate,` get misleading marks. Blocks larger
  than `MAX_MATCH_LINES` (250) or `MAX_MATCH_PAIRS` (12 000) skip matching entirely, and
  generated/minified lines use a `diffWindow` fallback capped at `MAX_DIFF_WINDOW_TOKENS`
  (512). `markHighlightedRanges()` wraps those ranges into HTML that was highlighted **once
  for the whole line** — never tokenize per mark segment, or strings/comments split across a
  mark change color. Search hits and diff marks are merged in `renderOne()`, with search
  winning overlaps. Syntax token colors win inside add/del rows except inside word-level marks (marks use `var(--text)` with inner token spans inheriting, so dim tokens like comments stay readable). The row tint
  (`--diff-row-tint`) and the 2px inset accent bar (compare has no bar) are the only add/del signals, so do not
  reintroduce `.diff-line.add pre { color: … }` or `.diff-line.moved pre` (a moved row keeps
  the purple background). Mark strength (`--diff-mark-strength`) and row tint live as CSS
  variables in `modern-ui.css` (light overrides the strength per paper contrast);
  `.diff-line.add/del mark` uses `:not(.search-hit)` so the orange search style stays intact.
- **Blame lens** (`.blame-lens-tip`, 450ms delay, styles in `modern-ui.css`, toggle in the
  DiffView header persisted via `ui.blameLens`, default off): hovering a gutter shows per-line
  authorship without opening `BlameModal.vue`. Blame is lazy (first hover only, cached per
  file+revision, never on diff load) and two-sided — added/context lines map `newNo` into the
  viewed tree (worktree / commit / stash), deleted lines map `oldNo` into the old side
  (`<rev>^`, `HEAD` for workdir; skipped entirely when the diff has no deletions). Lens state
  must stay declared **above** `loadDiff()`: the immediate file watcher runs it during setup,
  and anything touched there but declared below throws a TDZ ReferenceError that blanks the
  whole overlay. `getBlame()` parses `summary` plus the final line number from the porcelain
  sha header (`<orig> <final>` — there is no bare line-number line); do not regress this or
  `BlameModal.vue` shows 0 on every row again.
- **File history / Blame overlays**: `FileHistoryModal.vue` (design 4B) hangs commits on a lane rail with
  `+N −M` and a bar scaled to the largest change (`fileHistory` returns `FileHistoryEntry` from
  `git log --follow --numstat`; `null` counts = binary); the diff pane toggles **This commit**
  (`commitFileDiff`) / **vs working tree** (`fileDiffToWorktree` → `git diff <hash> -- file`).
  `BlameModal.vue` (design 5B) keeps its windowed rows (`.blame-line` is the measured row — keep the
  class) and adds a 4-step heat stripe (commit age rank in this file), initials + `formatAge()` only at
  a block start, and a hover card with **Show in graph** / **Copy hash**. Show in graph emits
  `show-commit`; App calls GraphView's exposed `revealCommit(hash)`, which only works for commits
  already loaded (the log is paged) — otherwise App shows a warning toast instead of loading more.
- **Per-pane controls (split + compare)**: the `.diff-pane-heads` row above the panes labels each side
  (`OLD`/`NEW` + `paneLabels`: Index→Working tree, HEAD→Index when staged, `<hash>^`→hash for commits,
  `<stash>^`→stash) and carries Copy all and Full width — nothing floats over the code any more. The
  row mirrors the pane widths (plus the compare gutter) and clears the minimap. Copy all fetches the full blob for that side's revision (workdir: index/worktree/HEAD;
  commit: `hash` / `hash^`; stash: stash / `hash^`) and copies it as-is — never the rendered diff
  rows, which may be capped or context-limited (reuses the 1 MB `FileContent` APIs, so binary,
  oversized and missing sides report an error). Full width hides the other pane and lets the chosen
  pane span 100%; pressing it again restores 50/50, switching sides swaps the expansion (compare also
  hides its gutter). Both reset on file switch, inline mode and `fullFileView`; the minimap draws the
  expanded side alone. The full-file viewer (ALL FILES on an unchanged file) has no pane heads, so it
  gets one `Copy` button in the header's centre group (`.diff-copy-btn`) that copies the same blob.
- **Large-view memory**: split mode resolves rows through a segment plan
  (`splitPlan` / `splitRowAt`, virtualized per visible row) instead of a `sideBySide`
  array over every line — do not reintroduce a full row array. Meta rows (diff header,
  truncation notice, snapshot marker) render as full-width separators in split mode so
  the `capDiffLines` truncation marker stays visible in both modes — keep that. Per-line
  tokenizer state is a compact typed-array store (`computeLineStates(...).context(i)`),
  not an object per line. Image diffs render `GitImage` bytes as blob URLs and must go
  through `revokeImages()` (reload + unmount). `file:diff` payloads are capped in main
  (`capDiffLines`, 20k lines) — the truncation marker is intentional.

## Merge dialog & ConflictView

- **Merge-style confirm** (`ConfirmDialog.vue` when `flow` is set — branch merge and cherry-pick only):
  460px `.merge-dialog` with a "Merge `<from>` into `<to>`" header (the message is its subtitle), a
  From/Into card with a small lane diagram (fast-forward / merge commit / blocked) and then either a
  Result card (`status.text` + `status.detail`) or a Conflicts list fed by `conflicts` (5 files, then
  "+N more"). Source/target always use the graph's pink → green lanes. A conflicting run confirms with
  the orange `.btn.warn` and a `… & resolve` label. The commit count comes from `MergeCheck.commits`
  (`rev-list --count target..source`, filled by `checkMergeConflicts` only — cherry-pick leaves it unset).
  The dirty-worktree block (`changes`, from `ensureCleanWorktree`) reuses the same shell with a "Changed
  files" list using the Changes panel's status badges.
- **Every confirm uses that one shell** — there is no separate plain layout any more. A plain confirm
  passes `title`, `message` (the subtitle: what happens), a header `icon` and a `tone` (`danger` red,
  `warn` orange, omitted = teal primary), plus whichever of: `target` (a labelled card of rows — ref
  chips blue/purple/yellow for branch/remote/tag, `ref → to` for a ref move, a yellow hash, a subject,
  a Windows/POSIX path with the folder dimmed, a right-aligned meta), `effects` (lost / warn / kept
  lines) and `note` (footer: `irreversible` "Cannot be undone", `undoable` "Undo from the toast" — only
  for actions that really call `notifyUndoable`, `disk-safe` "Nothing on disk changes"). The header ✕
  is `tabindex="-1"` like the create forms. Force push is shared by the sidebar and the sync button
  through `forcePushConfirm()` in `utils/confirm.ts`.
- **ConflictView** is ours | theirs over the Output, with a 220px **conflict navigator on the right**
  (`.conflict-nav`: progress, one row per block with its line range and a status chip from
  `blockChoice()` — ours / theirs / both / open — plus the whole-file "All `<side>`" buttons). Each side's
  colour lives in `--side` (ours `--blue`, theirs `--pink`). The first row of a block carries a 26px hunk
  header (`Conflict N · X lines` + `Use`/`Using <side>`), which is what `BLOCK_BANNER_H` reserves — keep the
  CSS and the constant in step, and keep `.out-gap` at `OUTPUT_GAP_H` (64px). "Use" takes the whole side
  and only clears it when the side is already fully taken (a partial line-by-line pick is never wiped by
  it). Lines left out of a decided block fade; Output lines carry a `from-ours` / `from-theirs` bar from
  `ConflictOutputLine.side`. There is no per-block checkbox gutter any more — do not bring `.ck-all` back.

## Commit graph

- **Commit graph virtualization** (`GraphView.vue`): SVG edges are collected in the
  `renderEdges` computed and drawn whenever the child→parent row span intersects the
  visible window (+5 rows overscan) — NOT only when both endpoints are on screen.
  Endpoint-based culling made long lane lines vanish mid-scroll; do not reintroduce it.
  Rows have variable heights via a prefix sum (`buildPrefix`/`indexAtOffset` in
  `utils/virtual.ts`): commits with more than 5 refs get a two-line 48px row
  (chips above the message), everything else is 30px — keep every Y computation
  (nodeY, tints, ticks, spacers, focus scroll) on the prefix, never `index * rowH`.
  The visible window is re-solved both from the container's live height (scroll +
  `ResizeObserver`) and from the data itself (a `visibleCommits.length` watcher).
  An empty commit list must never collapse the window: commits load after the first
  `ResizeObserver` callback at boot, and zeroing the range there left the graph blank
  until a window resize.
  The floating to-top button (`.to-top-btn`, styles in `styles.css`) appears after ~8
  rows of scroll in the graph, ~5 in the Changes panel (`FilePanel.vue`, a short list) and
  ~20 in the DiffView overlay (mounted in `.diff-main`
  with `right: 30px` to clear the minimap strip — `position: relative` on `.diff-main`
  in `modern-ui.css` is what anchors it). Both scroll back with the same rAF ease-out
  (160ms, cancels an in-flight animation, jumps instantly under 120px): GraphView's
  `animateScrollTo` mirrors DiffView's `animateBodyScrollTo` — keep them in sync.
  While a diff overlay covers the graph (DiffView / ConflictView / FileHistoryModal /
  BlameModal / FilePreviewModal), App.vue passes `hide-to-top` to GraphView so the graph button hides:
  the overlay leaves a ~14px sliver on the right edge where it would otherwise peek
  out beside the diff's own button. While the docked terminal strip is visible, the graph's button
  lifts above it (`.to-top-btn.above-terminal`, `bottom` from `--terminal-height`) instead of sitting under it.
- **Lane colours** are a user pick: `LANE_PALETTES` in `utils/lanePalettes.ts` (Vivid — the default
  and `LANE_PALETTES[0]`, the fallback for an unknown persisted id — Classic, System, Pastel, Cool,
  Warm, Earth, Jewel, Colorblind-safe, Focus), chosen in Commit history settings → Lane colours and persisted as
  `ui.lanePalette` (Reset to defaults restores Vivid). Each palette has ten dark-theme colours and ten
  ink tones for the light paper themes (`isLightTheme()` in the same file). Vivid, Classic, System and
  Pastel keep the product pick of pink, green, blue, orange first; the rest are ordered so every
  neighbouring lane (wrap included) stays ≥ 0.15 apart in OKLab — except Focus, whose quiet lanes
  blend on purpose so lane 0 stands out. `tests/unit/lanePalettes.test.ts` pins contrast against every
  theme's `--canvas` (dark ≥ 4.5:1, light ≥ 3:1) and that spacing — keep it green when adding or
  changing a palette. Branch chips take their commit's
  lane colour (`chipColor(commit, ref)`), tags keep `--orange`; HEAD is solid + bold, local is a
  tint, remote is outline only. Edges are a single 2px fully opaque `edge-core` path — no glow layer.
- **Selected commit node** (`.node-ring.selected`, styles in `modern-ui.css`) is a
  "gap ring": one static 2px ring in the full lane color, 28px, filled with `--canvas`
  so a gap separates it from the avatar and edge lines stop short of the node — no glow,
  no scale, deliberately no animation (ripple/pulse/dot-orbit variants were tried and
  rejected as distracting at 20px; the old double ring + glow + 1.12x scale was replaced
  as too soft). Neither row hover nor selection zooms the avatar.
- **Node hover tooltip** (`.avatar-tip`, 500ms delay, styles in `modern-ui.css`):
  shows ref chips on top (reusing `sortedRefs()` / `refKind()` / `chipColor()` so chips
  look identical to the row ones), then design A: a 34px avatar dot beside name over
  email, and below a hairline the date as `formatCommitDate` with the full
  `commitDatePattern` date right-aligned. Glass in dark like the other floating overlays.
  The blame lens shares `.avatar-tip-author/-dot/-date` — keep design-A rules scoped to
  the graph tooltip's own classes.
  Refs come from `CommitNode.refs` (git log `%d` with `--decorate=full`) — they only
  exist on branch/tag tips; no on-demand `--contains` lookup. Remotes are encoded
  as `remote:<name>` by `normalizeRef()` in `git.ts` so classification needs no
  remote list. Chip order is tags (a-z) first, then branches grouped by short base
  (a-z) with remote before HEAD before local — keep it.
- **Commit menu lists the branches at the commit**: right-clicking the row (chips bubble to
  the same row menu) shows one `Checkout <branch>` item per local branch at that tip, above
  the detached `Checkout <shortHash>`. The current branch and tags are skipped; a remote ref
  is listed only when its local branch is missing and goes through `checkoutRemote` (label
  `Checkout <name> (track <remote>)`), so the menu works whether the click lands on the row
  or a chip.
- **Full-message popover** (`.commit-msg-popover`, styles in `modern-ui.css`, design B): a
  lane-coloured left edge (`--row-color`), the commit's ref chips (same markup as the row),
  the subject as the title, then a meta row — author avatar dot + name · `formatCommitDate`
  (full `commitDatePattern` date in the title) and a yellow hash chip that copies the full
  hash. The body sits in a tinted `<pre class="cmp-message">` (e2e asserts on it; shown only
  when text remains). `Co-authored-by` trailers are pulled out of the last paragraph by
  `splitCoAuthors()` (`utils/commitMessage.ts`, unit-tested — other trailers stay in the text)
  and shown as people in the footer next to `Copy message` (subject + untouched body).
  Both buttons stay `tabindex="-1"` so the graph remains one tab stop.
  The body is lazy by design: the log ships only `hasBody` (`%<(1,trunc)%b`), and
  `bodies`/`loadBody()` fetch `%b` through `commitBody(hash, repoPath)` on expand —
  never add `%b` back to the log payload. Flips above
  the row via `.above` when there is not enough room below — keep that behavior.

## Terminal panel

- `TerminalPanel.vue` + `TerminalView.vue` render the bottom panel under the graph. `App.vue` mounts
  **one panel per repo that owns a shell**, keyed by repo path, and keeps them mounted for the whole
  session — a repo switch, a workspace switch or the show/hide toggle only hides them. Never key the
  panel by the active repo or by tab index: that would unmount an xterm, and its PTY would keep
  running with no buffer behind it.
- **Showing the panel returns the keyboard to the shell**: a hidden panel is `display: none`, which
  blurs the focused xterm textarea, so `App.vue` keeps keyed panel refs (`terminalPanels`) and calls
  the exposed `focusActive()` after `showTerminals` in the toggle — the shell is ready to type
  without a click. `Ctrl+`` goes one step further: with the panel already visible and the keyboard
  anywhere else (commit textarea, graph, sidebar) it calls `focusActive()` instead of hiding, so one
  press always lands in a shell — the palette entry and the toolbar button keep the plain toggle.
  The maximize/restore toggle
  (`toggleTerminalExpand`) does the same, because its teleport move detaches the panel and would
  otherwise drop focus to `<body>` in both directions. Repo/workspace switches carry the keyboard
  too whenever the target repo's panel is already visible — even when the repo being left had no
  terminal open. A hidden panel is never shown for this, and the tab strip's own Arrow/Home/End
  navigation keeps focus on the pills instead of handing it to a shell.
- **A press on the panel's own furniture returns the keyboard to a shell** (`onPanelMouseDown` on
  `.terminal-panel`). The header's empty space, the branch chip, the strip's background and the pane bars
  used to drop focus to `<body>`, so the panel read as "outside" — the teal `:focus-within` edge went off and
  `App.vue`'s shortcuts that check `document.activeElement` (`Ctrl+W`, `Alt+Enter`, `Ctrl+Tab`, `Alt+F4`) no
  longer targeted the terminal, after a press that plainly landed in the panel. The handler skips xterm's own
  screen (selection + TUI mouse reporting), controls (`button`, `input`, `textarea`, `select`, `a[href]`) so
  Tab through the header still works, the pane splitter (`[role="separator"]`, it owns the arrow keys) and any
  `[draggable="true"]` chip (`preventDefault` would swallow its `dragstart`), then `preventDefault`s the press
  (the browser's default action would move focus back to `<body>`) and focuses the pane under the pointer,
  else the active shell.
- **Thai rendering is the whole point of this panel** — do not “optimise” it away:
  xterm 6's DOM renderer (never `addon-canvas`/`addon-webgl`, which do no Thai shaping; WebGL also
  measured ~95 MB more RAM in total, see `docs/terminal-memory.md`),
  `Unicode11Addon` with `unicode.activeVersion = '11'` (needs `allowProposedApi: true` in xterm 6),
  `lineHeight: 1.0`, the platform font stack (`'Consolas', 'Leelawadee UI', monospace` on
  Windows, `'SF Mono', Menlo, 'Thonburi', monospace` on macOS — default from
  `ui.terminalFontFamily`; Settings → Terminal → Text offers NF presets plus a custom face, shows an
  installed/missing dot per preset, and an uninstalled pick resolves back to this stack), and a
  `waitForFonts()` step before constructing the `Terminal` (xterm caches the cell size measured
  during construction, and a wrong cell size pushes every combining mark off its column). The
  `.xterm` padding lives on `.xterm`, never on `.terminal-host` — `fitGrid()` subtracts `.xterm`'s own
  padding from the host's box, so padding on the container would be counted twice and clips the last row.
  xterm's DOM renderer puts an inline `overflow: hidden` on every row; `modern-ui.css` overrides it
  (`.xterm-rows > div` → `overflow-x: clip; overflow-y: visible`, `!important`) because a Thai tone
  mark stacked over an upper vowel (`ที่`, `น้ำ`) rises above the 1.0 cell and the clip erased it.
  Do not drop that override.
- **SARA AM needs the character joiner.** `ำ` (U+0E33) is the one Thai character xterm gives a cell
  of its own (width 1) — the tone marks and vowels are zero width and ride along in the consonant's
  cell — so a solo `ำ` is shaped alone, and the macOS Thai faces (Thonburi, the default stack's Thai
  face, plus Krungthep/Sathu/Silom/Sukhumvit Set) draw it on a dotted circle one column right of its
  consonant: the "floating" marks. `term.registerCharacterJoiner(thaiClusterJoins)`
  (`utils/terminalThai.ts`, registered right after `term.open()` — xterm throws "Terminal must be
  opened first" before that) merges the cluster's cells into one render unit so the browser shapes
  `จำ` as one run while the grid keeps both columns, which is what keeps the shell's wcwidth (SARA
  AM = 1) in step with the terminal. Never "fix" this by making SARA AM zero width — the terminal
  would then be one column narrower than zsh/readline thinks. xterm only runs joiners inside one
  same-fg/bg run, so a cluster whose colour changes across the pair (or one the cursor sits on)
  stays split for that frame — a known, transient limit.
- **The grid is solved by `fitGrid()`, from the painted box, on both axes.** FitAddon is gone: it kept a
  scrollbar column set (`DEFAULT_SCROLL_BAR_WIDTH`, 14px) out of the width it proposed even though
  `modern-ui.css` hides the viewport scrollbar, so its grid sat up to two columns short of the panel with a
  dead band along the right edge — a TUI that paints its own background (opencode's sidebar) shows that band
  as a differently-coloured strip — and it read the parent height through `parseInt`, which is `NaN` while
  the panel has no box (hidden, or a reveal before the teleported layout settles), so the fallback silently
  kept the previous `term.rows` and the grid stayed row-short. `fitGrid()` therefore derives both `cols` and
  `rows` from the painted `.xterm-screen` cell box (its `offsetHeight` is a whole-pixel rounding, hence the
  0.05-row tolerance that stops a fit flipping between n and n − 1 rows) and forces a full repaint with the
  public `refresh()`. **The cell box is a cached measurement refreshed by a `ResizeObserver` on `.xterm-screen`,
  never read as `screen.offsetWidth / term.cols` on every fit**: a hidden view (`display: none`) pauses xterm's
  renderer on IntersectionObserver and defers the DOM resize while `term.cols` already holds the new width, so
  a reveal fit from the stale screen box got a bogus single-digit grid whose resize trimmed the prompt line (a
  pane dragged into a group showed a cut-off prompt for good). For the same reason Windows sets
  `reflowCursorLine: isWindows` — the bundled conpty.dll sends no repaint on resize, so xterm must reflow the
  cursor line itself (the switch VS Code flips for the ConPTY dll).
- **A reveal re-solves the grid until it stops moving, then repaints.** A panel comes back from another repo,
  another workspace or the show/hide toggle at whatever box the docked/expanded layout gives it now, and it is
  teleported back into `.app` in that same frame — one fit measured the layout mid-frame and the grid stayed
  short of the panel until something else forced a resize (nudging the font size "cured" it). The `visible`
  watcher therefore calls `fitUntilStable()` — the same settle loop the font change uses, two stable solves
  ~100ms apart — and then `term.refresh(0, term.rows - 1)`. Never go back to a single `resizePty()` there, and
  keep `e2e/terminal.spec.ts`'s grid-gap test (repo switch + hide/show) green.
- **Terminal text size is absolute against the UI font size, but still follows the app zoom.** Electron page
  zoom carries both the UI font scale and the explicit zoom, and xterm's cell metrics and mouse coordinates stay
  in the same CSS-pixel space. `TerminalView` therefore passes `terminalFontPx(ui.terminalFontSize, ui.fontScale)`
  to xterm: Settings → Terminal's px value is what the terminal actually paints at UI font sizes 12–16, and the
  user's app zoom still magnifies the whole window. **Never scale the app with CSS `zoom` on `<html>` again** —
  xterm's mouse service divides `getBoundingClientRect()` (scaled by CSS zoom) by canvas cell metrics (not
  scaled), so every click/drag in a mouse-tracking TUI (opencode, pi) drifts by the zoom factor. App zoom goes
  through `window.api.setZoomFactor` (`webFrame.setZoomFactor` in preload); `TerminalView` re-fits the terminal
  grid when `ui.zoom` changes. If the app zoom itself is ever meant to leave terminal text unscaled, that is a
  separate product decision.
- **The caret does not blink (`cursorBlink: false`).** xterm's DOM renderer blinks it with an infinite 1s
  `step-end` CSS animation, which kept a focused idle terminal at ~6% CPU — the same idle-CPU trap as the
  other looping animations. Do not turn it back on. A TUI can still ask for a blinking caret itself
  (DECSET 12); then the caret looks solid while typing, because xterm rebuilds that cell's span on every
  redraw and the animation restarts. That is expected, so do not "fix" it with DOM hacks.
- `markBars()` (TerminalView) tags spans that are a pure run of `▀` with `.terminal-bar`, and
  `modern-ui.css` paints a solid half-height `currentColor` layer behind them. That layer closes
  both the 1px seam against the filled row above and the per-cell antialiased vertical seams
  (opencode's `╹▀▀▀…` footer otherwise reads as stripes). The same pass tags meter spans
  (`████░░░`, sys-status's sidebar bars) with `.terminal-block` + `--block-count`, whose full-height
  background covers only the filled `█` cells so the `░` track keeps its dither. **Call it
  synchronously from `term.onRender`** — xterm rewrites those spans on every refresh,
  and a deferred `requestAnimationFrame` paints one frame of raw glyphs first. It handles only the
  rows in the event's `start..end` range (xterm builds fresh spans for those rows and leaves the
  others alone) and skips any span with no U+2500–U+259F glyph. Scanning every span on screen per
  render was the terminal's largest CPU cost under heavy output, so keep both limits. A TUI that repaints the
  bar every frame (opencode while streaming) then shows the footer as a dashed line the whole time.
  Do not raise the rows' `line-height` to fix the top seam: the opencode block-art wordmark only tiles
  at xterm's cell-height line-height (a taller line box shifts the `█` strokes off the row boundaries
  and breaks the art).
- **Block art is painted, not drawn as glyphs** (`.terminal-art`, `blockArtRects()` /
  `blockArtBackground()` in `utils/terminalBars.ts`): a span made only of quarter glyphs and blanks
  (`▐▛███▜▌`, Claude Code's logo — at least one of `▄ ▌ ▐ ▖…▟`, so pure `▀`/`█` runs stay with the passes
  above) hides its glyphs with `-webkit-text-fill-color: transparent` and paints the fill as CSS
  backgrounds in `currentColor`, like Windows Terminal's builtin glyphs. Drawn as glyphs it striped at
  every cell boundary (antialiasing at fractional cell widths), and Consolas lacks U+2596–U+259F so the
  fallback face also put `▘` in the wrong half. Three details are load-bearing: one hard-stop gradient
  per part with stops in **percent of the span box** (per-rectangle layers sized in `ch` reopened a seam at
  every span boundary — Chromium snaps each tile to whole pixels and `1ch` is not exactly xterm's cell);
  columns filled top and bottom are one **full-height** layer (two 50% tiles meeting at an odd row height
  left a horizontal seam); and xterm may split one art row into several spans (glyphs from a fallback face
  get their own), so each span is solved on its own.
- **Vertical rails are tagged too** (`.terminal-rule-light` / `.terminal-rule-heavy`, chosen by
  `verticalRuleRun()` in `utils/terminalBars.ts`): a TUI stacks one `│` / `┃` per row, and xterm's cell
  is as tall as the font's **line box** — typographic line gap included — while those glyphs are inked
  only across ascent..descent. Consolas therefore leaves a 1px background gap at every row boundary and
  the rail reads as a dashed line (measured: 14px, dpr 1.25 → cell 17.58px vs 16.39px of ink);
  JetBrains Mono / JetBrainsMono NFM / Cascadia Mono survive because their box glyphs overshoot the line
  box by ~0.2 em — when a new preset looks broken, compare those two numbers before touching anything.
  The CSS paints a full-cell stripe in `currentColor` once per cell (`repeating-linear-gradient` with a
  `1ch` period) so rows overlap in any font — **not** by touching `lineHeight`, which would retune the
  whole grid. Three details are load-bearing: the run may be padded with same-colour blanks (`┃   ` on a
  blank line inside a block is one SGR run, and without this the rail drops out for that row), so the
  helper also returns the rule's cell count and `--rule-cells` limits the stripe to it — never let the
  stripe tile the padding too; a rail **ends on a half-cell cap** (`╹` U+2579 on opencode's blocks, plus
  `╵ ╷ ╻`), which is why the helper returns a `part` and `--rule-fill` / `--rule-anchor` clip the stripe
  to the top or bottom half (a full-cell stripe there grows a tail the TUI never drew, and skipping the
  cap entirely made its row 1px narrower than the rest of the rail — the "notch" that was reported); and
  the stripe width comes from `measureRuleWidths()` (canvas ink width of `│`/`┃` at a 100px em, scaled to
  the current size, set as `--rule-light-width` / `--rule-heavy-width` on the host and re-measured on
  every font/size change) because every family strokes those glyphs at its own width and a stripe wider
  than the glyph shows as a thickness step on the cells that carry no stripe (a run's end cap, the cursor
  cell). Dashed (`┆ ┇ ┊ ┋`) and double (`║`) rules are deliberately not tagged (a solid stripe would erase
  their shape), and a rule that follows other text in the same SGR run is not detected — that is the
  known limit.
- **Inline images (Sixel / iTerm IIP)**: `@xterm/addon-image` decodes both protocols, and DA1 stays
  enabled so TUIs send them. Its canvas `.xterm-image-layer` is appended to `.xterm-screen` _after_
  `.xterm-rows`, i.e. it paints over the text by default — a TUI that draws its UI over an image
  (opencode's preview) then looks like a black screen with just the picture. The fix is CSS only
  (in `modern-ui.css`): `isolation: isolate` on `.xterm-screen`, `z-index: 0` on the layer and
  `position: relative; z-index: 1` on `.xterm-rows`, so bg → image → text composes like a real
  terminal (glyphs, caret and selection stay on top). **Never hide that canvas.** A compositing pass
  that hid it and copied the picture into covered cells' `background-image` was tried and removed: the
  addon's `getImageAtBufferCell()` returns a fresh canvas on every call (the stored `orig` is an
  `ImageBitmap`), and, decisively, image rows carry **no `<span>` at all**, so there is no element to
  paint into — the image never appeared. Z-index also survives the addon re-creating its canvas on a
  renderer change, where moving the node by hand would not. A TUI that rewrites a cell holding image
  data erases that tile (xterm.js#5860). The addon is loaded in a `try/catch` because its decoder is
  WASM — `index.html` keeps `script-src 'self' 'wasm-unsafe-eval'`, and a decoder failure must never
  take the shell down. `enableSizeReports` stays `false` because the `Terminal` constructor already
  sets `windowOptions.getWinSizePixels/getCellSizePixels/getWinSizeChars` (xterm then answers
  `CSI 14t/16t/18t`).
- **Do not add `convertEol`.** ConPTY already emits CRLF, and the reference POC leaves it off: with
  the extra CR, TUI output (opencode/pi redraws) gets different cursor semantics. Measured without
  it: LF-only output still lands in one column (no staircase) and opencode's box/logo stay intact.
  Keep every xterm option identical to the POC unless the POC changes first. The two deliberate additions:
  `minimumContrastRatio: 4.5` — the theme hands xterm only bg/fg/cursor/selection, so the 16 ANSI colours stay
  xterm's dark-background defaults and yellow/white output vanished on `light` / `light-retro` (it also lifts the
  default foreground, which is what keeps a light background picked in Settings → Terminal → Background readable);
  xterm lifts only the cells below that ratio, so dark themes are untouched — and `scrollback: 2000` (the POC's
  1000 was too short; 5000 cost ~7 MB per tab at 120 columns). The image addon keeps `storageLimit: 16` MB per tab.
- **The terminal's body colour is the `Background` setting.** `themeColors()` (`TerminalView.vue`) reads the live
  tokens and hands them to `resolveTerminalColors()` (`utils/terminalSchemes.ts`): `theme` = `--canvas` (the old
  look, and the default), `soft` = `--surface-1`, `paper` = a fixed warm body with dark ink, `custom` =
  `ui.terminalBackgroundColor` with the ink picked by relative luminance. Only those four theme colours change —
  never inject an ANSI palette here. The catalog/persistence lives in `ui.terminalBackground` +
  `ui.terminalBackgroundColor` (invalid values snap back in the store), and the watcher below re-tints open shells.
- **The theme watcher must stay `flush: 'post'`.** `ui.ts` writes `data-theme` from a component-less `watchEffect`,
  which Vue queues after component pre-flush watchers, so a default watcher read the previous theme's tokens and the
  terminal kept the old background after a theme switch (dark terminal inside the light chrome). It watches the
  background scheme/colour too, and replaces the whole theme object — a scheme switch can change every colour.
- A panel that mounts while hidden has no box: fitting or resizing it then reports 0 cols/rows. Guard
  on `clientWidth/clientHeight` and re-fit when `visible` turns true. The view also re-fits for the
  first ~2s because Chromium measures the cell height again when a fallback font lands.
- **The shell is spawned before xterm is built**, and the chunks that arrive meanwhile are buffered in
  `pending` and written once the terminal is open. Waiting for the xterm chunk + `document.fonts.ready`
  _before_ spawning left a fresh panel blank for over a second. Keep the `waitForFonts()` gate for
  `new Terminal()` itself (xterm caches its cell size at construction, and a wrong size desyncs Thai
  marks), just not for the spawn.
- Because the bundled conpty.dll (see `src/main/AGENTS.md`) withholds a new shell's first screen for
  ~3 s, the view renders a dim `Starting shell…` line (`.terminal-starting`) until the first chunk
  arrives — without it the panel just looks broken for those seconds. Do not remove that hint to
  "clean up"; drop it only if the ConPTY choice ever changes.
- Tab label = the user's rename, else the title the running program set (OSC 0/2 via xterm's
  `onTitleChange`, e.g. Claude Code — like Windows Terminal), else `<shell> <number>` where the number is bound to the tab when
  it is created (`nextTerminalNumber`) and never reassigned — reordering or closing a neighbour
  must not rename a live shell. The TUI's leading icon is shown but never animated (product decision — a
  spinning label is the idle-CPU trap `8819c11` removed): `setTerminalTitle` compares `terminalTitleText` (the
  title without its spinner glyph) and skips the update when only the icon changed, so the tab keeps the first
  icon and the strip never re-renders per spinner frame — keep it that way. `cleanTerminalTitle` drops the
  shell's own exe-path title so a plain shell keeps `pwsh 1`. The title is kept
  while a rename hides it, so blanking the rename shows it; committing the rename field untouched pins nothing. Rename is two-level:
  an entry pill (double-click or `Alt+R` → `renameActive()`, exposed to `App.vue`) renames the
  group or single tab; a pane chip (double-click or `Shift+Alt+R` → `renameActivePane()`) renames
  only that terminal inside the group. Inline inputs: Enter/blur commits, Esc cancels, blank restores
  the derived label; Enter/Esc hand the keyboard back to the active shell (`focusActive()`), blur
  leaves focus where the user clicked. The entry rename field covers the whole pill (absolute,
  explicit size — `inset` alone does not stretch an input) while the label stays rendered underneath
  with `visibility: hidden`, so the pill keeps its width and the text does not move; the pane rename
  input replaces the chip in the pane bar with the same 20px / 11px semibold uppercase footprint;
  the win9x themes give the tab field its sunken bevel. Do not go back to a smaller pill beside the ✕. Reorder is drag-to-reorder with the live
  `dragover` swap used by the repo tabs, so the id (and its live shell) has to travel with the tab.
  Both strips share `useTabDragReorder` (`utils/tabDrag.ts`): the **strip** owns `dragover`/`drop`, the pointer
  is read against each tab's layout box (`offsetLeft`, never `getBoundingClientRect` — the `.tab-move` slide
  transforms tabs mid-swap and reading the painted box swapped tabs back and forth; `reorderTarget` is
  unit-tested for that), and a pointer within 40px of an edge auto-scrolls an overflowing strip, carrying
  the dragged tab along. Both slide on reorder (`TransitionGroup name="tab"`; the terminal one has no wrapper
  tag) and fade to 0.7 while dragged. TabBar skips `revealActiveTab` while a drag is in flight, or it would
  fight the auto-scroll.
  The strip scrolls horizontally once the pills outgrow it (hidden scrollbar, the `.tab-scroll`
  treatment) and the active entry pill follows via `scrollIntoView` in the panel's activeEntryId watcher
  (focus follows `activeId`).
- **Group tabs (entry/group model)**: the strip renders `entryOrder` — a single terminal id or a
  `TerminalGroup` id; the group carries the split tree (`PaneLayout` in `utils/terminalTabs.ts`, no pane
  cap beyond the per-repo shell limit), its bound `number` and its remembered `activeId`. Invariants:
  every shell is a single entry or in exactly one group, every entry is in `entryOrder`, a group always
  has >= 2 leaves (one left collapses to a single tab), and `activeId` is always a member of
  `activeEntryId`. `Ctrl+T` / `+` always open a new single tab, never auto-join the active group; the
  repo cap and the repo/graph `TerminalCountIcon` badges count shells (`tabs.length`), not entries.
  `groupLabel` falls back to `Group N` (`nextGroupNumber` = max live + 1); a rename is kept over it and
  blank clears it back. `setActiveEntry` returns a group to its remembered `activeId` (or first leaf);
  `setActiveTerminal` finds the owning group and updates both active ids.
- **Pane-edge drops (tab pills only merge; groups never do)**: dropping a single tab pill on a pane edge
  either creates a new group with the pointed single tab or joins the active group, halving the pointed
  leaf (`splitPaneAtEdge`, left/right/top/bottom from `paneEdgeAt`); the dragged shell becomes the active
  pane. A tab currently on screen and any group pill are blocked: dashed `.terminal-drop-blocked-frame`
  + one `.terminal-drop-blocked-pill`, no ghost. Group pills are strip reorder only (no pill drop zone).
  Inside a group, dragging a pane chip to another pane's edge moves it (`movePaneToEdge`, ghost `MOVED`)
  and the middle 40% of another pane highlights it (`.pane-drop-target`) to swap (`swapLayoutPanes`),
  applied on drop. The result ghost stays design C: `.terminal-drop-ghost` draws only the new half
  (`.terminal-drop-ghost-gutter` + `.terminal-drop-ghost-new` with chip, `n panes · side`, `NEW` for a
  tab drop / `MOVED` for a chip move); old half empty, other panes dim under `.drop-targeting`, a move's
  origin says `MOVING` (`.terminal-drop-source-tag`).
- **Views stay mounted in DOM order**: every `TerminalView` is rendered by `v-for="tab in tabs"` in flat
  tab order and wrapped in `.terminal-pane`; only the active entry's panes are shown (`v-show`), and an
  active group gives them absolute boxes from `layoutRects` (percentages + half the 6px gutter per internal
  side). Never reorder, re-key or re-parent the views to lay out a group — that would remount an xterm/PTY.
  The pane bar (chip + "Remove from split") renders only while the active entry is a group. The active pane
  follows the keyboard (`@focusin` → `setActiveTerminal`), carries a thin teal ring and a green name chip
  (`--green` text on a 20% tint with a 45% green edge; every chip is 20px tall, 11px semibold uppercase,
  matching the "Remove from split" button beside it). Each split draws its own `.terminal-pane-splitter`
  (`splitHandles`; 10px / Shift 40px arrows, Home/End, double-click = 50%) with its ratio kept per repo in
  memory (0.2–0.8) while the layout lives — panel geometry never persists. The inline pane-rename input
  lives inside the pane bar, so `onPaneFocus` ignores focusin for the pane being renamed; otherwise
  activating that pane would fire the activeId watcher and blur the input.
- **Leaving a group / closing / context menu**: "Remove from split" (`removeTerminalPane`) detaches the
  pane as a single tab placed right after the group, labelled from its chip name; one member left
  collapses the group into that single tab (group name dropped, member name kept). "Remove from split all"
  (`dissolveTerminalGroup`) replaces the group entry with its member singles in `paneLayoutIds` reading
  order at the same strip slot; an active member becomes the active single entry. Closing a single or
  group disposes every shell via `terminalDispose`; a group's pill ✕ confirms with the group name and
  member rows (`Close group`). `Ctrl+W` / shell exit closes only the active pane (same collapse rule);
  closing an active entry falls back to the entry at the same index or the last one and returns focus to
  its shell. `TerminalTabContextMenu.vue` (Teleport to body, `useMenuKeyboard`, `.ctx-*`, `MenuHeader`)
  serves pills and pane chips: group pill → Rename / Remove from split all / Close group (danger); single
  pill → Rename / Close terminal; pane chip → Rename terminal / Remove from split / Remove from split
  all / Close terminal. Right-click never switches the active entry/pane; closing the menu calls
  `focusActiveAfterLayout()` (a rename focuses its input instead).
- **Every drag/menu gesture ends with the keyboard back in a shell.** A drag starts on a pill or a pane
  chip — non-focusable spans — so the browser moves focus to `<body>` and the xterm textarea loses it,
  while the `activeId` watcher only fires when the active shell *changes*: a reorder, a pane move of the
  already-active shell and a swap all keep the id, and "Remove from split"/dissolve/context-menu actions
  unmount their trigger. Those gestures therefore restore focus themselves through
  `focusActiveAfterLayout()` (`onDragEnd`, `onPaneChipDragEnd`, `removeFromSplit`, menu remove/dissolve
  — `dragend` fires after `drop` — and the `nextTick` inside it waits out the store's layout change).
  Without that the panel reads as unfocused after a move: no teal edge, and Ctrl+W / Alt+Enter / Ctrl+Tab
  / Alt+F4 fall back to the app.
- **The whole pill is the entry's click target, not its label** (as with the repo tabs): the label is a
  plain span, `@click`/`@dblclick`/`:title` sit on `.terminal-tab`, and `onEntryClick`/`onEntryDblClick`
  bail while that entry is being renamed — an unguarded `activateEntry()` would pull the caret out of
  the inline rename input. The ✕ keeps `@click.stop` and is `pointer-events: none` until the pill is
  hovered (or the entry is active) so the invisible ✕ can't swallow a press meant for the pill; CSS
  reveals it and re-enables it in one rule. Do not move the handlers back onto the label — that left
  the pill's own width and height as dead zones.
- Header buttons sit in two `.segmented` pills (the diff header's group style): `[A− A+]` for the
  font stepper and `[hide · maximize · ✕]` for the panel (`.diff-header-actions`; both terminal
  pills take an 8px button gap — `.terminal-actions .segmented` — instead of the wider diff
  toolbars' 3px, with no divider between groups; the hide button carries `.terminal-hide-btn`, a
  permanent green tint like the ✕'s permanent red). The panel header intentionally carries no shell
  counter — the count lives on the graph toolbar only: `TerminalCountIcon.vue` (terminal icon +
  `.terminal-count-badge` green number on its corner, 14px, `--surface-0` pill) inside
  `.graph-terminal-btn`, showing `terminalStore.terminalCount(terminalPath)` for the ACTIVE repo only
  (badge hidden at zero). Shells left behind on another repo tab or workspace are not folded into
  this number; they stay on their own tab badge. The same
  `TerminalCountIcon` sits on each repo tab (`.repo-tab-terminal`), counted per repo path through
  `terminalStore.terminalCount(tab.path)` and shown whenever that repo owns a shell — a hidden panel
  keeps its badge. The graph button tooltip repeats the active repo's count, so a hidden panel stays
  visible. While the active repo owns a live shell the button carries `.live`: the glyph turns a
  steady green (never blinking — an infinite animation there cost ~5% CPU for as long as a shell
  lived) — no tint or ring around the button itself.
  Maximize teleports the panel into `.app`
  as `.terminal-overlay` (`top: 60px` keeps it under the repo tab bar,
  `right: calc(var(--right-panel-width) + 12px)` clears the Changes pane — Settings → Terminal →
  Full window sets `ui.terminalFullWidth`, which adds `.terminal-overlay-window` (`top: 6px`,
  `right: 6px`) so the overlay covers all three columns and the repo tab bar) and hides the graph — it carries
  `.icon-btn.active` while expanded. The **docked** strip always teleports to `.app` too and floats
  over the bottom of the columns — `.terminal-docked-wide` (`left/bottom: 6px`,
  `right: calc(var(--right-panel-width) + 12px)` — the default, Sidebar + Graph) or
  `.terminal-docked-full` (all three columns, with the setting on), height from `terminalStore`; the
  drag handle is `.terminal-splitter-wide` / `.terminal-splitter-full`, both riding `--terminal-height`
  on `.app`. The drag spans 120px up to the full-height overlay's own height (`innerHeight - 66`) and
  only resizes the strip — reaching the top never enters full mode (that stays the maximize button /
  `Alt+Enter`), and a shrunken window clamps the height back to the cap. Hide (`chevron-down`) only
  flips `hidden`: it never touches the
  shells and never resizes, so a full-height panel comes back as the overlay (same as the `Ctrl+` /
  palette toggle — `hideTerminals(path)` in `terminal.ts` keeps `expanded`); the minimize button is
  the only way back to the strip. The ✕ kills every shell of THIS
  repo. Both ✕s confirm through `ConfirmDialog`; only a shell that exits by itself does not. The
  strip shares the diff-view scale: 30px pills (`--control-h-sm` + 6px: tab, `+`, the two `.segmented`
  groups), 24px (`--control-h-sm`) buttons with 15px icons inside them, a 12px UI-font tab label and a 120px tab minimum; the
  header's 10px side padding matches the xterm inset — keep those in step with the diff header
  instead of inventing a second compact scale. Only the tab's **colors and states** follow the repo
  tabs: `.terminal-tab` hover/active ride the same selectors — in dark, dark-modern and light the active
  tab is marked by the shared sliding `.tab-slider` ring (`useTabSlider`, `utils/tabSlider.ts`) in the
  repo's tab color, with no fill and no bold on the tab itself; win9x/light-retro keep their bevel — and
  the label inherits the tab's color. Size and the hover-revealed ✕ stay the terminal's own.
- **Links open in the OS browser**: `@xterm/addon-web-links` handles plain-text URLs and the
  `linkHandler` terminal option covers OSC 8 hyperlinks; both call `openLink` (http(s) only) which
  routes through `app:openExternal`. Activation requires Ctrl/Cmd+click
  (`shouldActivateTerminalLink` in `utils/terminalLinks.ts`) — never enable plain-click activation,
  and never fall back to the addon's default `window.open` handler: it spawns an Electron window,
  not the user's browser.
- **Copy is app-implemented on top of the shell's interrupt key** (`terminalCopyDecision` in
  `utils/terminalCopy.ts` + `attachCustomKeyEventHandler` in `TerminalView.vue`): Ctrl+Shift+C always
  copies, a plain Ctrl+C on Windows/Linux copies only while text is selected (otherwise xterm's ETX
  interrupt stays untouched), and macOS uses Cmd+C without ever stealing Ctrl+C. A copy press calls
  `preventDefault()` and returns `false` so xterm writes no `0x03`, then clears the selection so the
  next Ctrl+C interrupts a running command again. Never bind a plain Ctrl+C to copy unconditionally —
  that takes the interrupt away from the shell. **Paste** goes through the same decision: Ctrl+V and
  Ctrl+Shift+V on Windows/Linux return `'paste'` (clipboard → `term.paste()`, which keeps bracketed paste),
  because xterm otherwise sends a literal `^V` — cmd echoed it and PSReadLine never pasted the clipboard.
  When the clipboard holds **only an image** (a screenshot) `readText()` is empty, so the branch checks
  `window.api.clipboardHasImage()` (`app:clipboardHasImage` → Electron 45's async `clipboard.read()`, any
  `image/*` MIME type; the old `readImage()` was removed) and writes `\x16` to the PTY instead of swallowing
  the key — TUIs (opencode, Claude Code) read the image from the OS clipboard themselves on Ctrl+V, which is
  how image paste worked before v1.9.0's paste handler.
  Text still wins when both exist (Excel/table copies carry text plus a bitmap). Ctrl+Alt (AltGr) and macOS
  pass through; Cmd+V is the browser's own paste there.
- **Terminal tab shortcuts are fixed and capture-phase**: `Ctrl+T` opens a new single shell entry
  (`newTerminalTab` in `App.vue`, reached through `handleAppShortcut`), like Windows Terminal.
  `Ctrl+Tab` / `Alt+→` cycle to the next strip entry and `Ctrl+Shift+Tab` / `Alt+←`
  to the previous one; all wrap at either end — scoped to a focused panel (the same
  `isTerminalPanelFocused()` guard as Ctrl+W / Alt+Enter) so they never hijack the gesture outside
  the terminal; `setActiveEntry` returns a group to its remembered pane (or first leaf) and the
  panel's activeId watcher hands the keyboard to that shell, while activeEntryId scrolls the pill
  into view. They must stay in the capture handler — xterm swallows the keys — which is also why a
  shell/TUI never sees a press that moves (deliberate exception to the "keep shell combos in the
  bubble handler" rule). Ctrl+Tab always takes the key (a single entry is a silent no-op), while
  Alt+←/→ only take a press that actually changes the entry: a lone entry leaves them to the shell
  so readline/TUIs keep their Alt+Arrow word motion. `Alt+Shift+↑↓←→` move the keyboard between the
  panes of the active group through `paneInDirection` (nearest pane in that direction, with a
  centre-based fallback for a full-height pane; a press with no pane that way reaches the shell),
  independent of the strip's order and handled **only while the active entry is a group**:
  everywhere else the app leaves Alt+Shift untouched, so text fields keep Option+Shift+Arrow and a
  single-tab shell keeps its own Alt+Shift+Arrow gestures. A missing entry, a single active entry
  and the per-repo cap (Settings → Terminal → Tabs, default 6) are silent no-ops (no toast); a
  hidden panel is shown first. `Alt+R` renames the active entry and `Shift+Alt+R` renames the active
  pane's terminal (checked first; a single entry falls back to the tab rename); both are fixed
  capture-phase combos reserved in `isReservedCombo` and documented in `SHORTCUTS`.
- **Ctrl+W follows the keyboard**: while focus is inside a terminal panel (`isTerminalPanelFocused()`
  in `App.vue`, consulted by the capture-phase twin), Ctrl+W closes the repo's active terminal tab
  through the same confirm as its ✕ — a cancelled confirm hands focus back to the shell, so the next
  Ctrl+W still targets the terminal instead of falling through to the repo tab. Focus anywhere else
  keeps the existing bubble-phase behavior (close the active repo tab). The panel announces this
  state with a teal edge (`.terminal-panel:focus-within` in `modern-ui.css`); keep that CSS condition
  in step with the JS check, or the edge stops predicting what Ctrl+W will do. Without focus the
  panel's state markers go neutral too (`.terminal-panel:not(:focus-within)`: the `.tab-slider` ring,
  the active pane's teal ring and green name chip), so an idle panel carries no colour.
- **Alt+Enter toggles full height only while the panel has focus**: `handleAppShortcut` matches it
  behind the same `isTerminalPanelFocused()` guard as Ctrl+W, so the graph, text inputs and any other
  Alt+Enter habit keep the key; with a shell focused it is captured before xterm and toggles
  `toggleTerminalExpand`, which hands focus back to the shell like the header button. The header
  buttons carry the combo in their tooltips (`Full height (Alt+Enter)` / `Exit full height
  (Alt+Enter)`) — e2e locators match those titles, so update both together.
- **Outside the panel, Alt+Enter is the overlays' fullscreen toggle**: DiffView, FilePreviewModal and
  ConflictView each `defineExpose({ toggleFullscreen })`, and `handleAppShortcut` (after the terminal
  check, so a focused shell still wins) calls the one on top via `topFullscreenOverlay()` in `App.vue`
  — preview over diff over conflict. History/Blame have no binding and cover the diff, so the key is
  inert while either is open rather than toggling the card underneath. Their fullscreen buttons carry
  `(Alt+Enter)` in the title.
- **Overlays stack by DOM order, also over a fullscreen one**: every overlay is a `.diff-overlay`
  sibling in `.app` (Conflict, Diff, History, Blame, Preview, in that order). A fullscreen overlay
  sits at `--z-fullscreen`, so `.diff-overlay.fullscreen ~ .diff-overlay` lifts any later overlay
  to the same layer — at equal z-index the later sibling paints on top. Without it a Preview opened
  from a fullscreen diff rendered underneath it and could not be closed. Keep new overlays as
  `.diff-overlay` siblings in that order rather than giving one its own z-index.
- **Alt+F4 closes the panel only while it has focus** (Windows): the captured `handleAppShortcut`
  path with the same `isTerminalPanelFocused()` guard as Ctrl+W routes the OS close-window gesture
  to `confirmCloseTerminal()` — the header ✕'s exact confirm, which ends every shell of the repo.
  xterm would otherwise map F4+Alt to `ESC[1;3S` and swallow the key, so this has to run before it.
  With focus anywhere else the combo is left untouched and Windows closes the window. The ✕ tooltip
  carries `(Alt+F4)` on Windows, and the Shortcuts modal lists it `win`-only.
- **App-wide kill every terminal is palette-only — no panel button, no shortcut.** It ends shells of
  repos that are not even on screen, so it has exactly one home: the `Terminal: kill all` palette
  item, behind a confirm. Do not add a header button or a shortcut back. The **per-repo** kill-all
  lives in the repo tab context menu (`RepoTabContextMenu.vue`, item only while that tab owns live
  shells → `TabBar` → App's `confirmCloseTerminal`), sharing the panel ✕'s confirm and ending only
  that repo's shells.

## Shared component patterns

- **Current-branch chip** is `BranchChip.vue` — one component behind the terminal panel header and
  the graph header (shown there only while the mini sidebar hides the branch name). Both share the
  same type and colors (UI font `--font-sm`, 13px icon); the graph copy is `compact` — a shorter pill
  and a 12px icon for the 38px header. `.branch-chip` pins `font-weight` and `letter-spacing` so it
  never inherits the graph header's type. Color is the repo tab's session color, green when the repo
  has none — the sidebar current-branch dot's own rule. The dot glyph is never rendered; only its
  color is reused and the chip keeps the git-branch icon.
- **Close (✕) buttons** always use the `.icon-btn danger commit-close-btn` style (red ring +
  tinted background, hover intensifies — see `.commit-close-btn` in `styles.css`). Reuse that
  class on any close/dismiss ✕ button in panels and modals; never invent a one-off close style.
  The circle and the ✕ are drawn by the `CloseXIcon.vue` component (single SVG, always
  concentric) — don't swap it back for a plain `<i-lucide-x>` icon. Its `.close-x-svg` is
  `position: absolute; inset: 0`, so any new parent must be a positioned box (`position: relative`,
  as `.commit-close-btn` is) or the invisible ring stretches over the whole panel and swallows every
  click. A tiny variant must keep that positioned parent (`.commit-close-btn`) or pin the icon with
  `.close-x-svg { position: static; width/height: N }`.
- **Button loading state** always swaps the icon for a compact `ThinkSpinner` (`v-if` on the busy
  flag / `v-else` the icon — `compact` inherits the button color), never spins the icon itself
  (there is no spin class). Precedents: `TabBar.vue` sync buttons, `FilePanel.vue` commit + refresh buttons,
  `Sidebar.vue` tags refresh button. The spinner's label is plain still text: the old shimmer was an infinite CSS animation, and
  the label shows on every repo switch (`Loading tags…`, `Loading remote tags…`), so it kept repainting the window — do not bring it back.
- **Modal text inputs** take focus programmatically: `v-if` modals (`TagCreateModal.vue`,
  `StashCreateModal.vue`, `CloneRepoModal.vue`) use `useTemplateRef` + `nextTick(() => el?.focus())`
  in `onMounted` — native `autofocus` alone only focuses the first open, never the reopen.
  Persistently-mounted store modals (`PromptDialog.vue`, `ConfirmDialog.vue`, `ErrorDialog.vue`)
  focus via `watch(..., { flush: 'post' })` instead.
- **A template ref inside `v-for` is collected as an array** (the compiler emits `ref_for: true` and
  Vue writes `[element]` into the ref), so a single `ref="name"` in a loop makes
  `ref.value?.focus()` throw "… is not a function" — the box renders but never gets the caret.
  Use a keyed function ref (`:ref="el => (inputs[key] = el as HTMLInputElement | null)"` →
  `inputs.value[key]`), as `TerminalPanel.vue` (`views`, `renameInputs`) and `WorkspaceButton.vue`
  (`renameInputs`) do. Do not "fix" this by indexing `ref.value[0]` — the ref carries no stable type.
- **Create-form modals share the confirm family**: `TagCreateModal.vue`, `StashCreateModal.vue`,
  `CloneRepoModal.vue`, `PromptDialog.vue` (branch create) and `SwitchDialog.vue` (switch with local changes) all use `.confirm-dialog-overlay` + `.confirm-dialog`
    - `.confirm-dialog-header.flow` + `.confirm-dialog-body` + `.confirm-dialog-actions` at `400px`
      (via `.tag-confirm` or `:has(.prompt-input)`). Do not build new forms on `.rebase-modal`
      (the old `.tag-modal-body` CSS is gone).
      All four add `.prompt-header`: a title row with a ✕ (`tabindex="-1"` — Esc
      closes, and `useModalA11y` skips negative-tabindex elements so the input stays the first Tab stop)
      over an optional `.prompt-from` row (`From` + ref chip(s) + truncated detail — branch/tag: commit
      subject via `PromptOptions.chip` / `chipDetail`; stash: current branch + changed-file count; clone
      has none). Fields sit in `.prompt-body` as `.prompt-field` groups (optional `.prompt-field-label`
      above, `.prompt-hint` below: muted rule → green ok / red error, live while typing) and the primary
      button stays disabled until the form is valid. Clone shows its target path as the folder field's
      ok hint (`.prompt-hint-text` truncates it) and its Root folder picker is `.clone-dest-field`.
      Branch create's local-changes choice is a full-width `.segmented.prompt-segmented` radiogroup
      (Discard turns red when picked). `SwitchDialog.vue` follows the same skeleton: `From` row = current branch + changed-file count,
      a readonly `Switch to` `.prompt-input` where create has its name field, and the same three choices and labels.
      `AppRadio` in a `v-for` must bind `:value="opt.value"` — without it no option ever matches
      and clicks emit the garbage value `"on"`. The local-changes choice lives in persisted
      `ui.localChangesMode` (default `stash`), shared by branch create and switch.
      The global `.busy-overlay` (z-80) sits **below** `.confirm-dialog-overlay` (z-90), so a create
      modal that stays open during `withBusy` must show its own loading: swap the primary button's
      icon for a compact `ThinkSpinner` with a phase label (`Creating…`/`Pushing…`/`Saving…`) and
      disable its inputs (plus `AppCheckbox` via its `disabled` prop) — never raise the busy overlay,
      it would bury `ErrorDialog` (also z-90).
- **Settings-family modals keep their own structure**: `ToolsModal.vue` and `GraphSettingsModal.vue`
  (760px two-pane: column switches + date presets on the left; on the right a live preview of the first
  6 repo commits whose nodes take the picked palette, then Lane colours — a two-column grid of tiles
  (ten palettes fill five even rows), each a lane-line thumbnail in the open theme's tone plus the name,
  the picked one teal-ringed with a round check, and its description on the section header; presets only
  write `ui.commitDateFormat`, the active one is derived from the string) stay on `.rebase-modal`/`.modal-overlay` — only the create forms use the confirm family.
  Their text inputs/selects still speak the same pill language (`7px 12px`, `var(--radius-pill)`),
  header icons are `17px`, and the readonly column checks match the `18px` checkbox boxes.
- **Settings (`ToolsModal.vue`) layout** (860px × 620px, teal identity): a 196px **left nav**
  (`.settings-nav`, vertical `role="tablist"`, Up/Down — Left/Right still work — plus Home/End; the
  General row carries a green `.settings-nav-badge` while an update is available / downloading /
  downloaded; the nav footer shows the app version and the **What's new** link, the Settings entry
  point for `updater.changelogOpen`) next to a pane with the tab's title + one-line description and
  the scrolling `.tools-body`. The ✕ is first in the DOM (initial focus) but absolutely placed in the
  pane's corner. Every tab is built from `.settings-group` (uppercase muted `.settings-group-label`
  over a `.settings-card`) holding `.settings-row`s — label + hint left (`.settings-row-text`),
  control right; `.settings-row.stack` stacks for wide controls. Option sets use the shared
  `.segmented` pill (`.settings-segmented`, `segmented-btn labeled`, `aria-pressed`, the group named
  by `aria-labelledby` on the row label), on/off rows use `AppSwitch.vue` (`role="switch"`, named via
  its `labelled-by` prop), and picks with a visual use cards with a teal ring
  (`.settings-theme-card` / `.settings-choice-card` / `.settings-layout-card`). Theme cards draw
  their swatch from the theme's own tokens through `data-theme-preview` (each theme block in
  `styles.css` also matches `[data-theme-preview='…']`) — never hard-code preview colours. Every tab
  ends with a `.settings-footer` (sticky, pushed down by `margin-top: auto`): "Changes apply
  instantly" + a quiet `btn settings-reset-btn` ("Reset <tab>", red only on hover, behind a confirm);
  AI puts Test connection + Save there, and **Save keeps the dialog open** (toast only). Shortcuts
  record by clicking the key button itself (one `<kbd>` per key, `custom` tag when overridden), and
  Terminal's Full window setting is the "Panel width" layout picker (`Sidebar + Graph` / `Full
  window`). Adding a tab means its key/label goes in `SETTINGS_TABS`
  (`utils/settingsTabs.ts`), the single source of truth shared by the store's `toolsTab`, the modal
  nav and the palette's Settings rows, plus a description in `TAB_DESCRIPTIONS`. `repoStore.toolsTab` is a **one-shot deep-link** for those
  palette rows: `closeTools` in `App.vue` clears it back to `'general'` on every close (Esc / ✕),
  so a plain open (`Ctrl+,` / the sidebar gear / the palette's plain Settings row) always starts on
  the first tab, General, instead of the last palette pick — never treat it as "remember the last
  tab". Tab order is General · Appearance · Remotes · AI · Terminal · Shortcuts.
- **Settings (`ToolsModal.vue`) has no Zoom control** — zoom lives only in the `App.vue`
  global handler (`⌘/Ctrl + − 0`, Ctrl/⌘+wheel). Do not re-add Zoom chips.
