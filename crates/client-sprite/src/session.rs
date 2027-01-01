//! The private host owns its save. A socket session is the only path from
//! observations to the game, even when both run in one Android activity.
use crate::{
    game::*,
    shared::{
        embedded,
        local_host::{self, SavedGame, ScenarioChoice, Started},
        net::{Event, Network},
    },
    Error,
};
use std::{net::SocketAddr, path::PathBuf, thread::JoinHandle};
use tor_protocol::ActorId;
use tor_server::in_process::Host;

#[derive(Default)]
pub struct Options {
    pub data: PathBuf,
    pub address: Option<SocketAddr>,
    pub actor: u64,
    pub watch: bool,
    pub touch: bool,
    pub scenario: Option<String>,
    pub seed: Option<u64>,
    pub probe: Option<PathBuf>,
    pub size: Option<(u32, u32)>,
}
impl Options {
    #[cfg(not(target_os = "android"))]
    pub fn parse() -> Result<Self, Error> {
        let home = std::env::var_os("LOCALAPPDATA")
            .or_else(|| std::env::var_os("XDG_DATA_HOME"))
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".local/share")))
            .unwrap_or(std::env::current_dir()?);
        let mut options = Self {
            actor: 1,
            data: home.join("ThresholdsOfRuin/Sprites"),
            ..Self::default()
        };
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            let mut value = || {
                args.next()
                    .ok_or_else(|| format!("Missing value for {arg}"))
            };
            match arg.as_str() {
                "--data" => options.data = value()?.into(),
                "--connect" => options.address = Some(value()?.parse()?),
                "--actor" => options.actor = value()?.parse()?,
                "--observe" => options.watch = true,
                "--touch-controls" => options.touch = true,
                "--scenario" => options.scenario = Some(value()?),
                "--seed" => options.seed = Some(value()?.parse()?),
                "--probe" => options.probe = Some(value()?.into()),
                "--size" => {
                    let text = value()?;
                    let (x, y) = text.split_once('x').ok_or("Use WIDTHxHEIGHT")?;
                    options.size = Some((x.parse()?, y.parse()?));
                }
                "--help" | "-h" => {
                    println!("Thresholds of Ruin | Sprites\n\nLaunch without options for standalone play.\n  --scenario ID [--seed NUMBER]   Start a fresh adventure\n  --data PATH                     Use this private directory for saves\n  --touch-controls                Show the eight-way movement pad\n  --size WIDTHxHEIGHT             Starting window size\n  --connect IP:PORT [--actor N] [--observe]   Join a loopback server using TOR_SERVER_TOKEN\n  --probe DIRECTORY               Local frame evidence for native acceptance\n\nSee crates/client-sprite/README.md.");
                    std::process::exit(0)
                }
                _ => return Err(format!("Unknown option {arg}").into()),
            }
        }
        if options.seed.is_some() && options.scenario.is_none() {
            return Err("--seed requires --scenario".into());
        }
        if options.address.is_some() && options.scenario.is_some() {
            return Err("Choose a local game or a connection.".into());
        }
        if options.address.is_none() && (options.watch || options.actor != 1) {
            return Err("--observe and --actor require --connect".into());
        }
        if options.address.is_some_and(|addr| !addr.ip().is_loopback()) {
            return Err("Only loopback connections are supported.".into());
        }
        Ok(options)
    }
}
type Work<T> = JoinHandle<Result<T, String>>;

fn finish<T>(job: Work<T>) -> Result<T, String> {
    job.join()
        .unwrap_or_else(|_| Err("Background task interrupted".into()))
}
fn close(mut connection: Option<Network>, server: Option<Started>) -> Result<(), String> {
    let saved = connection.as_mut().map_or(Ok(()), Network::shutdown);
    let stopped = server.map_or(Ok(()), |s| s.host.shutdown());
    saved.and(stopped)
}

#[derive(Default)]
pub struct Session {
    root: PathBuf,
    scenarios: Vec<ScenarioChoice>,
    saves: Vec<SavedGame>,
    starting: Option<Work<Started>>,
    character: Option<u64>,
    closing: Option<Work<()>>,
    host: Option<Started>,
    network: Option<Network>,
    pub quit: bool,
    exit_after_close: bool,
}
impl Session {
    /// Open an external loopback session with a credential owned by the caller.
    /// A window reads its credential from the environment; a headless host
    /// can supply the private token directly without changing process state.
    pub fn join(opts: &Options, token: String) -> Result<(Self, Game), Error> {
        let address = opts.address.ok_or("A loopback address is required.")?;
        if !address.ip().is_loopback() {
            return Err("Only loopback connections are supported.".into());
        }
        let s = Self {
            root: opts.data.clone(),
            network: Some(Network::start(
                address,
                token,
                ActorId(opts.actor),
                opts.watch,
            )),
            ..Self::default()
        };
        let mut g = Game {
            touch: opts.touch,
            external: true,
            ..Game::default()
        };
        g.open(Page::Opening);
        g.title = "Joining adventure".into();
        g.message = "Finding your character…".into();
        Ok((s, g))
    }

