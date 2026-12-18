//! The Mac side: one multiplexed SSH connection carries read-only sqlite3
//! queries against chat.db and AddressBook, and osascript sends through the
//! Messages app. Nothing is written to the Mac's databases.
use crate::model::{self, Attachment, ChatRow, Contacts, RawMessage};
use anyhow::{bail, Context, Result};
use serde_json::Value;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const CHAT_DB: &str = "$HOME/Library/Messages/chat.db";

pub struct Remote {
    host: String,
    control: PathBuf,
}

impl Remote {
    pub fn new(host: &str) -> Self {
        let dir = std::env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self {
            host: host.to_string(),
            control: dir.join("starmessages-ssh-%C"),
        }
    }
    pub fn host(&self) -> &str {
        &self.host
    }

    /// Run a POSIX sh script on the Mac. The script travels on stdin so the
    /// remote login shell (fish, zsh, ...) never parses it.
    pub fn sh(&self, script: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.sh_bytes(script)?).into_owned())
    }
    fn ssh(&self) -> Command {
        self.ssh_run("/bin/sh -s")
    }
    /// ssh running one remote command (the login shell reads it, so keep it
    /// to quoting both sh and fish agree on).
    fn ssh_run(&self, remote: &str) -> Command {
        let mut cmd = Command::new("ssh");
        cmd.args([
                "-o",
                "BatchMode=yes",
                "-o",
                "ControlMaster=auto",
                "-o",
                &format!("ControlPath={}", self.control.display()),
                "-o",
                "ControlPersist=300",
                "-o",
                "ConnectTimeout=10",
                "-o",
                "ServerAliveInterval=15",
                "-o",
                "ServerAliveCountMax=3",
                &self.host,
                remote,
            ]);
        cmd
    }
    pub fn sh_bytes(&self, script: &str) -> Result<Vec<u8>> {
        let mut child = self
            .ssh()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .context("Could not run ssh")?;
        child
            .stdin
            .take()
            .context("ssh stdin")?
            .write_all(script.as_bytes())?;
        let out = child.wait_with_output()?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("connection failed");
            bail!("{}", line.trim());
        }
        Ok(out.stdout)
    }

    fn query(&self, sql: &str) -> Result<Vec<Value>> {
        let script = format!(
            "exec /usr/bin/sqlite3 -json -readonly \"{CHAT_DB}\" <<'__STAR_SQL__'\n{sql}\n__STAR_SQL__\n"
        );
        let out = self.sh(&script)?;
        if out.trim().is_empty() {
            return Ok(vec![]);
        }
        let value: Value = serde_json::from_str(out.trim()).context("sqlite3 output")?;
        Ok(value.as_array().cloned().unwrap_or_default())
    }

    pub fn hello(&self) -> Result<String> {
        Ok(self.sh("/bin/hostname -s")?.trim().to_string())
    }

    /// Whether this SSH login may drive the Messages window (Accessibility),
    /// which reactions need. Asking also makes macOS list the login in
    /// System Settings › Privacy & Security › Accessibility, ready to allow.
    pub fn accessibility(&self) -> Result<Access> {
        let out = self.sh("/usr/bin/osascript -e 'with timeout of 20 seconds' -e 'tell application \"System Events\" to tell process \"Messages\" to count windows' -e 'end timeout' 2>&1; echo \"status=$?\"")?;
        Ok(if out.contains("status=0") {
            Access::Allowed
        } else if out.contains("-25211") || out.contains("assistive") {
            Access::Denied
        } else if out.contains("-1743") || out.contains("Not authorized") {
            Access::NoAutomation
        } else if out.contains("-1712") {
            Access::Waiting
        } else {
            Access::Unknown(out.lines().next().unwrap_or("").to_string())
        })
    }

    /// Whether the keep-awake job is loaded and holding its assertion, as a
    /// short status line.
    pub fn awake_status(&self) -> Result<String> {
        let out = self.sh(
            r#"U=$(id -u)
if launchctl print "gui/$U/com.starmessages.awake" >/dev/null 2>&1; then echo loaded; else echo unloaded; fi
if pmset -g assertions | grep -q "STAR/MESSAGES keeps"; then echo holding; else echo released; fi
pmset -g batt | head -1 | sed "s/.*'\(.*\)'.*/\1/"
"#,
        )?;
        Ok(out.split_whitespace().collect::<Vec<_>>().join(", "))
    }

    /// Compile the agent on the Mac if this version is not there yet, and
    /// keep its launchd job that holds the Mac awake on power. Returns the
    /// agent's path on the Mac.
    pub fn install_agent(&self) -> Result<String> {
        let source = include_str!("agent.swift");
        let version = format!("{:016x}", fnv(source.as_bytes()));
        let script = format!(
            r#"set -e
D="$HOME/Library/Application Support/starmessages"
A="$D/agent-{version}"
mkdir -p "$D"
if [ ! -x "$A" ]; then
  xcrun --find swiftc >/dev/null 2>&1 || {{ echo 'needs a Swift compiler: run xcode-select --install on the Mac' >&2; exit 4; }}
  T=$(mktemp -d)
  printf %s '{b64}' | /usr/bin/base64 -D > "$T/agent.swift"
  if ! xcrun swiftc -O -o "$T/agent" "$T/agent.swift" > "$T/log" 2>&1; then
    tail -3 "$T/log" >&2; rm -rf "$T"; exit 4
  fi
  mv "$T/agent" "$A"
  rm -rf "$T"
fi
for f in "$D"/agent-*; do [ "$f" = "$A" ] || rm -f "$f"; done
L="$HOME/Library/LaunchAgents"
P="$L/com.starmessages.awake.plist"
mkdir -p "$L"
cat > "$P.new" <<__STAR_PLIST__
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>com.starmessages.awake</string>
  <key>ProgramArguments</key><array><string>$A</string><string>awake</string></array>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>ProcessType</key><string>Background</string>
  <key>StandardOutPath</key><string>$D/awake.log</string>
  <key>StandardErrorPath</key><string>$D/awake.log</string>
</dict>
</plist>
__STAR_PLIST__
U=$(id -u)
if cmp -s "$P.new" "$P"; then
  rm -f "$P.new"
  launchctl print "gui/$U/com.starmessages.awake" >/dev/null 2>&1 || launchctl bootstrap "gui/$U" "$P"
else
  mv "$P.new" "$P"
  launchctl bootout "gui/$U/com.starmessages.awake" >/dev/null 2>&1 || true
  launchctl bootstrap "gui/$U" "$P"
fi
printf '%s
' "$A"
"#,
            b64 = base64(source.as_bytes()),
        );
        let out = self.sh(&script)?;
        out.lines()
            .last()
            .map(str::to_string)
            .filter(|p| p.contains("/agent-"))
            .context("agent install printed no path")
    }

    /// Start the agent's change stream over its own SSH session. It prints a
    /// line whenever chat.db changes, and "alive" every 20 s; it stops when
    /// the returned child's stdin closes.
    pub fn watch(&self, agent: &str) -> Result<std::process::Child> {
        let mut child = self
            .ssh()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("Could not run ssh")?;
        let quoted = agent.replace('\'', "'\\''");
        child
            .stdin
            .as_mut()
            .context("ssh stdin")?
            .write_all(format!("exec '{quoted}' watch\n").as_bytes())?;
        Ok(child)
    }

    pub fn message_count(&self) -> Result<i64> {
        let rows = self.query("SELECT COUNT(*) AS n FROM message;")?;
        Ok(rows.first().map(|r| int(r, "n")).unwrap_or(0))
    }

    /// Cheap fingerprint of everything the interface shows: new rows, read
    /// receipts, deliveries and edits all move it.
    pub fn change_token(&self) -> Result<String> {
        let rows = self.query(
            "SELECT MAX(ROWID) AS a, MAX(date_read) AS b, MAX(date_delivered) AS c, MAX(date_edited) AS d, MAX(date_retracted) AS e FROM message;",
        )?;
        Ok(rows.first().map(|r| r.to_string()).unwrap_or_default())
    }

    pub fn contacts(&self) -> Result<Contacts> {
        let sql = "SELECT coalesce(r.ZFIRSTNAME,''), coalesce(r.ZLASTNAME,''), coalesce(r.ZORGANIZATION,''), p.ZFULLNUMBER FROM ZABCDPHONENUMBER p JOIN ZABCDRECORD r ON r.Z_PK = p.ZOWNER WHERE p.ZFULLNUMBER IS NOT NULL UNION ALL SELECT coalesce(r.ZFIRSTNAME,''), coalesce(r.ZLASTNAME,''), coalesce(r.ZORGANIZATION,''), e.ZADDRESS FROM ZABCDEMAILADDRESS e JOIN ZABCDRECORD r ON r.Z_PK = e.ZOWNER WHERE e.ZADDRESS IS NOT NULL;";
        let script = format!(
            "AB=\"$HOME/Library/Application Support/AddressBook\"\nfor f in \"$AB/AddressBook-v22.abcddb\" \"$AB\"/Sources/*/AddressBook-v22.abcddb; do\n  [ -f \"$f\" ] && /usr/bin/sqlite3 -readonly -ascii \"$f\" \"{sql}\" 2>/dev/null\ndone\nexit 0\n"
        );
        let out = self.sh(&script)?;
        let mut contacts = Contacts::default();
        for record in out.split('\u{1e}') {
            let f: Vec<&str> = record.split('\u{1f}').collect();
            if f.len() != 4 {
                continue;
            }
            let person = format!("{} {}", f[0].trim(), f[1].trim());
            let name = if person.trim().is_empty() {
                f[2].trim().to_string()
            } else {
                person.trim().to_string()
            };
            contacts.insert(name, f[3].trim().to_string());
        }
        Ok(contacts)
    }

    /// Contact photos from the address book: each picture (usually a JPEG
    /// thumbnail) with the phone numbers and email addresses of its card.
    pub fn contact_photos(&self) -> Result<Vec<(Vec<String>, Vec<u8>)>> {
        let sql = "SELECT 'P', Z_PK, hex(ZTHUMBNAILIMAGEDATA) FROM ZABCDRECORD WHERE ZTHUMBNAILIMAGEDATA IS NOT NULL; \
            SELECT 'H', p.ZOWNER, p.ZFULLNUMBER FROM ZABCDPHONENUMBER p JOIN ZABCDRECORD r ON r.Z_PK = p.ZOWNER WHERE r.ZTHUMBNAILIMAGEDATA IS NOT NULL AND p.ZFULLNUMBER IS NOT NULL; \
            SELECT 'H', e.ZOWNER, e.ZADDRESS FROM ZABCDEMAILADDRESS e JOIN ZABCDRECORD r ON r.Z_PK = e.ZOWNER WHERE r.ZTHUMBNAILIMAGEDATA IS NOT NULL AND e.ZADDRESS IS NOT NULL;";
        let script = format!(
            "AB=\"$HOME/Library/Application Support/AddressBook\"\nfor f in \"$AB/AddressBook-v22.abcddb\" \"$AB\"/Sources/*/AddressBook-v22.abcddb; do\n  [ -f \"$f\" ] || continue\n  printf 'D\\037%s\\036' \"$(dirname \"$f\")\"\n  /usr/bin/sqlite3 -readonly -ascii \"$f\" \"{sql}\" 2>/dev/null\ndone\nexit 0\n"
        );
        let mut cards = parse_photos(&self.sh(&script)?);
        // Larger pictures live beside the database, named by the record.
        let external: Vec<(usize, &str)> = cards
            .iter()
            .enumerate()
            .filter_map(|(i, (_, p))| match p {
                Picture::File(path) => Some((i, path.as_str())),
                Picture::Data(_) => None,
            })
            .collect();
        let mut files: std::collections::HashMap<usize, Vec<u8>> = std::collections::HashMap::new();
        if !external.is_empty() {
            let mut script = String::new();
            for (i, path) in &external {
                let q = format!("'{}'", path.replace('\'', "'\\''"));
                script += &format!(
                    "if [ -f {q} ] && [ $(stat -f%z {q}) -le 8000000 ]; then printf 'F\\037{i}\\037'; xxd -p {q} | tr -d '\\n'; printf '\\036'; fi\n"
                );
            }
            script += "exit 0\n";
            for record in self.sh(&script)?.split('\u{1e}') {
                if let ["F", i, hex] = record.split('\u{1f}').collect::<Vec<_>>().as_slice() {
                    if let (Ok(i), Some(bytes)) = (i.parse(), unhex(hex.trim())) {
                        files.insert(i, bytes);
                    }
                }
            }
        }
        Ok(cards
            .drain(..)
            .enumerate()
            .filter_map(|(i, (handles, p))| match p {
                Picture::Data(bytes) => Some((handles, bytes)),
                Picture::File(_) => files.remove(&i).map(|bytes| (handles, bytes)),
            })
            .collect())
    }

    /// The conversations pinned in Messages, as its settings name them (a
    /// handle, or a group's chat identifier), in order.
    pub fn pins(&self) -> Result<Vec<String>> {
        let out = self.sh(
            "defaults export com.apple.messages.pinning - 2>/dev/null | plutil -extract pD.pP json -o - - 2>/dev/null\nexit 0\n",
        )?;
        Ok(parse_pins(&out))
    }

    pub fn chats(&self) -> Result<Vec<ChatRow>> {
        let rows = self.query(
            "SELECT c.ROWID AS id, c.guid, c.chat_identifier AS ident, coalesce(c.display_name,'') AS name,
                    coalesce(c.service_name,'') AS svc, c.style,
                    (SELECT group_concat(h.id, char(31)) FROM chat_handle_join j JOIN handle h ON h.ROWID = j.handle_id WHERE j.chat_id = c.ROWID) AS members,
                    l.d AS date, m.ROWID AS mid, coalesce(m.text,'') AS text, hex(m.attributedBody) AS body,
                    m.is_from_me AS me, m.cache_has_attachments AS att, m.item_type AS item,
                    coalesce((SELECT h.id FROM handle h WHERE h.ROWID = m.handle_id),'') AS sender,
                    (SELECT COUNT(*) FROM chat_message_join j2 JOIN message m2 ON m2.ROWID = j2.message_id
                       WHERE j2.chat_id = c.ROWID AND m2.is_read = 0 AND m2.is_from_me = 0 AND m2.item_type = 0
                         AND m2.associated_message_type = 0 AND m2.date_retracted = 0) AS unread
               FROM chat c
               JOIN (SELECT chat_id, MAX(message_date) AS d FROM chat_message_join GROUP BY chat_id) l ON l.chat_id = c.ROWID
               JOIN chat_message_join cm ON cm.chat_id = c.ROWID AND cm.message_date = l.d
               JOIN message m ON m.ROWID = cm.message_id
              GROUP BY c.ROWID
              ORDER BY l.d DESC
              LIMIT 500;",
        )?;
        Ok(rows
            .iter()
            .map(|r| {
                let mut preview = text_of(r);
                if preview.is_empty() && int(r, "att") != 0 {
                    preview = "Attachment".into();
                }
                if int(r, "item") != 0 && preview.is_empty() {
                    preview = "Conversation updated".into();
                }
                ChatRow {
                    id: int(r, "id"),
                    guid: string(r, "guid"),
                    identifier: string(r, "ident"),
                    name: string(r, "name"),
                    service: string(r, "svc"),
                    group: int(r, "style") == 43,
                    members: string(r, "members")
                        .split('\u{1f}')
                        .filter(|s| !s.is_empty())
                        .map(str::to_string)
                        .collect(),
                    date: model::apple_to_unix(int(r, "date")),
                    last_id: int(r, "mid"),
                    preview,
                    preview_from_me: int(r, "me") != 0,
                    preview_sender: string(r, "sender"),
                    unread: int(r, "unread").max(0) as u32,
                }
            })
            .collect())
    }

    /// The newest `limit` messages across the given chats, oldest first.
    pub fn thread(&self, chat_ids: &[i64], limit: usize) -> Result<Vec<RawMessage>> {
        if chat_ids.is_empty() {
            return Ok(vec![]);
        }
        let ids: Vec<String> = chat_ids.iter().map(i64::to_string).collect();
        let sql = format!(
            "SELECT m.ROWID AS id, m.guid, m.date, coalesce(m.text,'') AS text, hex(m.attributedBody) AS body,
                    m.is_from_me AS me, coalesce(m.service,'') AS svc, m.item_type AS item,
                    coalesce(m.group_title,'') AS gt, m.group_action_type AS gat,
                    m.associated_message_type AS at, coalesce(m.associated_message_guid,'') AS ag,
                    coalesce(m.associated_message_emoji,'') AS ae,
                    m.date_read AS dr, m.is_delivered AS del, m.error AS err,
                    m.date_retracted AS ret, m.date_edited AS ed,
                    coalesce((SELECT h.id FROM handle h WHERE h.ROWID = m.handle_id),'') AS sender,
                    (SELECT group_concat(a.ROWID || char(31) || coalesce(a.transfer_name, a.filename, 'attachment') || char(31) || coalesce(a.mime_type,'') || char(31) || coalesce(a.total_bytes,0), char(30))
                       FROM message_attachment_join maj JOIN attachment a ON a.ROWID = maj.attachment_id
                      WHERE maj.message_id = m.ROWID AND coalesce(a.hide_attachment,0) = 0) AS atts,
                    CASE WHEN m.balloon_bundle_id = 'com.apple.messages.URLBalloonProvider' THEN hex(m.payload_data) ELSE '' END AS rl,
                    CASE WHEN m.balloon_bundle_id = 'com.apple.messages.URLBalloonProvider' THEN
                      (SELECT group_concat(id) FROM (SELECT a.ROWID AS id FROM message_attachment_join maj JOIN attachment a ON a.ROWID = maj.attachment_id
                        WHERE maj.message_id = m.ROWID AND coalesce(a.hide_attachment,0) = 1 ORDER BY a.ROWID)) ELSE '' END AS hid,
                    coalesce(m.thread_originator_guid,'') AS og,
                    coalesce(o.text,'') AS otext, hex(o.attributedBody) AS obody, coalesce(o.is_from_me,0) AS ome,
                    coalesce((SELECT h.id FROM handle h WHERE h.ROWID = o.handle_id),'') AS osender
               FROM chat_message_join cm JOIN message m ON m.ROWID = cm.message_id
               LEFT JOIN message o ON o.guid = m.thread_originator_guid AND m.thread_originator_guid != ''
              WHERE cm.chat_id IN ({})
              GROUP BY m.ROWID
              ORDER BY cm.message_date DESC
              LIMIT {limit};",
            ids.join(",")
        );
        let mut rows: Vec<RawMessage> = self
            .query(&sql)?
            .iter()
            .map(|r| RawMessage {
                id: int(r, "id"),
                guid: string(r, "guid"),
                date: model::apple_to_unix(int(r, "date")),
                text: text_of(r),
                from_me: int(r, "me") != 0,
                sender: string(r, "sender"),
                service: string(r, "svc"),
                item_type: int(r, "item"),
                group_title: string(r, "gt"),
                group_action: int(r, "gat"),
                assoc_type: int(r, "at"),
                assoc_guid: string(r, "ag"),
                assoc_emoji: string(r, "ae"),
                read_at: model::apple_to_unix(int(r, "dr")),
                delivered: int(r, "del") != 0,
                failed: int(r, "err") != 0,
                retracted: int(r, "ret") != 0,
                edited: int(r, "ed") != 0,
                attachments: string(r, "atts")
                    .split('\u{1e}')
                    .filter_map(|a| {
                        let f: Vec<&str> = a.split('\u{1f}').collect();
                        (f.len() == 4).then(|| Attachment {
                            id: f[0].parse().unwrap_or(0),
                            name: f[1].rsplit('/').next().unwrap_or(f[1]).to_string(),
                            mime: f[2].to_string(),
                            bytes: f[3].parse().unwrap_or(0),
                        })
                    })
                    .collect(),
                link: rich_link(r),
                reply: Some(string(r, "og")).filter(|g| !g.is_empty()).map(|guid| model::RawReply {
                    guid,
                    text: text_of_cols(r, "otext", "obody"),
                    from_me: int(r, "ome") != 0,
                    sender: string(r, "osender"),
                }),
            })
            .collect();
        rows.reverse();
        Ok(rows)
    }

    /// An image attachment as JPEG, converted on the Mac by `sips` (which
    /// reads HEIC) and bounded to `max` pixels on its longest side. For a
    /// video it is a poster frame, from ffmpeg when installed or Quick Look.
    pub fn image(&self, id: i64, max: u32, video: bool) -> Result<Vec<u8>> {
        let source = if video {
            format!(
                "D=$(/usr/bin/mktemp -d -t starmessages) || exit 4
FF=/opt/homebrew/bin/ffmpeg; [ -x \"$FF\" ] || FF=/usr/local/bin/ffmpeg
if [ -x \"$FF\" ]; then \"$FF\" -v quiet -ss 0.3 -i \"$F\" -frames:v 1 -vf 'scale={max}:{max}:force_original_aspect_ratio=decrease' -q:v 3 \"$D/out.jpg\" </dev/null; fi
if [ ! -s \"$D/out.jpg\" ]; then
  /usr/bin/qlmanage -t -s {max} -o \"$D\" \"$F\" >/dev/null 2>&1
  P=$(/bin/ls \"$D\"/*.png 2>/dev/null | /usr/bin/head -1)
  [ -n \"$P\" ] && /usr/bin/sips -s format jpeg -s formatOptions 82 \"$P\" --out \"$D/out.jpg\" >/dev/null 2>&1
fi
[ -s \"$D/out.jpg\" ] || {{ rm -rf \"$D\"; echo 'no preview frame for this video' >&2; exit 5; }}
/bin/cat \"$D/out.jpg\"; rm -rf \"$D\"
"
            )
        } else {
            format!(
                "D=$(/usr/bin/mktemp -d -t starmessages) || exit 4
/usr/bin/sips -s format jpeg -s formatOptions 82 -Z {max} \"$F\" --out \"$D/out.jpg\" >/dev/null 2>&1 || {{ rm -rf \"$D\"; echo 'sips could not read it' >&2; exit 5; }}
/bin/cat \"$D/out.jpg\"; rm -rf \"$D\"
"
            )
        };
        let bytes = self.sh_bytes(&format!("{}{source}", Self::locate(id)))?;
        anyhow::ensure!(bytes.starts_with(&[0xff, 0xd8]), "not a JPEG");
        Ok(bytes)
    }

    /// The attachment file itself, unchanged (for playing a video locally).
    pub fn raw(&self, id: i64) -> Result<Vec<u8>> {
        self.sh_bytes(&format!("{}exec /bin/cat \"$F\"\n", Self::locate(id)))
    }

    /// Shell that sets `$F` to an attachment's file, or fails clearly.
    fn locate(id: i64) -> String {
        format!(
            "F=$(/usr/bin/sqlite3 -readonly \"{CHAT_DB}\" 'SELECT filename FROM attachment WHERE ROWID = {id};')
case \"$F\" in \"~\"*) F=\"$HOME${{F#\\~}}\" ;; esac
[ -f \"$F\" ] || {{ echo 'not downloaded on the Mac' >&2; exit 3; }}
"
        )
    }

    /// Send through the Messages app. `chat` targets an existing chat GUID;
    /// otherwise `handle` starts (or continues) a conversation with a person,
    /// trying iMessage first and falling back to SMS.
    /// Copy files to a fresh folder in the Mac's Pictures, where Messages
    /// may read them, and return their paths there. Folders from earlier
    /// sends are removed after two days, once Messages has its own copies.
    fn upload(&self, files: &[crate::attach::Outgoing]) -> Result<Vec<String>> {
        let dir = self.sh(
            "set -e\nbase=\"$HOME/Pictures/STAR Messages\"\nmkdir -p \"$base\"\nfind \"$base\" -mindepth 1 -maxdepth 1 -type d -mtime +2 -exec rm -rf {} + 2>/dev/null || true\nmktemp -d \"$base/send.XXXXXX\"\n",
        )?;
        let dir = dir.trim().to_string();
        if !dir.starts_with('/') || dir.contains(['\'', '\\', '\n', '"', '$', '`']) {
            bail!("the Mac gave an unusable upload folder");
        }
        for (i, file) in files.iter().enumerate() {
            let data = std::fs::File::open(&file.path).with_context(|| format!("{} cannot be read", file.name))?;
            let out = self
                .ssh_run(&format!("cat > '{dir}/{i}.part'"))
                .stdin(data)
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .output()
                .context("ssh upload")?;
            if !out.status.success() {
                bail!("{} did not upload: {}", file.name, String::from_utf8_lossy(&out.stderr).trim());
            }
        }
        // Each file keeps its own name, in a folder of its own.
        let mut script = format!("set -e\nD='{dir}'\n");
        for (i, file) in files.iter().enumerate() {
            script += &format!(
                "N=$(printf %s '{}' | /usr/bin/base64 -D)\nmkdir \"$D/{i}\"\nmv \"$D/{i}.part\" \"$D/{i}/$N\"\nprintf '%s\\n' \"$D/{i}/$N\"\n",
                base64(file.name.as_bytes())
            );
        }
        let paths: Vec<String> = self.sh(&script)?.lines().map(str::to_owned).collect();
        if paths.len() != files.len() {
            bail!("the Mac did not keep every file");
        }
        Ok(paths)
    }

    pub fn send(&self, target: &Target, text: &str, files: &[crate::attach::Outgoing]) -> Result<()> {
        let (mode, value) = match target {
            Target::Chat(guid) => ("chat", guid.as_str()),
            Target::Handle(handle) => ("handle", handle.as_str()),
        };
        let paths = if files.is_empty() { vec![] } else { self.upload(files)? };
        let mut decode = String::new();
        let mut args = String::new();
        for (i, path) in paths.iter().enumerate() {
            decode += &format!("F{i}=$(printf %s '{}' | /usr/bin/base64 -D)\n", base64(path.as_bytes()));
            args += &format!(" \"$F{i}\"");
        }
        let script = format!(
            "T=$(printf %s '{}' | /usr/bin/base64 -D)\nV=$(printf %s '{}' | /usr/bin/base64 -D)\n{decode}exec /usr/bin/osascript - \"{mode}\" \"$V\" \"$T\"{args} <<'__STAR_OSA__'\n{SEND_SCRIPT}\n__STAR_OSA__\n",
            base64(text.as_bytes()),
            base64(value.as_bytes()),
        );
        self.sh(&script).map(drop).map_err(|e| {
            let text = format!("{e:#}");
            if text.contains("-1743") || text.contains("Not authorized") {
                anyhow::anyhow!("the Mac refused: allow sshd-keygen-wrapper to control Messages in System Settings › Privacy & Security › Automation")
            } else if text.contains("-1712") || text.to_lowercase().contains("timed out") {
                anyhow::anyhow!("the Mac is waiting for permission: click Allow on its \"control Messages\" prompt, then send again")
            } else {
                e
            }
        })
    }
}

impl Remote {
    /// Add or take back my reaction to a message by driving Messages' own
    /// tapback controls, since its scripting dictionary has no reactions.
    pub fn react(&self, target: &Target, text: &str, react: &crate::model::React, remove: bool) -> Result<()> {
        match self.accessibility()? {
            Access::Allowed => {}
            other => anyhow::bail!("{}", other.advice()),
        }
        let Target::Chat(chat) = target else {
            anyhow::bail!("react in an existing conversation");
        };
        let choice = match react {
            crate::model::React::Tap(t) => t.code().to_string(),
            crate::model::React::Emoji(e) => e.clone(),
        };
        let script = format!(
            "C=$(printf %s '{}' | /usr/bin/base64 -D)\nT=$(printf %s '{}' | /usr/bin/base64 -D)\nR=$(printf %s '{}' | /usr/bin/base64 -D)\nexec /usr/bin/osascript - \"$C\" \"$T\" \"$R\" \"{}\" <<'__STAR_OSA__'\n{REACT_SCRIPT}\n__STAR_OSA__\n",
            base64(chat.as_bytes()),
            base64(text.as_bytes()),
            base64(choice.as_bytes()),
            if remove { "remove" } else { "add" },
        );
        self.sh(&script).map(drop)
    }
}

/// Filled in once the Messages window's accessibility tree is mapped on this
/// macOS release; until then it reports that plainly.
const REACT_SCRIPT: &str = r#"on run argv
  error "reactions from STAR/MESSAGES are not wired to Messages yet"
end run"#;

const SEND_SCRIPT: &str = r#"on run argv
  set mode to item 1 of argv
  set target to item 2 of argv
  set body to item 3 of argv
  -- Files follow the text, as paths in the Mac's Pictures folder.
  set refs to {}
  repeat with i from 4 to count of argv
    set end of refs to POSIX file (item i of argv)
  end repeat
  with timeout of 60 seconds
  tell application "Messages"
    if mode is "chat" then
      try
        set c to chat id target
        get id of c
      on error
        -- Newer macOS names every chat "any;…" whatever its service.
        set c to chat id ("any;" & (text ((offset of ";" in target) + 1) thru -1 of target))
      end try
      my deliver(c, body, refs)
    else
      try
        set svc to 1st account whose service type = iMessage
        my deliver(participant target of svc, body, refs)
      on error
        set svc to 1st account whose service type = SMS
        my deliver(participant target of svc, body, refs)
      end try
    end if
  end tell
  end timeout
end run

on deliver(c, body, refs)
  tell application "Messages"
    repeat with f in refs
      send (contents of f) to c
    end repeat
    if body is not "" then send body to c
  end tell
end deliver"#;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Access {
    Allowed,
    /// Accessibility is off for sshd-keygen-wrapper.
    Denied,
    /// It may not control System Events (Automation).
    NoAutomation,
    /// A permission prompt is open on the Mac.
    Waiting,
    Unknown(String),
}
impl Access {
    /// How to turn it on, for the setup screen and the status bar.
    pub fn advice(&self) -> &'static str {
        match self {
            Self::Allowed => "allowed",
            Self::Denied => "on the Mac, allow sshd-keygen-wrapper in System Settings › Privacy & Security › Accessibility",
            Self::NoAutomation => "on the Mac, allow sshd-keygen-wrapper to control System Events in Privacy & Security › Automation",
            Self::Waiting => "answer the permission prompt on the Mac",
            Self::Unknown(_) => "could not check Accessibility on the Mac",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Chat(String),
    Handle(String),
}

fn int(row: &Value, key: &str) -> i64 {
    match row.get(key) {
        Some(Value::Number(n)) => n.as_i64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}
fn string(row: &Value, key: &str) -> String {
    match row.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}
/// Plain `text` when present, otherwise the attributedBody archive.
fn text_of(row: &Value) -> String {
    text_of_cols(row, "text", "body")
}
fn text_of_cols(row: &Value, text: &str, body: &str) -> String {
    let text = string(row, text);
    if !text.trim().is_empty() {
        return text;
    }
    let body = string(row, body);
    if body.is_empty() {
        return String::new();
    }
    model::decode_attributed_body(&model::from_hex(&body)).unwrap_or_default()
}

/// A URL balloon's preview, from its payload and hidden attachments.
fn rich_link(row: &Value) -> Option<model::LinkPreview> {
    let hex = string(row, "rl");
    if hex.is_empty() {
        return None;
    }
    let hidden: Vec<i64> = string(row, "hid").split(',').filter_map(|i| i.parse().ok()).collect();
    model::parse_rich_link(&model::from_hex(&hex), &hidden)
}

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf29ce484222325, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x100000001b3))
}

pub(crate) fn base64(bytes: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(T[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The JSON list `plutil -extract pD.pP json` prints; nothing when Messages
/// has no pins (or keeps them in a form this does not know).
fn parse_pins(json: &str) -> Vec<String> {
    serde_json::from_str::<Vec<serde_json::Value>>(json.trim())
        .map(|v| v.into_iter().filter_map(|p| p.as_str().map(str::to_owned)).filter(|p| !p.is_empty()).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn pins_come_from_the_settings_list() {
        assert_eq!(super::parse_pins("[\"+17625550100\",\"chat123\"]"), ["+17625550100", "chat123"]);
        assert!(super::parse_pins("").is_empty());
        assert!(super::parse_pins("Could not extract").is_empty());
    }

    #[test]
    fn base64_matches_reference() {
        assert_eq!(super::base64(b""), "");
        assert_eq!(super::base64(b"f"), "Zg==");
        assert_eq!(super::base64(b"fo"), "Zm8=");
        assert_eq!(super::base64(b"foo"), "Zm9v");
        assert_eq!(super::base64("it’s".as_bytes()), "aXTigJlz");
    }
}

#[derive(Debug, PartialEq)]
enum Picture {
    Data(Vec<u8>),
    /// Stored outside the database, at this path on the Mac.
    File(String),
}

/// Photo rows from `contact_photos`: a `D` record (the database's folder)
/// starts each database, then `P` (card, hex picture) and `H` (card, handle)
/// records. Cards with no handle are dropped.
fn parse_photos(out: &str) -> Vec<(Vec<String>, Picture)> {
    use std::collections::HashMap;
    let mut cards: HashMap<(usize, String), (Vec<String>, Option<Picture>)> = HashMap::new();
    let mut dirs: Vec<&str> = Vec::new();
    for record in out.split('\u{1e}') {
        let f: Vec<&str> = record.trim_matches('\n').split('\u{1f}').collect();
        let db = dirs.len();
        match f.as_slice() {
            ["D", dir] => dirs.push(dir),
            ["P", id, hex] if db > 0 => {
                let Some(bytes) = unhex(hex.trim()) else { continue };
                let picture = match bytes.split_first() {
                    // The address book marks a picture kept inline with a 1,
                    // and one kept as a file with a 2 and the file's name.
                    Some((1, rest)) => Picture::Data(rest.to_vec()),
                    Some((2, rest)) => {
                        let name: String = String::from_utf8_lossy(rest).trim_end_matches('\0').to_string();
                        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                            continue;
                        }
                        Picture::File(format!("{}/.AddressBook-v22_SUPPORT/_EXTERNAL_DATA/{name}", dirs[db - 1]))
                    }
                    _ => Picture::Data(bytes),
                };
                cards.entry((db, id.to_string())).or_default().1 = Some(picture);
            }
            ["H", id, handle] if db > 0 && !handle.trim().is_empty() => {
                cards.entry((db, id.to_string())).or_default().0.push(handle.trim().to_string());
            }
            _ => {}
        }
    }
    cards
        .into_values()
        .filter_map(|(h, p)| Some((h, p?)))
        .filter(|(h, p)| !h.is_empty() && *p != Picture::Data(Vec::new()))
        .collect()
}

fn unhex(hex: &str) -> Option<Vec<u8>> {
    hex.len().is_multiple_of(2).then_some(())?;
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok()).collect()
}

#[cfg(test)]
mod photo_tests {
    use super::Picture;

    #[test]
    fn photo_rows_pair_each_card_with_its_handles() {
        let file = "2D".to_string() + &"41".repeat(36) + "00"; // 2, then "AAA…A", NUL
        let out = format!(
            "D\u{1f}/ab\u{1e}P\u{1f}7\u{1f}01FFD8FF\u{1e}H\u{1f}7\u{1f}+15550100001\u{1e}H\u{1f}7\u{1f}a@example.com\u{1e}H\u{1f}9\u{1f}+15550100002\u{1e}\
             D\u{1f}/ab/Sources/S\u{1e}P\u{1f}7\u{1f}{}\u{1e}H\u{1f}7\u{1f}b@example.com\u{1e}P\u{1f}8\u{1f}FFD8\u{1e}",
            file.replacen("2D", "02", 1)
        );
        let mut photos = super::parse_photos(&out);
        photos.sort_by_key(|p| p.0.len());
        assert_eq!(photos.len(), 2, "a card without handles, or a handle without a photo, is dropped");
        assert_eq!(photos[0].0, vec!["b@example.com".to_string()]);
        assert_eq!(photos[0].1, Picture::File(format!("/ab/Sources/S/.AddressBook-v22_SUPPORT/_EXTERNAL_DATA/{}", "A".repeat(36))));
        assert_eq!(photos[1].0, vec!["+15550100001".to_string(), "a@example.com".into()]);
        assert_eq!(photos[1].1, Picture::Data(vec![0xFF, 0xD8, 0xFF]));
    }
}

#[cfg(test)]
mod live_photo_check {
    /// Run with `cargo test -- --ignored live_photo_counts`: counts only.
    #[test]
    #[ignore]
    fn live_photo_counts() {
        let photos = super::Remote::new("mac").contact_photos().unwrap();
        let decoded = photos.iter().filter(|(_, j)| starcore::image::load_from_memory(j).is_ok()).count();
        let handles: usize = photos.iter().map(|(h, _)| h.len()).sum();
        eprintln!("cards {} decoded {} handles {}", photos.len(), decoded, handles);
    }
}
