//! Credentials for network git operations — the mirror of `src/main/auth.ts`: `auth.json` (GitHub token + selected SSH key),
//! `~/.ssh` key management, key/token checks, the cached GitHub profile and `authGitEnv()`.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const GITHUB_API_USER: &str = "https://api.github.com/user";
pub const GITHUB_TOKEN_URL: &str =
    "https://github.com/settings/tokens/new?scopes=repo&description=Open%20Git";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthConfig {
    #[serde(default)]
    pub github_token: String,
    #[serde(default)]
    pub ssh_key_path: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SshKeyInfo {
    pub name: String,
    pub public_key_path: String,
    pub private_key_path: String,
    pub public_key: String,
    pub fingerprint: String,
    pub active: bool,
}

#[derive(Debug, Serialize)]
pub struct CheckResult {
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubUser {
    pub login: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub email: String,
    #[serde(default)]
    pub avatar_url: String,
    #[serde(default)]
    pub html_url: String,
    #[serde(default)]
    pub bio: String,
    #[serde(default)]
    pub public_repos: u64,
    #[serde(default)]
    pub followers: u64,
}

fn data_file(data_dir: &Path, name: &str) -> PathBuf {
    data_dir.join(name)
}

pub fn get_config(data_dir: &Path) -> AuthConfig {
    std::fs::read_to_string(data_file(data_dir, "auth.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

pub fn save_config(data_dir: &Path, cfg: AuthConfig) -> Result<AuthConfig, String> {
    let clean = AuthConfig {
        github_token: cfg.github_token.trim().to_string(),
        ssh_key_path: cfg.ssh_key_path,
    };
    let file = data_file(data_dir, "auth.json");
    std::fs::write(
        &file,
        serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
    }
    if clean.github_token.is_empty() {
        clear_github_profile(data_dir);
    }
    log::info!(
        target: "auth",
        "config saved (sshKeyPath={}, token={})",
        if clean.ssh_key_path.is_empty() { "none" } else { "set" },
        if clean.github_token.is_empty() { "none" } else { "set" }
    );
    Ok(clean)
}

pub fn ssh_dir() -> PathBuf {
    dirs_home().join(".ssh")
}

fn dirs_home() -> PathBuf {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn no_window(cmd: &mut std::process::Command) -> &mut std::process::Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

fn fingerprint_of(public_key: &Path) -> String {
    let out = no_window(
        std::process::Command::new("ssh-keygen")
            .arg("-lf")
            .arg(public_key),
    )
    .output();
    let Ok(out) = out else { return String::new() };
    let text = String::from_utf8_lossy(&out.stdout);
    let first = text.lines().next().unwrap_or("").trim();
    first.split_whitespace().nth(1).unwrap_or(first).to_string()
}

pub fn list_ssh_keys(data_dir: &Path) -> Vec<SshKeyInfo> {
    let Ok(entries) = std::fs::read_dir(ssh_dir()) else {
        return Vec::new();
    };
    let active = get_config(data_dir).ssh_key_path;
    let mut names: Vec<String> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".pub"))
        .collect();
    names.sort();
    names
        .into_iter()
        .filter_map(|name| {
            let public_key_path = ssh_dir().join(&name);
            let private_key_path = public_key_path.with_extension("");
            if !private_key_path.exists() {
                return None;
            }
            let public_key = std::fs::read_to_string(&public_key_path)
                .ok()?
                .trim()
                .to_string();
            let private = private_key_path.to_string_lossy().into_owned();
            Some(SshKeyInfo {
                fingerprint: fingerprint_of(&public_key_path),
                active: active == private,
                name,
                public_key_path: public_key_path.to_string_lossy().into_owned(),
                private_key_path: private,
                public_key,
            })
        })
        .collect()
}

/// Removes a key pair — only inside `~/.ssh`; clears the selection when the active key goes.
pub fn delete_ssh_key(data_dir: &Path, private_key_path: &str) -> Result<Vec<SshKeyInfo>, String> {
    let dir = ssh_dir();
    let resolved = std::path::absolute(private_key_path.trim()).map_err(|e| e.to_string())?;
    if !resolved.starts_with(&dir) || resolved == dir {
        return Err("Only keys inside ~/.ssh can be deleted".into());
    }
    let resolved_str = resolved.to_string_lossy();
    let private = PathBuf::from(resolved_str.strip_suffix(".pub").unwrap_or(&resolved_str));
    let public = PathBuf::from(format!("{}.pub", private.display()));
    if !private.exists() && !public.exists() {
        return Err(format!(
            "Key \"{}\" not found",
            private
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default()
        ));
    }
    let _ = std::fs::remove_file(&private);
    let _ = std::fs::remove_file(&public);
    let cfg = get_config(data_dir);
    if !cfg.ssh_key_path.is_empty()
        && std::path::absolute(&cfg.ssh_key_path).ok().as_deref() == Some(private.as_path())
    {
        save_config(
            data_dir,
            AuthConfig {
                ssh_key_path: String::new(),
                ..cfg
            },
        )?;
    }
    Ok(list_ssh_keys(data_dir))
}

pub fn generate_ssh_key(
    name: &str,
    comment: &str,
    passphrase: Option<&str>,
) -> Result<SshKeyInfo, String> {
    let clean = name.trim();
    if clean.is_empty() {
        return Err("Enter a key file name".into());
    }
    let valid = clean
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphanumeric())
        && clean
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if !valid {
        return Err("Invalid key file name".into());
    }
    let dir = ssh_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let private = dir.join(clean);
    if private.exists() {
        return Err(format!("Key \"{clean}\" already exists in ~/.ssh"));
    }
    let comment = if comment.trim().is_empty() {
        "git-cano"
    } else {
        comment.trim()
    };
    let out = no_window(
        std::process::Command::new("ssh-keygen")
            .args(["-t", "ed25519", "-f"])
            .arg(&private)
            .args(["-C", comment, "-N", passphrase.unwrap_or("")]),
    )
    .output()
    .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    let public = PathBuf::from(format!("{}.pub", private.display()));
    Ok(SshKeyInfo {
        name: format!("{clean}.pub"),
        public_key_path: public.to_string_lossy().into_owned(),
        private_key_path: private.to_string_lossy().into_owned(),
        public_key: std::fs::read_to_string(&public)
            .unwrap_or_default()
            .trim()
            .to_string(),
        fingerprint: fingerprint_of(&public),
        active: false,
    })
}

pub async fn test_ssh_key(private_key_path: &str, host: &str) -> CheckResult {
    let key = private_key_path.trim().to_string();
    if key.is_empty() || !Path::new(&key).exists() {
        return CheckResult {
            ok: false,
            message: "Select a key first (private key not found)".into(),
        };
    }
    let target = format!("git@{host}");
    let mut cmd = tokio::process::Command::new("ssh");
    cmd.args([
        "-T",
        &target,
        "-i",
        &key,
        "-o",
        "IdentitiesOnly=yes",
        "-o",
        "StrictHostKeyChecking=accept-new",
        "-o",
        "BatchMode=yes",
    ])
    .kill_on_drop(true);
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    let out = match tokio::time::timeout(std::time::Duration::from_secs(20), cmd.output()).await {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            return CheckResult {
                ok: false,
                message: e.to_string(),
            };
        }
        Err(_) => {
            return CheckResult {
                ok: false,
                message: "ssh timed out".into(),
            };
        }
    };
    // `ssh -T git@host` exits 1 even on success (no shell access) — the greeting is what matters.
    let text = String::from_utf8_lossy(&out.stderr).trim().to_string();
    if let Some(user) = text.split("Hi ").nth(1).and_then(|r| r.split('!').next()) {
        return CheckResult {
            ok: true,
            message: format!("Authenticated as {user} ({target})"),
        };
    }
    if out.status.success() {
        return CheckResult {
            ok: true,
            message: if text.is_empty() {
                format!("Connected to {target}")
            } else {
                text
            },
        };
    }
    let code = out.status.code().unwrap_or(1);
    CheckResult {
        ok: false,
        message: if text.is_empty() {
            format!("ssh exited with code {code}")
        } else {
            text
        },
    }
}

pub fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            T[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            T[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn sniff_mime(buf: &[u8]) -> &'static str {
    match buf {
        [0xff, 0xd8, ..] => "image/jpeg",
        [0x89, 0x50, ..] => "image/png",
        _ if buf.len() >= 12 && &buf[..4] == b"RIFF" && &buf[8..12] == b"WEBP" => "image/webp",
        _ => "image/png",
    }
}

fn clear_github_profile(data_dir: &Path) {
    let _ = std::fs::remove_file(data_file(data_dir, "github-profile.json"));
    let _ = std::fs::remove_file(data_file(data_dir, "github-avatar.bin"));
}

/// `GET https://api.github.com/user` with the token; persists the profile + avatar on success.
pub async fn verify_github_token(data_dir: &Path, token: &str) -> Result<GithubUser, String> {
    let clean = token.trim().to_string();
    if clean.is_empty() {
        return Err("Enter a token first".into());
    }
    let user = tokio::task::spawn_blocking(move || -> Result<GithubUser, String> {
        let mut res = ureq::get(GITHUB_API_USER)
            .header("authorization", &format!("Bearer {clean}"))
            .header("user-agent", "git-cano")
            .header("accept", "application/vnd.github+json")
            .call()
            .map_err(|e| match e {
                ureq::Error::StatusCode(401) => "Invalid token (401 Unauthorized)".to_string(),
                ureq::Error::StatusCode(code) => format!("GitHub request failed (HTTP {code})"),
                other => other.to_string(),
            })?;
        let user: GithubUser = res
            .body_mut()
            .read_json()
            .map_err(|_| "Unexpected response from GitHub".to_string())?;
        if user.login.is_empty() {
            return Err("Unexpected response from GitHub".into());
        }
        Ok(user)
    })
    .await
    .map_err(|e| e.to_string())??;
    if let Ok(text) = serde_json::to_string_pretty(&user) {
        let _ = std::fs::write(data_file(data_dir, "github-profile.json"), text);
    }
    if !user.avatar_url.is_empty() {
        let (url, target) = (
            user.avatar_url.clone(),
            data_file(data_dir, "github-avatar.bin"),
        );
        tokio::task::spawn_blocking(move || {
            if let Ok(mut res) = ureq::get(&url).header("user-agent", "git-cano").call()
                && let Ok(buf) = res
                    .body_mut()
                    .with_config()
                    .limit(10 * 1024 * 1024)
                    .read_to_vec()
                && !buf.is_empty()
            {
                let _ = std::fs::write(target, buf);
            }
        });
    }
    Ok(user)
}

/// Cached profile for the stored token — no network (`githubStatus`). The avatar comes back as a data URL when downloaded.
pub fn github_status(data_dir: &Path) -> Option<GithubUser> {
    if get_config(data_dir).github_token.trim().is_empty() {
        return None;
    }
    let mut user: GithubUser = std::fs::read_to_string(data_file(data_dir, "github-profile.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())?;
    if user.login.is_empty() {
        return None;
    }
    if let Ok(buf) = std::fs::read(data_file(data_dir, "github-avatar.bin")) {
        user.avatar_url = format!("data:{};base64,{}", sniff_mime(&buf), base64(&buf));
    }
    Some(user)
}

pub async fn refresh_github_profile(data_dir: &Path) -> Option<GithubUser> {
    let token = get_config(data_dir).github_token;
    if token.trim().is_empty() {
        return None;
    }
    verify_github_token(data_dir, &token).await.ok()
}

/// Env for network commands only: the selected SSH key via `GIT_SSH_COMMAND`, the GitHub token as an extraheader (`authGitEnv`).
pub fn auth_git_env(data_dir: &Path) -> Vec<(String, String)> {
    let cfg = get_config(data_dir);
    let mut env = Vec::new();
    if !cfg.ssh_key_path.is_empty() && Path::new(&cfg.ssh_key_path).exists() {
        env.push((
            "GIT_SSH_COMMAND".into(),
            format!(
                "ssh -i \"{}\" -o IdentitiesOnly=yes -o StrictHostKeyChecking=accept-new",
                cfg.ssh_key_path
            ),
        ));
    }
    let token = cfg.github_token.trim();
    if !token.is_empty() {
        env.push(("GIT_CONFIG_COUNT".into(), "1".into()));
        env.push((
            "GIT_CONFIG_KEY_0".into(),
            "http.https://github.com/.extraheader".into(),
        ));
        env.push((
            "GIT_CONFIG_VALUE_0".into(),
            format!(
                "Authorization: Basic {}",
                base64(format!("x-access-token:{token}").as_bytes())
            ),
        ));
    }
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_matches_rfc4648_vectors() {
        for (input, expected) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64(input.as_bytes()), expected);
        }
    }

    #[test]
    fn mime_sniffing() {
        assert_eq!(sniff_mime(&[0xff, 0xd8, 0]), "image/jpeg");
        assert_eq!(sniff_mime(b"RIFF\0\0\0\0WEBPxx"), "image/webp");
        assert_eq!(sniff_mime(&[1, 2]), "image/png");
    }
}
