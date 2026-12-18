//! Generic context menu (`ContextMenu.vue` + the shared `.ctx-*` look in modern-ui.css):
//! anchored popup with an identity header, section labels, icon-chip rows, hints/descriptions,
//! a danger zone, one submenu level, and a swatch grid (tab-color menu). Keyboard behaviour
//! mirrors `useMenuKeyboard`: first item focused on open, Arrow Up/Down + Home/End cycle,
//! ArrowRight opens a submenu, ArrowLeft/Escape closes it back, Escape/Tab closes the menu.

use std::rc::Rc;

use gpui::prelude::*;
use gpui::{
    App, ClickEvent, Context, Div, Entity, FocusHandle, Hsla, IntoElement, KeyDownEvent,
    MouseButton, MouseMoveEvent, Render, SharedString, Stateful, Window, div, px,
};

use crate::theme::{self, Theme};
use crate::ui::icon::icon;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MenuTone {
    Neutral,
    Green,
    Blue,
    Orange,
    Purple,
    Pink,
    Red,
    Teal,
}

impl MenuTone {
    pub fn color(self, theme: &Theme) -> Hsla {
        match self {
            MenuTone::Neutral => theme.text_secondary,
            MenuTone::Green => theme.green,
            MenuTone::Blue => theme.blue,
            MenuTone::Orange => theme.orange,
            MenuTone::Purple => theme.purple,
            MenuTone::Pink => theme.pink,
            MenuTone::Red => theme.red,
            MenuTone::Teal => theme.teal,
        }
    }
}

pub type MenuAction = Rc<dyn Fn(&mut Window, &mut App)>;

#[derive(Clone)]
pub struct MenuItem {
    pub label: String,
    pub icon: Option<&'static str>,
    pub tone: MenuTone,
    pub hint: Option<String>,
    pub desc: Option<String>,
    pub disabled: bool,
    pub danger: bool,
    pub submenu: Vec<MenuEntry>,
    pub action: Option<MenuAction>,
}

