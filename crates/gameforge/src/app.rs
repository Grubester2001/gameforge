//! The application: which screen is showing, how screens link together, and settings.

use std::borrow::Cow;

use eframe::egui::{self, Align, Key, Layout, Modifiers, Ui};
use gameforge_core::{APP_NAME, CATALOG, Category, GameId, GameInfo, search};

use crate::achievements::{self, Achievements, Progress};
use crate::daily::{self, Daily, Day};
use crate::favorites::Favorites;
use crate::game::{Game, create_game};
use crate::gamepad::Gamepads;
use crate::look::{BoardTheme, CardBack, ShogiPieces};
use crate::saved_games::SavedGames;
use crate::settings::{AppTheme, MAX_ZOOM, MIN_ZOOM, Settings, clamp_zoom};
use crate::sound::{self, Cue, Speaker};
use crate::stats::{Outcome, Stats};
use crate::tutorial::{self, Tutorials};
use crate::widgets::{CATEGORY_TILE_SIZE, GAME_TILE_SIZE, results_chart, tile};

/// Root state of the GameForge window.
#[derive(Debug)]
pub struct GameForgeApp {
    screen: Screen,
    settings: Settings,
    stats: Stats,
    tutorials: Tutorials,
    daily: Daily,
    achievements: Achievements,
    /// Games left unfinished, to pick up again.
    saved: SavedGames,
    /// Plays the sound effects.
    speaker: Speaker,
    /// The latest achievement notice, while it shows.
    notice: Option<Notice>,
    /// Presses from game controllers, fed in as key presses.
    gamepads: Gamepads,
    /// The games marked as favorites.
    favorites: Favorites,
    /// What is typed in the Home screen's search box. Not saved.
    search: String,
}

/// A short notice of newly earned achievements.
#[derive(Debug, Clone, PartialEq)]
struct Notice {
    text: String,
    /// UI time when it appeared.
    shown_at: f64,
}

/// Seconds an achievement notice stays up.
const NOTICE_SECONDS: f64 = 4.0;

/// The screen currently filling the window.
#[derive(Debug)]
enum Screen {
    Home,
    Category(Category),
    Favorites,
    Game(ActiveGame),
    Settings,
    Daily,
    Achievements,
    /// The stats table; `confirm_reset` is set while "Reset all" waits for confirmation.
    Stats {
        confirm_reset: bool,
    },
}

/// A game that is open, with its launcher-side state.
#[derive(Debug)]
struct ActiveGame {
    info: &'static GameInfo,
    game: Box<dyn Game>,
    help_open: bool,
    /// Whether the first-launch welcome is showing.
    tutorial_open: bool,
    /// Whether the current result is already in the stats.
    recorded: bool,
    /// The day whose challenge this is, when opened from the Daily screen.
    daily: Option<Day>,
    /// Where Back goes: the screen the game was opened from (Home for a search result).
    back: Navigation,
}

impl ActiveGame {
    /// Count the game's result once it has one, returning whether it was counted now.
    ///
    /// A result is counted once; counting starts again only after the game has no result
    /// and nothing to undo (a new game or a new hand), so undoing a finished game and
    /// finishing it again does not count twice.
    fn record_outcome(&mut self, stats: &mut Stats) -> bool {
        match self.game.outcome() {
            Some(outcome) if !self.recorded => {
                stats.record(self.info.id(), outcome);
                if self
                    .game
                    .opponent()
                    .is_some_and(|opponent| opponent.wins_tournament(Some(outcome)))
                {
                    stats.record_tournament(self.info.id());
                }
                sound::cue(Cue::from(outcome));
                self.recorded = true;
                return true;
            }
            None if self.recorded && !self.game.can_undo() => self.recorded = false,
            Some(_) | None => {}
        }
        false
    }

    /// Mark the daily challenge complete once today's deal (not one started afresh) is won,
    /// returning whether it was completed now.
    fn record_daily(&self, daily: &mut Daily) -> bool {
        let id = self.info.id();
        match self.daily {
            Some(day)
                if self.game.outcome() == Some(Outcome::Won)
                    && self.game.seed() == Some(day.seed(id)) =>
            {
                daily.complete(id, day)
            }
            Some(_) | None => false,
        }
    }
}

/// A request from a screen to show a different screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Navigation {
    Home,
    Category(Category),
    Favorites,
    Game(GameId),
    /// Today's challenge of a game.
    DailyGame(GameId),
    Daily,
    Achievements,
    Settings,
    Stats,
}

impl GameForgeApp {
    /// Create the app, restoring saved settings and applying them to the window.
    ///
    /// # Arguments
    ///
    /// * `creation_context` - Provided by eframe; gives access to storage and the egui context.
    #[must_use]
    pub fn new(creation_context: &eframe::CreationContext<'_>) -> Self {
        crate::fonts::install(&creation_context.egui_ctx);
        let settings = Settings::load(creation_context.storage);
        settings.apply(&creation_context.egui_ctx);
        let mut app = Self {
            screen: Screen::Home,
            settings,
            stats: Stats::load(creation_context.storage),
            tutorials: Tutorials::load(creation_context.storage),
            daily: Daily::load(creation_context.storage),
            achievements: Achievements::load(creation_context.storage),
            saved: SavedGames::load(creation_context.storage),
            speaker: Speaker::default(),
            notice: None,
            gamepads: Gamepads::start(&creation_context.egui_ctx),
            favorites: Favorites::load(creation_context.storage),
            search: String::new(),
        };
        // Records saved before achievements existed earn theirs quietly.
        app.update_achievements();
        app
    }

    /// Earn any achievements the records now qualify for, returning a notice naming them.
    fn update_achievements(&mut self) -> Option<String> {
        let earned = self.achievements.update(&Progress {
            stats: &self.stats,
            daily: &self.daily,
            today: Day::today(),
        });
        let names: Vec<&str> = earned.iter().map(|achievement| achievement.name).collect();
        (!names.is_empty()).then(|| format!("Achievement earned: {}", names.join(", ")))
    }

