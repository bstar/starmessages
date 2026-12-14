//! Choosing files to send. STAR/FOLD reads the folders (`starfold list
//! --json`, its interface for application file selectors); this draws them in
//! a CORE modal and hands the chosen paths to the composer.

use anyhow::{ensure, Context, Result};
use serde::Deserialize;
use starcore::crossterm::event::{KeyCode, KeyEvent};
use starcore::ui::{Column, Heading, Item, Node, Size};
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Deserialize)]
pub struct Entry {
    pub path: Option<PathBuf>,
    pub name: String,
    pub is_dir: bool,
    pub bytes: u64,
    pub selectable: bool,
}

#[derive(Deserialize)]
struct Listing {
    schema: u32,
    directory: PathBuf,
    entries: Vec<Entry>,
    truncated: bool,
}

/// The STAR/FOLD binary, `STARMESSAGES_STARFOLD` to point at another.
fn starfold() -> std::ffi::OsString {
    std::env::var_os("STARMESSAGES_STARFOLD").unwrap_or_else(|| "starfold".into())
}

/// One folder, read by STAR/FOLD: folders first, then files, by name.
pub fn list(dir: &Path) -> Result<(PathBuf, Vec<Entry>)> {
    let dir = dir.canonicalize().with_context(|| format!("{}", dir.display()))?;
    ensure!(dir.is_dir(), "{} is not a folder", dir.display());
    let mut child = Command::new(starfold())
        .arg("list")
        .arg(&dir)
        .arg("--json")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Could not start STAR/FOLD (starfold), which lists folders for the file picker")?;
    let mut out = child.stdout.take().context("STAR/FOLD gave no output")?;
    let mut err = child.stderr.take().context("STAR/FOLD gave no errors stream")?;
    let reader = std::thread::spawn(move || {
        let mut b = vec![];
        out.by_ref().take(32 << 20).read_to_end(&mut b).map(|_| b)
    });
    let errors = std::thread::spawn(move || {
        let mut b = vec![];
        err.by_ref().take(64 << 10).read_to_end(&mut b).map(|_| b)
    });
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? {
            break s;
        }
        if start.elapsed() > Duration::from_secs(20) {
            let _ = child.kill();
            let _ = child.wait();
            anyhow::bail!("STAR/FOLD took too long to list {}", dir.display());
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    let output = reader.join().map_err(|_| anyhow::anyhow!("STAR/FOLD output was lost"))??;
    let errors = errors.join().map_err(|_| anyhow::anyhow!("STAR/FOLD errors were lost"))??;
    ensure!(status.success(), "{}", String::from_utf8_lossy(&errors).trim());
    parse(&dir, &output)
}

fn parse(dir: &Path, json: &[u8]) -> Result<(PathBuf, Vec<Entry>)> {
    let listing: Listing = serde_json::from_slice(json).context("STAR/FOLD's listing could not be read; update STAR/FOLD")?;
    ensure!(listing.schema == 1, "STAR/FOLD's listing is a newer kind; update STAR/MESSAGES");
    ensure!(listing.directory == dir, "STAR/FOLD listed a different folder");
    let mut entries: Vec<Entry> = listing
        .entries
        .into_iter()
        // Only children of this folder, by a name we can pass on.
        .filter(|e| e.path.as_deref().is_some_and(|p| p.parent() == Some(dir)))
        .collect();
    entries.sort_by(|a, b| b.is_dir.cmp(&a.is_dir).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    if listing.truncated {
        entries.push(Entry { path: None, name: "(more not shown)".into(), is_dir: false, bytes: 0, selectable: false });
    }
    Ok((listing.directory, entries))
}

pub struct Picker {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub marked: BTreeSet<PathBuf>,
    /// The row under the cursor, counting the enclosing-folder row first
    /// when there is one, and the first row shown.
    pub cursor: usize,
    pub top: usize,
    pub error: Option<String>,
    pub loading: bool,
    /// Where drawing put things, in the thread's logical pixels: the rows
    /// (x, y, w, row height, rows shown), Add, Cancel and the whole sheet.
    pub rows_at: [f32; 5],
    pub add_at: [f32; 4],
    pub cancel_at: [f32; 4],
    pub sheet_at: [f32; 4],
    rx: Option<mpsc::Receiver<Result<(PathBuf, Vec<Entry>), String>>>,
    /// Where a load came from, to put the cursor back on it going up.
    from: Option<PathBuf>,
}

/// What a key or click did.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Ignored,
    Handled,
    Close,
    Send(Vec<PathBuf>),
}

/// A row: the enclosing folder, or an entry by index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Row {
    Up,
    Entry(usize),
}

