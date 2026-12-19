# tests — AGENTS.md

Testing rules for the two layers. Overall architecture lives in the root `AGENTS.md`.

## Layers

- `tests/unit` — Vitest, `pnpm test:unit`. Pure logic only: no electron, no Vue component mounting.
    - Main-process parsers live in `src/main/parsers.ts` (no electron imports) for this reason; keep new pure
      helpers there or in `src/shared/` instead of inside a `git/` slice.
    - Split- and compare-view row planning lives in `src/renderer/src/utils/diffPlan.ts` for the same reason,
      and wrapped-row counting in `src/renderer/src/utils/wrapRows.ts` (`tests/unit/wrapRows.test.ts`).
      ErrorDialog's message parsing lives in `src/renderer/src/utils/errorParts.ts` (`tests/unit/errorParts.test.ts`).
    - `tests/unit/terminalStream.test.ts` stubs `window.api` (`vi.stubGlobal`) to pin the terminal output router: one IPC
      listener per channel, routing by id, and overlapping subscribers of one id both fed.
    - `tests/unit/commitDetailsLoading.test.ts` stubs `window.api.commitDetails` with hand-resolved promises to pin the
      repo store's commit-details loading: cached commits show without a request, only one request runs at a time and it
      moves on to the latest selection (rows passed on the way are skipped), and a failure stops the spinner.
    - `tests/unit/diffPlan.test.ts` is a parity fuzz against a reference implementation — when the row mapping
      changes intentionally (e.g. meta rows became separators), update the reference in the test too.
