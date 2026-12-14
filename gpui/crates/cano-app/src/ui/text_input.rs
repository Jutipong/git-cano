//! Text input component (plan §5.7): single- and multi-line, IME via GPUI's `EntityInputHandler`
//! (the platform text-input protocol — this is what makes Thai/IME composition work on Windows/macOS),
//! selection, clipboard, undo/redo, word jumps, Home/End per line.
//!
//! The handler surface follows GPUI 0.3's documented input protocol (the same one its `examples/input.rs`
//! demonstrates); the editing model (multiline wrap, scroll-into-view, undo snapshots, cluster/word
//! boundaries) is ours. The cursor never blinks (plan rule 3.9: blinking costs idle CPU on the old build).

use std::ops::Range;

use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, GlobalElementId, KeyBinding, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ShapedLine,
    SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window, actions, div, fill,
    point, prelude::*, px, relative, size,
};

use crate::theme::{self, Theme};

actions!(
    cano_text_input,
    [
        Backspace,
        Delete,
        Left,
        Right,
        SelectLeft,
        SelectRight,
        WordLeft,
        WordRight,
        SelectWordLeft,
        SelectWordRight,
        SelectAll,
        Home,
        End,
        DocumentStart,
        DocumentEnd,
        Paste,
        Cut,
        Copy,
        Undo,
        Redo,
    ]
);

/// Registers the editing keybindings (call once at startup).
pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, None),
        KeyBinding::new("delete", Delete, None),
        KeyBinding::new("left", Left, None),
        KeyBinding::new("right", Right, None),
        KeyBinding::new("shift-left", SelectLeft, None),
        KeyBinding::new("shift-right", SelectRight, None),
        KeyBinding::new("ctrl-left", WordLeft, None),
        KeyBinding::new("ctrl-right", WordRight, None),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, None),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, None),
        KeyBinding::new("home", Home, None),
        KeyBinding::new("end", End, None),
        KeyBinding::new("ctrl-home", DocumentStart, None),
        KeyBinding::new("ctrl-end", DocumentEnd, None),
        KeyBinding::new("ctrl-a", SelectAll, None),
        KeyBinding::new("cmd-a", SelectAll, None),
        KeyBinding::new("ctrl-v", Paste, None),
        KeyBinding::new("cmd-v", Paste, None),
        KeyBinding::new("ctrl-c", Copy, None),
        KeyBinding::new("cmd-c", Copy, None),
        KeyBinding::new("ctrl-x", Cut, None),
        KeyBinding::new("cmd-x", Cut, None),
        KeyBinding::new("ctrl-z", Undo, None),
        KeyBinding::new("cmd-z", Undo, None),
        KeyBinding::new("ctrl-shift-z", Redo, None),
        KeyBinding::new("ctrl-y", Redo, None),
        KeyBinding::new("cmd-shift-z", Redo, None),
    ]);
}

#[derive(Clone)]
struct Snapshot {
    content: String,
    selected_range: Range<usize>,
}

pub struct TextInput {
    focus_handle: FocusHandle,
    content: SharedString,
    placeholder: SharedString,
    selected_range: Range<usize>,
    selection_reversed: bool,
    marked_range: Option<Range<usize>>,
    last_layouts: Vec<ShapedLine>,
    last_line_ranges: Vec<Range<usize>>,
    last_bounds: Option<Bounds<Pixels>>,
    /// Line height (px) of the last painted layout; mouse/IME mapping needs it without a Window at hand.
    last_line_height: f32,
    scroll_x: f32,
    scroll_y: f32,
    is_selecting: bool,
    /// Read-only inputs (commit mode's summary box) accept selection/movement but no edits.
    pub read_only: bool,
    pub multiline: bool,
    /// Password fields (Settings AI token / GitHub PAT): the paint shows one
    /// bullet per character; selection/click mapping is approximate (display
    /// only — the stored value is untouched).
    pub password: bool,
    undo_stack: Vec<Snapshot>,
    redo_stack: Vec<Snapshot>,
}

impl TextInput {
    pub fn new(
        cx: &mut Context<Self>,
        placeholder: impl Into<SharedString>,
        initial: String,
        multiline: bool,
    ) -> Self {
        let end = initial.len();
        TextInput {
            focus_handle: cx.focus_handle(),
            content: SharedString::from(initial),
            placeholder: placeholder.into(),
            selected_range: end..end,
            selection_reversed: false,
            marked_range: None,
            last_layouts: Vec::new(),
            last_line_ranges: Vec::new(),
            last_bounds: None,
            last_line_height: 0.0,
            scroll_x: 0.0,
            scroll_y: 0.0,
            is_selecting: false,
            read_only: false,
            multiline,
            password: false,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        }
    }

