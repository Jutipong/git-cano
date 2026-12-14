//! Clone folder-name helpers — a port of `src/shared/clone.ts` (the renderer keeps using the TS copy for its preview).

const INVALID: &[char] = &['<', '>', ':', '"', '/', '|', '?', '*'];

pub fn extract_repo_folder_name(url: &str) -> String {
    let mut text = url.trim();
    if let Some(cut) = text.find(['?', '#']) {
        text = &text[..cut];
    }
    let text = text.trim_end_matches(['/', '\\']);
    if text.is_empty() {
        return String::new();
    }
    let start = text.rfind(['/', '\\']).map(|i| i + 1).unwrap_or(0);
    let mut segment = &text[start..];
    if let Some(colon) = segment.rfind(':') {
        segment = &segment[colon + 1..];
    }
    let segment = segment.trim_end_matches(['/', '\\']).trim();
    if segment.is_empty() || segment == "." || segment == ".." {
        return String::new();
    }
    match segment.len().checked_sub(4) {
        Some(at) if segment.is_char_boundary(at) && segment[at..].eq_ignore_ascii_case(".git") => {
            segment[..at].to_string()
        }
        _ => segment.to_string(),
    }
}

pub fn sanitize(name: &str) -> String {
    name.trim().trim_end_matches(['/', '\\']).to_string()
}

pub fn folder_error(name: &str) -> String {
    let clean = sanitize(name);
    if clean.is_empty() {
        return "Folder name is required".into();
    }
    if clean == "." || clean == ".." {
        return "Folder name is reserved".into();
    }
    if clean.contains(['/', '\\']) {
        return "Folder name must be a single folder (no slashes)".into();
    }
    if clean.contains(INVALID) || clean.chars().any(|c| (c as u32) < 0x20) {
        return "Folder name contains an invalid character (< > : \" / \\ | ? *)".into();
    }
    if clean.ends_with(['.', ' ']) {
        return "Folder name must not end with a dot or space".into();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_names_from_urls() {
        assert_eq!(
            extract_repo_folder_name("https://github.com/a/repo.git"),
            "repo"
        );
        assert_eq!(
            extract_repo_folder_name("git@github.com:a/Repo.GIT"),
            "Repo"
        );
        assert_eq!(extract_repo_folder_name("git@github.com:repo.git"), "repo");
        assert_eq!(extract_repo_folder_name("https://x/y/z/?a=1#b"), "z");
        assert_eq!(extract_repo_folder_name("C:\\work\\proj"), "proj");
        assert_eq!(extract_repo_folder_name("  "), "");
    }

    #[test]
    fn folder_validation() {
        assert_eq!(folder_error("ok-name"), "");
        assert_eq!(folder_error(""), "Folder name is required");
        assert_eq!(folder_error(".."), "Folder name is reserved");
        assert_eq!(
            folder_error("a/b"),
            "Folder name must be a single folder (no slashes)"
        );
        assert!(folder_error("a:b").starts_with("Folder name contains"));
        assert_eq!(
            folder_error("name."),
            "Folder name must not end with a dot or space"
        );
    }
}
