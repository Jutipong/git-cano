//! The custom GPUI element that paints the terminal grid: one shaped line per
//! visible row (colour runs from the cells), background quads per run segment,
//! and a solid cursor block. Cell size is measured from the font in prepaint;
//! when the pixel bounds imply a different grid size the session is resized.

use std::sync::Arc;

use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use gpui::{
    App, Bounds, Div, Element, Font, FontWeight, GlobalElementId, Hsla, LayoutId, Pixels, Style,
    TextAlign, TextRun, UnderlineStyle, Window, div, fill, point, px,
};

use crate::session::TermSession;

/// Colours the element paints with — resolved by the app from the theme and the
/// terminal background setting (ANSI comes from the xterm dark palette below).
#[derive(Clone, Copy)]
pub struct TermColors {
    pub fg: Hsla,
    pub bg: Hsla,
    pub cursor: Hsla,
    pub selection_bg: Hsla,
}

/// xterm's default 16 ANSI colours (dark-background palette).
const ANSI: [u32; 16] = [
    0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5, 0x666666, 0xf14c4c, 0x23d18b,
    0xf5f543, 0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
];

fn hsla(hex: u32) -> Hsla {
    gpui::rgb(hex).into()
}

fn indexed_color(index: u8) -> u32 {
    match index {
        0..=15 => ANSI[index as usize],
        16..=231 => {
            let level = |v: u32| if v == 0 { 0 } else { 55 + 40 * v };
            let i = index as u32 - 16;
            (level(i / 36) << 16) | (level((i / 6) % 6) << 8) | level(i % 6)
        }
        _ => {
            let grey = 8 + 10 * (index as u32 - 232);
            (grey << 16) | (grey << 8) | grey
        }
    }
}

impl TermColors {
    fn resolve(&self, color: Color, foreground: bool) -> Hsla {
        match color {
            Color::Spec(c) => hsla(((c.r as u32) << 16) | ((c.g as u32) << 8) | c.b as u32),
            Color::Indexed(index) => hsla(indexed_color(index)),
            Color::Named(named) => {
                if (named as usize) < 16 {
                    hsla(ANSI[named as usize])
                } else if named == NamedColor::Foreground {
                    self.fg
                } else if named == NamedColor::Background {
                    self.bg
                } else if foreground {
                    self.fg
                } else {
                    self.bg
                }
            }
        }
    }
}

/// Selection in screen coordinates: `(start_line, start_col, end_line, end_col)`,
/// end exclusive, normalized so start <= end.
pub type Selection = (usize, usize, usize, usize);

fn cell_selected(selection: Option<Selection>, line: usize, col: usize) -> bool {
    let Some((sl, sc, el, ec)) = selection else {
        return false;
    };
    (line > sl || (line == sl && col >= sc)) && (line < el || (line == el && col < ec))
}

pub struct RowPaint {
    pub text: String,
    pub runs: Vec<TextRun>,
    /// `(start_col, end_col, bg)` background segments in cell units.
    pub backgrounds: Vec<(usize, usize, Hsla)>,
}

pub struct TermElement<T: gpui::EntityInputHandler> {
    session: Arc<TermSession>,
    font: Font,
    font_size: f32,
    colors: TermColors,
    focused: bool,
    selection: Option<Selection>,
    handler_entity: Option<gpui::Entity<T>>,
    focus_handle: Option<gpui::FocusHandle>,
}

impl<T: gpui::EntityInputHandler> TermElement<T> {
    pub fn new(
        session: Arc<TermSession>,
        font: Font,
        font_size: f32,
        colors: TermColors,
        focused: bool,
        selection: Option<Selection>,
    ) -> TermElement<T> {
        TermElement {
            session,
            font,
            font_size,
            colors,
            focused,
            selection,
            handler_entity: None,
            focus_handle: None,
        }
    }

    /// Registers the owning view as the platform text-input handler during
    /// paint (the same way `TextInput`'s element does), so IME commits and
    /// dispatch_input reach it while focused.
    pub fn with_handler(mut self, entity: gpui::Entity<T>, focus_handle: gpui::FocusHandle) -> Self {
        self.handler_entity = Some(entity);
        self.focus_handle = Some(focus_handle);
        self
    }

