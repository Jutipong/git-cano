//! PTY sessions for the terminal panel — the mirror of `src/main/terminal.ts` (see `src/main/AGENTS.md` → "Terminal panel").
//!
//! One shell per terminal id, independent of repo lifetime. Output streams as `terminal:data`, exits as `terminal:exit`. On Windows
//! `portable-pty` prefers a sideloaded `conpty.dll` + `OpenConsole.exe` next to the exe over the OS ConPTY — the same choice the
//! Electron build makes with node-pty's bundled DLL (the OS ConPTY corrupts Thai in TUI redraws), so the installer must ship them.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use portable_pty::{ChildKiller, CommandBuilder, MasterPty, PtySize, native_pty_system};
use serde::Serialize;
use serde_json::json;

struct Session {
    repo: String,
    generation: u64,
    master: Box<dyn MasterPty + Send>,
    writer: Box<dyn Write + Send>,
    killer: Box<dyn ChildKiller + Send + Sync>,
    cols: u16,
    rows: u16,
}

/// Pushes a main → renderer event (`terminal:data` / `terminal:exit`) with its positional payload.
pub type Emit = Arc<dyn Fn(&'static str, serde_json::Value) + Send + Sync>;

#[derive(Default)]
pub struct Terminals {
    sessions: Arc<Mutex<HashMap<String, Session>>>,
    next_generation: AtomicU64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalData<'a> {
    terminal_id: &'a str,
    repo_path: &'a str,
    data: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct TerminalExit<'a> {
    terminal_id: &'a str,
    repo_path: &'a str,
    exit_code: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    signal: Option<u32>,
}

/// xterm briefly reports 0 while a panel is hidden — never create/resize with invalid dimensions.
fn clamp_cols(cols: f64) -> u16 {
    if cols.is_finite() && cols >= 1.0 {
        (cols.floor() as u16).max(2)
    } else {
        80
    }
}

fn clamp_rows(rows: f64) -> u16 {
    if rows.is_finite() && rows >= 1.0 {
        (rows.floor() as u16).max(1)
    } else {
        24
    }
}

/// ConPTY starts in codepage 437: Windows shells must switch to UTF-8 first (BOM-less encoder — the BOM one kills the process
/// group under ConPTY on Windows PowerShell 5.1).
const POWER_SHELL_ARGS: &[&str] = &[
    "-NoExit",
    "-Command",
    "chcp 65001 > $null; [Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false)",
];

fn path_var() -> String {
    std::env::vars()
        .find(|(k, _)| k.eq_ignore_ascii_case("path"))
        .map(|(_, v)| v)
        .unwrap_or_default()
}

/// A plain file (MSI) or a Store/MSIX app-execution alias — `symlink_metadata` reads the alias itself instead of following it into the
/// locked WindowsApps folder.
fn shell_file_exists(candidate: &Path) -> bool {
    std::fs::symlink_metadata(candidate)
        .map(|m| m.is_file() || m.file_type().is_symlink())
        .unwrap_or(false)
}

/// The standard pwsh install locations, independent of PATH (`knownPwshLocations`): a GUI launch inherits the login-time PATH
/// snapshot, which can predate the MSIX install that (re)adds WindowsApps to the user PATH — the PATH scan then misses a Store install
/// that is present and every shell falls back to cmd.
fn known_pwsh_locations() -> Vec<PathBuf> {
    let program_files = std::env::var_os("ProgramFiles")
        .map_or_else(|| PathBuf::from(r"C:\Program Files"), PathBuf::from);
    let local_app_data = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("USERPROFILE")
                .map(|home| Path::new(&home).join("AppData").join("Local"))
        });
    let mut locations = vec![program_files.join("PowerShell").join("7").join("pwsh.exe")];
    if let Some(local) = local_app_data {
        locations.push(local.join("Microsoft").join("WindowsApps").join("pwsh.exe"));
    }
    locations
}

/// Spawn by full path when pwsh was found at a standard location — a stale PATH snapshot must not matter.
fn pwsh_file() -> String {
    known_pwsh_locations()
        .into_iter()
        .find(|p| shell_file_exists(p))
        .map_or_else(|| "pwsh.exe".into(), |p| p.to_string_lossy().into_owned())
}

