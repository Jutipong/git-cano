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

![git-cano: commit graph, branches, and staged changes](docs/screenshots/overview.png)

## Highlights

|                            |                                                                                                      |
| -------------------------- | ---------------------------------------------------------------------------------------------------- |
| 🔀 **Compare view**        | Both versions of a file in full, side by side, with every change block linked across the gutter.     |
| ⚡ **Fast on big repos**   | Local data renders first, remote tags load in the background, and the commit graph is virtualized.   |
| 🧭 **Everything in reach** | A command palette for repos, branches, actions, and settings — plus rebindable shortcuts.            |
| 🖥️ **A real terminal**     | Group tabs of split PTY shells per repo that survive tab switches, with Thai-friendly Unicode widths. |
| 🛟 **Safe by design**      | Timed Undo for risky actions, reflog recovery, and force pushes that lease on the remote tip.        |
| ✨ **AI, if you want it**  | Optional commit messages from OpenCode Go or OpenRouter — generate, auto commit, or commit and push. |
| 🎨 **Six themes**          | Dark, Dark Modern, Light, Light Retro, Win9x, and Win9x Dark.                                        |

## Screenshots

<table>
  <tr>
    <td colspan="2">
      <img src="docs/screenshots/compare.png" alt="Compare view: old and new file in full, with change blocks linked across the gutter" />
      <p align="center"><b>Compare view</b><br /><sub>Read both versions in full — ribbons connect each change block to its counterpart</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/diff.png" alt="Side-by-side diff of a working-tree file" />
      <p align="center"><b>Side-by-side diff</b><br /><sub>Word-level highlights, minimap, and hunk navigation</sub></p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/conflict.png" alt="Conflict resolver with ours, theirs, and merged output" />
      <p align="center"><b>Conflict resolver</b><br /><sub>Pick ours, theirs, or both — per conflict or per line</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/rebase.png" alt="Interactive rebase dialog with plan and result preview" />
      <p align="center"><b>Interactive rebase</b><br /><sub>Reorder, squash, or drop — and preview the result first</sub></p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/file-history.png" alt="File history with line counts per commit" />
      <p align="center"><b>File history</b><br /><sub>Every commit that touched a file, with line counts</sub></p>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/terminal.png" alt="Built-in terminal panel under the commit graph" />
      <p align="center"><b>Built-in terminal</b><br /><sub>Tabbed shells per repo, docked or full height</sub></p>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/palette.png" alt="Command palette" />
      <p align="center"><b>Command palette</b><br /><sub>Repos, branches, actions, and settings from one box</sub></p>
    </td>
  </tr>
</table>

<details>
<summary><b>Themes</b> — six built in</summary>
<br />

<table>
  <tr>
    <td width="33%" align="center"><img src="docs/screenshots/overview.png" alt="Dark theme" /><br /><sub>Dark</sub></td>
    <td width="33%" align="center"><img src="docs/screenshots/theme-dark-modern.png" alt="Dark Modern theme" /><br /><sub>Dark Modern</sub></td>
    <td width="33%" align="center"><img src="docs/screenshots/theme-win9x-dark.png" alt="Win9x Dark theme" /><br /><sub>Win9x Dark</sub></td>
  </tr>
  <tr>
    <td width="33%" align="center"><img src="docs/screenshots/theme-light.png" alt="Light theme" /><br /><sub>Light</sub></td>
    <td width="33%" align="center"><img src="docs/screenshots/theme-light-retro.png" alt="Light Retro theme" /><br /><sub>Light Retro</sub></td>
    <td width="33%" align="center"><img src="docs/screenshots/theme-win9x.png" alt="Win9x theme" /><br /><sub>Win9x</sub></td>
  </tr>
</table>

</details>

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
- Inline, side-by-side, or Compare diffs with word-level highlights, image diffs, and binary detection.
- Compare view shows both versions in full and links each change block across the gutter.
- Find in a diff, copy either side's full file, or expand a pane to full width and fullscreen.
- Blame lens, blame report, per-file history with line counts, and a reflog viewer.
- Rendered Markdown and JSON previews; PDFs open in your default app.
- Tree or flat file lists, a changed-files / all-files toggle, and ignore rules from the file menu.
- Show ignored files in their own foldable, resizable box; reveal any file in Explorer or Finder from its menu.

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

- Built-in panel with a configurable number of shells per repo (6 by default) and group tabs that hold split panes.
- Drag a tab onto a pane edge to create or join a group tab; drag a pane chip to move it or swap panes inside its group.
- Shells survive repo and workspace switches; tabs take the running program's title and can be renamed and reordered.
- Docked strip or full-height overlay, with an optional full-window width.
- Ctrl/Cmd+click a printed URL to open it; inline Sixel/iTerm images and mouse support for TUIs.
- Configurable shell, font, size, and background — independent of the interface.

### AI commit messages _(optional)_

- OpenCode Go or OpenRouter, with a model list scoped to your catalog.
- Generate only, auto commit, or auto commit and push.
- Custom rules for generated messages.

### Interface

- Six themes, an interface font picker, and a 12–16px UI font size.
- Mini sidebar, configurable commit-graph columns, and date formats.
- Rebindable shortcuts per platform; adjustable update checks, toast duration, and refresh interval.
- CPU or GPU rendering on Windows (CPU by default).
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
| Fetch / pull / push (aliases) | `Ctrl+Shift+F/L/P`   | `Ctrl+Shift+F/L/P`   |
| Open / clone repo             | `Ctrl+O` / `Ctrl+N`  | `Ctrl+O` / `Ctrl+N`  |
| Close tab / terminal          | `Ctrl+W`             | `Ctrl+W`             |
| Mini sidebar                  | `Ctrl+B`             | `Ctrl+B`             |
| Fullscreen diff / preview     | `Alt+Enter`          | `Alt+Enter`          |
| Settings                      | `Ctrl+,`             | `Ctrl+,`             |
| Zoom in / out                 | `⌘=` / `⌘-`          | `Ctrl+=` / `Ctrl+-`  |
| Reset zoom                    | `⌘0`                 | `Ctrl+0`             |
| Show shortcuts                | `?`                  | `?`                  |

**Terminal** — these apply while the terminal panel has focus, except the toggle.

| Action                   | macOS                         | Windows                        |
| ------------------------ | ----------------------------- | ------------------------------ |
| Toggle / focus terminal  | `` Ctrl+` ``                  | `` Ctrl+` ``                   |
| New tab                  | `Ctrl+T`                      | `Ctrl+T`                       |
| Next / previous tab      | `Ctrl+Tab` / `Ctrl+Shift+Tab` | `Ctrl+Tab` / `Ctrl+Shift+Tab`  |
| Rename tab               | `Alt+R`                       | `Alt+R`                        |
| Rename terminal in split | `Shift+Alt+R`                 | `Shift+Alt+R`                  |
| Move focus between panes | `Alt+←→↑↓`                    | `Alt+←→↑↓`                     |
| Full height              | `Alt+Enter`                   | `Alt+Enter`                    |
| Terminal text size       | `⌘=` / `⌘-` / `⌘0`            | `Ctrl+=` / `Ctrl+-` / `Ctrl+0` |
| Close panel              | —                             | `Alt+F4`                       |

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
| `pnpm dev`       | Dev mode with hot reload (port 5273)          |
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
