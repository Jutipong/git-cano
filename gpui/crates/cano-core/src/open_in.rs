//! Launching external apps — the mirror of `src/main/openIn.ts` (terminal, VS Code, Kiro, Rider, Visual Studio, Notepad++/Nextpad++,
//! default editor/app). A launch succeeds once the process exists; the launcher's exit code is only logged (JetBrains launchers hand
//! the path to a running IDE and exit non-zero in transient states while nothing is wrong).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

fn env_path(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
}

fn home() -> PathBuf {
    env_path(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).unwrap_or_default()
}

fn first_existing(candidates: impl IntoIterator<Item = PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find(|p| p.exists())
}

/// Spawns detached from our stdio and returns immediately; a reaper thread logs a non-zero exit.
fn run_cmd(
    cmd: impl AsRef<std::ffi::OsStr>,
    args: &[&std::ffi::OsStr],
    cwd: &Path,
) -> Result<(), String> {
    let name = cmd.as_ref().to_string_lossy().into_owned();
    let mut command = Command::new(cmd.as_ref());
    command
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP: the app must outlive git-cano.
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    let mut child = command
        .spawn()
        .map_err(|e| format!("Failed to launch \"{name}\": {e}"))?;
    std::thread::spawn(move || {
        if let Ok(status) = child.wait()
            && !status.success()
        {
            log::warn!(target: "app", "\"{name}\" exited with {status}");
        }
    });
    Ok(())
}

fn os(s: &str) -> &std::ffi::OsStr {
    std::ffi::OsStr::new(s)
}

pub fn open_terminal(dir: &str) -> Result<(), String> {
    let cwd = Path::new(dir);
    if cfg!(windows) {
        return run_cmd("wt", &[os("-d"), os(dir)], cwd).or_else(|_| run_cmd("cmd.exe", &[], cwd));
    }
    if cfg!(target_os = "macos") {
        return run_cmd("open", &[os("-a"), os("Terminal"), os(dir)], cwd);
    }
    Err(format!(
        "Opening a terminal is not supported on {} yet",
        std::env::consts::OS
    ))
}

pub fn open_vscode(target: &str, cwd: &str) -> Result<(), String> {
    let cli = first_existing([
        PathBuf::from("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code"),
        PathBuf::from("/usr/local/bin/code"),
        PathBuf::from("/opt/homebrew/bin/code"),
    ]);
    if let Some(cli) = cli {
        return run_cmd(cli, &[os(target)], Path::new(cwd));
    }
    if cfg!(windows) {
        let exe = first_existing(
            env_path("LOCALAPPDATA")
                .map(|d| {
                    d.join("Programs")
                        .join("Microsoft VS Code")
                        .join("Code.exe")
                })
                .into_iter()
                .chain([
                    PathBuf::from("C:\\Program Files\\Microsoft VS Code\\Code.exe"),
                    PathBuf::from("C:\\Program Files (x86)\\Microsoft VS Code\\Code.exe"),
                ]),
        );
        return match exe {
            Some(exe) => run_cmd(exe, &[os(target)], Path::new(cwd)),
            None => {
                Err("VS Code not found — install it or add the \"code\" command to PATH".into())
            }
        };
    }
    if cfg!(target_os = "macos") {
        return run_cmd(
            "open",
            &[os("-a"), os("Visual Studio Code"), os(target)],
            Path::new(cwd),
        );
    }
    Err(
        "VS Code CLI not found — install the \"code\" command from VS Code (Cmd/Ctrl+Shift+P → \"Shell Command: Install code in PATH\")"
            .into(),
    )
}

struct CsEntries {
    slns: Vec<PathBuf>,
    projs: Vec<PathBuf>,
}

fn collect_cs(dir: &Path, depth: u32, out: &mut CsEntries) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_file() {
            let ext = path
                .extension()
                .map(|e| e.to_string_lossy().to_lowercase())
                .unwrap_or_default();
            if ext == "sln" || ext == "slnx" {
                out.slns.push(path);
            } else if matches!(ext.as_str(), "csproj" | "fsproj" | "vbproj") {
                out.projs.push(path);
            }
        } else if kind.is_dir() && depth > 0 {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !matches!(
                name.as_str(),
                ".git" | ".vs" | "bin" | "obj" | "node_modules"
            ) {
                collect_cs(&path, depth - 1, out);
            }
        }
    }
}

/// The single `.sln` when there is exactly one, otherwise the folder.
fn csharp_open_target(dir: &str) -> PathBuf {
    let mut out = CsEntries {
        slns: vec![],
        projs: vec![],
    };
    collect_cs(Path::new(dir), 3, &mut out);
    if out.slns.len() == 1 {
        out.slns.remove(0)
    } else {
        PathBuf::from(dir)
    }
}

