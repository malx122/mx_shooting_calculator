//! The command palette: Ctrl/⌘K, then type. A number is a range ("300"),
//! "wind 4 from 9" sets the wind, "angle -10" the shot angle; a few
//! letters find a gun, a bullet, a target, a page or a setting. Enter does
//! the first; the arrows choose another. A shortcut for those who want
//! one: everything it does can be done on the pages too.

use ballistics_store::Catalog;
use eframe::egui::{self, Key, RichText};

use super::{Action, App, Data, MenuSheet, Page};
use crate::calculator::{Inputs, MAX_RANGE_M};
use crate::i18n::{target_name, tr, trf};
use crate::theme::{self, ThemeChoice};
use crate::units::{Quantity, UnitPrefs};

/// The most commands listed at once.
const SHOWN: usize = 9;

#[derive(Default)]
pub(super) struct Palette {
    open: bool,
    query: String,
    /// The command Enter runs.
    selected: usize,
    /// The palette just opened: put the cursor in it.
    focus: bool,
}

/// What a command does.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Run {
    Goto(Page),
    /// Shoot at this range, metres.
    Range(f64),
    /// The wind's speed (m/s) and where it comes from (o'clock), each if
    /// given.
    Wind(Option<f64>, Option<f64>),
    /// The shot angle, degrees.
    Angle(f64),
    Gun(String),
    Bullet(String),
    Target(Option<String>),
    Look(ThemeChoice),
    Field,
    Sheet(MenuSheet),
    Sync,
    Import,
    Export,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Command {
    pub label: String,
    /// What kind of thing it is, shown at the right.
    pub kind: &'static str,
    pub run: Run,
}

impl Command {
    fn new(label: impl Into<String>, kind: &'static str, run: Run) -> Command {
        Command {
            label: label.into(),
            kind,
            run,
        }
    }
}

/// A number as typed, with a comma or a point.
fn number(word: &str) -> Option<f64> {
    word.replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite())
}

/// "wind 4 from 9", "wind 4", "from 9", "w 4 9": the speed in the hunter's
/// unit and the clock. None when the text isn't about the wind.
fn wind(words: &[&str], u: &UnitPrefs) -> Option<(Option<f64>, Option<f64>)> {
    let named =
        |word: &str, names: &[&str]| names.iter().any(|name| name.eq_ignore_ascii_case(word));
    let wind_words = ["wind", "w", tr("wind")];
    let from_words = ["from", "fr", "@", tr("from")];
    let mut rest = words;
    let mut speed = None;
    let mut clock = None;
    let about_wind = match rest.first() {
        Some(first) if named(first, &wind_words) => {
            rest = &rest[1..];
            true
        }
        Some(first) if named(first, &from_words) => true,
        _ => return None,
    };
    if let Some(value) = rest.first().and_then(|word| number(word)) {
        speed = Some(u.unit(Quantity::WindSpeed).base(value.max(0.0)));
        rest = &rest[1..];
    }
    if rest.first().is_some_and(|word| named(word, &from_words)) {
        rest = &rest[1..];
    }
    if let Some(value) = rest.first().and_then(|word| number(word)) {
        let hour = value.rem_euclid(12.0);
        clock = Some(if hour < 0.25 { 12.0 } else { hour });
        rest = &rest[1..];
    }
    (about_wind && rest.is_empty() && (speed.is_some() || clock.is_some()))
        .then_some((speed, clock))
}

