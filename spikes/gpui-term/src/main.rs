//! Benchmark spike: a cmd.exe shell in a ConPTY, parsed by alacritty_terminal and, unless `--headless`, drawn by GPUI.
//!
//! It drives the workload of tests/e2e/terminal-memory-bench.spec.ts by itself (wait for the prompt, wait 5 s, stream
//! `git log --stat --color=always` N times, wait for the BENCH-DONE marker) and appends timestamped events to `--events`, so
//! bench.ps1 can line its per-second process samples up with them. `--thai` skips the workload and echoes the Thai test line.
//!
//! Usage: gpui-term [--headless] [--thai] [--loops N] [--repo PATH] [--events FILE]

use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use alacritty_terminal::event::{Event, EventListener};
use alacritty_terminal::grid::{Dimensions, Row};
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::{Cell, Flags};
use alacritty_terminal::term::{Config, Term};
use alacritty_terminal::vte::ansi::{Color, NamedColor, Processor};
use futures::StreamExt;
use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui::{
    App, Bounds, Context, Font, FontFallbacks, Hsla, IntoElement, Render, StyledText, TextRun, Window, WindowBounds, WindowOptions, div, font,
    prelude::*, px, rgb, size,
};
use gpui_platform::application;
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};

const COLUMNS: usize = 120;
const ROWS: usize = 30;
/// Same scrollback as the app's xterm.
const SCROLLBACK: usize = 2000;
const FONT_FAMILY: &str = "Cascadia Mono";
const FONT_SIZE: f32 = 13.0;
const LINE_HEIGHT: f32 = 17.0;
/// Reads that arrive within one frame are painted together.
const FRAME: Duration = Duration::from_millis(8);
const DONE_MARKER: &[u8] = b"BENCH-DONE";
const THAI_LINE: &str = "echo สวัสดี น้ำที่นี่ จำ กิ๊ก ปู่ ฤๅษี";

const FOREGROUND: u32 = 0xd4d4d4;
const BACKGROUND: u32 = 0x1e1e1e;
const ANSI: [u32; 16] = [
    0x000000, 0xcd3131, 0x0dbc79, 0xe5e510, 0x2472c8, 0xbc3fbc, 0x11a8cd, 0xe5e5e5, 0x666666, 0xf14c4c, 0x23d18b, 0xf5f543,
    0x3b8eea, 0xd670d6, 0x29b8db, 0xffffff,
];

struct Options {
    headless: bool,
    thai: bool,
    loops: u32,
    repo: PathBuf,
    events: Option<PathBuf>,
}

fn parse_options() -> Options {
    let mut options = Options {
        headless: false,
        thai: false,
        loops: 20,
        repo: std::env::current_dir().expect("current dir"),
        events: None,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--headless" => options.headless = true,
            "--thai" => options.thai = true,
            "--loops" => options.loops = args.next().and_then(|v| v.parse().ok()).expect("--loops N"),
            "--repo" => options.repo = args.next().expect("--repo PATH").into(),
            "--events" => options.events = Some(args.next().expect("--events FILE").into()),
            other => panic!("unknown argument {other}"),
        }
    }
    options
}

/// Appends `<name> <unix ms>` lines for bench.ps1.
struct EventLog {
    file: Option<Mutex<File>>,
}

impl EventLog {
    fn open(path: &Option<PathBuf>) -> Self {
        let file = path
            .as_ref()
            .map(|p| Mutex::new(OpenOptions::new().create(true).append(true).open(p).expect("events file")));
        Self { file }
    }

    fn record(&self, name: &str) {
        let millis = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis();
        println!("EVENT {name} {millis}");
        if let Some(file) = &self.file {
            let _ = writeln!(file.lock().unwrap(), "{name} {millis}");
        }
    }
}

struct TermSize;

impl Dimensions for TermSize {
    fn total_lines(&self) -> usize {
        ROWS
    }
    fn screen_lines(&self) -> usize {
        ROWS
    }
    fn columns(&self) -> usize {
        COLUMNS
    }
}

type PtyWriter = Arc<Mutex<Box<dyn Write + Send>>>;

/// Answers the shell's queries (cursor position reports and the like) by writing the reply back into the PTY.
struct PtyResponder {
    writer: PtyWriter,
}

impl EventListener for PtyResponder {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(text) = event {
            let _ = self.writer.lock().unwrap().write_all(text.as_bytes());
        }
    }
}