    pub fn value(&self) -> &str {
        &self.content
    }

    pub fn set_placeholder(&mut self, placeholder: impl Into<SharedString>) {
        self.placeholder = placeholder.into();
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        self.focus_handle.is_focused(window)
    }

    /// Programmatic set without a Window (observer callbacks have no Window handle): replaces the text,
    /// puts the cursor at the end, and clears the undo history. The IME platform is re-synced on the next paint.
    pub fn set_value_programmatic(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        let text = text.into();
        self.content = SharedString::from(text.clone());
        self.selected_range = text.len()..text.len();
        self.selection_reversed = false;
        self.marked_range = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        cx.notify();
    }

    /// Programmatic set (e.g. an AI-generated message landing in the commit box): replaces the text, puts the
    /// cursor at the end, and clears the undo history (the new text is not the user's typing).
    pub fn set_value(
        &mut self,
        text: impl Into<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = text.into();
        self.content = SharedString::from(text.clone());
        self.selected_range = text.len()..text.len();
        self.selection_reversed = false;
        self.marked_range = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn push_undo(&mut self) {
        self.undo_stack.push(Snapshot {
            content: self.content.to_string(),
            selected_range: self.selected_range.clone(),
        });
        if self.undo_stack.len() > 100 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn undo(&mut self, _: &Undo, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let Some(prev) = self.undo_stack.pop() else {
            return;
        };
        self.redo_stack.push(Snapshot {
            content: self.content.to_string(),
            selected_range: self.selected_range.clone(),
        });
        self.content = SharedString::from(prev.content);
        self.selected_range = prev.selected_range;
        self.selection_reversed = false;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn redo(&mut self, _: &Redo, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let Some(next) = self.redo_stack.pop() else {
            return;
        };
        self.undo_stack.push(Snapshot {
            content: self.content.to_string(),
            selected_range: self.selected_range.clone(),
        });
        self.content = SharedString::from(next.content);
        self.selected_range = next.selected_range;
        self.selection_reversed = false;
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn cursor_offset(&self) -> usize {
        if self.selection_reversed {
            self.selected_range.start
        } else {
            self.selected_range.end
        }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected_range = offset..offset;
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.selection_reversed {
            self.selected_range.start = offset;
        } else {
            self.selected_range.end = offset;
        }
        if self.selected_range.end < self.selected_range.start {
            self.selection_reversed = !self.selection_reversed;
            self.selected_range = self.selected_range.end..self.selected_range.start;
        }
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(
                prev_boundary(&self.content, self.cursor_offset()),
                window,
                cx,
            );
        } else {
            self.move_to(self.selected_range.start, window, cx);
        }
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected_range.is_empty() {
            self.move_to(
                next_boundary(&self.content, self.cursor_offset()),
                window,
                cx,
            );
        } else {
            self.move_to(self.selected_range.end, window, cx);
        }
    }

    fn select_left(&mut self, _: &SelectLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(
            prev_boundary(&self.content, self.cursor_offset()),
            window,
            cx,
        );
    }

    fn select_right(&mut self, _: &SelectRight, window: &mut Window, cx: &mut Context<Self>) {
        self.select_to(
            next_boundary(&self.content, self.cursor_offset()),
            window,
            cx,
        );
    }

    fn word_left(&mut self, _: &WordLeft, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(
            prev_word_boundary(&self.content, self.cursor_offset()),
            window,
            cx,
        );
    }

    fn word_right(&mut self, _: &WordRight, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(
            next_word_boundary(&self.content, self.cursor_offset()),
            window,
            cx,
        );
    }

    fn select_word_left(
        &mut self,
        _: &SelectWordLeft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(
            prev_word_boundary(&self.content, self.cursor_offset()),
            window,
            cx,
        );
    }

    fn select_word_right(
        &mut self,
        _: &SelectWordRight,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.select_to(
            next_word_boundary(&self.content, self.cursor_offset()),
            window,
            cx,
        );
    }

    fn select_all(&mut self, _: &SelectAll, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx);
    }

    fn home(&mut self, _: &Home, window: &mut Window, cx: &mut Context<Self>) {
        let offset = if self.multiline {
            line_start(&self.content, self.cursor_offset())
        } else {
            0
        };
        self.move_to(offset, window, cx);
    }

    fn end(&mut self, _: &End, window: &mut Window, cx: &mut Context<Self>) {
        let offset = if self.multiline {
            line_end(&self.content, self.cursor_offset())
        } else {
            self.content.len()
        };
        self.move_to(offset, window, cx);
    }

    fn document_start(&mut self, _: &DocumentStart, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
    }

    fn document_end(&mut self, _: &DocumentEnd, window: &mut Window, cx: &mut Context<Self>) {
        self.move_to(self.content.len(), window, cx);
    }

    fn backspace(&mut self, _: &Backspace, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        if self.selected_range.is_empty() {
            let prev = prev_boundary(&self.content, self.cursor_offset());
            if prev == self.cursor_offset() {
                window.play_system_bell();
                return;
            }
            self.select_to(prev, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn delete(&mut self, _: &Delete, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        if self.selected_range.is_empty() {
            let next = next_boundary(&self.content, self.cursor_offset());
            if next == self.cursor_offset() {
                window.play_system_bell();
                return;
            }
            self.select_to(next, window, cx);
        }
        self.replace_text_in_range(None, "", window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
            let text = if self.multiline {
                text
            } else {
                text.replace(['\n', '\r'], " ")
            };
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if !self.selected_range.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(
                self.content[self.selected_range.clone()].to_string(),
            ));
        }
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.read_only || self.selected_range.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(
            self.content[self.selected_range.clone()].to_string(),
        ));
        self.replace_text_in_range(None, "", window, cx);
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.is_selecting = true;
        window.request_virtual_keyboard();
        if event.modifiers.shift {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        } else {
            self.move_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _window: &mut Window, _: &mut Context<Self>) {
        self.is_selecting = false;
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_selecting {
            self.select_to(self.index_for_mouse_position(event.position), window, cx);
        }
    }

    fn index_for_mouse_position(&self, position: Point<Pixels>) -> usize {
        let (Some(bounds), lh) = (self.last_bounds.as_ref(), self.last_line_height) else {
            return self.cursor_offset();
        };
        if lh <= 0.0 || self.last_layouts.is_empty() {
            return self.cursor_offset();
        }
        let local_y = (position.y - bounds.top()).as_f32() + self.scroll_y;
        let line_idx = ((local_y / lh).floor().max(0.0) as usize).min(self.last_layouts.len() - 1);
        let line = &self.last_layouts[line_idx];
        let mut local_x = (position.x - bounds.left()).as_f32();
        if !self.multiline {
            local_x += self.scroll_x;
        }
        let range = &self.last_line_ranges[line_idx];
        (range.start + line.closest_index_for_x(px(local_x.max(0.0)))).min(self.content.len())
    }

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut utf8_offset = 0;
        let mut utf16_count = 0;
        for ch in self.content.chars() {
            if utf16_count >= offset {
                break;
            }
            utf16_count += ch.len_utf16();
            utf8_offset += ch.len_utf8();
        }
        utf8_offset
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        let mut utf16_offset = 0;
        let mut utf8_count = 0;
        for ch in self.content.chars() {
            if utf8_count >= offset {
                break;
            }
            utf16_offset += ch.len_utf16();
            utf8_count += ch.len_utf8();
        }
        utf16_offset
    }

    fn range_to_utf16(&self, range: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(range.start)..self.offset_to_utf16(range.end)
    }

    fn range_from_utf16(&self, range_utf16: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(range_utf16.start)..self.offset_from_utf16(range_utf16.end)
    }
}

impl EntityInputHandler for TextInput {
    fn text_for_range(
        &mut self,
        range_utf16: Range<usize>,
        actual_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let range = self.range_from_utf16(&range_utf16);
        actual_range.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected_range),
            reversed: self.selection_reversed,
        })
    }