/// The commands that answer what was typed, best first.
pub(super) fn commands(query: &str, data: &Data, inputs: &Inputs, u: &UnitPrefs) -> Vec<Command> {
    let query = query.trim();
    let lower = query.to_lowercase();
    let words: Vec<&str> = query.split_whitespace().collect();
    let mut found = Vec::new();

    // Numbers first: they are what is typed most.
    if let [word] = words[..]
        && let Some(value) = number(word)
        && value > 0.0
    {
        let unit = u.unit(Quantity::Distance);
        let metres = unit.base(value);
        if (5.0..=MAX_RANGE_M).contains(&metres) {
            found.push(Command::new(
                trf!("Range {}", u.format(Quantity::Distance, metres)),
                tr("Shot"),
                Run::Range(metres),
            ));
        }
    }
    if let Some((speed, clock)) = wind(&words, u) {
        let label = match (speed, clock) {
            (Some(speed), Some(clock)) => trf!(
                "Wind {} from {} o'clock",
                u.format(Quantity::WindSpeed, speed),
                clock
            ),
            (Some(speed), None) => trf!("Wind {}", u.format(Quantity::WindSpeed, speed)),
            (None, Some(clock)) => trf!("Wind from {} o'clock", clock),
            (None, None) => String::new(),
        };
        found.push(Command::new(label, tr("Shot"), Run::Wind(speed, clock)));
    }
    if let [first, value] = words[..]
        && ["angle", "a", tr("angle")]
            .iter()
            .any(|name| name.eq_ignore_ascii_case(first))
        && let Some(degrees) = number(value)
        && degrees.abs() <= 60.0
    {
        found.push(Command::new(
            trf!("Shot angle {:+.0}°", degrees),
            tr("Shot"),
            Run::Angle(degrees),
        ));
    }

    let matches = |text: &str| {
        let text = text.to_lowercase();
        !lower.is_empty() && lower.split_whitespace().all(|word| text.contains(word))
    };
    // With nothing typed: the places, so the palette shows what it is for.
    let all = lower.is_empty();

    for rifle in &data.rifles {
        let label = format!(
            "{} · {}",
            rifle.name,
            crate::widgets::caliber_name(&rifle.caliber)
        );
        if matches(&label) {
            found.push(Command::new(label, tr("Gun"), Run::Gun(rifle.id.clone())));
        }
    }
    for shotgun in &data.shotguns {
        let label = format!(
            "{} · {}",
            shotgun.name,
            crate::widgets::shotgun_caliber_name(&shotgun.caliber)
        );
        if matches(&label) {
            found.push(Command::new(label, tr("Gun"), Run::Gun(shotgun.id.clone())));
        }
    }
    // The bullets that fit the rifle on Calculate.
    if let Some(rifle) = data
        .rifles
        .iter()
        .find(|rifle| Some(&rifle.id) == inputs.rifle_id.as_ref())
    {
        for bullet in data.bullets.iter().filter(|b| b.caliber == rifle.caliber) {
            let label = bullet.display_name();
            if matches(&label) {
                found.push(Command::new(
                    label,
                    tr("Bullet"),
                    Run::Bullet(bullet.id.clone()),
                ));
            }
        }
    }
    for page in super::navigation::PLACES.into_iter().chain([
        Page::Compare,
        Page::Cards,
        Page::ShotLog,
        Page::Sessions,
        Page::Settings,
    ]) {
        if all || matches(page.name()) {
            found.push(Command::new(page.name(), tr("Go to"), Run::Goto(page)));
        }
    }
    if !all {
        for target in data
            .targets
            .iter()
            .chain(Catalog::builtin().targets.iter())
            .filter(|target| target.matches(&lower) || matches(target_name(target)))
            .take(6)
        {
            found.push(Command::new(
                target_name(target),
                tr("Target"),
                Run::Target(Some(target.id.clone())),
            ));
        }
    }
    let rest: [(&str, &'static str, Run); 13] = [
        (tr("No target"), tr("Target"), Run::Target(None)),
        (tr("Field mode"), tr("View"), Run::Field),
        (tr("Sun"), tr("Look"), Run::Look(ThemeChoice::Sun)),
        (tr("Dark"), tr("Look"), Run::Look(ThemeChoice::Dark)),
        (tr("Night"), tr("Look"), Run::Look(ThemeChoice::Night)),
        (tr("Units"), tr("Settings"), Run::Sheet(MenuSheet::Units)),
        (
            tr("Language"),
            tr("Settings"),
            Run::Sheet(MenuSheet::Language),
        ),
        (
            tr("Hunting rules"),
            tr("Settings"),
            Run::Sheet(MenuSheet::Country),
        ),
        (tr("Sync"), tr("Settings"), Run::Sync),
        (
            tr("Garmin watch"),
            tr("Settings"),
            Run::Sheet(MenuSheet::Watch),
        ),
        (tr("Import backup…"), tr("Settings"), Run::Import),
        (tr("Export backup"), tr("Settings"), Run::Export),
        (
            tr("What's new"),
            tr("Settings"),
            Run::Sheet(MenuSheet::WhatsNew),
        ),
    ];
    for (label, kind, run) in rest {
        if matches(label) {
            found.push(Command::new(label, kind, run));
        }
    }
    found
}

impl Palette {
    pub(super) fn is_open(&self) -> bool {
        self.open
    }
}

impl App {
    /// Opens the palette with Ctrl/⌘K (and from the sidebar's search row).
    pub(super) fn open_palette(&mut self) {
        self.palette.open = true;
        self.palette.focus = true;
        self.palette.query.clear();
        self.palette.selected = 0;
    }

    /// The palette, when open, over the page.
    pub(super) fn palette(&mut self, context: &egui::Context) {
        let shortcut = egui::KeyboardShortcut::new(egui::Modifiers::COMMAND, Key::K);
        // Not while typing in a field of a page on Windows or Linux: there
        // Ctrl-K is the field's own key. And not over a dialog that waits
        // for an answer: going elsewhere would answer it for another page.
        let mac = matches!(
            context.os(),
            egui::os::OperatingSystem::Mac | egui::os::OperatingSystem::IOS
        );
        let dialog = self.menu.is_some()
            || self.import.is_some()
            || self.sync.dialog_open()
            || self.sync.offered.is_some()
            || self.discard_asked.is_some();
        let free = self.palette.open || (!dialog && (mac || !context.egui_wants_keyboard_input()));
        if free && context.input_mut(|input| input.consume_shortcut(&shortcut)) {
            if self.palette.open {
                self.palette.open = false;
            } else {
                self.open_palette();
            }
        }
        if !self.palette.open {
            return;
        }
        let found = commands(
            &self.palette.query,
            &self.data,
            &self.calculator.inputs,
            &self.units,
        );
        let last = found.len().min(SHOWN).saturating_sub(1);
        // The arrows and Enter are the palette's, before the text field
        // sees them.
        let (down, up, enter, escape) = context.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::NONE, Key::ArrowDown),
                input.consume_key(egui::Modifiers::NONE, Key::ArrowUp),
                input.consume_key(egui::Modifiers::NONE, Key::Enter),
                input.consume_key(egui::Modifiers::NONE, Key::Escape),
            )
        });
        if down {
            self.palette.selected = (self.palette.selected + 1).min(last);
        }
        if up {
            self.palette.selected = self.palette.selected.saturating_sub(1);
        }
        self.palette.selected = self.palette.selected.min(last);
        let mut run = enter
            .then(|| found.get(self.palette.selected).cloned())
            .flatten();
        let mut close = escape;

        let palette = theme::palette(context);
        let screen = context.content_rect();
        let width = (screen.width() - 32.0).min(520.0);
        let modal = egui::Modal::new(egui::Id::unique("command-palette"))
            .frame(
                egui::Frame::new()
                    .fill(palette.background)
                    .stroke(theme::hairline(palette.stroke))
                    .corner_radius(14)
                    .inner_margin(12),
            )
            .show(context, |ui| {
                ui.set_width(width);
                let before = self.palette.query.clone();
                let field = ui.add(
                    egui::TextEdit::singleline(&mut self.palette.query)
                        .hint_text(tr("A range, “wind 4 from 9”, a gun, a target, a page…"))
                        .desired_width(f32::INFINITY)
                        .font(egui::FontId::proportional(18.0))
                        .margin(egui::vec2(10.0, 8.0)),
                );
                if std::mem::take(&mut self.palette.focus) {
                    field.request_focus();
                    // Once more, so the cursor is there before the first key.
                    ui.ctx().request_repaint();
                }
                if self.palette.query != before {
                    self.palette.selected = 0;
                }
                ui.add_space(4.0);
                if found.is_empty() {
                    ui.weak(tr("Nothing matches. Try a range, a gun or a page."));
                }
                for (index, command) in found.iter().take(SHOWN).enumerate() {
                    let chosen = index == self.palette.selected;
                    let (rect, response) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 34.0),
                        egui::Sense::click(),
                    );
                    if chosen || response.hovered() {
                        ui.painter().rect_filled(
                            rect,
                            egui::CornerRadius::same(8),
                            if chosen {
                                palette.raised
                            } else {
                                palette.chrome
                            },
                        );
                    }
                    ui.painter().text(
                        rect.left_center() + egui::vec2(10.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        &command.label,
                        egui::FontId::proportional(15.0),
                        if chosen { palette.accent } else { palette.text },
                    );
                    ui.painter().text(
                        rect.right_center() - egui::vec2(10.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        command.kind,
                        egui::FontId::proportional(12.0),
                        palette.text_muted,
                    );
                    if response.clicked() {
                        run = Some(command.clone());
                    }
                }
                ui.add_space(4.0);
                ui.label(
                    RichText::new(tr("↑ ↓ to choose · Enter to do it · Esc to close"))
                        .small()
                        .color(palette.text_muted),
                );
            });
        if modal.should_close() {
            close = true;
        }
        if let Some(command) = run {
            self.run(context, command.run);
            close = true;
        }
        if close {
            self.palette.open = false;
        }
    }

    /// Does what a command says.
    pub(super) fn run(&mut self, context: &egui::Context, run: Run) {
        let inputs = &mut self.calculator.inputs;
        match run {
            Run::Goto(Page::Settings) => {
                if self.page != Page::Settings {
                    self.toggle_settings();
                }
            }
            Run::Goto(page) => self.page = page,
            Run::Range(metres) => {
                inputs.target_range_m = metres;
                self.page = Page::Calculate;
            }
            Run::Wind(speed, clock) => {
                if let Some(speed) = speed {
                    inputs.wind_speed = speed;
                }
                if let Some(clock) = clock {
                    inputs.wind_clock = clock;
                }
                self.page = Page::Calculate;
            }
            Run::Angle(degrees) => {
                inputs.inclination_degrees = degrees;
                self.page = Page::Calculate;
            }
            Run::Gun(id) => {
                self.calculator.set_gun(id);
                self.page = Page::Calculate;
            }
            Run::Bullet(id) => {
                inputs.bullet_id = Some(id);
                self.page = Page::Calculate;
            }
            Run::Target(target) => {
                self.calculator.set_target(target);
                self.page = Page::Calculate;
            }
            Run::Look(look) => self.set_theme(context, look),
            Run::Field => {
                self.calculator.set_field_mode(true);
                self.page = Page::Calculate;
            }
            Run::Sheet(sheet) => self.menu = Some(sheet),
            Run::Sync => self.open_sync(),
            Run::Import => self.apply(Action::ImportBackup),
            Run::Export => self.export(),
        }
    }
}