type SharedTerm = Arc<Mutex<Term<PtyResponder>>>;

/// Keeps the PTY and the shell alive for as long as it is held.
struct Shell {
    term: SharedTerm,
    _master: Box<dyn MasterPty + Send>,
    _child: Box<dyn Child + Send + Sync>,
}

enum ShellSignal {
    Prompt,
    Done,
}

/// Starts cmd.exe in the repo, a reader thread that parses its output into `term`, and the thread that drives the workload.
/// `dirty` is set by the reader when new output lands and cleared by the view when it repaints; `wake` gets one message each
/// time it goes from clean to dirty.
fn start_shell(options: &Options, wake: UnboundedSender<()>, dirty: Arc<AtomicBool>) -> Shell {
    let pair = native_pty_system()
        .openpty(PtySize {
            rows: ROWS as u16,
            cols: COLUMNS as u16,
            pixel_width: 0,
            pixel_height: 0,
        })
        .expect("openpty");
    let mut command = CommandBuilder::new("cmd.exe");
    command.cwd(&options.repo);
    let child = pair.slave.spawn_command(command).expect("spawn cmd.exe");
    drop(pair.slave);

    let writer: PtyWriter = Arc::new(Mutex::new(pair.master.take_writer().expect("pty writer")));
    let config = Config {
        scrolling_history: SCROLLBACK,
        ..Config::default()
    };
    let term: SharedTerm = Arc::new(Mutex::new(Term::new(
        config,
        &TermSize,
        PtyResponder {
            writer: Arc::clone(&writer),
        },
    )));

    let (signal_tx, signal_rx) = mpsc::channel();
    let reader = pair.master.try_clone_reader().expect("pty reader");
    spawn_reader(reader, Arc::clone(&term), wake, dirty, signal_tx);
    spawn_driver(options, writer, signal_rx);

    Shell {
        term,
        _master: pair.master,
        _child: child,
    }
}

fn spawn_reader(
    mut reader: Box<dyn Read + Send>,
    term: SharedTerm,
    wake: UnboundedSender<()>,
    dirty: Arc<AtomicBool>,
    signals: mpsc::Sender<ShellSignal>,
) {
    thread::spawn(move || {
        let mut processor: Processor = Processor::new();
        let mut buffer = vec![0u8; 64 * 1024];
        // Keeps the end of the previous read so a marker split across two reads still matches.
        let mut tail: Vec<u8> = Vec::new();
        let mut prompt_seen = false;
        let debug_thai = std::env::var_os("GPUI_TERM_DEBUG_THAI").is_some();
        loop {
            let read = match reader.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(n) => n,
            };
            let chunk = &buffer[..read];
            processor.advance(&mut *term.lock().unwrap(), chunk);
            if debug_thai && String::from_utf8_lossy(chunk).chars().any(is_thai) {
                dump_thai(chunk, &term.lock().unwrap());
            }

            tail.extend_from_slice(chunk);
            if !prompt_seen && tail.contains(&b'>') {
                prompt_seen = true;
                let _ = signals.send(ShellSignal::Prompt);
            }
            if tail.windows(DONE_MARKER.len()).any(|w| w == DONE_MARKER) {
                let _ = signals.send(ShellSignal::Done);
            }
            tail.drain(..tail.len().saturating_sub(DONE_MARKER.len()));

            if !dirty.swap(true, Ordering::AcqRel) {
                let _ = wake.unbounded_send(());
            }
        }
    });
}

fn spawn_driver(options: &Options, writer: PtyWriter, signals: mpsc::Receiver<ShellSignal>) {
    let events = EventLog::open(&options.events);
    let thai = options.thai;
    let command = format!(
        "(for /L %i in (1,1,{}) do @git -C \"{}\" --no-pager log --stat --color=always) & echo BENCH-^DONE\r",
        options.loops,
        options.repo.display()
    );
    let send = move |text: &str| {
        let mut writer = writer.lock().unwrap();
        writer.write_all(text.as_bytes()).expect("pty write");
        writer.flush().ok();
    };
    thread::spawn(move || {
        wait_for(&signals, |s| matches!(s, ShellSignal::Prompt));
        events.record("prompt");
        if thai {
            thread::sleep(Duration::from_secs(1));
            // GPUI_TERM_PROBE_NO_MAI_EK=1 drops U+0E48 (zero width, so no cell moves) for the screenshot diff.
            let line = if std::env::var_os("GPUI_TERM_PROBE_NO_MAI_EK").is_some() {
                THAI_LINE.replace('\u{0E48}', "")
            } else {
                THAI_LINE.to_string()
            };
            send(&format!("{line}\r"));
            events.record("thai");
            return;
        }
        thread::sleep(Duration::from_secs(5));
        events.record("open");
        send(&command);
        events.record("start");
        wait_for(&signals, |s| matches!(s, ShellSignal::Done));
        events.record("done");
        thread::sleep(Duration::from_secs(65));
        events.record("end");
        std::process::exit(0);
    });
}

