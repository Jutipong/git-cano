<div align="center">

<img src="build/icons/cano.png" alt="git-cano" width="120" />

# git-cano

**Everyday Git, without the clutter.**

A lightweight, open-source Git GUI for Windows and macOS.<br />
Browse history, stage hunks, manage branches, and commit — all in one calm window.

[![Latest release](https://img.shields.io/github/v/release/Jutipong/git-cano?style=flat-square&color=4f8cff)](https://github.com/Jutipong/git-cano/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/Jutipong/git-cano/total?style=flat-square&color=4f8cff)](https://github.com/Jutipong/git-cano/releases)
[![License](https://img.shields.io/github/license/Jutipong/git-cano?style=flat-square&color=4f8cff)](LICENSE)
[![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS-555?style=flat-square)](#install)

[**Download**](https://github.com/Jutipong/git-cano/releases/latest) · [Features](#features) · [Shortcuts](#keyboard-shortcuts) · [Development](#development) · [Report an issue](https://github.com/Jutipong/git-cano/issues)

</div>

![git-cano overview](docs/screenshots/01-overview.png)

## Highlights

|                            |                                                                                                      |
| -------------------------- | ---------------------------------------------------------------------------------------------------- |
| ⚡ **Fast on big repos**   | Local data renders first, remote tags load in the background, and the commit graph is virtualized.   |
| 🧭 **Everything in reach** | A command palette for repos, branches, actions, and settings — plus rebindable shortcuts.            |
| 🖥️ **A real terminal**     | Tabbed PTY shells per repo that survive tab switches, with Thai-friendly Unicode widths.             |
| 🛟 **Safe by design**      | Timed Undo for risky actions, reflog recovery, and force pushes that lease on the remote tip.        |
| ✨ **AI, if you want it**  | Optional commit messages from OpenCode Go or OpenRouter — generate, auto commit, or commit and push. |
| 🎨 **Six themes**          | Dark, Dark Modern, Light, Light Retro, Win9x, and Win9x Dark.                                        |

## Screenshots

| Commit history                                 | Side-by-side diff                          |
| ---------------------------------------------- | ------------------------------------------ |
| ![Commit graph](docs/screenshots/02-graph.png) | ![Diff view](docs/screenshots/03-diff.png) |

| Terminal                                            | Command palette                                     |
| --------------------------------------------------- | --------------------------------------------------- |
| ![Terminal panel](docs/screenshots/05-terminal.png) | ![Command palette](docs/screenshots/07-palette.png) |

| Conflict resolver                                             | Win9x theme                                         |
| ------------------------------------------------------------- | --------------------------------------------------- |
| ![Conflict resolver](docs/screenshots/06-rebase-conflict.png) | ![Win9x theme](docs/screenshots/08-theme-win9x.png) |

## Install

Download the latest build from **[GitHub Releases](https://github.com/Jutipong/git-cano/releases/latest)**.
git-cano uses your installed Git, so make sure `git` is on your `PATH`.

| Platform              | File                           | Updates               |
| --------------------- | ------------------------------ | --------------------- |
| Windows (x64)         | `git-cano-<version>-setup.exe` | In-app                |
| macOS (Apple Silicon) | `.dmg`                         | Manual, from Releases |

<details>
<summary><b>Windows</b> — SmartScreen warning</summary>

The installer is unsigned, so SmartScreen may warn on first run. Choose **More info → Run anyway**.

</details>

<details>
<summary><b>macOS</b> — first launch</summary>

The `.dmg` is unsigned. Open it, drag **Git Cano** into Applications, then clear the quarantine flag once:

```bash
xattr -cr /Applications/Git\ Cano.app
```

Right-click **Git Cano → Open** the first time you launch it.

</details>

## Features

### Repositories & workspaces

- Open or clone from the welcome screen; keep several repos open as tabs.
- Workspaces group repos and restore their tabs and active repo on startup.
- Jump to any repo across all workspaces from the command palette.
- The working tree is watched, so Changes stays current without a manual refresh.

### History & diffs

- Interactive commit graph with branch/tag chips, author details, and search.
- Solo a branch to focus its history; files that branch never touched fade in Changes.
- Unified or side-by-side diffs with word-level highlights, image diffs, and binary detection.
- Find in a diff, copy either side's full file, or expand a pane to full width and fullscreen.
- Blame lens, blame report, per-file history with line counts, and a reflog viewer.
- Rendered Markdown and JSON previews; PDFs open in your default app.
- Tree or flat file lists, a changed-files / all-files toggle, and ignore rules from the file menu.

### Staging & commits

- Stage whole files or single hunks; discard in one batch.
- Commit and amend with a soft title-length counter.
- Stashes with conflict warnings on apply and pop.

### Branches, tags & remotes

- Create, checkout, delete, merge, rebase, and cherry-pick straight from the graph.
- Switch branches with uncommitted changes: keep, stash, or discard them.
- Interactive rebase (reorder, reword, squash, fixup, edit, drop) and a HEAD-range squash.
- Revert a commit or reset to it (soft or hard), and restore lost work from the reflog.
- Per-line conflict resolver with ours/theirs picks, manual editing, and continue/abort.
- Fetch, pull, and push — with tags, remote tag deletion, and safe force-with-lease.
- SSH keys in **Settings → Remotes**: pick the active key, generate a pair, test it, and copy the public key.

### Terminal

- Built-in panel with a configurable number of shell tabs per repo (4 by default).
- Shells survive repo and workspace switches; tabs can be renamed and reordered.
- Docked strip or full-height overlay, with an optional full-window width.
- Ctrl/Cmd+click a printed URL to open it; inline Sixel/iTerm images and mouse support for TUIs.
- Configurable shell, font, size, and background — independent of the interface.

### AI commit messages _(optional)_

- OpenCode Go or OpenRouter, with a model list scoped to your catalog.
- Generate only, auto commit, or auto commit and push.
- Custom rules for generated messages and optional auto-format before generating.

### Interface

- Six themes, an interface font picker, and a 12–16px UI font size.
- Mini sidebar, configurable commit-graph columns, and date formats.
- Rebindable shortcuts per platform; adjustable update checks, toast duration, and refresh interval.
- A "What's new" changelog with a version list opens after each update.

## Keyboard shortcuts

Press <kbd>?</kbd> inside the app for the full cheat sheet.

<details>
<summary><b>Show all shortcuts</b></summary>

| Action                        | macOS                | Windows              |
| ----------------------------- | -------------------- | -------------------- |
| Command palette               | `Ctrl+P` / `Shift×2` | `Ctrl+P` / `Shift×2` |
| Search commits / find in diff | `⌘F`                 | `Ctrl+F`             |
| Commit                        | `⌘↵`                 | `Ctrl+↵`             |
| Fetch                         | `Ctrl+Shift+↓`       | `Ctrl+Shift+↓`       |
| Pull / Push                   | `Ctrl+↓` / `Ctrl+↑`  | `Ctrl+↓` / `Ctrl+↑`  |
| Open / clone repo             | `Ctrl+O` / `Ctrl+N`  | `Ctrl+O` / `Ctrl+N`  |
| Close tab / terminal          | `Ctrl+W`             | `Ctrl+W`             |
| Mini sidebar                  | `Ctrl+B`             | `Ctrl+B`             |
| Fullscreen diff / preview     | `Alt+Enter`          | `Alt+Enter`          |
| Settings                      | `Ctrl+,`             | `Ctrl+,`             |
| Zoom in / out                 | `⌘=` / `⌘-`          | `Ctrl+=` / `Ctrl+-`  |
| Reset zoom                    | `⌘0`                 | `Ctrl+0`             |
| Show shortcuts                | `?`                  | `?`                  |

**Terminal** — these apply while the terminal panel has focus, except the toggle.

| Action                   | macOS                         | Windows                       |
| ------------------------ | ----------------------------- | ----------------------------- |
| Toggle / focus terminal  | `` Ctrl+` ``                  | `` Ctrl+` ``                  |
| New tab                  | `Ctrl+T`                      | `Ctrl+T`                      |
| Next / previous tab      | `Ctrl+Tab` / `Ctrl+Shift+Tab` | `Ctrl+Tab` / `Ctrl+Shift+Tab` |
| Rename tab               | `Alt+R`                       | `Alt+R`                       |
| Move focus between panes | `Alt+←→↑↓`                    | `Alt+←→↑↓`                    |
| Full height              | `Alt+Enter`                   | `Alt+Enter`                   |
| Close panel              | —                             | `Alt+F4`                      |

Rebind them per platform in **Settings → Shortcuts**.

</details>

## Good to know

- Remote tag status needs an `origin` remote and a network connection; it loads in the background on purpose.
- Cherry-pick and merge refuse to run on a dirty worktree and ask you to commit or stash first.
- Push, pull, fetch, and clone ignore `GIT_CONFIG_*` and `GIT_SSH_COMMAND` exported by other tools and use their own credentials.
- A branch and a tag may share a name; the sidebar keeps each ref unambiguous.

## Development

Requires [Node.js](https://nodejs.org), [pnpm](https://pnpm.io) 12+, and Git on `PATH`.

```bash
pnpm install
pnpm dev
```

| Command          | Description                                   |
| ---------------- | --------------------------------------------- |
| `pnpm dev`       | Dev mode with hot reload                      |
| `pnpm build`     | Production build → `out/`                     |
| `pnpm lint`      | oxlint, TypeScript check, and the style guard |
| `pnpm typecheck` | TypeScript check for both projects            |
| `pnpm test:unit` | Unit tests (Vitest)                           |
| `pnpm test:e2e`  | Build and run Playwright Electron tests       |
| `pnpm test`      | Full gate: lint + typecheck + unit + e2e      |
| `pnpm format`    | Format with oxfmt                             |
| `pnpm dist:win`  | Windows installer → `release/`                |
| `pnpm dist:mac`  | macOS `.dmg` → `release/`                     |

Built with Electron, Vue 3, TypeScript, and [simple-git](https://github.com/steveukx/git-js).

```text
src/
├── main/       # Electron main process and all Git operations
├── preload/    # Secure window.api bridge
├── shared/     # Shared types, model catalog, and lane helpers
└── renderer/   # Vue 3 app: components, Pinia stores, styles
```

Git never runs in the renderer — every call flows `component → window.api → main process → simple-git`.

## Contributing

Bug reports and pull requests are welcome. Please open an [issue](https://github.com/Jutipong/git-cano/issues) first for larger changes,
and run `pnpm test` before sending a PR.

## License

[MIT](LICENSE) © git-cano contributors
