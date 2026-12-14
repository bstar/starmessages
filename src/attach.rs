//! Files to send: dropped onto the window, pasted from the clipboard, or
//! pasted as paths. The terminal does the reading, so both work over SSH.
use std::any::Any;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Largest file sent; Messages itself refuses far larger ones.
pub const MAX_BYTES: u64 = 100 * 1024 * 1024;

/// One file waiting in the composer. `hold` keeps a received or pasted copy
/// alive until the send has uploaded it.
#[derive(Clone)]
pub struct Outgoing {
    pub path: PathBuf,
    pub name: String,
    pub bytes: u64,
    #[allow(dead_code)]
    hold: Option<Arc<dyn Any + Send + Sync>>,
}

impl std::fmt::Debug for Outgoing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Outgoing").field("name", &self.name).field("bytes", &self.bytes).finish()
    }
}

impl Outgoing {
    /// A file on this computer, checked to be a readable, sendable file.
    pub fn open(path: &Path, hold: Option<Arc<dyn Any + Send + Sync>>) -> Result<Self, String> {
        let name = safe_name(path);
        let meta = std::fs::metadata(path).map_err(|_| format!("{name}: not found"))?;
        if meta.is_dir() {
            return Err(format!("{name}: folders cannot be sent"));
        }
        if !meta.is_file() {
            return Err(format!("{name}: not a file"));
        }
        if meta.len() > MAX_BYTES {
            return Err(format!("{name}: larger than 100 MB"));
        }
        std::fs::File::open(path).map_err(|_| format!("{name}: cannot be read"))?;
        Ok(Self { path: path.to_path_buf(), name, bytes: meta.len(), hold })
    }
}

/// A private folder for pasted pictures, removed when the last file in it is
/// sent or discarded.
struct Stage(PathBuf);

impl Drop for Stage {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).ok();
    }
}

/// Save pasted bytes as a file to send.
pub fn stage(bytes: &[u8], name: &str) -> Result<Outgoing, String> {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("starmessages-{}-{n}", std::process::id()));
    let made = std::fs::create_dir(&dir).and_then(|_| {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
    });
    made.map_err(|e| format!("Could not keep the pasted file: {e}"))?;
    let stage = Stage(dir.clone());
    let path = dir.join(name);
    std::fs::write(&path, bytes).map_err(|e| format!("Could not keep the pasted file: {e}"))?;
    Outgoing::open(&path, Some(Arc::new(stage)))
}

/// A file name that is safe to recreate on the Mac.
pub fn safe_name(path: &Path) -> String {
    let raw = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let name: String = raw
        .chars()
        .map(|c| if c == '/' || c == ':' || c.is_control() { '_' } else { c })
        .collect();
    let name = name.trim_start_matches('.').trim();
    if name.is_empty() { "file".into() } else { name.into() }
}

/// The best picture type the clipboard offers.
pub fn best_image(types: &[String]) -> Option<&str> {
    ["image/png", "image/jpeg", "image/gif", "image/heic", "image/webp"]
        .into_iter()
        .find(|t| types.iter().any(|o| o == t))
        .or_else(|| types.iter().map(String::as_str).find(|t| t.starts_with("image/")))
}

/// The Wayland clipboard read with wl-paste: files and the best picture
/// when `files`, and plain text, each as (MIME type, bytes).
pub fn wl_clipboard(files: bool) -> Result<Vec<(String, Vec<u8>)>, String> {
    let run = |args: &[&str]| -> Result<Vec<u8>, String> {
        let out = std::process::Command::new("wl-paste")
            .args(args)
            .stdin(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .output()
            .map_err(|_| "Pasting with ctrl+v needs wl-paste (wl-clipboard); ctrl+shift+v works without it".to_string())?;
        Ok(if out.status.success() { out.stdout } else { vec![] })
    };
    let listed = String::from_utf8_lossy(&run(&["--list-types"])?).into_owned();
    let types: Vec<String> = listed.lines().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned).collect();
    let mut want = vec![];
    if files {
        if types.iter().any(|t| t == "text/uri-list") {
            want.push("text/uri-list");
        }
        want.extend(best_image(&types));
    }
    want.extend(text_type(&types));
    if want.is_empty() {
        return Err("Nothing on the clipboard can be pasted here".into());
    }
    let mut items = vec![];
    for t in want {
        let data = run(&["--no-newline", "--type", t])?;
        if data.len() > 64 * 1024 * 1024 {
            return Err("The clipboard holds more than 64 MiB".into());
        }
        items.push((t.to_string(), data));
    }
    Ok(items)
}