fn is_thai(c: char) -> bool {
    ('\u{0E00}'..='\u{0E7F}').contains(&c)
}

/// GPUI_TERM_DEBUG_THAI=1: prints the raw chunk and every Thai cell (base char + zero-width marks) to tell a parse problem from a
/// drawing one.
fn dump_thai(chunk: &[u8], term: &Term<PtyResponder>) {
    println!("RAW {:?}", String::from_utf8_lossy(chunk));
    let grid = term.grid();
    for line in 0..ROWS {
        let row = &grid[Line(line as i32)];
        let cells: Vec<String> = (0..COLUMNS)
            .map(|col| &row[Column(col)])
            .filter(|cell| is_thai(cell.c))
            .map(|cell| {
                let marks: String = cell.zerowidth().unwrap_or(&[]).iter().map(|m| format!("+U+{:04X}", *m as u32)).collect();
                format!("U+{:04X}{marks}", cell.c as u32)
            })
            .collect();
        if !cells.is_empty() {
            println!("LINE {line}: {}", cells.join(" "));
        }
    }
}

fn wait_for(signals: &mpsc::Receiver<ShellSignal>, wanted: impl Fn(&ShellSignal) -> bool) {
    while let Ok(signal) = signals.recv() {
        if wanted(&signal) {
            return;
        }
    }
    panic!("shell output ended before the expected signal");
}

fn hsla(hex: u32) -> Hsla {
    rgb(hex).into()
}

/// xterm's 256-colour palette: 16 ANSI colours, a 6×6×6 cube, then 24 greys.
fn indexed_color(index: u8) -> u32 {
    match index {
        0..=15 => ANSI[index as usize],
        16..=231 => {
            let level = |v: u8| if v == 0 { 0 } else { 55 + 40 * v as u32 };
            let i = index - 16;
            (level(i / 36) << 16) | (level((i / 6) % 6) << 8) | level(i % 6)
        }
        _ => {
            let grey = 8 + 10 * (index - 232) as u32;
            (grey << 16) | (grey << 8) | grey
        }
    }
}

fn resolve_color(color: Color, default: u32) -> u32 {
    match color {
        Color::Spec(c) => ((c.r as u32) << 16) | ((c.g as u32) << 8) | c.b as u32,
        Color::Indexed(index) => indexed_color(index),
        Color::Named(named) if (named as usize) < 16 => ANSI[named as usize],
        Color::Named(NamedColor::Background) => BACKGROUND,
        Color::Named(NamedColor::Foreground) => FOREGROUND,
        Color::Named(_) => default,
    }
}

/// Foreground, and background only when it differs from the terminal's.
fn cell_colors(cell: &Cell) -> (Hsla, Option<Hsla>) {
    let mut fg = resolve_color(cell.fg, FOREGROUND);
    let mut bg = resolve_color(cell.bg, BACKGROUND);
    if cell.flags.contains(Flags::INVERSE) {
        std::mem::swap(&mut fg, &mut bg);
    }
    let background = (bg != BACKGROUND).then(|| hsla(bg));
    (hsla(fg), background)
}

fn is_blank(cell: &Cell) -> bool {
    cell.c == ' ' && cell.bg == Color::Named(NamedColor::Background) && !cell.flags.contains(Flags::INVERSE)
}

