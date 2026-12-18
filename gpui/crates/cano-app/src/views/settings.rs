//! Settings modal (`ToolsModal.vue` + `settings/*`): 860×620 card with a
//! 196px left nav (General · Appearance · Remotes · AI · Terminal ·
//! Shortcuts), one scrolling pane per tab and the shared footer
//! ("Changes apply instantly" + per-tab Reset behind confirm). Every control
//! writes through immediately like the Vue store.
//!
//! Deviations recorded in `docs/gpui-progress.md`: no theme picker (dark
//! only), no CPU/GPU rendering row (the GPUI renderer has no such switch),
//! no font-installed detection, shortcut rebinds apply on next launch
//! (bindings are registered once at startup).

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use gpui::prelude::*;
use gpui::{
    App, ClickEvent, Context, Div, Entity, FocusHandle, Hsla, IntoElement, KeyDownEvent, Render,
    SharedString, Stateful, Window, div, px,
};

use cano_core::state::AppState as CoreState;

use crate::runtime;
use crate::state::feedback::{ConfirmAction, Feedback, SettingsTabKind, ToastKind};
use crate::state::repo::RepoStore;
use crate::state::shortcuts::{self, CustomShortcutId, ShortcutPlatform};
use crate::state::updater::{UpdateStatus, status_text};
use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};
use crate::ui::icon::icon;
use crate::ui::text_input::TextInput;
use crate::views::terminal_view::parse_terminal_font;

/// Primary family of a font stack string (first entry, quotes stripped).
fn primary_font(stack: &str) -> String {
    stack
        .split(',')
        .next()
        .unwrap_or("")
        .trim()
        .trim_matches('\'')
        .trim_matches('"')
        .to_string()
}

/// Builds the stored stack for a preset/custom primary: preset + platform Thai fallback.
fn terminal_font_stack(primary: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("'{primary}', Menlo, 'Thonburi', monospace")
    } else {
        format!("'{primary}', 'Leelawadee UI', monospace")
    }
}

fn parse_terminal_font_pub(stack: &str) -> gpui::Font {
    parse_terminal_font(stack)
}

fn parse_hex_color(hex: &str) -> Option<Hsla> {
    let bytes = hex.strip_prefix('#')?;
    if bytes.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(bytes, 16).ok()?;
    Some(theme::hsla((v << 8) | 0xff))
}

/// GPUI keystroke → canonical combo string ("Ctrl+Shift+ArrowDown" shape).
fn canonical_combo(ev: &KeyDownEvent) -> String {
    let ks = &ev.keystroke;
    let mut parts: Vec<String> = Vec::new();
    if ks.modifiers.control || ks.modifiers.platform {
        parts.push("Ctrl".to_string());
    }
    if ks.modifiers.shift {
        parts.push("Shift".to_string());
    }
    if ks.modifiers.alt {
        parts.push("Alt".to_string());
    }
    let main = match ks.key.as_str() {
        "up" => "ArrowUp".to_string(),
        "down" => "ArrowDown".to_string(),
        "left" => "ArrowLeft".to_string(),
        "right" => "ArrowRight".to_string(),
        "enter" => "Enter".to_string(),
        "escape" => "Escape".to_string(),
        "tab" => "Tab".to_string(),
        "space" => "Space".to_string(),
        "backspace" => "Backspace".to_string(),
        other if other.chars().count() == 1 => other.to_uppercase(),
        other => other.to_string(),
    };
    parts.push(main);
    parts.join("+")
}

pub struct SettingsDeps {
    pub ui: Entity<UiSettings>,
    pub feedback: Entity<Feedback>,
    pub core: Arc<CoreState>,
    pub data_dir: PathBuf,
    pub repos: Entity<RepoStore>,
    pub updater: Entity<crate::state::updater::UpdaterStore>,
}

pub struct SettingsModal {
    pub(crate) ui: Entity<UiSettings>,
    pub(crate) feedback: Entity<Feedback>,
    pub(crate) core: Arc<CoreState>,
    pub(crate) data_dir: PathBuf,
    pub(crate) repos: Entity<RepoStore>,
    pub(crate) updater: Entity<crate::state::updater::UpdaterStore>,
    open: bool,
    tab: SettingsTabKind,
    focus_handle: FocusHandle,
    /// Wired by RootView after construction (the Shortcuts tab's
    /// "All shortcuts" button opens the standalone shortcuts modal).
    pub on_show_shortcuts: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    /// Wired by RootView (the Updates row's "What's new" button).
    pub on_show_changelog: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    // Remotes tab draft state.
    origin_input: Entity<TextInput>,
    origin_loaded: bool,
    has_origin: bool,
    remote_testing: bool,
    auth_sub: String,
    ssh_keys: Vec<cano_core::auth::SshKeyInfo>,
    ssh_selected: Option<String>,
    ssh_test_result: Option<(bool, String)>,
    ssh_gen_open: bool,
    ssh_gen_name: Entity<TextInput>,
    ssh_gen_comment: Entity<TextInput>,
    ssh_gen_passphrase: Entity<TextInput>,
    pat_input: Entity<TextInput>,
    github_user: Option<cano_core::auth::GithubUser>,
    auth_busy: bool,
    // AI tab draft state (loaded on tab show, saved explicitly).
    ai_provider: String,
    ai_token: Entity<TextInput>,
    ai_model_query: Entity<TextInput>,
    ai_model: String,
    ai_models: Vec<cano_core::ai::GoModel>,
    ai_instructions: Entity<TextInput>,
    ai_connecting: bool,
    ai_connect_result: Option<(bool, String)>,
    ai_testing: bool,
    ai_test_result: Option<(bool, String)>,
    // Terminal tab.
    term_font_input: Entity<TextInput>,
    // Shortcuts tab recording state.
    recording: Option<(CustomShortcutId, ShortcutPlatform)>,
    record_error: Option<String>,
}

fn text_input(cx: &mut Context<SettingsModal>, placeholder: &str, multiline: bool, password: bool) -> Entity<TextInput> {
    let input = cx.new(|cx| {
        let mut input = TextInput::new(cx, placeholder, String::new(), multiline);
        input.password = password;
        input
    });
    cx.observe(&input, |_, _, cx| cx.notify()).detach();
    input
}