#[cfg(test)]
mod tests {
    use ballistics_store::Store;

    use super::*;

    fn found(query: &str, app: &App) -> Vec<Command> {
        commands(query, &app.data, &app.calculator.inputs, &app.units)
    }

    fn demo() -> App {
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        app
    }

    #[test]
    fn a_number_is_a_range_and_words_set_the_wind_and_the_angle() {
        let app = demo();
        assert_eq!(found("300", &app)[0].run, Run::Range(300.0));
        assert_eq!(found(" 187,5 ", &app)[0].run, Run::Range(187.5));
        assert!(
            found("3", &app)
                .iter()
                .all(|c| !matches!(c.run, Run::Range(_)))
        );
        assert!(found("99999", &app).is_empty());
        assert_eq!(
            found("wind 4 from 9", &app)[0].run,
            Run::Wind(Some(4.0), Some(9.0))
        );
        assert_eq!(found("w 2,5", &app)[0].run, Run::Wind(Some(2.5), None));
        assert_eq!(
            found("wind 4 9", &app)[0].run,
            Run::Wind(Some(4.0), Some(9.0))
        );
        assert_eq!(found("from 12", &app)[0].run, Run::Wind(None, Some(12.0)));
        assert_eq!(
            found("wind 3 from 0", &app)[0].run,
            Run::Wind(Some(3.0), Some(12.0))
        );
        assert!(
            found("wind", &app)
                .iter()
                .all(|c| !matches!(c.run, Run::Wind(..)))
        );
        assert!(
            found("wind 4 from 9 now", &app)
                .iter()
                .all(|c| !matches!(c.run, Run::Wind(..)))
        );
        assert_eq!(found("angle -10", &app)[0].run, Run::Angle(-10.0));
        assert!(found("angle 80", &app).is_empty());
    }

