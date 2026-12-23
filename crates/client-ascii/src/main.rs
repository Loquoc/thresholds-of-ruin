mod capture;
#[cfg(test)]
#[path = "../../protocol/tests/support/fixture.rs"]
mod fixture;
mod native_report;
mod native_window;
mod network;

use native_window::NativeWindow;
use network::{Command, Event, Network};
use std::{
    io::{self, BufRead, Write},
    net::SocketAddr,
    path::PathBuf,
    sync::mpsc,
    time::{Duration, Instant},
};
use tor_client_ascii::{
    render::{Canvas, HEIGHT, WIDTH},
    App, ClosePrompt, Effect, Input, Key, RogueQuitPrompt,
};
use tor_protocol::ActorId;
use winit::keyboard::KeyCode as NativeKey;

type Error = Box<dyn std::error::Error + Send + Sync>;
/// Supported non-numpad defaults from NetHack's official Commands section:
/// https://nethack.org/v500/Guidebook.html (also present in the 3.6.7 guide).
/// TOR-only commands live in `#`; unsupported NetHack letters never fall back
/// to an unrelated lowercase action.
fn native_key_with_modifiers(key: NativeKey, shift: bool, ctrl: bool) -> Option<Key> {
    if ctrl {
        return match key {
            NativeKey::KeyP => Some(Key::MessageLog),
            NativeKey::KeyX => Some(Key::Stats),
            NativeKey::KeyO => Some(Key::Places),
            _ => None,
        };
    }
    if shift {
        return match key {
            NativeKey::Comma => Some(Key::Ascend),
            NativeKey::Period => Some(Key::Descend),
            NativeKey::Slash => Some(Key::Help),
            NativeKey::Digit2 => Some(Key::ToggleAutoPickup),
            NativeKey::KeyO => Some(Key::PickupOptions),
            NativeKey::Digit3 => Some(Key::Commands),
            NativeKey::ArrowUp | NativeKey::KeyK => Some(Key::RunUp),
            NativeKey::ArrowDown | NativeKey::KeyJ => Some(Key::RunDown),
            NativeKey::ArrowLeft | NativeKey::KeyH => Some(Key::RunLeft),
            NativeKey::ArrowRight | NativeKey::KeyL => Some(Key::RunRight),
            NativeKey::KeyY => Some(Key::RunNorthWest),
            NativeKey::KeyU => Some(Key::RunNorthEast),
            NativeKey::KeyB => Some(Key::RunSouthWest),
            NativeKey::KeyN => Some(Key::RunSouthEast),
            NativeKey::KeyG => Some(Key::RunPrefix),
            NativeKey::KeyP => Some(Key::PutOn),
            NativeKey::KeyR => Some(Key::RemoveAccessory),
            NativeKey::KeyS => Some(Key::SaveQuit),
            NativeKey::KeyT => Some(Key::TakeOff),
            NativeKey::KeyW => Some(Key::Wear),
            NativeKey::KeyZ => Some(Key::Abilities),
            // Modifiers do not change these non-character controls.
            NativeKey::Space
            | NativeKey::Enter
            | NativeKey::Escape
            | NativeKey::Backspace
            | NativeKey::Tab
            | NativeKey::PageUp
            | NativeKey::PageDown
            | NativeKey::F1
            | NativeKey::F2
            | NativeKey::F3
            | NativeKey::F4
            | NativeKey::F5
            | NativeKey::F6
            | NativeKey::F7
            | NativeKey::F8
            | NativeKey::F9
            | NativeKey::F10
            | NativeKey::F11
            | NativeKey::F12 => native_key(key),
            _ => None,
        };
    }
    native_key(key)
}

/// Brackets retain their existing private-report pagination meaning, not a
/// global pace shortcut. Unsupported Meta/Alt commands must not act as letters.
fn native_input_key(
    key: NativeKey,
    shift: bool,
    ctrl: bool,
    alt: bool,
    strike_detail: bool,
) -> Option<Key> {
    if alt {
        return None;
    }
    if strike_detail && !shift && !ctrl {
        match key {
            NativeKey::BracketLeft => return Some(Key::Slower),
            NativeKey::BracketRight => return Some(Key::Faster),
            _ => {}
        }
    }
    native_key_with_modifiers(key, shift, ctrl)
}

const LETTER_KEYS: [NativeKey; 26] = [
    NativeKey::KeyA,
    NativeKey::KeyB,
    NativeKey::KeyC,
    NativeKey::KeyD,
    NativeKey::KeyE,
    NativeKey::KeyF,
    NativeKey::KeyG,
    NativeKey::KeyH,
    NativeKey::KeyI,
    NativeKey::KeyJ,
    NativeKey::KeyK,
    NativeKey::KeyL,
    NativeKey::KeyM,
    NativeKey::KeyN,
    NativeKey::KeyO,
    NativeKey::KeyP,
    NativeKey::KeyQ,
    NativeKey::KeyR,
    NativeKey::KeyS,
    NativeKey::KeyT,
    NativeKey::KeyU,
    NativeKey::KeyV,
    NativeKey::KeyW,
    NativeKey::KeyX,
    NativeKey::KeyY,
    NativeKey::KeyZ,
];

/// Windows can deliver text one event pump before the corresponding key edge.
fn deferred_menu_key(
    typed: &str,
    pressed: &[NativeKey],
    is_down: impl FnOnce(NativeKey) -> bool,
) -> Option<NativeKey> {
    let letter = typed.bytes().find(u8::is_ascii_alphabetic)?;
    let key = LETTER_KEYS[usize::from(letter.to_ascii_lowercase() - b'a')];
    (!pressed.contains(&key) && is_down(key)).then_some(key)
}

/// Typed command characters arrive from the native window. Their gameplay aliases
/// (especially j/k navigation and shifted #) must not also edit the menu.
fn command_editor_key(key: NativeKey) -> bool {
    matches!(
        key,
        NativeKey::ArrowUp
            | NativeKey::ArrowDown
            | NativeKey::Enter
            | NativeKey::Escape
            | NativeKey::Backspace
            | NativeKey::Tab
    )
}

