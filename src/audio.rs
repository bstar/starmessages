//! Audio attachments play in their bubble through mpv, with no window: the
//! app drives it over mpv's JSON IPC socket and draws the controls itself.
//! (CORE's media player shows video and needs a video stream.)
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc::{channel, Receiver};
use std::time::{Duration, Instant};

enum Event {
    Ready(UnixStream),
    Pos(f64),
    Duration(f64),
    Paused(bool),
    Ended,
}

pub struct Player {
    /// The attachment playing.
    pub id: i64,
    pub paused: bool,
    /// Seconds played and in all; 0 until mpv says.
    pub pos: f64,
    pub duration: f64,
    /// It played to the end, or mpv went away.
    pub ended: bool,
    child: Child,
    socket: PathBuf,
    out: Option<UnixStream>,
    events: Receiver<Event>,
    /// Commands sent before the socket was up.
    queued: Vec<String>,
}

impl Player {
    pub fn start(id: i64, file: &Path) -> Result<Self, String> {
        let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
        let socket = dir.join(format!("starmessages-{}-{id}.mpv", std::process::id()));
        std::fs::remove_file(&socket).ok();
        let child = crate::worker::helper("mpv")
            .args(["--no-video", "--no-terminal", "--idle=no", "--keep-open=no"])
            .arg(format!("--input-ipc-server={}", socket.display()))
            .arg("--")
            .arg(file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("mpv: {e}"))?;
        let (tx, events) = channel();
        let path = socket.clone();
        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(5);
            let stream = loop {
                match UnixStream::connect(&path) {
                    Ok(s) => break s,
                    Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
                    Err(_) => {
                        tx.send(Event::Ended).ok();
                        return;
                    }
                }
            };
            let Ok(mut write) = stream.try_clone() else {
                tx.send(Event::Ended).ok();
                return;
            };
            for (n, prop) in ["time-pos", "duration", "pause"].iter().enumerate() {
                let line = serde_json::json!({ "command": ["observe_property", n + 1, prop] });
                writeln!(write, "{line}").ok();
            }
            if tx.send(Event::Ready(write)).is_err() {
                return;
            }
            for line in BufReader::new(stream).lines() {
                let Ok(line) = line else {
                    break;
                };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&line) else {
                    continue;
                };
                let event = match (v["event"].as_str(), v["name"].as_str()) {
                    (Some("property-change"), Some("time-pos")) => v["data"].as_f64().map(Event::Pos),
                    (Some("property-change"), Some("duration")) => v["data"].as_f64().map(Event::Duration),
                    (Some("property-change"), Some("pause")) => v["data"].as_bool().map(Event::Paused),
                    (Some("end-file"), _) => Some(Event::Ended),
                    _ => None,
                };
                if let Some(e) = event {
                    if tx.send(e).is_err() {
                        return;
                    }
                }
            }
            tx.send(Event::Ended).ok();
        });
        Ok(Self { id, paused: false, pos: 0.0, duration: 0.0, ended: false, child, socket, out: None, events, queued: vec![] })
    }

    fn command(&mut self, args: serde_json::Value) {
        let line = serde_json::json!({ "command": args }).to_string();
        match &mut self.out {
            Some(out) => {
                if writeln!(out, "{line}").is_err() {
                    self.ended = true;
                }
            }
            None => self.queued.push(line),
        }
    }
    pub fn toggle(&mut self) {
        self.paused = !self.paused;
        self.command(serde_json::json!(["set_property", "pause", self.paused]));
    }
    /// Jump to a fraction of the way through.
    pub fn seek(&mut self, fraction: f64) {
        let percent = (fraction * 100.0).clamp(0.0, 100.0);
        if self.duration > 0.0 {
            self.pos = self.duration * percent / 100.0;
        }
        self.command(serde_json::json!(["seek", percent, "absolute-percent"]));
    }
    /// Take mpv's news. True when something shown changed.
    pub fn poll(&mut self) -> bool {
        let mut changed = false;
        while let Ok(e) = self.events.try_recv() {
            match e {
                Event::Ready(mut out) => {
                    for line in self.queued.drain(..) {
                        writeln!(out, "{line}").ok();
                    }
                    self.out = Some(out);
                }
                // Whole seconds are all that show.
                Event::Pos(p) => {
                    changed |= p.floor() != self.pos.floor();
                    self.pos = p;
                }
                Event::Duration(d) => {
                    self.duration = d;
                    changed = true;
                }
                Event::Paused(p) => {
                    changed |= p != self.paused;
                    self.paused = p;
                }
                Event::Ended => {
                    self.ended = true;
                    changed = true;
                }
            }
        }
        changed
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.child.kill().ok();
        self.child.wait().ok();
        std::fs::remove_file(&self.socket).ok();
    }
}

/// `1:05`, or `1:02:05` past an hour.
pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn times_read_as_a_clock() {
        assert_eq!(super::clock(0.4), "0:00");
        assert_eq!(super::clock(65.9), "1:05");
        assert_eq!(super::clock(3725.0), "1:02:05");
    }

    /// Plays a short tone through mpv, silently, where mpv and ffmpeg exist.
    #[test]
    fn mpv_plays_pauses_and_ends() {
        use std::time::{Duration, Instant};
        let dir = std::env::temp_dir().join(format!("starmessages-audio-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("tone.wav");
        // Two seconds of a 440 Hz tone, 8 kHz mono 16-bit.
        let samples: Vec<u8> = (0..16_000u32)
            .flat_map(|i| (((f64::from(i) * 440.0 * std::f64::consts::TAU / 8000.0).sin() * 8000.0) as i16).to_le_bytes())
            .collect();
        let mut wav = b"RIFF".to_vec();
        wav.extend((36 + samples.len() as u32).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1u16, 1].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend([8000u32, 16_000].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend([2u16, 16].iter().flat_map(|v| v.to_le_bytes()));
        wav.extend(b"data");
        wav.extend((samples.len() as u32).to_le_bytes());
        wav.extend(samples);
        std::fs::write(&file, wav).unwrap();
        if crate::worker::helper("mpv").arg("--version").output().is_err() {
            eprintln!("skipped: needs mpv");
            return;
        }
        std::fs::write(dir.join("mpv.conf"), "ao=null\n").unwrap();
        std::env::set_var("MPV_HOME", &dir);
        let mut p = super::Player::start(7, &file).unwrap();
        let wait = |p: &mut super::Player, done: &dyn Fn(&super::Player) -> bool| {
            let deadline = Instant::now() + Duration::from_secs(10);
            while !done(p) && Instant::now() < deadline {
                p.poll();
                std::thread::sleep(Duration::from_millis(20));
            }
            done(p)
        };
        assert!(wait(&mut p, &|p| (p.duration - 2.0).abs() < 0.1), "duration {}", p.duration);
        p.toggle();
        assert!(wait(&mut p, &|p| p.paused), "never paused");
        p.toggle();
        assert!(wait(&mut p, &|p| !p.paused), "never went on");
        assert!(wait(&mut p, &|p| p.ended), "never ended");
        drop(p);
        std::fs::remove_dir_all(&dir).ok();
    }
}