fn has_pwsh() -> bool {
    static CACHE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CACHE.get_or_init(|| {
        let exts: Vec<String> = std::env::var("PATHEXT")
            .unwrap_or_else(|_| ".EXE".into())
            .split(';')
            .filter(|e| !e.is_empty())
            .map(String::from)
            .collect();
        let on_path = std::env::split_paths(&path_var()).any(|dir| {
            exts.iter().any(|ext| {
                [ext.to_lowercase(), ext.clone()]
                    .iter()
                    .any(|e| shell_file_exists(&dir.join(format!("pwsh{e}"))))
            })
        });
        on_path || known_pwsh_locations().iter().any(|p| shell_file_exists(p))
    })
}

struct ShellCommand {
    file: String,
    args: Vec<String>,
    label: String,
}

fn shell_command(preferred: &str) -> ShellCommand {
    if !cfg!(windows) {
        let file = std::env::var("SHELL")
            .ok()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "/bin/bash".into());
        let label = Path::new(&file)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| file.clone());
        return ShellCommand {
            file,
            args: vec![],
            label,
        };
    }
    let cmd = std::env::var("COMSPEC").unwrap_or_else(|_| "cmd.exe".into());
    let cmd_shell = || ShellCommand {
        file: cmd.clone(),
        args: ["/d", "/s", "/k", "chcp 65001 >nul"]
            .map(String::from)
            .to_vec(),
        label: "cmd".into(),
    };
    let ps = |file: &str, label: &str| ShellCommand {
        file: file.into(),
        args: POWER_SHELL_ARGS.iter().map(|s| s.to_string()).collect(),
        label: label.into(),
    };
    match preferred {
        // PowerShell 7 is the default but optional — fall back to Command Prompt silently.
        "pwsh" if has_pwsh() => ps(&pwsh_file(), "pwsh"),
        "powershell" => ps("powershell.exe", "powershell"),
        _ => cmd_shell(),
    }
}

/// User bin dirs a GUI launch misses (`userBinCandidates`).
fn user_bin_candidates() -> Vec<PathBuf> {
    let env = |k: &str| {
        std::env::var_os(k)
            .map(PathBuf::from)
            .filter(|p| !p.as_os_str().is_empty())
    };
    if cfg!(windows) {
        let home = env("USERPROFILE");
        let app_data =
            env("APPDATA").or_else(|| home.as_ref().map(|h| h.join("AppData").join("Roaming")));
        let local =
            env("LOCALAPPDATA").or_else(|| home.as_ref().map(|h| h.join("AppData").join("Local")));
        [
            app_data.map(|d| d.join("npm")),
            local
                .as_ref()
                .map(|d| d.join("Microsoft").join("WinGet").join("Links")),
            home.as_ref().map(|h| h.join("scoop").join("shims")),
            home.as_ref().map(|h| h.join(".opencode").join("bin")),
            home.as_ref().map(|h| h.join(".local").join("bin")),
            local.map(|d| d.join("Microsoft").join("WindowsApps")),
        ]
        .into_iter()
        .flatten()
        .collect()
    } else {
        let home = env("HOME");
        let mut v = vec![
            PathBuf::from("/opt/homebrew/bin"),
            PathBuf::from("/opt/homebrew/sbin"),
            PathBuf::from("/usr/local/bin"),
        ];
        if let Some(h) = home {
            v.push(h.join(".local").join("bin"));
            v.push(h.join(".opencode").join("bin"));
        }
        v
    }
}

/// Prepends candidate dirs missing from `existing`, in order, without duplicates (`mergePathValue` in `shared/terminalPath.ts`).
pub fn merge_path_value(
    existing: &str,
    candidates: &[String],
    delimiter: char,
    case_insensitive: bool,
) -> String {
    let norm = |e: &str| {
        let t = e.trim().trim_end_matches(['/', '\\']);
        if case_insensitive {
            t.to_lowercase()
        } else {
            t.to_string()
        }
    };
    let entries: Vec<&str> = existing
        .split(delimiter)
        .filter(|p| !p.trim().is_empty())
        .collect();
    let mut seen: std::collections::HashSet<String> = entries.iter().map(|e| norm(e)).collect();
    let mut out: Vec<String> = Vec::new();
    for c in candidates {
        if c.trim().is_empty() || !seen.insert(norm(c)) {
            continue;
        }
        out.push(c.clone());
    }
    out.extend(entries.iter().map(|e| e.to_string()));
    out.join(&delimiter.to_string())
}