    /// Show the achievement notice in the bottom-right corner until it times out.
    fn show_notice(&mut self, ui: &Ui) {
        let now = ui.input(|input| input.time);
        let Some(notice) = self
            .notice
            .as_ref()
            .filter(|notice| now - notice.shown_at < NOTICE_SECONDS)
        else {
            self.notice = None;
            return;
        };
        egui::Area::new(egui::Id::unique("achievement_notice"))
            .anchor(egui::Align2::RIGHT_BOTTOM, [-16.0, -40.0])
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.strong(&notice.text);
                });
            });
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(
                NOTICE_SECONDS - (now - notice.shown_at),
            ));
    }

    /// Keep the open game, unless it is a daily challenge, to resume when it opens again.
    fn keep_open_game(&mut self) {
        if let Screen::Game(active) = &self.screen
            && active.daily.is_none()
        {
            self.saved.keep(active.info.id(), active.game.as_ref());
        }
    }

    fn navigate(&mut self, to: Navigation) {
        self.keep_open_game();
        // A game opened from Favorites or a search on Home goes back there; any other to
        // its category.
        let came_from = match self.screen {
            Screen::Favorites => Some(Navigation::Favorites),
            Screen::Home => Some(Navigation::Home),
            Screen::Category(_)
            | Screen::Game(_)
            | Screen::Settings
            | Screen::Daily
            | Screen::Achievements
            | Screen::Stats { .. } => None,
        };
        self.screen = match to {
            Navigation::Home => Screen::Home,
            Navigation::Category(category) => Screen::Category(category),
            Navigation::Favorites => Screen::Favorites,
            Navigation::Game(id) => Screen::Game(ActiveGame {
                info: id.info(),
                game: self.saved.resume(id).unwrap_or_else(|| create_game(id)),
                help_open: false,
                tutorial_open: self.tutorials.first_visit(id),
                recorded: false,
                daily: None,
                back: came_from.unwrap_or(Navigation::Category(id.info().category())),
            }),
            Navigation::DailyGame(id) => {
                let day = Day::today();
                Screen::Game(ActiveGame {
                    info: id.info(),
                    game: daily::create(id, day).unwrap_or_else(|| create_game(id)),
                    help_open: false,
                    tutorial_open: self.tutorials.first_visit(id),
                    recorded: false,
                    daily: Some(day),
                    back: Navigation::Daily,
                })
            }
            Navigation::Daily => Screen::Daily,
            Navigation::Achievements => Screen::Achievements,
            Navigation::Settings => Screen::Settings,
            Navigation::Stats => Screen::Stats {
                confirm_reset: false,
            },
        };
    }

    /// Apply Ctrl+scroll (and touchpad pinch) zoom, keeping the zoom inside the allowed range.
    ///
    /// egui already handles Ctrl+= / Ctrl+- / Ctrl+0; this adds the mouse wheel and records
    /// whichever zoom is now active so it is saved.
    fn sync_zoom(&mut self, ctx: &egui::Context) {
        let current = ctx.zoom_factor();
        let target = clamp_zoom(current * ctx.input(egui::InputState::zoom_delta));
        if (target - current).abs() > f32::EPSILON {
            ctx.set_zoom_factor(target);
        }
        self.settings.set_zoom(target);
    }
}

impl eframe::App for GameForgeApp {
    fn raw_input_hook(&mut self, _ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        self.gamepads.feed(raw_input);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.sync_zoom(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let navigation = match &mut self.screen {
            Screen::Home => home_screen(ui, &mut self.search, &mut self.favorites),
            Screen::Category(category) => category_screen(ui, *category, &mut self.favorites),
            Screen::Favorites => favorites_screen(ui, &mut self.favorites),
            Screen::Game(active) => {
                let navigation = game_screen(ui, active, &mut self.favorites);
                // `|` (not `||`) runs both, so a daily win is never skipped.
                if active.record_outcome(&mut self.stats) | active.record_daily(&mut self.daily)
                    && let Some(text) = self.update_achievements()
                {
                    let shown_at = ui.input(|input| input.time);
                    self.notice = Some(Notice { text, shown_at });
                }
                navigation
            }
            Screen::Daily => daily_screen(ui, &self.daily, Day::today()),
            Screen::Achievements => achievements_screen(ui, &self.achievements),
            Screen::Settings => settings_screen(ui, &mut self.settings, &mut self.tutorials),
            Screen::Stats { confirm_reset } => stats_screen(ui, &mut self.stats, confirm_reset),
        };
        self.show_notice(ui);
        for cue in sound::take_cues() {
            if self.settings.sound() {
                self.speaker.play(cue);
            }
        }
        if let Some(to) = navigation {
            self.navigate(to);
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.keep_open_game();
        self.saved.save(storage);
        self.settings.save(storage);
        self.stats.save(storage);
        self.tutorials.save(storage);
        self.daily.save(storage);
        self.achievements.save(storage);
        self.favorites.save(storage);
    }
}

/// `true` once when Escape is pressed; the key press is consumed so nothing else sees it.
fn escape_pressed(ui: &Ui) -> bool {
    ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape))
}

/// Title bar across the top of a screen.
///
/// # Returns
///
/// `true` when the Back button was clicked.
fn top_bar(ui: &mut Ui, title: &str, show_back: bool, actions: impl FnOnce(&mut Ui)) -> bool {
    let mut back = false;
    egui::Panel::top("top_bar").show(ui, |ui| {
        ui.horizontal(|ui| {
            back = show_back && ui.button("Back").clicked();
            ui.heading(title);
            ui.with_layout(Layout::right_to_left(Align::Center), actions);
        });
    });
    back
}

/// Lay tiles out left to right, wrapping onto new rows, inside a vertical scroll area.
fn tile_grid(ui: &mut Ui, add_tiles: impl FnOnce(&mut Ui)) {
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(16.0, 16.0);
            ui.horizontal_wrapped(add_tiles);
        });
    });
}

