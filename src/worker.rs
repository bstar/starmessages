//! A background thread owns the Mac connection. The interface sends it
//! requests and drains its updates on every tick; nothing blocks drawing.
use crate::mac::{Remote, Target};
use crate::model::{ChatRow, Contacts, RawMessage};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use starcore::image::RgbaImage;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

pub const STEPS: [&str; 6] = [
    "SSH session",
    "Open chat.db",
    "Load contacts",
    "Install Mac agent",
    "Allow reactions",
    "Start live updates",
];
/// Without the agent's change stream, look this often.
const POLL: Duration = Duration::from_millis(1500);
/// With it, a slow safety net in case an event is ever missed.
const SAFETY: Duration = Duration::from_secs(60);
const THREAD_LIMIT: usize = 400;

pub enum Request {
    Open(String, Vec<i64>),
    Send {
        local: u64,
        target: Target,
        text: String,
        /// Files to send first, kept alive until they are uploaded.
        files: Vec<crate::attach::Outgoing>,
    },
    Refresh,
    /// The agent saw chat.db change.
    Changed,
    /// The agent's stream started (true) or ended (false).
    Watching(bool),
    /// Add, change or take back my reaction to a message.
    React {
        target: Target,
        guid: String,
        /// The message's text, to find its bubble in Messages.
        text: String,
        react: crate::model::React,
        remove: bool,
    },
}

pub enum Update {
    Step {
        index: usize,
        done: bool,
        detail: String,
    },
    Contacts(Contacts),
    /// Contact photos, each with the handles of its card.
    Photos(Vec<(Vec<String>, Arc<starcore::image::RgbaImage>)>),
    Chats(Vec<ChatRow>),
    /// The conversations pinned in Messages (see `Mac::pins`).
    Pins(Vec<String>),
    Thread(String, Vec<RawMessage>),
    Sent {
        local: u64,
        error: Option<String>,
    },
    Synced,
    Failed(String),
    /// A reaction went through, or why not.
    Reacted {
        guid: String,
        error: Option<String>,
    },
    /// A decoded attachment preview, or why it is unavailable.
    Image(i64, Result<Arc<RgbaImage>, String>),
    /// A large version for the viewer, already PNG-encoded for the frontend.
    Full(i64, Result<Full, String>),
    /// A video's original file, downloaded for playing in the viewer.
    Video(i64, Result<PathBuf, String>),
    /// An audio attachment's original, ready to play.
    Audio(i64, Result<PathBuf, String>),
    /// One line for the status bar.
    Note(String),
    /// Whether reactions can drive Messages on the Mac.
    Access(crate::mac::Access),
}

pub struct Full {
    pub png: Arc<String>,
    pub size: (u32, u32),
}

/// Attachment work: previews queue on one thread, the viewer's large
/// pictures and video playback on another so neither waits on the other.
#[derive(Clone)]
pub enum Media {
    Preview { id: i64, video: bool },
    Full { id: i64, video: bool },
    /// Fetch the original file and open it in mpv.
    Play { id: i64, video: bool },
    /// Fetch a video's original file to play it in the viewer.
    Video { id: i64 },
    /// Contact photos from the address book.
    Photos,
    /// A link's video (YouTube and the like), fetched here with yt-dlp to
    /// play in the viewer, where `id` is its preview picture.
    LinkVideo { id: i64, url: String },
    /// Open a link's video in mpv, which streams it through yt-dlp.
    PlayLink { url: String },
    /// Fetch an audio attachment's original to play it in its bubble.
    Audio { id: i64 },
    /// Put a picture on this desktop's clipboard (Wayland).
    CopyImage { id: i64 },
    /// Copy the original file into ~/Downloads under its name.
    Save { id: i64, name: String },
}

pub struct Channels {
    pub requests: Sender<Request>,
    pub previews: Sender<Media>,
    pub media: Sender<Media>,
    pub updates: Receiver<Update>,
}

/// Longest side fetched from the Mac; previews are drawn far smaller.
const IMAGE_MAX: u32 = 720;

/// Longest side of the viewer's picture.
const FULL_MAX: u32 = 2048;

