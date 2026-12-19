# src/renderer — AGENTS.md

Renderer (Vue 3 SFCs + plain HTML/CSS) rules. Loaded automatically when working
under `src/renderer`. The root `AGENTS.md` holds the always-on rules
(architecture, commands, conventions); component-level patterns live in
`src/renderer/src/components/AGENTS.md` and store rules in
`src/renderer/src/stores/AGENTS.md`.

## UI model (app level)

- **Tab bar** (top, `TabBar.vue`): the left pill holds only the workspace switcher (`WorkspaceButton
  show-avatar` — a round teal initial chip before the name; the empty-state copy stays text-only).
  In dark, dark-modern and light the tab strip has no capsule: the active tab is marked by
  `.tab-slider`, a single 1.5px ring behind the tabs that glides to the active tab (`useTabSlider` in
  `utils/tabSlider.ts`, shared with the terminal tabs: measured from the tab's offset box and
  re-measured by a `ResizeObserver` on every tab), drawn in that repo's tab color, teal when none is
  set. Tabs have no fill at rest and the active one is not bold (a width change on every switch made
  the strip jump); inactive ones hover as a faint pill. light-retro and both Win9x themes
  hide the slider and keep the capsule with their bevelled active tab. The `Open in` trigger (`OpenInButton.vue`, icon-only lucide
  `square-arrow-out-up-right`) and the open-repo trigger (`OpenRepoButton.vue`, lucide `plus`, opens a
  `ContextMenu` like `OpenInButton`) are round 28px icons with no fill behind a hairline in `.tab-group-actions`. At rest only
  the glyph is coloured (`+` green, open-in teal); the pill tint appears on hover or while their menu is open. They sit
  at the right end of the tab strip, **outside** `.tab-scroll`, so many open repos scroll under a
  20px right-edge fade instead of pushing or covering them (the track carries matching end padding
  so the last tab scrolls clear of the fade). **Overflow (design A, picked from a mockup; the scroll-arrow
  variant C was tried twice and dropped — do not bring the `‹ n` / `n ›` arrows back)**: while the tabs
  outgrow the strip (`scrollWidth > clientWidth`, re-measured by a `ResizeObserver` on the strip and the
  track), `.tab-overflow-btn` appears right after the strip and **before** `.tab-group-actions`' hairline
  (button design 4 "go to vs do", picked from a mockup — the list belongs with the tabs, `+` / Open in stay
  the action group): a neutral 28px circle (`--surface-2`, lucide `layers`) whose corner
  `.tab-overflow-badge` (the terminal badge's shape, neutral text) shows the open-tab total. It opens `RepoTabsMenu.vue`:
  a search field (focused on open, filters name + path via `filterPaletteItems`, ↑↓ / Enter / Esc) over
  every open repo with its tab colour on the folder chip, its shell count, and `current` or its parent
  folder. The active tab is always scrolled into view (`revealActiveTab`) after a switch, open or close.
  The open-repo menu lists Open from local / Clone from URL
  (catppuccin `folder` / `folder-git`, shortcut hints on the right).
  The right column has no branch chip: `.tab-sync-actions` (design 02 "round icon chips" with design 04's separate
  round buttons, picked from a 10-variant mockup that showed each design with and without ahead/behind counts)
  spans it with the Push / Pull pill `.sync-pill` and, 8px apart, round Fetch and Stash icon buttons. The pill is
  38px tall (centred in the 48px bar, a touch taller than the 34px left pill) with two equal full-height (28px)
  `.sync-chip` segments (4px pill inset, 2px gaps) split by a `.sync-sep` hairline that fades out only beside a
  hovered segment — Push green, Pull blue. Each segment is a `.sync-ic` (a 22px circle with an 18% tint of the
  action colour and a 13px icon, the context menus' `.ctx-ic` look) + `.sync-label` + an inline `.sync-count` for
  ahead/behind. The label stays `--text-secondary` and turns `--text` on hover; while the segment has a count
  (`.has-count`) the label takes the action colour too. Segments carry no background at rest or with a count —
  only a 14% tint on hover. `.sync-icon-btn` (Fetch orange via `.action-fetch`, Stash purple via `.action-stash`)
  is icon-only: a 32px (`--control-h-lg`) circle (14% tint, 30% rim, 15px icon), a step below the pill so Push / Pull stay the main
  actions; its name lives in `title` / `aria-label`. The win9x
  themes bevel them like the sync chips, and the retro frames sit on the pill (`.sync-pill`).
  `title` keeps the shortcut and `aria-label` stays `Push` / `Pull` / `Fetch` / `Stashes` (e2e locators). Push/Pull/Fetch swap
  their icon for a compact `ThinkSpinner` in the same slot (13px inside the circle for Push/Pull, 15px on the
  Fetch button; inherits the button color) while `syncStore.busy` is set. A tab whose repo owns live shells carries
  `TerminalCountIcon` (per-repo count) next to its name, even while that repo's panel is hidden —
  the graph toolbar button repeats the active repo's count. Right-clicking a tab that owns shells adds
  `Kill all terminals` to its color menu, behind the panel ✕'s confirm and scoped to that repo.
- **Sidebar**: fetch/pull/push sync card at the top, workspace switcher
  (`WorkspaceButton.vue`, one persisted repo-tab session per workspace, text-only button
  with no leading icon), branch/tag
  sections, then the STASHES section; bottom actions are Settings and the theme toggle
  only (no stash button there — stash creation lives in the STASHES section).
  The REMOTE BRANCHES header carries a gear button only while the repo has no remote
  (`!hasRemote`): it deep-links to Settings → Remotes through the one-shot
  `toolsTab`/`toolsOpen` pair, and the empty row reads "No remote configured" instead of
  "Fetch a remote to see branches" in that case.
  Only the TAGS header carries the orange refresh button (local data only — it never
  fetches from a remote; Fetch/Pull own that).
  Brand icon `assets/cano.svg` sits at the top of the toolbar (`.sidebar-brand-icon`);
  the same asset drives the splash (`.splash-logo-image`) and no-repo empty state
  (`.app-empty-logo`) in `App.vue`. `Welcome.vue` was deleted — do not reintroduce it.
  The empty state (design 7A) is inline in `App.vue`: logo + greeting, two `.app-empty-card` buttons
  (Open from local → `openNewRepo()`, Clone from URL → `cloneOpen`) with their `openRepo` / `cloneRepo`
  shortcuts as `kbd` via `formatCombo`, the Workspace pill (`WorkspaceButton`, e2e uses
  `.app-empty .workspace-btn`) and the command-palette hint. No chooser dialog sits in between.
  The sections are a **flat list**, not cards: they sit straight on the sidebar surface,
  separated by a 1px `--line-soft` divider, with a 30px transparent header and the count as
  plain right-aligned text (no pill). Rows keep their pill shape, 30px height and
  hover/selected/drop-target states — the flat look applies to the section chrome only.
  Each expanded section can be resized by dragging the divider below it
  (`.sidebar-section-resizer`, a 6px strip over the bottom of the section above that shows a
  2px teal line on hover; double-click resets to auto); the height is pinned per repo
  path in `ui.sidebarSectionHeights` (persisted), sections without a pinned height keep the
  automatic flex layout, and a collapsed section ignores its pinned height until reopened.
- **Mini sidebar** (`ui.sidebarMini`, persisted, fixed `Ctrl+B`): a 64px `.sidebar-rail`
  (LOCAL / REMOTE / TAGS / STASHES icons + Settings) takes the sidebar's layout slot.
  The real `Sidebar` component stays mounted in `.sidebar-host` and opens **over the rail's own
  slot** (`left: 0`) — hover reveals it after 200ms with a left-to-right `clip-path` wipe, so the
  rail and the panel read as one card growing rather than two cards side by side. A rail icon
  activated from the keyboard pins it to that section (the exposed `focusSection` expands + scrolls it); outside
  click / Esc while focus is inside / `Ctrl+B` closes it. The panel is `visibility: hidden` when
  closed (no tab focus, no remeasure) and `z-index: 8` keeps it under the diff overlay (10).
  `Ctrl+B` is left to the shell while the terminal panel has focus (readline backward-char /
  tmux prefix). Entry points: the `.sidebar-mini-btn` sitting in the gutter between the sidebar and
  the graph and the palette's `Sidebar: collapse to mini` / `Sidebar: expand` item. `App.vue` renders
  it as a child of `.sidebar-host` (a 28px accent circle straddling the boundary at roughly 55/45 —
  `left: calc(var(--sidebar-width) - 15px)`, `top: calc(50% - 14px)` — because `.sidebar` clips its
  overflow and the mini panel's `clip-path` would cut it off). Its 4px `var(--canvas)`/`var(--surface-0)`
  mix ring bites a hole out of both card edges — keep that ring, and keep the button outside the panel.
  The button stays visible inside the mini panel and flips its chevron/label to expand. It fades and
  drifts 10px left while the mini panel is closed (`mini:not(.peek-open)`) with a 200ms soft ease
  (`--duration-slow`, a touch longer than the panel's 150ms clip-path) plus a 0.85 scale, so it
  settles in after the panel reveals instead of popping in over the graph. That drift belongs to the
  hover peek only: for the frame mini mode flips, `App.vue` sets `.mode-switch` on the host, which drops
  the button's opacity/transform transition so it appears or vanishes with the panel (no bounce in, no
  ghost fading over the graph). It renders one `chevron-left`, rotated 180° in mini, so a switch reads
  as the arrow turning. The rail deliberately has no expand
  button of its own; the gutter button (plus `Ctrl+B` / the palette) owns that direction.
- **Workspaces reorder**: `workspace.ts` owns `reorder(from, to)` (bounds-guarded splice).
  `WorkspaceButton.vue` rows are `draggable`; reorder happens live on `dragover`
  (insertion = before/after by pointer Y within the row), `dragstart` is blocked while
  renaming/switching, and `draggingName` clears on drop/dragend/popover-close. There are
  deliberately no drop indicators — do not add them back without a product decision.
- **Terminal panel**: a bottom panel under the graph, toggled by the toolbar button next to the
  commit-search settings icon (`GraphView.vue` `.graph-terminal-btn`, same spot as before v1.4.0).
  First press spawns the active repo's shell, every press after that hides/shows it — killing is the
  ✕ buttons' job alone. `App.vue` mounts one `TerminalPanel` per repo that owns a shell, keyed by
  repo path, and keeps it mounted across repo switches, workspace switches and the toggle, so a
  shell you left behind is still there (and still running) when you come back. The graph is only
  hidden while a panel is expanded (teleported to `.app`, under the repo tab bar); the overlay
  clears the Changes pane by default, and Settings → Terminal → Full window (`ui.terminalFullWidth`)
  only widens it — the expanded overlay then spans all three columns and rises over the repo tab
  bar (`.terminal-overlay-window`). The **docked strip always floats** over the bottom of the
  columns instead of nesting inside the graph column: `.terminal-docked-wide` (the default) spans
  the Sidebar + Graph columns, Full window adds `.terminal-docked-full` for all three columns, and
  the drag handle (`.terminal-splitter-wide` / `-full`, riding `--terminal-height` on `.app`)
  follows the strip's width. **Hiding never
  resizes**: `hideTerminals(path)` keeps the full-height state, so every gesture that hides the panel
  (`Ctrl+` from inside it / palette / the header's chevron — the toolbar button is unreachable while expanded, the
  overlay hides the graph) shows it back exactly as it was; only the header's minimize button leaves
  full mode. Showing the panel (`Ctrl+` / palette / toolbar) and the maximize/restore toggle
  always hand the keyboard back to the active shell (`TerminalPanel.focusActive()` — the teleport
  move would otherwise drop focus to `<body>`), and so does a plain press on the panel's own furniture
  (header, branch chip, strip background, pane bars) — only xterm, controls, the pane splitter and a
  drag chip keep their press. **`Ctrl+` is the one “take me to the terminal”
  gesture**: when the panel is already on screen but the keyboard sits outside it (commit textarea,
  graph, sidebar), the press focuses the active shell instead of hiding, so it never needs two
  presses; the toolbar button and the palette entry keep the plain show/hide toggle (the docked
  splitter counts as panel furniture, so a press right after resizing still hides). A repo/workspace
  switch does too whenever the
  target repo's panel is already visible — regardless of whether the repo being left had one — so
  switching from a repo with no shell into one with a shell is ready to type immediately. A hidden
  target panel stays hidden, and the tab strip's Arrow/Home/End navigation keeps focus on the pills
  (the `activeRepoPath` watcher + `keepKeyboardOnRepoSwitch` in `App.vue`). Drag the
  `.terminal-splitter` for height (persisted per session, resets to 400px on launch): the bottom
  bound is 120px and the top one is the full-height overlay's own box (`innerHeight - 66`, the 60px
  edge under the tab bar + the 6px frame), so the drag reaches the same height as `Alt+Enter`
  without switching mode — full mode still only comes from the maximize button / `Alt+Enter`.
- **Changes panel** (right): shows either working-directory changes or, when a commit is
  selected in the graph, that commit's files. The summary textarea is read-only in commit mode
  (author · date chip sits above it). Commit/stash mode (`commit-mode` in `modern-ui.css`)
  tints the header + file list green with a green title/border so it reads as a different
  mode from working-dir Changes — per-theme tuning keeps the title ≥ 4.5:1 contrast
  (dark 26%, dark-modern/terminal 20%, light 14% with a darker `#053a1a` title green).
  Group headers (Staged / Unstaged / Changed files) follow the sidebar's flat-list language:
  30px, muted uppercase title on a 15px inset, count as plain right-aligned text before the text
  actions, and a hairline divider between groups (`.file-groups > .group-header ~ .group-header`).
  Folder rows share the file rows' pill (`margin: 1px 6px`, 26px) so chevrons and badges line up,
  and `.dir-count` is plain text. Folder folds live in two sets in `FilePanel.vue`: `collapsedDirs` for the
  changed groups (staged / unstaged / commit) and `collapsedAllDirs` for the all-files view, which opens folded
  on every new view (entering it, another commit, another repo — a plain refresh keeps the folds). Never fold
  the changed tree from the all-files toggle. `CollapseAllButton.vue` is one variant everywhere (sidebar
  toolbar + group headers): bare lucide `chevrons-down-up`, swapped for `chevrons-up-down` in
  green once every folder is collapsed. The commit box follows suit: the MESSAGE header is a 30px
  muted uppercase row with the title counter as plain right-aligned text (`59 / 72`, orange past 50,
  red past 72), and the box's top hairline is the resize handle (`.cb-resize-handle`, absolute 7px
  strip, 2px teal line on hover — no grip pill).
- **Solo + Focus dim**: soloing a branch (`repoStore.soloBranch`, view-only, never persisted)
  filters the graph via `logSolo`, and `refresh()` also loads `soloFiles` (`listSoloFiles` —
  union of files touched by the solo commits at the same depth, one spawn). `FilePanel.vue`
  fades workdir rows absent from that set (`.file-dimmed`, hover/selected restores opacity).
  Rules: workdir mode only, new files (untracked / staged-added) never dim, empty/failed fetch
  means no dimming (fail-open via a `?.length` guard) — never invert this or a failed load
  fades the whole panel.
- **Commit selection** affects Changes/DiffView but there is no separate details panel —
  do not reintroduce one; extend the Changes panel instead.
- **Cherry-pick safety**: both the commit context menu (`Cherry-pick onto HEAD`) and dragging a
  commit onto a branch use the shared `cherryPickOnto()` flow in `App.vue`. It checks
  `RepoStatus.files` (staged, unstaged, and untracked) before the dry-run; if dirty, it must stop
  without changing the repository and show a blocking prompt to stash or commit manually. Do not
  auto-stash, discard, or add a continue-anyway path here. Once clean, run `cherryPickCheck()`,
  confirm, checkout a different target only after confirmation, then cherry-pick and refresh.
- **Branch merge safety**: dragging a source branch onto a target branch, or right-clicking a
  non-current local branch → `Merge <branch> into <current>` (`LocalBranchContextMenu.vue` →
  `emit('merge-branch')` → `App.vue`), uses the shared
  `mergeBranchOnto()` flow in `App.vue`. It checks `RepoStatus.files` before
  `mergeCheckConflicts()`; dirty worktrees stop without changing the repository and show the same
  manual stash/commit prompt as cherry-pick. `mergeInto()` repeats the clean-worktree guard in the
  main process as defense-in-depth; do not auto-stash, discard, or add a continue-anyway path.
  After confirmation, execute the merge, refresh, and keep the existing conflict/Undo handling.
- Panel sizes live in the ui store and persist to localStorage; new resizable regions should
  follow the same pattern (`ref` + `persist.pick` + mousedown drag handler).
- **The app shell must stay mounted while a workspace switch is in flight**: `switchWorkspace`
  empties `tabs` before it reopens the destination, so `repo` goes null mid-switch. `App.vue`
  therefore renders the shell on `repo || switchingWorkspace` and hides it with `v-show="!!repo"`
  — a plain `v-if="repo"` unmounts the subtree, which throws away the Changes panel's
  commit-message draft and the graph's scroll position every time the user switches workspace.
  Anything inside that subtree must read `repo` defensively (`repo?.files ?? []`, `Sidebar` is
  `v-if="repo"`, `FilePanel.loadAllFiles()` bails when there is no active repo) — keep it that way
  rather than tightening the guard back to `v-if="repo"`.
- **Splash & loading covers**: every minimum-visible hold goes through `useMinVisible`
  (`utils/minVisible.ts`, `{ showDelayMs?, minVisibleMs }`). The splash's enter must stay instant —
  `.splash-enter-active { transition: none }` with no `.splash-enter-from` opacity: the boot splash
  is the first paint and never animates in, so the 450ms fade-in only ever ran on switches, where a
  fast switch interrupts it and exposes the teardown (tabs wiped → empty state) through a half-faded
  veil. `App.vue` runs `useMinVisible(() => !booted)` and `useMinVisible(() => switchingWorkspace)`
  against the shared `SPLASH_MIN_MS` (`utils/splash.ts`, 1000ms), so `switchWorkspace` releases the
  flag as soon as the work is done (guards unblock promptly) while the cover stays for the minimum;
  the "Loading repository…" overlay uses the same composable with `showDelayMs: 150` /
  `minVisibleMs: 400`, so cached tab switches never flash it. `.splash-leave-active` keeps the 450ms
  fade plus `pointer-events: none` (the app is ready underneath), and the empty state is hidden while
  switching (`v-if="!repo && !switchingWorkspace"`). Do not re-add the enter fade or bind these
  overlays to their raw source booleans.
  A workspace switch shows `WorkspaceSwitchSplash.vue` (design C, picked from a mockup: looping
  commit graph, `from → to` pills, opened counter) on the same cover; the boot splash keeps the logo.
  It reads `repoStore.workspaceSwitch`, which is never cleared because the cover outlives the switch.
- **Styling** has two layers: `styles.css` (base) and `modern-ui.css` (loaded after, overrides
  look & feel). Put visual tweaks in `modern-ui.css`. Keep cards/panels/modals at a consistent
  `12px` radius; rows/buttons use pill (`999px`) shapes, context-menu rows included. Icon chips are circles. Dark palettes use `color-mix` for tints;
  light is a warm-gray base — keep both legible on low-clarity Windows displays.
- **Dark (default) is macOS-style + Liquid Glass overlays**: surfaces keep the original deep
  navy-black (`--canvas` `#0f0f14` → `--surface-*`, a product decision — don't swap them for
  macOS graphite), with macOS text, white hairlines (`--line-soft`), Apple dark system accents
  and a flat canvas (no glow).
  Only top-level floating overlays (context/popup menus, popovers, toasts) get `--glass-bg` +
  `backdrop-filter`. Never blur a nested element (submenus, dropdowns inside tab-bar capsules or
  panels): a backdrop-filter parent is its children's backdrop root, so a nested blur samples
  nothing and turns see-through — those stay opaque with the `--glass-highlight` top edge.
  Glass tokens live in the dark block of `styles.css`;
  the window's pre-paint `backgroundColor` (`main/index.ts`) mirrors dark `--canvas`.
- **Dialog backdrops are one shared look in every theme**: `.modal-overlay`, `.confirm-dialog-overlay`,
  `.error-dialog-overlay` and `.palette-overlay` all dim the app with `--canvas` at 50% and **no blur** —
  the same plain dim as `.busy-overlay`, so what sits behind a dialog stays readable (product decision:
  don't bring `backdrop-filter` back). The dialog on top — the command palette included — stays opaque.
  A new modal reuses one of those four classes rather than its own backdrop. The `.diff-overlay`
  cards (Diff / Conflict / History / Blame / Preview) float without a backdrop.
- **Windows-only settings hide on macOS/Linux**: General → Performance status accelerators render
  only when `isWindows` (`utils/shortcuts.ts`), and main forces them off outside win32
  (`setStatusAccelerators()` in `main/git.ts`). The Performance group itself is cross-platform now:
  "Watch working tree for changes" (`app:get/setWorktreeWatcher`, default on) is shown everywhere and
  applies immediately to open repos. "Rendering" (`CPU render` | `GPU render`; `app:get/setHardwareAcceleration`,
  default off = CPU render) shows only on Windows (`isWindows`) and is read once at launch, so it applies after a
  restart: Electron calls `app.disableHardwareAcceleration()` before ready (`main/index.ts`), Tauri adds `--disable-gpu
  --disable-gpu-compositing` to WebView2 when the window is built (`webview2_browser_args` in `src-tauri/src/lib.rs`).
  Settings → Terminal hides its shell section the same
  way (Command Prompt / Windows PowerShell / PowerShell 7 render only when `isWindows`; elsewhere the
  terminal always spawns `$SHELL`, and PowerShell 7 — the default — falls back to Command Prompt where
  pwsh is not installed). A persisted `true` must never take effect
  there — gate new Windows-only toggles the same way instead of leaving them visible-but-inert.

## Design tokens & style guard

- Theme colors live in the `:root[data-theme='…']` blocks of `styles.css` — the single
  source of truth. `modern-ui.css` only holds component overrides; never add a theme-token
  declaration there. Use `var(--…)` for every color in selectors; raw hex belongs only in a
  token declaration (a line starting with `--`). Shared, theme-independent tokens sit in the
  `:root` block at the end of those theme blocks: spacing (`--space-1…7` = 4/6/8/10/12/16/24px), type
  (`--font-xs…2xl` = 10/11/12/13/14/16/18px), radius (`--radius-xs/sm/md` = 4/6/8px
  plus the existing `--radius-card`/`--radius-pill`), control heights (`--control-h-sm/md/lg` =
  24/28/32px — buttons, inputs, selects and segmented pills use these instead of raw px; list rows,
  menus and the graph row keep their own heights), motion
  (`--duration-fast`/`--duration`/`--duration-slow`), focus
  (`--focus-ring`/`--focus-offset`, overridden by the retro/win9x themes) and
  z-index layers below.
  Diff washes (rows, word marks, compare bands) mix `var(--diff-add, var(--green))` /
  `var(--diff-del, var(--red))`: the paper themes set those to mid-tone hues because their near-black text
  accents turn a wash muddy; themes without them fall back to `--green` / `--red`.
- New font sizes use the scale above. Legacy sizes outside it (8, 9, 9.5, 10.5, 11.5,
  12.5, 15, 34) are frozen: do not add more, but do not round the existing ones either —
  the dense layouts depend on them.
- Global stacking layers use the tokens: fullscreen 60, popover 60 / submenu 61, toast 70,
  busy 80, dialog 90, overlay (command palette, tooltips) 95, splash 200, fixed menu 1000.
  Values 1–50 stay component-local; add a new global layer only by updating both the token
  block and this list.
- `pnpm check:styles` (chained into `pnpm lint`) ratchets the drift: raw hex, raw
  `rgba()`/`hsl()` color functions outside a token declaration, and off-scale numeric font
  sizes may never increase per file. Safe cleanup lowers the counts; refresh the baseline with
  `node scripts/check-styles.mjs --update` only after they went down, and include
  `scripts/style-baseline.json` in the change. `--update` refuses to raise a count
  (`--force` is only for a deliberate migration). Do not raise a baseline to land a new
  one-off value — use a token or add a real scale entry instead.
- Raw colour literals are allowed only for: syntax-token palettes (`.tok-*`, markdown/JSON
  preview), win9x/light-retro bevel and shadow values, checkerboard/transparency patterns,
  and fixed white/dark text on a deliberately coloured surface. A reusable theme colour or
  surface tint must be a `--token` in `styles.css`.
- Visual consistency fixes are bounded: only duplicated inconsistencies, accessibility
  (invisible focus, contrast below 4.5:1), clear alignment/clipping bugs, or exact
  token replacements. They need approval before landing and must be checked across all
  themes; do not fold palette, layout, font-weight or animation changes into a token pass.

## Keyboard navigation

- **Commit graph** (`GraphView.vue`): `.graph-scroll` is the single tab stop
  (`role="listbox"` + `aria-activedescendant`); rows are `role="option"` with
  `aria-selected`. Arrow Up/Down, Home/End and PageUp/PageDown move the selection,
  Enter/Space select, `t` toggles the full message, and Shift+F10 / the ContextMenu key
  opens the commit menu at the selected row. Keep the inline `.msg-toggle` at
  `tabindex="-1"` so the graph stays one tab stop; mouse clicks still work. Focus is shown
  by the selected row, not a panel border — do not add an outline to `.graph-scroll:focus-visible`.
  The teal focus edge belongs to the terminal panel (`.terminal-panel:focus-within`) only.
- **Popup menus**: `useMenuKeyboard` (`utils/menuKeyboard.ts`) focuses the first enabled
  item, handles Arrow Up/Down, Home/End, Escape and Tab, and restores focus to the
  trigger. Every menu root is `role="menu"`; item roles are tagged at open time. Submenu
  triggers carry `aria-haspopup`/`aria-expanded`, use `.keyboard-open` (in addition to
  `:hover`) to show, ArrowRight opens and focuses the first submenu item, ArrowLeft/Escape
  closes it. Do not add per-menu document Escape listeners next to the composable.
- **Tabs**: repo tabs (`TabBar.vue`), terminal tabs (`TerminalPanel.vue`) and Settings tabs
  (`ToolsModal.vue`) are `role="tablist"` / `role="tab"` with `aria-selected` and a roving
  tabindex (active 0, the rest -1). Arrow Left/Right and Home/End move and activate the tab (the
  Settings nav is vertical, so Up/Down move it too).
  Tab close buttons stay `tabindex="-1"` (Ctrl+W closes the active tab); Settings content is
  a `role="tabpanel"` tied to the active tab.
- **List rows**: sidebar branches/tags, stashes, the Changes file list, Reflog and file
  History use `handleListKeydown` (`utils/listKeyboard.ts`). The list container is the single
  tab stop (`role="listbox"`); rows are `tabindex="-1"`. Arrow Up/Down/Home/End focus rows,
  Enter/Space replay the row click, Shift+F10 / ContextMenu replays its contextmenu handler.
  The file tree's Left/Right collapse/expand a focused folder. Do not make every row a tab stop.
- **Splitters**: sidebar/changes `.panel-splitter`, `.terminal-splitter` and the sidebar
  card handles (`.sidebar-section-resizer`) are `role="separator"` with `aria-orientation`
  and `aria-value*`. Arrows resize by 10px,
  Shift+Arrow by 40px, Home/End jump to the bounds; mouse dragging stays unchanged.
- **Focus rings are limited to text inputs and links** (product decision): only `input`,
  `textarea`, `select` and `a[href]` get the global `:focus-visible` ring. Buttons, tabs,
  popup menus, list rows and splitters intentionally have no visible focus cue; their
  hover/active/selected states carry the UI. Popup menu rows are the one exception that keeps
  keyboard navigation visible without a ring: they reuse the hover row tint on
  `:focus-visible`, because semantic menu colors are hover-only. The terminal panel keeps its
  `:focus-within` teal edge. Never reintroduce a global `*:focus-visible` outline.
  Chromeless inputs inside a styled field (`.palette-input`, `.commit-search input`,
  `.workspace-add-input`, `.terminal-tab-rename`, `.terminal-pane-rename`) suppress the outline and use
  the field border instead; the command palette's field is a borderless filled pill (`--surface-2`).

## Keyboard shortcuts

- `SHORTCUTS` (`src/renderer/src/utils/shortcuts.ts`) is the help table in
  `ShortcutsModal.vue`, grouped by `SHORTCUT_GROUPS`: Sync (Fetch, Pull, Push),
  Repository (Open repo, Clone repo, Close tab / terminal), Terminal (Toggle
  terminal, New tab, Next/Previous tab, Rename tab, Rename terminal in split, Full height, Close panel — labels inside
  the Terminal card drop the word "terminal"), Views (Fullscreen diff / preview / conflict,
  Toggle mini sidebar), General (Search commits, Open settings, Command palette, Show shortcuts).
  `ShortcutsModal.vue` shows **only the current platform's** combos (a macOS /
  Windows pill sits next to the title and `formatComboMac()` turns `Ctrl` into
  `⌘`), splits every combo into one `<kbd>` per key (`Ctrl+Shift+Tab` → three
  caps, no `+` between them, alternatives separated by "or"), and lays the groups out as
  two card columns — Sync + Terminal left, Repository + Views + General right (single
  column under 720px). Each card (design B) has a round icon chip in its group accent
  (`GROUP_LOOK`: green / blue / teal / purple / orange via the inline `--group-color`), the
  row count, and an optional scope note (Terminal: focus-only keys; Views: fullscreen acts on
  the top overlay). A customized row carries an orange dot, explained by a footer legend that
  only shows while something is customized; the footer's `Edit in Settings` deep-links to
  Settings → Shortcuts through the one-shot `toolsTab`, and `Done` closes. Every entry there
  must have a real handler. The global `keydown` handler in `App.vue` owns the app-level combos;
  `DiffView.vue` owns find-in-diff (`Ctrl/⌘+F` while a diff is open, `Enter` in
  its search box for next match). When adding a shortcut, add the entry to
  `SHORTCUTS` (with `group` + `mac`/`win` keys) and wire the handler.
- Sync defaults (`SYNC_SHORTCUT_DEFAULTS`): Push `Ctrl+ArrowUp`, Pull
  `Ctrl+ArrowDown`, Fetch `Ctrl+Shift+ArrowDown`. Fixed secondary aliases
  (`SYNC_SHORTCUT_ALIASES`, not editable and not cleared by Reset) always run alongside them:
  Fetch `Ctrl+Shift+F`, Pull `Ctrl+Shift+L`, Push `Ctrl+Shift+P`. `eventToCombo()` normalizes
  events to canonical combos (`Cmd` counts as `Ctrl`); `formatCombo()` renders
  arrows (`ArrowUp` → `↑`) for `kbd` display and TabBar tooltips,
  `formatComboMac()` renders the macOS column (`Ctrl` → `⌘`).
- **Shortcuts ignore the keyboard layout where it matters**: `mainKeysOf()` returns every
  main key an event could stand for — the printable ASCII `event.key` first (the character
  printed on the keycap, so AZERTY/Dvorak keep theirs), then the physical QWERTY
  `event.code` (`KeyP`, `Digit0`, `Backquote`, `Comma`, …). `eventToCombos()` expands that
  into every matching canonical combo and handlers use `combos.includes(…)`, so a Thai
  key still fires `Ctrl+P` from the P position and `Ctrl+`` even when that key reports `_`.
  Every layout-sensitive check must go through these helpers — never compare `event.key`
  for a letter/symbol shortcut directly (`DiffView`find, terminal copy, graph`t`, zoom).
  No-modifier character shortcuts (`?`) deliberately stay character-based; do not switch
  them to `code`.
- Customizable shortcuts (`CUSTOM_SHORTCUT_IDS` in Settings → Shortcuts tab):
  Fetch, Pull, Push, Open repo, Clone repo, Search commits, Open settings, Command
  palette, Toggle / focus terminal. Click Change… under macOS or Windows then press keys
  (`Esc` cancels, capture listener while recording), combos must include `Ctrl`/`Cmd` (`isValidSyncCombo`),
  conflicts with fixed combos (`Ctrl+=, -, 0` zoom, `Ctrl+W` close tab / terminal tab,
  terminal tabs `Ctrl+T` / `Ctrl+Tab` / `Ctrl+Shift+Tab` / `Alt+←→`, split-pane focus `Alt+Shift+←→↑↓`, `Alt+R` / `Shift+Alt+R` renames, `Alt+Enter` terminal full height,
  the fixed sync aliases `Ctrl+Shift+F/L/P`) or other customized ids
  on the same platform are rejected (`isReservedCombo`). `?` and zoom stay fixed.
  Overrides live in `ui.shortcutOverrides` as `{ [id]: { mac?, win? } }` (persisted, invalid or
  default-equal values are pruned, legacy single-string values migrate to both platforms) with `getShortcut(id, platform?)` /
  `setShortcut(id, combo, platform?)` / `resetShortcuts` plus a Default button (confirmed). `ShortcutsModal.vue`
  shows the effective value on the platform it runs on (customized or default). Settings lists each shortcut in
  macOS (`⌘`) / Windows columns with a separate Change… button each; Command palette keeps double-Shift fixed.
- App.vue sync handling for the customizable (arrow) defaults skips while typing in inputs
  (where `Ctrl+Arrows` are word jumps), while the command palette is open (owns Arrows), with no
  repo, or while busy. The fixed aliases instead live in `handleAppShortcut()` (checked after the
  customizable combos, so a pre-existing custom binding on `Ctrl+Shift+F/L/P` keeps winning) and
  fire everywhere except palette-open/no-repo/busy — including a focused terminal or text input.
  Customizable shortcuts match canonical combos, so `Ctrl` and `⌘` both work.
- Current set: Fetch `Ctrl+Shift+↓` / `Ctrl+Shift+F`, Pull `Ctrl+↓` / `Ctrl+Shift+L`,
  Push `Ctrl+↑` / `Ctrl+Shift+P` (the letter combos are the fixed aliases above),
  Command palette `Ctrl+P`/double-Shift, Open repo `Ctrl+O`, Clone repo `Ctrl+N`, Close tab
  `Ctrl+W` (fixed, works while typing — closes the active terminal tab, behind the same confirm as
  its ✕, while the keyboard is inside a terminal panel, otherwise the active repo tab behind the
  repo-close confirm; the panel's teal top edge via `:focus-within` marks that first case),
  Mini sidebar `Ctrl+B` (fixed; toggles `ui.sidebarMini` — left to the shell while the terminal
  panel has focus, since it is readline's backward-char / tmux's prefix),
  Toggle terminal `Ctrl+` (spawns the active repo's first shell, then show/hide — never kills;
  killing every shell is the palette-only app-wide `Terminal: kill all`, behind a confirm, while
  the repo tab menu owns the per-repo kill),
  New terminal tab `Ctrl+T` (fixed, capture-phase; opens a single entry, never auto-joins a group;
  the per-repo cap — Settings → Terminal → Tabs, default 6 — is a silent no-op),
  Next terminal tab `Ctrl+Tab` / `Alt+→` / Previous `Ctrl+Shift+Tab` / `Alt+←` (fixed,
  capture-phase; cycle with wrap only while the keyboard is inside a terminal panel, like Ctrl+W /
  Alt+Enter — Ctrl+Tab keeps the key even when a single entry makes it a silent no-op, while Alt+←/→
  are only taken when the entry really changes so a lone entry keeps readline's Alt+Arrow word motion;
  outside the panel the combos are left untouched),
  Move focus between split panes `Alt+Shift+↑` `Alt+Shift+↓` `Alt+Shift+←` `Alt+Shift+→` (fixed,
  capture-phase; only while a split of two or more panes is on screen — `paneInDirection` over
  `layoutRects` takes the nearest pane in that direction, preferring one that overlaps the active
  pane's band, then the nearest centre in that half so a full-height left pane reaches the stacked
  panes beside it; only a press that moves is taken, so with no pane there the shell keeps its own
  Alt+Shift+Arrow),
  Terminal full height `Alt+Enter` (fixed, capture-phase; toggles the overlay only while the
  keyboard is inside a terminal panel; the header buttons' tooltips carry the combo),
  Fullscreen diff / preview / conflict `Alt+Enter` (same fixed combo outside the terminal panel:
  toggles the top DiffView / FilePreviewModal / ConflictView — with none open, or History/Blame on
  top, the key falls through untouched),
  Rename terminal tab `Alt+R` (fixed, capture-phase; the keyboard twin of double-clicking the
  active tab — renames the group or single entry — only while the keyboard is inside a terminal
  panel, otherwise untouched; Enter/Esc in the rename box hand the keyboard back to the shell, blur
  commits without moving focus),
  Rename terminal in split `Shift+Alt+R` (fixed, capture-phase; renames only the active pane's
  terminal inside a group — a single active entry falls back to the same tab rename as `Alt+R`;
  checked before `Alt+R`, same focus rules),
  Close terminal panel `Alt+F4` (Windows only, fixed, capture-phase; the header ✕'s twin — a
  confirm ends every shell of the repo instead of closing the window, only while the keyboard is
  inside a terminal panel; xterm would otherwise map F4+Alt to `ESC[1;3S` and swallow it; the ✕
  tooltip carries the combo),
  Settings `Ctrl+,`, Search `Ctrl+F` on Windows / `⌘F` on macOS (commit
  history; diff search when a diff is open), Shortcuts modal `?` (outside
  text inputs), commit via `⌘↵`/`Ctrl+↵` on the summary textarea, confirm
  dialogs `Enter`/`Esc`, app zoom `⌘/Ctrl +` `−` `0` and Ctrl/⌘+wheel (while the keyboard is inside a
  terminal panel, `⌘/Ctrl +` `−` step only the terminal text — `ui.stepTerminalFontSize`, the header's
  A+ / A− — and `0` resets it to `DEFAULT_TERMINAL_FONT_SIZE`, in the capture twin, above the busy gate),
  `Esc` to close diff/deselect.
- **App shortcuts run twice on purpose**: `App.vue` registers the bubble-phase `keydown` handler and
  a capture-phase twin (`onKeyDownCapture`) that runs `handleAppShortcut()` for the app-level combos
  (open repo, clone, settings, palette, terminal toggle, terminal tabs, Ctrl+Tab / Ctrl+Shift+Tab /
  Alt+←→ / Alt+Shift+arrows in a split / Ctrl+W / Alt+Enter / Alt+R / Shift+Alt+R / Alt+F4 into a focused terminal, commit search, the fixed sync
  aliases `Ctrl+Shift+F/L/P`). The capture gate routes Ctrl/Cmd **and** Alt — only the exact app
  combos act, every other Alt key still reaches the shell. xterm stops
  propagation of character keys, so without the capture listener every one of those combos dies while
  a shell has the keyboard. The capture handler calls `stopPropagation()` after acting, so the bubble
  copy never double-fires. Keep combos the shell owns (Ctrl+Arrows sync, `Esc`, plain typing) out of
  `handleAppShortcut` — they stay in the bubble handler so readline and TUIs still receive them. The
  deliberate exceptions are Ctrl+T, Ctrl+W (closes the shell's tab behind a confirm),
  Alt+←→ (switch entries), Alt+Shift+arrows (move between split panes), Alt+Enter (toggles full
  height), Alt+R (renames the active entry) / Shift+Alt+R (renames the active pane's terminal) and
  Alt+F4 (closes the panel through the header ✕'s confirm) while the terminal panel is
  focused: they belong to the app like in Windows Terminal, so a focused TUI never sees a press that
  actually moves (it loses readline's delete-word for Ctrl+W, its Alt+Arrow word motion when another
  entry is available, its Alt+Shift+Arrow gestures while a split is on screen, and the `ESC+CR`
  Alt+Enter may carry for TUIs). The fixed sync aliases
  `Ctrl+Shift+F/L/P` are the other deliberate exception and are not panel-scoped: they fire from a
  focused shell too, so the shell/TUI there loses its `^F`/`^P`/`^L` to fetch/pull/push.
- **Double-Shift stays in the bubble handler**: it must not fire while typing in text fields
  (`input` / `textarea` / `contenteditable`), or capital letters would open the palette. The xterm
  helper textarea is the one exemption (`.terminal-panel .xterm`), so the palette opens from a
  focused shell like Ctrl+P does. The pending tap's reset lives in the **capture** twin: xterm
  cancels (stopPropagation) character keys, so the bubble handler never sees letters typed in the
  shell — without the capture reset, fast capitals would leave the tap armed and fire the palette.
  `lastShiftTap` lives with the keydown handlers in `App.vue`.
- Busy gate: while `uiTransient.busy` is set, shortcuts are ignored — except app zoom
  and close tab, which are intentionally handled above the gate in `App.vue`
  (close tab still no-ops on busy and on unknown indexes via its own guards).
  `Ctrl/Cmd+W` reaches the renderer: Windows/Linux have no menu bar, and on macOS
  `setupMenu()` (`main/index.ts`) rebinds File → Close to `Cmd+Shift+W`.

## Feedback: toasts & error dialog

- One store owns ALL feedback: `src/renderer/src/stores/uiTransient.ts`. Components reach it via
  `inject('notify')` (a `(message: string, type?: ToastKind) => void` provided in `App.vue`).
  Never invent a second toast/dialog system.
- `notify(message)` without a `type` auto-classifies via `inferToastKind()` (keyword matching:
  `error|failed|invalid|not found|…` → **error dialog**, `success|completed|…` → green toast, etc.).
- **Errors open `ErrorDialog.vue` (a modal), not a toast.** `App.vue` renders it from
  `uiTransient.errorDialog`; it closes via X / Close button / ESC. Everything non-error becomes a
  transient toast (auto-dismisses).
- **The dialog still receives one string**; `utils/errorParts.ts` (`parseErrorMessage`, unit-tested) recovers
  the layout from it: the first `fatal:`/`error:` line is the title (git prints progress such as
  `Pushing to origin` before it), indented lines become the Files card, the rest become paragraphs (a
  prefixed line starts one, an unprefixed line continues git's wrapped sentence, the closing `Aborting` is
  dropped). `Raw output` shows the untouched message whenever it differs from the title, and `Copy error`
  copies that raw text — its result stays on the button, never `notify()`, which would replace the dialog's
  own message. The preload already unwraps IPC errors (`__error` → plain `Error`), so there is no channel
  name to show.
- Rule: when a failure must surface clearly, ALWAYS pass the type explicitly —
  `notify(msg, 'error')`. Do not rely on keyword inference, or messages like
  "Model returned an empty response (…json…)" silently degrade to a toast. Example to follow:
  AI commit-message generation failures in `FilePanel.vue` use `notify(msg, 'error')`.
- Toasts carry kinds (`success | error | warning | info | fetch | pull | push | stash`); the
  `push`/`pull`/`fetch`/`stash` kinds are action-accent colors for the sidebar sync card.
- **Look (design 6 "Segmented", picked from a 10-variant mockup; replaced design C)**: a neutral
  pill (`--surface-2` + 1px `--line`, dark `--glass-bg` + `--glass-border`) with `--text` text,
  split into segments like the tab bar's sync control: a leading `.toast-kind` pill (14%
  `--toast-accent` tint, icon + short label per kind from `TOAST_KINDS` in `App.vue`), the message,
  then — each behind a `.toast-sep` hairline — the `.toast-action` (accent text, tint only on hover)
  and the close button. Do not tint the border/text again or fill the whole toast with the kind
  colour (solid fill is unreadable on light's very dark accents).
- **Countdown + pause** (`App.vue`, styles in `modern-ui.css`): the countdown ring
  (`.toast-ring-progress`, dash offset from `t.progress`) wraps the X inside the 28px `.toast-close`;
  there is no seconds digit. At rest the X (`.toast-close-x`) is faint (40% opacity); hovering the
  ring itself (or keyboard focus) brings it to full and turns the ring, X and tint `--red`. Hovering
  the toast pauses the countdown (`pauseToast`/`resumeToast` shift the deadline) and dims the ring.
  Keep the ring upright by rotating only `.toast-ring-progress` (`transform-box: fill-box`),
  never the whole SVG.
- **Undo toasts**: the Undo button (`.toast-action` in `App.vue`) appears when `notifyUndoable`
  (`utils/undo.ts`) returns an entry; journalling rules live in `src/main/AGENTS.md`. Duration is
  the shared `toastDurationSec` default (Settings → General → Notifications, default 10s; a
  per-toast `durationMs` can still override it).

## Updates UI (renderer)

- Update checks hit `GET repos/Jutipong/git-cano/releases?per_page=50` from the renderer
  (CSP `connect-src` in `src/renderer/index.html` must keep allowing `api.github.com`;
  `script-src` keeps `'wasm-unsafe-eval'` for the terminal's Sixel decoder) — never `/releases/latest`.
  **Two version lines share the repo**: the Electron app ships `1.x` and stops there, the Tauri app is `2.x`.
  `releasesForApp()` keeps only releases on the running app's major (no drafts; pre-releases only when the
  running build is itself a pre-release), and both the check and What's new go through it, so neither app is
  ever offered the other's release. `checkForUpdate()` takes the newest of those and compares it with
  `window.api.getVersion()` via `compareVersions()` (leading `v` stripped, numeric segments, release beats
  prerelease, pre-releases in semver order). `updateDownload(tag)` passes the found tag on: the Tauri app reads
  that release's `latest.json`; Electron's updater ignores it and refuses another major itself.
- Sidebar update button (`Sidebar.vue`, green `.update-version-btn`) renders on
  `available` (`lucide:circle-arrow-up` = Download), `downloading` (spinner
  with % title) and `downloaded` (`lucide:rotate-cw` = restart to install) — never on
  version-loaded alone; its divider is gated the same way. On macOS and in dev
  (`updateCanAuto() === false`) the button opens the GitHub release page directly
  (`updater.openRelease()` → `update:openRelease`) — no Settings detour, so the update flow
  must not deep-link `repoStore.toolsTab = 'general'`; the Updates section is reached via
  Settings → General like any other tab. (Palette Settings rows are explicit user picks,
  not a detour — see `components/AGENTS.md`.) Windows in-app download/install lives in
  `src/main/AGENTS.md`.
- Cadence lives in `ui.updateCheckHours` (`0` = manual only, default 2); `App.vue`
  schedules one silent check 30s after launch plus the interval, rescheduled on change.
  `checkForUpdate()` never clobbers an in-flight download or a staged install.
- **What's new modal** (`ChangelogModal.vue`, styles in `modern-ui.css` `.changelog-*`):
  the persisted `ui.lastSeenVersion` is compared against `window.api.getVersion()` on
  launch — a mismatch on a non-empty value means the app was just updated, so
  `updater.changelogOpen` flips and the modal opens once. A blank value is a fresh
  install and must never open it. Notes come from GitHub release bodies
  (`loadReleases()` → the same list through `releasesForApp()`, the newest 10 shown, loaded once per session, failure leaves
  `releases` empty and the modal says so — never an `ErrorDialog`). Layout (design 6B): the
  version list on the left (installed / new badges), the picked release on the right, opening
  on the pending update, else the installed version; the footer swaps Close for Later +
  Download update / Downloading n% / Install & restart while that newer release is waiting. `changelogOpen` is the
  single flag behind all three entry points: the auto-open, the What's new link in the
  Settings nav footer, and the macOS Window menu. Body text is rendered as plain text — `utils/changelog.ts`
  `parseReleaseNotes()` splits `## Area` / `### Improvements|Bugfixes` / bullets into sections
  of `stripMarkdown()`ed strings — never `v-html`, never add a markdown library. Its footer follows the app-standard action row (`.changelog-actions`:
  `border-top` separator, `align-items: center`, plain `btn` + `btn primary` / `btn success`) — do not go
  back to `btn small`, the 24px (`--control-h-sm`) pill squeezes the 13px icon out of alignment with the label.