    pub fn launch(opts: &Options) -> Result<(Self, Game), Error> {
        if opts.address.is_some() {
            let token = std::env::var("TOR_SERVER_TOKEN")
                .map_err(|_| "Set TOR_SERVER_TOKEN to join your game.")?;
            return Self::join(opts, token);
        }
        let mut s = Self {
            root: opts.data.clone(),
            ..Self::default()
        };
        let mut g = Game {
            touch: opts.touch,
            ..Game::default()
        };
        let root = s.root.join("scenarios");
        let installed = embedded::install_scenarios(&root)?;
        s.scenarios = local_host::discover_scenarios(&root);
        s.scenarios.retain(|p| installed.contains(&p.path));
        let priority = [
            "rogue",
            "rogue-tutorial",
            "sunken-wilds",
            "peaceful-menagerie",
            "understone-passage",
            "haunted-chapel",
            "rogue-exploration",
        ];
        s.scenarios.sort_by_key(|p| {
            priority
                .iter()
                .position(|&id| id == p.id)
                .unwrap_or(priority.len())
        });
        g.scenarios = s.scenarios.iter().map(|p| p.id.clone()).collect();
        s.refresh(&mut g);
        if let Some(id) = &opts.scenario {
            let i = g
                .scenarios
                .iter()
                .position(|x| x == id)
                .ok_or("Unknown adventure")?;
            s.apply(
                &mut g,
                Effect::Start(i, opts.seed.unwrap_or_else(local_host::random_seed)),
                0,
            )
        }
        Ok((s, g))
    }
    fn refresh(&mut self, g: &mut Game) {
        self.saves = local_host::list_saves(&self.root.join("saves"))
            .into_iter()
            .filter(|s| s.sidecar.is_some())
            .collect();
        if let Some(i) =
            crate::last_game::previous(&self.root, self.saves.iter().map(|s| s.save.as_path()))
        {
            self.saves[..=i].rotate_right(1);
        }
        g.saves = self
            .saves
            .iter()
            .map(|s| {
                let meta = s.sidecar.as_ref().unwrap();
                SaveSummary {
                    name: {
                        let title = scenario_name(&meta.scenario);
                        if Adventurer::available(&meta.scenario) {
                            let role = if meta.character == Some(2) {
                                Adventurer::Mage
                            } else {
                                Adventurer::Warrior
                            };
                            format!("{} · {}", title, role.name())
                        } else {
                            title
                        }
                    },
                    saved_at: local_host::calendar(s.modified),
                    seed: meta.seed,
                }
            })
            .collect();
    }
    pub fn apply(&mut self, g: &mut Game, effect: Effect, now: u64) {
        match effect {
            Effect::Start(i, seed) => {
                let spec = self.scenarios[i].clone();
                let character = g.adventurer.for_scenario(&spec.id);
                self.character = character;
                let root = self.root.join("saves");
                g.title = scenario_name(&spec.id);
                g.message = "Lighting the lanterns…".into();
                g.open(Page::Opening);
                self.starting = Some(std::thread::spawn(move || {
                    local_host::new_game_as(
                        &spec,
                        seed,
                        &root,
                        character,
                        Host::start_with_travel_pictures,
                    )
                    .map_err(|e| e.to_string())
                }));
            }
            Effect::Load(i) => {
                let save = self.saves[i].clone();
                self.character = save.sidecar.as_ref().and_then(|meta| meta.character);
                let root = self.root.join("scenarios");
                g.title = g.saves[i].name.clone();
                g.message = "Retracing your steps…".into();
                g.open(Page::Opening);
                self.starting = Some(std::thread::spawn(move || {
                    local_host::resume_with(&save, &root, Host::start_with_travel_pictures)
                        .map_err(|e| e.to_string())
                }));
            }
            Effect::Send(input) => {
                if let Some(net) = &mut self.network {
                    if let Some(view) = g.view.as_deref() {
                        g.board.intend(view, &input.command);
                    }
                    if let Err(error) = net.try_command(*input) {
                        if g.filters.waiting {
                            g.filters.waiting = false;
                            g.ready = true;
                        }
                        g.action_refused(Refusal::Other(error), now);
                    }
                }
            }
            Effect::Leave(quit) => {
                if self.network.is_none() {
                    self.quit = quit;
                    return;
                }
                self.exit_after_close = quit;
                let (net, host) = (self.network.take(), self.host.take());
                g.open(Page::Saving);
                g.title = if g.view.as_ref().is_some_and(|v| v.has_control) {
                    "Saving adventure"
                } else {
                    "Leaving adventure"
                }
                .into();
                g.message = "Closing your journal…".into();
                self.closing = Some(std::thread::spawn(move || close(net, host)));
            }
            Effect::None => {}
        }
    }
    fn reset(&mut self, g: &mut Game) {
        *g = Game {
            touch: g.touch,
            external: g.external,
            scenarios: std::mem::take(&mut g.scenarios),
            ..Game::default()
        };
        self.refresh(g)
    }
    fn failure(&mut self, g: &mut Game, diagnostic: &str, save: bool) {
        eprintln!("Sprite session: {diagnostic}");
        self.reset(g);
        g.open(Page::Error);
        g.title = if save {
            "Save unconfirmed"
        } else {
            "Adventure unavailable"
        }
        .into();
        g.message = if save {
            "Check your last saved adventure before continuing."
        } else if g.external {
            "The adventure could not be reached. Check that the game is running, then join again."
        } else {
            "This adventure could not be opened. Try another or return to the title."
        }
        .into();
    }
    /// Drain only a bounded batch. In particular, a view is never permission
    /// to send another intention. Ready arrives after the preceding pictures.
    pub fn poll(&mut self, g: &mut Game, now: u64) -> bool {
        if self.closing.as_ref().is_some_and(|job| job.is_finished()) {
            match finish(self.closing.take().unwrap()) {
                Err(error) => self.failure(g, &error, true),
                Ok(()) if self.exit_after_close => self.quit = true,
                Ok(()) => self.reset(g),
            }
            return true;
        }
        if self.starting.as_ref().is_some_and(|job| job.is_finished()) {
            match finish(self.starting.take().unwrap()) {
                Err(error) => self.failure(g, &error, false),
                Ok(started) => {
                    self.network = Some(Network::open(
                        started.host.address(),
                        started.token.clone(),
                        ActorId(self.character.take().unwrap_or(1)),
                        false,
                        true,
                    ));
                    self.host = Some(started);
                    g.message = "Opening the door…".into()
                }
            }
            return true;
        }
        let Some(net) = &mut self.network else {
            return false;
        };
        // Consume at most one beat while it is being presented. The bounded
        // channel keeps the following steps and Ready in their original order.
        if matches!(g.page, Page::Field | Page::Finale(_)) && g.board.presenting(now) {
            return false;
        }
        let events = net.frame_events();
        let mut changed = false;
        for event in events {
            match event {
                Event::View(v) => {
                    if g.view.is_none() {
                        // A failed attempt to open a save must not displace Continue.
                        if let Some(host) = &self.host {
                            if let Err(error) = crate::last_game::remember(&self.root, &host.save) {
                                eprintln!("Could not remember the last adventure: {error}");
                            }
                        } else if g.external {
                            g.title = if v.has_control {
                                "Adventure"
                            } else {
                                "Watching"
                            }
                            .into();
                        }
                    }
                    g.receive(v, now)
                }
                Event::AutoPickup { revision, applied } => g.pickup_reply(revision, applied, now),
                Event::Arrived(receipt) => {
                    g.board.clear_intent();
                    let next = g.finish_arrival(receipt, now);
                    self.apply(g, next, now);
                }
                Event::Ready => {
                    g.board.clear_intent();
                    let next = g.finish_input(now);
                    self.apply(g, next, now);
                }
                Event::Delayed(reason) => g.delayed(reason),
                Event::JourneyDelayed => g.journey_delayed(),
                Event::PictureDelayed => g.picture_delayed(),
                Event::StorageWarning(reason) => {
                    eprintln!("Saving: {reason}");
                    g.storage_warning(&reason, now)
                }
                Event::SaveRefused(reason) => {
                    eprintln!("Action: {reason}");
                    g.action_refused(Refusal::Saving, now)
                }
                Event::Status(reason) => {
                    eprintln!("Action: {reason}");
                    g.action_refused(Refusal::Other(&reason), now)
                }
                Event::Fatal(reason) => {
                    let was_playing = g.view.is_some();
                    let result = close(self.network.take(), self.host.take());
                    self.failure(g, &result.err().unwrap_or(reason), was_playing);
                    return true;
                }
                Event::Projectile(prompt) => g.projectile(prompt.map(|p| Shot {
                    items: p.items,
                    ammunition: p.choosing_ammo,
                    range: p.range,
                    aiming: p.aiming,
                    next: p.next,
                    previous: p.previous,
                })),
                Event::Advancement(data) => {
                    if !g.advancement_page(*data) {
                        continue;
                    }
                }
                Event::Charts(reading) => {
                    if !g.chart_page(reading) {
                        continue;
                    }
                }
            }
            changed = true;
        }
        changed
    }
    pub fn shutdown(&mut self) -> Result<(), String> {
        if let Some(job) = self.closing.take() {
            return finish(job);
        }
        if let Some(job) = self.starting.take() {
            self.host = Some(finish(job)?)
        }
        close(self.network.take(), self.host.take())
    }
}