fn native_key(key: NativeKey) -> Option<Key> {
    Some(match key {
        NativeKey::KeyA => Key::Apply,
        NativeKey::KeyF => Key::Fire,
        NativeKey::KeyG => Key::RunPrefix,
        NativeKey::KeyM => Key::MoveOnlyPrefix,
        NativeKey::KeyR => Key::Read,
        NativeKey::KeyS => Key::Search,
        NativeKey::KeyT => Key::Throw,
        NativeKey::KeyW => Key::Wield,
        NativeKey::KeyX => Key::SwapWeapon,
        NativeKey::KeyZ => Key::Zap,
        NativeKey::ArrowUp | NativeKey::KeyK => Key::Up,
        NativeKey::ArrowDown | NativeKey::KeyJ => Key::Down,
        NativeKey::ArrowLeft | NativeKey::KeyH => Key::Left,
        NativeKey::ArrowRight | NativeKey::KeyL => Key::Right,
        NativeKey::KeyY => Key::NorthWest,
        NativeKey::KeyU => Key::NorthEast,
        NativeKey::KeyB => Key::SouthWest,
        NativeKey::KeyN => Key::SouthEast,
        NativeKey::Space => Key::Wait,
        NativeKey::Period => Key::Period,
        NativeKey::Comma => Key::Pickup,
        NativeKey::KeyI => Key::Inventory,
        NativeKey::Semicolon | NativeKey::Slash => Key::Look,
        NativeKey::KeyD => Key::Drop,
        NativeKey::KeyQ => Key::Drink,
        NativeKey::KeyE => Key::Eat,
        NativeKey::F6 => Key::Read,
        NativeKey::F12 => Key::Zap,
        NativeKey::KeyO => Key::OpenDoor,
        NativeKey::KeyC => Key::CloseDoor,
        NativeKey::F3 => Key::Control,
        NativeKey::F8 => Key::ResumeIntention,
        NativeKey::F9 => Key::CancelIntention,
        NativeKey::F10 => Key::Advancement,
        NativeKey::F11 => Key::EscapeHold,
        NativeKey::F4 => Key::Note,
        NativeKey::F7 => Key::Wizard,
        NativeKey::F5 => Key::Places,
        NativeKey::Enter => Key::Enter,
        NativeKey::Escape => Key::Escape,
        NativeKey::Backspace => Key::Backspace,
        NativeKey::Tab => Key::Tab,
        NativeKey::F1 => Key::Screenshot,
        NativeKey::F2 => Key::History,
        NativeKey::PageUp => Key::OlderHistory,
        NativeKey::PageDown => Key::RecentHistory,
        _ => return None,
    })
}

fn main() {
    if let Err(error) = run() {
        eprintln!(
            "ASCII client: {}",
            error
                .to_string()
                .chars()
                .flat_map(char::escape_default)
                .collect::<String>()
        );
        std::process::exit(1);
    }
}

enum Reporting {
    None,
    Frames,
    Ready,
}

fn pickup_categories(input: &str) -> Result<Vec<tor_protocol::ItemClass>, Error> {
    let mut categories = Vec::new();
    for name in input.split(',') {
        let class = serde_json::from_value(serde_json::Value::String(name.trim().to_owned()))
            .map_err(|_| format!("Unknown auto-pickup category: {name}"))?;
        if !categories.contains(&class) {
            categories.push(class);
        }
    }
    Ok(categories)
}

fn run() -> Result<(), Error> {
    let mut address: SocketAddr = "127.0.0.1:4000".parse()?;
    let mut actor = ActorId(1);
    let mut observe = false;
    let mut auto_pickup = tor_protocol::AutoPickupPolicy::default();
    let mut bump_attacks = tor_client_ascii::BumpAttacks::Hostile;
    let mut pace_ms = tor_client_ascii::DEFAULT_PACE_MS;
    let mut automation = false;
    let mut report = false;
    let mut report_ready = false;
    let mut capture = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                println!("Z: choose a granted ability (Up/Down selects, Enter confirms, Esc cancels); z: zap a carried device.");
                println!(
                    "Ctrl-X: personal creature stats (Up/Down scroll, PgUp/PgDn page, Esc closes)."
                );
                println!("tor-client-ascii [--connect 127.0.0.1:4000] [--actor 1] [--observe] [--pace 75]\nSet TOR_SERVER_TOKEN to the server token. A native graphical display is required.\nNetHack-style non-numpad keys are case-sensitive. # opens TOR's extended commands, including attack, charts, control/release, report, screenshot and journey pace.\nArrows/hjklyubn: move (Shift runs); g/G then direction: run with TOR stop rules; m then direction: move without bump attacking; </>: up/down; Space or .: wait; ,: pick up; d: drop; w/W/P: wield/wear/put on; T/R: take off/remove accessory; q: drink; e: eat; r: read; z: zap; a: apply portable light; s: search; t/f: throw/fire if granted.\ni: inventory; x: swap with the secondary weapon (#secondary); ; or /: look; ?: help; Ctrl-P: earlier messages; o/c then direction: open/close adjacent door; _: select travel destination (< > jump to stairs); left click: travel; F3: acquire control; #release: release control. F8/F9: resume/cancel queued work. Move after a completed strike to cancel the sequence and step; outstanding recovery is still owed.\nF1: save a screenshot of the current game screen; F7: wizard command editor (wizard accounts); F5/Ctrl-O: remembered places (Up/Down select, Enter rename); F4: note (Tab audience, Enter save, Esc cancel); F2: history (Up/Down scroll, PgUp older, PgDn live); F6/F12: read/zap; F10: advancement; F11: escape a hold.\n#slower/#faster: show journey steps more slowly/quickly (--pace <ms>, default 75); any key during a journey shows the rest at once. [/]: previous/next page only inside strike details.\nEsc: cancel or dismiss, never quit. S or the window close button asks before saving and closing. Relaunch to reconnect after a disconnect.
In a scored Rogue game, #abandon asks before permanently ending the run. Tab switches between end-of-run report panes.\nAuto-pickup is off unless enabled. --auto-pickup <category,category> picks up selected classes after moving (e.g. wand,potion). --recover-own-projectiles separately retrieves only your own shots and throws.
Unsupported NetHack commands (such as force-fight, two-weapon mode and counts) are not implemented.\nProcess tests only: --automation reads JSON input events on stdin and reports presented frames.\n--report-frames reports frames while retaining native keyboard input.\n--report-ready reports only the first connected native presentation.\n--capture <file.ppm> with either diagnostic option saves the last presented framebuffer.");
                return Ok(());
            }
            "--connect" => address = args.next().ok_or("Missing --connect address")?.parse()?,
            "--actor" => actor = ActorId(args.next().ok_or("Missing --actor ID")?.parse()?),
            "--observe" => observe = true,
            "--auto-pickup" => {
                let names = args.next().ok_or("Missing --auto-pickup category list")?;
                auto_pickup.categories = pickup_categories(&names)?;
            }
            "--recover-own-projectiles" => auto_pickup.recover_own = true,
            "--pace" => pace_ms = args.next().ok_or("Missing --pace milliseconds")?.parse()?,
            "--bump-attacks" => {
                bump_attacks = match args.next().as_deref() {
                    Some("hostile") => tor_client_ascii::BumpAttacks::Hostile,
                    Some("any") => tor_client_ascii::BumpAttacks::Any,
                    Some("off") => tor_client_ascii::BumpAttacks::Off,
                    _ => return Err("Use --bump-attacks hostile|any|off".into()),
                }
            }
            "--automation" => {
                automation = true;
                report = true;
            }
            "--report-frames" => report = true,
            "--report-ready" => report_ready = true,
            "--capture" => {
                capture = Some(PathBuf::from(args.next().ok_or("Missing capture path")?))
            }
            _ => return Err(format!("Unknown argument: {arg}").into()),
        }
    }
    if !address.ip().is_loopback() {
        return Err("Only loopback connections are supported".into());
    }
    if capture.is_some() && !report {
        return Err("--capture requires --automation or --report-frames".into());
    }
    let token = std::env::var("TOR_SERVER_TOKEN")
        .map_err(|_| "Set TOR_SERVER_TOKEN before starting the client")?;
    let input = automation.then(automation_input);
    let start_network = || {
        Network::start(
            address,
            token,
            actor,
            network::Startup {
                observe,
                pace: Duration::from_millis(pace_ms),
                auto_pickup,
            },
        )
    };
    let mut app = App::new();
    app.bump_attacks = bump_attacks;
    app.pace_ms = pace_ms;
    let reporting = if report {
        Reporting::Frames
    } else if report_ready {
        Reporting::Ready
    } else {
        Reporting::None
    };
    window_loop(start_network, input, reporting, capture, app)
}

