# AGENTS.md

Guidance for AI agents working in this repository. This root file holds the
rules that apply to every task; deeper area notes live in nested `AGENTS.md`
files that OpenCode loads automatically when you read files in their directory.

## What this is

git-cano — an Electron + Vue 3 + TypeScript desktop Git GUI built on simple-git.
Renderer is plain HTML/CSS (no UI framework). Package manager: **pnpm**.

## Commands

- `pnpm dev` — development with hot reload
- `pnpm lint` — oxlint + `tsc` (TypeScript 7 native, `--runExternalCode` for `.vue`) + style guard (`check:styles`)
- `pnpm typecheck` — `tsc` for both projects (web + node) only
- `pnpm test:unit` — Vitest unit tests for pure logic (`tests/unit`)
- `pnpm test:e2e` — Playwright Electron E2E; builds `out/` first (`tests/e2e`) — see `tests/AGENTS.md`
- `pnpm test` — lint + typecheck + unit + e2e (push/release gate), run concurrently by
  `scripts/test-all.mjs`: oxlint, the style guard, typecheck, unit and e2e each get their own process.
  E2E itself stays single-worker because every spec shares one fixture set — see `tests/AGENTS.md`.
- Verification workflow — batch testing at the commit/push gates, never at the end of a fix session:
  - **A finished fix session runs no tests.** Verification waits for the gates below.
  - **On `commit`, run only the checks for what changed**: `tsc` for the touched project
    (`pnpm exec tsc --noEmit --runExternalCode -p tsconfig.web.json` / `tsconfig.node.json`), the unit
    file(s) for the touched logic (`pnpm exec vitest run tests/unit/<file>.test.ts`), `pnpm check:styles`
    after CSS edits, and the matching e2e spec file (`pnpm exec playwright test tests/e2e/<spec>.spec.ts`
    after `pnpm build` — run the whole spec file; specs are serial, so one test alone with `-g` can fail).
  - **Widen the commit checks only when the change can reach other areas** (a shared store/util/component,
    `styles.css` tokens, IPC/preload, the global keydown handler, build config) — then also run the specs
    that cover those areas (see `tests/AGENTS.md` for which spec covers what).
  - **Docs-only commits need no checks.**
  - **Push runs `pnpm test` once** (lint + typecheck + unit + e2e). After a rebase that only touches docs,
    push without re-running; if it changes dependencies or tooling (`package.json`, lockfile, build config),
    re-run `pnpm test` on the rebased tree before pushing.
