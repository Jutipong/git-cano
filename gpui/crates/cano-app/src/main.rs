// Prevents an additional console window on Windows in release builds — do not remove.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! git-cano GPUI shell. The app is built up in phases (docs/gpui.md §8); this entry point already wires the pieces
//! every phase needs: the rebase-editor headless mode, the file logger, the one-time Electron import, the shared
//! tokio runtime, and the main window.

mod graph;
mod icons;
mod runtime;
mod state;
mod theme;
mod ui;
mod views;

use std::sync::Arc;

use gpui::prelude::*;
use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size};
use gpui_platform::application;

use state::feedback::Feedback;
use state::repo::RepoStore;
use state::workspace::Workspaces;
use views::{RootDeps, RootView};

fn main() {
    // git runs this same binary as the interactive-rebase editor (`GIT_SEQUENCE_EDITOR` / `GIT_EDITOR`): handle that and exit
    // before any window or runtime starts (mirrors `src-tauri/src/main.rs`).
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some(cano_core::git::merge::REBASE_EDITOR_FLAG) {
        std::process::exit(cano_core::git::merge::run_rebase_editor(
            args.get(2).map(String::as_str),
        ));
    }

    let data_dir = cano_core::settings::data_dir();
    cano_core::logger::init(&data_dir, env!("CARGO_PKG_VERSION"));
    // First run after switching from the Electron build: bring its config files over (copy only, once).
    if let Some(from) = cano_core::migrate::source_dir() {
        let imported = cano_core::migrate::import(&from, &data_dir);
        if !imported.is_empty() {
            log::info!(target: "app", "imported from the Electron build: {}", imported.join(", "));
        }
    }
    // Renderer localStorage (ui/workspace) -> ui.json/workspace.json, once, copy only.
    let imported_ls = state::import_local_storage(&data_dir);
    if !imported_ls.is_empty() {
        log::info!(target: "app", "imported localStorage from the Electron build: {}", imported_ls.join(", "));
    }
    // Warm the shared runtime so its threads exist before the first view asks for work.
    let _ = runtime::runtime();

    application()
        .with_assets(ui::icon::EmbeddedAssets)
        .run(move |cx: &mut App| {
            let data_dir = data_dir.clone();
            let settings = state::UiSettings::load(data_dir.clone());
            theme::resolve_font_stacks(cx);
            cx.set_global(theme::ThemeGlobal(theme::Theme::new(settings.theme_name())));
            views::actions::rebind_all_keys(cx, &settings.shortcut_overrides);

            // Backend core state (repo registry, caches, undo journal) + the store entities.
            let saved = cano_core::settings::read(&data_dir);
            let core = Arc::new(cano_core::state::AppState::default());
            core.set_status_accelerators(saved.status_accelerators == Some(true));
            core.set_worktree_watcher(saved.worktree_watcher != Some(false));
            let (watch_tx, watch_rx) = futures::channel::mpsc::unbounded();
            let repos = cx.new(|_| RepoStore::new(core.clone(), watch_tx));
            let ui_entity = cx.new(|_| settings.clone());
            let workspaces_entity = cx.new(|_| Workspaces::load(data_dir.clone()));
            let feedback_entity = cx.new(|_| Feedback::default());
            let updater_entity = cx.new(|cx| {
                state::updater::UpdaterStore::new(
                    cx,
                    state::updater::UpdaterDeps {
                        feedback: feedback_entity.clone(),
                    },
                )
            });
            let menu_entity = cx.new(|cx| ui::menu::ContextMenu::new(cx));
            let core_terminals = Arc::new(cano_core::terminal::Terminals::default());
            // Shells must never outlive the app (the panel's kill-all rule).
            {
                let terminals_for_quit = core_terminals.clone();
                cx.on_app_quit(move |_cx| {
                    let terminals = terminals_for_quit.clone();
                    async move {
                        terminals.dispose_all();
                    }
                })
                .detach();
            }
            let terminals_entity = cx.new(|cx| {
                state::terminal::TerminalsStore::new(
                    cx,
                    state::terminal::TerminalsDeps {
                        core: core_terminals.clone(),
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                    },
                )
            });
            let settings_entity = cx.new(|cx| {
                views::settings::SettingsModal::new(
                    cx,
                    views::settings::SettingsDeps {
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                        core: core.clone(),
                        data_dir: data_dir.clone(),
                        repos: repos.clone(),
                        updater: updater_entity.clone(),
                    },
                )
            });
            let graph_settings_entity = cx.new(|cx| {
                views::graph_settings::GraphSettingsModal::new(
                    cx,
                    views::graph_settings::GraphSettingsDeps {
                        ui: ui_entity.clone(),
                        repos: repos.clone(),
                    },
                )
            });
            let reflog_entity = cx.new(|cx| {
                views::reflog::ReflogModal::new(
                    cx,
                    views::reflog::ReflogDeps {
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                    },
                )
            });
            let graph_entity = cx.new(|cx| {
                views::graph::GraphView::new(
                    cx,
                    views::graph::GraphDeps {
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                        core: core.clone(),
                        menu: menu_entity.clone(),
                        terminals: terminals_entity.clone(),
                        graph_settings: graph_settings_entity.clone(),
                    },
                )
            });
            let squash_entity = cx.new(|cx| {
                views::squash::SquashModal::new(
                    cx,
                    views::squash::SquashDeps {
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                        core: core.clone(),
                        graph: graph_entity.clone(),
                    },
                )
            });
            graph_entity.update(cx, |graph, _| graph.set_squash(squash_entity.clone()));
            let rebase_entity = cx.new(|cx| {
                views::rebase::RebaseEditor::new(
                    cx,
                    views::rebase::RebaseDeps {
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                        core: core.clone(),
                        graph: graph_entity.clone(),
                    },
                )
            });
            let changelog_entity = cx.new(|cx| {
                views::changelog::ChangelogModal::new(
                    cx,
                    views::changelog::ChangelogDeps {
                        ui: ui_entity.clone(),
                        updater: updater_entity.clone(),
                    },
                )
            });
            let preview_entity = cx.new(|cx| {
                views::preview::FilePreview::new(
                    cx,
                    views::preview::PreviewDeps {
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                    },
                )
            });
            let blame_entity = cx.new(|cx| {
                views::blame::BlameModal::new(
                    cx,
                    views::blame::BlameDeps {
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                        graph: graph_entity.clone(),
                    },
                )
            });
            let history_entity = cx.new(|cx| {
                views::history::FileHistoryModal::new(
                    cx,
                    views::history::HistoryDeps {
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                    },
                )
            });
            let diff_entity = cx.new(|cx| {
                views::diff::DiffView::new(
                    cx,
                    views::diff::DiffDeps {
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                        preview: preview_entity.clone(),
                        blame: blame_entity.clone(),
                        history: history_entity.clone(),
                    },
                )
            });
            let conflict_entity = cx.new(|cx| {
                views::conflict::ConflictView::new(
                    cx,
                    views::conflict::ConflictDeps {
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                    },
                )
            });
            let changes_entity = cx.new(|cx| {
                views::changes::ChangesPanel::new(
                    cx,
                    views::changes::ChangesDeps {
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                        core: core.clone(),
                        data_dir: data_dir.clone(),
                        graph: graph_entity.clone(),
                        diff: diff_entity.clone(),
                        preview: preview_entity.clone(),
                        blame: blame_entity.clone(),
                        history: history_entity.clone(),
                        conflict: conflict_entity.clone(),
                        menu: menu_entity.clone(),
                    },
                )
            });
            let palette_entity = cx.new(|cx| {
                views::palette::CommandPalette::new(
                    cx,
                    views::palette::PaletteDeps {
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        workspaces: workspaces_entity.clone(),
                        feedback: feedback_entity.clone(),
                        graph: graph_entity.clone(),
                        changes: changes_entity.clone(),
                        terminals: terminals_entity.clone(),
                        settings: settings_entity.clone(),
                        reflog: reflog_entity.clone(),
                        core: core.clone(),
                        data_dir: data_dir.clone(),
                    },
                )
            });
            let sidebar_entity = cx.new(|cx| {
                views::sidebar::SidebarView::new(
                    cx,
                    views::sidebar::SidebarDeps {
                        repos: repos.clone(),
                        ui: ui_entity.clone(),
                        feedback: feedback_entity.clone(),
                        data_dir: data_dir.clone(),
                        graph: graph_entity.clone(),
                        changes: changes_entity.clone(),
                        menu: menu_entity.clone(),
                        rebase: rebase_entity.clone(),
                        updater: updater_entity.clone(),
                    },
                )
            });

            // Restore the active workspace's repo tabs (statuses load in the root view).
            let session = {
                let workspaces = workspaces_entity.read(cx);
                workspaces
                    .session(&workspaces.active.clone())
                    .cloned()
                    .unwrap_or_default()
            };
            repos.update(cx, |repos, _| repos.restore_session(&session));

            let bounds = Bounds::centered(None, size(px(1400.0), px(900.0)), cx);
            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    // Same title and minimum size as the Electron window (`src/main/index.ts`).
                    titlebar: Some(TitlebarOptions { title: Some("Git Cano".into()), ..Default::default() }),
                    window_min_size: Some(size(px(1000.0), px(600.0))),
                    ..Default::default()
                },
                move |_, cx| {
                    let deps = RootDeps {
                        ui: ui_entity.clone(),
                        workspaces: workspaces_entity.clone(),
                        repos: repos.clone(),
                        feedback: feedback_entity.clone(),
                        graph: graph_entity.clone(),
                        changes: changes_entity.clone(),
                        sidebar: sidebar_entity.clone(),
                        conflict: conflict_entity.clone(),
                        menu: menu_entity.clone(),
                        terminals: terminals_entity.clone(),
                        settings: settings_entity.clone(),
                        graph_settings: graph_settings_entity.clone(),
                        reflog: reflog_entity.clone(),
                        squash: squash_entity.clone(),
                        palette: palette_entity.clone(),
                        rebase: rebase_entity.clone(),
                        changelog: changelog_entity.clone(),
                        updater: updater_entity.clone(),
                        diff: diff_entity.clone(),
                        preview: preview_entity.clone(),
                        blame: blame_entity.clone(),
                        history: history_entity.clone(),
                        core: core.clone(),
                        data_dir: data_dir.clone(),
                        watcher_events: watch_rx,
                        restore_paths: session.paths.clone(),
                        restore_active: session.active,
                    };
                    cx.new(|cx| RootView::new(cx, deps))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