fn automation_input() -> mpsc::Receiver<Result<Input, String>> {
    let (tx, rx) = mpsc::sync_channel(16);
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            let event = line
                .map_err(|e| e.to_string())
                .and_then(|line| serde_json::from_str(&line).map_err(|e| e.to_string()));
            if tx.send(event).is_err() {
                break;
            }
        }
    });
    rx
}

/// Show a reply, or report why it no longer applies.
fn refuse_on_error(app: &mut App, shown: Result<(), String>) {
    if let Err(error) = shown {
        app.refused(error);
    }
}

/// Apply one connection-worker event to the presentation state. Returns
/// whether the connection failed.
fn apply_network_event(app: &mut App, event: Event) -> Result<bool, Error> {
    match event {
        Event::Session {
            role,
            rogue_scoring,
        } => {
            app.role = role;
            app.rogue_scoring_available = rogue_scoring;
        }
        Event::Palette(palette) => app.palette = palette,
        Event::Snapshot(snapshot) => app
            .replace_snapshot(*snapshot)
            .map_err(|e| format!("Invalid presentation snapshot: {e:?}"))?,
        Event::Update(update) => app
            .update(*update)
            .map_err(|e| format!("Invalid presentation update: {e:?}"))?,
        Event::MapMemory(update) => {
            if let Some(state) = app.state.as_mut() {
                state
                    .apply_map_memory_update(*update)
                    .map_err(|e| format!("Invalid presentation map: {e:?}"))?;
            }
        }
        Event::ChartCancelled { query, attempt } => app.chart_cancelled(&query, attempt),
        Event::SavedMapCatalog {
            query,
            attempt,
            result,
        } => {
            app.install_saved_map_catalog(&query, attempt, result);
        }
        Event::ChartPresentation(update) => {
            if app.charts_open {
                app.install_chart_presentation(update);
            }
        }
        Event::CreatureInspection(report) => app.show_inspection(&report)?,
        Event::Discoveries(rows) => {
            app.discovery_scroll = 0;
            app.discovery_rows = Some(
                rows.into_iter()
                    .map(|row| format!("{} -> {}", row.appearance, row.name))
                    .collect(),
            );
            app.status.clear();
        }
        Event::CreatureCatalog(page) => app.show_creature_catalog(&page)?,
        Event::WizardReport(report) => app.show_wizard_report(&report)?,
        Event::ProjectileChoicesSent(id) => {
            let shown = app.bind_projectile_request(&id);
            refuse_on_error(app, shown);
        }
        Event::ProjectileChoices {
            context,
            request_id,
            page,
        } => {
            let shown = app.show_projectile_choices(&context, &request_id, &page);
            refuse_on_error(app, shown);
        }
        Event::WeaponPreviewSent(id) => {
            if app.weapon_confirmation.is_some() {
                {
                    let shown = app.bind_weapon_preview(&id);
                    refuse_on_error(app, shown);
                }
            }
        }
        Event::AbilityWeaponPreview {
            context,
            request_id,
            preview,
        } => {
            let shown = app.show_weapon_preview(&context, &request_id, &preview);
            refuse_on_error(app, shown);
        }
        Event::StrikeQuerySent(id) => app.bind_strike_request(&id),
        Event::OverviewPrepared(revision) => {
            let shown = app.prepare_overview(revision);
            refuse_on_error(app, shown);
        }
        Event::AdvancementQuerySent(id) => {
            let shown = app.bind_advancement_request(&id);
            refuse_on_error(app, shown);
        }
        Event::AdvancementPage {
            context,
            request_id,
            page,
        } => {
            let shown = app.show_advancement_page(&context, &request_id, &page);
            refuse_on_error(app, shown);
        }
        Event::CreatureStrikePage {
            context,
            request_id,
            page,
        } => {
            let shown = app.show_strike_page(&context, &request_id, &page);
            refuse_on_error(app, shown);
        }
        Event::CombatDiagnostics(report) => app.show_combat_diagnostics(&report)?,
        Event::PickupApplied(policy) => app.pickup_applied(policy),
        Event::Status(status) => app.status = status,
        Event::Admission(receipt) => app.note_admission(&receipt),
        Event::InputYield => app.input_yielded(),
        Event::Refused(status) => app.refused(status),
        Event::Ready => app.ready(),
        Event::History(page) => {
            // Open at the newest entries, as the message log does.
            app.history_scroll = tor_client_ascii::history_lines(&page.entries)
                .len()
                .saturating_sub(tor_client_ascii::HISTORY_ROWS);
            app.history_page = Some(page);
        }
        Event::RogueQuit(reply) => match reply {
            network::RogueQuitReply::Confirmed => {
                app.rogue_quit_prompt = RogueQuitPrompt::Finished;
                app.status = "Run abandoned and saved.".into();
            }
            network::RogueQuitReply::Retry(error) => {
                app.rogue_quit_prompt = RogueQuitPrompt::Retry(error);
                app.status = "Quit not confirmed.".into();
            }
            network::RogueQuitReply::Rejected(error) => {
                app.rogue_quit_prompt = RogueQuitPrompt::Hidden;
                app.status = format!("Quit rejected: {error}");
            }
        },
        Event::RoguePage {
            stream,
            branch,
            query,
            result,
        } => {
            app.show_rogue_page(&stream, &branch, query, result);
        }
        Event::CloseConfirmed => unreachable!("The window loop owns exit"),
        Event::CloseFailed(error) => app.close_prompt = ClosePrompt::Failed(error),
        Event::Fatal(error) => {
            if app.close_prompt == ClosePrompt::Saving {
                app.close_prompt = ClosePrompt::Failed(error.clone());
            }
            app.disconnect(error);
            return Ok(true);
        }
    }
    Ok(false)
}

/// Queue a PNG of the frame just presented, bound to its displayed authority.
/// Returns false, after telling the player, when nothing was queued.
fn queue_screenshot(app: &mut App, canvas: &Canvas, network: &Network) -> bool {
    let capture = capture::png_frame(canvas).and_then(|bytes| {
        let state = app.state.as_ref().ok_or("No presented state to capture")?;
        tor_client_common::captures::CapturedAttachment::new(
            state.input_context(),
            state.branch().clone(),
            state.state().snapshot.clone(),
            tor_protocol::AttachmentMediaType::Png,
            bytes,
        )
        .map_err(Into::into)
    });
    let refusal = match capture {
        Ok(capture) => match network.commands.try_send(Command::Capture(capture)) {
            Ok(()) => return true,
            Err(_) => "Screenshot was not queued; try again when connected.".to_owned(),
        },
        Err(error) => format!("Screenshot was not captured: {error}"),
    };
    app.refused(refusal);
    app.ready();
    false
}

/// Per-frame facts the frame report records beside the presentation state.
struct FrameFacts {
    frame: u64,
    presented_unix_ns: u128,
    profile: serde_json::Value,
    window_open: bool,
    input_done: Option<Key>,
    native_input_sequence: Option<u64>,
}