/// One screen row as text plus colour runs. Trailing blank cells are dropped; wide characters skip their spacer cell.
fn row_text(row: &Row<Cell>, font: &Font) -> (String, Vec<TextRun>) {
    let used = (0..COLUMNS).rev().find(|&col| !is_blank(&row[Column(col)])).map_or(0, |col| col + 1);
    let mut text = String::with_capacity(used);
    let mut runs: Vec<TextRun> = Vec::new();
    for col in 0..used {
        let cell = &row[Column(col)];
        if cell.flags.contains(Flags::WIDE_CHAR_SPACER) {
            continue;
        }
        let start = text.len();
        text.push(cell.c);
        if let Some(marks) = cell.zerowidth() {
            text.extend(marks);
        }
        let len = text.len() - start;
        let (color, background_color) = cell_colors(cell);
        match runs.last_mut() {
            Some(run) if run.color == color && run.background_color == background_color => run.len += len,
            _ => runs.push(TextRun {
                len,
                font: font.clone(),
                color,
                background_color,
                underline: None,
                strikethrough: None,
            }),
        }
    }
    (text, runs)
}

struct TerminalView {
    shell: Shell,
    font: Font,
    /// GPUI_TERM_TEXT_PROBE: draws Thai sample lines above the grid, straight through GPUI, for the Thai check.
    text_probe: bool,
}

impl TerminalView {
    fn new(shell: Shell, mut wake: UnboundedReceiver<()>, dirty: Arc<AtomicBool>, cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            while wake.next().await.is_some() {
                // Let a burst of reads pile up into one paint instead of repainting per read.
                cx.background_executor().timer(FRAME).await;
                dirty.store(false, Ordering::Release);
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            shell,
            font: terminal_font(),
            text_probe: std::env::var_os("GPUI_TERM_TEXT_PROBE").is_some(),
        }
    }
}

/// GPUI_TERM_FONT="Family[,Fallback,...]" overrides the font, for the Thai rendering check.
fn terminal_font() -> Font {
    let Ok(spec) = std::env::var("GPUI_TERM_FONT") else {
        return font(FONT_FAMILY);
    };
    let mut names = spec.split(',').map(|name| name.trim().to_string());
    let mut chosen = font(names.next().unwrap_or_else(|| FONT_FAMILY.to_string()));
    let fallbacks: Vec<String> = names.collect();
    if !fallbacks.is_empty() {
        chosen.fallbacks = Some(FontFallbacks::from_fonts(fallbacks));
    }
    chosen
}

impl Render for TerminalView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let term = self.shell.term.lock().unwrap();
        let grid = term.grid();
        let rows: Vec<_> = (0..ROWS)
            .map(|line| {
                let (text, runs) = row_text(&grid[Line(line as i32)], &self.font);
                div()
                    .h(px(LINE_HEIGHT))
                    .whitespace_nowrap()
                    .child(StyledText::new(text).with_runs(runs))
            })
            .collect();
        div()
            .size_full()
            .p_2()
            .bg(hsla(BACKGROUND))
            .text_color(hsla(FOREGROUND))
            .font_family(self.font.family.clone())
            .text_size(px(FONT_SIZE))
            .line_height(px(LINE_HEIGHT))
            .when(self.text_probe, |root| {
                // Thai drawn by GPUI directly, outside the terminal grid: one fixed box per word and size, so a screenshot with
                // GPUI_TERM_PROBE_NO_MAI_EK=1 (every U+0E48 removed) can be diffed against one without it, box by box.
                let strip = std::env::var_os("GPUI_TERM_PROBE_NO_MAI_EK").is_some();
                let words = ["ก่", "ที่", "ปู่", "นี่"];
                let band = |size: f32| {
                    div().flex().h(px(size * 2.5)).items_center().text_size(px(size)).line_height(px(size * 2.)).children(
                        words.map(|word| {
                            let text = if strip { word.replace('\u{0E48}', "") } else { word.to_string() };
                            div().w(px(size * 4.)).child(text)
                        }),
                    )
                };
                root.child(band(13.)).child(band(16.)).child(band(20.)).child(band(32.))
            })
            .children(rows)
    }
}

fn main() {
    let options = parse_options();
    let (wake_tx, wake_rx) = unbounded();
    let dirty = Arc::new(AtomicBool::new(false));
    let shell = start_shell(&options, wake_tx, Arc::clone(&dirty));

    if options.headless {
        // Parse-only: no window; the driver thread exits the process when the run is over.
        drop(wake_rx);
        let _shell = shell;
        loop {
            thread::park();
        }
    }

    application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(COLUMNS as f32 * 8.0 + 16.0), px(ROWS as f32 * LINE_HEIGHT + 16.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |_, cx| cx.new(|cx| TerminalView::new(shell, wake_rx, dirty, cx)),
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}
