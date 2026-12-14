//! One shell pane: owns a `cano_term::TermSession`, forwards keys/mouse to the
//! PTY and paints via the custom `TermElement`. The tab/panel chrome lives in
//! `state::terminal` + `views::terminal_panel`.
//!
//! Key policy (mirrors the Vue capture rules): combos the app owns in the
//! terminal (Ctrl+T/W/`/Tab, Alt+Enter/R/F4/arrows, Ctrl+=/-/0 font, sync
//! aliases) are left for the app actions; everything else is encoded to PTY
//! bytes here. Selection copy/paste follows `terminalCopy.ts`: Ctrl+Shift+C
//! always copies, Ctrl+C copies only with a selection, paste is bracketed
//! when the application asked for it.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use gpui::prelude::*;
use gpui::{
    App, ClipboardItem, Context, Entity, FocusHandle, Hsla, IntoElement, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, Render, SharedString, Window, div, px,
};
use cano_term::{Selection, TermColors, TermElement, TermSession, measure_cell};

use crate::state::ui::UiSettings;
use crate::theme::{self, Theme};

pub struct TerminalViewDeps {
    pub terminals: Arc<cano_core::terminal::Terminals>,
    pub id: String,
    pub repo: String,
    pub shell: String,
    pub ui: Entity<UiSettings>,
}

pub struct TerminalView {
    ui: Entity<UiSettings>,
    session: Option<Arc<TermSession>>,
    spawn_error: Option<String>,
    focus_handle: FocusHandle,
    title: Option<String>,
    selection: Option<Selection>,
    anchor: Option<(usize, usize)>,
    cell_cache: Option<(String, i32, f32, f32, f32)>,
}