pub fn spawn(host: Option<String>) -> Channels {
    let (req_tx, req_rx) = channel();
    let req_loop = req_tx.clone();
    let (up_tx, up_rx) = channel();
    let (img_tx, img_rx) = channel();
    let (media_tx, media_rx) = channel();
    for (name, rx) in [("starmessages-images", img_rx), ("starmessages-media", media_rx)] {
        let tx = up_tx.clone();
        let host = host.clone();
        std::thread::Builder::new()
            .name(name.into())
            .spawn(move || media_loop(host, rx, tx))
            .expect("spawn media worker");
    }
    std::thread::Builder::new()
        .name("starmessages-mac".into())
        .spawn(move || match host {
            Some(host) => run(Remote::new(&host), req_rx, req_loop, up_tx),
            None => crate::demo::run(req_rx, up_tx),
        })
        .expect("spawn worker");
    Channels {
        requests: req_tx,
        previews: img_tx,
        media: media_tx,
        updates: up_rx,
    }
}

/// Fetches attachments one at a time on their own SSH channel so a slow
/// photo never delays the message poll. JPEGs are kept in the user's cache.
fn media_loop(host: Option<String>, rx: Receiver<Media>, tx: Sender<Update>) {
    let remote = host.as_deref().map(Remote::new);
    let dir = host.as_deref().and_then(cache_dir);
    while let Ok(job) = rx.recv() {
        let update = match job {
            Media::Preview { id, video } => Update::Image(
                id,
                match &remote {
                    None => Ok(Arc::new(crate::demo::photo(id))),
                    Some(remote) => fetch(remote, dir.as_ref(), id, IMAGE_MAX, video).map(Arc::new),
                },
            ),
            Media::Full { id, video } => {
                let image = match &remote {
                    None => Ok(crate::demo::photo(id)),
                    Some(remote) => fetch(remote, dir.as_ref(), id, FULL_MAX, video),
                };
                Update::Full(id, image.and_then(|i| full(&i)))
            }
            Media::Photos => Update::Photos(match &remote {
                None => crate::demo::faces(),
                Some(remote) => remote
                    .contact_photos()
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|(handles, jpeg)| {
                        Some((handles, Arc::new(face_square(&starcore::image::load_from_memory(&jpeg).ok()?))))
                    })
                    .collect(),
            }),
            Media::Video { id } => Update::Video(
                id,
                match (&remote, &dir) {
                    (Some(remote), Some(dir)) => video_file(remote, dir, id, &tx),
                    _ => Err("the demo has no videos to play".into()),
                },
            ),
            Media::Audio { id } => Update::Audio(
                id,
                match (&remote, &dir) {
                    (Some(remote), Some(dir)) => original(remote, dir, id, "audio"),
                    _ => Err("the demo has no audio to play".into()),
                },
            ),
            Media::LinkVideo { id, url } => Update::Video(
                id,
                match &dir {
                    Some(dir) => link_video(dir, id, &url, &tx),
                    None => Err("the demo has no videos to play".into()),
                },
            ),
            Media::PlayLink { url } => Update::Note(match mpv(std::path::Path::new(&url), true) {
                Ok(()) => String::new(),
                Err(e) => format!("Could not open it: {e}"),
            }),
            Media::CopyImage { id } => Update::Note(match copy_image(remote.as_ref(), dir.as_ref(), id) {
                Ok(()) => "Image copied".into(),
                Err(e) => format!("Could not copy it: {e}"),
            }),
            Media::Save { id, name } => Update::Note(match save(remote.as_ref(), id, &name) {
                Ok(path) => format!("Saved to {}", path.display()),
                Err(e) => format!("Could not save it: {e}"),
            }),
            Media::Play { id, video } => Update::Note(match play(remote.as_ref(), dir.as_ref(), id, video, &tx) {
                Ok(()) => String::new(),
                Err(e) => format!("Could not open it: {e}"),
            }),
        };
        if tx.send(update).is_err() {
            return;
        }
    }
}
fn fetch(remote: &Remote, dir: Option<&PathBuf>, id: i64, max: u32, video: bool) -> Result<RgbaImage, String> {
    let name = if max == IMAGE_MAX { format!("{id}.jpg") } else { format!("{id}-{max}.jpg") };
    let path = dir.map(|d| d.join(name));
    let cached = path.as_ref().and_then(|p| std::fs::read(p).ok());
    let bytes = match cached {
        Some(bytes) => bytes,
        None => {
            let bytes = remote.image(id, max, video).map_err(|e| format!("{e:#}"))?;
            if let Some(p) = &path {
                std::fs::write(p, &bytes).ok();
            }
            bytes
        }
    };
    starcore::image::load_from_memory(&bytes)
        .map(|i| i.to_rgba8())
        .map_err(|e| e.to_string())
}
/// PNG for a scene image, shrunk until it fits comfortably in a frame.
fn full(image: &RgbaImage) -> Result<Full, String> {
    use starcore::image::imageops::{resize, FilterType};
    let mut img = image.clone();
    loop {
        let (_, png) = starcore::terminal_graphics::assets::encode_skin(&img).map_err(|e| e.to_string())?;
        if png.len() <= 9_000_000 || img.width() < 400 {
            return Ok(Full {
                png: Arc::new(png),
                size: img.dimensions(),
            });
        }
        let (w, h) = (img.width() * 3 / 4, img.height() * 3 / 4);
        img = resize(&img, w, h, FilterType::Triangle);
    }
}
/// Copy the original to the cache and hand it to mpv, detached.
fn play(remote: Option<&Remote>, dir: Option<&PathBuf>, id: i64, video: bool, tx: &Sender<Update>) -> Result<(), String> {
    let (Some(remote), Some(dir)) = (remote, dir) else {
        return Err("the demo has no files to play".into());
    };
    let path = if video {
        video_file(remote, dir, id, tx)?
    } else {
        let path = dir.join(format!("{id}-{FULL_MAX}.jpg"));
        if !path.exists() {
            fetch(remote, Some(dir), id, FULL_MAX, false)?;
        }
        path
    };
    mpv(&path, video)
}
/// Hand a file or URL to mpv, detached.
fn mpv(path: &std::path::Path, video: bool) -> Result<(), String> {
    let mut cmd = helper("mpv");
    cmd.args(["--force-window=immediate", "--keep-open=yes", "--really-quiet"]);
    if !video {
        cmd.arg("--image-display-duration=inf");
    }
    cmd.arg("--")
        .arg(path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    let mut child = cmd.spawn().map_err(|e| format!("mpv: {e}"))?;
    // Reap it in the background so it never lingers as a zombie.
    std::thread::spawn(move || child.wait().ok());
    Ok(())
}
/// The large JPEG, handed to wl-copy, which stays behind to serve it.
fn copy_image(remote: Option<&Remote>, dir: Option<&PathBuf>, id: i64) -> Result<(), String> {
    use std::io::Write;
    let bytes = match (remote, dir) {
        (Some(remote), Some(dir)) => {
            let path = dir.join(format!("{id}-{FULL_MAX}.jpg"));
            if !path.exists() {
                fetch(remote, Some(dir), id, FULL_MAX, false)?;
            }
            std::fs::read(&path).map_err(|e| e.to_string())?
        }
        _ => {
            let mut out = std::io::Cursor::new(vec![]);
            starcore::image::DynamicImage::ImageRgba8(crate::demo::photo(id))
                .to_rgb8()
                .write_to(&mut out, starcore::image::ImageFormat::Jpeg)
                .map_err(|e| e.to_string())?;
            out.into_inner()
        }
    };
    let mut child = helper("wl-copy")
        .args(["--type", "image/jpeg"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("wl-copy: {e}"))?;
    child.stdin.take().ok_or("wl-copy has no input")?.write_all(&bytes).map_err(|e| e.to_string())?;
    let status = child.wait().map_err(|e| e.to_string())?;
    status.success().then_some(()).ok_or_else(|| "wl-copy failed".into())
}
/// The original, written to ~/Downloads without replacing anything there.
fn save(remote: Option<&Remote>, id: i64, name: &str) -> Result<PathBuf, String> {
    let remote = remote.ok_or("the demo has no files to save")?;
    let home = std::env::var_os("HOME").map(PathBuf::from).ok_or("no home folder")?;
    let dir = std::env::var_os("XDG_DOWNLOAD_DIR").map(PathBuf::from).unwrap_or_else(|| home.join("Downloads"));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let bytes = remote.raw(id).map_err(|e| format!("{e:#}"))?;
    let path = free_name(&dir, name);
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}
/// `name` in `dir`, or `stem 2.ext`, `stem 3.ext`… when it is taken. Only
/// the last part of `name` counts, so it cannot point elsewhere.
fn free_name(dir: &std::path::Path, name: &str) -> PathBuf {
    let base = std::path::Path::new(name).file_name().and_then(|n| n.to_str()).filter(|n| !n.starts_with('.'));
    let base = base.unwrap_or("attachment");
    let (stem, ext) = match base.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (base, String::new()),
    };
    let mut path = dir.join(base);
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{stem} {n}{ext}"));
        n += 1;
    }
    path
}
/// A link's video, downloaded once into the cache by yt-dlp: MP4 at most
/// 720p, which the viewer decodes.
fn link_video(dir: &std::path::Path, id: i64, url: &str, tx: &Sender<Update>) -> Result<PathBuf, String> {
    let path = dir.join(format!("{id}.link.mp4"));
    if path.exists() {
        return Ok(path);
    }
    tx.send(Update::Note("Downloading video…".into())).ok();
    let part = dir.join(format!("{id}.link.part.mp4"));
    let out = helper("yt-dlp")
        .args(["--no-playlist", "--quiet", "--no-warnings", "--no-progress", "--force-overwrites"])
        .args(["-f", "bv*[height<=720][vcodec^=avc1]+ba[ext=m4a]/b[height<=720][ext=mp4]/bv*[height<=720]+ba/b"])
        .args(["--merge-output-format", "mp4", "-o"])
        .arg(&part)
        .arg("--")
        .arg(url)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| format!("yt-dlp: {e}"))?;
    if !out.status.success() || !part.exists() {
        std::fs::remove_file(&part).ok();
        let why = String::from_utf8_lossy(&out.stderr);
        let why = why.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("yt-dlp could not fetch it");
        return Err(why.trim_start_matches("ERROR: ").to_string());
    }
    std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    Ok(path)
}
/// A desktop program such as mpv, run without the library path a Nix shell
/// may have set for this app: a system mpv or ffmpeg loading those older
/// libraries refuses to start.
pub fn helper(program: &str) -> std::process::Command {
    let mut cmd = std::process::Command::new(program);
    cmd.env_remove("LD_LIBRARY_PATH");
    cmd
}
/// An attachment's original file, copied once into the cache as `{id}.{kind}`.
fn original(remote: &Remote, dir: &std::path::Path, id: i64, kind: &str) -> Result<PathBuf, String> {
    let path = dir.join(format!("{id}.{kind}"));
    if !path.exists() {
        let bytes = remote.raw(id).map_err(|e| format!("{e:#}"))?;
        let part = dir.join(format!("{id}.{kind}.part"));
        std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    }
    Ok(path)
}
/// A video's original file, copied once into the cache.
fn video_file(remote: &Remote, dir: &std::path::Path, id: i64, tx: &Sender<Update>) -> Result<PathBuf, String> {
    let path = dir.join(format!("{id}.video"));
    if !path.exists() {
        tx.send(Update::Note("Downloading video…".into())).ok();
        let bytes = remote.raw(id).map_err(|e| format!("{e:#}"))?;
        let part = dir.join(format!("{id}.video.part"));
        std::fs::write(&part, &bytes).map_err(|e| e.to_string())?;
        std::fs::rename(&part, &path).map_err(|e| e.to_string())?;
    }
    Ok(path)
}
/// `$XDG_CACHE_HOME/starmessages/attachments/<host>`, private to the user.
fn cache_dir(host: &str) -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))?;
    let safe: String = host
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '.' { c } else { '_' })
        .collect();
    let dir = base.join("starmessages").join("attachments").join(safe);
    std::fs::create_dir_all(&dir).ok()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let root = base.join("starmessages");
        std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700)).ok();
    }
    Some(dir)
}