impl MenuItem {
    pub fn new(label: impl Into<String>, icon_name: &'static str, tone: MenuTone, action: MenuAction) -> MenuItem {
        MenuItem {
            label: label.into(),
            icon: Some(icon_name),
            tone,
            hint: None,
            desc: None,
            disabled: false,
            danger: false,
            submenu: Vec::new(),
            action: Some(action),
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> MenuItem {
        self.hint = Some(hint.into());
        self
    }

    pub fn desc(mut self, desc: impl Into<String>) -> MenuItem {
        self.desc = Some(desc.into());
        self
    }

    pub fn disabled(mut self, disabled: bool) -> MenuItem {
        self.disabled = disabled;
        self
    }

    pub fn danger(mut self, danger: bool) -> MenuItem {
        self.danger = danger;
        self
    }

    pub fn submenu(mut self, submenu: Vec<MenuEntry>) -> MenuItem {
        self.submenu = submenu;
        self
    }

    fn has_submenu(&self) -> bool {
        !self.submenu.is_empty()
    }
}

#[derive(Clone)]
pub struct MenuHeader {
    pub title: String,
    pub subtitle: String,
    pub icon: &'static str,
    pub tone: MenuTone,
    pub mono: bool,
}

#[derive(Clone)]
pub enum MenuEntry {
    Label(String),
    Sep,
    Item(MenuItem),
    /// Tab-color swatch grid (RepoTabContextMenu): 8 columns of round swatches.
    Swatches {
        options: Vec<(String, String)>, // (label, hex)
        current: Option<String>,
        action: Rc<dyn Fn(String, &mut Window, &mut App)>,
    },
}

impl MenuEntry {
    fn height(&self, scale: f32) -> f32 {
        match self {
            MenuEntry::Label(_) => 22.0 * scale,
            MenuEntry::Sep => 9.0 * scale,
            MenuEntry::Item(item) => {
                if item.desc.is_some() {
                    42.0 * scale
                } else {
                    30.0 * scale
                }
            }
            MenuEntry::Swatches { options, .. } => {
                let rows = options.len().div_ceil(8).max(1) as f32;
                rows * 28.0 + 8.0
            }
        }
    }
}

#[derive(Clone)]
pub struct MenuState {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub header: Option<MenuHeader>,
    pub entries: Vec<MenuEntry>,
}

impl MenuState {
    pub fn new(x: f32, y: f32, header: Option<MenuHeader>, entries: Vec<MenuEntry>) -> MenuState {
        MenuState {
            x,
            y,
            width: 320.0,
            header,
            entries,
        }
    }

    fn height(&self, scale: f32) -> f32 {
        let header_h = if self.header.is_some() { 52.0 } else { 8.0 };
        header_h + self.entries.iter().map(|e| e.height(scale)).sum::<f32>() + 8.0
    }

    /// Flat (entry_index, item) pairs of the selectable main-list items.
    fn items(&self) -> Vec<(usize, &MenuItem)> {
        self.entries
            .iter()
            .enumerate()
            .filter_map(|(i, e)| match e {
                MenuEntry::Item(item) => Some((i, item)),
                _ => None,
            })
            .collect()
    }
}

pub struct ContextMenu {
    state: Option<MenuState>,
    /// Index into `state.items()` of the highlighted row.
    active: usize,
    submenu_open: bool,
    /// Index into the active item's submenu items.
    sub_active: usize,
    focus_handle: FocusHandle,
}

impl ContextMenu {
    pub fn new(cx: &mut Context<Self>) -> ContextMenu {
        ContextMenu {
            state: None,
            active: 0,
            submenu_open: false,
            sub_active: 0,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn is_open(&self) -> bool {
        self.state.is_some()
    }

    pub fn open(&mut self, window: &mut Window, cx: &mut Context<Self>, mut state: MenuState) {
        let bounds = window.bounds();
        let win_w = bounds.size.width.as_f32();
        let win_h = bounds.size.height.as_f32();
        let scale = 1.0;
        let h = state.height(scale);
        state.x = state.x.clamp(8.0, (win_w - state.width - 8.0).max(8.0));
        state.y = state.y.clamp(8.0, (win_h - h - 8.0).max(8.0));
        self.active = state
            .items()
            .iter()
            .position(|(_, item)| !item.disabled)
            .unwrap_or(0);
        self.submenu_open = false;
        self.sub_active = 0;
        self.state = Some(state);
        let handle = self.focus_handle.clone();
        window.focus(&handle, cx);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) -> bool {
        if self.state.take().is_some() {
            self.submenu_open = false;
            cx.notify();
            true
        } else {
            false
        }
    }

    fn active_item(&self) -> Option<&MenuItem> {
        let state = self.state.as_ref()?;
        state.items().get(self.active).map(|(_, item)| *item)
    }

    fn move_active(&mut self, delta: i64, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else { return };
        if self.submenu_open {
            let Some(item) = self.active_item_from(&state) else { return };
            let subs: Vec<&MenuItem> = item
                .submenu
                .iter()
                .filter_map(|e| match e {
                    MenuEntry::Item(i) => Some(i),
                    _ => None,
                })
                .collect();
            if subs.is_empty() {
                return;
            }
            let enabled: Vec<usize> = subs
                .iter()
                .enumerate()
                .filter(|(_, i)| !i.disabled)
                .map(|(i, _)| i)
                .collect();
            if enabled.is_empty() {
                return;
            }
            let pos = enabled.iter().position(|&i| i == self.sub_active).unwrap_or(0);
            let next = if delta < 0 {
                enabled[(pos + enabled.len() - 1) % enabled.len()]
            } else {
                enabled[(pos + 1) % enabled.len()]
            };
            self.sub_active = next;
        } else {
            let items = state.items();
            let enabled: Vec<usize> = items
                .iter()
                .enumerate()
                .filter(|(_, (_, i))| !i.disabled)
                .map(|(i, _)| i)
                .collect();
            if enabled.is_empty() {
                return;
            }
            let pos = enabled.iter().position(|&i| i == self.active).unwrap_or(0);
            self.active = if delta < 0 {
                enabled[(pos + enabled.len() - 1) % enabled.len()]
            } else {
                enabled[(pos + 1) % enabled.len()]
            };
        }
        cx.notify();
    }

    fn active_item_from(&self, state: &MenuState) -> Option<MenuItem> {
        state.items().get(self.active).map(|(_, item)| (*item).clone())
    }

    fn jump_edge(&mut self, first: bool, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else { return };
        if self.submenu_open {
            let Some(item) = self.active_item_from(&state) else { return };
            let subs: Vec<&MenuItem> = item
                .submenu
                .iter()
                .filter_map(|e| match e {
                    MenuEntry::Item(i) => Some(i),
                    _ => None,
                })
                .collect();
            let idx = if first {
                subs.iter().position(|i| !i.disabled)
            } else {
                subs.iter().rposition(|i| !i.disabled)
            };
            if let Some(i) = idx {
                self.sub_active = i;
            }
        } else {
            let items = state.items();
            let idx = if first {
                items.iter().position(|(_, i)| !i.disabled)
            } else {
                items.iter().rposition(|(_, i)| !i.disabled)
            };
            if let Some(i) = idx {
                self.active = i;
            }
        }
        cx.notify();
    }

    fn activate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(state) = self.state.clone() else { return };
        let action = if self.submenu_open {
            let Some(item) = self.active_item_from(&state) else { return };
            item.submenu
                .iter()
                .filter_map(|e| match e {
                    MenuEntry::Item(i) => Some(i),
                    _ => None,
                })
                .nth(self.sub_active)
                .and_then(|i| i.action.clone())
        } else {
            state
                .items()
                .get(self.active)
                .and_then(|(_, item)| item.action.clone())
        };
        self.close(cx);
        if let Some(action) = action {
            action(window, cx);
        }
    }

    fn on_key_down(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = ev.keystroke.key.as_str();
        match key {
            "escape" => {
                cx.stop_propagation();
                if self.submenu_open {
                    self.submenu_open = false;
                    cx.notify();
                } else {
                    self.close(cx);
                }
            }
            "tab" => {
                cx.stop_propagation();
                self.close(cx);
            }
            "down" => {
                cx.stop_propagation();
                self.move_active(1, cx);
            }
            "up" => {
                cx.stop_propagation();
                self.move_active(-1, cx);
            }
            "home" => {
                cx.stop_propagation();
                self.jump_edge(true, cx);
            }
            "end" => {
                cx.stop_propagation();
                self.jump_edge(false, cx);
            }
            "enter" => {
                cx.stop_propagation();
                self.activate(window, cx);
            }
            "right" => {
                let open_at = if self.submenu_open {
                    None
                } else {
                    self.active_item().filter(|item| item.has_submenu()).map(|item| {
                        item.submenu
                            .iter()
                            .filter_map(|e| match e {
                                MenuEntry::Item(i) => Some(i),
                                _ => None,
                            })
                            .position(|i| !i.disabled)
                            .unwrap_or(0)
                    })
                };
                if let Some(first) = open_at {
                    cx.stop_propagation();
                    self.submenu_open = true;
                    self.sub_active = first;
                    cx.notify();
                }
            }
            "left" => {
                if self.submenu_open {
                    cx.stop_propagation();
                    self.submenu_open = false;
                    cx.notify();
                }
            }
            _ => {}
        }
    }
}

struct MenuSnap {
    state: MenuState,
    active: usize,
    submenu_open: bool,
    sub_active: usize,
    entity: Entity<ContextMenu>,
    theme: Theme,
    scale: f32,
    flip_submenu: bool,
}

impl Render for ContextMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(state) = self.state.clone() else {
            return div().into_any_element();
        };
        let theme = theme::active(cx);
        let scale = 1.0;
        let win_w = window.bounds().size.width.as_f32();
        let flip_submenu = state.x + state.width + 244.0 > win_w;
        let snap = std::rc::Rc::new(MenuSnap {
            state,
            active: self.active,
            submenu_open: self.submenu_open,
            sub_active: self.sub_active,
            entity: cx.entity(),
            theme,
            scale,
            flip_submenu,
        });
        let rect = (snap.state.x, snap.state.y, snap.state.width, snap.state.height(scale));
        let entity = snap.entity.clone();
        div()
            .id("ctx-menu-root")
            .track_focus(&self.focus_handle.clone())
            .absolute()
            .left_0()
            .top_0()
            .right_0()
            .bottom_0()
            .on_mouse_down(MouseButton::Left, move |ev, _w, cx| {
                let (x, y) = (ev.position.x.as_f32(), ev.position.y.as_f32());
                let (rx, ry, rw, rh) = rect;
                // Generous horizontally: a submenu may extend past either edge of the card.
                let inside = x >= rx - 260.0 && x <= rx + rw + 260.0 && y >= ry - 4.0 && y <= ry + rh + 4.0;
                if !inside {
                    let _ = entity.update(cx, |menu, cx| {
                        menu.close(cx);
                    });
                }
            })
            .child(menu_card(&snap, cx))
            .into_any_element()
    }
}

fn menu_card(snap: &std::rc::Rc<MenuSnap>, cx: &mut Context<ContextMenu>) -> Stateful<Div> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let state = &snap.state;
    let mut card = div()
        .id("ctx-menu")
        // Clicks on the card stay in the menu; the full-window root still lets outside clicks through.
        .occlude()
        .ml(px(state.x))
        .mt(px(state.y))
        .w(px(state.width))
        .flex()
        .flex_col()
        .rounded(px(theme.radius_card.max(12.0)))
        .border_1()
        .border_color(theme.line_soft)
        .bg(theme.surface_2)
        .font(theme.ui_font())
        .text_size(px(13.0 * scale))
        .text_color(theme.text)
        .shadow(vec![
            gpui::BoxShadow::new(px(0.0), px(18.0), theme.shadow).blur_radius(px(50.0)),
        ])
        .py(px(4.0))
        .on_key_down(cx.listener(|view, ev, window, cx| view.on_key_down(ev, window, cx)));