fn editor_open_target(target: &str) -> PathBuf {
    if Path::new(target).is_dir() {
        csharp_open_target(target)
    } else {
        PathBuf::from(target)
    }
}

fn versions_under(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .map(|e| e.filter_map(|e| e.ok()).map(|e| e.path()).collect())
        .unwrap_or_default()
}

fn find_rider() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if cfg!(windows) {
        let bins = ["rider64.exe", "rider.exe"];
        if let Some(local) = env_path("LOCALAPPDATA") {
            for version in versions_under(
                &local
                    .join("JetBrains")
                    .join("Toolbox")
                    .join("apps")
                    .join("Rider")
                    .join("ch-0"),
            ) {
                candidates.extend(bins.iter().map(|b| version.join("bin").join(b)));
            }
        }
        let jb = env_path("ProgramFiles")
            .unwrap_or_else(|| PathBuf::from("C:\\Program Files"))
            .join("JetBrains");
        for entry in versions_under(&jb) {
            if entry.file_name().is_some_and(|n| {
                n.to_string_lossy()
                    .to_lowercase()
                    .starts_with("jetbrains rider")
            }) {
                candidates.extend(bins.iter().map(|b| entry.join("bin").join(b)));
            }
        }
    } else if cfg!(target_os = "macos") {
        candidates.push(PathBuf::from(
            "/Applications/Rider.app/Contents/MacOS/rider",
        ));
        candidates.push(home().join("Applications/Rider.app/Contents/MacOS/rider"));
        for version in versions_under(
            &home().join("Library/Application Support/JetBrains/Toolbox/apps/Rider/ch-0"),
        ) {
            candidates.push(version.join("Rider.app/Contents/MacOS/rider"));
        }
    }
    first_existing(candidates)
}

fn find_visual_studio() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    let vswhere =
        PathBuf::from("C:\\Program Files (x86)\\Microsoft Visual Studio\\Installer\\vswhere.exe");
    if !vswhere.exists() {
        return None;
    }
    let mut cmd = Command::new(&vswhere);
    cmd.args([
        "-all",
        "-prerelease",
        "-products",
        "Microsoft.VisualStudio.Product.Community",
        "Microsoft.VisualStudio.Product.Professional",
        "Microsoft.VisualStudio.Product.Enterprise",
        "-requires",
        "Microsoft.VisualStudio.Component.CoreEditor",
        "-format",
        "value",
        "-property",
        "installationPath",
    ]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|install| {
            Path::new(install)
                .join("Common7")
                .join("IDE")
                .join("devenv.exe")
        })
        .find(|p| p.exists())
}

fn find_kiro() -> Option<PathBuf> {
    if cfg!(windows) {
        return first_existing(
            env_path("LOCALAPPDATA")
                .map(|d| d.join("Programs").join("Kiro").join("Kiro.exe"))
                .into_iter()
                .chain([PathBuf::from("C:\\Program Files\\Kiro\\Kiro.exe")]),
        );
    }
    if !cfg!(target_os = "macos") {
        return None;
    }
    // A VS Code fork: its CLI is bin/code inside the bundle.
    first_existing([
        PathBuf::from("/Applications/Kiro.app/Contents/Resources/app/bin/code"),
        home().join("Applications/Kiro.app/Contents/Resources/app/bin/code"),
    ])
}

