//! All user feedback in one place — the GPUI mirror of `stores/uiTransient.ts` (plan §5.3).
//!
//! Rules carried over from `src/renderer/AGENTS.md`: errors open the error dialog (never a toast), everything
//! else is a transient toast, and callers pass the kind explicitly (keyword inference is only the fallback for
//! `notify(message)` without a type). Toast buttons that need to *do* something (Undo) are plain data here —
//! the root view executes the matching action because only it can reach the other entities.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToastKind {
    Success,
    Warning,
    Info,
    Fetch,
    Pull,
    Push,
    Stash,
}

impl ToastKind {
    /// Short label shown in the kind segment, from `TOAST_KINDS` in `App.vue`.
    pub fn label(self) -> &'static str {
        match self {
            ToastKind::Success => "Done",
            ToastKind::Warning => "Warning",
            ToastKind::Info => "Info",
            ToastKind::Fetch => "Fetch",
            ToastKind::Pull => "Pull",
            ToastKind::Push => "Push",
            ToastKind::Stash => "Stash",
        }
    }

    /// Icon name (`set/name` in the extracted icon assets) for the kind segment.
    pub fn icon(self) -> &'static str {
        match self {
            ToastKind::Success => "lucide/check",
            ToastKind::Warning => "lucide/triangle-alert",
            ToastKind::Info => "lucide/info",
            ToastKind::Fetch => "lucide/refresh-cw",
            ToastKind::Pull => "lucide/arrow-down",
            ToastKind::Push => "lucide/arrow-up",
            ToastKind::Stash => "lucide/archive",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Toast {
    pub id: u64,
    pub kind: ToastKind,
    pub message: String,
    /// Optional action-button label (e.g. "Undo"); execution is the root view's job, keyed by `id`.
    pub action_label: Option<String>,
    /// Monotonic counter value at creation; the view compares it after the auto-dismiss timer to drop stale toasts.
    pub generation: u64,
}

/// A pending confirmation (`ConfirmDialog.vue`): the root view renders it and reports the choice back.
#[derive(Debug, Clone)]
pub struct ConfirmRequest {
    pub message: String,
    pub confirm_label: String,
    pub action: ConfirmAction,
}

/// A pending text prompt (`PromptDialog.vue`): the root view renders it with a text input and reports the value back.
#[derive(Debug, Clone)]
pub struct PromptRequest {
    pub label: String,
    pub initial: String,
    pub placeholder: String,
    pub confirm_label: String,
    pub action: PromptAction,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PromptAction {
    AddWorkspace,
    RenameWorkspace(String),
    /// Phase 6 (terminal rename) — declared now so the dialog shape is final.
    RenameTerminalTab {
        repo: String,
        terminal_id: String,
    },
    /// Create a branch at `start` (None = HEAD), checked out, honouring the persisted
    /// local-changes mode (the Vue PromptDialog's branch options, minus the segmented choice).
    CreateBranch {
        repo: String,
        start: Option<String>,
    },
    /// Create a lightweight tag at `hash`.
    CreateTag {
        repo: String,
        hash: String,
    },
    /// Create a stash with the entered message.
    CreateStash {
        repo: String,
    },
}

/// What confirming does. Variants grow with the phases that need them (close repo tab now; terminal kills in Phase 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmAction {
    CloseRepoTab(String),
    KillRepoTerminals(String),
    KillAllTerminals,
    /// Close one terminal tab (Phase 6): ends that tab's shell behind the same confirm as its ✕.
    KillTerminalTab {
        repo: String,
        terminal_id: String,
    },
    /// Discard working-tree changes (Phase 3): `(path, untracked)` pairs pinned at ask time;
    /// `done_message` is the success toast text ("Changes discarded" / "File deleted").
    DiscardFiles {
        repo: String,
        entries: Vec<(String, bool)>,
        done_message: String,
    },
    /// Discard every unstaged (tracked) change in a repo, keeping staged changes.
    DiscardAllUnstaged(String),
    // ---- Phase 5 (sidebar/graph menus) ----
    DeleteBranch {
        repo: String,
        name: String,
    },
    DeleteRemoteBranch {
        repo: String,
        /// BranchInfo name (`origin/main` style, `remotes/` prefix tolerated by core).
        reference: String,
    },
    DeleteTag {
        repo: String,
        name: String,
    },
    DeleteRemoteTag {
        repo: String,
        name: String,
    },
    DropStash {
        repo: String,
        index: u32,
    },
    /// Force-push with lease (`push_branch(force=true)` / plain push when `branch` is None = current).
    ForcePush {
        repo: String,
        branch: Option<String>,
    },
    /// Checkout after the local-changes choice was folded into the confirm message.
    CheckoutConfirmed {
        repo: String,
        reference: String,
        remote: bool,
        local_changes: String,
        /// Display name for the success toast.
        target: String,
    },
    MergeBranch {
        repo: String,
        source: String,
        target: String,
    },
    CherryPickOnto {
        repo: String,
        hash: String,
        target: String,
        short: String,
    },
    RevertCommit {
        repo: String,
        hash: String,
        short: String,
    },
    ResetTo {
        repo: String,
        hash: String,
        short: String,
        mode: String,
    },
    /// The dirty-worktree block for merge/cherry-pick: confirm opens the stash prompt instead.
    OpenStashPrompt {
        repo: String,
    },
    /// Settings tab reset (Phase 7 footer button, behind confirm).
    ResetSettingsTab(SettingsTabKind),
    /// Delete a workspace and its tab list (WorkspaceButton.vue `deleteWorkspace`); repos on disk are untouched.
    DeleteWorkspace(String),
}

/// Settings tabs in nav order (`SETTINGS_TABS` in the Vue store) — shared by
/// the settings modal, the command palette rows and deep links.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsTabKind {
    General,
    Appearance,
    Remotes,
    Ai,
    Terminal,
    Shortcuts,
}