impl Picker {
    pub fn open(dir: PathBuf) -> Self {
        let mut p = Self::empty(dir.clone());
        p.load(dir);
        p
    }
    fn empty(dir: PathBuf) -> Self {
        Self {
            dir,
            entries: vec![],
            marked: BTreeSet::new(),
            cursor: 0,
            top: 0,
            error: None,
            loading: false,
            rows_at: [0.0; 5],
            add_at: [0.0; 4],
            cancel_at: [0.0; 4],
            sheet_at: [0.0; 4],
            rx: None,
            from: None,
        }
    }
    pub fn load(&mut self, dir: PathBuf) {
        let (tx, rx) = mpsc::channel();
        self.from = Some(self.dir.clone());
        self.loading = true;
        self.rx = Some(rx);
        std::thread::spawn(move || {
            tx.send(list(&dir).map_err(|e| format!("{e:#}"))).ok();
        });
    }
    /// A finished listing, if one came in.
    pub fn poll(&mut self) -> bool {
        let Some(Ok(result)) = self.rx.as_ref().map(|rx| rx.try_recv()) else {
            return false;
        };
        self.rx = None;
        self.loading = false;
        match result {
            Ok((dir, entries)) => {
                let from = self.from.take();
                self.dir = dir;
                self.entries = entries;
                self.error = None;
                self.top = 0;
                // Back on the folder we came up from, or on the first entry.
                let back = from.and_then(|f| self.entries.iter().position(|e| e.path.as_ref() == Some(&f)));
                let first = self.rows().iter().position(|r| *r == Row::Entry(back.unwrap_or(0))).unwrap_or(0);
                self.cursor = first;
            }
            Err(e) => self.error = Some(e),
        }
        true
    }
    pub fn rows(&self) -> Vec<Row> {
        let up = self.dir.parent().is_some().then_some(Row::Up);
        up.into_iter().chain((0..self.entries.len()).map(Row::Entry)).collect()
    }
    pub fn entry(&self, row: Row) -> Option<&Entry> {
        match row {
            Row::Up => None,
            Row::Entry(i) => self.entries.get(i),
        }
    }
    pub fn is_marked(&self, row: Row) -> bool {
        self.entry(row).and_then(|e| e.path.as_ref()).is_some_and(|p| self.marked.contains(p))
    }
    fn current(&self) -> Option<Row> {
        self.rows().get(self.cursor).copied()
    }
    pub fn up(&mut self) {
        if let Some(parent) = self.dir.parent() {
            let parent = parent.to_path_buf();
            self.load(parent);
        }
    }
    /// Enter or a click: open a folder, or choose a file. A file sends at
    /// once unless others are marked, when it joins them.
    pub fn activate(&mut self, row: Row) -> Outcome {
        let Some(entry) = self.entry(row).cloned() else {
            if row == Row::Up {
                self.up();
            }
            return Outcome::Handled;
        };
        let Some(path) = entry.path.clone().filter(|_| entry.selectable) else {
            return Outcome::Handled;
        };
        if entry.is_dir {
            self.load(path);
            Outcome::Handled
        } else if self.marked.is_empty() {
            Outcome::Send(vec![path])
        } else {
            self.toggle(row);
            Outcome::Handled
        }
    }
    /// Space: mark or unmark a file.
    pub fn toggle(&mut self, row: Row) {
        if let Some(path) = self.entry(row).filter(|e| !e.is_dir && e.selectable).and_then(|e| e.path.clone()) {
            if !self.marked.remove(&path) {
                self.marked.insert(path);
            }
        }
    }
    /// What Add sends: the marked files, or else the file under the cursor.
    pub fn chosen(&self) -> Vec<PathBuf> {
        if !self.marked.is_empty() {
            return self.marked.iter().cloned().collect();
        }
        self.current()
            .and_then(|r| self.entry(r))
            .filter(|e| !e.is_dir && e.selectable)
            .and_then(|e| e.path.clone())
            .into_iter()
            .collect()
    }
    fn add(&self) -> Outcome {
        let chosen = self.chosen();
        if chosen.is_empty() {
            Outcome::Handled
        } else {
            Outcome::Send(chosen)
        }
    }
    fn move_to(&mut self, cursor: isize) {
        let n = self.rows().len();
        self.cursor = cursor.clamp(0, n.saturating_sub(1) as isize) as usize;
        let shown = (self.rows_at[4] as usize).max(1);
        if self.cursor < self.top {
            self.top = self.cursor;
        } else if self.cursor >= self.top + shown {
            self.top = self.cursor + 1 - shown;
        }
    }
    pub fn scroll(&mut self, lines: i32) {
        let shown = (self.rows_at[4] as usize).max(1);
        let max = self.rows().len().saturating_sub(shown);
        self.top = (self.top as i64 + i64::from(lines)).clamp(0, max as i64) as usize;
    }
    /// Keys, in the graphical sheet (`all`) or only those the CORE modal
    /// leaves alone in cells.
    pub fn key(&mut self, key: KeyEvent, all: bool) -> Outcome {
        let page = (self.rows_at[4] as isize).max(1);
        let at = self.cursor as isize;
        match key.code {
            KeyCode::Char(' ') => {
                if let Some(r) = self.current() {
                    self.toggle(r);
                }
            }
            KeyCode::Backspace | KeyCode::Left => self.up(),
            _ if !all => return Outcome::Ignored,
            KeyCode::Up | KeyCode::Char('k') => self.move_to(at - 1),
            KeyCode::Down | KeyCode::Char('j') => self.move_to(at + 1),
            KeyCode::PageUp => self.move_to(at - page),
            KeyCode::PageDown => self.move_to(at + page),
            KeyCode::Home => self.move_to(0),
            KeyCode::End => self.move_to(isize::MAX / 2),
            KeyCode::Right => {
                if let Some(r) = self.current().filter(|&r| self.entry(r).is_some_and(|e| e.is_dir)) {
                    return self.activate(r);
                }
            }
            KeyCode::Enter => {
                return match self.current() {
                    Some(r) if !self.marked.is_empty() && self.entry(r).is_some_and(|e| !e.is_dir) => self.add(),
                    Some(r) => self.activate(r),
                    None => Outcome::Handled,
                };
            }
            KeyCode::Esc => return Outcome::Close,
            KeyCode::Tab | KeyCode::BackTab | KeyCode::F(_) => return Outcome::Ignored,
            _ => {}
        }
        Outcome::Handled
    }
    /// A press in the thread, in its logical pixels.
    pub fn click(&mut self, x: f32, y: f32) -> Outcome {
        let inside = |[rx, ry, rw, rh]: [f32; 4]| x >= rx && x < rx + rw && y >= ry && y < ry + rh;
        if inside(self.add_at) {
            return self.add();
        }
        if inside(self.cancel_at) || !inside(self.sheet_at) {
            return Outcome::Close;
        }
        let [lx, ly, lw, rh, shown] = self.rows_at;
        if x >= lx && x < lx + lw && y >= ly && y < ly + rh * shown && rh > 0.0 {
            let i = self.top + ((y - ly) / rh) as usize;
            if let Some(&row) = self.rows().get(i) {
                self.cursor = i;
                // A click on a file marks it; on a folder opens it.
                if self.entry(row).is_some_and(|e| !e.is_dir) {
                    self.toggle(row);
                    return Outcome::Handled;
                }
                return self.activate(row);
            }
        }
        Outcome::Handled
    }
    pub fn note(&self) -> String {
        if let Some(e) = &self.error {
            e.clone()
        } else if self.loading {
            "Reading…".into()
        } else if self.marked.is_empty() {
            "Click files to choose them · Enter sends the one selected".into()
        } else if self.marked.len() == 1 {
            "1 file chosen".into()
        } else {
            format!("{} files chosen", self.marked.len())
        }
    }
    pub fn place(&self) -> String {
        home_relative(&self.dir)
    }

