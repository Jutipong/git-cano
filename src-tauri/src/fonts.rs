//! User-installed fonts for the renderer. WKWebView (macOS) only exposes the fonts that ship with the OS, so a terminal or UI font
//! installed into `~/Library/Fonts` — which Electron's Chromium renders fine — reads as missing. This indexes the installed font files
//! by family name; the renderer (`utils/nativeFonts.ts`) counts those families as installed and loads their faces with `FontFace`.
//! Other platforms' webviews see every installed font, so there the index stays empty.

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceInfo {
    /// Index into the font index — what [`font_file`] takes back.
    id: usize,
    /// CSS `font-weight` descriptor: one weight, or `min max` for a variable font.
    weight: String,
    style: &'static str,
}

/// Installed family names (both the legacy `nameID 1` and the typographic `nameID 16` names, as CoreText resolves either).
#[tauri::command]
pub async fn font_families() -> Vec<String> {
    imp::families()
}

/// The regular/bold faces of one family (case-insensitive), at most a handful — empty when it is not a user-installed font.
#[tauri::command]
pub async fn font_faces(family: String) -> Vec<FaceInfo> {
    let faces = imp::faces(&family);
    log::debug!(target: "app", "font faces for {family:?}: {}", faces.len());
    faces
}

/// The raw bytes of one face from [`font_faces`]. The renderer may receive them as a JSON number array and turns them into a buffer.
#[tauri::command]
pub async fn font_file(id: usize) -> Result<tauri::ipc::Response, String> {
    imp::file(id).map(tauri::ipc::Response::new)
}

#[cfg(target_os = "macos")]
mod imp {
    use std::path::{Path, PathBuf};
    use std::sync::OnceLock;

    use super::FaceInfo;

    struct Face {
        path: PathBuf,
        families: Vec<String>,
        weight: u16,
        /// `wght` axis range of a variable font.
        weight_range: Option<(f32, f32)>,
        italic: bool,
    }

    /// Built once per run: a font installed while the app is open shows up after a restart.
    fn index() -> &'static [Face] {
        static INDEX: OnceLock<Vec<Face>> = OnceLock::new();
        INDEX.get_or_init(|| {
            let mut faces = Vec::new();
            let home = std::env::var_os("HOME").map(PathBuf::from).filter(|h| !h.as_os_str().is_empty());
            for dir in home
                .map(|h| h.join("Library/Fonts"))
                .into_iter()
                .chain([PathBuf::from("/Library/Fonts")])
            {
                scan(&dir, 0, &mut faces);
            }
            log::debug!(target: "app", "font index: {} user-installed faces", faces.len());
            faces
        })
    }

    fn scan(dir: &Path, depth: u8, faces: &mut Vec<Face>) {
        let Ok(entries) = std::fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                if depth < 3 {
                    scan(&path, depth + 1, faces);
                }
                continue;
            }
            // Collections (.ttc/.otc) hold several faces in one file, and `FontFace` cannot pick one out of it.
            let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
            if !matches!(ext.as_deref(), Some("ttf" | "otf")) {
                continue;
            }
            if let Some(face) = std::fs::read(&path).ok().and_then(|data| parse(path.clone(), &data)) {
                faces.push(face);
            }
        }
    }

    fn parse(path: PathBuf, data: &[u8]) -> Option<Face> {
        let face = ttf_parser::Face::parse(data, 0).ok()?;
        let mut families: Vec<String> = Vec::new();
        for name in face.names() {
            if matches!(name.name_id, ttf_parser::name_id::FAMILY | ttf_parser::name_id::TYPOGRAPHIC_FAMILY)
                && let Some(text) = name.to_string()
                && !families.iter().any(|f| f.eq_ignore_ascii_case(&text))
            {
                families.push(text);
            }
        }
        if families.is_empty() {
            return None;
        }
        let weight_range = face
            .variation_axes()
            .into_iter()
            .find(|axis| axis.tag == ttf_parser::Tag::from_bytes(b"wght"))
            .map(|axis| (axis.min_value, axis.max_value));
        Some(Face {
            path,
            families,
            weight: face.weight().to_number(),
            weight_range,
            italic: face.is_italic(),
        })
    }

    pub fn families() -> Vec<String> {
        let mut names: Vec<String> = index().iter().flat_map(|f| f.families.iter().cloned()).collect();
        names.sort_unstable_by_key(|n| n.to_lowercase());
        names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        names
    }

    pub fn faces(family: &str) -> Vec<FaceInfo> {
        let family = family.trim();
        let matching: Vec<(usize, &Face)> = index()
            .iter()
            .enumerate()
            .filter(|(_, f)| f.families.iter().any(|n| n.eq_ignore_ascii_case(family)))
            .collect();
        // The terminal and the UI only paint regular and bold (each maybe italic); a variable face covers every weight. Loading a whole
        // family of static weights would pull megabytes nobody renders.
        let wanted = |f: &Face| f.weight_range.is_some() || matches!(f.weight, 400 | 700);
        let mut picked: Vec<&(usize, &Face)> = matching.iter().filter(|(_, f)| wanted(f)).collect();
        if picked.is_empty() {
            // A family whose regular is named otherwise (Book = 450, Medium = 500 …): the upright face closest to 400.
            picked.extend(
                matching
                    .iter()
                    .filter(|(_, f)| !f.italic)
                    .min_by_key(|(_, f)| f.weight.abs_diff(400)),
            );
        }
        picked
            .into_iter()
            .take(8)
            .map(|(id, f)| FaceInfo {
                id: *id,
                weight: match f.weight_range {
                    Some((min, max)) => format!("{} {}", min.round(), max.round()),
                    None => f.weight.to_string(),
                },
                style: if f.italic { "italic" } else { "normal" },
            })
            .collect()
    }

    pub fn file(id: usize) -> Result<Vec<u8>, String> {
        let face = index().get(id).ok_or("unknown font face")?;
        std::fs::read(&face.path).map_err(|e| format!("{}: {e}", face.path.display()))
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use super::FaceInfo;

    pub fn families() -> Vec<String> {
        Vec::new()
    }

    pub fn faces(_family: &str) -> Vec<FaceInfo> {
        Vec::new()
    }

    pub fn file(_id: usize) -> Result<Vec<u8>, String> {
        Err("user fonts are read by the webview itself on this platform".into())
    }
}