fn terminal_env() -> Vec<(String, String)> {
    let mut env: Vec<(String, String)> = std::env::vars().collect();
    let set = |env: &mut Vec<(String, String)>, k: &str, v: String| {
        env.retain(|(key, _)| key != k);
        env.push((k.into(), v));
    };
    set(&mut env, "TERM", "xterm-256color".into());
    set(&mut env, "COLORTERM", "truecolor".into());
    if !env.iter().any(|(k, _)| k == "LANG") {
        env.push(("LANG".into(), "en_US.UTF-8".into()));
    }
    let key = env
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("path"))
        .map(|(k, _)| k.clone())
        .unwrap_or_else(|| if cfg!(windows) { "Path" } else { "PATH" }.into());
    let before = env
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    let candidates: Vec<String> = user_bin_candidates()
        .into_iter()
        .filter(|d| d.is_dir())
        .map(|d| d.to_string_lossy().into_owned())
        .collect();
    let merged = merge_path_value(
        &before,
        &candidates,
        if cfg!(windows) { ';' } else { ':' },
        cfg!(windows),
    );
    if merged != before {
        set(&mut env, &key, merged);
    }
    env
}

/// Splits complete UTF-8 off `pending`, keeping an incomplete trailing sequence for the next read.
fn take_utf8(pending: &mut Vec<u8>) -> String {
    let valid = match std::str::from_utf8(pending) {
        Ok(_) => pending.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        Err(_) => pending.len(), // genuinely invalid bytes: decode lossily rather than stall
    };
    let rest = pending.split_off(valid);
    let text = String::from_utf8_lossy(pending).into_owned();
    *pending = rest;
    text
}

/// How long a burst may gather after its first chunk, and how big it may get. Each message to the webview has a fixed cost, and a
/// large one travels as a fetch rather than a script, so a long burst (a log dump, a TUI redraw) goes out as a few big messages.
/// A few ms is far below one frame, so typing still echoes at once.
const COALESCE_WINDOW: Duration = Duration::from_millis(4);
const COALESCE_MAX_BYTES: usize = 256 * 1024;

/// Waits for the next chunk, then appends every chunk that follows within `COALESCE_WINDOW` (up to `COALESCE_MAX_BYTES`) to
/// `pending`. `None` once the reader has gone with nothing left; `Some(false)` when it went during this burst (flush, then stop).
fn coalesce_chunks(chunks: &mpsc::Receiver<Vec<u8>>, pending: &mut Vec<u8>) -> Option<bool> {
    pending.extend(chunks.recv().ok()?);
    let deadline = Instant::now() + COALESCE_WINDOW;
    while pending.len() < COALESCE_MAX_BYTES {
        match chunks.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(chunk) => pending.extend(chunk),
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => return Some(false),
        }
    }
    Some(true)
}