    fn cell_colors(&self, cell: &Cell, selected: bool) -> (Hsla, Hsla) {
        let mut fg = self.colors.resolve(cell.fg, true);
        let mut bg = self.colors.resolve(cell.bg, false);
        if cell.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg);
        }
        if cell.flags.contains(Flags::DIM) {
            fg.a *= 0.6;
        }
        if selected {
            std::mem::swap(&mut fg, &mut bg);
            bg = self.colors.selection_bg;
            // Keep the glyph legible: selection swaps, but the explicit selection
            // background replaces the cell's own — matching xterm's look closely enough.
        }
        (fg, bg)
    }

    fn build_row(&self, cells: &[Cell], line: usize, cursor_col: Option<usize>) -> RowPaint {
        let cols = cells.len();
        let used = (0..cols)
            .rev()
            .find(|&col| {
                let cell = &cells[col];
                !(cell.c == ' ' && cell.bg == Color::Named(NamedColor::Background) && !cell.flags.contains(Flags::INVERSE))
                    || cursor_col == Some(col)
                    || cell_selected(self.selection, line, col)
            })
            .map_or(0, |col| col + 1);
        let mut text = String::with_capacity(used);
        let mut runs: Vec<TextRun> = Vec::new();
        let mut backgrounds: Vec<(usize, usize, Hsla)> = Vec::new();
        let mut col = 0usize;
        while col < used {
            let cell = &cells[col];
            if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
                col += 1;
                continue;
            }
            let selected = cell_selected(self.selection, line, col);
            let (fg, bg) = self.cell_colors(cell, selected);
            let bg_run = (bg != self.colors.bg).then_some(bg);
            // Background segment for this cell (merged below).
            if let Some(bg) = bg_run {
                match backgrounds.last_mut() {
                    Some((_, end, last_bg)) if *last_bg == bg && *end == col => *end = col + 1,
                    _ => backgrounds.push((col, col + 1, bg)),
                }
            }
            let mut font = self.font.clone();
            if cell.flags.contains(Flags::BOLD) {
                font.weight = FontWeight::BOLD;
            }
            if cell.flags.contains(Flags::ITALIC) {
                font.style = gpui::FontStyle::Italic;
            }
            let start = text.len();
            text.push(cell.c);
            if let Some(marks) = cell.zerowidth() {
                let marks: String = marks.iter().collect();
                text.push_str(&marks);
            }
            let len = text.len() - start;
            let underline = cell.flags.contains(Flags::UNDERLINE).then(|| UnderlineStyle {
                thickness: px(1.0),
                color: Some(fg),
                wavy: false,
            });
            let strikethrough = cell.flags.contains(Flags::STRIKEOUT).then(|| gpui::StrikethroughStyle {
                thickness: px(1.0),
                color: Some(fg),
            });
            match runs.last_mut() {
                Some(run)
                    if run.color == fg
                        && run.background_color == bg_run
                        && run.font == font
                        && run.underline == underline
                        && run.strikethrough == strikethrough =>
                {
                    run.len += len;
                }
                _ => runs.push(TextRun {
                    len,
                    font,
                    color: fg,
                    background_color: bg_run,
                    underline,
                    strikethrough,
                }),
            }
            col += 1;
        }
        RowPaint { text, runs, backgrounds }
    }
}

pub struct TermPrepaint {
    pub rows: Vec<RowPaint>,
    pub cursor: Option<(usize, usize)>,
    pub cell_w: f32,
    pub cell_h: f32,
    pub cursor_char: Option<(String, Hsla)>,
}

