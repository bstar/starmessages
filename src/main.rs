//! STAR/MESSAGES: Messages from a Mac, over SSH, in a STAR terminal app.
mod app;
mod attach;
mod audio;
mod demo;
mod draw;
mod edit;
mod files;
mod glyph;
mod mac;
mod model;
mod menu;
mod react;
mod select;
mod worker;

use anyhow::{Context, Result};
use app::App;
use starcore::crossterm::event::KeyEvent;
use starcore::native_surface::Surface;
use starcore::ratatui::buffer::Buffer;
use starcore::theme::{Theme, ThemeFile, BUILTINS};
use starcore::ui::{
    application::{Application, Host},
    command::Command,
    content::Content,
    Event, Id, View,
};

const USAGE: &str = "starmessages [--host HOST] [--demo] [--dock] [--native | --cells]
  --native      native Wayland viewer (default on Wayland)
  --dock        thread first with conversations below the composer (Alt+L folds)
  --host HOST   ssh destination for the Mac (default: mac)
  --demo        fictional conversations, no SSH
  --cells       start in terminal cells instead of graphics
  --theme T     light, dark or kanagawa for snapshots (alt+t switches)
  --check       test the Mac connection and queries (prints counts only)
  --snapshot WxH OUT.png   render the demo to an image (graphics)
  --cells-snapshot WxH     print the demo as terminal cells
  --scroll N               snapshot the thread scrolled up N steps
  --overlay tapbar|menu|select|emoji[:QUERY]|files[:DIR]|attach|drop|fold   snapshot with an overlay open";

impl Content for App {
    fn cursors(&mut self, _frame: &starcore::ui::Frame) -> Vec<starcore::native_surface::CursorRegion> {
        use starcore::native_surface::{Cursor, CursorRegion, PixelRect};
        self.handle_zone()
            .filter(|_| self.graphical)
            .map(|[x, y, w, h]| CursorRegion { rect: PixelRect::new(x, y, w, h), cursor: Cursor::ColumnResize })
            .into_iter()
            .collect()
    }
    fn cells(&mut self, id: &Id, buf: &mut Buffer) -> bool {
        match id.0.as_str() {
            "chats" => draw::cell_chats(self, buf),
            "thread" => draw::cell_thread(self, buf),
            "footer" => draw::cell_footer(self, buf),
            "composer" => draw::cell_composer(self, buf),
            _ => false,
        }
    }
    fn native(&mut self, id: &Id, size: [u16; 2]) -> Option<Surface> {
        match id.0.as_str() {
            "chats" => draw::native_chats(self, size),
            "thread" => draw::native_thread(self, size),
            "footer" => draw::native_footer(self, size),
            "viewer" => draw::native_viewer(self, size),
            "composer" => draw::native_composer(self, size),
            _ => None,
        }
    }
}

impl Application for App {
    fn effects(&mut self) -> Vec<starcore::terminal_graphics::protocol::ServerMessage> {
        self.take_effects()
    }
    fn theme(&self) -> Option<Theme> {
        look_theme(self.look).ok()
    }
    fn input(&mut self, input: starcore::terminal_graphics::protocol::Input) -> bool {
        use starcore::terminal_graphics::protocol::Input;
        match input {
            Input::Osc72 { text } => self.drop_input(&text),
            Input::Osc5522 { text } => self.clipboard_input(&text),
            _ => false,
        }
    }
    fn view(&self) -> View {
        App::view(self)
    }
    fn commands(&self) -> Vec<Command> {
        App::commands(self)
    }
    fn event(&mut self, event: Event) {
        self.handle(event);
    }
    fn focus_request(&self) -> Option<Id> {
        self.take_focus()
    }
    fn native_flat(&self) -> bool {
        true
    }
    fn native_pane_border_pixels(&self) -> u16 {
        1
    }
    fn native_font_size(&self) -> u16 {
        12
    }
    fn native_monospace(&self) -> bool {
        true
    }
    fn native_sans(&self) -> bool {
        true
    }
    fn native_window_radius(&self) -> u16 {
        if self.dock { 0 } else { crate::draw::WINDOW_RADIUS }
    }
    fn native_indicator_in(&self) -> Option<String> {
        Some("footer".into())
    }
    fn intercept_key(&mut self, key: KeyEvent) -> bool {
        self.intercept(key)
    }
    fn attached(&mut self) {
        self.frontend_attached();
    }
    fn intercept_paste(&mut self, text: &str) -> bool {
        self.paste(text)
    }
    fn intercept_mouse(&mut self, event: starcore::crossterm::event::MouseEvent) -> bool {
        self.mouse(event)
    }
    fn layout(&mut self, frame: &starcore::ui::Frame) {
        App::layout(self, frame);
    }
    fn cancel_pointer(&mut self) {
        self.dragging = false;
    }
    fn capabilities(&mut self, c: starcore::terminal_graphics::capabilities::Capabilities) {
        self.media_capabilities(c.video, c.local_media);
        self.browser.set_available(c.open_urls_v1);
    }
    fn frontend_action(&mut self, message: starcore::terminal_graphics::frontend_actions::ToHost) -> bool {
        self.link_opened(message)
    }
    fn media(&mut self, message: starcore::terminal_graphics::media::ToHost) -> bool {
        self.media_input(message)
    }
    fn media_chunks(&mut self) -> Vec<starcore::terminal_graphics::protocol::ServerMessage> {
        App::media_chunks(self)
    }
    fn detached(&mut self) {
        // The frontend's player went with it; start again on the next play.
        self.video = None;
    }
    fn presentation(&mut self, cells: bool) {
        if cells && self.viewer.is_some() {
            self.close_viewer();
        }
        self.graphical = !cells;
        self.rev = self.rev.wrapping_add(1);
    }
    fn tick(&mut self) -> bool {
        App::tick(self)
    }
    fn closed(&self) -> bool {
        App::closed(self)
    }
}

