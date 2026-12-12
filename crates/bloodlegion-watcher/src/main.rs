//! A window, for a second screen, showing whose buffs are on you and who in your group is missing
//! them (Battle Shout unless told otherwise), read from the combat log the game writes with
//! `/combatlog`.
//!
//! Addons cannot see who cast a buff in combat any more, but the log file is written outside the
//! game's addon rules, as Warcraft Logs' live logging relies on. The app follows the newest log in
//! the game's `Logs` folder (switching when `/combatlog` starts a new one), and starts with the
//! end of it so buffs cast before it opened show.

// No console window behind it on Windows, apart from a debug build's.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod log;
mod tracker;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use clap::Parser;
use eframe::egui::{self, Color32, RichText};

use crate::log::{Follow, Line};
use crate::tracker::{Spell, Tracker, View, You};

/// How often the log is read.
const POLL: Duration = Duration::from_millis(250);
/// How often the `Logs` folder is looked at again for a newer log.
const RESCAN: Duration = Duration::from_secs(2);
/// Time left under which a buff shows as running out, in seconds.
const RUNNING_OUT: f64 = 30.0;

const GREEN: Color32 = Color32::from_rgb(46, 139, 87);
const AMBER: Color32 = Color32::from_rgb(196, 140, 20);
const RED: Color32 = Color32::from_rgb(200, 60, 60);

/// Where WoW: Forever installs by default.
fn default_game_folder() -> PathBuf {
    if cfg!(target_os = "macos") {
        PathBuf::from("/Applications/World of Warcraft/_forever_")
    } else {
        PathBuf::from(r"C:\Program Files (x86)\World of Warcraft\_forever_")
    }
}

#[derive(Parser)]
#[command(
    about = "Blood Legion Watcher: shows whose buffs are on you and your group, from the combat log"
)]
struct Cli {
    /// The game folder (the one with `Logs` in it).
    #[arg(long, default_value_os_t = default_game_folder())]
    game: PathBuf,
    /// One combat log to follow instead of the newest in the game's `Logs` folder.
    #[arg(long, conflicts_with = "game")]
    log: Option<PathBuf>,
    /// A buff to watch, by its name in the log or its spell id, and how long it lasts in seconds,
    /// which the log does not say: `--buff "Mark of the Wild=1800"`. Give it again for more.
    #[arg(
        long = "buff",
        value_name = "NAME=SECONDS",
        default_value = "Battle Shout=180"
    )]
    buffs: Vec<Spell>,
}

/// What the reading thread shares with the window.
struct Shared {
    tracker: Tracker,
    /// The log being read.
    file: Option<PathBuf>,
    /// Why there is nothing to read, when there is not.
    problem: Option<String>,
    /// When the log last had a new line.
    last_line: Option<Instant>,
}

fn main() -> eframe::Result {
    let cli = Cli::parse();
    let shared = Arc::new(Mutex::new(Shared {
        tracker: Tracker::new(cli.buffs),
        file: None,
        problem: None,
        last_line: None,
    }));
    let start = Instant::now();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Blood Legion Watcher")
            .with_inner_size([340.0, 380.0])
            .with_min_inner_size([240.0, 200.0]),
        ..Default::default()
    };
    eframe::run_native(
        "bloodlegion-watcher",
        options,
        Box::new(move |cc| {
            let on_top = cc
                .storage
                .and_then(|storage| storage.get_string(ON_TOP))
                .is_some_and(|value| value == "true");
            if on_top {
                cc.egui_ctx
                    .send_viewport_cmd(egui::ViewportCommand::WindowLevel(window_level(true)));
            }
            let source = match cli.log {
                Some(file) => Source::File(file),
                None => Source::Folder(cli.game.join("Logs")),
            };
            let reader = Arc::clone(&shared);
            let ctx = cc.egui_ctx.clone();
            std::thread::spawn(move || read(source, &reader, &ctx, start));
            Ok(Box::new(App {
                shared,
                start,
                on_top,
            }))
        }),
    )
}

enum Source {
    Folder(PathBuf),
    File(PathBuf),
}

/// Follows the log for good, handing its lines to the tracker.
fn read(source: Source, shared: &Mutex<Shared>, ctx: &egui::Context, start: Instant) {
    let mut follow: Option<Follow> = None;
    let mut scanned: Option<Instant> = None;
    // Only a log there when the app started has a backlog worth reading; a newer one is read whole.
    let mut first = true;
    loop {
        let problem = (|| -> Result<Option<usize>, String> {
            if scanned.is_none_or(|at| at.elapsed() >= RESCAN) {
                scanned = Some(Instant::now());
                let newest = match &source {
                    Source::File(file) => Some(file.clone()),
                    Source::Folder(folder) => log::newest(folder).map_err(|error| {
                        format!(
                            "Cannot read {}: {error}. Is the game somewhere else? Pass --game.",
                            folder.display()
                        )
                    })?,
                };
                let Some(newest) = newest else {
                    return Err("No combat log yet: type /combatlog in the game.".into());
                };
                if follow.as_ref().is_none_or(|f| f.path() != newest) {
                    let next = if first {
                        Follow::from_backlog(newest.clone())
                            .map_err(|error| format!("Cannot read {}: {error}", newest.display()))?
                    } else {
                        Follow::from_start(newest.clone())
                    };
                    first = false;
                    shared.lock().unwrap().file = Some(newest);
                    follow = Some(next);
                }
            }
            let Some(follow) = follow.as_mut() else {
                return Ok(None);
            };
            let mut lines = Vec::new();
            let count = follow
                .read(|line| lines.push(line.to_string()))
                .map_err(|error| format!("Cannot read {}: {error}", follow.path().display()))?;
            if count > 0 {
                let wall = start.elapsed().as_secs_f64();
                let mut shared = shared.lock().unwrap();
                for line in &lines {
                    if let Some(line) = Line::parse(line) {
                        shared.tracker.line(&line, wall);
                    }
                }
                shared.last_line = Some(Instant::now());
            }
            Ok(Some(count))
        })();
        let mut state = shared.lock().unwrap();
        let changed = match problem {
            Ok(count) => {
                let had = state.problem.take().is_some();
                had || count.unwrap_or(0) > 0
            }
            Err(problem) => {
                let changed = state.problem.as_deref() != Some(problem.as_str());
                state.problem = Some(problem);
                changed
            }
        };
        drop(state);
        if changed {
            ctx.request_repaint();
        }
        std::thread::sleep(POLL);
    }
}