impl SettingsModal {
    pub fn new(cx: &mut Context<Self>, deps: SettingsDeps) -> SettingsModal {
        // The Updates row shows live check/download progress.
        cx.observe(&deps.updater, |_, _, cx| cx.notify()).detach();
        SettingsModal {
            ui: deps.ui,
            feedback: deps.feedback,
            core: deps.core,
            data_dir: deps.data_dir,
            repos: deps.repos,
            updater: deps.updater,
            open: false,
            tab: SettingsTabKind::General,
            focus_handle: cx.focus_handle(),
            on_show_shortcuts: None,
            on_show_changelog: None,
            origin_input: text_input(cx, "https://github.com/user/repo.git", false, false),
            origin_loaded: false,
            has_origin: false,
            remote_testing: false,
            auth_sub: "ssh".to_string(),
            ssh_keys: Vec::new(),
            ssh_selected: None,
            ssh_test_result: None,
            ssh_gen_open: false,
            ssh_gen_name: text_input(cx, "id_ed25519", false, false),
            ssh_gen_comment: text_input(cx, "you@example.com", false, false),
            ssh_gen_passphrase: text_input(cx, "Optional passphrase", false, true),
            pat_input: text_input(cx, "ghp_…", false, true),
            github_user: None,
            auth_busy: false,
            ai_provider: "opencode-go".to_string(),
            ai_token: text_input(cx, "opencode token", false, true),
            ai_model_query: text_input(cx, "Search models", false, false),
            ai_model: String::new(),
            ai_models: Vec::new(),
            ai_instructions: text_input(cx, "e.g. Always include a scope like (api) or (ui). Use Thai for the description.", true, false),
            ai_connecting: false,
            ai_connect_result: None,
            ai_testing: false,
            ai_test_result: None,
            term_font_input: text_input(cx, "e.g. Fira Code", false, false),
            recording: None,
            record_error: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens on `tab` (None = General — the Vue one-shot deep-link is cleared
    /// on close, so a plain open never resumes the last picked tab).
    pub fn open(&mut self, tab: Option<SettingsTabKind>, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab.unwrap_or(SettingsTabKind::General);
        self.open = true;
        self.on_tab_shown(window, cx);
        let handle = self.focus_handle.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    pub fn open_tab(&mut self, tab: SettingsTabKind, window: &mut Window, cx: &mut Context<Self>) {
        self.open(Some(tab), window, cx);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.open = false;
        self.tab = SettingsTabKind::General;
        cx.notify();
    }

    fn on_tab_shown(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.on_tab_shown_deferred(cx);
    }

    fn toast(&self, cx: &mut Context<Self>, message: impl Into<String>, kind: Option<ToastKind>) {
        let feedback = self.feedback.clone();
        feedback.update(cx, |fb, cx| {
            fb.notify(message, kind);
            cx.notify();
        });
        cx.notify();
    }

    fn error_toast(&self, cx: &mut Context<Self>, message: String) {
        let feedback = self.feedback.clone();
        feedback.update(cx, |fb, cx| {
            fb.notify_error(message);
            cx.notify();
        });
        cx.notify();
    }

    // ---- Remotes tab ----

    fn load_remotes(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.repos.read(cx).active_path() else { return };
        let _data_dir = self.data_dir.clone();
        let rx = runtime::core_task(async move {
            let remotes = cano_core::git::remotes::list_remotes(&repo).await;
            Ok::<_, String>(remotes)
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Ok(remotes))) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    view.origin_loaded = true;
                    view.has_origin = remotes.iter().any(|r| r.name == "origin");
                    let url = remotes
                        .iter()
                        .find(|r| r.name == "origin")
                        .map(|r| r.url.clone())
                        .unwrap_or_default();
                    let input = view.origin_input.clone();
                    input.update(cx, |i, cx| i.set_value_programmatic(url, cx));
                    cx.notify();
                });
            }
        })
        .detach();
        // Auth state is local files — read synchronously.
        let cfg = cano_core::auth::get_config(&self.data_dir);
        self.ssh_keys = cano_core::auth::list_ssh_keys(&self.data_dir);
        self.ssh_selected = if cfg.ssh_key_path.is_empty() {
            None
        } else {
            Some(cfg.ssh_key_path.clone())
        };
        self.github_user = cano_core::auth::github_status(&self.data_dir);
        if !cfg.github_token.trim().is_empty() && self.github_user.is_some() {
            // Keep the SSH sub-tab default like Vue (authSub starts 'ssh').
        }
    }

    fn save_origin(&mut self, cx: &mut Context<Self>) {
        let Some(repo) = self.repos.read(cx).active_path() else { return };
        let url = self.origin_input.read(cx).value().trim().to_string();
        if url.is_empty() {
            return;
        }
        let has_origin = self.has_origin;
        let task_repo = repo.clone();
        let rx = runtime::core_task(async move {
            if has_origin {
                cano_core::git::remotes::set_remote_url(&task_repo, "origin", &url).await
            } else {
                cano_core::git::remotes::add_remote(&task_repo, "origin", &url).await
            }
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match &result {
                    Ok(Ok(())) => {
                        view.has_origin = true;
                        view.toast(cx, if has_origin { "origin URL saved" } else { "Remote origin added" }, Some(ToastKind::Success));
                        let auth = cano_core::auth::auth_git_env(&view.data_dir.clone());
                        view.repos.update(cx, |repos, cx| repos.ensure_refs(cx, auth));
                    }
                    Ok(Err(e)) => view.error_toast(cx, e.clone()),
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn test_origin_url(&mut self, cx: &mut Context<Self>) {
        if self.remote_testing {
            return;
        }
        let url = self.origin_input.read(cx).value().trim().to_string();
        if url.is_empty() {
            return;
        }
        self.remote_testing = true;
        cx.notify();
        let auth = cano_core::auth::auth_git_env(&self.data_dir.clone());
        let rx = runtime::core_task(async move {
            Ok::<_, String>(cano_core::git::remotes::test_remote_url(&url, &auth).await)
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.remote_testing = false;
                if let Ok(Ok(res)) = &result {
                    if res.ok {
                        view.toast(cx, res.message.clone(), Some(ToastKind::Success));
                    } else {
                        view.error_toast(cx, res.message.clone());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_ssh_key(&mut self, cx: &mut Context<Self>, path: Option<String>) {
        let mut cfg = cano_core::auth::get_config(&self.data_dir);
        cfg.ssh_key_path = path.clone().unwrap_or_default();
        match cano_core::auth::save_config(&self.data_dir, cfg) {
            Ok(_) => {
                self.ssh_selected = path;
                self.ssh_test_result = None;
                cx.notify();
            }
            Err(e) => self.error_toast(cx, e),
        }
    }

    fn delete_ssh_key(&mut self, cx: &mut Context<Self>, path: String) {
        match cano_core::auth::delete_ssh_key(&self.data_dir, &path) {
            Ok(keys) => {
                self.ssh_keys = keys;
                if self.ssh_selected.as_deref() == Some(path.as_str()) {
                    self.ssh_selected = None;
                }
                self.toast(cx, "SSH key deleted", Some(ToastKind::Success));
            }
            Err(e) => self.error_toast(cx, e),
        }
        cx.notify();
    }

    fn test_ssh_key(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.ssh_selected.clone() else { return };
        let url = self.origin_input.read(cx).value().trim().to_string();
        let host = cano_core::git::remotes::ssh_host_from_url(&url).unwrap_or_else(|| "github.com".to_string());
        self.ssh_test_result = None;
        cx.notify();
        let rx = runtime::core_task(async move {
            Ok::<_, String>(cano_core::auth::test_ssh_key(&path, &host).await)
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(result)) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    view.ssh_test_result = Some((result.ok, result.message.clone()));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn generate_ssh_key(&mut self, cx: &mut Context<Self>) {
        let name = self.ssh_gen_name.read(cx).value().trim().to_string();
        let comment = self.ssh_gen_comment.read(cx).value().trim().to_string();
        let passphrase = self.ssh_gen_passphrase.read(cx).value().trim().to_string();
        let data_dir = self.data_dir.clone();
        let rx = runtime::core_task(async move {
            let result = cano_core::auth::generate_ssh_key(&name, &comment, (!passphrase.is_empty()).then_some(passphrase.as_str()));
            Ok::<_, String>((result, cano_core::auth::list_ssh_keys(&data_dir)))
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                match &result {
                    Ok(Ok((Ok(key), keys))) => {
                        view.ssh_keys = keys.iter().map(|k| cano_core::auth::SshKeyInfo {
                            name: k.name.clone(),
                            public_key_path: k.public_key_path.clone(),
                            private_key_path: k.private_key_path.clone(),
                            public_key: k.public_key.clone(),
                            fingerprint: k.fingerprint.clone(),
                            active: k.active,
                        }).collect();
                        view.ssh_gen_open = false;
                        view.select_ssh_key(cx, Some(key.private_key_path.clone()));
                        view.toast(cx, "SSH key created and selected", Some(ToastKind::Success));
                    }
                    Ok(Ok((Err(e), _))) => view.error_toast(cx, e.clone()),
                    _ => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn verify_github(&mut self, cx: &mut Context<Self>) {
        if self.auth_busy {
            return;
        }
        let token = self.pat_input.read(cx).value().trim().to_string();
        if token.is_empty() {
            self.error_toast(cx, "Enter a token first".into());
            return;
        }
        self.auth_busy = true;
        cx.notify();
        let data_dir = self.data_dir.clone();
        let rx = runtime::core_task(async move {
            let user = cano_core::auth::verify_github_token(&data_dir, &token).await?;
            let mut cfg = cano_core::auth::get_config(&data_dir);
            cfg.github_token = token;
            cano_core::auth::save_config(&data_dir, cfg)?;
            Ok::<_, String>(user)
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.auth_busy = false;
                match &result {
                    Ok(Ok(user)) => {
                        view.github_user = Some(user.clone());
                        view.toast(cx, "Signed in to GitHub", Some(ToastKind::Success));
                    }
                    Ok(Err(e)) => view.error_toast(cx, e.clone()),
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn sign_out_github(&mut self, cx: &mut Context<Self>) {
        let mut cfg = cano_core::auth::get_config(&self.data_dir);
        cfg.github_token = String::new();
        if let Err(e) = cano_core::auth::save_config(&self.data_dir, cfg) {
            self.error_toast(cx, e);
            return;
        }
        self.github_user = None;
        cx.notify();
    }

    // ---- AI tab ----

    fn provider_cfg(&self, provider: &str) -> (String, String, Vec<cano_core::ai::GoModel>) {
        let cfg = cano_core::ai::get_config(&self.data_dir);
        let p = if provider == "openrouter" { &cfg.openrouter } else { &cfg.opencode_go };
        (p.token.clone(), p.model_id.clone(), p.models.clone())
    }

    fn load_ai_draft(&mut self, cx: &mut Context<Self>) {
        let cfg = cano_core::ai::get_config(&self.data_dir);
        self.ai_provider = if cfg.provider.is_empty() { "opencode-go".to_string() } else { cfg.provider.clone() };
        let (token, model, models) = self.provider_cfg(&self.ai_provider.clone());
        self.ai_token.update(cx, |i, cx| i.set_value_programmatic(token, cx));
        self.ai_model_query.update(cx, |i, cx| i.set_value_programmatic(model.clone(), cx));
        self.ai_model = model;
        self.ai_models = models;
        self.ai_instructions
            .update(cx, |i, cx| i.set_value_programmatic(cfg.commit_instructions.clone(), cx));
        self.ai_connect_result = None;
        self.ai_test_result = None;
        cx.notify();
    }

    fn switch_ai_provider(&mut self, cx: &mut Context<Self>, provider: &str) {
        self.ai_provider = provider.to_string();
        let (token, model, models) = self.provider_cfg(provider);
        self.ai_token.update(cx, |i, cx| i.set_value_programmatic(token, cx));
        self.ai_model_query.update(cx, |i, cx| i.set_value_programmatic(model.clone(), cx));
        self.ai_model = model;
        self.ai_models = models;
        self.ai_connect_result = None;
        self.ai_test_result = None;
        cx.notify();
    }

    fn ai_get_models(&mut self, cx: &mut Context<Self>) {
        if self.ai_connecting {
            return;
        }
        let token = self.ai_token.read(cx).value().trim().to_string();
        if token.is_empty() {
            self.ai_connect_result = Some((false, "Enter a token first".into()));
            cx.notify();
            return;
        }
        self.ai_connecting = true;
        self.ai_connect_result = None;
        cx.notify();
        let data_dir = self.data_dir.clone();
        let provider = self.ai_provider.clone();
        let rx = runtime::core_task(async move {
            cano_core::ai::list_models(&data_dir, &provider, &token).await
        });
        cx.spawn(async move |this, cx| {
            let result = rx.await;
            let _ = this.update(cx, |view, cx| {
                view.ai_connecting = false;
                match &result {
                    Ok(Ok(models)) => {
                        view.ai_models = models.clone();
                        if !models.iter().any(|m| m.id == view.ai_model)
                            && let Some(first) = models.first()
                        {
                            view.ai_model = first.id.clone();
                            let q = view.ai_model_query.clone();
                            q.update(cx, |i, cx| i.set_value_programmatic(first.id.clone(), cx));
                        }
                        view.ai_connect_result = Some((true, format!("{} models loaded", models.len())));
                    }
                    Ok(Err(e)) => {
                        view.ai_connect_result = Some((false, e.clone()));
                    }
                    Err(_) => {}
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn ai_save(&mut self, cx: &mut Context<Self>) {
        let mut cfg = cano_core::ai::get_config(&self.data_dir);
        let token = self.ai_token.read(cx).value().trim().to_string();
        let model = self.ai_model.trim().to_string();
        let instructions: String = self
            .ai_instructions
            .read(cx)
            .value()
            .chars()
            .take(2000)
            .collect();
        let slot = if self.ai_provider == "openrouter" {
            &mut cfg.openrouter
        } else {
            &mut cfg.opencode_go
        };
        slot.token = token;
        slot.model_id = model;
        if !self.ai_models.is_empty() {
            slot.models = self.ai_models.clone();
        }
        cfg.provider = self.ai_provider.clone();
        cfg.commit_instructions = instructions;
        match cano_core::ai::save_config(&self.data_dir, cfg) {
            Ok(()) => self.toast(cx, "AI settings saved", Some(ToastKind::Success)),
            Err(e) => self.error_toast(cx, e),
        }
    }

    fn ai_test(&mut self, cx: &mut Context<Self>) {
        if self.ai_testing {
            return;
        }
        let token = self.ai_token.read(cx).value().trim().to_string();
        let model = self.ai_model.trim().to_string();
        if token.is_empty() || model.is_empty() {
            self.ai_test_result = Some((false, "Enter both a token and a model-id first".into()));
            cx.notify();
            return;
        }
        self.ai_testing = true;
        self.ai_test_result = None;
        cx.notify();
        let provider = self.ai_provider.clone();
        let version = env!("CARGO_PKG_VERSION").to_string();
        let rx = runtime::core_task(async move {
            Ok::<_, String>(cano_core::ai::test_connection(&version, &provider, &token, &model).await)
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(result)) = rx.await {
                let _ = this.update(cx, |view, cx| {
                    view.ai_testing = false;
                    view.ai_test_result = Some((result.ok, result.message.clone()));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn switch_tab(&mut self, tab: SettingsTabKind, cx: &mut Context<Self>) {
        self.tab = tab;
        self.on_tab_shown_deferred(cx);
        cx.notify();
    }

    fn on_tab_shown_deferred(&mut self, cx: &mut Context<Self>) {
        match self.tab {
            SettingsTabKind::Remotes => self.load_remotes(cx),
            SettingsTabKind::Ai => self.load_ai_draft(cx),
            SettingsTabKind::Terminal => {
                let input = self.term_font_input.clone();
                let primary = primary_font(&self.ui.read(cx).terminal_font_family);
                input.update(cx, |i, cx| i.set_value_programmatic(primary, cx));
            }
            _ => {}
        }
    }
}

// ---- shared primitives (the .settings-* / .segmented look) ----

type PickAction = Rc<dyn Fn(&mut Window, &mut App)>;

fn seg_button(
    cx: &mut Context<SettingsModal>,
    id: String,
    label: String,
    active: bool,
    theme: &Theme,
    scale: f32,
    action: PickAction,
) -> Stateful<Div> {
    let active_bg = theme::tint(theme.green, 0.14);
    div()
        .id(SharedString::from(id))
        .h(px(24.0))
        .min_w(px(36.0))
        .px(px(10.0))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .when(active, |btn| btn.bg(active_bg).font_weight(gpui::FontWeight::SEMIBOLD))
        .hover(move |style| {
            if active {
                style.bg(active_bg).text_color(theme.green)
            } else {
                style.text_color(theme.text)
            }
        })
        .text_size(px(13.0 * scale))
        .text_color(if active { theme.green } else { theme.text_muted })
        .on_click(cx.listener(move |_view, _ev: &ClickEvent, window, cx| {
            action(window, cx);
        }))
        .child(label)
}

pub(crate) fn segmented(
    cx: &mut Context<SettingsModal>,
    id_prefix: &str,
    options: &[(String, String)],
    current: &str,
    theme: &Theme,
    scale: f32,
    on_pick: Rc<dyn Fn(String, &mut Window, &mut App)>,
) -> Div {
    let mut row = div()
        .flex()
        .items_center()
        .gap(px(3.0))
        .p(px(2.0))
        .rounded_full()
        .border_1()
        .border_color(theme.line_soft)
        .bg(theme::tint(theme.surface_hover, 0.45));
    for (value, label) in options {
        let action = on_pick.clone();
        let value_c = value.clone();
        row = row.child(seg_button(
            cx,
            format!("{id_prefix}-{value}"),
            label.clone(),
            value == current,
            theme,
            scale,
            Rc::new(move |window, cx| action(value_c.clone(), window, cx)),
        ));
    }
    row
}

pub(crate) fn switch<T: 'static>(
    cx: &mut Context<T>,
    id: &str,
    value: bool,
    theme: &Theme,
    action: PickAction,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(id.to_string()))
        .w(px(36.0))
        .h(px(20.0))
        .rounded_full()
        .border_1()
        .border_color(if value { theme.green } else { theme.line })
        .bg(if value { theme.green } else { theme.surface_hover })
        .flex()
        .items_center()
        .px(px(2.0))
        .cursor_pointer()
        .on_click(cx.listener(move |_view, _ev: &ClickEvent, window, cx| {
            action(window, cx);
        }))
        .child(
            div()
                .size(px(14.0))
                .rounded_full()
                .bg(if value { theme.canvas } else { theme.text_secondary })
                .ml(if value { px(16.0) } else { px(0.0) }),
        )
}

pub(crate) fn settings_row(
    theme: &Theme,
    scale: f32,
    label: &str,
    hint: Option<&str>,
    control: impl IntoElement,
) -> Div {
    let mut text = div().flex_1().min_w_0().flex().flex_col().gap(px(2.0)).child(
        div()
            .text_size(px(12.0 * scale))
            .font_weight(gpui::FontWeight::MEDIUM)
            .text_color(theme.text)
            .child(label.to_string()),
    );
    if let Some(hint) = hint {
        text = text.child(
            div()
                .text_size(px(13.0 * scale))
                .text_color(theme.text_muted)
                .child(hint.to_string()),
        );
    }
    div()
        .flex()
        .items_center()
        .gap(px(16.0))
        .min_h(px(52.0))
        .px(px(16.0))
        .py(px(12.0))
        .child(text)
        .child(div().flex_none().child(control))
}

pub(crate) fn settings_group<T: IntoElement>(theme: &Theme, scale: f32, title: &str, rows: Vec<T>) -> Div {
    let mut card = div()
        .rounded(px(theme.radius_card.max(8.0)))
        .border_1()
        .border_color(theme.line_soft)
        .bg(theme::tint(theme.surface_2, 0.55))
        .flex()
        .flex_col()
        .overflow_hidden();
    for (i, row) in rows.into_iter().enumerate() {
        if i > 0 {
            card = card.child(div().h(px(1.0)).w_full().bg(theme.line_soft));
        }
        card = card.child(row.into_any_element());
    }
    div()
        .flex()
        .flex_col()
        .gap(px(6.0))
        .child(
            div()
                .ml(px(4.0))
                .text_size(px(11.0 * scale))
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.text_muted)
                .child(title.to_string()),
        )
        .child(card)
}

pub(crate) fn pill_button(
    cx: &mut Context<SettingsModal>,
    id: &str,
    label: &str,
    primary: bool,
    theme: &Theme,
    scale: f32,
    action: PickAction,
) -> Stateful<Div> {
    div()
        .id(SharedString::from(id.to_string()))
        .h(px(28.0))
        .px(px(12.0))
        .rounded_full()
        .border_1()
        .border_color(if primary { theme.teal_dark } else { theme.line })
        .bg(if primary { theme.teal_dark } else { theme.surface_2 })
        .flex()
        .items_center()
        .cursor_pointer()
        .hover(move |style| {
            if primary {
                style.bg(theme.teal).border_color(theme.teal)
            } else {
                style.bg(theme.surface_3).border_color(theme.text_muted).text_color(theme.text)
            }
        })
        .text_size(px(12.5 * scale))
        .when(primary, |btn| btn.font_weight(gpui::FontWeight::SEMIBOLD))
        .text_color(if primary {
            theme::hsla(crate::theme::tokens::scale::ON_ACCENT)
        } else {
            theme.text_secondary
        })
        .on_click(cx.listener(move |_view, _ev: &ClickEvent, window, cx| {
            action(window, cx);
        }))
        .child(label.to_string())
}

impl SettingsModal {
    fn scale(&self, cx: &Context<Self>) -> f32 {
        let ui = self.ui.read(cx);
        (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0)
    }

    fn set_ui(&self, cx: &mut Context<Self>, f: impl FnOnce(&mut UiSettings)) {
        self.ui.update(cx, |ui, _| {
            f(ui);
            ui.save();
        });
        cx.notify();
    }

    fn general_tab(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        let ui = self.ui.read(cx).clone();
        let core_settings = cano_core::settings::read(&self.data_dir);
        let watcher_on = core_settings.worktree_watcher.unwrap_or(true);
        let accel_on = core_settings.status_accelerators.unwrap_or(false);

        // Updates
        let update_status = self.updater.read(cx).status.clone();
        let checking = matches!(update_status, UpdateStatus::Checking);
        let updater = self.updater.clone();
        let check_btn = pill_button(
            cx,
            "settings-check-updates",
            if checking { "Checking…" } else { "Check now" },
            false,
            theme,
            scale,
            Rc::new(move |_w, cx| {
                let _ = updater.update(cx, |store, cx| {
                    if !matches!(store.status, UpdateStatus::Checking) {
                        store.check(true, cx);
                    }
                });
            }),
        );
        // Download (or open the release page where auto-install is unavailable) / restart to install.
        let updater = self.updater.clone();
        let update_action = match &update_status {
            UpdateStatus::Available { tag, html_url, .. } => {
                let (tag, html_url) = (tag.clone(), html_url.clone());
                Some(pill_button(
                    cx,
                    "settings-download-update",
                    "Download",
                    true,
                    theme,
                    scale,
                    Rc::new(move |_w, cx| {
                        let _ = updater.update(cx, |store, cx| store.download(tag.clone(), html_url.clone(), cx));
                    }),
                ))
            }
            UpdateStatus::Downloaded { .. } => Some(pill_button(
                cx,
                "settings-install-update",
                "Restart to install",
                true,
                theme,
                scale,
                Rc::new(move |_w, cx| {
                    let _ = updater.update(cx, |store, cx| store.install(cx));
                }),
            )),
            _ => None,
        };
        let status_line = status_text(&update_status);
        let updates = settings_row(
            theme,
            scale,
            "Check GitHub Releases for a newer version",
            Some(
                status_line
                    .as_deref()
                    .unwrap_or("The installed Windows app downloads and installs here; macOS downloads manually."),
            ),
            div().flex().items_center().gap_2().child(check_btn).children(update_action),
        );
        let freq_options: Vec<(String, String)> = [0, 1, 2, 4, 6, 12, 24]
            .iter()
            .map(|h| (h.to_string(), if *h == 0 { "Off".to_string() } else { format!("{h}h") }))
            .collect();
        let entity = cx.entity();
        let freq = segmented(
            cx,
            "settings-update-freq",
            &freq_options,
            &ui.update_check_hours.to_string(),
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity.update(cx, |view, cx| {
                    let v: i32 = value.parse().unwrap_or(2);
                    view.set_ui(cx, |ui| ui.update_check_hours = v);
                });
            }),
        );
        let updates = settings_group(
            theme,
            scale,
            "UPDATES",
            vec![
                updates,
                settings_row(theme, scale, "Check for updates every", Some("Off = manual check only."), freq),
            ],
        );

        // Refresh (minutes, matching Electron; the stored option values are unchanged)
        let refresh_options: Vec<(String, String)> = [3, 5, 10, 15, 20, 24, 30]
            .iter()
            .map(|m| (m.to_string(), format!("{m}m")))
            .collect();
        let entity = cx.entity();
        let refresh = segmented(
            cx,
            "settings-refresh",
            &refresh_options,
            &ui.refresh_interval.to_string(),
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity.update(cx, |view, cx| {
                    let v: i32 = value.parse().unwrap_or(5);
                    view.set_ui(cx, |ui| ui.refresh_interval = v);
                });
            }),
        );
        let refresh_group = settings_group(
            theme,
            scale,
            "REFRESH",
            vec![settings_row(theme, scale, "Auto-refresh interval", None, refresh)],
        );

        // Notifications
        let toast_options: Vec<(String, String)> = [5, 10, 20, 30, 40, 50, 60]
            .iter()
            .map(|s| (s.to_string(), format!("{s}s")))
            .collect();
        let entity = cx.entity();
        let toast = segmented(
            cx,
            "settings-toast",
            &toast_options,
            &ui.toast_duration_sec.to_string(),
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity.update(cx, |view, cx| {
                    let v: i32 = value.parse().unwrap_or(10);
                    view.set_ui(cx, |ui| ui.toast_duration_sec = v);
                });
            }),
        );
        let notif_group = settings_group(
            theme,
            scale,
            "NOTIFICATIONS",
            vec![settings_row(
                theme,
                scale,
                "Toast auto-dismiss",
                Some("Hovering a toast pauses its countdown."),
                toast,
            )],
        );

        // Performance
        let entity_w = cx.entity();
        let watcher_switch = switch(cx, "settings-watcher", watcher_on, theme, {
            let e = entity_w.clone();
            Rc::new(move |_w, cx| {
                let _ = e.update(cx, |view, cx| {
                    let next = !cano_core::settings::read(&view.data_dir).worktree_watcher.unwrap_or(true);
                    cano_core::settings::write(&view.data_dir, |s| s.worktree_watcher = Some(next));
                    view.core.set_worktree_watcher(next);
                    // Start or stop the watchers of repos already open, as the Vue toggle does (`setWorktreeWatcher`).
                    view.repos.read(cx).set_worktree_watcher(next);
                    cx.notify();
                });
            })
        });
        let mut perf_rows = vec![settings_row(
            theme,
            scale,
            "Watch working tree for changes",
            Some("Updates the Changes panel as files change on disk, including edits from other apps and agents. Takes effect immediately; turn off on very large repositories."),
            watcher_switch,
        )];
        if cfg!(windows) {
            let entity_a = cx.entity();
            let accel_switch = switch(cx, "settings-accelerators", accel_on, theme, {
                Rc::new(move |_w, cx| {
                    let _ = entity_a.update(cx, |view, cx| {
                        let next = !cano_core::settings::read(&view.data_dir)
                            .status_accelerators
                            .unwrap_or(false);
                        cano_core::settings::write(&view.data_dir, |s| s.status_accelerators = Some(next));
                        view.core.set_status_accelerators(next);
                        cx.notify();
                    });
                })
            });
            perf_rows.push(settings_row(
                theme,
                scale,
                "Speed up git status (large repos)",
                Some("Uses faster status accelerators; may miss rare edge cases."),
                accel_switch,
            ));
        }
        let perf_group = settings_group(theme, scale, "PERFORMANCE", perf_rows);

        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(updates)
            .child(refresh_group)
            .child(notif_group)
            .child(perf_group)
    }

    fn appearance_tab(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        let ui = self.ui.read(cx).clone();
        let font_options: Vec<(String, String)> = [12, 13, 14, 15, 16]
            .iter()
            .map(|s| (s.to_string(), format!("{s}px")))
            .collect();
        let entity = cx.entity();
        let font_seg = segmented(
            cx,
            "settings-font-size",
            &font_options,
            &ui.font_size.to_string(),
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity.update(cx, |view, cx| {
                    let v: i32 = value.parse().unwrap_or(14);
                    view.set_ui(cx, |ui| ui.font_size = v);
                });
            }),
        );
        let family_options: Vec<(String, String)> = vec![
            (String::new(), "Default".to_string()),
            ("OpenMono Nerd".to_string(), "OpenMono Nerd".to_string()),
        ];
        let family_current = if ui.ui_font_family.is_empty() { "" } else { &ui.ui_font_family };
        let entity = cx.entity();
        let family_seg = segmented(
            cx,
            "settings-font-family",
            &family_options,
            family_current,
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity.update(cx, |view, cx| {
                    view.set_ui(cx, |ui| ui.ui_font_family = value.clone());
                });
            }),
        );
        let family_hint: &str = if ui.ui_font_family == "OpenMono Nerd" {
            "Interface text only — the terminal keeps its own font in Settings → Terminal. OpenMono Nerd is not installed - the interface falls back to the default font."
        } else {
            "Interface text only — the terminal keeps its own font in Settings → Terminal."
        };
        let text_group = settings_group(
            theme,
            scale,
            "TEXT",
            vec![
                settings_row(
                    theme,
                    scale,
                    "Font size",
                    Some("Interface text. Zoom stays on Ctrl + − and Ctrl+wheel."),
                    font_seg,
                ),
                settings_row(theme, scale, "Font family", Some(family_hint), family_seg),
            ],
        );
        let theme_note = settings_group(
            theme,
            scale,
            "THEME",
            vec![settings_row(
                theme,
                scale,
                "Dark",
                Some("The GPUI build ships the dark theme only."),
                div()
                    .px(px(10.0))
                    .py(px(4.0))
                    .rounded_full()
                    .bg(theme::tint(theme.teal, 0.18))
                    .text_size(px(12.0 * scale))
                    .text_color(theme.teal)
                    .child("Active".to_string()),
            )],
        );
        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(theme_note)
            .child(text_group)
    }

    fn tab_body(&mut self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        match self.tab {
            SettingsTabKind::General => self.general_tab(cx, theme, scale),
            SettingsTabKind::Appearance => self.appearance_tab(cx, theme, scale),
            SettingsTabKind::Remotes => self.remotes_tab(cx, theme, scale),
            SettingsTabKind::Ai => self.ai_tab(cx, theme, scale),
            SettingsTabKind::Terminal => self.terminal_tab(cx, theme, scale),
            SettingsTabKind::Shortcuts => self.shortcuts_tab(cx, theme, scale),
        }
    }

    fn field(
        &self,
        theme: &Theme,
        input: Entity<TextInput>,
        height: f32,
        width: Option<f32>,
    ) -> Div {
        let mut field = div()
            .h(px(height))
            .bg(theme.surface_1)
            .border_1()
            .border_color(theme.line)
            .rounded(px(8.0))
            .px(px(10.0))
            .flex()
            .items_center()
            .child(input);
        if let Some(w) = width {
            field = field.w(px(w));
        }
        field
    }

    fn remotes_tab(&mut self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        // Origin (this repository)
        let entity = cx.entity();
        let origin_control = if self.origin_loaded && self.has_origin {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().text_size(px(12.0 * scale)).text_color(theme.text_secondary).child("origin".to_string()))
                .child(self.field(theme, self.origin_input.clone(), 30.0, Some(340.0)))
        } else if self.origin_loaded {
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(self.field(theme, self.origin_input.clone(), 30.0, Some(300.0)))
                .child(pill_button(cx, "settings-add-origin", "Add origin", true, theme, scale, {
                    let e = entity.clone();
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| view.save_origin(cx));
                    })
                }))
        } else {
            div()
                .text_size(px(12.0 * scale))
                .text_color(theme.text_muted)
                .child("Loading…".to_string())
        };
        let test_label = if self.remote_testing { "Testing…" } else { "Test URL" };
        let entity_t = cx.entity();
        let origin_row = settings_row(
            theme,
            scale,
            "Origin URL",
            None,
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(origin_control)
                .child(pill_button(cx, "settings-test-url", test_label, false, theme, scale, {
                    let e = entity_t.clone();
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| view.test_origin_url(cx));
                    })
                }))
                .child(if self.has_origin {
                    let e = cx.entity();
                    pill_button(cx, "settings-save-origin", "Save", true, theme, scale, {
                        Rc::new(move |_w, cx| {
                            let _ = e.update(cx, |view, cx| view.save_origin(cx));
                        })
                    })
                    .into_any_element()
                } else {
                    div().into_any_element()
                }),
        );
        let origin_group = settings_group(theme, scale, "ORIGIN · THIS REPOSITORY", vec![origin_row]);

        // Authentication
        let entity_m = cx.entity();
        let method = segmented(
            cx,
            "settings-auth-method",
            &[("ssh".to_string(), "SSH key".to_string()), ("github".to_string(), "GitHub token".to_string())],
            &self.auth_sub.clone(),
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity_m.update(cx, |view, cx| {
                    view.auth_sub = value;
                    cx.notify();
                });
            }),
        );
        let method_group = settings_group(
            theme,
            scale,
            "AUTHENTICATION · ALL REPOSITORIES",
            vec![settings_row(theme, scale, "Method", None, method)],
        );

        let auth_body = if self.auth_sub == "github" {
            self.github_section(cx, theme, scale)
        } else {
            self.ssh_section(cx, theme, scale)
        };

        div()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(origin_group)
            .child(method_group)
            .child(auth_body)
    }

    fn ssh_section(&mut self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        let mut rows: Vec<Div> = Vec::new();
        // Active key selector (simple option list — the Vue popover simplified).
        let mut options: Vec<(String, String)> = vec![(String::new(), "None — use system default".to_string())];
        for key in &self.ssh_keys {
            options.push((key.private_key_path.clone(), key.name.clone()));
        }
        let current = self.ssh_selected.clone().unwrap_or_default();
        let entity = cx.entity();
        let selector = segmented(
            cx,
            "settings-ssh-key",
            &options,
            &current,
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity.update(cx, |view, cx| {
                    view.select_ssh_key(cx, if value.is_empty() { None } else { Some(value) });
                });
            }),
        );
        rows.push(settings_row(
            theme,
            scale,
            "Active SSH key",
            Some("Used for SSH remotes in every repository"),
            selector,
        ));

        if let Some(selected) = self.ssh_selected.clone() {
            let found = self.ssh_keys.iter().find(|k| k.private_key_path == selected);
            if let Some(key) = found {
                let entity_c = cx.entity();
                let path_c = key.private_key_path.clone();
                let pubkey = key.public_key.clone();
                let fingerprint = key.fingerprint.clone();
                rows.push(settings_row(
                    theme,
                    scale,
                    "Fingerprint",
                    Some(&fingerprint),
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(pill_button(cx, "settings-ssh-test", "Test", false, theme, scale, {
                            let e = entity_c.clone();
                            Rc::new(move |_w, cx| {
                                let _ = e.update(cx, |view, cx| view.test_ssh_key(cx));
                            })
                        }))
                        .child(pill_button(cx, "settings-ssh-copy", "Copy public key", false, theme, scale, {
                            let text = pubkey.clone();
                            Rc::new(move |_w, cx| {
                                cx.write_to_clipboard(gpui::ClipboardItem::new_string(text.clone()));
                            })
                        }))
                        .child(
                            div()
                                .id("settings-ssh-delete")
                                .h(px(28.0))
                                .px(px(12.0))
                                .rounded_full()
                                .border_1()
                                .border_color(theme.line)
                                .flex()
                                .items_center()
                                .cursor_pointer()
                                .hover(move |style| style.bg(theme::tint(theme.red, 0.14)))
                                .text_size(px(12.0 * scale))
                                .text_color(theme.red)
                                .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                                    view.delete_ssh_key(cx, path_c.clone());
                                }))
                                .child("Delete key".to_string()),
                        ),
                ));
            }
        }
        if let Some((ok, message)) = &self.ssh_test_result {
            rows.push(
                div()
                    .px(px(14.0))
                    .py(px(8.0))
                    .text_size(px(12.0 * scale))
                    .text_color(if *ok { theme.green } else { theme.red })
                    .child(message.clone()),
            );
        }
        // Generate disclosure
        let entity_g = cx.entity();
        let toggle_label = if self.ssh_gen_open { "Cancel" } else { "Generate new key" };
        let gen_toggle = pill_button(cx, "settings-ssh-gen-toggle", toggle_label, false, theme, scale, {
            let e = entity_g.clone();
            Rc::new(move |_w, cx| {
                let _ = e.update(cx, |view, cx| {
                    view.ssh_gen_open = !view.ssh_gen_open;
                    cx.notify();
                });
            })
        });
        rows.push(settings_row(theme, scale, "New SSH key", None, gen_toggle));
        if self.ssh_gen_open {
            let entity_gen = cx.entity();
            rows.push(settings_row(
                theme,
                scale,
                "File name",
                None,
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.field(theme, self.ssh_gen_name.clone(), 30.0, Some(180.0)))
                    .child(self.field(theme, self.ssh_gen_comment.clone(), 30.0, Some(200.0)))
                    .child(self.field(theme, self.ssh_gen_passphrase.clone(), 30.0, Some(160.0)))
                    .child(pill_button(cx, "settings-ssh-gen", "Generate", true, theme, scale, {
                        let e = entity_gen;
                        Rc::new(move |_w, cx| {
                            let _ = e.update(cx, |view, cx| view.generate_ssh_key(cx));
                        })
                    })),
            ));
        }
        let entity_open = cx.entity();
        rows.push(settings_row(
            theme,
            scale,
            "SSH folder",
            Some("Open ~/.ssh in the file manager"),
            pill_button(cx, "settings-ssh-open-dir", "Open folder", false, theme, scale, {
                Rc::new(move |_w, cx| {
                    let _ = entity_open.update(cx, |_view, cx| {
                        let dir = cano_core::auth::ssh_dir();
                        if let Err(e) = crate::views::diff::os_open(&dir) {
                            let _ = e;
                        }
                        cx.notify();
                    });
                })
            }),
        ));
        settings_group(theme, scale, "SSH KEY", rows)
    }

    fn github_section(&mut self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        let mut rows: Vec<Div> = Vec::new();
        if let Some(user) = &self.github_user {
            let display = if user.name.is_empty() { user.login.clone() } else { format!("{} ({})", user.name, user.login) };
            let hint = {
                let mut parts = vec![format!("{} repos", user.public_repos), format!("{} followers", user.followers)];
                if !user.bio.is_empty() {
                    parts.push(user.bio.clone());
                }
                parts.join(" · ")
            };
            rows.push(settings_row(theme, scale, &display, Some(&hint), div()));
        } else {
            rows.push(settings_row(theme, scale, "Not signed in", None, div()));
        }
        if self.github_user.is_none() {
            let entity = cx.entity();
            let verify_label = if self.auth_busy { "Verifying…" } else { "Verify & save" };
            rows.push(settings_row(
                theme,
                scale,
                "Personal access token",
                Some("Scope: repo. Used for HTTPS pushes/pulls to github.com and stored locally in the app data folder."),
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.field(theme, self.pat_input.clone(), 30.0, Some(240.0)))
                    .child(pill_button(cx, "settings-github-verify", verify_label, true, theme, scale, {
                        let e = entity.clone();
                        Rc::new(move |_w, cx| {
                            let _ = e.update(cx, |view, cx| view.verify_github(cx));
                        })
                    })),
            ));
            rows.push(settings_row(
                theme,
                scale,
                "Create token",
                None,
                pill_button(cx, "settings-github-create", "Create token in browser", false, theme, scale, {
                    Rc::new(move |_w, _cx| {
                        let url = "https://github.com/settings/tokens/new?scopes=repo&description=Open%20Git";
                        if let Err(e) = crate::views::diff::os_open(std::path::Path::new(url)) {
                            let _ = e;
                        }
                    })
                }),
            ));
        } else {
            let entity = cx.entity();
            rows.push(settings_row(
                theme,
                scale,
                "GitHub account",
                None,
                pill_button(cx, "settings-github-signout", "Sign out", false, theme, scale, {
                    let e = entity.clone();
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| view.sign_out_github(cx));
                    })
                }),
            ));
        }
        settings_group(theme, scale, "GITHUB", rows)
    }

    fn ai_tab(&mut self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        let providers: [(&str, &str, &str); 3] = [
            ("none", "None", "AI features off"),
            ("opencode-go", "OpenCode Go", "Token from opencode.ai/auth"),
            ("openrouter", "OpenRouter", "Any model, key from openrouter.ai"),
        ];
        let mut cards = div().flex().gap(px(8.0));
        for (value, label, hint) in providers {
            let active = self.ai_provider == value;
            let entity = cx.entity();
            cards = cards.child(
                div()
                    .id(SharedString::from(format!("settings-ai-provider-{value}")))
                    .flex_1()
                    .px(px(12.0))
                    .py(px(10.0))
                    .rounded(px(10.0))
                    .border_1()
                    .border_color(if active { theme.teal } else { theme.line })
                    .bg(if active { theme::tint(theme.teal, 0.10) } else { theme.surface_2 })
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme.surface_hover))
                    .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                        view.switch_ai_provider(cx, value);
                    }))
                    .child(
                        div()
                            .text_size(px(13.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(label.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(hint.to_string()),
                    ),
            );
            let _ = entity;
        }
        let mut groups = vec![settings_group(theme, scale, "PROVIDER", vec![div().p(px(12.0)).child(cards)])];

        if self.ai_provider != "none" {
            let (token_label, placeholder, url, catalog) = if self.ai_provider == "openrouter" {
                ("API key", "sk-or-v1-...", "https://openrouter.ai/keys", "OpenRouter")
            } else {
                ("Token", "opencode token", "https://opencode.ai/auth", "OpenCode Go")
            };
            let get_label = if self.ai_connecting { "Getting models…" } else { "Get models" };
            let entity_gm = cx.entity();
            let token_row = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .px(px(14.0))
                .py(px(10.0))
                .child(
                    div()
                        .text_size(px(13.0 * scale))
                        .text_color(theme.text)
                        .child(token_label.to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child(format!("Get one at {url}.")),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(self.field(theme, self.ai_token.clone(), 30.0, Some(300.0)))
                        .child(pill_button(cx, "settings-ai-get-models", get_label, false, theme, scale, {
                            let e = entity_gm.clone();
                            Rc::new(move |_w, cx| {
                                let _ = e.update(cx, |view, cx| view.ai_get_models(cx));
                            })
                        })),
                );
            let _ = placeholder;
            let mut provider_rows = vec![token_row];
            if let Some((ok, message)) = &self.ai_connect_result {
                provider_rows.push(
                    div()
                        .px(px(14.0))
                        .py(px(6.0))
                        .text_size(px(12.0 * scale))
                        .text_color(if *ok { theme.green } else { theme.red })
                        .child(message.clone()),
                );
            }
            // Model picker: search input filters the always-visible list.
            let query = self.ai_model_query.read(cx).value().to_lowercase();
            let filtered: Vec<cano_core::ai::GoModel> = self
                .ai_models
                .iter()
                .filter(|m| query.is_empty() || m.id.to_lowercase().contains(&query) || m.name.to_lowercase().contains(&query))
                .cloned()
                .collect();
            let mut list = div()
                .id("settings-ai-models")
                .max_h(px(180.0))
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(2.0))
                .mt(px(6.0));
            if filtered.is_empty() {
                list = list.child(
                    div()
                        .px(px(8.0))
                        .py(px(6.0))
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text_muted)
                        .child("No models found".to_string()),
                );
            }
            for model in &filtered {
                let is_current = model.id == self.ai_model;
                let model_id = model.id.clone();
                let model_id_click = model.id.clone();
                let name = model.name.clone();
                let is_free = model.free == Some(true);
                let entity_m = cx.entity();
                list = list.child(
                    div()
                        .id(SharedString::from(format!("settings-ai-model-{}", model.id)))
                        .px(px(8.0))
                        .py(px(6.0))
                        .rounded(px(8.0))
                        .flex()
                        .items_center()
                        .gap_2()
                        .cursor_pointer()
                        .bg(if is_current { theme.surface_selected } else { theme::hsla(0) })
                        .hover(move |style| style.bg(theme.surface_hover))
                        .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                            view.ai_model = model_id_click.clone();
                            let q = view.ai_model_query.clone();
                            q.update(cx, |i, cx| i.set_value_programmatic(model_id_click.clone(), cx));
                            cx.notify();
                        }))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .items_center()
                                .gap_2()
                                .child(div().text_size(px(12.0 * scale)).text_color(theme.text).child(name))
                                .child(div().text_size(px(11.0 * scale)).text_color(theme.text_muted).child(model_id.clone())),
                        )
                        .child(if is_free {
                            div()
                                .px(px(6.0))
                                .py(px(1.0))
                                .rounded_full()
                                .bg(theme::tint(theme.green, 0.18))
                                .text_size(px(10.0 * scale))
                                .text_color(theme.green)
                                .child("Free".to_string())
                                .into_any_element()
                        } else {
                            div().into_any_element()
                        }),
                );
                let _ = entity_m;
            }
            let model_block = div()
                .flex()
                .flex_col()
                .px(px(14.0))
                .py(px(10.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .text_size(px(13.0 * scale))
                                .text_color(theme.text)
                                .child("Model".to_string()),
                        )
                        .child(
                            div()
                                .text_size(px(11.0 * scale))
                                .text_color(theme.text_muted)
                                .child(format!("{} models from the {catalog} catalog — Get models refreshes the list.", self.ai_models.len())),
                        ),
                )
                .child(self.field(theme, self.ai_model_query.clone(), 30.0, Some(320.0)))
                .child(list);
            provider_rows.push(model_block);
            groups.push(settings_group(theme, scale, "PROVIDER DETAILS", provider_rows));

            let instructions_block = div()
                .flex()
                .flex_col()
                .gap(px(6.0))
                .px(px(14.0))
                .py(px(10.0))
                .child(
                    div()
                        .text_size(px(13.0 * scale))
                        .text_color(theme.text)
                        .child("Custom instructions".to_string()),
                )
                .child(
                    div()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child("Appended to the built-in style rules on every generation.".to_string()),
                )
                .child(self.field(theme, self.ai_instructions.clone(), 76.0, Some(420.0)));
            groups.push(settings_group(theme, scale, "COMMIT MESSAGE", vec![instructions_block]));
        }

        let mut root = div().flex().flex_col().gap(px(16.0));
        for g in groups {
            root = root.child(g);
        }
        if let Some((ok, message)) = &self.ai_test_result {
            root = root.child(
                div()
                    .text_size(px(12.0 * scale))
                    .text_color(if *ok { theme.green } else { theme.red })
                    .child(message.clone()),
            );
        }
        root
    }

    fn terminal_tab(&mut self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        let ui = self.ui.read(cx).clone();
        let mut groups: Vec<Div> = Vec::new();

        if cfg!(windows) {
            let entity = cx.entity();
            let shell_seg = segmented(
                cx,
                "settings-term-shell",
                &[
                    ("cmd".to_string(), "Command Prompt".to_string()),
                    ("powershell".to_string(), "Windows PowerShell".to_string()),
                    ("pwsh".to_string(), "PowerShell 7".to_string()),
                ],
                &ui.terminal_shell,
                theme,
                scale,
                Rc::new(move |value, _w, cx| {
                    let _ = entity.update(cx, |view, cx| {
                        view.set_ui(cx, |ui| ui.terminal_shell = value.clone());
                    });
                }),
            );
            let hint = if ui.terminal_shell == "pwsh" {
                Some("PowerShell 7 falls back to Command Prompt on machines where it is not installed.")
            } else {
                None
            };
            groups.push(settings_group(
                theme,
                scale,
                "SHELL · WINDOWS ONLY",
                vec![settings_row(theme, scale, "Shell for new terminals", hint, shell_seg)],
            ));
        }

        // Text: size + family presets + custom + preview.
        let size_options: Vec<(String, String)> = [10, 11, 12, 13, 14, 15, 16, 18, 20]
            .iter()
            .map(|s| (s.to_string(), s.to_string()))
            .collect();
        let entity = cx.entity();
        let size_seg = segmented(
            cx,
            "settings-term-font-size",
            &size_options,
            &ui.terminal_font_size.to_string(),
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity.update(cx, |view, cx| {
                    let v: i32 = value.parse().unwrap_or(14);
                    view.set_ui(cx, |ui| ui.terminal_font_size = v);
                });
            }),
        );
        let primary = primary_font(&ui.terminal_font_family);
        let preset_groups: [(&str, &[&str]); 4] = [
            ("System", &["Consolas", "Cascadia Code NF"]),
            ("Maple Mono", &["Maple Mono", "Maple Mono NFM"]),
            ("JetBrains Mono", &["JetBrains Mono", "JetBrainsMono NFM"]),
            ("OpenMono", &["OpenMono Nerd"]),
        ];
        let mut presets_col = div().flex().flex_col().gap(px(8.0));
        for (group_label, presets) in preset_groups {
            let mut chips = div().flex().items_center().gap(px(6.0));
            for name in presets {
                let is_active = primary.eq_ignore_ascii_case(name);
                let entity_p = cx.entity();
                let name_c = name.to_string();
                chips = chips.child(
                    div()
                        .id(SharedString::from(format!("settings-term-font-{name}")))
                        .h(px(26.0))
                        .px(px(10.0))
                        .rounded_full()
                        .border_1()
                        .border_color(if is_active { theme.teal } else { theme.line })
                        .bg(if is_active { theme::tint(theme.teal, 0.16) } else { theme.surface_2 })
                        .flex()
                        .items_center()
                        .gap_2()
                        .cursor_pointer()
                        .text_size(px(12.0 * scale))
                        .text_color(theme.text)
                        .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                            let stack = terminal_font_stack(&name_c);
                            view.set_ui(cx, |ui| ui.terminal_font_family = stack);
                            let input = view.term_font_input.clone();
                            input.update(cx, |i, cx| i.set_value_programmatic(name_c.clone(), cx));
                        }))
                        .child(
                            div()
                                .size(px(7.0))
                                .rounded_full()
                                .bg(if is_active { theme.green } else { theme.text_muted }),
                        )
                        .child(name.to_string()),
                );
                let _ = entity_p;
            }
            presets_col = presets_col.child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(
                        div()
                            .w(px(110.0))
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(group_label.to_string()),
                    )
                    .child(chips),
            );
        }
        let entity_apply = cx.entity();
        let apply_btn = pill_button(cx, "settings-term-font-apply", "Apply", false, theme, scale, {
            let e = entity_apply.clone();
            Rc::new(move |_w, cx| {
                let _ = e.update(cx, |view, cx| {
                    let name = view.term_font_input.read(cx).value().trim().to_string();
                    if !name.is_empty() {
                        let stack = terminal_font_stack(&name);
                        view.set_ui(cx, |ui| ui.terminal_font_family = stack);
                    }
                });
            })
        });
        let preview_font = parse_terminal_font_pub(&ui.terminal_font_family);
        let preview = div()
            .rounded(px(8.0))
            .border_1()
            .border_color(theme.line)
            .bg(match ui.terminal_background.as_str() {
                "paper" => theme::hsla(0xf3f0e8ff),
                "soft" => theme.surface_1,
                _ => theme.canvas,
            })
            .px(px(10.0))
            .py(px(8.0))
            .font(preview_font)
            .text_size(px(ui.terminal_font_size as f32 * scale))
            .text_color(theme.text)
            .child(div().child("PS D:\\code\\git-cano> git status".to_string()))
            .child(div().child("On branch main · ภาษาไทย น้ำ ที่ จำ".to_string()))
            .child(div().text_color(theme.red).child("modified: src/renderer/src/App.vue".to_string()));
        let family_block = div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .px(px(14.0))
            .py(px(10.0))
            .child(
                div()
                    .text_size(px(13.0 * scale))
                    .text_color(theme.text)
                    .child("Font family".to_string()),
            )
            .child(presets_col)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(self.field(theme, self.term_font_input.clone(), 30.0, Some(240.0)))
                    .child(apply_btn)
                    .child(
                        div()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child("Custom name — Enter in the field applies on blur via Apply.".to_string()),
                    ),
            )
            .child(preview);
        groups.push(settings_group(
            theme,
            scale,
            "TEXT",
            vec![
                settings_row(
                    theme,
                    scale,
                    "Font size",
                    Some("Independent of the interface size — the A− / A+ buttons in the panel header change it too, and open terminals follow along."),
                    size_seg,
                ),
                family_block,
            ],
        ));

        // Appearance
        let bg_options: Vec<(String, String)> = [
            ("theme", "Theme", "The app canvas — the terminal has always used this."),
            ("soft", "Soft", "One surface step lighter than the canvas; everything around it stays put."),
            ("paper", "Paper", "A warm paper body with dark ink, whatever theme is active."),
            ("custom", "Custom", "Any background colour; the text and cursor adapt to how light it is."),
        ]
        .iter()
        .map(|(v, l, _)| (v.to_string(), l.to_string()))
        .collect();
        let bg_hint = [
            ("theme", "The app canvas — the terminal has always used this."),
            ("soft", "One surface step lighter than the canvas; everything around it stays put."),
            ("paper", "A warm paper body with dark ink, whatever theme is active."),
            ("custom", "Any background colour; the text and cursor adapt to how light it is."),
        ]
        .iter()
        .find(|(v, _)| *v == ui.terminal_background)
        .map(|(_, h)| *h);
        let entity = cx.entity();
        let bg_seg = segmented(
            cx,
            "settings-term-bg",
            &bg_options,
            &ui.terminal_background,
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity.update(cx, |view, cx| {
                    view.set_ui(cx, |ui| ui.terminal_background = value.clone());
                });
            }),
        );
        let mut appearance_rows = vec![settings_row(theme, scale, "Background", bg_hint, bg_seg)];
        if ui.terminal_background == "custom" {
            let parsed = parse_hex_color(&ui.terminal_background_color);
            appearance_rows.push(settings_row(
                theme,
                scale,
                "Background colour",
                Some("Text and cursor follow it — a light colour gets dark ink. Open terminals update as you pick. (Hex input instead of a native picker.)"),
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().size(px(22.0)).rounded(px(6.0)).border_1().border_color(theme.line).bg(parsed.unwrap_or(theme.canvas)))
                    .child(div().text_size(px(12.0 * scale)).font(theme.mono_font()).text_color(theme.text_secondary).child(ui.terminal_background_color.clone())),
            ));
        }
        groups.push(settings_group(theme, scale, "APPEARANCE", appearance_rows));

        // Panel
        let entity = cx.entity();
        let tabs_seg = segmented(
            cx,
            "settings-term-max-tabs",
            &[("6".to_string(), "6".to_string()), ("8".to_string(), "8".to_string()), ("10".to_string(), "10".to_string())],
            &ui.terminal_max_tabs.to_string(),
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity.update(cx, |view, cx| {
                    let v: i32 = value.parse().unwrap_or(6);
                    view.set_ui(cx, |ui| ui.terminal_max_tabs = v);
                });
            }),
        );
        let entity_w = cx.entity();
        let width_seg = segmented(
            cx,
            "settings-term-width",
            &[("dock".to_string(), "Sidebar + Graph".to_string()), ("full".to_string(), "Full window".to_string())],
            if ui.terminal_full_width { "full" } else { "dock" },
            theme,
            scale,
            Rc::new(move |value, _w, cx| {
                let _ = entity_w.update(cx, |view, cx| {
                    view.set_ui(cx, |ui| ui.terminal_full_width = value == "full");
                });
            }),
        );
        groups.push(settings_group(
            theme,
            scale,
            "PANEL",
            vec![
                settings_row(
                    theme,
                    scale,
                    "Maximum tabs per repo",
                    Some("Each tab runs its own shell process. Lowering the limit keeps open shells running — it only stops new ones."),
                    tabs_seg,
                ),
                settings_row(
                    theme,
                    scale,
                    "Panel width",
                    Some("Full window also lets the maximized panel (Alt+Enter) cover the repo tab bar; otherwise it stays below the tab bar, clear of the Changes pane."),
                    width_seg,
                ),
            ],
        ));

        let mut root = div().flex().flex_col().gap(px(16.0));
        for g in groups {
            root = root.child(g);
        }
        root
    }

    fn shortcuts_tab(&mut self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Div {
        let ui = self.ui.read(cx).clone();
        let header_row = div()
            .flex()
            .items_center()
            .gap_2()
            .px(px(14.0))
            .py(px(8.0))
            .border_b_1()
            .border_color(theme.line_soft)
            .child(div().flex_1().text_size(px(11.0 * scale)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_muted).child("ACTION".to_string()))
            .child(div().w(px(150.0)).text_size(px(11.0 * scale)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_muted).child("MACOS".to_string()))
            .child(div().w(px(150.0)).text_size(px(11.0 * scale)).font_weight(gpui::FontWeight::SEMIBOLD).text_color(theme.text_muted).child("WINDOWS".to_string()));
        let mut rows = vec![header_row];
        // (header_row moved into rows; rebuild note: header_row is consumed above.)
        for id in CustomShortcutId::ALL {
            let def_label = shortcuts::SHORTCUTS.iter().find(|d| d.id == id.id()).map(|d| d.label).unwrap_or(id.id());
            let mut cells: Vec<Div> = Vec::new();
            for platform in [ShortcutPlatform::Mac, ShortcutPlatform::Win] {
                let effective = shortcuts::effective_combo(&ui.shortcut_overrides, id, platform);
                let is_custom = effective != id.default_combo();
                let recording_here = self.recording == Some((id, platform));
                let shown = if recording_here {
                    "Press keys…".to_string()
                } else if platform == ShortcutPlatform::Mac {
                    shortcuts::format_combo_mac(&effective)
                } else {
                    shortcuts::format_combo(&effective)
                };
                let entity = cx.entity();
                let cell = div()
                    .w(px(150.0))
                    .flex()
                    .items_center()
                    .gap_1()
                    .child(
                        div()
                            .id(SharedString::from(format!("settings-shortcut-{}-{:?}", id.id(), platform)))
                            .h(px(26.0))
                            .px(px(8.0))
                            .rounded(px(6.0))
                            .border_1()
                            .border_color(if recording_here { theme.teal } else { theme.line })
                            .bg(if recording_here { theme::tint(theme.teal, 0.16) } else { theme.surface_2 })
                            .flex()
                            .items_center()
                            .cursor_pointer()
                            .text_size(px(11.0 * scale))
                            .font(theme.mono_font())
                            .text_color(theme.text)
                            .on_click(cx.listener(move |view, _ev: &ClickEvent, window, cx| {
                                view.recording = Some((id, platform));
                                view.record_error = None;
                                let handle = view.focus_handle.clone();
                                window.focus(&handle, cx);
                                cx.notify();
                            }))
                            .child(shown),
                    )
                    .child(if is_custom && !recording_here {
                        div()
                            .px(px(5.0))
                            .py(px(1.0))
                            .rounded_full()
                            .bg(theme::tint(theme.orange, 0.18))
                            .text_size(px(9.0 * scale))
                            .text_color(theme.orange)
                            .child("custom".to_string())
                            .into_any_element()
                    } else {
                        div().into_any_element()
                    });
                cells.push(cell);
                let _ = entity;
            }
            let mut cells_iter = cells.into_iter();
            let mac_cell = cells_iter.next().unwrap_or_else(div);
            let win_cell = cells_iter.next().unwrap_or_else(div);
            rows.push(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .px(px(14.0))
                    .py(px(5.0))
                    .child(div().flex_1().text_size(px(12.0 * scale)).text_color(theme.text_secondary).child(def_label.to_string()))
                    .child(mac_cell)
                    .child(win_cell),
            );
        }
        if let Some(error) = &self.record_error {
            rows.push(
                div()
                    .px(px(14.0))
                    .py(px(6.0))
                    .text_size(px(12.0 * scale))
                    .text_color(theme.red)
                    .child(error.clone()),
            );
        }
        let entity_all = cx.entity();
        let on_show = self.on_show_shortcuts.clone();
        rows.push(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px(px(14.0))
                .py(px(10.0))
                .child(
                    div()
                        .text_size(px(11.0 * scale))
                        .text_color(theme.text_muted)
                        .child("Click a binding, then press the new keys (Esc cancels). Changes apply on next launch.".to_string()),
                )
                .child(div().flex_1())
                .child(pill_button(cx, "settings-all-shortcuts", "All shortcuts", false, theme, scale, {
                    let cb = on_show.clone();
                    Rc::new(move |window, cx| {
                        if let Some(cb) = &cb {
                            cb(window, cx);
                        }
                    })
                })),
        );
        let _ = entity_all;
        settings_group(theme, scale, "CUSTOMIZABLE SHORTCUTS", rows)
    }

    /// Captures the next keystroke while a shortcut cell is recording.
    /// Returns true when the keystroke was consumed by recording.
    fn handle_recording_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((id, platform)) = self.recording else {
            return false;
        };
        let key = ev.keystroke.key.as_str();
        if key == "escape" {
            self.recording = None;
            cx.notify();
            return true;
        }
        let combo = canonical_combo(ev);
        if !shortcuts::is_valid_combo(&combo) {
            self.record_error = Some("A shortcut must include Ctrl and a main key.".to_string());
            cx.notify();
            return true;
        }
        if shortcuts::is_taken(&combo, &self.ui.read(cx).shortcut_overrides.clone(), platform, Some(id)) {
            self.record_error = Some(format!("\"{}\" is already taken or reserved.", shortcuts::format_combo(&combo)));
            cx.notify();
            return true;
        }
        let overrides = self.ui.read(cx).shortcut_overrides.clone();
        let mut next = overrides;
        shortcuts::set_override(&mut next, id, platform, &combo);
        let bound_overrides = next.clone();
        self.ui.update(cx, |ui, _| {
            ui.shortcut_overrides = next;
            ui.save();
        });
        crate::views::actions::rebind_all_keys(cx, &bound_overrides);
        self.recording = None;
        self.record_error = None;
        self.toast(cx, format!("Shortcut updated: {}", shortcuts::format_combo(&combo)), Some(ToastKind::Success));
        let _ = window;
        cx.notify();
        true
    }

    fn reset_button(&self, cx: &mut Context<Self>, theme: &Theme, scale: f32) -> Stateful<Div> {
        let tab = self.tab;
        let feedback = self.feedback.clone();
        div()
            .id("settings-reset")
            .group("settings-reset")
            .h(px(28.0))
            .px(px(12.0))
            .rounded_full()
            .border_1()
            .border_color(theme::with_alpha(theme.red, 0.0))
            .flex()
            .items_center()
            .gap(px(7.0))
            .cursor_pointer()
            .hover(move |style| {
                style
                    .bg(theme::tint(theme.red, 0.12))
                    .border_color(theme::tint(theme.red, 0.35))
                    .text_color(theme.red)
            })
            .text_size(px(12.5 * scale))
            .text_color(theme.text_muted)
            .on_click(cx.listener(move |_view, _ev: &ClickEvent, _w, cx| {
                let _ = feedback.update(cx, |fb, cx| {
                    fb.ask_confirm(
                        format!("Restore {} settings to defaults?", tab.label()),
                        "Reset",
                        ConfirmAction::ResetSettingsTab(tab),
                    );
                    cx.notify();
                });
            }))
            .child(
                icon("lucide/rotate-ccw", 13.0, theme.text_muted)
                    .group_hover("settings-reset", move |style| style.text_color(theme.red)),
            )
            .child(format!("Reset {}", tab.label().to_lowercase()))
    }
}