/// CORE's chrome (fields, help, the frame) in the app's look.
fn theme() -> Result<Theme> {
    look_theme(draw::look())
}
fn look_theme(look: draw::Look) -> Result<Theme> {
    use starcore::theme::color::Rgb;
    let base = match look {
        draw::Look::Light => "catppuccin-latte",
        draw::Look::Dark | draw::Look::Dock => "one-dark",
        draw::Look::Kanagawa => "kanagawa",
    };
    let builtin = BUILTINS.iter().find(|b| b.id == base).unwrap_or(&BUILTINS[0]);
    let mut theme = Theme::resolve(&ThemeFile::parse(builtin.toml)?);
    // Match the drawn surfaces so CORE chrome sits in the design.
    let p = look.palette();
    let hex = |s: &str| Rgb::parse_hex(s).map_err(anyhow::Error::msg);
    if look != draw::Look::Kanagawa {
        theme.bg = hex(p.bg)?;
        theme.fg = hex(p.ink)?;
        theme.dim = hex(p.dim)?;
        theme.accent = hex(p.accent)?;
        theme.border = hex(p.line)?;
        theme.divider = hex(p.line)?;
        theme.panel_fg = hex(p.ink)?;
    }
    // The frame around the window, so the panes' rounded corners show.
    theme.bg = hex(p.frame)?;
    theme.panel_bg = hex(p.frame)?;
    theme.header_bg = theme.bg;
    theme.titlebar_active_bg = theme.bg;
    theme.titlebar_inactive_bg = theme.bg;
    let bg = theme.bg;
    theme.status_bg = bg;
    theme.row_bg = bg;
    Ok(theme)
}

struct Args {
    host: Option<String>,
    dock: bool,
    native: bool,
    cells: bool,
    snapshot: Option<(u16, u16, Option<String>)>,
    scroll: u32,
    overlay: Option<String>,
    open: Option<String>,
    expand: bool,
    compose: Option<String>,
    check: bool,
    look: Option<draw::Look>,
}