    /// The same picker as a CORE modal, for terminal cells.
    pub fn view(&self) -> Node {
        let mut items = vec![];
        for (i, row) in self.rows().into_iter().enumerate() {
            let id = format!("r{i}");
            match self.entry(row) {
                None => items.push(Item { columns: vec!["↑  Enclosing folder".into(), String::new()], ..Item::new(id, "") }),
                Some(e) => {
                    let name = if e.is_dir { format!("{}/", e.name) } else { e.name.clone() };
                    let size = if e.is_dir { String::new() } else { crate::attach::size(e.bytes) };
                    items.push(Item { columns: vec![name, size], checked: self.is_marked(row), enabled: e.selectable, ..Item::new(id, "") });
                }
            }
        }
        Node::pane(
            "files",
            Heading::new("Add files"),
            Node::column(
                "files-content",
                vec![
                    Node::label("files-dir", self.place()).height(Size::fixed(1)),
                    Node::table_with_columns(
                        "files-table",
                        vec![Column::new("Name"), Column::new("Size").width(Size::fixed(10))],
                        items,
                        Some(format!("r{}", self.cursor).into()),
                    )
                    .height(Size::fill(1)),
                    Node::label("files-note", self.note()).height(Size::fixed(1)),
                    Node::row("files-buttons", vec![Node::button("files-add", "files-add"), Node::button("files-cancel", "files-cancel")])
                        .height(Size::fixed(1)),
                ],
            ),
        )
        .width(Size::fixed(72))
        .height(Size::fixed(24))
    }
    /// The CORE table's item id back to a row index.
    pub fn row_index(item: &str) -> Option<usize> {
        item.strip_prefix('r')?.parse().ok()
    }
    pub fn activate_index(&mut self, i: usize) -> Outcome {
        self.cursor = i;
        match self.rows().get(i).copied() {
            Some(r) => self.activate(r),
            None => Outcome::Handled,
        }
    }
    pub fn add_now(&self) -> Outcome {
        self.add()
    }
}