    fn set_selected_text_range(
        &mut self,
        range_utf16: Range<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.selected_range = self.range_from_utf16(&range_utf16);
        self.selection_reversed = false;
        window.notify_text_selection_changed(&self.focus_handle);
        cx.notify();
    }

    fn text_length_utf16(
        &mut self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.content.encode_utf16().count())
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.marked_range
            .as_ref()
            .map(|range| self.range_to_utf16(range))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked_range = None;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        self.push_undo();
        self.content = SharedString::from(format!(
            "{}{}{}",
            &self.content[..range.start],
            new_text,
            &self.content[range.end..]
        ));
        self.selected_range = range.start + new_text.len()..range.start + new_text.len();
        self.selection_reversed = false;
        self.marked_range.take();
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<Range<usize>>,
        new_text: &str,
        new_selected_range_utf16: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.read_only {
            return;
        }
        let range = range_utf16
            .as_ref()
            .map(|r| self.range_from_utf16(r))
            .or_else(|| self.marked_range.clone())
            .unwrap_or_else(|| self.selected_range.clone());
        // One undo step per composition, taken when a fresh mark begins.
        if self.marked_range.is_none() {
            self.push_undo();
        }
        self.content = SharedString::from(format!(
            "{}{}{}",
            &self.content[..range.start],
            new_text,
            &self.content[range.end..]
        ));
        if !new_text.is_empty() {
            self.marked_range = Some(range.start..range.start + new_text.len());
        } else {
            self.marked_range = None;
        }
        let insertion_start_utf16 = self.offset_to_utf16(range.start);
        let inserted_length_utf16 = new_text.encode_utf16().count();
        self.selected_range = new_selected_range_utf16
            .map(|selected| {
                self.range_from_utf16(
                    &(insertion_start_utf16 + selected.start.min(inserted_length_utf16)
                        ..insertion_start_utf16 + selected.end.min(inserted_length_utf16)),
                )
            })
            .unwrap_or_else(|| range.start + new_text.len()..range.start + new_text.len());
        self.selection_reversed = false;
        window.notify_text_input_changed(&self.focus_handle);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let (line_idx, line, line_range) = self.line_for_offset(range.start)?;
        if line.text != self.content[line_range.clone()] {
            // Stale layout (content changed since paint, or the placeholder is showing): the IME re-queries
            // after the next paint.
            return None;
        }
        let local_start = range.start - line_range.start;
        let local_end = (range.end - line_range.start).min(line_range.end - line_range.start);
        let x_offset = if self.multiline { 0.0 } else { -self.scroll_x };
        Some(Bounds::from_corners(
            point(
                bounds.left() + px(line.x_for_index(local_start).as_f32() + x_offset),
                bounds.top() + px((line_idx as f32 * self.last_line_height) - self.scroll_y),
            ),
            point(
                bounds.left() + px(line.x_for_index(local_end).as_f32() + x_offset),
                bounds.top() + px(((line_idx + 1) as f32 * self.last_line_height) - self.scroll_y),
            ),
        ))
    }

    fn selection_bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        bounds: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Bounds<Pixels>> {
        let range = self.range_from_utf16(&range_utf16);
        let mut out = Vec::new();
        for (idx, (line, line_range)) in self
            .last_layouts
            .iter()
            .zip(self.last_line_ranges.iter())
            .enumerate()
        {
            let rect_start = range.start.max(line_range.start);
            let rect_end = range.end.min(line_range.end);
            if rect_start >= rect_end && !(rect_start == rect_end && rect_start < line_range.end) {
                continue;
            }
            let x_offset = if self.multiline { 0.0 } else { -self.scroll_x };
            out.push(Bounds::from_corners(
                point(
                    bounds.left()
                        + px(line.x_for_index(rect_start - line_range.start).as_f32() + x_offset),
                    bounds.top() + px((idx as f32 * self.last_line_height) - self.scroll_y),
                ),
                point(
                    bounds.left()
                        + px(line.x_for_index(rect_end - line_range.start).as_f32() + x_offset),
                    bounds.top() + px(((idx + 1) as f32 * self.last_line_height) - self.scroll_y),
                ),
            ));
        }
        let _ = (window, cx);
        out
    }

    fn character_index_for_point(
        &mut self,
        point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let line_point = self.last_bounds?.localize(&point)?;
        let lh = self.last_line_height;
        if lh <= 0.0 || self.last_layouts.is_empty() {
            return None;
        }
        let y = line_point.y.as_f32() + self.scroll_y;
        let line_idx = ((y / lh).floor().max(0.0) as usize).min(self.last_layouts.len() - 1);
        let line = &self.last_layouts[line_idx];
        let mut x = line_point.x.as_f32();
        if !self.multiline {
            x += self.scroll_x;
        }
        let utf8_index = line_range_start(&self.last_line_ranges, line_idx)
            + line.closest_index_for_x(px(x.max(0.0)));
        Some(self.offset_to_utf16(utf8_index))
    }
}