    if let Some(header) = &state.header {
        let tone_color = header.tone.color(theme);
        card = card.child(
            div()
                .h(px(44.0))
                .px(px(10.0))
                .mb(px(4.0))
                .flex()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .size(px(26.0))
                        .rounded_full()
                        .flex_none()
                        .bg(theme::tint(tone_color, 0.16))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(icon(header.icon, 14.0, tone_color)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .overflow_hidden()
                        .child(
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .text_color(theme.text)
                                // Hashes and similar ids read in the mono face (Vue MenuHeader `mono`).
                                .when(header.mono, |title| title.font(theme.mono_font()))
                                .child(header.title.clone()),
                        )
                        .child(
                            div()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_size(px(11.0 * scale))
                                .text_color(theme.text_muted)
                                .child(header.subtitle.clone()),
                        ),
                ),
        );
    }

    let items = state.items();
    let mut selectable_idx = 0usize;
    for (entry_idx, entry) in state.entries.iter().enumerate() {
        match entry {
            MenuEntry::Label(text) => {
                card = card.child(
                    div()
                        .h(px(22.0 * scale))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .text_size(px(10.0 * scale))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(text.clone()),
                );
            }
            MenuEntry::Sep => {
                card = card.child(div().h(px(1.0)).mx(px(8.0)).my(px(4.0)).bg(theme.line_soft));
            }
            MenuEntry::Item(item) => {
                let active = selectable_idx == snap.active;
                let is_danger_label = item.danger
                    && state.entries[..entry_idx]
                        .iter()
                        .all(|e| !matches!(e, MenuEntry::Item(i) if i.danger));
                if is_danger_label {
                    card = card.child(div().h(px(1.0)).mx(px(8.0)).my(px(4.0)).bg(theme.line_soft));
                }
                card = card.child(item_row(snap, item, selectable_idx, active, cx));
                selectable_idx += 1;
                let _ = items.len();
            }
            MenuEntry::Swatches { options, current, action } => {
                card = card.child(swatch_grid(snap, options, current, action, cx));
            }
        }
    }
    card
}