/// The diagnostic report of one presented frame, for process tests and drivers.
fn frame_report(app: &App, facts: FrameFacts) -> serde_json::Value {
    let state = app.state.as_ref();
    let presented = state.map(|state| tor_client_ascii::render::presented_map(app, state));
    let inventory = app.inventory_open.then(|| app.inventory_list());
    let mut report = serde_json::json!({"type":"frame","frame":facts.frame,
                "presented_unix_ns":facts.presented_unix_ns,
                "profile":facts.profile,"window_open":facts.window_open,
                "state":state.map(|s|s.state()),"branch":state.map(|s|s.branch()),"history":state.map(|s|s.history()),
                "projectile_frame":app.playback.current().map(|beat|beat.frame()),
                "map_tiles":presented.as_ref().map(|(_, tiles)| tiles.as_ref()),
                "map_hydration":state.map(|s|s.map_hydration()),
                "effect_glyphs":presented.as_ref().map(|(view, _)|tor_client_ascii::render::effect_glyphs(app, view).collect::<Vec<_>>()),
                "palette":{"revision":app.palette.revision(),"stale":app.palette.stale()},
                "role":app.role,"travel":state.and_then(|s|s.travel()),"travel_cursor":app.travel_cursor,"door_direction":app.door_direction,
                "has_control":state.is_some_and(|s|s.has_control()),"can_admit_intention":state.is_some_and(|s|s.can_admit_intention()),"connected":app.connected,"busy":app.busy,"observation_current":state.map(|s|s.observation_current()),"character_ready":state.map(|s|s.character_ready()),
                "intentions":state.map(|s|s.intentions()),"action_hint":app.intention_hint(),
                "places_open":app.places_open,"place_selected":app.place_selected,"place_name":app.place_name,
                "narration":state.map(|s|s.narration())});
    report["auto_pickup_on"] = serde_json::json!(app.auto_pickup_on);
    report["pickup_options"] = serde_json::json!(app.pickup_options.as_ref().map(|m| &m.draft));
    let serde_json::Value::Object(screen_fields) = serde_json::json!({
                "messages":{"shown":app.messages.shown(app.role!=tor_protocol::AccessRole::Spectator),"more":app.messages.more(),"turn":app.messages.text(),"log":app.messages.log().collect::<Vec<_>>()},
                "screen":{"pickup":!app.pickup.is_empty(),"inventory":app.inventory_open,"charts":app.charts_open,"help":app.help_page.is_some(),"help_page":app.help_page.map(|page| page.title()),"help_paused_action":app.help_page.and_then(|_| app.paused_action_label()),"stats":app.stats_open,"stats_scroll":app.stats_scroll,"message_log":app.message_log,"look_cursor":app.look_cursor,"running":app.running},
                "history_rows":app.history_page.as_ref().map(|page|tor_client_ascii::history_lines(&page.entries)
                    .into_iter().skip(app.history_scroll).take(tor_client_ascii::HISTORY_ROWS).collect::<Vec<_>>()),
                "discovery_rows":app.discovery_rows,
                "chart_rows":if app.charts_open { Some(app.chart_lines()) } else { None },
                "stats_rows":if app.stats_open { Some(app.stats_rows()) } else { None },
                "advancement_open":app.advancement_open,"advancement_rows":app.advancement_rows(),"advancement_command":app.advancement_command,
                "ability_choices":app.ability_choices,"selected_ability":app.selected_ability,
                "item_rows":app.item_rows(),"zap_item":app.zap_item(),
                "identification":app.identification_choice(),"identification_rows":app.identification_rows(),"identification_empty_message":app.identification_empty_message(),
                "hold_choices":app.hold_choice_offers(),"hold_rows":app.hold_rows(),
                "supply_selection":app.supply_selection,"supply_rows":app.supply_rows(),
                "projectile_prompt":app.projectile_prompt(),"quiver_notice":app.quiver_notice(),"weapon_preview":app.weapon_confirmation,"weapon_preview_rows":app.weapon_preview_rows(),
                "projectile_selection":app.projectile_selection,"projectile_rows":app.projectile_rows(),"projectile_cursor":app.projectile_cursor(),
                "selected_weapon":app.selected_weapon,"weapon_selection":app.weapon_selection,"weapon_rows":app.weapon_rows(),
                "objective_line":state.and_then(tor_client_ascii::objective_line),
                "status_lines":state.map(|s|tor_client_ascii::status_lines(app,s)),
                "rendered_status_lines":state.map(|s|tor_client_ascii::status_lines_at_width(app,s,(tor_client_ascii::render::WIDTH-48)/16)),
                "status":app.status,"input_done":facts.input_done,"native_input_sequence":facts.native_input_sequence,
                "wizard_command":app.wizard_command,"command_line":app.command_line,
                "command_rows":app.command_rows(),"note":app.note.as_ref().map(|d|d.editor.text()),
                "note_caret":app.note.as_ref().map(|d|d.editor.caret())})
    else {
        unreachable!("the screen report is an object literal");
    };
    let object = report
        .as_object_mut()
        .expect("the frame report is an object literal");
    object.extend(screen_fields);
    let serde_json::Value::Object(inventory_fields) = serde_json::json!({
"inventory_rows":inventory.as_ref().map(|(_, _, entries)| entries.iter().map(|entry|entry.long()).collect::<Vec<_>>()),
                "inventory_item_ids":inventory.as_ref().map(|(_, _, entries)| entries.iter().map(|entry|entry.id).collect::<Vec<_>>()),
                "inventory_page":inventory.as_ref().map(|(page, _, _)| page),
                "inventory_highlight":inventory.as_ref().and_then(|(_, index, _)| *index),
                "inventory_detail_rows":app.inventory_open.then(|| app.inventory_detail_lines()).flatten()})
    else {
        unreachable!("the inventory report is an object literal");
    };
    object.extend(inventory_fields);
    object.insert(
        "item_picker_page".into(),
        serde_json::json!((!app.pickup.is_empty()).then(|| app.item_picker_page().0)),
    );
    object.insert(
        "transfer_mark_count".into(),
        serde_json::json!(app.transfer_mark_count()),
    );
    object.insert(
        "close_dialog".into(),
        serde_json::json!(match &app.close_prompt {
            ClosePrompt::Hidden => None,
            ClosePrompt::Confirm => Some("confirm"),
            ClosePrompt::ConfirmWithoutSave => Some("confirm_without_save"),
            ClosePrompt::Closing => Some("closing"),
            ClosePrompt::Saving => Some("saving"),
            ClosePrompt::Failed(_) => Some("failed"),
        }),
    );
    object.insert(
        "rogue_quit_dialog".into(),
        serde_json::json!(match &app.rogue_quit_prompt {
            RogueQuitPrompt::Hidden => None,
            RogueQuitPrompt::Confirm { .. } => Some("confirm"),
            RogueQuitPrompt::Saving => Some("saving"),
            RogueQuitPrompt::Retry(_) => Some("retry"),
            RogueQuitPrompt::Finished => Some("finished"),
        }),
    );
    object.insert(
        "rogue_summary_lines".into(),
        serde_json::json!(app.rogue_summary_lines()),
    );
    if let Some((title, lines)) = app.rogue_detail_visible() {
        object.insert(
            "rogue_detail".into(),
            serde_json::json!({"title":title,"lines":lines}),
        );
    }
    if let RogueQuitPrompt::Retry(reason) = &app.rogue_quit_prompt {
        object.insert("rogue_quit_error".into(), serde_json::json!(reason));
    }
    if let ClosePrompt::Failed(reason) = &app.close_prompt {
        object.insert("close_error".into(), serde_json::json!(reason));
    }
    report
}