/// Follow the agent's change stream, reconnecting after a drop, until the
/// worker goes away.
fn stream(host: String, agent: String, requests: Sender<Request>) {
    use std::io::BufRead;
    let remote = Remote::new(&host);
    loop {
        if let Ok(mut child) = remote.watch(&agent) {
            if requests.send(Request::Watching(true)).is_err() {
                child.kill().ok();
                return;
            }
            let out = child.stdout.take().expect("piped stdout");
            for line in std::io::BufReader::new(out).lines() {
                let Ok(line) = line else { break };
                if line.starts_with("change") && requests.send(Request::Changed).is_err() {
                    child.kill().ok();
                    return;
                }
            }
            child.kill().ok();
            child.wait().ok();
        }
        if requests.send(Request::Watching(false)).is_err() {
            return;
        }
        std::thread::sleep(Duration::from_secs(5));
    }
}

fn run(remote: Remote, rx: Receiver<Request>, requests: Sender<Request>, tx: Sender<Update>) {
    let step = |index: usize, done: bool, detail: String| {
        tx.send(Update::Step {
            index,
            done,
            detail,
        })
        .ok();
    };
    // Connect, retrying until it works so a sleeping Mac is not fatal.
    loop {
        step(0, false, remote.host().to_string());
        match remote.hello() {
            Ok(name) => {
                step(0, true, name);
                break;
            }
            Err(e) => {
                tx.send(Update::Failed(format!("ssh {}: {e:#}", remote.host())))
                    .ok();
                std::thread::sleep(Duration::from_secs(5));
            }
        }
    }
    step(1, false, String::new());
    match remote.message_count() {
        Ok(n) => step(1, true, format!("{} messages", group_digits(n))),
        Err(e) => {
            tx.send(Update::Failed(format!("chat.db: {e:#}"))).ok();
            return;
        }
    }
    step(2, false, String::new());
    match remote.contacts() {
        Ok(c) => {
            step(2, true, format!("{} people", group_digits(c.len() as i64)));
            tx.send(Update::Contacts(c)).ok();
        }
        Err(e) => {
            // Conversations still work with raw numbers.
            step(2, true, "unavailable".into());
            tx.send(Update::Failed(format!("contacts: {e:#}"))).ok();
        }
    }
    // The agent pushes changes and keeps the Mac awake on power. Without it
    // everything still works by polling.
    step(3, false, String::new());
    let agent = match remote.install_agent() {
        Ok(path) => {
            step(3, true, "installed".into());
            Some(path)
        }
        Err(e) => {
            step(3, true, "unavailable: polling".into());
            tx.send(Update::Failed(format!("Mac agent: {e:#}"))).ok();
            None
        }
    };
    // Reactions drive the Messages window, which needs Accessibility. The
    // rest works without it, so a refusal only turns reactions off.
    step(4, false, String::new());
    match remote.accessibility() {
        Ok(access) => {
            let detail = if access == crate::mac::Access::Allowed { "allowed" } else { "off: see status bar" };
            step(4, true, detail.into());
            tx.send(Update::Access(access)).ok();
        }
        Err(e) => {
            step(4, true, "unchecked".into());
            tx.send(Update::Failed(format!("accessibility: {e:#}"))).ok();
        }
    }
    step(5, false, String::new());
    let mut open: Option<(String, Vec<i64>)> = None;
    let mut token = String::new();
    let refresh = |remote: &Remote, open: &Option<(String, Vec<i64>)>, token: &mut String| {
        match remote.change_token() {
            Ok(t) if t == *token => {
                tx.send(Update::Synced).ok();
                return;
            }
            Ok(t) => *token = t,
            Err(e) => {
                tx.send(Update::Failed(format!("{e:#}"))).ok();
                return;
            }
        }
        if let Ok(pins) = remote.pins() {
            tx.send(Update::Pins(pins)).ok();
        }
        match remote.chats() {
            Ok(rows) => {
                tx.send(Update::Chats(rows)).ok();
            }
            Err(e) => {
                token.clear();
                tx.send(Update::Failed(format!("{e:#}"))).ok();
                return;
            }
        }
        if let Some((key, ids)) = open {
            if let Ok(rows) = remote.thread(ids, THREAD_LIMIT) {
                tx.send(Update::Thread(key.clone(), rows)).ok();
            }
        }
        tx.send(Update::Synced).ok();
    };
    refresh(&remote, &open, &mut token);
    let mut watching = false;
    if let Some(agent) = agent {
        let host = remote.host().to_string();
        std::thread::Builder::new()
            .name("starmessages-watch".into())
            .spawn(move || stream(host, agent, requests))
            .ok();
    } else {
        drop(requests);
    }
    step(5, true, "polling every 1.5 s".into());
    let mut next = Instant::now() + POLL;
    loop {
        let wait = next.saturating_duration_since(Instant::now());
        match rx.recv_timeout(wait) {
            Ok(Request::Open(key, ids)) => {
                match remote.thread(&ids, THREAD_LIMIT) {
                    Ok(rows) => {
                        tx.send(Update::Thread(key.clone(), rows)).ok();
                    }
                    Err(e) => {
                        tx.send(Update::Failed(format!("{e:#}"))).ok();
                    }
                }
                open = Some((key, ids));
            }
            Ok(Request::Send {
                local,
                target,
                text,
                files,
            }) => {
                let error = remote.send(&target, &text, &files).err().map(|e| format!("{e:#}"));
                match &error {
                    None => tracing::info!(local, "message sent"),
                    Some(e) => tracing::warn!(local, error = %e, "send failed"),
                }
                tx.send(Update::Sent { local, error }).ok();
                // Messages writes the row a moment after osascript returns.
                std::thread::sleep(Duration::from_millis(400));
                refresh(&remote, &open, &mut token);
                next = Instant::now() + if watching { SAFETY } else { POLL };
            }
            Ok(Request::React { target, guid, text, react, remove }) => {
                let error = remote.react(&target, &text, &react, remove).err().map(|e| format!("{e:#}"));
                if let Some(e) = &error {
                    tracing::warn!(error = %e, "reaction failed");
                }
                tx.send(Update::Reacted { guid, error }).ok();
                std::thread::sleep(Duration::from_millis(400));
                refresh(&remote, &open, &mut token);
                next = Instant::now() + if watching { SAFETY } else { POLL };
            }
            Ok(Request::Changed) => {
                refresh(&remote, &open, &mut token);
                next = Instant::now() + SAFETY;
            }
            Ok(Request::Watching(on)) => {
                if on != watching {
                    watching = on;
                    let mode = if on { "pushed by the Mac agent" } else { "polling every 1.5 s" };
                    tx.send(Update::Step { index: 5, done: true, detail: mode.into() }).ok();
                }
                // Catch anything that changed while the stream was down.
                refresh(&remote, &open, &mut token);
                next = Instant::now() + if watching { SAFETY } else { POLL };
            }
            Ok(Request::Refresh) => {
                token.clear();
                refresh(&remote, &open, &mut token);
                next = Instant::now() + if watching { SAFETY } else { POLL };
            }
            Err(RecvTimeoutError::Timeout) => {
                refresh(&remote, &open, &mut token);
                next = Instant::now() + if watching { SAFETY } else { POLL };
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

pub fn group_digits(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    if n < 0 {
        format!("-{out}")
    } else {
        out
    }
}

/// A contact photo cut to a centred square no larger than 192 pixels, so a
/// full-size picture from the address book does not stay in memory.
fn face_square(img: &starcore::image::DynamicImage) -> starcore::image::RgbaImage {
    let side = img.width().min(img.height()).max(1);
    let square = img.crop_imm((img.width() - side) / 2, (img.height() - side) / 2, side, side);
    square.resize_exact(side.min(192), side.min(192), starcore::image::imageops::FilterType::Triangle).to_rgba8()
}