impl Terminals {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, Session>> {
        self.sessions.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Starts (or returns) the shell for an id — a remounted panel re-sends its id and gets the live shell back.
    pub fn create(
        &self,
        emit: Emit,
        id: &str,
        repo: &str,
        cols: f64,
        rows: f64,
        preferred: &str,
    ) -> Result<(), String> {
        if id.is_empty() {
            return Err("Terminal id is required".into());
        }
        if repo.is_empty() || !Path::new(repo).exists() {
            return Err(format!("Repository path does not exist: {repo}"));
        }
        if self.lock().contains_key(id) {
            self.resize(id, cols, rows);
            return Ok(());
        }
        let shell = shell_command(preferred);
        let (cols, rows) = (clamp_cols(cols), clamp_rows(rows));
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| {
                format!("Terminal is unavailable — could not open a pseudo-terminal ({e})")
            })?;
        let mut cmd = CommandBuilder::new(&shell.file);
        cmd.args(&shell.args);
        cmd.cwd(repo);
        cmd.env_clear();
        for (k, v) in terminal_env() {
            cmd.env(k, v);
        }
        // The inherited PWD belongs to whoever launched the app; a mismatched PWD makes zsh/bash fall back to the physical path
        // (`/private/var/…` on macOS) instead of the repo path the user opened.
        cmd.env("PWD", repo);
        let mut child = pair.slave.spawn_command(cmd).map_err(|e| {
            let text = e.to_string();
            if text.contains("No such file") || text.contains("cannot find") || text.contains("os error 2") {
                format!(
                    "Terminal is unavailable — {} was not found. Install it or pick another shell in Settings → Terminal.",
                    shell.file
                )
            } else {
                format!("Terminal is unavailable — could not start {} ({text})", shell.file)
            }
        })?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let killer = child.clone_killer();
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed);
        self.lock().insert(
            id.into(),
            Session {
                repo: repo.into(),
                generation,
                master: pair.master,
                writer,
                killer,
                cols,
                rows,
            },
        );

        let (chunks_tx, chunks_rx) = mpsc::channel::<Vec<u8>>();
        std::thread::spawn(move || {
            let mut buf = [0u8; 64 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        if chunks_tx.send(buf[..n].to_vec()).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let (emit_out, id_out, repo_out) = (Arc::clone(&emit), id.to_string(), repo.to_string());
        std::thread::spawn(move || {
            let mut pending = Vec::new();
            while let Some(open) = coalesce_chunks(&chunks_rx, &mut pending) {
                let data = take_utf8(&mut pending);
                if !data.is_empty() {
                    let payload = TerminalData {
                        terminal_id: &id_out,
                        repo_path: &repo_out,
                        data,
                    };
                    emit_out("terminal:data", json!([payload]));
                }
                if !open {
                    break;
                }
            }
        });

        let (id_exit, repo_exit, sessions) =
            (id.to_string(), repo.to_string(), Arc::clone(&self.sessions));
        std::thread::spawn(move || {
            let status = child.wait();
            // Only clear when this is still the live session for the id (a fast reopen may have replaced it).
            {
                let mut map = sessions.lock().unwrap_or_else(|p| p.into_inner());
                if map
                    .get(&id_exit)
                    .is_some_and(|s| s.generation == generation)
                {
                    map.remove(&id_exit);
                }
            }
            let exit_code = status.map(|s| s.exit_code()).unwrap_or(1);
            emit(
                "terminal:exit",
                json!([TerminalExit {
                    terminal_id: &id_exit,
                    repo_path: &repo_exit,
                    exit_code,
                    signal: None
                }]),
            );
        });
        log::info!(target: "terminal", "spawn {id} in {} ({})", Path::new(repo).file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), shell.file);
        Ok(())
    }

    pub fn write(&self, id: &str, data: &str) {
        if let Some(session) = self.lock().get_mut(id) {
            let _ = session.writer.write_all(data.as_bytes());
            let _ = session.writer.flush();
        }
    }

    /// Raw-bytes write for the GPUI terminal (`cano-term`): key encoding and parser replies
    /// are bytes, not necessarily valid UTF-8 in one piece.
    pub fn write_bytes(&self, id: &str, data: &[u8]) {
        if let Some(session) = self.lock().get_mut(id) {
            let _ = session.writer.write_all(data);
            let _ = session.writer.flush();
        }
    }

    /// Raw-output variant of `create` for the GPUI terminal: reader chunks go to `on_bytes`
    /// untouched (no UTF-8 coalescing — the alacritty parser handles any chunking) and the
    /// exit watcher reports through `on_exit`. Session bookkeeping/write/resize/dispose are
    /// the same as `create`, so both front-ends share one shell per id.
    pub fn create_raw(
        &self,
        id: &str,
        repo: &str,
        cols: f64,
        rows: f64,
        preferred: &str,
        on_bytes: Arc<dyn Fn(Vec<u8>) + Send + Sync>,
        on_exit: Arc<dyn Fn(u32) + Send + Sync>,
    ) -> Result<(), String> {
        if id.is_empty() {
            return Err("Terminal id is required".into());
        }
        if repo.is_empty() || !Path::new(repo).exists() {
            return Err(format!("Repository path does not exist: {repo}"));
        }
        if self.lock().contains_key(id) {
            self.resize(id, cols, rows);
            return Ok(());
        }
        let shell = shell_command(preferred);
        let (cols, rows) = (clamp_cols(cols), clamp_rows(rows));
        let pair = native_pty_system()
            .openpty(PtySize {
                rows,
                cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| {
                format!("Terminal is unavailable — could not open a pseudo-terminal ({e})")
            })?;
        let mut cmd = CommandBuilder::new(&shell.file);
        cmd.args(&shell.args);
        cmd.cwd(repo);
        cmd.env_clear();
        for (k, v) in terminal_env() {
            cmd.env(k, v);
        }
        cmd.env("PWD", repo);
        let mut child = pair.slave.spawn_command(cmd).map_err(|e| {
            let text = e.to_string();
            if text.contains("No such file") || text.contains("cannot find") || text.contains("os error 2") {
                format!(
                    "Terminal is unavailable — {} was not found. Install it or pick another shell in Settings → Terminal.",
                    shell.file
                )
            } else {
                format!("Terminal is unavailable — could not start {} ({text})", shell.file)
            }
        })?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = pair.master.take_writer().map_err(|e| e.to_string())?;
        let killer = child.clone_killer();
        let generation = self.next_generation.fetch_add(1, Ordering::Relaxed);
        self.lock().insert(
            id.into(),
            Session {
                repo: repo.into(),
                generation,
                master: pair.master,
                writer,
                killer,
                cols,
                rows,
            },
        );

        std::thread::spawn(move || {
            let mut buf = [0u8; 64 * 1024];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => on_bytes(buf[..n].to_vec()),
                }
            }
        });

        let (id_exit, sessions) = (id.to_string(), Arc::clone(&self.sessions));
        std::thread::spawn(move || {
            let status = child.wait();
            {
                let mut map = sessions.lock().unwrap_or_else(|p| p.into_inner());
                if map
                    .get(&id_exit)
                    .is_some_and(|s| s.generation == generation)
                {
                    map.remove(&id_exit);
                }
            }
            on_exit(status.map(|s| s.exit_code()).unwrap_or(1));
        });
        log::info!(target: "terminal", "spawn(raw) {id} in {} ({})", Path::new(repo).file_name().map(|n| n.to_string_lossy()).unwrap_or_default(), shell.file);
        Ok(())
    }