/// Native keyboard and mouse state carried between presentation turns.
struct NativeInput {
    mouse_down: bool,
    note_backspace: NoteBackspaceRepeat,
    /// A letter that typed text already delivered, ignored as a key press.
    pending_menu_key: Option<NativeKey>,
    reports: native_report::NativeReport,
    /// The diagnostic sequence of the last reported key press.
    pending_sequence: Option<u64>,
}

impl NativeInput {
    /// This turn's native inputs, routed by which screen is open.
    fn inputs(
        &mut self,
        window: &mut NativeWindow,
        app: &App,
        typed: &str,
        report: bool,
    ) -> Vec<Input> {
        let mut inputs = Vec::new();
        if app.accepts_text() && !typed.is_empty() {
            inputs.push(Input::Text {
                text: typed.to_owned(),
            });
        }
        if app.accepts_typed_travel() && typed.contains('_') {
            inputs.push(Input::Key { key: Key::Travel });
        }
        let pressed = window.primary_down();
        if pressed && !self.mouse_down {
            if let Some((x, y)) = window.logical_pointer() {
                inputs.push(Input::Click { x, y });
            }
        }
        self.mouse_down = pressed;
        // In a menu, letters choose items (sent as text above) rather
        // than acting as commands.
        let menu = !app.pickup.is_empty() || app.identification_choice().is_some();
        let pressed = window.take_pressed();
        let editing_note =
            app.note.is_some() && app.help_page.is_none() && !app.close_prompt.visible();
        let continuing_edit = editing_note
            && !pressed
                .iter()
                .any(|key| matches!(key, NativeKey::Enter | NativeKey::Escape | NativeKey::F1));
        let repeat_backspace = self.note_backspace.poll(
            Instant::now(),
            continuing_edit && window.is_key_down(NativeKey::Backspace),
            pressed.contains(&NativeKey::Backspace),
        );
        let shift =
            window.is_key_down(NativeKey::ShiftLeft) || window.is_key_down(NativeKey::ShiftRight);
        let previous_menu_key = self.pending_menu_key.take();
        if menu {
            self.pending_menu_key =
                deferred_menu_key(typed, &pressed, |key| window.is_key_down(key));
        }
        inputs.extend(
            pressed
                .into_iter()
                .filter(|key| previous_menu_key != Some(*key))
                .filter(|key| {
                    !app.close_prompt.visible()
                        || matches!(key, NativeKey::Enter | NativeKey::Escape)
                })
                .filter(|key| !(menu && LETTER_KEYS.contains(key)))
                .filter(|key| {
                    *key == NativeKey::F1 || app.command_line.is_none() || command_editor_key(*key)
                })
                .filter(|key| {
                    !app.advancement_open || advancement_key(*key, app.supply_selection.is_some())
                })
                .filter_map(|key| {
                    let mapped = if editing_note {
                        note_editor_key(key, shift)
                    } else {
                        native_input_key(
                            key,
                            shift,
                            window.is_key_down(NativeKey::ControlLeft)
                                || window.is_key_down(NativeKey::ControlRight),
                            window.is_key_down(NativeKey::AltLeft)
                                || window.is_key_down(NativeKey::AltRight),
                            app.strike_detail_open(),
                        )
                    };
                    if report && mapped.is_some() {
                        self.pending_sequence = self.reports.pressed(key);
                    }
                    mapped
                })
                .map(|key| Input::Key { key }),
        );
        // Repeats are local editor inputs, not new physical press/release pairs.
        if repeat_backspace {
            inputs.push(Input::Key {
                key: Key::Backspace,
            });
        }
        inputs
    }
}

/// Repeat is restricted to a held editor key. OS auto-repeat and physical
/// press/release reports are deliberately separate from these local edits.
#[derive(Default)]
struct NoteBackspaceRepeat(Option<Instant>);

impl NoteBackspaceRepeat {
    const DELAY: Duration = Duration::from_millis(400);
    const INTERVAL: Duration = Duration::from_millis(55);

    fn poll(&mut self, now: Instant, held_in_editor: bool, first_press: bool) -> bool {
        if !held_in_editor {
            self.0 = None;
        } else if first_press {
            self.0 = now.checked_add(Self::DELAY);
        } else if self.0.is_some_and(|deadline| now >= deadline) {
            // A stalled frame never catches up by deleting a burst of text.
            self.0 = now.checked_add(Self::INTERVAL);
            return true;
        }
        false
    }
}

/// Only actual arrows move the editor caret; the h/j/k/l gameplay aliases
/// have already arrived as typed text.
fn note_editor_key(key: NativeKey, shift: bool) -> Option<Key> {
    match key {
        NativeKey::Enter if shift => Some(Key::LineBreak),
        NativeKey::ArrowUp
        | NativeKey::ArrowDown
        | NativeKey::ArrowLeft
        | NativeKey::ArrowRight
        | NativeKey::Enter
        | NativeKey::Escape
        | NativeKey::Backspace
        | NativeKey::Tab
        | NativeKey::F1 => native_key(key),
        _ => None,
    }
}

/// Native keys an open advancement screen accepts; everything else is
/// typed text for its command line. Space also toggles a supply selection.
fn advancement_key(key: NativeKey, supplies_open: bool) -> bool {
    matches!(
        key,
        NativeKey::F1
            | NativeKey::ArrowUp
            | NativeKey::ArrowDown
            | NativeKey::PageUp
            | NativeKey::PageDown
            | NativeKey::Enter
            | NativeKey::Escape
            | NativeKey::Backspace
            | NativeKey::F8
            | NativeKey::F9
            | NativeKey::F10
    ) || (supplies_open && key == NativeKey::Space)
}

/// What the shell must do after one turn's effects reached the network worker.
#[derive(Default)]
struct Dispatched {
    screenshot: bool,
    close_without_worker: bool,
    /// The worker's command queue was unavailable; the app shows a disconnect.
    failed: bool,
}