impl TerminalView {
    pub fn new(cx: &mut Context<Self>, deps: TerminalViewDeps) -> TerminalView {
        let focus_handle = cx.focus_handle();
        let (session, mut wake_rx, mut title_rx) = match TermSession::spawn(
            deps.terminals.clone(),
            &deps.id,
            &deps.repo,
            80,
            24,
            &deps.shell,
        ) {
            Ok(parts) => (Some(Arc::new(parts.0)), Some(parts.1), Some(parts.2)),
            Err(e) => {
                return TerminalView {
                    ui: deps.ui,
                    session: None,
                    spawn_error: Some(e),
                    focus_handle,
                    title: None,
                    selection: None,
                    anchor: None,
                    cell_cache: None,
                };
            }
        };
        let session_arc = session.clone().unwrap();
        if let Some(mut rx) = wake_rx.take() {
            cx.spawn(async move |this, cx| {
                while rx.next().await.is_some() {
                    cx.background_executor().timer(Duration::from_millis(8)).await;
                    session_arc.clear_dirty();
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        if let Some(mut rx) = title_rx.take() {
            cx.spawn(async move |this, cx| {
                while let Some(title) = rx.next().await {
                    let _ = this.update(cx, |view, cx| {
                        view.title = Some(title);
                        cx.notify();
                    });
                }
            })
            .detach();
        }
        TerminalView {
            ui: deps.ui,
            session,
            spawn_error: None,
            focus_handle,
            title: None,
            selection: None,
            anchor: None,
            cell_cache: None,
        }
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        window.focus(&self.focus_handle, cx);
    }

    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    pub fn exited(&self) -> bool {
        match &self.session {
            Some(session) => session.exited.load(std::sync::atomic::Ordering::Acquire),
            None => true,
        }
    }

    pub fn has_output(&self) -> bool {
        match &self.session {
            Some(session) => session.got_output.load(std::sync::atomic::Ordering::Acquire),
            None => false,
        }
    }

    fn font_and_size(&mut self, _window: &mut Window, cx: &Context<Self>) -> (gpui::Font, f32) {
        let ui = self.ui.read(cx);
        let scale = (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0);
        let size = ui.terminal_font_size as f32 * scale;
        let font = parse_terminal_font(&ui.terminal_font_family);
        let key = (ui.terminal_font_family.clone(), ui.terminal_font_size, scale);
        let _ = key;
        (font, size)
    }

    fn cell_metrics(&mut self, window: &mut Window, cx: &Context<Self>) -> (f32, f32) {
        let (font, size) = self.font_and_size(window, cx);
        let ui = self.ui.read(cx);
        let key = (
            ui.terminal_font_family.clone(),
            ui.terminal_font_size,
            (ui.font_size as f32 / 14.0) * (ui.zoom as f32 / 100.0),
        );
        if let Some((fam, px, cached_scale, w, h)) = &self.cell_cache
            && *fam == key.0
            && *px == key.1
            && (key.2 - *cached_scale).abs() < f32::EPSILON
        {
            return (*w, *h);
        }
        let (w, h) = measure_cell(window, &font, size);
        self.cell_cache = Some((key.0, key.1, key.2, w, h));
        (w, h)
    }

    fn cell_at(&mut self, window: &mut Window, cx: &Context<Self>, x: f32, y: f32) -> Option<(usize, usize)> {
        let session = self.session.clone()?;
        let (ox, oy, _, _) = session.bounds()?;
        let (cell_w, cell_h) = self.cell_metrics(window, cx);
        if cell_w <= 0.0 || cell_h <= 0.0 {
            return None;
        }
        let col = ((x - ox) / cell_w).floor();
        let line = ((y - oy) / cell_h).floor();
        if col < 0.0 || line < 0.0 {
            return None;
        }
        let (cols, rows) = session.grid_size();
        Some(((col as usize).min(cols.saturating_sub(1)), (line as usize).min(rows.saturating_sub(1))))
    }

    fn normalize_selection(&self, a: (usize, usize), b: (usize, usize)) -> Selection {
        if a <= b {
            (a.1, a.0, b.1, b.0)
        } else {
            (b.1, b.0, a.1, a.0)
        }
    }

    fn selected_text(&self) -> Option<String> {
        let session = self.session.as_ref()?;
        let (sl, sc, el, ec) = self.selection?;
        let snapshot = session.snapshot();
        let mut lines: Vec<String> = Vec::new();
        for line in sl..=el {
            let Some(cells) = snapshot.cells.get(line) else { continue };
            let start = if line == sl { sc } else { 0 };
            let end = if line == el { ec } else { cells.len() };
            let mut text = String::new();
            for cell in cells.iter().skip(start).take(end.saturating_sub(start)) {
                text.push(cell.c);
                if let Some(marks) = cell.zerowidth() {
                    text.extend(marks.iter());
                }
            }
            lines.push(text.trim_end().to_string());
        }
        let joined = lines.join("\n");
        if joined.trim().is_empty() {
            None
        } else {
            Some(joined)
        }
    }

    fn copy_selection(&mut self, cx: &mut Context<Self>) {
        if let Some(text) = self.selected_text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text));
            self.selection = None;
            self.anchor = None;
            cx.notify();
        }
    }

    fn paste(&mut self, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else {
            // Clipboard holds only an image (or nothing readable): TUIs read the
            // OS clipboard themselves on ^V — send the literal control char.
            self.write(b"\x16");
            return;
        };
        let Some(text) = item.text() else {
            self.write(b"\x16");
            return;
        };
        let session = match &self.session {
            Some(s) => s.clone(),
            None => return,
        };
        let mut bytes: Vec<u8> = Vec::new();
        if session.bracketed_paste() {
            bytes.extend_from_slice(b"\x1b[200~");
        }
        bytes.extend_from_slice(text.replace("\r\n", "\r").as_bytes());
        if session.bracketed_paste() {
            bytes.extend_from_slice(b"\x1b[201~");
        }
        self.write(&bytes);
    }

    fn write(&self, bytes: &[u8]) {
        if let Some(session) = &self.session {
            session.write(bytes);
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &ev.keystroke;
        // Plain printable characters arrive through EntityInputHandler commits
        // (the platform IME path, like TextInput) — writing them here too would
        // double every keystroke. Special keys and ctrl/alt chords stay below.
        if !keystroke.modifiers.control
            && !keystroke.modifiers.platform
            && !keystroke.modifiers.alt
            && keystroke.key.chars().count() == 1
            && keystroke.key_char.as_deref().is_some_and(|c| c.chars().count() == 1)
        {
            return;
        }
        let key = keystroke.key.as_str();
        let mods = keystroke.modifiers;
        let ctrl = mods.control || mods.platform;
        let shift = mods.shift;

        // App-owned combos: let the action dispatch handle them (no PTY byte).
        // Ctrl+W is decided by the root (closes the terminal tab behind the same
        // confirm as its ✕ when the keyboard is here).
        let app_owned = (ctrl && matches!(key, "t" | "`" | "tab" | "w"))
            || (ctrl && shift && matches!(key, "f" | "l" | "p"))
            || (mods.alt && matches!(key, "enter" | "r" | "f4"))
            || (mods.alt && matches!(key, "left" | "right" | "up" | "down"));
        if app_owned {
            return;
        }
        // Terminal font zoom (Vue capture twin): handled here, not by app zoom.
        if ctrl && matches!(key, "=" | "+" | "-" | "0") {
            self.ui.update(cx, |ui, _| {
                if key == "0" {
                    ui.terminal_font_size = 14;
                } else {
                    ui.step_terminal_font_size(if key == "-" { -1 } else { 1 });
                }
                ui.save();
            });
            cx.stop_propagation();
            cx.notify();
            return;
        }
        // Copy/paste decisions (terminalCopyDecision).
        if ctrl && shift && key == "c" {
            self.copy_selection(cx);
            cx.stop_propagation();
            return;
        }
        if ctrl && key == "c" {
            if self.selection.is_some() {
                self.copy_selection(cx);
                cx.stop_propagation();
                return;
            }
            self.write(b"\x03");
            cx.stop_propagation();
            return;
        }
        if ctrl && key == "v" {
            self.paste(cx);
            cx.stop_propagation();
            return;
        }

        if let Some(bytes) = encode_key(keystroke) {
            let is_escape = key == "escape";
            self.write(&bytes);
            if is_escape {
                // Focus is inside the shell: Esc belongs to the shell/TUI.
                cx.stop_propagation();
            }
        }
    }

    fn on_mouse_down_left(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        // No explicit focus() here: focusing during mouse-down dispatch
        // (on top of GPUI's own click-focus of the track_focus element)
        // drops subsequent key delivery in GPUI 0.3 — verified empirically.
        let pos = (ev.position.x.as_f32(), ev.position.y.as_f32());
        if let Some(cell) = self.cell_at(window, cx, pos.0, pos.1) {
            self.anchor = Some(cell);
            self.selection = Some((cell.1, cell.0, cell.1, cell.0 + 1));
            cx.notify();
        }
    }

    fn on_mouse_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some(anchor) = self.anchor else { return };
        let pos = (ev.position.x.as_f32(), ev.position.y.as_f32());
        let Some(cell) = self.cell_at(window, cx, pos.0, pos.1) else { return };
        let next = self.normalize_selection(anchor, cell);
        // End exclusive: extend one past the hovered cell on the end line.
        let next = (next.0, next.1, next.2, next.3 + 1);
        if Some(next) != self.selection {
            self.selection = Some(next);
            cx.notify();
        }
    }

    fn on_mouse_up(&mut self, _ev: &gpui::MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        // Focus on mouse-up, not down: GPUI's own click-focus (blur when the
        // hit element is the custom grid element) runs during mouse-down
        // dispatch and would override a focus() call made there.
        window.focus(&self.focus_handle, cx);
        self.anchor = None;
        // A click without drag clears the selection (next mouse-down re-anchors).
        if let Some((sl, sc, el, ec)) = self.selection
            && sl == el
            && ec == sc + 1
        {
            // keep single-cell selection visible until next press (matches drag start)
        }
        cx.notify();
    }

    fn on_scroll_wheel(&mut self, ev: &gpui::ScrollEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = &self.session else { return };
        let lines = match ev.delta {
            gpui::ScrollDelta::Lines(point) => -(point.y as i32),
            gpui::ScrollDelta::Pixels(point) => {
                let y = point.y.as_f32();
                if y > 0.0 {
                    -((y / (px(40.0).as_f32())).ceil() as i32)
                } else {
                    -((y / (px(40.0).as_f32())).floor() as i32)
                }
            }
        };
        if lines != 0 {
            session.scroll(lines);
            cx.notify();
        }
    }
}

pub(crate) fn parse_terminal_font(spec: &str) -> gpui::Font {
    let names: Vec<String> = spec
        .split(',')
        .map(|n| n.trim().trim_matches('\'').trim_matches('"').to_string())
        .filter(|n| !n.is_empty())
        .collect();
    let first = names.first().cloned().unwrap_or_else(|| "monospace".to_string());
    let mut font = gpui::font(first);
    let fallbacks: Vec<String> = names.into_iter().skip(1).collect();
    if !fallbacks.is_empty() {
        font.fallbacks = Some(gpui::FontFallbacks::from_fonts(fallbacks));
    }
    font
}

fn term_colors(theme: &Theme, ui: &UiSettings) -> TermColors {
    let (bg, fg) = match ui.terminal_background.as_str() {
        "soft" => (theme.surface_1, theme.text),
        "paper" => (theme::hsla(0xf2ead8ff), theme::hsla(0x2a2418ff)),
        "custom" => {
            let bg = parse_hex(&ui.terminal_background_color).unwrap_or(theme.canvas);
            let lum = luminance(bg);
            let fg = if lum > 0.6 {
                theme::hsla(0x1a1a1aff)
            } else {
                theme.text
            };
            (bg, fg)
        }
        _ => (theme.canvas, theme.text),
    };
    TermColors {
        fg,
        bg,
        cursor: fg,
        selection_bg: theme.surface_selected,
    }
}

fn luminance(c: Hsla) -> f32 {
    // Hsla components are 0..1 (h in turns); approximate with lightness.
    c.l
}

fn parse_hex(hex: &str) -> Option<Hsla> {
    let bytes = hex.strip_prefix('#')?;
    if bytes.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(bytes, 16).ok()?;
    Some(theme::hsla((v << 8) | 0xff))
}

/// Encodes a keystroke to the bytes xterm would send for it. Returns `None`
/// for keys with no terminal meaning (function-key chords the app owns are
/// filtered by the caller).
fn encode_key(keystroke: &gpui::Keystroke) -> Option<Vec<u8>> {
    let key = keystroke.key.as_str();
    let mods = keystroke.modifiers;
    let ctrl = mods.control || mods.platform;
    let alt = mods.alt;
    let mod_code = 1 + (mods.shift as u32) + (alt as u32 * 2) + (ctrl as u32 * 4);

    let mut out: Vec<u8> = Vec::new();
    if alt && !ctrl {
        out.push(0x1b);
    }

    // Control chords: letters map to C0 codes; a few symbols have their own.
    if ctrl {
        if key.len() == 1 {
            let ch = key.chars().next().unwrap();
            if ch.is_ascii_alphabetic() {
                let byte = (ch.to_ascii_lowercase() as u8).wrapping_sub(b'a').wrapping_add(1);
                out.push(byte);
                return Some(out);
            }
            let byte = match ch {
                '[' => 27,
                '\\' => 28,
                ']' => 29,
                '^' => 30,
                '_' => 31,
                ' ' => 0,
                '2' => 0,
                '3' => 27,
                '4' => 28,
                '5' => 29,
                '6' => 30,
                '7' => 31,
                '8' => 127,
                _ => return None,
            };
            out.push(byte);
            return Some(out);
        }
        if key == "enter" {
            out.push(b'\n');
            return Some(out);
        }
        if key == "backspace" {
            out.push(8);
            return Some(out);
        }
        // Remaining ctrl combos (arrows etc.) fall through to the table below
        // with their modifier code.
    }

    let csi = |params: &str| -> Vec<u8> {
        let mut v = out.clone();
        v.extend_from_slice(b"\x1b[");
        v.extend_from_slice(params.as_bytes());
        v
    };
    let with_mod = |letter: &str| -> Vec<u8> {
        if mod_code > 1 {
            csi(&format!("1;{mod_code}{letter}"))
        } else {
            csi(letter)
        }
    };

    let bytes: Vec<u8> = match key {
        "enter" => {
            let mut v = out;
            v.push(if mods.shift { b'\n' } else { b'\r' });
            v
        }
        "tab" => {
            if mods.shift {
                csi("Z")
            } else {
                let mut v = out;
                v.push(b'\t');
                v
            }
        }
        "backspace" => {
            let mut v = out;
            v.push(0x7f);
            v
        }
        "escape" => {
            let mut v = out;
            v.push(0x1b);
            v
        }
        "up" => with_mod("A"),
        "down" => with_mod("B"),
        "right" => with_mod("C"),
        "left" => with_mod("D"),
        "home" => {
            if mod_code > 1 { with_mod("H") } else { csi("H") }
        }
        "end" => {
            if mod_code > 1 { with_mod("F") } else { csi("F") }
        }
        "pageup" => tilde_seq(5, mod_code, &out),
        "pagedown" => tilde_seq(6, mod_code, &out),
        "delete" => tilde_seq(3, mod_code, &out),
        "insert" => tilde_seq(2, mod_code, &out),
        "f1" => fkey_seq(1, mod_code, &out),
        "f2" => fkey_seq(2, mod_code, &out),
        "f3" => fkey_seq(3, mod_code, &out),
        "f4" => fkey_seq(4, mod_code, &out),
        "f5" => tilde_seq(15, mod_code, &out),
        "f6" => tilde_seq(17, mod_code, &out),
        "f7" => tilde_seq(18, mod_code, &out),
        "f8" => tilde_seq(19, mod_code, &out),
        "f9" => tilde_seq(20, mod_code, &out),
        "f10" => tilde_seq(21, mod_code, &out),
        "f11" => tilde_seq(23, mod_code, &out),
        "f12" => tilde_seq(24, mod_code, &out),
        _ => {
            // Printable characters (key_char carries the composed char incl. shift).
            let ch = keystroke.key_char.as_deref().unwrap_or(key);
            if ch.chars().count() == 1 && !ctrl {
                let mut v = out;
                v.extend_from_slice(ch.as_bytes());
                v
            } else {
                return None;
            }
        }
    };
    Some(bytes)
}

fn tilde_seq(code: u32, mod_code: u32, prefix: &[u8]) -> Vec<u8> {
    let mut v = prefix.to_vec();
    v.extend_from_slice(b"\x1b[");
    if mod_code > 1 {
        v.extend_from_slice(format!("{code};{mod_code}~").as_bytes());
    } else {
        v.extend_from_slice(format!("{code}~").as_bytes());
    }
    v
}

fn fkey_seq(n: u32, mod_code: u32, prefix: &[u8]) -> Vec<u8> {
    if mod_code > 1 {
        let letter = match n {
            1 => "P",
            2 => "Q",
            3 => "R",
            _ => "S",
        };
        let mut v = prefix.to_vec();
        v.extend_from_slice(b"\x1b[");
        v.extend_from_slice(format!("1;{mod_code}{letter}").as_bytes());
        return v;
    }
    let mut v = prefix.to_vec();
    v.extend_from_slice(match n {
        1 => b"\x1bOP",
        2 => b"\x1bOQ",
        3 => b"\x1bOR",
        _ => b"\x1bOS",
    });
    v
}

/// Printable text (including IME composition commits) is delivered here by
/// the platform, exactly as for `TextInput`; the terminal has no local text
/// buffer, so range queries report empty and composition previews are not
/// sent to the shell until committed.
impl gpui::EntityInputHandler for TerminalView {
    fn text_for_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        _actual_range: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<gpui::UTF16Selection> {
        Some(gpui::UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn set_selected_text_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(0)
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        None
    }

    fn bounds_for_range(
        &mut self,
        _range_utf16: std::ops::Range<usize>,
        bounds: gpui::Bounds<gpui::Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui::Bounds<gpui::Pixels>> {
        // Position the IME candidate window at the shell cursor cell.
        let session = self.session.clone()?;
        let (cell_w, cell_h) = self.cell_metrics(window, cx);
        let cursor = session.snapshot().cursor?;
        Some(gpui::Bounds {
            origin: gpui::point(
                bounds.origin.x + px(cursor.0 as f32 * cell_w),
                bounds.origin.y + px(cursor.1 as f32 * cell_h),
            ),
            size: gpui::size(px(cell_w), px(cell_h)),
        })
    }

    fn character_index_for_point(
        &mut self,
        _point: gpui::Point<gpui::Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(0)
    }

    fn unmark_text(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {}

    fn replace_text_in_range(
        &mut self,
        _range_utf16: Option<std::ops::Range<usize>>,
        new_text: &str,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        if !new_text.is_empty() {
            self.write(new_text.as_bytes());
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range_utf16: Option<std::ops::Range<usize>>,
        _new_text: &str,
        _new_selected_range_utf16: Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) {
        // Composition preview stays local to the IME (not sent to the shell).
    }
}

impl Render for TerminalView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = theme::active(cx);
        let ui = self.ui.read(cx).clone();
        let colors = term_colors(&theme, &ui);
        let (font, font_size) = self.font_and_size(window, cx);
        let focused = self.focus_handle.is_focused(window);

        let mut div_el = div()
            .id(SharedString::from(format!("term-view")))
            .track_focus(&self.focus_handle.clone())
            .relative()
            .size_full()
            .min_h_0()
            .bg(colors.bg)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down_left))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_scroll(cx.listener(Self::on_scroll_wheel));

        if let Some(error) = &self.spawn_error {
            div_el = div_el.child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(16.0))
                    .text_size(px(13.0))
                    .text_color(theme.red)
                    .child(error.clone()),
            );
            return div_el.into_any_element();
        }
        if let Some(session) = &self.session {
            let element = TermElement::new(
                session.clone(),
                font,
                font_size,
                colors,
                focused,
                self.selection,
            )
            .with_handler(cx.entity(), self.focus_handle.clone());
            div_el = div_el.child(element);
            if self.exited() {
                div_el = div_el.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .px(px(10.0))
                        .py(px(6.0))
                        .text_size(px(12.0))
                        .font(theme.ui_font())
                        .text_color(theme.text_muted)
                        .child("Shell exited — close this tab to remove it".to_string()),
                );
            } else if !self.has_output() {
                // The bundled ConPTY withholds a new shell's first screen for ~3 s.
                div_el = div_el.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_0()
                        .px(px(10.0))
                        .py(px(6.0))
                        .text_size(px(12.0))
                        .font(theme.ui_font())
                        .text_color(theme.text_muted)
                        .child("Starting shell…".to_string()),
                );
            }
        }
        div_el.into_any_element()
    }
}