- `tests/e2e` — Playwright driving the **built** Electron app (`pnpm test:e2e` builds `out/` first).
    - **Tauri target (spike, `tauri` branch):** `pnpm test:e2e:tauri` builds `out-tauri/` + the backend with the cargo `e2e` feature
      and runs the same specs with `GITCANO_E2E_TARGET=tauri`. `launch.ts` then starts the Rust backend in bridge mode (no window,
      isolated `GIT_CANO_DATA_DIR`), serves `out-tauri/` over HTTP and opens it in Playwright **WebKit** (WKWebView's engine;
      `GITCANO_E2E_BROWSER=chromium` for WebView2's engine). The renderer reaches the backend through the localhost WebSocket in
      `src-tauri/src/bridge.rs` (`?bridge=<port>`); the test server adds `ws://127.0.0.1:*` to the page CSP for it.
      `handle.app` is a stand-in with `close()` / `process()` only, so specs must not call `app.evaluate()` directly for things
      both shells can do — use the `launch.ts` helpers instead: `stubOpenDialog()` (folder pickers; Tauri stubs them over the bridge
      with the `e2e:stubDialog` test channel), `setWindowSize()` (Tauri resizes the test page's viewport) and `mainProcessBytes()`
      (Tauri measures the backend process). Still Electron-only: `terminal.spec.ts` (Windows; spies on `webContents.send` /
      `shell.openExternal`) and `memory-bench.spec.ts` (use `bench-tauri.sh`-style OS measurements for Tauri). Assertions on computed CSS values must not depend on one engine's
      serialization (see `theme.spec.ts`'s normalized `read()`).
    - `app.spec.ts` covers the memory/payload work (lazy commit bodies, diff caps, blob-URL images, split plan,
      compare view, the shared design-B margins of inline / split / compare (8px left, 12px right, 4px top, 8px
      bottom, heads aligned with the panes, gutter and minimap, flat compare chrome and change bands that reach the frame edges — measured
      from the rendered boxes, with a one-device-pixel tolerance where scroll offsets snap at 125% scaling),
      hidden-lines dividers / wrap / hide whitespace on the `layout.txt` fixture, tokenizer state,
      graph interactions, AI context cap, and — last, on a 1000px window — the repo-tab overflow list: badge
      count, focused search, Enter switching to a filtered repo and scrolling it into the strip, Esc closing).
      `keyboard.spec.ts` (two tabs) pins that the overflow button stays hidden while the tabs fit.
    - `keyboard.spec.ts` covers the graph listbox keys, commit/file/branch menus + submenus, repo/Settings
      tab roving focus, the repo-tab close confirm (cancel + Ctrl+W), list rows (sidebar/files/history/reflog)
      and splitter resizing. Terminal tab keys live in `terminal.spec.ts` (Windows).
    - `sizing.spec.ts` pins the control-height tokens and the section-card resizers
      (keyboard steps + double-click reset).
    - `sidebar-mini.spec.ts` covers the mini rail: gutter button + palette entry + `Ctrl+B`
      toggle, hover preview that opens over the rail without moving the graph, keyboard pin,
      Esc close, and the splitter returning with the full sidebar.
    - `conflict.spec.ts` covers the conflict flow.
    - `commit-view.spec.ts` covers commit browsing on `commitViewRepo`: `commitDetails` (root, first-parent merge, deletes
      as plain `D` rows), `getCommitFileDiffWithMeta` meta for added/deleted images, binary, text and unchanged files,
      the Changes panel after clicks, revisits and rapid arrow keys, and DiffView's binary / image rendering.
    - `file-tree.spec.ts` covers the Changes panel's folder folding on `treeRepo`: the all-files view opens folded on
      every entry, and the changed-files tree keeps its own folds.
    - `redesign.spec.ts` covers the redesigned dialogs on `redesignRepo` (fixed commit dates): file history line counts,
      bars and the This commit / vs working tree scopes, blame heat levels / block initials / hover card → Show in
      graph, squash Before → After stats, the rebase Result preview (and that letters no longer change a command),
      reflog filters with an always-visible Restore, What's new versions + plain-text sections (the releases request
      is answered by stubbing `window.fetch` — no network), and the welcome cards (closes the repo, so it runs last).
    - `cherry-pick.spec.ts` covers the cherry-pick flow from the commit menu and by dragging a commit onto a
      branch: dirty-tree block, clean pick + Undo, conflict error dialog (abort), and the switch-then-pick path.
    - `clone.spec.ts` covers the Clone dialog: Root folder prefilled from the last clone root (seeded through
      `<userData>/settings.json`), folder name derived from the URL (a local Windows path included), a manual
      name surviving URL edits and used for a real clone of the fixture bare repo, and invalid/empty names
      disabling Clone.
    - `open-repo.spec.ts` covers opening a folder that is not yet a Git repository: cancel leaves it untouched, and
      confirming "Initialize" runs `git init` and opens the empty repository.
    - `settings.spec.ts` smoke-tests every Settings tab (panel wiring + first section title) and checks that an
      unsaved AI token survives a trip to another tab.
    - `merge-branch.spec.ts` covers branch merges from the branch menu and by dragging a branch: dirty-tree
      block, fast-forward + Undo, clean diverged merge, conflict error dialog (abort), merge into a non-current
      branch without switching, and the conflicting non-current path that checks out the target.
    - `terminal.spec.ts` covers the terminal panel end to end (spawn/toggle from the graph button, one
      panel per repo, full overlay geometry, the docked full-width strip, full-mode persistence across every hide gesture (`Ctrl+`` /
      palette / the header chevron) — hiding never resizes; the minimize button is the only way out of
      full mode — the keyboard returning to the active shell on show, around the full-height toggle,
      and across repo/workspace switches when the target repo's panel is on screen (also when the
      repo being left had no shell),
      terminal-only font size, rename + drag reorder,
      the whole pill being the entry's click target (label, blank pill area and a ✕ that is only
      interactive while the pill is hovered),
      the six-shell default cap (raisable in Settings → Terminal → Tabs, and lowering it never kills an
      open shell), `Ctrl+Tab`/`Ctrl+Shift+Tab` and `Alt+←/→` cycling entries while the panel is
      focused (wrap + outside-panel no-op), `Alt+Shift+↑↓←→` directional pane focus in the active group
      only (including the [1 | 3 / 2] layout whose visual order differs from the shell order, and a
      single-tab entry letting Alt+←/→ switch entries while Alt+Shift+arrows fall through to the shell), group-tab formation by pane-edge drops (right/left/bottom,
      joining an existing group, NEW ghost), blocked drops for the on-screen tab and group pills
      (dashed frame + pill, no ghost), the group pill split badge, two-level rename (Alt+R group,
      double-click chip, Shift+Alt+R terminal, single fallback, Esc refocus), Remove from split +
      collapse to single with chip names, context menus (group/single/pane items, Remove from split
      all in layout order, right-click not activating, rename/menu focus return), group close confirm
      (Cancel/Close group, member rows, badges, other repo untouched), pane-chip move/swap, splitter
      drag-resize, output routed only to its own shell in a split, both splitters (pane + docked height)
      locking `<body>` (`.terminal-resizing`, resize cursor) so the shells ignore the pointer mid-drag,
      a shell that exits on its own dropping its pane/tab, repo-close (confirm + cancel),
      repo-tab-menu per-repo kill (scoped to that tab's shells, hidden without one) and kill-all
      lifecycles, `Ctrl+`` toggle (a visible panel takes the keyboard back from another pane, and hides
      only from inside itself), `Ctrl+W` while the panel is focused (active pane, confirm + cancel
      refocus) vs outside it (repo tab), `Alt+Enter` full-height toggle while focused vs outside,
      `Alt+R` rename of the active entry while focused (Esc/Enter return the keyboard to the shell,
      outside-panel no-op), `Alt+F4` panel close while focused (confirm + cancel, and the
      outside-panel guard), double-Shift opening the palette from the focused shell (and the tap reset
      when another key intervenes), the `:focus-within` focus edge, the palette entries,
      Settings → Terminal). Scope panel actions with `.terminal-panel:visible` — every repo keeps its
      own panel mounted.
    - `fixtures.ts` creates throwaway repos in the OS temp dir (`globalSetup` writes a metadata file the specs load).
    - `launch.ts` is the only way to start the app in tests.

## E2E rules

- **Isolation is mandatory**: `launchApp()` passes `--user-data-dir=<temp>` (Electron maps both `userData` and
  `sessionData` to it). Do NOT try to isolate via the `APPDATA` env var — Electron ignores it and the run will
  overwrite the real `%APPDATA%\git-cano` profile (recent.json + workspace localStorage).
- **The window opens on screen** so a run can be watched (user decision — the off-screen default was reverted). Setting
  `GITCANO_E2E_OFFSCREEN=1` before a run (`launchApp()` passes the env through) makes `createWindow()` (`main/index.ts`)
  place it at -20000,-20000 and show it with `showInactive()`, so the run neither covers the screen nor steals focus.
  It must stay shown — never switch to `show: false`: a hidden window reports `document.hidden`, which the app answers by
  skipping watcher/auto refreshes. Measured on Windows: `document.hidden` stays false, rAF keeps running, and the full suite
  passes in the same time as on screen (~225 s). Not yet checked on macOS, which may pull the window back onto the screen.
- Specs are `serial` and each spec file launches its own app; fixtures are shared per run, so do not commit in a
  repo another spec asserts on unless the spec owns that repo. Add new fixture repos in `fixtures.ts` instead.
- `playwright.config.ts` deliberately keeps `workers: 1` / `fullyParallel: false`: all specs read one shared
  fixture set and several mutate repos in it (stage/unstage, merge, pick, resolve), so parallel workers would
  race. Raising the worker count needs a per-worker copy of `fixtures.root` first.
- `terminal.spec.ts` is Windows-only: it pins Command Prompt and asserts PowerShell tab labels. It calls
  `test.skip(process.platform !== 'win32', …)` so local macOS/Linux runs skip the whole suite; CI still runs it
  on Windows. Keep that guard unless the shell assertions are made cross-platform first.
- Use UI assertions for behavior and `window.api` for setup/verification:
  `(window as unknown as { api: any }).api.<call>()`. Never assert on renderer internals.
- Determinism: no network. The AI test uses a fake token and only asserts the call fails fast with bounded memory.
- **`.fill()` focuses the field itself**, so it cannot catch a missing app-side focus call (rename
  boxes, inline inputs). Assert `await expect(locator).toBeFocused()` before filling whenever the app
  is responsible for placing the caret.
- `GIT_CANO_LOG_LEVEL=debug` is safe (baseEnv strips every `git*` key before spawning git). Any new `GIT_*` env
  injected into git must be added to `SAFE_UNSAFE_OPTIONS.allowEnvironment` first, or every spawn will throw.
- Selector conventions: `.repo-tab`, `.graph-row`, `.file-row`, `.diff-line` / `.split-pane`, `.diff-body`,
  `.conflict-view`, `.blame-lens-tip`, `.toast`, `.terminal-panel` / `.terminal-tab-label`. Prefer
  role/title-based locators for buttons.
- Playwright output goes to the OS temp dir (`GITCANO_E2E_ARTIFACTS` overrides); CI uploads it on failure.
- `retries: 1` and `forbidOnly` apply when `CI=true`.

## Memory benchmark

- `memory-bench.spec.ts` is skipped unless `GITCANO_BENCH=1`. It measures main heap/RSS plus renderer heap
  (CDP `Runtime.getHeapUsage` after a forced GC) across: commit clicks, a 5k-commit log, 100k/25k entire-file
  views, and a 3MB image diff. Fixtures `bulkRepo` / `hugeRepo` / `big.bmp` exist for it.
- Current build: `GITCANO_BENCH=1 pnpm exec playwright test tests/e2e/memory-bench.spec.ts`
- Another build (e.g. `git worktree add <dir> HEAD` then `pnpm install && pnpm build` in it): add
  `GITCANO_E2E_APP_DIR=<dir>` and `GITCANO_BENCH_LABEL=<name>`.
- `terminal-memory-bench.spec.ts` (Windows, also behind `GITCANO_BENCH=1`) streams ~12 MB of `git log` through a cmd
  shell and logs private bytes per Electron process type during and after the output; its options sit in the file
  header and its results in `docs/terminal-memory.md`. `launchApp({ appSettings })` seeds `settings.json` (e.g. GPU render).
- The pre-`baseEnv`-sweep build cannot survive `GIT_CANO_LOG_LEVEL` (its guard blocks the `git*` env), so
  `launch.ts` drops that env whenever `appDir` is set.

## Commands

- `pnpm test:unit` / `pnpm test:unit:watch`
- `pnpm test:e2e` (builds first; ~25s locally)
- `pnpm test` — full gate before a push/release; oxlint, styles, typecheck, unit and e2e run concurrently
  (the e2e run itself stays serial)
- Full-gate policy (when to run `pnpm test` vs unit/typecheck only) lives in the root `AGENTS.md` → Commands.