/// Hand one turn's effects to the network worker, in order, until a quit.
fn dispatch_effects(
    app: &mut App,
    network: &Network,
    effects: Vec<Effect>,
) -> Result<Dispatched, Error> {
    let mut dispatched = Dispatched::default();
    let unavailable = |app: &mut App, dispatched: &mut Dispatched| {
        app.disconnect("Network command queue unavailable.".into());
        dispatched.failed = true;
    };
    for effect in effects {
        match effect {
            Effect::Screenshot => dispatched.screenshot = true,
            Effect::CancelCharts => {
                let _ = network.commands.try_send(Command::CancelCharts);
            }
            Effect::ChartQuery { query, attempt } => {
                let context = query.context.clone();
                let request = Box::new(tor_protocol::Request::Chart { query: *query });
                if network
                    .commands
                    .try_send(Command::Request {
                        context,
                        request,
                        chart_attempt: Some(attempt),
                    })
                    .is_err()
                {
                    unavailable(app, &mut dispatched);
                }
            }
            Effect::SavedMappingCatalog { query, attempt } => {
                let context = query.context.clone();
                let request = Box::new(tor_protocol::Request::SavedMappings { query: *query });
                if network
                    .commands
                    .try_send(Command::Request {
                        context,
                        request,
                        chart_attempt: Some(attempt),
                    })
                    .is_err()
                {
                    unavailable(app, &mut dispatched);
                }
            }
            Effect::None => {}
            Effect::CloseWithoutSave => {
                match network.commands.try_send(Command::CloseWithoutSave) {
                    Ok(()) => {}
                    Err(tokio::sync::mpsc::error::TrySendError::Closed(_)) => {
                        dispatched.close_without_worker = true;
                    }
                    Err(tokio::sync::mpsc::error::TrySendError::Full(_)) => {
                        app.close_prompt = ClosePrompt::ConfirmWithoutSave;
                    }
                }
                break;
            }
            Effect::SaveAndClose => {
                if network.commands.try_send(Command::SaveAndClose).is_err() {
                    app.close_prompt =
                        ClosePrompt::Failed("Could not queue a save; try again.".into());
                }
                break;
            }
            Effect::Skip => {
                let _ = network.commands.try_send(Command::Skip);
            }
            Effect::Pace(ms) => {
                let _ = network
                    .commands
                    .try_send(Command::Pace(Duration::from_millis(ms)));
            }
            Effect::OpenOverview(plan) => {
                if network
                    .commands
                    .try_send(Command::OpenOverview(plan))
                    .is_err()
                {
                    unavailable(app, &mut dispatched);
                }
            }
            Effect::Request(request) => {
                let context = app
                    .state
                    .as_ref()
                    .ok_or("No attached state for request")?
                    .context()
                    .clone();
                if network
                    .commands
                    .try_send(Command::Request {
                        context,
                        request,
                        chart_attempt: None,
                    })
                    .is_err()
                {
                    unavailable(app, &mut dispatched);
                }
            }
        }
    }
    Ok(dispatched)
}