impl SettingsTabKind {
    pub const ALL: [SettingsTabKind; 6] = [
        SettingsTabKind::General,
        SettingsTabKind::Appearance,
        SettingsTabKind::Remotes,
        SettingsTabKind::Ai,
        SettingsTabKind::Terminal,
        SettingsTabKind::Shortcuts,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SettingsTabKind::General => "General",
            SettingsTabKind::Appearance => "Appearance",
            SettingsTabKind::Remotes => "Remotes",
            SettingsTabKind::Ai => "AI",
            SettingsTabKind::Terminal => "Terminal",
            SettingsTabKind::Shortcuts => "Shortcuts",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            SettingsTabKind::General => "Updates, refresh and performance",
            SettingsTabKind::Appearance => "Theme, text and fonts",
            SettingsTabKind::Remotes => "Origin remote and authentication",
            SettingsTabKind::Ai => "AI commit message provider",
            SettingsTabKind::Terminal => "Shell, font and panel",
            SettingsTabKind::Shortcuts => "Custom keyboard shortcuts",
        }
    }
}

#[derive(Debug, Default)]
pub struct Feedback {
    pub toasts: Vec<Toast>,
    /// Errors are a modal dialog, never a toast (one string; the dialog parses segments out of it).
    pub error_dialog: Option<String>,
    pub confirm: Option<ConfirmRequest>,
    pub prompt: Option<PromptRequest>,
    /// Global busy gate (the Vue `withBusy` wrapper): while set, app shortcuts are ignored
    /// except zoom and close-tab, which are handled above the gate.
    pub busy: bool,
    /// Toast id → pinned `(repo, undo journal entry id)` so the Undo button acts on the repo the
    /// action ran in, even if the user switched tabs before clicking it (Phase 3).
    pub undo_actions: std::collections::HashMap<u64, (String, u64)>,
    next_id: u64,
    generation: u64,
}

impl Feedback {
    pub fn notify(&mut self, message: impl Into<String>, kind: Option<ToastKind>) -> u64 {
        let message = message.into();
        // Explicit kinds are respected as-is: callers pass the right kind (`notify_error` for failures), so a
        // message that merely *sounds* like an error must not be reclassified here.
        let kind = match kind {
            Some(k) => k,
            None => {
                if looks_like_error(&message) {
                    self.error_dialog = Some(message);
                    return 0;
                }
                if looks_like_success(&message) {
                    ToastKind::Success
                } else {
                    ToastKind::Info
                }
            }
        };
        self.push_toast(message, kind, None)
    }

