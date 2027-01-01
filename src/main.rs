mod config;
mod demo;
mod direct;
mod editor;
mod identity;
mod inbox;
mod input;
mod model;
#[cfg(feature = "native")]
mod native;
mod reactions;
mod service;
mod transport;
mod ui;
mod wire;
mod workspace;
use clap::Parser;
use config::{Args, Theme};
use crossterm::{
    cursor::Show,
    event::{
        self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind,
        KeyModifiers,
    },
    execute,
    terminal::{self, EnterAlternateScreen, LeaveAlternateScreen},
};
use model::{Action, App, Effect, Mode, Room};
use ratatui::{Terminal, backend::CrosstermBackend};
use std::{
    io::{self, IsTerminal, Write},
    process::ExitCode,
    time::{Duration, Instant},
};
use transport::{Client, Data, Failure, Job, Pool};

struct Screen;
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = execute!(
            io::stdout(),
            DisableBracketedPaste,
            LeaveAlternateScreen,
            Show
        );
        let _ = terminal::disable_raw_mode();
    }
}
#[derive(Default)]
struct Controller {
    app: App,
    pool: Pool,
    client: Option<Client>,
    started: u64,
}
impl Controller {
    fn launch(&mut self, job: Job, now: u64) {
        let key = self.app.room().key.clone();
        if let Some(c) = &self.client
            && let Err(f) = self.pool.start(c, key, self.app.generation, job.clone())
        {
            if let Job::Write { attempt, rev, .. } = job {
                self.app
                    .active()
                    .finish(attempt, rev, Err(Failure::Unavailable))
            } else if matches!(job, Job::Reaction { .. }) {
                self.app.active().reaction_pending = false;
                self.app.note = "Reaction could not start".into();
            } else {
                self.app.retry_later(now, 0, f)
            }
        }
    }
    fn connect(&mut self, now: u64) {
        self.pool.cancel_reads();
        self.app.generation += 1;
        self.app.retry = None;
        self.app.history_due = (!self.app.native).then_some(now + 15_000);
        self.app.note.clear();
        self.started = now;
        if self.app.demo {
            self.app.state = "live";
            return;
        }
        self.app.state = "connecting";
        self.app.active().me.clear();
        self.app.active().member_id.clear();
        self.app.active().nick.clear();
        if self.app.native {
            self.launch(Job::SelfId, now);
            self.launch(Job::History(self.app.room().clock), now);
            return;
        }
        for job in [
            Job::Stream,
            Job::SelfId,
            Job::Members,
            Job::History(self.app.room().clock),
        ] {
            self.launch(job, now)
        }
    }
    fn tick(&mut self, now: u64) -> bool {
        let mut dirty = false;
        if self.app.demo {
            if self.app.gap && now >= self.started + 1200 {
                dirty = true;
                self.app.gap = false;
                self.app
                    .simulate("Recovered from history during the gap.", false, None);
                self.app.state = "live"
            }
            return dirty;
        }
        for e in self.pool.poll() {
            dirty = true;
            self.app.receive(e, now, fastrand::u64(..))
        }
        if !self.app.outdated && self.pool.outdated() {
            self.app.outdated = true;
            dirty = true;
        }
        if self.app.retry.is_some_and(|t| now >= t) {
            dirty = true;
            self.connect(now)
        }
        if self.app.state == "live" && now > self.started + 60000 {
            self.app.attempts = 0
        }
        if !self.pool.history_busy()
            && self.app.retry.is_none()
            && self.app.state != "unavailable"
            && self.app.history_due.is_some_and(|t| now >= t)
        {
            self.app.history_due = None;
            self.launch(Job::History(self.app.room().clock), now);
            dirty = true;
        }
        dirty
    }
    fn act(&mut self, a: Action, now: u64) -> bool {
        if matches!(a, Action::Drop) && self.app.demo {
            self.started = now
        }
        match self.app.reduce(a) {
            Effect::Exit => return true,
            Effect::Connect => {
                self.app.gap = false;
                self.connect(now)
            }
            Effect::Send(Job::Write {
                attempt,
                rev,
                body,
                parent,
                ..
            }) if self.app.demo => {
                self.app.simulate(&body, true, parent);
                let id = self.app.serial.to_string();
                self.app
                    .active()
                    .finish(attempt, rev, Ok(Data::Accepted(id)));
                self.app.active().pick(usize::MAX, true)
            }
            Effect::Send(job) => self.launch(job, now),
            Effect::None => (),
        }
        false
    }
}
fn run(args: Args, theme: Theme, client: Option<Client>) -> Result<(), String> {
    let mut app = if args.demo {
        App::demo()
    } else {
        App {
            allow: args.allow_argv,
            allow_reactions: args.allow_reactions,
            ..Default::default()
        }
    };
    let mut pool = Pool::default();
    let mut dm_stdin = false;
    if let Some(c) = &client {
        app.native = args.transport == "native";
        if app.native {
            #[cfg(feature = "native")]
            println!("{}", native::CAPS);
        } else {
            c.check()?;
        }
        println!(
            "River profile  {}\nNode  {}\nReads may publish migrations or repair identity.",
            editor::label(&c.dir),
            editor::label(&c.url)
        );
        if args.allow_reactions || args.allow_argv {
            println!("Room reactions enabled. The emoji is visible in process arguments.");
        }
        if args.allow_dm_argv {
            println!("Private DM compatibility mode. Bodies may be visible in process arguments.")
        }
        if args.allow_argv {
            println!("Writes enabled. Message text is visible in process arguments.")
        }
        if matches!(
            args.command,
            Some(identity::Command::Identity(
                identity::Operation::Backup { .. }
            ))
        ) {
            println!("{}", identity::WARNING)
        }
        if matches!(
            args.command,
            Some(identity::Command::Identity(
                identity::Operation::Restore { .. }
            ))
        ) {
            println!(
                "Import contacts the node and adds a room to this profile. Prefer a fresh profile."
            )
        }
        print!("Open this profile? [y/N] ");
        io::stdout().flush().map_err(|_| "stdout closed")?;
        let mut line = String::new();
        io::stdin()
            .read_line(&mut line)
            .map_err(|_| "stdin closed")?;
        if !line.trim().eq_ignore_ascii_case("y") {
            return Ok(());
        }
        if app.native {
            #[cfg(feature = "native")]
            {
                pool = Pool::native(native::Scope::checked(&args, c)?);
            }
            app.protected = [true, false];
        } else {
            let service = service::Service {
                client: c,
                stop: Default::default(),
            };
            if let Some(identity::Command::Identity(op)) = &args.command {
                if matches!(op, identity::Operation::Restore { .. })
                    && args.river_config_dir.is_none()
                    && args.profile.is_none()
                {
                    return Err(
                        "Specify --river-config-dir explicitly before identity restore".into(),
                    );
                }
                println!("{}", service.identity(op)?.text);
                return Ok(());
            }
            dm_stdin = service.supports("dm", "send");
            app.protected = [
                service.supports("message", "send"),
                service.supports("message", "reply"),
            ];
        }
        pool.start(c, String::new(), 0, Job::Rooms)
            .map_err(|_| "Cannot start riverctl. Run tributary --doctor")?;
    }
    terminal::enable_raw_mode().map_err(|_| "Cannot enter raw mode")?;
    let _guard = Screen;
    execute!(io::stdout(), EnterAlternateScreen, EnableBracketedPaste)
        .map_err(|_| "Cannot enter terminal")?;
    let mut term =
        Terminal::new(CrosstermBackend::new(io::stdout())).map_err(|_| "Cannot open terminal")?;
    let clock = Instant::now();
    let mut ctl = Controller {
        app,
        pool,
        client,
        started: 0,
    };
    let mut desk = workspace::Workspace::new(
        args.allow_dm_argv,
        dm_stdin,
        args.river_config_dir.is_some() || args.profile.is_some(),
    );
    let mut ready = false;
    let mut dirty = true;
    let mut painted_connection = None;
    loop {
        let now = clock.elapsed().as_millis() as u64;
        if !ready {
            if let Some(e) = ctl.pool.poll().pop() {
                match e.result {
                    Ok(Data::Rooms(rooms)) => {
                        ctl.app.rooms = rooms
                            .into_iter()
                            .map(|r| Room::new(r.owner_key, &r.name))
                            .collect();
                        if ctl.app.rooms.is_empty() {
                            ctl.app.rooms.push(Room::default());
                            desk.identity();
                        }
                    }
                    Err(Failure::Timeout) => {
                        return Err("Room list timed out. Check the node URL.".into());
                    }
                    _ if ctl.app.native => {
                        return Err("Native room unavailable. Check the lab node, profile, owner and member keys.".into());
                    }
                    _ => return Err("Room list failed. Check riverctl and profile.".into()),
                }
            }
            if !ctl.app.rooms.is_empty() {
                if let Some(k) = &args.room {
                    ctl.app.open = ctl
                        .app
                        .rooms
                        .iter()
                        .position(|r| r.key == *k)
                        .ok_or("Owner key missing from this profile")?;
                    ctl.app.highlight = ctl.app.open
                }
                if !ctl.app.room().key.is_empty() {
                    ctl.connect(now);
                }
                dirty = true;
                ready = true
            }
        }
        if ready {
            if !ctl.app.room().key.is_empty() {
                dirty |= ctl.tick(now)
            }
            dirty |= desk.tick(&mut ctl, now);
        }
        if dirty {
            dirty = false;
            // SSH or a tunnel supervisor can print to the same TTY and scroll
            // the screen behind Ratatui's back. Invalidate its cached cells
            // on connection transitions, including retries within one frame.
            let connection = (ctl.app.generation, ctl.app.state);
            if painted_connection != Some(connection) {
                term.clear().map_err(|_| "Terminal clear failed")?;
                painted_connection = Some(connection);
            }
            term.draw(|f| {
                if ready {
                    desk.render(&mut ctl, f, theme);
                } else {
                    f.render_widget(
                        ratatui::widgets::Paragraph::new("Loading River rooms   q quit"),
                        f.area(),
                    )
                }
            })
            .map_err(|_| "Terminal draw failed")?;
        }
        if event::poll(Duration::from_millis(80)).map_err(|_| "Terminal closed")? {
            dirty = true;
            let event = event::read().map_err(|_| "Terminal closed")?;
            if matches!(event, Event::Key(k) if k.kind == KeyEventKind::Press
                && k.code == KeyCode::Char('l') && k.modifiers == KeyModifiers::CONTROL)
            {
                painted_connection = None;
                continue;
            }
            if desk.panel() {
                if desk.panel_event(&mut ctl, event, now) {
                    break;
                }
                continue;
            }
            let view = desk.view(&ctl);
            let a = match event {
                Event::Key(k) if k.kind == KeyEventKind::Press => input::action(k, view.mode),
                Event::Paste(s)
                    if matches!(
                        view.mode,
                        Mode::Compose | Mode::Search | Mode::Switch | Mode::MemberSearch
                    ) =>
                {
                    Action::Paste(s)
                }
                _ => continue,
            };
            let a = if let Action::Page(d) = a
                && ready
                && view.mode == Mode::Normal
                && !view.room_focus
                && !desk.navigating()
            {
                ui::page(
                    view,
                    term.size().map_err(|_| "Terminal closed")?.width,
                    d,
                    theme,
                )
            } else {
                a
            };
            if !ready {
                if matches!(a, Action::Quit | Action::Exit) {
                    break;
                }
            } else if desk.act(&mut ctl, a, now) {
                break;
            }
        }
    }
    Ok(())
}
fn start() -> Result<(), String> {
    let mut args = Args::parse();
    if let Some(shell) = &args.completions {
        use clap::CommandFactory;
        use clap_complete::{Generator, Shell};
        let generator: &dyn Generator = match shell.as_str() {
            "nushell" => &clap_complete_nushell::Nushell,
            "fish" => &Shell::Fish,
            "zsh" => &Shell::Zsh,
            "powershell" => &Shell::PowerShell,
            "elvish" => &Shell::Elvish,
            _ => &Shell::Bash,
        };
        let mut cmd = Args::command().bin_name("tributary");
        cmd.build();
        return generator
            .try_generate(&cmd, &mut io::stdout())
            .map_err(|_| "Could not write completions".into());
    }
    if std::env::args_os().len() == 1 && io::stdin().is_terminal() && io::stdout().is_terminal() {
        println!(
            "Tributary   •   River in your terminal\n\n  Enter   Explore the offline demo with Alice and Bob\n  l       Live River using riverctl 0.2.38 and a running Freenet node\n  q       Quit\n\nIn chat, Space finds a room, m opens members and ? shows keys.\nSetup and recovery   https://tributary.getmoist.dev/"
        );
        print!("Choose [demo/l/q] ");
        io::stdout().flush().map_err(|_| "stdout closed")?;
        let mut answer = String::new();
        if io::stdin()
            .read_line(&mut answer)
            .map_err(|_| "stdin closed")?
            == 0
        {
            return Ok(());
        }
        match answer.trim() {
            "" | "demo" => args.demo = true,
            "l" | "live" => (),
            _ => return Ok(()),
        }
    }
    if args.command.is_some() && (args.demo || args.doctor || args.room.is_some()) {
        return Err("Use identity separately from --demo, --doctor and startup --room".into());
    }
    let (theme, client) = config::load(&args)?;
    if !args.demo && args.transport == "native" {
        #[cfg(not(feature = "native"))]
        return Err(
            "Native lab unavailable. Build with --features native or use --transport cli".into(),
        );
        #[cfg(feature = "native")]
        {
            if args.doctor {
                if args.probe {
                    return Err("Use --transport cli for --probe".into());
                }
                println!("{}", native::CAPS);
                return Ok(());
            }
            if let Some(mode) = &args.lab {
                return native::run_lab(mode, &args, client.as_ref().unwrap());
            }
            if args.command.is_some()
                || args.allow_argv
                || args.allow_reactions
                || args.allow_dm_argv
                || args.riverctl.is_some()
            {
                return Err("Identity, riverctl and argv modes require --transport cli".into());
            }
        }
    } else if args.lab.is_some() || args.member.is_some() {
        return Err("--member and --lab require --transport native in an isolated lab".into());
    }
    if args.doctor {
        let c = client.unwrap();
        println!(
            "Profile {}\nNode {}",
            editor::label(&c.dir),
            editor::label(&c.url)
        );
        println!(
            "cli • room history, streams, identity, DMs and invites • stdin support checked on open"
        );
        let version = c.check()?;
        if args.probe {
            c.probe()?;
            println!("riverctl {version} • WebSocket connected • room access untested");
        } else {
            println!("riverctl {version} • offline check • add --probe to test the node");
        }
        return Ok(());
    }
    if args.command.is_none() && (!io::stdin().is_terminal() || !io::stdout().is_terminal()) {
        return Err("Use an interactive terminal. Try tributary --demo or --help.".into());
    }
    run(args, theme, client)
}
fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(s) => {
            eprintln!("tributary: {s}");
            ExitCode::FAILURE
        }
    }
}
#[cfg(test)]
mod tests;