fn args() -> Result<Args> {
    let mut out = Args {
        host: Some("mac".into()),
        dock: false,
        native: false,
        cells: false,
        snapshot: None,
        scroll: 0,
        overlay: None,
        open: None,
        expand: false,
        compose: None,
        check: false,
        look: None,
    };
    let mut it = std::env::args().skip(1);
    let size = |s: Option<String>| -> Result<(u16, u16)> {
        let s = s.context("missing WxH")?;
        let (w, h) = s.split_once('x').context("size must be WxH")?;
        Ok((w.parse()?, h.parse()?))
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--host" => out.host = Some(it.next().context("--host needs a value")?),
            "--dock" => out.dock = true,
            "--demo" => out.host = None,
            "--overlay" => out.overlay = it.next(),
            "--scroll" => out.scroll = it.next().context("--scroll needs N")?.parse()?,
            "--native" => out.native = true,
            "--cells" => out.cells = true,
            "--open" => out.open = it.next(),
            "--expand" => out.expand = true,
            "--compose" => out.compose = it.next(),
            "--check" => out.check = true,
            "--theme" => {
                let name = it.next().context("--theme needs light, dark or kanagawa")?;
                out.look = Some(draw::Look::parse(&name).context("--theme is light, dark or kanagawa")?);
            }
            "--snapshot" => {
                let (w, h) = size(it.next())?;
                out.snapshot = Some((w, h, Some(it.next().context("--snapshot needs OUT.png")?)));
                out.host = None;
            }
            "--cells-snapshot" => {
                let (w, h) = size(it.next())?;
                out.snapshot = Some((w, h, None));
                out.host = None;
            }
            "-h" | "--help" => {
                println!("{USAGE}");
                std::process::exit(0);
            }
            other => anyhow::bail!("unknown argument {other:?}\n{USAGE}"),
        }
    }
    Ok(out)
}

