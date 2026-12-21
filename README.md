# STAR/MESSAGES

Read and send Messages (iMessage and SMS) from a Mac, over SSH, in a terminal.
Built on [STAR/CORE](https://github.com/bstar/starcore): in Kitty it draws
real chat bubbles and photos, and plays videos in the window; anywhere else it
runs in terminal cells and hands videos to mpv.

Use `starmessages --dock` in a Kitty panel for a full-width thread with the
conversation list below the composer. Click the Conversations bar or press
Alt+L to fold it. Ctrl+F opens search, Alt+U filters unread chats and
Alt+Up/Down changes conversations. Use `starmessages --demo --dock` for
fictional data. Omit `--dock` for the standalone sidebar.

- Conversations, threads, photos and videos from the Mac's `chat.db`, with
  contact names and photos from its address book.
- Live updates pushed from a small agent on the Mac, which also keeps it awake
  while on power.
- Send text, emoji and files. Drag files onto the window (Kitty 0.47+), or
  paste pictures and copied files with ctrl+shift+v (Kitty 0.44.1+ paste
  events), over SSH too. ctrl+v pastes them as well when the app runs on your
  own Wayland desktop, by reading the clipboard with `wl-paste`.
  The + button (or ctrl+o) opens a file picker whose folders are listed by
  [STAR/FOLD](https://github.com/bstar/starfold) (`starfold` on the PATH, or
  `STARMESSAGES_STARFOLD`).
- Tapbacks and emoji reactions with the same mouse controls as Messages
  (needs Accessibility on the Mac, see below).
- Select text in a bubble to copy it, and click links to open them.
- Link previews as Messages makes them, with the title, site and picture.
  YouTube and other video links play in the viewer, fetched with `yt-dlp`
  (on the PATH) at up to 720p; in terminal cells they open in mpv.
- Music and voice messages play in their bubble through mpv (on the PATH):
  click to play or pause, click the bar to seek. The sound comes out of the
  computer running starmessages.
- Inline replies show what they answer above them, and the message answered
  shows how many replies it has.
- Right-click menus as in Messages: on a message (Copy for a selection, and
  Open or Copy Link over a link), on a photo or file (Open, Copy Image, Save to
  Downloads), on a conversation (Pin, Mark as Read or Unread) and in the
  message field (Paste, Emoji). Messages cannot be told to pin or mark read
  from outside, so those stay in this app, in `~/.local/state/starmessages`;
  pins made on the Mac show as well.
- Light, dark and Kanagawa looks: alt+t switches between them and the choice
  is remembered. `--theme light|dark|kanagawa` picks one for a single run.

## Setup

The Mac needs Remote Login (SSH) turned on and an SSH host alias, `mac` by
default, that logs in without a password. On first run STAR/MESSAGES walks
through the rest and installs its agent. On the Mac, allow
`sshd-keygen-wrapper`:

- Full Disk Access, to read `~/Library/Messages/chat.db`.
- Automation of Messages, to send.
- Accessibility, for reactions.

Files you send are copied to `~/Pictures/STAR Messages` on the Mac, where
Messages may read them, and removed after two days.

## Isolated native demo

On Wayland, build and launch the fictional fixture with the project Nix shell.

```sh
nix develop -c cargo build --release --features native-demo
target/release/starmessages --native-demo
```

Choose **A Split** or **B Thread** in the footer, or press Ctrl+L.
A collapses below 761 logical pixels. Back or Escape returns to the list.
Ctrl+K searches conversations, Alt+Up/Down changes threads, and Page Up/Down
scrolls. Load older adds 50 synthetic messages above the reader. Pass
`--reduced-motion` to disable the selection transition.

The demo starts offline. Use + for a sample attachment and Shift+Enter for a
line break. Click Offline to simulate reconnecting. Send simulates a missing
acknowledgement. Check reconciles it locally before another send is possible.
The voice control simulates time and seeking without audio. Drafts and media
belong to this window. The fixture starts no Messages workers or SSH connection.

## Build and run

```sh
nix develop -c cargo build --release
target/release/starmessages            # the Mac at ssh host "mac"
target/release/starmessages --host my-mac
target/release/starmessages --demo     # fictional conversations, no SSH
target/release/starmessages --check    # test the connection, printing counts only
```

`vendor/crossterm` is crossterm with Kitty's OSC 72 and OSC 5522 replies
parsed whole; see its `STAR.md`. It keeps its own MIT license.

## License

GPL-3.0-only. See `LICENSE`.