fn item_row(
    snap: &std::rc::Rc<MenuSnap>,
    item: &MenuItem,
    selectable_idx: usize,
    active: bool,
    cx: &mut Context<ContextMenu>,
) -> Stateful<Div> {
    let theme = &snap.theme;
    let scale = snap.scale;
    let tone = if item.disabled {
        theme.text_muted
    } else if item.danger {
        theme.red
    } else {
        item.tone.color(theme)
    };
    let show_submenu = active && snap.submenu_open && item.has_submenu();
    let entity = snap.entity.clone();
    let row_h = if item.desc.is_some() { 42.0 } else { 30.0 };
    let label_action = item.action.clone();
    let mouse_entity = snap.entity.clone();
    let item_disabled = item.disabled;
    let item_has_sub = item.has_submenu();
    let mut row = div()
        .id(SharedString::from(format!("ctx-item-{selectable_idx}")))
        .relative()
        .h(px(row_h * scale))
        .mx(px(6.0))
        .px(px(8.0))
        .rounded_full()
        .flex()
        .items_center()
        .gap_2()
        .cursor_pointer()
        .bg(if active && !item.disabled {
            theme.surface_hover
        } else {
            theme::with_alpha(theme.surface_0, 0.0)
        })
        .on_mouse_move(move |_ev: &MouseMoveEvent, _w, cx| {
            let _ = mouse_entity.update(cx, |menu, cx| {
                if !item_disabled && (menu.active != selectable_idx || menu.submenu_open != item_has_sub) {
                    menu.active = selectable_idx;
                    menu.submenu_open = item_has_sub;
                    cx.notify();
                }
            });
        })
        .on_click(move |_ev: &ClickEvent, window, cx| {
            if item_disabled {
                return;
            }
            let action = label_action.clone();
            let _ = entity.update(cx, |menu, cx| {
                menu.close(cx);
            });
            if let Some(action) = action {
                action(window, cx);
            }
        })
        .child(
            div()
                .size(px(22.0))
                .rounded_full()
                .flex_none()
                .bg(theme::tint(tone, 0.14))
                .flex()
                .items_center()
                .justify_center()
                .child(icon(item.icon.unwrap_or("lucide/dot"), 13.0, tone)),
        )
        .child({
            let mut col = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .overflow_hidden()
                .child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_color(if item.disabled {
                            theme.text_muted
                        } else if active {
                            tone
                        } else {
                            theme.text_secondary
                        })
                        .child(item.label.clone()),
                );
            if let Some(desc) = &item.desc {
                col = col.child(
                    div()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_size(px(10.0 * scale))
                        .text_color(theme.text_muted)
                        .child(desc.clone()),
                );
            }
            col
        });
    if let Some(hint) = &item.hint {
        row = row.child(
            div()
                .flex_none()
                .text_size(px(11.0 * scale))
                .text_color(theme.text_muted)
                .child(hint.clone()),
        );
    }
    if item.has_submenu() {
        row = row.child(icon("lucide/chevron-right", 14.0, theme.text_muted));
    }
    if show_submenu {
        row = row.child(submenu_panel(snap, item, cx));
    }
    row
}