/// The Home screen: the search box, then the category tiles (with Favorites first), or the
/// games matching the search while one is typed.
fn home_screen(ui: &mut Ui, query: &mut String, favorites: &mut Favorites) -> Option<Navigation> {
    let mut navigation = None;
    top_bar(ui, APP_NAME, false, |ui| {
        // Right to left: Settings sits at the far right, then Stats, Achievements and Daily.
        if ui.button("Settings").clicked() {
            navigation = Some(Navigation::Settings);
        }
        if ui.button("Stats").clicked() {
            navigation = Some(Navigation::Stats);
        }
        if ui.button("Achievements").clicked() {
            navigation = Some(Navigation::Achievements);
        }
        if ui.button("Daily").clicked() {
            navigation = Some(Navigation::Daily);
        }
    });
    let open_first = search_bar(ui, query);
    if query.trim().is_empty() {
        tile_grid(ui, |ui| {
            navigation = navigation.or(home_tiles(ui, favorites));
        });
        return navigation;
    }
    let found = search(query);
    if open_first && let Some(first) = found.first() {
        return Some(Navigation::Game(first.id()));
    }
    if found.is_empty() {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.label(format!("No games match \"{}\".", query.trim()));
        });
        return navigation;
    }
    tile_grid(ui, |ui| {
        navigation = navigation.or(game_tiles(ui, found.iter().copied(), favorites));
    });
    navigation
}

/// The search box under the Home screen's title bar. Ctrl+F (Cmd+F on a Mac) moves to it
/// and Escape clears it.
///
/// # Returns
///
/// Whether Enter was pressed in it, to open the best match.
fn search_bar(ui: &mut Ui, query: &mut String) -> bool {
    let mut entered = false;
    egui::Panel::top("search_bar").show(ui, |ui| {
        ui.horizontal(|ui| {
            let label = ui.label("Search");
            let response = ui
                .add(
                    egui::TextEdit::singleline(query)
                        .hint_text("Game name, kind of game or category")
                        .desired_width(320.0),
                )
                .labelled_by(label.id);
            if ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::F)) {
                response.request_focus();
            }
            entered = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if !query.is_empty() && (ui.button("Clear").clicked() || escape_pressed(ui)) {
                query.clear();
            }
        });
    });
    entered
}

/// The Favorites tile and the category tiles.
fn home_tiles(ui: &mut Ui, favorites: &Favorites) -> Option<Navigation> {
    let mut navigation = None;
    let count = format!("{} games", favorites.len());
    let favorite_lines = if favorites.is_empty() {
        [
            "Press Favorite in a game, or right-click its tile, to keep it here",
            "",
        ]
    } else {
        ["The games you marked as favorites", count.as_str()]
    };
    if tile(ui, CATEGORY_TILE_SIZE, None, "Favorites", &favorite_lines).clicked() {
        navigation = Some(Navigation::Favorites);
    }
    for category in Category::ALL {
        let count = format!("{} games", category.games().count());
        let lines = [category.description(), count.as_str()];
        if tile(
            ui,
            CATEGORY_TILE_SIZE,
            Some(category),
            category.name(),
            &lines,
        )
        .clicked()
        {
            navigation = Some(Navigation::Category(category));
        }
    }
    navigation
}

/// A tile for each of `games` that opens it; right-clicking one adds it to the favorites or
/// takes it off.
fn game_tiles(
    ui: &mut Ui,
    games: impl Iterator<Item = &'static GameInfo>,
    favorites: &mut Favorites,
) -> Option<Navigation> {
    let mut navigation = None;
    for game in games {
        let favorite = favorites.contains(game.id());
        let lines = [
            game.players(),
            game.summary(),
            if favorite { "Favorite" } else { "" },
        ];
        let response = tile(ui, GAME_TILE_SIZE, None, game.name(), &lines);
        if response.clicked() {
            navigation = Some(Navigation::Game(game.id()));
        }
        response.context_menu(|ui| {
            let label = if favorite {
                "Remove from Favorites"
            } else {
                "Add to Favorites"
            };
            if ui.button(label).clicked() {
                favorites.toggle(game.id());
                ui.close();
            }
        });
    }
    navigation
}

fn category_screen(
    ui: &mut Ui,
    category: Category,
    favorites: &mut Favorites,
) -> Option<Navigation> {
    let mut navigation = None;
    if top_bar(ui, category.name(), true, |_| {}) || escape_pressed(ui) {
        navigation = Some(Navigation::Home);
    }
    tile_grid(ui, |ui| {
        navigation = navigation.or(game_tiles(ui, category.games(), favorites));
    });
    navigation
}

fn favorites_screen(ui: &mut Ui, favorites: &mut Favorites) -> Option<Navigation> {
    let mut navigation = None;
    if top_bar(ui, "Favorites", true, |_| {}) || escape_pressed(ui) {
        navigation = Some(Navigation::Home);
    }
    if favorites.is_empty() {
        egui::CentralPanel::default().show(ui, |ui| {
            ui.label(
                "No favorites yet. Press Favorite at the top of a game, or right-click a \
                 game's tile, to keep it here.",
            );
        });
        return navigation;
    }
    // Collected first: right-clicking a tile may change the favorites while they are drawn.
    let games: Vec<&'static GameInfo> = favorites.games().collect();
    tile_grid(ui, |ui| {
        navigation = navigation.or(game_tiles(ui, games.into_iter(), favorites));
    });
    navigation
}