    pub fn resize(&self, id: &str, cols: f64, rows: f64) {
        let (cols, rows) = (clamp_cols(cols), clamp_rows(rows));
        if let Some(session) = self.lock().get_mut(id)
            && (session.cols != cols || session.rows != rows)
            && session
                .master
                .resize(PtySize {
                    rows,
                    cols,
                    pixel_width: 0,
                    pixel_height: 0,
                })
                .is_ok()
        {
            session.cols = cols;
            session.rows = rows;
        }
    }

    pub fn dispose(&self, id: &str) {
        if let Some(mut session) = self.lock().remove(id) {
            let _ = session.killer.kill();
            log::info!(target: "terminal", "dispose {id}");
        }
    }

    /// Only the renderer's "close repo tab" action — a workspace switch must keep its shells.
    pub fn dispose_repo(&self, repo: &str) -> usize {
        let mut map = self.lock();
        let ids: Vec<String> = map
            .iter()
            .filter(|(_, s)| s.repo == repo)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ids {
            if let Some(mut s) = map.remove(id) {
                let _ = s.killer.kill();
            }
        }
        ids.len()
    }

    /// The panel's "kill all" and app exit — a shell must never outlive the app.
    pub fn dispose_all(&self) -> usize {
        let mut map = self.lock();
        let count = map.len();
        for (_, mut s) in map.drain() {
            let _ = s.killer.kill();
        }
        count
    }
}