impl<T: gpui::EntityInputHandler> Element for TermElement<T> {
    type RequestLayoutState = ();
    type PrepaintState = TermPrepaint;

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();
        style.size.height = gpui::relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        // Measure the cell from a run of 'X' glyphs (monospace advance).
        let font_size = px(self.font_size);
        let sample = "XXXXXXXXXX";
        let run = TextRun {
            len: sample.len(),
            font: self.font.clone(),
            color: gpui::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = window.text_system().shape_line(sample.into(), font_size, &[run], None);
        let cell_w = (shaped.width().as_f32() / 10.0).max(1.0);
        let cell_h = self.font_size * 1.3;
        let cols = ((bounds.size.width.as_f32() / cell_w).floor() as usize).max(2);
        let rows = ((bounds.size.height.as_f32() / cell_h).floor() as usize).max(1);
        if self.session.grid_size() != (cols, rows) {
            self.session.resize(cols, rows);
        }

        self.session.set_bounds(
            bounds.origin.x.as_f32(),
            bounds.origin.y.as_f32(),
            bounds.size.width.as_f32(),
            bounds.size.height.as_f32(),
        );
        let snapshot = self.session.snapshot();
        let mut cursor_char = None;
        let mut painted: Vec<RowPaint> = Vec::with_capacity(snapshot.rows);
        for (line, cells) in snapshot.cells.iter().enumerate() {
            let cursor_col = snapshot.cursor.filter(|&(_, row)| row == line).map(|(col, _)| col);
            if let Some(col) = cursor_col
                && let Some(cell) = cells.get(col)
            {
                let (_, bg) = self.cell_colors(cell, false);
                let mut ch = String::new();
                ch.push(cell.c);
                if let Some(marks) = cell.zerowidth() {
                    ch.extend(marks.iter());
                }
                cursor_char = Some((ch, bg));
            }
            painted.push(self.build_row(cells, line, cursor_col));
        }
        TermPrepaint {
            rows: painted,
            cursor: if self.focused { snapshot.cursor } else { None },
            cell_w,
            cell_h,
            cursor_char,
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
        if let (Some(entity), Some(focus_handle)) = (&self.handler_entity, &self.focus_handle) {
            window.handle_input(
                focus_handle,
                gpui::ElementInputHandler::new(bounds, entity.clone()),
                cx,
            );
        }
        // Whole-grid background.
        window.paint_quad(fill(bounds, self.colors.bg));
        let font_size = px(self.font_size);
        for (line, row) in prepaint.rows.iter().enumerate() {
            let y = bounds.origin.y + px(line as f32 * prepaint.cell_h);
            for &(start_col, end_col, bg) in &row.backgrounds {
                let quad_bounds = Bounds {
                    origin: point(bounds.origin.x + px(start_col as f32 * prepaint.cell_w), y),
                    size: gpui::size(px((end_col - start_col) as f32 * prepaint.cell_w), px(prepaint.cell_h)),
                };
                window.paint_quad(fill(quad_bounds, bg));
            }
            if !row.text.is_empty() {
                let shaped = window
                    .text_system()
                    .shape_line(row.text.as_str().into(), font_size, &row.runs, None);
                let _ = shaped.paint(point(bounds.origin.x, y), px(prepaint.cell_h), TextAlign::Left, None, window, cx);
            }
            if let Some((cursor_col, cursor_row)) = prepaint.cursor
                && cursor_row == line
            {
                let quad_bounds = Bounds {
                    origin: point(bounds.origin.x + px(cursor_col as f32 * prepaint.cell_w), y),
                    size: gpui::size(px(prepaint.cell_w), px(prepaint.cell_h)),
                };
                window.paint_quad(fill(quad_bounds, self.colors.cursor));
                if let Some((ch, fg)) = &prepaint.cursor_char {
                    let run = TextRun {
                        len: ch.len(),
                        font: self.font.clone(),
                        color: *fg,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let shaped = window.text_system().shape_line(ch.as_str().into(), font_size, &[run], None);
                    let _ = shaped.paint(quad_bounds.origin, px(prepaint.cell_h), TextAlign::Left, None, window, cx);
                }
            }
        }
    }
}

/// Cell metrics for mouse hit-testing, measured the same way `prepaint` does
/// (the view caches this per font/size).
pub fn measure_cell(window: &mut Window, font: &Font, font_size: f32) -> (f32, f32) {
    let sample = "XXXXXXXXXX";
    let run = TextRun {
        len: sample.len(),
        font: font.clone(),
        color: gpui::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let shaped = window.text_system().shape_line(sample.into(), px(font_size), &[run], None);
    ((shaped.width().as_f32() / 10.0).max(1.0), font_size * 1.3)
}

/// Keeps `Div` import used for callers that wrap the element in a div.
#[allow(dead_code)]
fn _div_marker(_: Div) {
    let _ = div();
}