fn find_notepad_plus_plus() -> Option<PathBuf> {
    if cfg!(windows) {
        let mut c: Vec<PathBuf> = Vec::new();
        for (key, rel) in [
            ("ProgramFiles", "Notepad++\\notepad++.exe"),
            ("ProgramFiles(x86)", "Notepad++\\notepad++.exe"),
            ("LOCALAPPDATA", "Programs\\Notepad++\\notepad++.exe"),
        ] {
            if let Some(base) = env_path(key) {
                c.push(base.join(rel));
            }
        }
        c.push(PathBuf::from("C:\\Program Files\\Notepad++\\notepad++.exe"));
        c.push(PathBuf::from(
            "C:\\Program Files (x86)\\Notepad++\\notepad++.exe",
        ));
        return first_existing(c);
    }
    if !cfg!(target_os = "macos") {
        return None;
    }
    // Nextpad++ is the native macOS port (Homebrew cask: nextpad++).
    first_existing([
        PathBuf::from("/Applications/Nextpad++.app"),
        home().join("Applications/Nextpad++.app"),
    ])
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenInTargets {
    pub csharp: bool,
    pub kiro: Option<String>,
    pub notepadpp: Option<String>,
    pub rider: Option<String>,
    pub visual_studio: Option<String>,
}

pub fn open_in_targets(dir: &str) -> OpenInTargets {
    let mut out = CsEntries {
        slns: vec![],
        projs: vec![],
    };
    collect_cs(Path::new(dir), 3, &mut out);
    let csharp = !out.slns.is_empty() || !out.projs.is_empty();
    let s = |p: Option<PathBuf>| p.map(|p| p.to_string_lossy().into_owned());
    OpenInTargets {
        csharp,
        kiro: s(find_kiro()),
        notepadpp: s(find_notepad_plus_plus()),
        rider: s(find_rider()),
        visual_studio: if csharp {
            s(find_visual_studio())
        } else {
            None
        },
    }
}

pub fn open_rider(target: &str, cwd: &str) -> Result<(), String> {
    let exe = find_rider()
        .ok_or("Rider not found — install it via JetBrains Toolbox or the standalone installer")?;
    run_cmd(
        exe,
        &[editor_open_target(target).as_os_str()],
        Path::new(cwd),
    )
}

pub fn open_visual_studio(dir: &str) -> Result<(), String> {
    let devenv = find_visual_studio().ok_or(
        "Visual Studio not found — install Visual Studio Community, Professional, or Enterprise",
    )?;
    run_cmd(
        devenv,
        &[csharp_open_target(dir).as_os_str()],
        Path::new(dir),
    )
}

pub fn open_kiro(target: &str, cwd: &str) -> Result<(), String> {
    if let Some(exe) = find_kiro() {
        return run_cmd(exe, &[os(target)], Path::new(cwd));
    }
    if cfg!(target_os = "macos") {
        return run_cmd("open", &[os("-a"), os("Kiro"), os(target)], Path::new(cwd));
    }
    Err("Kiro not found — install it from kiro.dev".into())
}

/// Resolves `file` inside `repo` and checks it is an existing file.
fn repo_file(repo: &str, file: &str) -> Result<PathBuf, String> {
    let path = Path::new(repo).join(file);
    match std::fs::metadata(&path) {
        Err(_) => Err(format!("File not found: {file}")),
        Ok(m) if !m.is_file() => Err(format!("Not a file: {file}")),
        Ok(_) => Ok(path),
    }
}

/// Opens one file in an external editor (`openFileInEditor`); `open_path` is the OS default handler for other platforms.
pub fn open_file_in_editor(
    target: &str,
    repo: &str,
    file: &str,
    open_path: impl Fn(&Path) -> Result<(), String>,
) -> Result<(), String> {
    let path = repo_file(repo, file)?;
    let p = path.to_string_lossy().into_owned();
    match target {
        "default" => {
            if cfg!(windows) {
                let notepad = env_path("SystemRoot")
                    .unwrap_or_else(|| PathBuf::from("C:\\Windows"))
                    .join("System32")
                    .join("notepad.exe");
                let exe = if notepad.exists() {
                    notepad
                } else {
                    PathBuf::from("notepad.exe")
                };
                run_cmd(exe, &[os(&p)], Path::new(repo))
            } else if cfg!(target_os = "macos") {
                run_cmd("open", &[os("-t"), os(&p)], Path::new(repo))
            } else {
                open_path(&path)
            }
        }
        "vscode" => open_vscode(&p, repo),
        "rider" => open_rider(&p, repo),
        "kiro" => open_kiro(&p, repo),
        "notepadpp" => {
            let app = find_notepad_plus_plus()
                .ok_or("Notepad++ not found — install it, or Nextpad++ on macOS")?;
            if cfg!(target_os = "macos") {
                run_cmd(
                    "open",
                    &[os("-a"), app.as_os_str(), os(&p)],
                    Path::new(repo),
                )
            } else {
                run_cmd(app, &[os(&p)], Path::new(repo))
            }
        }
        other => Err(format!("Unsupported editor: {other}")),
    }
}

/// The checked absolute path of a repo file for the OS default app (`openFileInBrowser`).
pub fn file_for_browser(repo: &str, file: &str) -> Result<PathBuf, String> {
    repo_file(repo, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csharp_detection_prefers_a_single_solution() {
        let dir = std::env::temp_dir().join(format!("git-cano-cs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src/App/bin")).unwrap();
        std::fs::write(dir.join("src/App/App.csproj"), "").unwrap();
        std::fs::write(dir.join("src/App/bin/Ignored.sln"), "").unwrap();
        let d = dir.to_str().unwrap();
        assert!(open_in_targets(d).csharp);
        assert_eq!(csharp_open_target(d), dir, "no solution → the folder");
        std::fs::write(dir.join("All.sln"), "").unwrap();
        assert_eq!(csharp_open_target(d), dir.join("All.sln"));
        std::fs::write(dir.join("Other.sln"), "").unwrap();
        assert_eq!(csharp_open_target(d), dir, "two solutions → the folder");
        assert_eq!(
            repo_file(d, "nope.txt").unwrap_err(),
            "File not found: nope.txt"
        );
        assert_eq!(repo_file(d, "src").unwrap_err(), "Not a file: src");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