fn game_screen(
    ui: &mut Ui,
    active: &mut ActiveGame,
    favorites: &mut Favorites,
) -> Option<Navigation> {
    let title = if active.daily.is_some() {
        Cow::Owned(format!("Daily {}", active.info.name()))
    } else {
        Cow::Borrowed(active.info.name())
    };
    let back = top_bar(ui, &title, true, |ui| {
        if ui.button("Help").clicked() {
            active.help_open = !active.help_open;
        }
        if ui
            .add_enabled(active.game.can_undo(), egui::Button::new("Undo"))
            .clicked()
        {
            active.game.undo();
        }
        // The network opponent may start the new game instead.
        if ui.button("New game").clicked() || active.game.wants_restart() {
            active.game.new_game();
            active.recorded = false;
        }
        // Laid out right to left, so this sits left of New game and Help stays rightmost.
        let id = active.info.id();
        if ui
            .selectable_label(favorites.contains(id), "Favorite")
            .on_hover_text("Keep this game on the Home screen's Favorites")
            .clicked()
        {
            favorites.toggle(id);
        }
    });
    egui::Panel::bottom("status_bar").show(ui, |ui| {
        let status = active.game.status();
        // A tournament round adds its progress, or once over, what New game does next.
        match active
            .game
            .opponent()
            .and_then(|opponent| opponent.tournament_note(active.game.outcome()))
        {
            Some(note) => ui.label(format!("{status}  |  {note}")),
            None => ui.label(status),
        };
    });
    egui::CentralPanel::default().show(ui, |ui| active.game.ui(ui));
    help_window(ui.ctx(), active.info, &mut active.help_open);
    if active.tutorial_open
        && let Some(choice) = tutorial::show(ui.ctx(), active.info)
    {
        active.tutorial_open = false;
        active.help_open = choice == tutorial::Choice::Help;
    }

    // Escape closes the welcome or Help first; another press leaves the game.
    if escape_pressed(ui) {
        if active.tutorial_open || active.help_open {
            active.tutorial_open = false;
            active.help_open = false;
        } else {
            return Some(active.back);
        }
    }
    back.then_some(active.back)
}

/// Keyboard controls shared by every game, listed at the end of each Help window.
const KEYBOARD_HELP: [&str; 5] = [
    "Arrow keys show a blue highlight and move it between squares, cards or piles.",
    "Enter or Space acts on the highlighted spot, just like clicking it.",
    "F does what a right-click does, such as flagging a mine or marking a square empty.",
    "Tab moves between buttons and Enter presses them; Escape goes back.",
    "On a game controller the D-pad or left stick moves the highlight, A acts like Enter, \
     X like F, B goes back, and the shoulder buttons move between buttons.",
];

/// How to play against someone on another computer, listed in the Help window of each
/// game that supports it.
const NETWORK_HELP: [&str; 5] = [
    "Choose LAN to play someone on another computer of the same network, each running \
     GameForge.",
    "One player presses Host and reads out the address shown; the other types it after \
     \"or join at\" and presses Join.",
    "The host moves first; in Backgammon the host plays White and the opening roll \
     decides. For the other player, Chess, Shogi and Checkers boards turn around so their \
     own pieces are at the bottom.",
    "New game on either computer starts a new game on both. There is no Undo over the \
     network, except taking back a Backgammon step before pressing Done.",
    FIREWALL_HELP,
];

/// How a tournament against the computer runs, listed in the Help window of each game with
/// a choice of opponent (the same games as network play).
const TOURNAMENT_HELP: [&str; 3] = [
    "Choose Tournament to play three rounds against the computer: Easy, then Medium, then \
     Hard. The status bar shows the round.",
    "Win a round and New game plays the next; lose and New game starts again from Easy. A \
     drawn or unfinished round is played again.",
    "Winning the Hard round wins the tournament: Stats counts it under Titles, and it \
     earns achievements.",
];

/// Help shared by the card games whose seats people on other computers can take.
const TABLE_HELP: [&str; 6] = [
    "Press Network to play with people on other computers of the same network, each \
     running GameForge.",
    "One player presses Host a table and reads out the address shown; the others type it \
     after \"or join at\" and press Join. The host presses Start once everyone has joined.",
    "The computer plays every seat nobody takes, and takes over the seat of anyone who \
     leaves.",
    "Each computer is sent only its own player's cards: the host's computer holds the deck \
     and checks every play.",
    "New game on the host deals everyone a new game; on another computer it leaves the \
     table. Network games are not saved.",
    FIREWALL_HELP,
];

/// The firewall advice in both kinds of network help.
const FIREWALL_HELP: &str = "Hosting may make your firewall ask whether GameForge may accept \
                             connections: allow it on private networks only.";

/// The shared Help window: goal, each non-empty section of the game's help, then the
/// keyboard controls.
fn help_window(ctx: &egui::Context, info: &GameInfo, open: &mut bool) {
    let help = info.help();
    egui::Window::new(format!("How to play: {}", info.name()))
        .open(open)
        .collapsible(false)
        .default_width(480.0)
        .max_width(560.0)
        .vscroll(true)
        .show(ctx, |ui| {
            ui.heading("Goal");
            ui.label(help.goal());
            for section in help.sections() {
                ui.add_space(8.0);
                ui.heading(section.title);
                for (index, line) in section.lines.iter().enumerate() {
                    // One label per line so long lines wrap to the window width.
                    if section.numbered {
                        ui.label(format!("{}. {line}", index + 1));
                    } else {
                        ui.label(format!("- {line}"));
                    }
                }
            }
            if info.network_play() {
                ui.add_space(8.0);
                ui.heading("Tournament");
                for line in TOURNAMENT_HELP {
                    ui.label(format!("- {line}"));
                }
            }
            let network: Option<&[&str]> = if info.network_play() {
                Some(&NETWORK_HELP)
            } else if info.table_play() {
                Some(&TABLE_HELP)
            } else {
                None
            };
            if let Some(lines) = network {
                ui.add_space(8.0);
                ui.heading("Network play");
                for line in lines {
                    ui.label(format!("- {line}"));
                }
            }
            ui.add_space(8.0);
            ui.heading("Keyboard and controller");
            for line in KEYBOARD_HELP {
                ui.label(format!("- {line}"));
            }
        });
}