    pub fn notify_error(&mut self, message: impl Into<String>) {
        self.error_dialog = Some(message.into());
    }

    pub fn notify_undoable(&mut self, message: impl Into<String>, kind: ToastKind) -> u64 {
        self.push_toast(message.into(), kind, Some("Undo".to_string()))
    }

    /// Pins an undoable toast to a journal entry in a specific repo (taken when the button is clicked).
    pub fn register_undo(&mut self, toast_id: u64, repo: String, journal_id: u64) {
        self.undo_actions.insert(toast_id, (repo, journal_id));
    }

    pub fn take_undo(&mut self, toast_id: u64) -> Option<(String, u64)> {
        self.undo_actions.remove(&toast_id)
    }

    fn push_toast(
        &mut self,
        message: String,
        kind: ToastKind,
        action_label: Option<String>,
    ) -> u64 {
        self.next_id += 1;
        self.generation += 1;
        let id = self.next_id;
        self.toasts.push(Toast {
            id,
            kind,
            message,
            action_label,
            generation: self.generation,
        });
        id
    }

    pub fn dismiss(&mut self, id: u64) {
        self.toasts.retain(|t| t.id != id);
        self.undo_actions.remove(&id);
    }

    /// Removes the toast only if it is still the one created at `generation` (a newer toast with the same slot
    /// must not be dismissed by an older timer).
    pub fn dismiss_if_generation(&mut self, id: u64, generation: u64) {
        self.toasts
            .retain(|t| !(t.id == id && t.generation == generation));
    }

    pub fn close_error_dialog(&mut self) {
        self.error_dialog = None;
    }

    pub fn ask_confirm(
        &mut self,
        message: impl Into<String>,
        confirm_label: impl Into<String>,
        action: ConfirmAction,
    ) {
        self.confirm = Some(ConfirmRequest {
            message: message.into(),
            confirm_label: confirm_label.into(),
            action,
        });
    }

    pub fn take_confirm(&mut self) -> Option<ConfirmRequest> {
        self.confirm.take()
    }

    pub fn ask_prompt(&mut self, request: PromptRequest) {
        self.prompt = Some(request);
    }

    pub fn take_prompt(&mut self) -> Option<PromptRequest> {
        self.prompt.take()
    }
}

/// Keyword inference mirroring `inferToastKind()` (error words → error dialog).
fn looks_like_error(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "error",
        "failed",
        "failure",
        "invalid",
        "not found",
        "no such",
        "fatal",
        "denied",
        "required",
        "cannot",
        "can't",
        "unable",
        "missing",
        "refused",
        "aborted",
    ]
    .iter()
    .any(|w| lower.contains(w))
}

fn looks_like_success(message: &str) -> bool {
    let lower = message.to_ascii_lowercase();
    [
        "success",
        "completed",
        "done",
        "created",
        "pushed",
        "pulled",
        "fetched",
        "saved",
        "deleted",
        "updated",
    ]
    .iter()
    .any(|w| lower.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn errors_go_to_the_dialog_not_a_toast() {
        let mut fb = Feedback::default();
        fb.notify("Push failed: rejected", None);
        assert!(fb.error_dialog.is_some());
        assert!(fb.toasts.is_empty());

        fb.notify_error("No AI configured — set your token first");
        assert_eq!(
            fb.error_dialog.as_deref(),
            Some("No AI configured — set your token first")
        );

        // Explicit non-error kind stays a toast even when the words look bad (the caller owns the classification).
        let id = fb.notify("1 file failed to parse", Some(ToastKind::Warning));
        assert!(id > 0);
        assert_eq!(fb.toasts.len(), 1);
    }

    #[test]
    fn success_inference_and_generation_guard() {
        let mut fb = Feedback::default();
        let id = fb.notify("Branch created", None);
        assert_eq!(fb.toasts[0].kind, ToastKind::Success);
        let stamp = fb.toasts[0].generation;
        fb.dismiss_if_generation(id, stamp + 1);
        assert_eq!(fb.toasts.len(), 1, "a stale timer must not dismiss");
        fb.dismiss_if_generation(id, stamp);
        assert!(fb.toasts.is_empty());
    }
}