fn line_range_start(ranges: &[Range<usize>], idx: usize) -> usize {
    ranges.get(idx).map(|r| r.start).unwrap_or(0)
}

impl TextInput {
    fn line_for_offset(&self, offset: usize) -> Option<(usize, &ShapedLine, Range<usize>)> {
        for (idx, range) in self.last_line_ranges.iter().enumerate() {
            if offset >= range.start && offset <= range.end {
                return Some((idx, &self.last_layouts[idx], range.clone()));
            }
        }
        let idx = self.last_line_ranges.len().saturating_sub(1);
        Some((
            idx,
            self.last_layouts.get(idx)?,
            self.last_line_ranges.get(idx)?.clone(),
        ))
    }
}

// ---- text boundaries (pure helpers, unit-tested below) ----

/// Combining marks glue to the preceding base character (Thai vowels/tone marks included), as do ZWJ and
/// variation selectors — cursor movement steps over whole clusters, never into the middle of one.
fn is_combining(ch: char) -> bool {
    matches!(ch,
        '\u{0300}'..='\u{036F}'
        | '\u{0E31}'
        | '\u{0E32}'..='\u{0E33}'
        | '\u{0E34}'..='\u{0E3A}'
        | '\u{0E47}'..='\u{0E4E}'
        | '\u{1AB0}'..='\u{1AFF}'
        | '\u{1DC0}'..='\u{1DFF}'
        | '\u{20D0}'..='\u{20FF}'
        | '\u{FE00}'..='\u{FE0F}'
        | '\u{FE20}'..='\u{FE2F}'
        | '\u{200D}')
}