fn settings_screen(
    ui: &mut Ui,
    settings: &mut Settings,
    tutorials: &mut Tutorials,
) -> Option<Navigation> {
    let back = top_bar(ui, "Settings", true, |_| {});
    egui::CentralPanel::default().show(ui, |ui| {
        egui::Grid::new("settings_grid")
            .num_columns(2)
            .spacing([24.0, 12.0])
            .show(ui, |ui| {
                ui.label("Theme");
                ui.horizontal(|ui| {
                    for theme in AppTheme::ALL {
                        if ui
                            .selectable_label(settings.theme() == theme, theme.name())
                            .clicked()
                        {
                            settings.set_theme(theme);
                            theme.apply(ui.ctx());
                        }
                    }
                });
                ui.end_row();

                let zoom_label = ui.label("Zoom");
                ui.horizontal(|ui| {
                    let mut percent = settings.zoom() * 100.0;
                    let slider =
                        egui::Slider::new(&mut percent, MIN_ZOOM * 100.0..=MAX_ZOOM * 100.0)
                            .step_by(10.0)
                            .suffix("%");
                    let mut changed = ui.add(slider).labelled_by(zoom_label.id).changed();
                    if ui.button("Reset").clicked() {
                        percent = 100.0;
                        changed = true;
                    }
                    if changed {
                        settings.set_zoom(percent / 100.0);
                        ui.ctx().set_zoom_factor(settings.zoom());
                    }
                });
                ui.end_row();

                ui.label("Animations");
                let mut animations = settings.animations();
                if ui.checkbox(&mut animations, "Play animations").changed() {
                    settings.set_animations(animations);
                    settings.apply_animations(ui.ctx());
                }
                ui.end_row();

                ui.label("Sound");
                let mut sound = settings.sound();
                if ui.checkbox(&mut sound, "Play sound effects").changed() {
                    settings.set_sound(sound);
                }
                ui.end_row();

                let mut look = settings.look();
                ui.label("Card back");
                ui.horizontal(|ui| {
                    for back in CardBack::ALL {
                        ui.selectable_value(&mut look.card_back, back, back.name());
                    }
                });
                ui.end_row();

                ui.label("Chess and Checkers board");
                ui.horizontal(|ui| {
                    for theme in BoardTheme::ALL {
                        ui.selectable_value(&mut look.board, theme, theme.name());
                    }
                });
                ui.end_row();

                ui.label("Shogi pieces");
                ui.horizontal(|ui| {
                    for pieces in ShogiPieces::ALL {
                        ui.selectable_value(&mut look.shogi, pieces, pieces.name());
                    }
                });
                ui.end_row();

                ui.label("Colors");
                ui.checkbox(&mut look.color_blind, "Color-blind friendly")
                    .on_hover_text(
                        "A four-color deck, and colors for Code Breaker pegs and Minesweeper \
                         numbers that stay distinct with color blindness",
                    );
                ui.end_row();
                if look != settings.look() {
                    settings.set_look(look, ui.ctx());
                }

                ui.label("Tutorials");
                if ui
                    .add_enabled(
                        !tutorials.is_empty(),
                        egui::Button::new("Show tutorials again"),
                    )
                    .clicked()
                {
                    tutorials.reset();
                }
                ui.end_row();
            });
        ui.add_space(12.0);
        ui.weak("Ctrl + scroll wheel, Ctrl + = and Ctrl + - also change the zoom.");
    });
    (back || escape_pressed(ui)).then_some(Navigation::Home)
}

/// How each daily challenge is set up, for the Daily screen.
fn daily_setup(id: GameId) -> &'static str {
    match id {
        GameId::Sudoku => "Medium puzzle",
        GameId::Minesweeper => "Intermediate: 16 x 16, 40 mines",
        GameId::Klondike => "Draw one",
        _ => "",
    }
}

/// Today's challenges, whether each is done, its streak and a button to play it.
fn daily_screen(ui: &mut Ui, daily: &Daily, today: Day) -> Option<Navigation> {
    let back = top_bar(ui, "Daily challenge", true, |_| {});
    let mut navigation = None;
    egui::CentralPanel::default().show(ui, |ui| {
        ui.label(
            "The same puzzles for everyone today. A win from the Daily screen completes a \
             challenge; new ones start at midnight UTC.",
        );
        ui.add_space(12.0);
        egui::Grid::new("daily_grid")
            .num_columns(5)
            .spacing([24.0, 12.0])
            .striped(true)
            .show(ui, |ui| {
                for header in ["Game", "Setup", "Today", "Streak", ""] {
                    ui.strong(header);
                }
                ui.end_row();
                for id in daily::GAMES {
                    let entry = daily.get(id);
                    let name = id.info().name();
                    ui.label(name);
                    ui.label(daily_setup(id));
                    ui.label(if entry.done_on(today) {
                        "Done"
                    } else {
                        "Not yet"
                    });
                    ui.label(format!("{} (best {})", entry.streak(today), entry.best()));
                    if ui.button(format!("Play {name}")).clicked() {
                        navigation = Some(Navigation::DailyGame(id));
                    }
                    ui.end_row();
                }
            });
    });
    if back || escape_pressed(ui) {
        return Some(Navigation::Home);
    }
    navigation
}

/// Every achievement with how to earn it and, once earned, the day it was.
fn achievements_screen(ui: &mut Ui, earned: &Achievements) -> Option<Navigation> {
    let title = format!(
        "Achievements: {} of {}",
        earned.count(),
        achievements::ALL.len()
    );
    let back = top_bar(ui, &title, true, |_| {});
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("achievements_grid")
                .num_columns(3)
                .spacing([24.0, 12.0])
                .striped(true)
                .show(ui, |ui| {
                    for achievement in &achievements::ALL {
                        let day = earned.earned_on(achievement);
                        if day.is_some() {
                            ui.strong(achievement.name);
                        } else {
                            ui.weak(achievement.name);
                        }
                        ui.label(achievement.description);
                        ui.label(day.map_or_else(
                            || "Locked".to_owned(),
                            |day| format!("Earned {}", day.date()),
                        ));
                        ui.end_row();
                    }
                });
        });
    });
    (back || escape_pressed(ui)).then_some(Navigation::Home)
}