fn window_loop(
    start_network: impl FnOnce() -> Network,
    input: Option<mpsc::Receiver<Result<Input, String>>>,
    mut reporting: Reporting,
    capture: Option<PathBuf>,
    mut app: App,
) -> Result<(), Error> {
    let mut canvas = Canvas::default();
    let mut frame = 0u64;
    let mut redraw = false;
    let mut pending_input = None;
    let report = matches!(reporting, Reporting::Frames);
    let mut native = NativeInput {
        mouse_down: false,
        note_backspace: NoteBackspaceRepeat::default(),
        pending_menu_key: None,
        reports: native_report::NativeReport::new(report && input.is_none()),
        pending_sequence: None,
    };
    let mut failed = false;
    let mut retain_failed_window = false;
    let mut previous_report_ms = 0.;
    let mut previous_report_encode_ms = 0.;
    let mut previous_report_write_ms = 0.;
    let mut last_turn = Instant::now();
    let mut start = Some(start_network);
    let mut worker = None;
    let mut closed_without_worker = false;
    let result = native_window::run(|window, can_present| {
        // Do not attach to a game if native window creation fails.
        let network = worker.get_or_insert_with(|| start.take().expect("one worker start")());
        let turn = Instant::now();
        let turn_interval_ms = turn.duration_since(last_turn).as_secs_f64() * 1000.;
        let animation_elapsed = turn.duration_since(last_turn);
        last_turn = turn;
        let mut network_events = 0;
        let mut dirty = frame == 0 || std::mem::take(&mut redraw);
        dirty |= app.advance_playback(animation_elapsed);
        // Bound each presentation turn so a continuous producer cannot starve input.
        for _ in 0..16 {
            if turn.elapsed() >= std::time::Duration::from_millis(4) {
                break;
            }
            match network.events.try_recv() {
                Ok(Event::CloseConfirmed) => return Ok(false),
                Ok(event) => {
                    network_events += 1;
                    dirty = true;
                    failed |= apply_network_event(&mut app, event)?;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if !failed {
                        app.disconnect("Connection worker stopped. Relaunch to reconnect.".into());
                        failed = true;
                        dirty = true;
                    }
                    break;
                }
            }
        }
        let apply_ms = turn.elapsed().as_secs_f64() * 1000.;
        let mut inputs = Vec::new();
        let typed = window.take_text();
        if input.is_none() {
            inputs = native.inputs(window, &app, &typed, report);
        } else {
            window.take_pressed();
        }
        if let Some(input) = input.as_ref().filter(|_| !app.busy) {
            match input.try_recv() {
                Ok(event) => {
                    let event = event.map_err(|e| format!("Invalid automation input: {e}"))?;
                    if let Input::Key { key } = &event {
                        pending_input = Some(*key);
                    }
                    inputs.push(event);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    return if failed {
                        Err("Server disconnected".into())
                    } else {
                        Ok(false)
                    }
                }
            }
        }
        let mut effects = Vec::new();
        let close_was_visible = app.close_prompt.visible();
        retain_failed_window |= failed && close_was_visible;
        if window.take_close_request() {
            // Don't let simultaneous native input answer an unseen prompt.
            inputs.clear();
            inputs.push(Input::CloseRequested);
        }
        for event in inputs {
            dirty = true;
            if input.is_none() {
                if let Input::Key { key } = &event {
                    pending_input = Some(*key);
                }
            }
            effects.push(app.input(event));
        }
        // A run takes its next step once the last one is settled.
        if !close_was_visible && !app.close_prompt.visible() && app.running.is_some() {
            let effect = app.continue_run();
            dirty |= effect != Effect::None || app.running.is_none();
            effects.push(effect);
        }
        if !close_was_visible && !app.close_prompt.visible() {
            let weapon_swap = app.continue_weapon_swap();
            dirty |= weapon_swap != Effect::None;
            effects.push(weapon_swap);
            let fire = app.continue_fire();
            dirty |= fire != Effect::None;
            effects.push(fire);
        }
        let score = app.request_rogue_summary();
        dirty |= score != Effect::None;
        effects.push(score);
        let dispatched = dispatch_effects(&mut app, network, effects)?;
        if dispatched.close_without_worker {
            closed_without_worker = true;
            return Ok(false);
        }
        let screenshot = dispatched.screenshot;
        failed |= dispatched.failed;
        let mut draw_ms = 0.;
        if dirty {
            let draw_started = Instant::now();
            canvas.draw(&app);
            draw_ms = draw_started.elapsed().as_secs_f64() * 1000.;
        }
        let native_started = Instant::now();
        let presented = can_present && window.present(&canvas.pixels, dirty || redraw)?;
        if dirty && !presented {
            redraw = true;
        }
        if presented {
            frame += 1;
        }
        let native_ms = native_started.elapsed().as_secs_f64() * 1000.;
        if matches!(reporting, Reporting::Ready)
            && dirty
            && app.connected
            && !app.busy
            && presented
            && !app.close_prompt.visible()
        {
            if let Some(state) = app
                .state
                .as_ref()
                .filter(|state| state.observation_current())
            {
                let presented_unix_ns = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_nanos();
                println!(
                    "{}",
                    serde_json::json!({
                        "type": "presented_ready",
                        "frame": frame,
                        "presented_unix_ns": presented_unix_ns,
                        "window_open": true,
                        "connected": true,
                        "role": app.role,
                        "has_control": state.has_control(),
                    })
                );
                io::stdout().flush()?;
                reporting = Reporting::None;
            }
        }
        // Freeze bytes and authority from the frame just presented, before any
        // further network observation can replace the displayed snapshot.
        if screenshot {
            if presented {
                redraw |= !queue_screenshot(&mut app, &canvas, network);
            } else {
                app.refused(
                    "Screenshot was not captured because the window is not visible.".into(),
                );
                app.ready();
                redraw = true;
            }
        }
        // This is intentionally after real native presentation. There is no
        // headless fallback; CI must supply a functioning display environment.
        if report && presented {
            let report_started = Instant::now();
            let presented_unix_ns = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let done = if !app.busy && app.running.is_none() {
                pending_input.take()
            } else {
                None
            };
            let native_input_sequence = done.and_then(|_| native.pending_sequence.take());
            let capture_started = Instant::now();
            if let Some(path) = &capture {
                capture::save_frame(path, &canvas)?;
            }
            let capture_ms = capture_started.elapsed().as_secs_f64() * 1000.;
            let encode_started = Instant::now();
            let profile = serde_json::json!({
                "version": 1, "network_events": network_events,
                "apply_ms": apply_ms, "draw_ms": draw_ms,
                "previous_report_encode_ms": previous_report_encode_ms,
                "previous_report_write_ms": previous_report_write_ms,
                "native_ms": native_ms, "capture_ms": capture_ms,
                "previous_report_ms": previous_report_ms, "turn_interval_ms": turn_interval_ms
            });
            let frame_report = frame_report(
                &app,
                FrameFacts {
                    frame,
                    presented_unix_ns,
                    profile,
                    window_open: true,
                    input_done: done,
                    native_input_sequence,
                },
            );
            let encoded = frame_report.to_string();
            previous_report_encode_ms = encode_started.elapsed().as_secs_f64() * 1000.;
            let write_started = Instant::now();
            println!("{encoded}");
            io::stdout().flush()?;
            previous_report_write_ms = write_started.elapsed().as_secs_f64() * 1000.;
            previous_report_ms = report_started.elapsed().as_secs_f64() * 1000.;
        }
        if report {
            // Release is a native event-pump boundary, not a newly drawn frame.
            // Emit once per observed press and never repaint or report idle turns.
            for sequence in native.reports.after_pump(|key| window.is_key_down(key)) {
                println!(
                    "{}",
                    serde_json::json!({"type":"native_release","sequence":sequence})
                );
                io::stdout().flush()?;
            }
        }
        if failed && report && !retain_failed_window && !app.close_prompt.visible() {
            return Err(app.status.clone().into());
        }
        Ok(true)
    });
    if let Some(network) = worker {
        let shutdown = network.shutdown();
        if !closed_without_worker {
            shutdown?;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_backspace_repeats_only_for_a_fresh_press_held_in_the_editor() {
        let mut repeat = NoteBackspaceRepeat::default();
        let start = Instant::now();
        let delay = NoteBackspaceRepeat::DELAY;
        let interval = NoteBackspaceRepeat::INTERVAL;
        assert!(!repeat.poll(start, false, true));
        assert!(!repeat.poll(start + delay, true, false));
        assert!(!repeat.poll(start, true, true));
        assert!(!repeat.poll(start + delay - Duration::from_millis(1), true, false));
        assert!(repeat.poll(start + delay, true, false));
        let stalled = start + delay + 5 * interval;
        assert!(repeat.poll(stalled, true, false));
        assert!(!repeat.poll(stalled, true, false));
        assert!(!repeat.poll(stalled + interval, false, false));
        assert!(!repeat.poll(stalled + interval, true, false));
    }

    #[test]
    fn command_editor_suppresses_typed_character_aliases_but_keeps_physical_navigation() {
        for native in [
            NativeKey::KeyJ,
            NativeKey::KeyK,
            NativeKey::KeyS,
            NativeKey::KeyZ,
            NativeKey::Digit3,
            NativeKey::Slash,
            NativeKey::Semicolon,
            NativeKey::Space,
            NativeKey::Period,
            NativeKey::Comma,
        ] {
            assert!(
                !command_editor_key(native),
                "typed {native:?} must be Text only"
            );
        }
        let character_events: Vec<_> = [NativeKey::KeyK, NativeKey::KeyJ, NativeKey::Digit3]
            .into_iter()
            .filter(|key| command_editor_key(*key))
            .filter_map(|key| native_key_with_modifiers(key, false, false))
            .collect();
        assert!(
            character_events.is_empty(),
            "typing #k must not select a menu row"
        );
        for native in [
            NativeKey::ArrowUp,
            NativeKey::ArrowDown,
            NativeKey::Enter,
            NativeKey::Escape,
            NativeKey::Backspace,
            NativeKey::Tab,
        ] {
            assert!(command_editor_key(native));
        }

        // The native backend reports both typed text and a physical key edge.
        // Reproduce that combined route: `#k<Enter>` is ambiguous, not #attack.
        let mut app = App::new();
        app.command_line = Some(String::new());
        assert_eq!(app.input(Input::Text { text: "k".into() }), Effect::None);
        for native in [NativeKey::KeyK, NativeKey::Enter] {
            if app.command_line.is_none() || command_editor_key(native) {
                if let Some(key) = native_input_key(native, false, false, false, false) {
                    assert_eq!(app.input(Input::Key { key }), Effect::None);
                }
            }
        }
        assert_eq!(app.command_line.as_deref(), Some("k"));
        assert!(app.status.contains("ambiguous"));
    }

    #[test]
    fn menu_text_claims_a_held_letter_whose_press_arrives_in_the_next_pump() {
        assert_eq!(
            deferred_menu_key("B", &[], |key| key == NativeKey::KeyB),
            Some(NativeKey::KeyB)
        );
        assert_eq!(deferred_menu_key("b", &[NativeKey::KeyB], |_| true), None);
        assert_eq!(deferred_menu_key("b", &[], |_| false), None);
        assert_eq!(deferred_menu_key("20", &[], |_| true), None);
    }

    #[test]
    fn native_navigation_and_modal_keys_map_to_tested_inputs() {
        for (native, expected) in [
            (NativeKey::KeyA, Key::Apply),
            (NativeKey::KeyB, Key::SouthWest),
            (NativeKey::KeyC, Key::CloseDoor),
            (NativeKey::KeyD, Key::Drop),
            (NativeKey::KeyE, Key::Eat),
            (NativeKey::KeyF, Key::Fire),
            (NativeKey::KeyG, Key::RunPrefix),
            (NativeKey::KeyH, Key::Left),
            (NativeKey::KeyI, Key::Inventory),
            (NativeKey::KeyJ, Key::Down),
            (NativeKey::KeyK, Key::Up),
            (NativeKey::KeyL, Key::Right),
            (NativeKey::KeyM, Key::MoveOnlyPrefix),
            (NativeKey::KeyN, Key::SouthEast),
            (NativeKey::KeyO, Key::OpenDoor),
            (NativeKey::KeyQ, Key::Drink),
            (NativeKey::KeyR, Key::Read),
            (NativeKey::KeyS, Key::Search),
            (NativeKey::KeyT, Key::Throw),
            (NativeKey::KeyU, Key::NorthEast),
            (NativeKey::KeyW, Key::Wield),
            (NativeKey::KeyY, Key::NorthWest),
            (NativeKey::KeyZ, Key::Zap),
            (NativeKey::ArrowUp, Key::Up),
            (NativeKey::ArrowDown, Key::Down),
            (NativeKey::ArrowLeft, Key::Left),
            (NativeKey::ArrowRight, Key::Right),
            (NativeKey::Period, Key::Period),
            (NativeKey::Space, Key::Wait),
            (NativeKey::Comma, Key::Pickup),
            (NativeKey::Semicolon, Key::Look),
            (NativeKey::Slash, Key::Look),
        ] {
            assert_eq!(
                native_key_with_modifiers(native, false, false),
                Some(expected),
                "{native:?}"
            );
        }
        for (native, expected) in [
            (NativeKey::F2, Key::History),
            (NativeKey::F3, Key::Control),
            (NativeKey::F4, Key::Note),
            (NativeKey::F5, Key::Places),
            (NativeKey::F6, Key::Read),
            (NativeKey::F7, Key::Wizard),
            (NativeKey::F8, Key::ResumeIntention),
            (NativeKey::F9, Key::CancelIntention),
            (NativeKey::F10, Key::Advancement),
            (NativeKey::F11, Key::EscapeHold),
            (NativeKey::F1, Key::Screenshot),
            (NativeKey::F12, Key::Zap),
            (NativeKey::Enter, Key::Enter),
            (NativeKey::Escape, Key::Escape),
            (NativeKey::Backspace, Key::Backspace),
            (NativeKey::Tab, Key::Tab),
            (NativeKey::PageUp, Key::OlderHistory),
            (NativeKey::PageDown, Key::RecentHistory),
        ] {
            for shift in [false, true] {
                assert_eq!(
                    native_key_with_modifiers(native, shift, false),
                    Some(expected),
                    "{native:?}, shift={shift}"
                );
            }
        }
        assert!(LETTER_KEYS.contains(&NativeKey::KeyJ) && !LETTER_KEYS.contains(&NativeKey::Enter));
    }

    #[test]
    fn native_shifted_commands_are_distinct_and_never_alias_lowercase_actions() {
        for (native, expected) in [
            (NativeKey::KeyB, Key::RunSouthWest),
            (NativeKey::KeyG, Key::RunPrefix),
            (NativeKey::KeyH, Key::RunLeft),
            (NativeKey::KeyJ, Key::RunDown),
            (NativeKey::KeyK, Key::RunUp),
            (NativeKey::KeyL, Key::RunRight),
            (NativeKey::KeyN, Key::RunSouthEast),
            (NativeKey::KeyP, Key::PutOn),
            (NativeKey::KeyR, Key::RemoveAccessory),
            (NativeKey::KeyS, Key::SaveQuit),
            (NativeKey::KeyT, Key::TakeOff),
            (NativeKey::KeyU, Key::RunNorthEast),
            (NativeKey::KeyW, Key::Wear),
            (NativeKey::KeyY, Key::RunNorthWest),
            (NativeKey::KeyZ, Key::Abilities),
            (NativeKey::ArrowUp, Key::RunUp),
            (NativeKey::ArrowDown, Key::RunDown),
            (NativeKey::ArrowLeft, Key::RunLeft),
            (NativeKey::ArrowRight, Key::RunRight),
            (NativeKey::Comma, Key::Ascend),
            (NativeKey::Period, Key::Descend),
            (NativeKey::Slash, Key::Help),
            (NativeKey::Digit2, Key::ToggleAutoPickup),
            (NativeKey::KeyO, Key::PickupOptions),
            (NativeKey::Digit3, Key::Commands),
        ] {
            assert_eq!(
                native_key_with_modifiers(native, true, false),
                Some(expected),
                "{native:?}"
            );
        }
        // Unsupported NetHack commands must not perform their former TOR action.
        for native in [
            NativeKey::KeyA,
            NativeKey::KeyC,
            NativeKey::KeyD,
            NativeKey::KeyE,
            NativeKey::KeyF,
            NativeKey::KeyI,
            NativeKey::KeyM,
            NativeKey::KeyQ,
            NativeKey::KeyV,
            NativeKey::KeyX,
            NativeKey::Semicolon,
            NativeKey::BracketLeft,
            NativeKey::BracketRight,
        ] {
            assert_eq!(
                native_key_with_modifiers(native, true, false),
                None,
                "{native:?}"
            );
        }
        assert_eq!(
            native_key_with_modifiers(NativeKey::KeyX, false, false),
            Some(Key::SwapWeapon)
        );
        for native in [
            NativeKey::KeyP,
            NativeKey::KeyV,
            NativeKey::Digit2,
            NativeKey::Digit3,
            NativeKey::BracketLeft,
            NativeKey::BracketRight,
            NativeKey::ShiftLeft,
            NativeKey::ShiftRight,
        ] {
            assert_eq!(
                native_key_with_modifiers(native, false, false),
                None,
                "{native:?}"
            );
        }
    }

    #[test]
    fn native_control_commands_and_unsupported_alt_never_trigger_plain_actions() {
        for (native, expected) in [
            (NativeKey::KeyP, Key::MessageLog),
            (NativeKey::KeyX, Key::Stats),
            (NativeKey::KeyO, Key::Places),
        ] {
            for shift in [false, true] {
                assert_eq!(
                    native_key_with_modifiers(native, shift, true),
                    Some(expected)
                );
            }
        }
        for native in [
            NativeKey::KeyA,
            NativeKey::KeyK,
            NativeKey::KeyQ,
            NativeKey::KeyS,
            NativeKey::KeyT,
            NativeKey::KeyZ,
            NativeKey::Comma,
            NativeKey::F6,
        ] {
            assert_eq!(
                native_key_with_modifiers(native, false, true),
                None,
                "{native:?}"
            );
        }
        for native in [
            NativeKey::KeyQ,
            NativeKey::KeyA,
            NativeKey::KeyS,
            NativeKey::KeyX,
            NativeKey::F6,
            NativeKey::BracketLeft,
        ] {
            for shift in [false, true] {
                for ctrl in [false, true] {
                    assert_eq!(
                        native_input_key(native, shift, ctrl, true, true),
                        None,
                        "{native:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn native_brackets_page_only_an_open_strike_detail() {
        for (native, expected) in [
            (NativeKey::BracketLeft, Key::Slower),
            (NativeKey::BracketRight, Key::Faster),
        ] {
            assert_eq!(
                native_input_key(native, false, false, false, true),
                Some(expected)
            );
            assert_eq!(native_input_key(native, false, false, false, false), None);
            assert_eq!(native_input_key(native, true, false, false, true), None);
            assert_eq!(native_input_key(native, false, true, false, true), None);
        }
    }
}

#[cfg(test)]
mod auto_pickup_cli_tests {
    use super::*;
    use tor_protocol::ItemClass;

    #[test]
    fn auto_pickup_uses_wire_category_names_and_deduplicates() {
        assert_eq!(
            pickup_categories(" wand,potion,wand ").unwrap(),
            vec![ItemClass::Wand, ItemClass::Potion]
        );
        assert!(pickup_categories("").is_err());
        assert!(pickup_categories("wand,").is_err());
        assert!(pickup_categories("weapon,invalid").is_err());
    }
}