    #[test]
    fn letters_find_guns_bullets_targets_pages_and_settings() {
        let app = demo();
        let kinds =
            |query: &str| -> Vec<Run> { found(query, &app).into_iter().map(|c| c.run).collect() };
        let tikka = app
            .data
            .rifles
            .iter()
            .find(|r| r.name.contains("Tikka"))
            .unwrap();
        assert_eq!(kinds("tik"), [Run::Gun(tikka.id.clone())]);
        assert!(
            kinds("12/76").iter().any(|run| matches!(run, Run::Gun(_))),
            "shotguns too"
        );
        assert!(kinds("moose").contains(&Run::Target(Some("moose".to_owned()))));
        assert!(kinds("groups").contains(&Run::Goto(Page::Groups)));
        assert!(kinds("night").contains(&Run::Look(ThemeChoice::Night)));
        assert!(kinds("export").contains(&Run::Export));
        // Nothing typed: the places.
        let places = kinds("");
        assert_eq!(places[0], Run::Goto(Page::Calculate));
        assert!(places.iter().all(|run| matches!(run, Run::Goto(_))));
        assert!(kinds("zzzz").is_empty());
    }

    #[test]
    fn a_command_changes_the_shot_and_shows_it() {
        let context = egui::Context::default();
        crate::theme::apply(&context);
        let mut app = demo();
        app.page = Page::Groups;
        app.run(&context, Run::Wind(Some(4.0), Some(9.0)));
        assert!(app.page == Page::Calculate);
        assert_eq!(app.calculator.inputs.wind_speed, 4.0);
        assert_eq!(app.calculator.inputs.wind_clock, 9.0);
        app.run(&context, Run::Wind(None, Some(3.0)));
        assert_eq!(app.calculator.inputs.wind_speed, 4.0, "the speed is kept");
        app.run(&context, Run::Range(275.0));
        assert_eq!(app.calculator.inputs.target_range_m, 275.0);
        let tikka = app
            .data
            .rifles
            .iter()
            .find(|r| r.name.contains("Tikka"))
            .unwrap()
            .id
            .clone();
        app.calculator.inputs.bullet_id = Some("another rifle's".to_owned());
        app.run(&context, Run::Gun(tikka.clone()));
        assert_eq!(app.calculator.inputs.rifle_id, Some(tikka));
        assert_eq!(
            app.calculator.inputs.bullet_id, None,
            "a new gun, its own bullets"
        );
        app.run(&context, Run::Look(ThemeChoice::Night));
        assert_eq!(app.theme, ThemeChoice::Night);
        app.run(&context, Run::Goto(Page::Settings));
        assert!(app.page == Page::Settings);
    }
}