/// The stats table: one row per game finished at least once, in catalog order.
fn stats_screen(ui: &mut Ui, stats: &mut Stats, confirm_reset: &mut bool) -> Option<Navigation> {
    let back = top_bar(ui, "Stats", true, |ui| {
        if *confirm_reset {
            if ui.button("No, keep them").clicked() {
                *confirm_reset = false;
            }
            if ui.button("Yes, reset all").clicked() {
                stats.reset_all();
                *confirm_reset = false;
            }
            ui.label("Reset every game's record?");
        } else if ui
            .add_enabled(!stats.is_empty(), egui::Button::new("Reset all"))
            .clicked()
        {
            *confirm_reset = true;
        }
    });
    egui::CentralPanel::default().show(ui, |ui| {
        if stats.is_empty() {
            ui.label("No games finished yet. Results appear here as you win, lose or draw.");
            return;
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("stats_grid")
                .num_columns(11)
                .striped(true)
                .spacing([20.0, 8.0])
                .show(ui, |ui| {
                    for heading in [
                        "Game", "Played", "Won", "Lost", "Drawn", "Win rate", "Streak", "Best",
                    ] {
                        ui.strong(heading);
                    }
                    ui.strong("Titles")
                        .on_hover_text("Tournaments won against the computer on every level");
                    ui.strong("Recent").on_hover_text(
                        "The last 30 results, oldest first: wins rise in blue, losses drop in \
                         red, draws are gray marks on the line",
                    );
                    ui.label("");
                    ui.end_row();
                    for info in &CATALOG {
                        let record = stats.get(info.id());
                        let Some(rate) = record.win_rate() else {
                            continue;
                        };
                        ui.label(info.name());
                        for count in [record.played(), record.won(), record.lost(), record.drawn()]
                        {
                            ui.label(count.to_string());
                        }
                        ui.label(format!("{:.0}%", rate * 100.0));
                        ui.label(record.streak().to_string());
                        ui.label(record.best_streak().to_string());
                        ui.label(record.tournaments().to_string());
                        results_chart(ui, record.recent());
                        if ui.small_button(format!("Reset {}", info.name())).clicked() {
                            stats.reset(info.id());
                        }
                        ui.end_row();
                    }
                });
        });
    });
    (back || escape_pressed(ui)).then_some(Navigation::Home)
}

#[cfg(test)]
mod tests {
    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use gameforge_core::ai::Difficulty;

    use crate::games::Opponent;