pub fn shell_label(preferred: &str) -> String {
    shell_command(preferred).label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_invalid_sizes() {
        assert_eq!((clamp_cols(0.0), clamp_rows(0.0)), (80, 24));
        assert_eq!((clamp_cols(1.0), clamp_rows(1.4)), (2, 1));
        assert_eq!((clamp_cols(f64::NAN), clamp_cols(120.7)), (80, 120));
    }

    #[test]
    fn path_merge_matches_the_ts_helper() {
        let c = vec!["/opt/homebrew/bin".to_string(), "/usr/bin".to_string()];
        assert_eq!(
            merge_path_value("/usr/bin:/bin", &c, ':', false),
            "/opt/homebrew/bin:/usr/bin:/bin"
        );
        assert_eq!(
            merge_path_value("C:\\Tools\\", &["c:\\tools".into()], ';', true),
            "C:\\Tools\\"
        );
        assert_eq!(
            merge_path_value("", &["/x".into(), "/x".into(), " ".into()], ':', false),
            "/x"
        );
    }

    #[test]
    fn utf8_split_across_reads() {
        let thai = "ทดสอบ".as_bytes();
        let mut pending = thai[..4].to_vec();
        assert_eq!(take_utf8(&mut pending), "ท");
        pending.extend_from_slice(&thai[4..]);
        assert_eq!(take_utf8(&mut pending), "ดสอบ");
        assert!(pending.is_empty());
    }

    #[test]
    fn unix_shell_label() {
        if !cfg!(windows) {
            assert!(!shell_label("pwsh").is_empty());
        }
    }
}

#[cfg(all(test, unix))]
mod pty_tests {
    use super::*;
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    fn recorder() -> (Emit, mpsc::Receiver<(String, serde_json::Value)>) {
        let (tx, rx) = mpsc::channel();
        let tx = Mutex::new(tx);
        let emit: Emit = Arc::new(move |name, payload| {
            let _ = tx.lock().unwrap().send((name.to_string(), payload));
        });
        (emit, rx)
    }

    /// Collects `terminal:data` text until `needle` shows up (or the deadline passes).
    fn read_until(rx: &mpsc::Receiver<(String, serde_json::Value)>, needle: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut out = String::new();
        while Instant::now() < deadline && !out.contains(needle) {
            if let Ok((name, payload)) = rx.recv_timeout(Duration::from_millis(200))
                && name == "terminal:data"
            {
                out.push_str(payload[0]["data"].as_str().unwrap_or(""));
            }
        }
        out
    }

    #[test]
    fn spawns_echoes_reuses_and_exits() {
        let terminals = Terminals::default();
        let (emit, rx) = recorder();
        let dir = std::env::temp_dir();
        let repo = dir.to_str().unwrap();
        terminals
            .create(Arc::clone(&emit), "t1", repo, 0.0, 0.0, "pwsh")
            .unwrap();
        terminals.write("t1", "echo git-cano-$((40+2))\n");
        assert!(read_until(&rx, "git-cano-42").contains("git-cano-42"));
        // Same id → same live shell (no second spawn); resize with a zero size is ignored safely.
        terminals
            .create(Arc::clone(&emit), "t1", repo, 0.0, 0.0, "pwsh")
            .unwrap();
        terminals.resize("t1", 0.0, 0.0);
        assert_eq!(terminals.lock().len(), 1);
        // Thai survives the UTF-8 decoding across reads.
        terminals.write("t1", "echo ทดสอบภาษาไทย\n");
        assert!(read_until(&rx, "ทดสอบภาษาไทย").contains("ทดสอบภาษาไทย"));
        terminals.write("t1", "exit 3\n");
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut exit = None;
        while Instant::now() < deadline && exit.is_none() {
            if let Ok((name, payload)) = rx.recv_timeout(Duration::from_millis(200))
                && name == "terminal:exit"
            {
                exit = payload[0]["exitCode"].as_u64();
            }
        }
        assert_eq!(exit, Some(3));
        assert!(
            terminals.lock().is_empty(),
            "an exited shell drops its session"
        );
        assert!(
            terminals
                .create(emit, "t2", "/definitely/not/here", 80.0, 24.0, "pwsh")
                .is_err()
        );
    }
}