/// `~/Pictures` rather than the whole home path.
fn home_relative(dir: &Path) -> String {
    match std::env::var_os("HOME").map(PathBuf::from) {
        Some(home) if dir == home => "~".into(),
        Some(home) => match dir.strip_prefix(&home) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => dir.display().to_string(),
        },
        None => dir.display().to_string(),
    }
}

/// Where the picker opens first: Pictures if there is one, else home.
pub fn start_dir() -> PathBuf {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| "/".into());
    let pictures = home.join("Pictures");
    if pictures.is_dir() {
        pictures
    } else {
        home
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listings_sort_folders_first_and_drop_strays() {
        let dir = Path::new("/home/u/Pictures");
        let json = br#"{"schema":1,"directory":"/home/u/Pictures","truncated":false,"entries":[
            {"path":"/home/u/Pictures/b.png","name":"b.png","is_dir":false,"is_symlink":false,"bytes":5,"selectable":true},
            {"path":"/home/u/Pictures/Trips","name":"Trips","is_dir":true,"is_symlink":false,"bytes":0,"selectable":true},
            {"path":"/etc/passwd","name":"passwd","is_dir":false,"is_symlink":false,"bytes":1,"selectable":true},
            {"path":"/home/u/Pictures/A.jpg","name":"A.jpg","is_dir":false,"is_symlink":false,"bytes":5,"selectable":true}]}"#;
        let (d, entries) = parse(dir, json).unwrap();
        assert_eq!(d, dir);
        let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["Trips", "A.jpg", "b.png"]);
        assert!(parse(Path::new("/elsewhere"), json).is_err());
    }

    #[test]
    fn enter_sends_one_file_and_clicks_choose_several() {
        let mut p = Picker::empty("/p".into());
        let file = |n: &str| Entry { path: Some(PathBuf::from(format!("/p/{n}"))), name: n.into(), is_dir: false, bytes: 1, selectable: true };
        p.entries = vec![file("a"), file("b"), file("c")];
        // Row 0 is the enclosing folder.
        assert_eq!(p.rows()[0], Row::Up);
        p.cursor = 1;
        let key = |c| KeyEvent::new(c, starcore::crossterm::event::KeyModifiers::NONE);
        assert_eq!(p.key(key(KeyCode::Enter), true), Outcome::Send(vec![PathBuf::from("/p/a")]));
        // Clicks mark files; Add sends what is marked.
        p.rows_at = [0.0, 100.0, 300.0, 30.0, 4.0];
        p.sheet_at = [0.0, 0.0, 400.0, 400.0];
        p.add_at = [300.0, 350.0, 60.0, 30.0];
        assert_eq!(p.click(10.0, 135.0), Outcome::Handled);
        assert_eq!(p.click(10.0, 195.0), Outcome::Handled);
        assert_eq!(p.click(310.0, 360.0), Outcome::Send(vec![PathBuf::from("/p/a"), PathBuf::from("/p/c")]));
        assert_eq!(p.click(500.0, 10.0), Outcome::Close);
        assert_eq!(p.key(key(KeyCode::Down), true), Outcome::Handled);
        assert_eq!(p.cursor, 3);
        assert_eq!(p.key(key(KeyCode::Down), false), Outcome::Ignored);
    }
}
