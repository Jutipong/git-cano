//! One shell session: a `cano_core::terminal::Terminals` PTY feeding an
//! `alacritty_terminal::Term` (the spike's architecture, `spikes/gpui-term`):
//! raw output chunks are parsed under a lock while a `dirty` flag + wake channel
//! tell the GPUI view to repaint at most once per frame window.

use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::term::cell::Cell;
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::Processor;
use cano_core::terminal::Terminals;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

/// Same scrollback as the app's xterm (2000 lines).
pub const SCROLLBACK: usize = 2000;

#[derive(Clone, Copy)]
struct TermSize {
    cols: usize,
    rows: usize,
}

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        self.rows
    }
    fn screen_lines(&self) -> usize {
        self.rows
    }
    fn columns(&self) -> usize {
        self.cols
    }
}

/// Answers the shell's terminal queries by writing replies back into the PTY,
/// and forwards OSC title changes to the owning view (tab labels).
struct Responder {
    terminals: Arc<Terminals>,
    id: String,
    on_title: Arc<dyn Fn(String) + Send + Sync>,
}

impl EventListener for Responder {
    fn send_event(&self, event: Event) {
        match event {
            Event::PtyWrite(text) => self.terminals.write_bytes(&self.id, text.as_bytes()),
            Event::Title(title) => (self.on_title)(title),
            _ => {}
        }
    }
}

struct Inner {
    processor: Processor,
    term: Term<Responder>,
    cols: usize,
    rows: usize,
}

/// A live shell + its parsed grid. Cheap to clone the `Arc` handles; the grid
/// itself sits behind one mutex (reader thread parses, GPUI thread snapshots).
pub struct TermSession {
    inner: Arc<Mutex<Inner>>,
    terminals: Arc<Terminals>,
    id: String,
    pub exited: Arc<AtomicBool>,
    pub got_output: Arc<AtomicBool>,
    dirty: Arc<AtomicBool>,
    /// Last painted element bounds `(x, y, w, h)` in logical pixels — the view
    /// needs them to turn mouse positions into grid cells.
    pub bounds: Arc<Mutex<Option<(f32, f32, f32, f32)>>>,
}

impl TermSession {
    /// Spawns the shell through `cano-core` and returns the session plus two
    /// receivers: `wake` (one message per clean→dirty transition, for repaint
    /// scheduling) and `titles` (OSC 0/2 title changes for the tab label).
    #[allow(clippy::too_many_arguments)]
    pub fn spawn(
        terminals: Arc<Terminals>,
        id: &str,
        repo: &str,
        cols: usize,
        rows: usize,
        shell: &str,
    ) -> Result<(TermSession, UnboundedReceiver<()>, UnboundedReceiver<String>), String> {
        let (wake_tx, wake_rx) = unbounded::<()>();
        let (title_tx, title_rx) = unbounded::<String>();
        let dirty = Arc::new(AtomicBool::new(false));
        let exited = Arc::new(AtomicBool::new(false));
        let got_output = Arc::new(AtomicBool::new(false));

        let title_forward = Arc::new(move |title: String| {
            let _ = title_tx.unbounded_send(title);
        });
        let responder = Responder {
            terminals: Arc::clone(&terminals),
            id: id.to_string(),
            on_title: title_forward,
        };
        let size = TermSize {
            cols: cols.max(2),
            rows: rows.max(1),
        };
        let config = Config {
            scrolling_history: SCROLLBACK,
            ..Config::default()
        };
        let inner = Arc::new(Mutex::new(Inner {
            processor: Processor::new(),
            term: Term::new(config, &size, responder),
            cols: size.cols,
            rows: size.rows,
        }));

        let inner_bytes = Arc::clone(&inner);
        let dirty_bytes = Arc::clone(&dirty);
        let got_bytes = Arc::clone(&got_output);
        let wake_bytes: UnboundedSender<()> = wake_tx.clone();
        let on_bytes = Arc::new(move |chunk: Vec<u8>| {
            {
                let mut inner = inner_bytes.lock().unwrap_or_else(|p| p.into_inner());
                let Inner { processor, term, .. } = &mut *inner;
                processor.advance(term, &chunk);
            }
            got_bytes.store(true, Ordering::Release);
            if !dirty_bytes.swap(true, Ordering::AcqRel) {
                let _ = wake_bytes.unbounded_send(());
            }
        });
        let exited_flag = Arc::clone(&exited);
        let wake_exit: UnboundedSender<()> = wake_tx.clone();
        let on_exit = Arc::new(move |_code: u32| {
            exited_flag.store(true, Ordering::Release);
            let _ = wake_exit.unbounded_send(());
        });

        terminals.create_raw(id, repo, cols as f64, rows as f64, shell, on_bytes, on_exit)?;

        Ok((
            TermSession {
                inner,
                terminals,
                id: id.to_string(),
                exited,
                got_output,
                dirty,
                bounds: Arc::new(Mutex::new(None)),
            },
            wake_rx,
            title_rx,
        ))
    }