- `pnpm build` — production build (`out/`)
- `pnpm dist:mac` / `pnpm dist:win` — macOS `.dmg` (arm64) / Windows Setup `.exe` (NSIS) → `release/`
- Electron's binary is fetched by `scripts/fix-electron-path.mjs` (cross-platform). Electron 45
  dropped its own install hook, and pnpm only runs the root `postinstall` on a real `install` —
  never on `pnpm up` / `pnpm add` — so `dev`, `start`, `test:e2e`, `dist:mac`, `dist:win` and the
  CI e2e job call the script first. Keep that prefix when adding a script that launches or
  packages Electron, and never hard-code `path.txt` per platform (see the script's header).
- Packaging (`package.json` → `build`): `appId` `com.jutipong.git-cano`, `productName` `Git Cano`,
  icons `build/icons/cano.png` + per-OS `cano.icns` / `cano.ico`, `asar: true` with maximum
  compression. `files` ships `out/**/*` + `package.json` only (excludes `out/tsbuild`,
  `*.map`, `*.md`, `LICENSE*`). New platform assets must follow the same png/icns/ico triple.
  There are no native modules left, so nothing needs `asarUnpack`; `npmRebuild: false` stays as a
  cheap guard so electron-builder never reaches for a native rebuild toolchain on `pnpm dist:*`.
  The one exception is `node-pty` (the terminal panel): it ships prebuilt N-API binaries, so it needs
  no rebuild step either — but it must stay listed in `asarUnpack`
  (`**/node_modules/node-pty/**`) because a `.node` file cannot be loaded from inside the asar, and
  it must stay in `rollupOptions.external` in `electron.vite.config.ts` because its CJS loader
  requires those binaries with paths relative to its own folder. `allowBuilds: node-pty` in
  `pnpm-workspace.yaml` lets pnpm run its install script (which picks the right prebuild).
  It is pinned to the `1.2.0-beta.19` pre-release on purpose: stable `1.1.0` (npm `latest`) has an
  unsynchronized `ptyHandles` use-after-free that crashes the whole main process when a PTY is killed
  (microsoft/node-pty#921, fixed by #922, shipped only in the 1.2.0 betas) — never let
  `pnpm update --latest` / `uplib` pull the stable line back over it.

## Releasing

When the user asks for a release (e.g. "release", "build .exe and release"),
that request is the explicit permission to commit, tag, push and publish.
Follow this checklist in order:

1. Pick the version: small fixes and features extend the current patch line
   (`1.7.x` style); minor bumps are saved for headline features.
2. `pnpm test` — the release gate (lint + typecheck + unit + e2e). Stop on failure.
3. Set the same version in `package.json` and commit only that change as
   `chore: release <version>`; the tag points at this commit.
4. `pnpm dist:win` → `release/git-cano-<version>-setup.exe`, its `.blockmap`,
   and `latest.yml` (the electron-updater feed — it must be attached).
5. Write `release/v<version>-release-notes.md` in the opencode release-note
   style: area sections (`## Core`, `## UI`, …) with `### Improvements` /
   `### Bugfixes` bullets — no emoji sections, no Install section. Keep it
   concise and non-redundant:
   - One bullet = one user-visible change, one short line (aim ≤ 100 chars).
   - Say what changed and what it means for the user; drop implementation
     asides (file names, APIs, flags, parenthetical explanations).
   - Don't repeat the area name in every bullet — the `##` heading already
     scopes it. Don't restate that a change is an improvement or a fix — the
     `###` heading already says so.
   - Merge bullets for the same change, and list a change under one heading
     only.
   The GitHub release title is `v<version> — <short description>`, naming only
   the headline change.
6. `git tag v<version>`, then push `main` and the tag.
7. Create the GitHub release from that tag with the release notes and the three
   files from step 4 attached. Drive the GitHub REST API straight from the shell
   (create via `Invoke-RestMethod`, upload assets with `curl.exe` against a
   curl-config file so the token never sits in a command line) — a `gh` CLI is
   optional, not required. The token (fine-grained PAT with Contents read and
   write) comes from `GH_TOKEN`, from `%TEMP%\opencode\gh-token.txt` when the
   user drops it there, or from the credential Git already stored for
   github.com (`git credential fill`) — read it into a variable, never echo it.
   This Electron release (the `1.x` line) is the one marked **latest**: installed
   Electron builds up to 1.9.15 still check `/releases/latest`, so a Tauri (`2.x`)
   release must never take that mark — see `docs/tauri-release.md` on the `tauri` branch.
8. Verify the release lists all three assets and `latest.yml` names the new
   version. `release/` is gitignored and never committed; macOS `.dmg`s only
   ship when built on a Mac.

## Architecture

Data flows one direction: **component → window.api (preload IPC) → main process → git/<feature> → simple-git**.
Never call git from the renderer directly, and never import from `src/main` in the renderer —
add a new IPC handler in `main/ipc/<feature>.ts` (registered in `main/ipc/index.ts`), expose it in
`preload/index.ts`, and type it via `shared/types.ts`. Keep `window.api` names verb-first, and add
new repo-scoped operations with an optional `dir` param resolved by `getRepoFor` (never the mutable
active-repo global).

Key files:

- `src/main/ipc/` — one IPC slice per feature (`repo`, `history`, `changes`, `stash`, `branches`, …), registered by `index.ts`
- `src/main/git/` — vertical slices of git operations (`repo`, `history`, `changes`, `branches`, …) over a shared `repo.ts` kernel — see `src/main/AGENTS.md`
- `src/main/opencode.ts` — AI commit-message generation — see `src/main/AGENTS.md`
- `src/main/terminal.ts` — PTY sessions for the terminal panel — see `src/main/AGENTS.md`
- `src/main/updater.ts` — Windows in-app update download/install — see `src/main/AGENTS.md`
- `src/preload/index.ts` — the `window.api` surface
- `src/renderer/src/App.vue` — app shell, global keydown handler, toast/error rendering
- `src/renderer/src/stores/` — repo/ui/terminal/updater/workspace/uiTransient state — see `src/renderer/src/stores/AGENTS.md`
- `src/renderer/src/utils/shortcuts.ts` — single source of truth for keyboard shortcuts
- `src/renderer/src/components/` — one Vue SFC per panel/modal — see `src/renderer/src/components/AGENTS.md`
- `src/shared/` — `types.ts` (IPC types), `models.ts` (model catalogs/helpers), `lanes.ts`

## Area guides

Nested files are loaded automatically when an agent reads files in their directory.
Always-on rules stay in this root file.

- `src/main/AGENTS.md` — simple-git environment, AI commit messages, undo journalling,
  reflog, interactive rebase, squash, updates & releases.
- `src/renderer/AGENTS.md` — app shell & UI model, keyboard shortcuts, feedback
  (toasts/error dialog), update UI.
- `src/renderer/src/components/AGENTS.md` — context menus, modals, commit graph, diff
  rendering, file preview, blame lens, shared component patterns.
- `src/renderer/src/stores/AGENTS.md` — store responsibilities, repository loading &
  performance, persisted state.

## Conventions

- **Never commit on your own.** Only commit when the user explicitly asks (e.g. "commit").
- Vue SFCs use 4-space indentation inside `<script setup>`; all imports are explicit
  (`vue`/`pinia`, stores/utils, `~icons/...` via `unplugin-icons`) — no auto-import plugins.
- Shared date formatting lives in `src/renderer/src/utils/format.ts`; reuse it rather than
  re-formatting dates inline.
- Commit titles follow the usual convention (≤50 chars ideal, ≤72 hard cap); the UI enforces
  this softly via a counter, not a block.
- Commit with an imperative-mood one-line message (testing follows the verification workflow above —
  targeted while working, full `pnpm test` before a push).