    fn harness() -> Harness<'static, GameForgeApp> {
        Harness::builder()
            .with_size([1280.0, 900.0])
            .build_eframe(|creation_context| GameForgeApp::new(creation_context))
    }

    fn click(harness: &mut Harness<'_, GameForgeApp>, label: &str) {
        harness.get_by_label(label).click();
        harness.run();
    }

    fn press_escape(harness: &mut Harness<'_, GameForgeApp>) {
        harness.key_press(Key::Escape);
        harness.run();
    }

    #[test]
    fn home_shows_a_tile_for_every_category() {
        let harness = harness();

        for category in Category::ALL {
            harness.get_by_label(category.name());
        }
    }

    #[test]
    fn home_to_game_to_help_and_back_again() {
        let mut harness = harness();

        click(&mut harness, "Card Games");
        click(&mut harness, "Texas Hold 'em");
        click(&mut harness, "Start playing");
        click(&mut harness, "Help");
        harness.get_by_label("Goal");
        press_escape(&mut harness);
        assert!(
            harness.query_by_label("Goal").is_none(),
            "Escape closes Help"
        );
        click(&mut harness, "Back");
        harness.get_by_label("Texas Hold 'em");
        click(&mut harness, "Back");

        harness.get_by_label("Board Games");
        assert!(matches!(harness.state().screen, Screen::Home));
    }

    #[test]
    fn a_tournament_shows_its_round_in_the_status_bar_and_its_rules_in_help() {
        let mut harness = harness();

        click(&mut harness, "Board Games");
        click(&mut harness, "Tic-Tac-Toe");
        click(&mut harness, "Start playing");
        click(&mut harness, "Tournament");
        harness.get_by_label_contains("|  Tournament round 1 of 3 (Easy)");
        click(&mut harness, "Help");

        harness.get_by_label_contains("Choose Tournament to play three rounds");
    }

    /// Type `text` into the Home screen's search box.
    fn search_for(harness: &mut Harness<'_, GameForgeApp>, text: &str) {
        harness
            .get_by_role(egui::accesskit::Role::TextInput)
            .click();
        harness.run();
        harness
            .get_by_role(egui::accesskit::Role::TextInput)
            .type_text(text);
        harness.run();
    }

    #[test]
    fn a_favorite_shows_on_home_and_its_game_goes_back_to_favorites() {
        let mut harness = harness();
        click(&mut harness, "Board Games");
        click(&mut harness, "Go");
        click(&mut harness, "Start playing");

        click(&mut harness, "Favorite");
        assert!(harness.state().favorites.contains(GameId::Go));
        click(&mut harness, "Back");
        click(&mut harness, "Back");
        click(&mut harness, "Favorites");
        click(&mut harness, "Go");
        click(&mut harness, "Back");

        assert!(matches!(harness.state().screen, Screen::Favorites));
    }

    #[test]
    fn right_clicking_a_tile_adds_it_to_the_favorites() {
        let mut harness = harness();
        click(&mut harness, "Arcade");

        harness.get_by_label("Snake").click_secondary();
        harness.run();
        click(&mut harness, "Add to Favorites");

        assert!(harness.state().favorites.contains(GameId::Snake));
    }

    #[test]
    fn searching_lists_matches_and_enter_opens_the_best_one() {
        let mut harness = harness();

        search_for(&mut harness, "sudoku");
        harness.get_by_label("Math Sudoku");
        assert!(
            harness.query_by_label("Board Games").is_none(),
            "results replace categories"
        );
        harness.key_press(Key::Enter);
        harness.run();

        let Screen::Game(active) = &harness.state().screen else {
            panic!("Enter opens a game");
        };
        assert_eq!(active.info.id(), GameId::Sudoku);
        click(&mut harness, "Start playing");
        click(&mut harness, "Back");
        assert!(matches!(harness.state().screen, Screen::Home));
        assert_eq!(
            harness.state().search,
            "sudoku",
            "the search is still there"
        );
        click(&mut harness, "Clear");
        harness.get_by_label("Board Games");
    }

    #[test]
    fn a_search_with_no_match_says_so() {
        let mut harness = harness();

        search_for(&mut harness, "zebra");

        harness.get_by_label_contains("No games match");
    }

    #[test]
    fn every_catalog_game_opens_with_help_and_returns_to_its_category() {
        let mut harness = harness();

        for category in Category::ALL {
            click(&mut harness, category.name());
            for game in category.games() {
                click(&mut harness, game.name());
                click(&mut harness, "Start playing");
                click(&mut harness, "Help");
                harness.get_by_label(game.help().goal());
                press_escape(&mut harness);
                press_escape(&mut harness);
                assert!(matches!(harness.state().screen, Screen::Category(c) if c == category));
            }
            press_escape(&mut harness);
            assert!(matches!(harness.state().screen, Screen::Home));
        }
    }

    /// The open game's saved form, if a game is open.
    fn open_game_snapshot(harness: &Harness<'_, GameForgeApp>) -> Option<String> {
        match &harness.state().screen {
            Screen::Game(active) => active.game.snapshot(),
            _ => None,
        }
    }

    #[test]
    fn leaving_a_game_and_coming_back_resumes_it() {
        let mut harness = harness();
        click(&mut harness, "Brain Games");
        click(&mut harness, "Sudoku");
        click(&mut harness, "Start playing");
        let dealt = open_game_snapshot(&harness).expect("Sudoku is open");

        click(&mut harness, "Back");
        click(&mut harness, "Sudoku");

        // A new game would be a fresh random puzzle; the same one means it resumed.
        assert_eq!(open_game_snapshot(&harness), Some(dealt));
    }

    #[test]
    fn the_sound_switch_turns_sound_effects_off() {
        let mut harness = harness();
        assert!(harness.state().settings.sound(), "sound starts on");

        click(&mut harness, "Settings");
        click(&mut harness, "Play sound effects");

        assert!(!harness.state().settings.sound());
    }

    #[test]
    fn the_color_blind_switch_changes_the_look() {
        let mut harness = harness();

        click(&mut harness, "Settings");
        click(&mut harness, "Color-blind friendly");

        assert!(harness.state().settings.look().color_blind);
        assert!(
            crate::look::Look::of(&harness.ctx).color_blind,
            "the look is in effect at once"
        );
    }

    #[test]
    fn choosing_light_theme_switches_to_light_mode() {
        let mut harness = harness();

        click(&mut harness, "Settings");
        click(&mut harness, "Light");

        assert_eq!(harness.state().settings.theme(), AppTheme::Light);
        assert!(!harness.ctx.global_style().visuals.dark_mode);
    }

    #[test]
    fn ctrl_scroll_zooms_in_and_stays_within_limits() {
        let mut harness = harness();

        harness.input_mut().events.push(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 3.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::CTRL,
        });
        harness.run_steps(10);
        let zoomed = harness.ctx.zoom_factor();

        assert!(zoomed > 1.0, "zoom factor {zoomed} should grow");
        assert!((harness.state().settings.zoom() - zoomed).abs() < f32::EPSILON);

        harness.input_mut().events.push(egui::Event::Zoom(100.0));
        harness.run_steps(10);
        assert!((harness.ctx.zoom_factor() - MAX_ZOOM).abs() < f32::EPSILON);
    }

    /// A game whose result and undo history the test sets directly.
    #[derive(Debug, Default, serde::Serialize)]
    struct Scripted {
        #[serde(skip)]
        outcome: Option<Outcome>,
        can_undo: bool,
        seed: Option<u64>,
        opponent: Option<Opponent>,
    }

    impl Game for Scripted {
        fn new_game(&mut self) {}

        fn can_undo(&self) -> bool {
            self.can_undo
        }

        fn status(&self) -> std::borrow::Cow<'_, str> {
            std::borrow::Cow::Borrowed("")
        }

        fn ui(&mut self, _ui: &mut Ui) {}

        fn outcome(&self) -> Option<Outcome> {
            self.outcome
        }

        fn opponent(&self) -> Option<Opponent> {
            self.opponent
        }

        fn seed(&self) -> Option<u64> {
            self.seed
        }
    }

    #[test]
    fn results_are_recorded_once_and_again_after_a_fresh_start() {
        let mut stats = Stats::default();
        let mut active = ActiveGame {
            info: GameId::Chess.info(),
            game: Box::new(Scripted {
                outcome: Some(Outcome::Won),
                can_undo: true,
                seed: None,
                opponent: None,
            }),
            help_open: false,
            tutorial_open: false,
            recorded: false,
            daily: None,
            back: Navigation::Home,
        };
        let set = |active: &mut ActiveGame, outcome, can_undo| {
            active.game = Box::new(Scripted {
                outcome,
                can_undo,
                seed: None,
                opponent: None,
            });
        };

        active.record_outcome(&mut stats);
        active.record_outcome(&mut stats);
        // Undoing the winning move and replaying it does not count again.
        set(&mut active, None, true);
        active.record_outcome(&mut stats);
        set(&mut active, Some(Outcome::Won), true);
        active.record_outcome(&mut stats);
        assert_eq!(stats.get(GameId::Chess).played(), 1);
        // A new hand (no result, nothing to undo) re-arms the count.
        set(&mut active, None, false);
        active.record_outcome(&mut stats);
        set(&mut active, Some(Outcome::Lost), false);
        active.record_outcome(&mut stats);

        let record = stats.get(GameId::Chess);
        assert_eq!((record.won(), record.lost()), (1, 1));
    }

    #[test]
    fn only_winning_the_hard_round_counts_a_tournament() {
        let mut stats = Stats::default();
        let mut active = ActiveGame {
            info: GameId::Chess.info(),
            game: Box::new(Scripted::default()),
            help_open: false,
            tutorial_open: false,
            recorded: false,
            daily: None,
            back: Navigation::Home,
        };

        for (level, outcome) in [
            (Difficulty::Easy, Outcome::Won),
            (Difficulty::Hard, Outcome::Lost),
            (Difficulty::Hard, Outcome::Won),
        ] {
            active.game = Box::new(Scripted {
                outcome: Some(outcome),
                opponent: Some(Opponent::Tournament(level)),
                ..Scripted::default()
            });
            active.recorded = false;
            active.record_outcome(&mut stats);
        }

        let record = stats.get(GameId::Chess);
        assert_eq!((record.won(), record.tournaments()), (2, 1));
    }

    #[test]
    fn stats_screen_lists_records_and_resets_them() {
        let mut harness = harness();
        harness
            .state_mut()
            .stats
            .record(GameId::Chess, Outcome::Won);
        harness.run();

        click(&mut harness, "Stats");
        harness.get_by_label("Chess");
        click(&mut harness, "Reset all");
        click(&mut harness, "No, keep them");
        assert!(!harness.state().stats.is_empty());
        click(&mut harness, "Reset all");
        click(&mut harness, "Yes, reset all");

        assert!(harness.state().stats.is_empty());
        harness
            .get_by_label("No games finished yet. Results appear here as you win, lose or draw.");
    }

    #[test]
    fn stats_screen_charts_recent_results_in_words_for_screen_readers() {
        let mut harness = harness();
        for outcome in [Outcome::Won, Outcome::Lost, Outcome::Drawn] {
            harness.state_mut().stats.record(GameId::Reversi, outcome);
        }
        harness.run();

        click(&mut harness, "Stats");

        harness.get_by_label("Last 3 results, oldest first: won, lost, drawn");
    }

    #[test]
    fn welcome_shows_on_first_launch_only_and_opens_help() {
        let mut harness = harness();
        click(&mut harness, "Brain Games");

        click(&mut harness, "Minesweeper");
        harness.get_by_label("Welcome to Minesweeper");
        click(&mut harness, "Open Help");
        harness.get_by_label("How to play: Minesweeper");
        press_escape(&mut harness);
        press_escape(&mut harness);
        click(&mut harness, "Minesweeper");

        assert!(harness.query_by_label("Welcome to Minesweeper").is_none());
        assert!(!harness.state().tutorials.is_empty());
    }

    #[test]
    fn daily_screen_opens_todays_deal_and_a_win_completes_it() {
        let mut harness = harness();

        click(&mut harness, "Daily");
        click(&mut harness, "Play Sudoku");
        click(&mut harness, "Start playing");
        let Screen::Game(active) = &harness.state().screen else {
            panic!("a game is open");
        };
        let today = Day::today();
        assert_eq!(active.game.seed(), Some(today.seed(GameId::Sudoku)));
        assert_eq!(active.daily, Some(today));
        click(&mut harness, "Back");

        assert!(matches!(harness.state().screen, Screen::Daily));
        assert!(!harness.state().daily.get(GameId::Sudoku).done_on(today));
    }

    #[test]
    fn only_a_win_of_todays_deal_counts() {
        let today = Day::today();
        let mut daily = Daily::default();
        let won = |seed| -> Box<dyn Game> {
            Box::new(Scripted {
                outcome: Some(Outcome::Won),
                can_undo: false,
                seed,
                opponent: None,
            })
        };
        let mut active = ActiveGame {
            info: GameId::Sudoku.info(),
            game: won(Some(1)),
            help_open: false,
            tutorial_open: false,
            recorded: false,
            daily: Some(today),
            back: Navigation::Home,
        };

        // A win of another deal, such as one started from the level picker.
        active.record_daily(&mut daily);
        assert!(!daily.get(GameId::Sudoku).done_on(today));
        active.game = won(Some(today.seed(GameId::Sudoku)));
        active.record_daily(&mut daily);

        assert!(daily.get(GameId::Sudoku).done_on(today));
    }

    #[test]
    fn a_first_win_shows_a_notice_and_appears_on_the_achievements_screen() {
        let mut harness = harness();
        harness.state_mut().screen = Screen::Game(ActiveGame {
            info: GameId::Chess.info(),
            game: Box::new(Scripted {
                outcome: Some(Outcome::Won),
                can_undo: false,
                seed: None,
                opponent: None,
            }),
            help_open: false,
            tutorial_open: false,
            recorded: false,
            daily: None,
            back: Navigation::Category(Category::Board),
        });
        harness.run();

        harness.get_by_label("Achievement earned: First win");
        click(&mut harness, "Back");
        click(&mut harness, "Back");
        click(&mut harness, "Achievements");

        harness.get_by_label("Achievements: 1 of 13");
        harness.get_by_label(&format!("Earned {}", Day::today().date()));
    }

    #[test]
    fn choosing_a_card_back_and_board_saves_and_applies_them() {
        let mut harness = harness();
        click(&mut harness, "Settings");

        click(&mut harness, "Crimson");
        click(&mut harness, "Stone");
        click(&mut harness, "Japanese");

        let look = harness.state().settings.look();
        assert_eq!(
            (look.card_back, look.board, look.shogi),
            (CardBack::Crimson, BoardTheme::Stone, ShogiPieces::Japanese)
        );
        assert_eq!(crate::look::Look::of(&harness.ctx), look);
    }
}