    pub fn write(&self, bytes: &[u8]) {
        self.terminals.write_bytes(&self.id, bytes);
    }

    /// Resizes both the PTY and the parsed grid (no-op when unchanged).
    pub fn resize(&self, cols: usize, rows: usize) {
        let cols = cols.max(2);
        let rows = rows.max(1);
        {
            let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            if inner.cols == cols && inner.rows == rows {
                return;
            }
            inner.term.resize(TermSize { cols, rows });
            inner.cols = cols;
            inner.rows = rows;
        }
        self.terminals.resize(&self.id, cols as f64, rows as f64);
    }

    pub fn grid_size(&self) -> (usize, usize) {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        (inner.cols, inner.rows)
    }

    /// Scrolls the scrollback view by `delta` lines (positive = older lines up).
    pub fn scroll(&self, delta: i32) {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        use alacritty_terminal::grid::Scroll;
        inner.term.scroll_display(Scroll::Delta(delta));
    }

    pub fn scroll_to_top(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        use alacritty_terminal::grid::Scroll;
        inner.term.scroll_display(Scroll::Top);
    }

    pub fn scroll_to_bottom(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        use alacritty_terminal::grid::Scroll;
        inner.term.scroll_display(Scroll::Bottom);
    }

    pub fn set_bounds(&self, x: f32, y: f32, w: f32, h: f32) {
        *self.bounds.lock().unwrap_or_else(|p| p.into_inner()) = Some((x, y, w, h));
    }

    pub fn bounds(&self) -> Option<(f32, f32, f32, f32)> {
        *self.bounds.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Clears the repaint flag after a paint (the wake loop's throttle relies on it).
    pub fn clear_dirty(&self) {
        self.dirty.store(false, Ordering::Release);
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty.load(Ordering::Acquire)
    }

    /// Whether the terminal application enabled bracketed paste (authenticode
    /// `[?2004h`) — pasted text must be wrapped in ESC[200~ … ESC[201~ then.
    pub fn bracketed_paste(&self) -> bool {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        use alacritty_terminal::term::TermMode;
        inner.term.mode().contains(TermMode::BRACKETED_PASTE)
    }

    /// Snapshots the visible grid: one `Vec<Cell>` per screen row (top to bottom,
    /// scrollback offset applied) plus the cursor cell `(col, row)` when visible.
    pub fn snapshot(&self) -> GridSnapshot {
        let inner = self.inner.lock().unwrap_or_else(|p| p.into_inner());
        let grid = inner.term.grid();
        let cols = inner.cols;
        let rows = inner.rows;
        let display_offset = grid.display_offset() as i32;
        let mut cells: Vec<Vec<Cell>> = Vec::with_capacity(rows);
        // alacritty `Line(0)` is the top visible line at display_offset 0
        // (verified by the dump_line_mapping test); scrolling up shifts the
        // visible window to negative lines.
        for line in 0..rows as i32 {
            let row = &grid[alacritty_terminal::index::Line(line - display_offset)];
            cells.push((0..cols).map(|col| row[alacritty_terminal::index::Column(col)].clone()).collect());
        }
        let cursor_point = grid.cursor.point;
        let cursor_pos = if cursor_point.line.0 >= -display_offset {
            let col = cursor_point.column.0;
            let from_top = cursor_point.line.0 + display_offset;
            if col < cols && from_top >= 0 && (from_top as usize) < rows {
                Some((col, from_top as usize))
            } else {
                None
            }
        } else {
            None
        };
        GridSnapshot {
            cols,
            rows,
            cells,
            cursor: cursor_pos,
        }
    }
}

pub struct GridSnapshot {
    pub cols: usize,
    pub rows: usize,
    pub cells: Vec<Vec<Cell>>,
    /// `(col, row)` of the cursor in screen coordinates when visible.
    pub cursor: Option<(usize, usize)>,
}