fn cluster_starts(text: &str) -> Vec<usize> {
    text.char_indices()
        .map(|(idx, _)| idx)
        .filter(|&idx| idx == 0 || !is_combining(text[idx..].chars().next().unwrap()))
        .collect()
}

fn prev_boundary(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    cluster_starts(text)
        .into_iter()
        .rev()
        .find(|&s| s < offset)
        .unwrap_or(0)
}

fn next_boundary(text: &str, offset: usize) -> usize {
    cluster_starts(text)
        .into_iter()
        .find(|&s| s > offset)
        .unwrap_or(text.len())
}

fn prev_char_index(text: &str, offset: usize) -> usize {
    text[..offset.min(text.len())]
        .char_indices()
        .last()
        .map(|(idx, _)| idx)
        .unwrap_or(0)
}

fn next_char_index(text: &str, offset: usize) -> usize {
    text[offset.min(text.len())..]
        .char_indices()
        .nth(1)
        .map(|(rel, _)| offset + rel)
        .unwrap_or(text.len())
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum CharClass {
    Space,
    Word,
    Punct,
}

fn class_of(ch: char) -> CharClass {
    if ch.is_whitespace() {
        CharClass::Space
    } else if ch.is_alphanumeric() || ch == '_' {
        CharClass::Word
    } else {
        CharClass::Punct
    }
}

fn char_before(text: &str, offset: usize) -> Option<char> {
    let idx = prev_char_index(text, offset);
    text[idx..].chars().next()
}

fn char_after(text: &str, offset: usize) -> Option<char> {
    text[offset.min(text.len())..].chars().next()
}

fn prev_word_boundary(text: &str, offset: usize) -> usize {
    let mut idx = offset.min(text.len());
    while idx > 0 {
        match char_before(text, idx) {
            Some(ch) if ch.is_whitespace() => idx = prev_char_index(text, idx),
            _ => break,
        }
    }
    let Some(first) = char_before(text, idx) else {
        return 0;
    };
    let class = class_of(first);
    while idx > 0 {
        match char_before(text, idx) {
            Some(ch) if class_of(ch) == class => idx = prev_char_index(text, idx),
            _ => break,
        }
    }
    idx
}

fn next_word_boundary(text: &str, offset: usize) -> usize {
    let mut idx = offset.min(text.len());
    if idx >= text.len() {
        return text.len();
    }
    // On whitespace: jump to the next word's start. On (or in) a word: jump to that word's end.
    if char_after(text, idx).is_some_and(|ch| ch.is_whitespace()) {
        while idx < text.len() {
            match char_after(text, idx) {
                Some(ch) if ch.is_whitespace() => idx = next_char_index(text, idx),
                _ => break,
            }
        }
        return idx;
    }
    let class = class_of(char_after(text, idx).unwrap());
    while idx < text.len() {
        match char_after(text, idx) {
            Some(ch) if class_of(ch) == class => idx = next_char_index(text, idx),
            _ => break,
        }
    }
    idx
}

fn line_start(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    text[..offset].rfind('\n').map(|i| i + 1).unwrap_or(0)
}

fn line_end(text: &str, offset: usize) -> usize {
    let offset = offset.min(text.len());
    text[offset..]
        .find('\n')
        .map(|i| offset + i)
        .unwrap_or(text.len())
}

// ---- element: shaping, painting, IME plumbing ----

struct TextElement {
    input: Entity<TextInput>,
}

struct PrepaintState {
    lines: Vec<ShapedLine>,
    line_ranges: Vec<Range<usize>>,
    line_height_px: f32,
}

fn runs_for_range(
    range: Range<usize>,
    range_start: usize,
    marked_range: Option<Range<usize>>,
    base: &TextRun,
) -> Vec<TextRun> {
    // `range` is the piece being shaped, in whole-text offsets; `range_start` anchors it.
    let piece_start = range_start;
    let piece_end = range_start + range.len();
    let mut cuts: Vec<(usize, usize, bool)> = Vec::new(); // (start, end, marked) in whole-text offsets
    match marked_range {
        Some(marked) if marked.start < piece_end && marked.end > piece_start => {
            if marked.start > piece_start {
                cuts.push((piece_start, marked.start.min(piece_end), false));
            }
            cuts.push((
                marked.start.max(piece_start),
                marked.end.min(piece_end),
                true,
            ));
            if marked.end < piece_end {
                cuts.push((marked.end.max(piece_start), piece_end, false));
            }
        }
        _ => cuts.push((piece_start, piece_end, false)),
    }
    cuts.into_iter()
        .filter(|(s, e, _)| e > s)
        .map(|(s, e, marked)| {
            let mut run = base.clone();
            run.len = e - s;
            if marked {
                run.underline = Some(UnderlineStyle {
                    color: Some(run.color),
                    thickness: px(1.0),
                    wavy: false,
                });
            }
            run
        })
        .collect()
}

fn shape_display_lines(
    window: &mut Window,
    text: &str,
    marked_range: Option<Range<usize>>,
    base_run: &TextRun,
    font_size: Pixels,
    available_width: f32,
    multiline: bool,
) -> (Vec<ShapedLine>, Vec<Range<usize>>) {
    let mut lines = Vec::new();
    let mut ranges = Vec::new();
    let text_system = window.text_system();
    let shape_piece = |window: &Window, start: usize, end: usize| -> ShapedLine {
        let _ = window;
        let runs = runs_for_range(start..end, start, marked_range.clone(), base_run);
        text_system.shape_line(
            SharedString::from(&text[start..end]),
            font_size,
            &runs,
            None,
        )
    };

    let mut hard_start = 0usize;
    loop {
        let hard_end = text[hard_start..]
            .find('\n')
            .map(|i| hard_start + i)
            .unwrap_or(text.len());
        let mut pos = hard_start;
        loop {
            if !multiline || available_width <= 0.0 {
                lines.push(shape_piece(window, pos, hard_end));
                ranges.push(pos..hard_end);
                break;
            }
            let full = shape_piece(window, pos, hard_end);
            if full.x_for_index(hard_end - pos).as_f32() <= available_width {
                lines.push(full);
                ranges.push(pos..hard_end);
                break;
            }
            // Largest cluster boundary in (pos, hard_end] whose prefix fits the width.
            let mut boundaries: Vec<usize> = cluster_starts(&text[pos..hard_end])
                .into_iter()
                .map(|rel| pos + rel)
                .filter(|&b| b > pos)
                .collect();
            boundaries.push(hard_end);
            let mut lo = 0usize; // boundary count known to fit (0 = the empty prefix)
            let mut hi = boundaries.len();
            while lo < hi {
                let mid = (lo + hi + 1) / 2;
                let probe_end = boundaries[mid - 1];
                let shaped = shape_piece(window, pos, probe_end);
                if shaped.x_for_index(probe_end - pos).as_f32() <= available_width {
                    lo = mid;
                } else {
                    hi = mid - 1;
                }
            }
            let cut = if lo == 0 {
                boundaries[0]
            } else {
                boundaries[lo - 1]
            };
            lines.push(shape_piece(window, pos, cut));
            ranges.push(pos..cut);
            pos = cut;
            if pos >= hard_end {
                break;
            }
        }
        if hard_end >= text.len() {
            break;
        }
        hard_start = hard_end + 1;
        if hard_start > text.len() {
            break;
        }
        if hard_start == text.len() {
            // Trailing newline: one last empty line.
            lines.push(shape_piece(window, hard_start, hard_start));
            ranges.push(hard_start..hard_start);
            break;
        }
    }
    (lines, ranges)
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (gpui::LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = relative(1.).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let theme: Theme = theme::active(cx);
        let input = self.input.read(cx);
        let is_placeholder = input.content.is_empty();
        let display_text: SharedString = if is_placeholder {
            input.placeholder.clone()
        } else if input.password {
            input.content.chars().map(|_| '•').collect::<String>().into()
        } else {
            input.content.clone()
        };
        let marked_range = if is_placeholder {
            None
        } else {
            input.marked_range.clone()
        };
        let style = window.text_style();
        let font_size = style.font_size.to_pixels(window.rem_size());
        let line_height_px = window.line_height().as_f32();
        let base_color = if is_placeholder {
            theme::with_alpha(theme.text_muted, 0.6)
        } else {
            style.color
        };
        let base_run = TextRun {
            len: display_text.len(),
            font: style.font(),
            color: base_color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let available = bounds.size.width.as_f32();
        let (lines, line_ranges) = shape_display_lines(
            window,
            &display_text,
            marked_range,
            &base_run,
            font_size,
            available,
            input.multiline && !is_placeholder,
        );
        PrepaintState {
            lines,
            line_ranges,
            line_height_px,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let theme: Theme = theme::active(cx);
        let focus_handle = self.input.read(cx).focus_handle.clone();
        window.handle_input(
            &focus_handle,
            ElementInputHandler::new(bounds, self.input.clone()),
            cx,
        );

        let (selected_range, cursor_offset, scroll_x, scroll_y, multiline) = {
            let input = self.input.read(cx);
            (
                input.selected_range.clone(),
                input.cursor_offset(),
                input.scroll_x,
                input.scroll_y,
                input.multiline,
            )
        };
        let x_offset = if multiline { 0.0 } else { -scroll_x };
        let lh = prepaint.line_height_px;

        // Selection highlights behind the text.
        if !selected_range.is_empty() {
            for (idx, (line, range)) in prepaint
                .lines
                .iter()
                .zip(prepaint.line_ranges.iter())
                .enumerate()
            {
                let start = selected_range.start.max(range.start);
                let end = selected_range.end.min(range.end);
                if start >= end {
                    continue;
                }
                let x0 = line.x_for_index(start - range.start).as_f32() + x_offset;
                let x1 = line.x_for_index(end - range.start).as_f32() + x_offset;
                window.paint_quad(fill(
                    Bounds::new(
                        point(
                            bounds.left() + px(x0),
                            bounds.top() + px(idx as f32 * lh - scroll_y),
                        ),
                        size(px((x1 - x0).max(0.0)), px(lh)),
                    ),
                    theme.surface_selected,
                ));
            }
        }

        for (idx, line) in prepaint.lines.iter().enumerate() {
            let origin = point(
                bounds.left() + px(x_offset),
                bounds.top() + px(idx as f32 * lh - scroll_y),
            );
            line.paint(origin, px(lh), gpui::TextAlign::Left, None, window, cx)
                .unwrap();
        }

        // Static caret (never blinking — plan rule 3.9).
        let mut cursor_line_idx = 0usize;
        let mut cursor_x = 0.0f32;
        if focus_handle.is_focused(window) && selected_range.is_empty() {
            for (idx, range) in prepaint.line_ranges.iter().enumerate() {
                if cursor_offset >= range.start && cursor_offset <= range.end {
                    cursor_line_idx = idx;
                    cursor_x = prepaint.lines[idx]
                        .x_for_index(cursor_offset - range.start)
                        .as_f32();
                    break;
                }
                cursor_line_idx = idx;
            }
            if let Some(line) = prepaint.lines.get(cursor_line_idx) {
                let range = &prepaint.line_ranges[cursor_line_idx];
                let local = cursor_offset
                    .saturating_sub(range.start)
                    .min(range.end - range.start);
                cursor_x = line.x_for_index(local).as_f32();
                let quad: PaintQuad = fill(
                    Bounds::new(
                        point(
                            bounds.left() + px(cursor_x + x_offset),
                            bounds.top() + px(cursor_line_idx as f32 * lh - scroll_y),
                        ),
                        size(px(2.0), px(lh)),
                    ),
                    theme.text,
                );
                window.paint_quad(quad);
            }
        }

        // Keep the caret visible (one-frame lag is fine; we notify when the offset changes).
        let viewport_w = bounds.size.width.as_f32();
        let viewport_h = bounds.size.height.as_f32();
        let mut new_scroll_x = scroll_x;
        let mut new_scroll_y = scroll_y;
        if !multiline && selected_range.is_empty() {
            if cursor_x < scroll_x {
                new_scroll_x = cursor_x;
            } else if cursor_x > scroll_x + viewport_w - 4.0 {
                new_scroll_x = cursor_x - viewport_w + 4.0;
            }
        }
        let cursor_y = cursor_line_idx as f32 * lh;
        if cursor_y < scroll_y {
            new_scroll_y = cursor_y;
        } else if cursor_y + lh > scroll_y + viewport_h {
            new_scroll_y = cursor_y + lh - viewport_h;
        }
        new_scroll_y = new_scroll_y.max(0.0);
        new_scroll_x = new_scroll_x.max(0.0);

        let lines = std::mem::take(&mut prepaint.lines);
        let ranges = std::mem::take(&mut prepaint.line_ranges);
        let line_height = prepaint.line_height_px;
        self.input.update(cx, |input, cx| {
            input.last_layouts = lines;
            input.last_line_ranges = ranges;
            input.last_bounds = Some(bounds);
            input.last_line_height = line_height;
            if (input.scroll_x - new_scroll_x).abs() > 0.01
                || (input.scroll_y - new_scroll_y).abs() > 0.01
            {
                input.scroll_x = new_scroll_x;
                input.scroll_y = new_scroll_y;
                cx.notify();
            }
        });
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .key_context("TextInput")
            .track_focus(&self.focus_handle(cx))
            .cursor(CursorStyle::IBeam)
            .overflow_hidden()
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::select_left))
            .on_action(cx.listener(Self::select_right))
            .on_action(cx.listener(Self::word_left))
            .on_action(cx.listener(Self::word_right))
            .on_action(cx.listener(Self::select_word_left))
            .on_action(cx.listener(Self::select_word_right))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::home))
            .on_action(cx.listener(Self::end))
            .on_action(cx.listener(Self::document_start))
            .on_action(cx.listener(Self::document_end))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(TextElement { input: cx.entity() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boundaries_step_over_thai_combining_marks() {
        let text = "กํา"; // ก + ํ (nikhahit combining) — one cluster after the base? ํ is U+0E4D combining.
        assert_eq!(
            next_boundary(text, 0),
            text.len(),
            "base + combining mark move as one cluster"
        );
        assert_eq!(prev_boundary(text, text.len()), 0);
        let two = "กํากํา";
        assert_eq!(next_boundary(two, 0), 9);
        assert_eq!(prev_boundary(two, 18), 9);
    }

    #[test]
    fn word_boundaries_skip_space_and_land_on_word_starts() {
        let text = "hello brave world";
        assert_eq!(prev_word_boundary(text, text.len()), 12);
        assert_eq!(prev_word_boundary(text, 12), 6);
        assert_eq!(next_word_boundary(text, 0), 5);
        assert_eq!(next_word_boundary(text, 5), 6);
        assert_eq!(next_word_boundary(text, 6), 11);
        assert_eq!(next_word_boundary(text, 11), 12);
    }

    #[gpui::test]
    fn ime_composition_marks_updates_then_commits(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| TextInput::new(cx, "", String::new(), false));
        view.update_in(cx, |input, window, cx| {
            input.replace_and_mark_text_in_range(None, "ก", Some(1..1), window, cx);
            assert_eq!(input.content, "ก");
            assert!(input.marked_range.is_some(), "composition is marked");
            input.replace_and_mark_text_in_range(None, "กา", Some(2..2), window, cx);
            assert_eq!(input.content, "กา");
            input.replace_text_in_range(None, "กา", window, cx);
            assert_eq!(input.content, "กา");
            assert!(input.marked_range.is_none(), "commit unmarks");
            assert_eq!(
                input.selected_range,
                6..6,
                "cursor after the committed text (3 bytes per Thai char)"
            );
        });
    }

    #[gpui::test]
    fn undo_redo_and_read_only(cx: &mut gpui::TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| TextInput::new(cx, "", String::new(), false));
        view.update_in(cx, |input, window, cx| {
            input.replace_text_in_range(None, "ab", window, cx);
            input.replace_text_in_range(None, "c", window, cx);
            assert_eq!(input.content, "abc");
            input.undo(&Undo, window, cx);
            assert_eq!(input.content, "ab");
            input.undo(&Undo, window, cx);
            assert_eq!(input.content, "");
            input.redo(&Redo, window, cx);
            assert_eq!(input.content, "ab");

            input.read_only = true;
            input.replace_text_in_range(None, "X", window, cx);
            assert_eq!(input.content, "ab", "read-only rejects edits");
            input.backspace(&Backspace, window, cx);
            assert_eq!(input.content, "ab", "read-only rejects backspace");
        });
    }

    #[gpui::test]
    fn set_value_replaces_and_clears_history(cx: &mut gpui::TestAppContext) {
        let (view, cx) =
            cx.add_window_view(|_, cx| TextInput::new(cx, "", "old".to_string(), false));
        view.update_in(cx, |input, window, cx| {
            input.set_value("generated message", window, cx);
            assert_eq!(input.value(), "generated message");
            assert_eq!(input.selected_range, 17..17);
            input.undo(&Undo, window, cx);
            assert_eq!(
                input.value(),
                "generated message",
                "set_value clears undo history"
            );
        });
    }

    #[test]
    fn line_start_end_are_per_line() {
        let text = "ab\ncde\nf";
        assert_eq!(line_start(text, 5), 3);
        assert_eq!(line_end(text, 4), 6);
        assert_eq!(line_start(text, 0), 0);
        assert_eq!(line_end(text, 7), 8);
    }
}