impl Render for SettingsModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.open {
            return div().into_any_element();
        }
        let theme = theme::active(cx);
        let scale = self.scale(cx);
        let win_w = window.bounds().size.width.as_f32();
        let win_h = window.bounds().size.height.as_f32();
        let card_w = 860.0f32.min((win_w - 32.0).max(320.0));
        let card_h = 620.0f32.min((win_h - 32.0).max(320.0));

        let mut nav = div()
            .w(px(196.0))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .px(px(8.0))
            .py(px(12.0))
            .bg(theme.surface_0)
            .border_r_1()
            .border_color(theme.line_soft)
            .track_focus(&self.focus_handle.clone())
            .on_key_down(cx.listener(|view, ev: &KeyDownEvent, window, cx| {
                if view.handle_recording_key(ev, window, cx) {
                    cx.stop_propagation();
                    return;
                }
                let key = ev.keystroke.key.as_str();
                let idx = SettingsTabKind::ALL.iter().position(|t| *t == view.tab).unwrap_or(0);
                let last = SettingsTabKind::ALL.len() - 1;
                let next = match key {
                    "down" | "right" => (idx + 1).min(last),
                    "up" | "left" => idx.saturating_sub(1),
                    "home" => 0,
                    "end" => last,
                    "escape" => {
                        cx.stop_propagation();
                        view.close(cx);
                        return;
                    }
                    _ => return,
                };
                cx.stop_propagation();
                view.tab = SettingsTabKind::ALL[next];
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .px(px(8.0))
                    .pt(px(2.0))
                    .pb(px(12.0))
                    .child(icon("lucide/sliders-horizontal", 16.0, theme.teal))
                    .child(
                        div()
                            .text_size(px(14.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child("Settings".to_string()),
                    ),
            );
        let tab_icons: [(SettingsTabKind, &'static str); 6] = [
            (SettingsTabKind::General, "lucide/sliders-horizontal"),
            (SettingsTabKind::Appearance, "lucide/palette"),
            (SettingsTabKind::Remotes, "lucide/globe"),
            (SettingsTabKind::Ai, "lucide/sparkles"),
            (SettingsTabKind::Terminal, "lucide/terminal"),
            (SettingsTabKind::Shortcuts, "lucide/keyboard"),
        ];
        for (tab, tab_icon) in tab_icons {
            let active = tab == self.tab;
            nav = nav.child(
                div()
                    .id(SharedString::from(format!("settings-nav-{}", tab.label().to_lowercase())))
                    .h(px(32.0))
                    .px(px(10.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .cursor_pointer()
                    .bg(if active { theme.surface_selected } else { theme::hsla(0) })
                    .when(!active, |item| item.hover(move |style| style.bg(theme.surface_hover)))
                    .text_size(px(12.0 * scale))
                    .when(active, |item| item.font_weight(gpui::FontWeight::SEMIBOLD))
                    .text_color(if active { theme.text } else { theme.text_secondary })
                    .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                        view.switch_tab(tab, cx);
                    }))
                    .child(icon(tab_icon, 16.0, if active { theme.teal } else { theme.text_secondary }))
                    .child(tab.label().to_string()),
            );
        }
        let on_changelog_nav = self.on_show_changelog.clone();
        nav = nav
            .child(div().flex_1())
            .child(
                div()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(2.0))
                    .p(px(8.0))
                    .text_size(px(11.0 * scale))
                    .text_color(theme.text_muted)
                    .child(format!("Git Cano v{}", env!("CARGO_PKG_VERSION")))
                    .child(
                        div()
                            .id("settings-nav-whats-new")
                            .cursor_pointer()
                            .text_color(theme.teal)
                            .hover(move |style| style.text_color(theme.blue))
                            .on_click(move |_ev, window, cx| {
                                if let Some(cb) = &on_changelog_nav {
                                    cb(window, cx);
                                }
                            })
                            .child("What's new"),
                    ),
            );

        let entity_close = cx.entity();
        let header = div()
            .flex()
            .items_start()
            .gap(px(8.0))
            .px(px(24.0))
            .pt(px(16.0))
            .pb(px(12.0))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .child(
                        div()
                            .text_size(px(18.0 * scale))
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .text_color(theme.text)
                            .child(self.tab.label().to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(13.0 * scale))
                            .text_color(theme.text_muted)
                            .child(self.tab.description().to_string()),
                    ),
            )
            .child(
                div()
                    .id("settings-close")
                    .size(px(28.0))
                    .rounded_full()
                    .bg(theme::tint(theme.red, 0.08))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .hover(move |style| style.bg(theme::tint(theme.red, 0.18)))
                    .on_click(cx.listener(move |view, _ev: &ClickEvent, _w, cx| {
                        view.close(cx);
                    }))
                    .child(icon("lucide/x", 14.0, theme.red)),
            );
        let _ = entity_close;

        let body = div()
            .id("settings-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px(px(24.0))
            .pb(px(16.0))
            .child(self.tab_body(cx, &theme, scale));

        let footer_right: Div = if self.tab == SettingsTabKind::Ai && self.ai_provider != "none" {
            let entity_t = cx.entity();
            let entity_s = cx.entity();
            let test_label = if self.ai_testing { "Testing…" } else { "Test connection" };
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(pill_button(cx, "settings-ai-test", test_label, false, &theme, scale, {
                    let e = entity_t.clone();
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| view.ai_test(cx));
                    })
                }))
                .child(pill_button(cx, "settings-ai-save", "Save", true, &theme, scale, {
                    let e = entity_s.clone();
                    Rc::new(move |_w, cx| {
                        let _ = e.update(cx, |view, cx| view.ai_save(cx));
                    })
                }))
        } else {
            div().child(self.reset_button(cx, &theme, scale))
        };
        let footer = div()
            .flex()
            .items_center()
            .gap(px(8.0))
            .min_h(px(52.0))
            .px(px(24.0))
            .py(px(10.0))
            .bg(theme.surface_1)
            .border_t_1()
            .border_color(theme.line_soft)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_1()
                    .text_size(px(13.0 * scale))
                    .text_color(theme.text_muted)
                    .child(icon("lucide/check", 13.0, theme.text_muted))
                    .child(if self.tab == SettingsTabKind::Ai {
                        "Save keeps this dialog open".to_string()
                    } else {
                        "Changes apply instantly".to_string()
                    }),
            )
            .child(footer_right);

        let content = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .child(footer);

        let card = div()
            .id("settings-card")
            .w(px(card_w))
            .h(px(card_h))
            .flex()
            .overflow_hidden()
            .rounded(px(theme.radius_card.max(12.0)))
            .border_1()
            .border_color(theme.line_soft)
            .bg(theme.surface_1)
            .font(theme.ui_font())
            .text_size(px(13.0 * scale))
            .text_color(theme.text)
            .shadow(vec![
                gpui::BoxShadow::new(px(0.0), px(24.0), theme.shadow).blur_radius(px(80.0)),
            ])
            .child(nav)
            .child(content);

        div()
            .id("settings-overlay")
            .absolute()
            .occlude()
            .left_0()
            .top_0()
            .right_0()
            .bottom_0()
            .bg(theme::with_alpha(theme.canvas, 0.5))
            .flex()
            .items_center()
            .justify_center()
            .child(card)
            .into_any_element()
    }
}