fn submenu_panel(snap: &std::rc::Rc<MenuSnap>, item: &MenuItem, cx: &mut Context<ContextMenu>) -> Div {
    let theme = &snap.theme;
    let scale = snap.scale;
    let mut panel = div()
        .absolute()
        .top(px(-4.0))
        .occlude()
        .w(px(236.0))
        .flex()
        .flex_col()
        .rounded(px(theme.radius_card.max(12.0)))
        .border_1()
        .border_color(theme.line_soft)
        .bg(theme.surface_2)
        .shadow(vec![
            gpui::BoxShadow::new(px(0.0), px(18.0), theme.shadow).blur_radius(px(50.0)),
        ])
        .py(px(4.0));
    panel = if snap.flip_submenu {
        panel.right(px(snap.state.width + 4.0))
    } else {
        panel.left(px(snap.state.width + 4.0))
    };
    let mut sub_idx = 0usize;
    for entry in &item.submenu {
        match entry {
            MenuEntry::Label(text) => {
                panel = panel.child(
                    div()
                        .h(px(22.0 * scale))
                        .px(px(12.0))
                        .flex()
                        .items_center()
                        .text_size(px(10.0 * scale))
                        .font_weight(gpui::FontWeight::SEMIBOLD)
                        .text_color(theme.text_muted)
                        .child(text.clone()),
                );
            }
            MenuEntry::Sep => {
                panel = panel.child(div().h(px(1.0)).mx(px(8.0)).my(px(4.0)).bg(theme.line_soft));
            }
            MenuEntry::Item(sub) => {
                let active = snap.submenu_open && sub_idx == snap.sub_active;
                let tone = if sub.disabled {
                    theme.text_muted
                } else if sub.danger {
                    theme.red
                } else {
                    sub.tone.color(theme)
                };
                let entity = snap.entity.clone();
                let action = sub.action.clone();
                let disabled = sub.disabled;
                let this_idx = sub_idx;
                let mouse_entity = snap.entity.clone();
                let mut row = div()
                    .id(SharedString::from(format!("ctx-sub-item-{sub_idx}")))
                    .h(px(if sub.desc.is_some() { 42.0 } else { 30.0 } * scale))
                    .mx(px(6.0))
                    .px(px(8.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .gap_2()
                    .cursor_pointer()
                    .bg(if active && !disabled {
                        theme.surface_hover
                    } else {
                        theme::with_alpha(theme.surface_0, 0.0)
                    })
                    .on_mouse_move(move |_ev: &MouseMoveEvent, _w, cx| {
                        let _ = mouse_entity.update(cx, |menu, cx| {
                            if !menu.submenu_open || menu.sub_active != this_idx {
                                menu.submenu_open = true;
                                menu.sub_active = this_idx;
                                cx.notify();
                            }
                        });
                    })
                    .on_click(move |_ev: &ClickEvent, window, cx| {
                        if disabled {
                            return;
                        }
                        let action = action.clone();
                        let _ = entity.update(cx, |menu, cx| {
                            menu.close(cx);
                        });
                        if let Some(action) = action {
                            action(window, cx);
                        }
                    })
                    .child(
                        div()
                            .size(px(22.0))
                            .rounded_full()
                            .flex_none()
                            .bg(theme::tint(tone, 0.14))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(icon(sub.icon.unwrap_or("lucide/dot"), 13.0, tone)),
                    )
                    .child({
                        let mut col = div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .overflow_hidden()
                            .child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_color(if sub.disabled {
                                        theme.text_muted
                                    } else if active {
                                        tone
                                    } else {
                                        theme.text_secondary
                                    })
                                    .child(sub.label.clone()),
                            );
                        if let Some(desc) = &sub.desc {
                            col = col.child(
                                div()
                                    .overflow_hidden()
                                    .whitespace_nowrap()
                                    .text_size(px(10.0 * scale))
                                    .text_color(theme.text_muted)
                                    .child(desc.clone()),
                            );
                        }
                        col
                    });
                if let Some(hint) = &sub.hint {
                    row = row.child(
                        div()
                            .flex_none()
                            .text_size(px(11.0 * scale))
                            .text_color(theme.text_muted)
                            .child(hint.clone()),
                    );
                }
                panel = panel.child(row);
                sub_idx += 1;
            }
            MenuEntry::Swatches { .. } => {}
        }
    }
    let _ = cx;
    panel
}

fn swatch_grid(
    snap: &std::rc::Rc<MenuSnap>,
    options: &[(String, String)],
    current: &Option<String>,
    action: &Rc<dyn Fn(String, &mut Window, &mut App)>,
    _cx: &mut Context<ContextMenu>,
) -> Div {
    let theme = &snap.theme;
    let mut grid = div()
        .px(px(10.0))
        .py(px(6.0))
        .flex()
        .flex_wrap()
        .gap(px(4.0));
    for (label, hex) in options {
        let picked = current.as_deref() == Some(hex.to_lowercase().as_str())
            || current.as_deref() == Some(hex.as_str());
        let color = swatch_color(hex);
        let check_color = if is_light_swatch(hex) { theme.canvas } else { theme.surface_0 };
        let entity = snap.entity.clone();
        let action = action.clone();
        let hex_owned = hex.clone();
        let mut sw = div()
            .id(SharedString::from(format!("ctx-swatch-{hex}")))
            .size(px(24.0))
            .rounded_full()
            .flex_none()
            .bg(color)
            .border_1()
            .border_color(if picked { theme.teal } else { theme.line })
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .on_click(move |_ev: &ClickEvent, window, cx| {
                let _ = entity.update(cx, |menu, cx| {
                    menu.close(cx);
                });
                action(hex_owned.clone(), window, cx);
            });
        if picked {
            sw = sw.child(icon("lucide/check", 12.0, check_color));
        }
        let _ = label;
        grid = grid.child(sw);
    }
    grid
}

fn swatch_color(hex: &str) -> Hsla {
    let bytes = hex.strip_prefix('#').unwrap_or(hex);
    if bytes.len() == 6
        && let Ok(v) = u32::from_str_radix(bytes, 16)
    {
        return theme::hsla((v << 8) | 0xff);
    }
    theme::hsla(0x888888ff)
}

fn is_light_swatch(hex: &str) -> bool {
    let bytes = hex.strip_prefix('#').unwrap_or(hex);
    let Ok(v) = u32::from_str_radix(bytes, 16) else { return false };
    let r = (v >> 16) & 0xff;
    let g = (v >> 8) & 0xff;
    let b = v & 0xff;
    (0.299 * r as f32 + 0.587 * g as f32 + 0.114 * b as f32) / 255.0 > 0.6
}