/// The key the window's keep-on-top choice is saved under.
const ON_TOP: &str = "on_top";

fn window_level(on_top: bool) -> egui::WindowLevel {
    if on_top {
        egui::WindowLevel::AlwaysOnTop
    } else {
        egui::WindowLevel::Normal
    }
}

struct App {
    shared: Arc<Mutex<Shared>>,
    start: Instant,
    on_top: bool,
}

/// `2:05`.
fn clock(seconds: f64) -> String {
    let seconds = seconds.ceil() as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn bar_color(left: f64) -> Color32 {
    if left <= RUNNING_OUT { AMBER } else { GREEN }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let wall = self.start.elapsed().as_secs_f64();
        let (views, file, problem, last_line) = {
            let shared = self.shared.lock().unwrap();
            (
                shared.tracker.view(wall),
                shared.file.clone(),
                shared.problem.clone(),
                shared.last_line,
            )
        };

        egui::Panel::bottom("status").show(ui, |ui| {
            ui.add_space(4.0);
            match (&problem, &file) {
                (Some(problem), _) => {
                    ui.label(RichText::new(problem).color(RED));
                }
                (None, Some(file)) => {
                    let name = file.file_name().unwrap_or_default().to_string_lossy();
                    let age = match last_line {
                        Some(at) => format!("last line {}s ago", at.elapsed().as_secs()),
                        None => "no new lines yet".into(),
                    };
                    ui.label(RichText::new(format!("{name} · {age}")).weak().small());
                }
                (None, None) => {
                    ui.label(RichText::new("Looking for the combat log…").weak().small());
                }
            }
            if ui.checkbox(&mut self.on_top, "Keep on top").changed() {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::WindowLevel(window_level(
                        self.on_top,
                    )));
            }
            ui.add_space(2.0);
        });

        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                for view in &views {
                    buff(ui, view);
                    ui.add_space(8.0);
                }
            });
        });

        // The countdowns move on their own.
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        storage.set_string(ON_TOP, self.on_top.to_string());
    }
}

/// One watched buff: whose is on you, everyone casting it, and who in your group is missing it.
fn buff(ui: &mut egui::Ui, view: &View) {
    let duration = view.spell.duration;
    egui::CollapsingHeader::new(RichText::new(&view.spell.name).heading())
        .id_salt(&view.spell.name)
        .default_open(true)
        .show(ui, |ui| {
            match &view.you {
                You::Unknown => {
                    ui.label(
                        RichText::new("Waiting for the log to show you: do anything in game.")
                            .weak(),
                    );
                }
                You::Missing => {
                    ui.label(RichText::new("None on you").size(20.0).strong().color(RED));
                }
                You::Buffed { caster, left } => {
                    ui.add(
                        egui::ProgressBar::new((left / duration) as f32)
                            .desired_height(30.0)
                            .fill(bar_color(*left))
                            .text(
                                RichText::new(format!("On you: {caster}  {}", clock(*left)))
                                    .size(17.0)
                                    .strong()
                                    .color(Color32::WHITE),
                            ),
                    );
                }
            }

            ui.add_space(6.0);
            ui.label(RichText::new("Casting").strong());
            if view.casters.is_empty() {
                ui.label(RichText::new("Nobody's is up.").weak());
            }
            for caster in &view.casters {
                let players = match caster.players {
                    1 => "1 player".to_string(),
                    n => format!("{n} players"),
                };
                ui.add(
                    egui::ProgressBar::new((caster.left / duration) as f32)
                        .fill(bar_color(caster.left))
                        .text(
                            RichText::new(format!(
                                "{} · {players} · {}",
                                caster.name,
                                clock(caster.left)
                            ))
                            .color(Color32::WHITE),
                        ),
                );
            }

            ui.add_space(6.0);
            ui.label(
                RichText::new(format!("Missing in your group ({})", view.missing.len())).strong(),
            );
            if view.missing.is_empty() {
                ui.label(RichText::new("Nobody the log has seen.").weak());
            } else {
                ui.horizontal_wrapped(|ui| {
                    for name in &view.missing {
                        ui.label(RichText::new(name).color(RED));
                    }
                });
            }
        });
}