/// Offline rendering of the demo for checking against the approved design.
fn snapshot(dock: bool, w: u16, h: u16, out: Option<String>, open: Option<String>, expand: bool, compose: Option<String>, scroll: u32, overlay: Option<String>) -> Result<()> {
    use starcore::ui::{command::Registry, Runtime};
    let mut app = App::new(None).with_dock(dock);
    app.settle();
    if let Some(key) = open {
        match key.as_str() {
            "new" => app.handle(Event::Command("new".into())),
            key => app.open_key(key),
        }
    } else {
        app.open_first();
    }
    app.graphical = out.is_some();
    app.scroll = scroll;
    if let Some(text) = compose {
        app.draft.editor.insert(&text.replace("\\n", "\n"));
        app.handle(Event::Focused("composer".into()));
    }
    // Files waiting to send, or a drag over the window.
    match overlay.as_deref() {
        Some("attach") => {
            for (name, bytes) in [("Itinerary.pdf", 184_000), ("Pasted image.png", 2_300_000), ("Notes.txt", 900)] {
                app.draft.attachments.push(attach::stage(&vec![0; bytes], name).map_err(anyhow::Error::msg)?);
            }
            app.handle(Event::Focused("composer".into()));
        }
        Some("drop") => app.drop_hover = true,
        Some("fold") if dock => app.folded = true,
        _ => {}
    }
    let mut ui = Runtime::new(app.view(), Registry::new(app.commands())?, theme()?)?;
    ui.native_flat(true);
    ui.native_pane_border_pixels(1);
    ui.native_font_size(12);
    ui.native_monospace(true);
    ui.native_sans(true);
    ui.native_window_radius(app.native_window_radius());
    ui.native_indicator_in(Some("footer"));
    if let Some(id) = app.take_focus() {
        ui.request_focus(id)?;
    }
    if app.focused == "composer" {
        ui.request_focus("composer".into())?;
    }
    match out {
        Some(path) => {
            let viewport = starcore::terminal_graphics::Viewport {
                columns: w / 8,
                rows: h / 24,
                width: u32::from(w),
                height: u32::from(h),
                generation: 1,
            };
            // Twice: the first pass teaches the app its scale and list size.
            ui.render_scene_with(viewport, false, &mut app)?;
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
            while (app.photos_pending || app.images.values().any(|i| matches!(i, app::Img::Loading)))
                && std::time::Instant::now() < deadline
            {
                app.tick();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            if expand {
                app.handle(Event::Command("open-media".into()));
                let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                while app.viewer_picture().is_none() && std::time::Instant::now() < deadline {
                    app.tick();
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
            }
            if overlay.as_deref().is_some_and(|o| o.starts_with("menu")) {
                // The menu finds what was clicked from the last frame's layout.
                ui.update(app.view(), Registry::new(app.commands())?)?;
                ui.render_scene_with(viewport, false, &mut app)?;
                if let Some(frame) = ui.current_frame() {
                    app.layout(frame);
                }
                ui.render_scene_with(viewport, false, &mut app)?;
            }
            if let Some(o) = &overlay {
                // A bubble from the first pass: the newest incoming one.
                let guid = app.thread.iter().rev().find(|m| !m.from_me && !m.text().is_empty()).map(|m| m.guid.clone());
                match o.split_once(':').map_or((o.as_str(), ""), |(a, b)| (a, b)) {
                    ("tapbar", _) => app.open_tapbar(guid.unwrap_or_default()),
                    ("menu", what) => {
                        // A right-click where the user would make one.
                        let mid = |r: [f32; 4]| (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
                        let (area, (x, y)) = match what {
                            "chats" => (app.chats_area, (120.0, menu_row(&app))),
                            "field" => (app.composer_area, (60.0, 18.0)),
                            "photo" => (app.thread_area, app.hits.last().map_or((0.0, 0.0), |h| mid(h.2))),
                            _ => {
                                let g = guid.clone().unwrap_or_default();
                                (app.thread_area, app.bubbles.iter().find(|b| b.guid == g).map_or((0.0, 0.0), |b| mid(b.rect)))
                            }
                        };
                        if let Some([ax, ay, ..]) = area {
                            let (column, row) = (ax + (x * app.scale) as u16, ay + (y * app.scale) as u16);
                            let right = starcore::crossterm::event::MouseEventKind::Down(starcore::crossterm::event::MouseButton::Right);
                            let ev = starcore::crossterm::event::MouseEvent { kind: right, column, row, modifiers: starcore::crossterm::event::KeyModifiers::NONE };
                            app.menu_mouse(ev);
                            if let Some(m) = app.menu.as_mut() {
                                m.hover = m.entries.iter().position(|e| e.act.is_some());
                            }
                        }
                    }
                    ("select", _) => {
                        // The newest incoming bubble's second word onward.
                        let guid = guid.unwrap_or_default();
                        let len = app.message(&guid).map_or(0, |m| m.text().trim().len());
                        app.selection = Some(select::Selection { guid, anchor: 4, head: len.min(20), ..Default::default() });
                    }
                    ("files", dir) => {
                        if !dir.is_empty() {
                            app.files_dir = Some(dir.into());
                        }
                        app.open_files();
                        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
                        while app.files.as_ref().is_some_and(|f| f.loading) && std::time::Instant::now() < deadline {
                            app.tick();
                            std::thread::sleep(std::time::Duration::from_millis(20));
                        }
                        // Choose the first file, to show a chosen row.
                        if let Some(f) = app.files.as_mut() {
                            if let Some(i) = f.rows().iter().position(|&r| f.entry(r).is_some_and(|e| !e.is_dir)) {
                                f.cursor = i;
                                f.toggle(f.rows()[i]);
                            }
                        }
                    }
                    ("emoji", q) => {
                        app.toggle_picker(react::Target::Composer);
                        if let Some(p) = app.picker.as_mut() {
                            p.query = q.into();
                        }
                    }
                    _ => {}
                }
            }
            ui.update(app.view(), Registry::new(app.commands())?)?;
            ui.render_scene_with(viewport, false, &mut app)?;
            if let Some(frame) = ui.current_frame() {
                app.layout(frame);
            }
            let mut scene = ui.render_scene_with(viewport, false, &mut app)?;
            if let Some(p) = picture(&app, ui.current_frame(), viewport) {
                scene.components.push(p);
            }
            starcore::terminal_graphics::renderer::render_reference(&scene)?.save(&path)?;
            println!("{path}");
        }
        None => {
            let vp = starcore::ui::Viewport::cells(w, h);
            ui.render_cells_with(vp, &mut app)?;
            let buf = ui.render_cells_with(vp, &mut app)?;
            for y in 0..h {
                let line: String = (0..w)
                    .map(|x| buf.cell((x, y)).map(|c| c.symbol().to_string()).unwrap_or_default())
                    .collect();
                println!("{}", line.trim_end());
            }
        }
    }
    Ok(())
}

fn main() -> Result<()> {
    if std::env::args_os().any(|arg| arg == "--native-demo") {
        #[cfg(feature = "native-demo")]
        return app::native::run();
        #[cfg(not(feature = "native-demo"))]
        anyhow::bail!("Rebuild with --features native-demo to run the isolated native demo");
    }
    alsa_plugins();
    vulkan_drivers();
    let first = std::env::args().nth(1);
    if first.as_deref() == Some("--native-relay") {
        use std::os::unix::process::CommandExt;
        let name = std::env::args().nth(2).context("Missing native session name")?;
        let _: (Option<String>, bool) = serde_json::from_str(&std::env::var("STARMESSAGES_NATIVE_OPTIONS")?)?;
        return Err(std::process::Command::new(std::env::current_exe()?)
            .args(["--graphical-relay", &name]).exec()).context("Start native relay");
    }
    if first.as_deref() == Some("--gpu-check") {
        return gpu_check();
    }
    // CORE's relay re-executes the binary with its own flags.
    let relay = first.as_deref().is_some_and(|s| {
        matches!(s, "--serve" | "--graphical-relay" | "--sessions" | "--attach")
    });
    let paths = starcore::paths::Paths::new(
        "starmessages",
        "STARMESSAGES_DIR",
        "STARMESSAGES_CONFIG_DIR",
    );
    if relay {
        return graphical(&paths, false);
    }
    let args = args()?;
    if let Some(look) = args.look {
        draw::set_look(look);
    }
    if args.check {
        return check(&args.host.unwrap_or_else(|| "mac".into()));
    }
    if let Some((w, h, out)) = args.snapshot {
        return snapshot(args.dock, w, h, out, args.open, args.expand, args.compose, args.scroll, args.overlay);
    }
    if args.cells {
        let _logging = starcore::logging::init(&paths, true)?;
        return Host::new(App::new(args.host).with_dock(args.dock), theme()?)?.run_cells();
    }
    if args.native || std::env::var_os("WAYLAND_DISPLAY").is_some() {
        use std::os::unix::process::CommandExt;
        let mut viewer = std::process::Command::new("starport");
        viewer.arg("messages");
        if args.dock { viewer.arg("--dock"); }
        if let Some(host) = args.host { viewer.arg("--host").arg(host); }
        else { viewer.arg("--demo"); }
        viewer.env("STARMESSAGES_CONTROLLER", std::env::current_exe()?);
        return Err(viewer.exec()).context("Start the native STAR/PORT Messages viewer");
    }
    graphical(&paths, args.cells)
}

fn graphical(paths: &starcore::paths::Paths, cells: bool) -> Result<()> {
    use starcore::terminal_graphics::{application::Application as Native, client::PresentationPreference};
    let _logging = starcore::logging::init(paths, true)?;
    Native::new("starmessages")?
        .with_presentation(PresentationPreference {
            cells,
            path: paths.config_dir()?.join("presentation.toml"),
        })
        .with_terminal_events(terminal_event)
        .with_paste_events()
        .run(|domain| {
            let mut host = Some("mac".to_string());
            let mut dock = false;
            let mut it = domain.iter();
            while let Some(a) = it.next() {
                match a.as_str() {
                    "--host" => host = it.next().cloned(),
                    "--dock" => dock = true,
                    "--demo" => host = None,
                    _ => {}
                }
            }
            // The relay re-execs this process to serve the connected app.
            // Only native sessions use these options. None means offline demo.
            let native = std::env::var("STARMESSAGES_NATIVE_OPTIONS").ok();
            if let Some(options) = &native {
                (host, dock) = serde_json::from_str::<(Option<String>, bool)>(options)?;
            }
            let demo = native.is_some() && host.is_none();
            let mut app = App::new(host).with_dock(dock);
            if demo {
                app.settle();
                app.open_first();
            }
            app.graphical = true;
            Ok(Shell { host: Host::new(app, theme()?)?, viewer_owned: native.is_some(), disconnected: false })
        })
}

/// Nix's ALSA reaches PipeWire only through plugins it does not look for on
/// its own. Point it at the ones the build saw, before any thread starts.
fn alsa_plugins() {
    let Some(dir) = option_env!("STARMESSAGES_ALSA_PLUGIN_DIR").filter(|d| !d.is_empty()) else {
        return;
    };
    if std::env::var_os("ALSA_PLUGIN_DIR").is_none() && std::path::Path::new(dir).is_dir() {
        // SAFETY: called first in main, while this is the only thread.
        unsafe { std::env::set_var("ALSA_PLUGIN_DIR", dir) };
    }
}

/// The system's Vulkan drivers are built for its own C library and named
/// without a path, so this Nix-built program cannot load them. Add the
/// matching Mesa drivers the build saw, unless the user chose drivers.
fn vulkan_drivers() {
    let Some(files) = option_env!("STARMESSAGES_VULKAN_DRIVERS").filter(|d| !d.is_empty()) else {
        return;
    };
    let chosen = ["VK_DRIVER_FILES", "VK_ICD_FILENAMES", "VK_ADD_DRIVER_FILES"]
        .iter()
        .any(|v| std::env::var_os(v).is_some());
    let present: Vec<&str> = files.split(':').filter(|f| std::path::Path::new(f).is_file()).collect();
    if !chosen && !present.is_empty() {
        // SAFETY: called first in main, while this is the only thread.
        unsafe { std::env::set_var("VK_ADD_DRIVER_FILES", present.join(":")) };
    }
}

/// Which scene renderer this machine gets: `starmessages --gpu-check`.
fn gpu_check() -> Result<()> {
    use starcore::terminal_graphics::renderer::{Backend, SceneRenderer};
    match SceneRenderer::new(Backend::Gpu) {
        Ok(r) => println!("{:?}", r.backend()),
        Err(e) => println!("no GPU: {e:#}"),
    }
    Ok(())
}

/// Terminal messages CORE does not read itself: file drops (OSC 72) and
/// paste events (OSC 5522).
fn terminal_event(event: &starcore::crossterm::event::Event) -> Option<starcore::terminal_graphics::protocol::Input> {
    use starcore::crossterm::event::Event;
    use starcore::terminal_graphics::protocol::Input;
    match event {
        Event::Osc72(text) => Some(Input::Osc72 { text: text.clone() }),
        Event::Osc5522(text) => Some(Input::Osc5522 { text: text.clone() }),
        _ => None,
    }
}

/// CORE's host plus the viewer's picture: a scene image laid over the
/// viewer's surface, so a large photo never uses the skin budget.
struct Shell {
    host: Host<App>,
    viewer_owned: bool,
    disconnected: bool,
}

fn picture(
    app: &App,
    frame: Option<&starcore::ui::Frame>,
    viewport: starcore::terminal_graphics::protocol::Viewport,
) -> Option<starcore::terminal_graphics::protocol::Component> {
        use starcore::terminal_graphics::protocol::{Component, ImageScale, Rect};
        let video = app.video.as_ref().filter(|v| app.viewer.as_ref().is_some_and(|w| w.current().id == v.id));
        let still = if video.is_none() { Some(app.viewer_picture()?) } else { None };
        let frame = frame?;
        let place = frame.get(&Id::from("viewer"))?;
        let [bx, by, bw, bh] = app.viewer_box;
        let fw = f32::from(frame.viewport.width.max(1));
        let fh = f32::from(frame.viewport.height.max(1));
        let (cols, rows) = (f32::from(viewport.columns), f32::from(viewport.rows));
        // Pixels → cells, rounding inward so the picture stays inside its box.
        let x0 = ((f32::from(place.area.x) + bx) / fw * cols).ceil();
        let y0 = ((f32::from(place.area.y) + by) / fh * rows).ceil();
        let x1 = ((f32::from(place.area.x) + bx + bw) / fw * cols).floor();
        let y1 = ((f32::from(place.area.y) + by + bh) / fh * rows).floor();
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let rect = Rect {
            x: x0 as u16,
            y: y0 as u16,
            width: (x1 - x0) as u16,
            height: (y1 - y0) as u16,
        };
        // A playing video takes the still's place; the frontend fills it.
        let (id, png) = match (video, still) {
            (Some(v), _) => (v.image(), None),
            (None, Some((id, full))) => (format!("starmessages-{id}-{}x{}", full.size.0, full.size.1), Some(full.png.as_ref().clone())),
            (None, None) => return None,
        };
        Some(Component::Image { rect, id, png, scale: ImageScale::Smooth, zoom: 100 })
}

impl starcore::terminal_graphics::session::Controller for Shell {
    fn tick(&mut self) {
        self.host.tick()
    }
    fn frame_interval(&self) -> std::time::Duration {
        self.host.frame_interval()
    }
    fn tick_interval(&self) -> std::time::Duration {
        self.host.tick_interval()
    }
    fn scene_dirty(&self) -> bool {
        self.host.scene_dirty()
    }
    fn attached(&mut self) {
        self.disconnected = false;
        self.host.attached()
    }
    fn capabilities(&mut self, c: starcore::terminal_graphics::capabilities::Capabilities) {
        self.host.capabilities(c)
    }
    fn supports_presentation_switch(&self) -> bool {
        self.host.supports_presentation_switch()
    }
    fn presentation(&mut self, cells: bool) {
        self.host.presentation(cells)
    }
    fn detached(&mut self) {
        self.disconnected = true;
        self.host.detached()
    }
    fn output_pending(&mut self, pending: bool) {
        self.host.output_pending(pending)
    }
    fn scene(&mut self, viewport: starcore::terminal_graphics::protocol::Viewport) -> starcore::terminal_graphics::protocol::Scene {
        let mut scene = self.host.scene(viewport);
        if let Some(picture) = picture(self.host.app(), self.host.frame(), viewport) {
            scene.components.push(picture);
        }
        scene
    }
    fn input(&mut self, input: starcore::terminal_graphics::protocol::Input) {
        self.host.input(input);
        // Text read through a paste event goes on as an ordinary paste, so
        // every field takes it as before.
        if let Some(text) = self.host.app_mut().reinject.take() {
            self.host.input(starcore::terminal_graphics::protocol::Input::Paste { text });
        }
    }
    fn export(&mut self, m: starcore::terminal_graphics::exports::ToHost) {
        self.host.export(m)
    }
    fn media(&mut self, m: starcore::terminal_graphics::media::ToHost) {
        self.host.media(m)
    }
    fn frontend_action(&mut self, m: starcore::terminal_graphics::frontend_actions::ToHost) {
        self.host.frontend_action(m)
    }
    fn media_chunks(&mut self) -> Vec<starcore::terminal_graphics::protocol::ServerMessage> {
        self.host.media_chunks()
    }
    fn lossless_canvas(&self, stream: &str) -> bool {
        self.host.lossless_canvas(stream)
    }
    fn live_frames(&mut self) -> Vec<starcore::terminal_graphics::live_canvas::Update> {
        self.host.live_frames()
    }
    fn effects(&mut self) -> Vec<starcore::terminal_graphics::protocol::ServerMessage> {
        self.host.effects()
    }
    fn failure(&self) -> Option<&str> {
        self.host.failure()
    }
    fn closed(&self) -> bool {
        (self.viewer_owned && self.disconnected) || self.host.closed()
    }
    fn shutdown(&mut self) {
        self.host.shutdown()
    }
}

/// Exercise every query against the Mac, reporting counts only.
fn check(host: &str) -> Result<()> {
    let remote = mac::Remote::new(host);
    let t = std::time::Instant::now();
    let lap = |label: &str, detail: String| println!("{label:<10} {detail:<28} {:>6} ms", t.elapsed().as_millis());
    lap("ssh", format!("{} chars of hostname", remote.hello()?.len()));
    lap("chat.db", format!("{} messages", remote.message_count()?));
    let contacts = remote.contacts()?;
    lap("contacts", format!("{} people", contacts.len()));
    let rows = remote.chats()?;
    let with_preview = rows.iter().filter(|r| !r.preview.is_empty()).count();
    lap("chats", format!("{} rows, {} with preview", rows.len(), with_preview));
    let convos = model::merge(rows, &contacts);
    let named = convos.iter().filter(|c| c.title.chars().any(char::is_alphabetic)).count();
    lap("convos", format!("{} merged, {} named", convos.len(), named));
    if let Some(c) = convos.first() {
        let raw = remote.thread(&c.chat_ids, 400)?;
        let thread = model::build_thread(raw, &contacts);
        let text = thread.iter().filter(|m| !m.text().is_empty()).count();
        lap("thread", format!("{} messages, {} with text", thread.len(), text));
    }
    let photo = convos.iter().take(25).find_map(|c| {
        let raw = remote.thread(&c.chat_ids, 200).ok()?;
        raw.into_iter().rev().flat_map(|m| m.attachments).find(|a| a.is_image() && a.id > 0)
    });
    match photo {
        Some(a) => match remote.image(a.id, 720, false) {
            Ok(jpeg) => {
                let img = starcore::image::load_from_memory(&jpeg)?;
                lap("photo", format!("{} KB jpeg, {}x{}", jpeg.len() / 1024, img.width(), img.height()));
            }
            Err(e) => lap("photo", format!("failed: {e:#}")),
        },
        None => lap("photo", "none in recent threads".into()),
    }
    let video = convos.iter().take(40).find_map(|c| {
        let raw = remote.thread(&c.chat_ids, 300).ok()?;
        raw.into_iter().rev().flat_map(|m| m.attachments).find(|a| a.is_video() && a.id > 0)
    });
    match video {
        Some(a) => match remote.image(a.id, 720, true) {
            Ok(jpeg) => {
                let img = starcore::image::load_from_memory(&jpeg)?;
                lap("poster", format!("{} KB jpeg, {}x{}", jpeg.len() / 1024, img.width(), img.height()));
            }
            Err(e) => lap("poster", format!("failed: {e:#}")),
        },
        None => lap("poster", "no video in recent threads".into()),
    }
    // Link previews and inline replies in recent threads.
    let (mut links, mut pictures, mut videos, mut replies, mut quoted) = (0, 0, 0, 0, 0);
    let mut picture = None;
    for c in convos.iter().take(40) {
        for m in remote.thread(&c.chat_ids, 300).unwrap_or_default() {
            if let Some(l) = &m.link {
                links += 1;
                pictures += usize::from(l.image.is_some());
                videos += usize::from(l.video);
                picture = picture.or(l.image);
            }
            if let Some(r) = &m.reply {
                replies += 1;
                quoted += usize::from(!r.text.is_empty());
            }
        }
    }
    lap("links", format!("{links} previews, {pictures} with a picture, {videos} with video"));
    lap("replies", format!("{replies} replies, {quoted} with the original's text"));
    if let Some(id) = picture {
        match remote.image(id, 720, false) {
            Ok(jpeg) => lap("link picture", format!("{} KB jpeg", jpeg.len() / 1024)),
            Err(e) => lap("link picture", format!("failed: {e:#}")),
        }
    }
    lap("token", format!("{} chars", remote.change_token()?.len()));
    // The setup steps the app runs: agent, keep-awake, reactions, push.
    match remote.install_agent() {
        Ok(agent) => {
            lap("agent", format!("installed, {} char path", agent.len()));
            lap("awake", remote.awake_status().unwrap_or_else(|e| format!("unknown: {e:#}")));
            let mut child = remote.watch(&agent)?;
            let mut out = std::io::BufReader::new(child.stdout.take().context("watch stdout")?);
            let mut line = String::new();
            std::io::BufRead::read_line(&mut out, &mut line)?;
            let kind = line.split_whitespace().next().unwrap_or("nothing").to_string();
            drop(child.stdin.take());
            child.wait().ok();
            lap("push", format!("first line: {kind}"));
        }
        Err(e) => lap("agent", format!("failed: {e:#}")),
    }
    match remote.accessibility() {
        Ok(mac::Access::Allowed) => lap("reactions", "allowed".into()),
        Ok(other) => lap("reactions", format!("off: {}", other.advice())),
        Err(e) => lap("reactions", format!("unknown: {e:#}")),
    }
    Ok(())
}

/// The middle of the list's third row, for a snapshot's menu.
fn menu_row(app: &app::App) -> f32 {
    if app.dock { return draw::DOCK_TOP + draw::DOCK_ROW * 0.5; }
    draw::list_top(app.pins_shown()) + draw::ROW_H * 2.5
}

#[test]
fn dock_controller_stacks_at_every_width_and_standalone_keeps_sidebar() {
    use starcore::terminal_graphics::{session::Controller, Viewport};
    for dock in [false, true] {
        let mut app = app::tests::demo();
        app.graphical = true;
        app.dock = dock;
        let mut shell = Shell { host: Host::new(app, theme().unwrap()).unwrap(), viewer_owned: false, disconnected: false };
        for (w, h) in [(729, 2124), (390, 540), (1500, 900)] {
            if !dock && w < 700 { continue; }
            shell.scene(Viewport { width: w, height: h, columns: (w / 8) as u16, rows: (h / 24) as u16, generation: 1 });
            assert!(shell.failure().is_none(), "{:?}", shell.failure());
            let app = shell.host.app();
            let [x, y, width, height] = app.thread_area.unwrap();
            let [cx, cy, cw, ch] = app.composer_area.unwrap();
            let [lx, ly, lw, lh] = app.chats_area.unwrap();
            if dock {
                assert_eq!((x, width), (cx, cw));
                assert_eq!((x, width), (lx, lw));
                assert_eq!(cy, y + height);
                assert_eq!(ly, cy + ch);
                assert!(lh >= 112 && lh <= 264);
                assert!(app.handle_zone().is_none());
                let footer = shell.host.frame().unwrap().get(&Id::from("footer")).unwrap();
                assert_eq!(footer.area.height, 40);
            } else {
                assert!(lx + lw <= x && app.handle_zone().is_some());
            }
        }
    }
}