/// The file extension for a picture type.
pub fn image_extension(mime: &str) -> &str {
    match mime {
        "image/jpeg" => "jpg",
        "image/svg+xml" => "svg",
        other => other.strip_prefix("image/").filter(|e| e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or("png"),
    }
}

/// The clipboard's plain text type, if any.
pub fn text_type(types: &[String]) -> Option<&str> {
    ["text/plain;charset=utf-8", "text/plain", "UTF8_STRING", "STRING", "TEXT"]
        .into_iter()
        .find(|t| types.iter().any(|o| o == t))
        .or_else(|| types.iter().map(String::as_str).find(|t| t.starts_with("text/plain")))
}

/// Local paths named by a `text/uri-list`, or by pasted text that is nothing
/// but `file://` URIs or absolute paths of existing files. None when the text
/// is anything else, so it is pasted as text.
pub fn paths_in(text: &str) -> Option<Vec<PathBuf>> {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    if lines.is_empty() {
        return None;
    }
    let mut paths = Vec::new();
    for line in lines {
        let path = if let Some(rest) = line.strip_prefix("file://") {
            let local = rest.find('/').map(|i| &rest[i..])?;
            // Only this machine's files: an empty host or localhost.
            let host = &rest[..rest.len() - local.len()];
            if !(host.is_empty() || host == "localhost") {
                return None;
            }
            PathBuf::from(decode(local)?)
        } else if line.starts_with('/') {
            PathBuf::from(line)
        } else {
            return None;
        };
        if !path.is_file() {
            return None;
        }
        paths.push(path);
    }
    Some(paths)
}

fn decode(raw: &str) -> Option<std::ffi::OsString> {
    use std::os::unix::ffi::OsStringExt;
    let raw = raw.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = std::str::from_utf8(raw.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(raw[i]);
            i += 1;
        }
    }
    Some(std::ffi::OsString::from_vec(out))
}

/// "2.4 MB", for chips.
pub fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
        b if b >= 1024 => format!("{} KB", b.div_ceil(1024)),
        b => format!("{b} B"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_paths_attach_only_when_every_line_is_a_file() {
        let dir = std::env::temp_dir().join(format!("starmessages-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a b.png");
        std::fs::write(&file, b"x").unwrap();
        let uri = format!("file://{}", file.display().to_string().replace(' ', "%20"));
        assert_eq!(paths_in(&uri), Some(vec![file.clone()]));
        assert_eq!(paths_in(&file.display().to_string()), Some(vec![file.clone()]));
        assert_eq!(paths_in("hello"), None);
        assert_eq!(paths_in(&format!("{}\nhello", file.display())), None);
        assert_eq!(paths_in("file://elsewhere/tmp/x"), None);
        assert_eq!(paths_in("/no/such/file"), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn staged_files_go_away_with_the_last_copy() {
        let out = stage(b"\x89PNG", "Pasted image.png").unwrap();
        let path = out.path.clone();
        assert_eq!(out.bytes, 4);
        let copy = out.clone();
        drop(out);
        assert!(path.exists());
        drop(copy);
        assert!(!path.exists());
    }

    #[test]
    fn names_and_types() {
        assert_eq!(safe_name(Path::new("/x/.hidden:a")), "hidden_a");
        assert_eq!(safe_name(Path::new("/")), "file");
        let types: Vec<String> = ["text/plain", "image/jpeg", "image/png"].map(String::from).into();
        assert_eq!(best_image(&types), Some("image/png"));
        assert_eq!(text_type(&types), Some("text/plain"));
        assert_eq!(image_extension("image/jpeg"), "jpg");
    }
}
