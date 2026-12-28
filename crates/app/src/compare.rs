//! Compare: loads side by side, on a page of their own. A comparison is a
//! list of loads with a target and a range, named and kept on this device:
//! rifle loads as curves on one graph, range by range, and at the range;
//! shotgun loads as their patterns on the animal, and their numbers. The
//! weather and the wind are Calculate's.

use ballistics_core::{Scenario, Solution, analysis, solver};
use ballistics_shot::{from_radians, unit_label};
use ballistics_store::{Bullet, ClickUnit, Rifle, RifleLoad};
use eframe::egui::{self, Align2, Color32, RichText, vec2};
use egui_plot::{HLine, Line, LineStyle, MarkerShape, Plot, PlotPoints, Points, VLine};
use serde::{Deserialize, Serialize};

use crate::app::{Action, Data};
use crate::calculator::{Aim, Inputs, clicks_text};
use crate::i18n::{tr, trf};
use crate::shotguns::compare::{self as shells, Pick};
use crate::units::{self, Quantity};
use crate::{mobile, theme, widgets};

/// The key the comparisons are kept under, in this device's settings.
pub const SETTINGS: &str = "compare";
/// How far a rifle load is solved at least, as on Calculate: farther when
/// a rifle's range table goes farther.
const SOLVE_RANGE_M: f64 = 1200.0;
/// How many points a load's curve is drawn through.
const CURVE_POINTS: usize = 240;
/// The farthest the range of a comparison of shotgun loads goes.
const SHOTGUN_RANGE_M: f64 = 300.0;
/// A difference of this many clicks or more between two loads stands out.
const CLICKS_APART: f64 = 2.0;

/// A rifle load in a comparison.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RifleLoadRef {
    pub rifle_id: String,
    pub bullet_id: String,
}

/// What a comparison compares: rifle loads or shotgun loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Loads {
    Rifles(Vec<RifleLoadRef>),
    Shotguns(Vec<Pick>),
}

impl Loads {
    fn len(&self) -> usize {
        match self {
            Loads::Rifles(loads) => loads.len(),
            Loads::Shotguns(picks) => picks.len(),
        }
    }
}

/// How rifle loads are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RifleView {
    /// Every load as a line on one graph.
    #[default]
    Curves,
    /// What to dial at each range, a group of columns a load.
    Ranges,
    /// Each load's numbers at the comparison's range.
    Shot,
}

/// How shotgun loads are shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShotView {
    /// The same shot on the animal, a picture a load.
    #[default]
    Patterns,
    Numbers,
}

/// What the curves show against the range.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Curve {
    #[default]
    Drop,
    Wind,
    Energy,
    Velocity,
}

/// What the range-by-range table tells the hold in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HoldIn {
    /// Each rifle's own clicks.
    #[default]
    Clicks,
    Mil,
    Moa,
    /// Where a dead-on hold lands, as a length.
    Length,
}

/// A comparison the hunter keeps.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    pub id: u64,
    pub name: String,
    pub loads: Loads,
    #[serde(default)]
    pub target_id: Option<String>,
    pub range_m: f64,
    #[serde(default)]
    pub rifle_view: RifleView,
    #[serde(default)]
    pub shot_view: ShotView,
    #[serde(default)]
    pub curve: Curve,
    #[serde(default)]
    pub hold_in: HoldIn,
}

/// The comparisons, as they are kept on this device. They are not in
/// backups or sync copies.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub saved: Vec<Saved>,
    /// The id the next comparison gets.
    next_id: u64,
}

/// What the rifle loads were solved from: solved again when it changes.
/// The range isn't in it, so changing the range only reads another row.
#[derive(Clone, PartialEq)]
struct Key {
    scenarios: Vec<Scenario>,
    max_range: f64,
}

/// A rifle load of the comparison, with what it does.
struct Entry<'a> {
    rifle: &'a Rifle,
    bullet: &'a Bullet,
    name: String,
    colour: Color32,
    /// Where it is among the loads shown: its line's colour and style.
    index: usize,
    /// Where it is among the comparison's loads, shown or not.
    at: usize,
    solution: Option<&'a Solution>,
    /// How far the bullet keeps the energy and velocity the game needs.
    /// (Calculate's ethical range also counts the hunter's hit chance.)
    ethical: Option<f64>,
    /// The slowest the bullet still opens.
    min_velocity: f64,
}

pub struct ComparePage {
    pub settings: Settings,
    /// The comparison that is open; none for the list alone.
    open: Option<u64>,
    /// The open comparison's rifle loads, solved.
    solved: Option<(Key, Vec<Option<Solution>>)>,
    shells: shells::Comparison,
    /// A comparison deleted this frame, and where it was: Undo is offered.
    pub deleted: Option<(usize, Saved)>,
    /// The sheet to choose the open comparison's target from is showing.
    target_open: bool,
    target_search: String,
    /// The gun a new comparison was asked for has no ammunition: said in
    /// the list until something else is chosen.
    nothing_to_compare: bool,
}

impl ComparePage {
    pub fn new(settings: Settings) -> Self {
        Self {
            settings,
            open: None,
            solved: None,
            shells: shells::Comparison::default(),
            deleted: None,
            target_open: false,
            target_search: String::new(),
            nothing_to_compare: false,
        }
    }

    pub fn depth(&self) -> usize {
        usize::from(self.open.is_some()) + usize::from(self.target_open)
    }

    pub fn back(&mut self) {
        if self.target_open {
            self.close_targets();
        } else {
            self.open = None;
        }
    }

    fn close_targets(&mut self) {
        self.target_open = false;
        self.target_search.clear();
    }

    /// The sheet to choose the open comparison's target from: the hunter's
    /// own targets and the catalog's, with a search.
    fn target_sheet(&mut self, context: &egui::Context, data: &Data) {
        let Some(saved) = self
            .settings
            .saved
            .iter_mut()
            .find(|saved| Some(saved.id) == self.open)
        else {
            self.close_targets();
            return;
        };
        let u = units::prefs(context);
        let mut chosen: Option<Option<String>> = None;
        let current = saved.target_id.clone();
        let search = &mut self.target_search;
        let shown = mobile::sheet(context, "compare-target", tr("Target"), |ui| {
            ui.add(
                egui::TextEdit::singleline(search)
                    .hint_text(tr("Search: roe, rådjur, fox, ISSF…"))
                    .desired_width(f32::INFINITY)
                    .min_size(vec2(0.0, 40.0)),
            );
            ui.add_space(4.0);
            let row = |ui: &mut egui::Ui, target: &ballistics_store::Target| {
                mobile::list_row(
                    ui,
                    crate::i18n::target_name(target),
                    &u.format(Quantity::ShortLength, target.vital_diameter_cm),
                    current.as_deref() == Some(target.id.as_str()),
                )
                .clicked()
            };
            let query = search.trim().to_lowercase();
            if query.is_empty()
                && mobile::list_row(
                    ui,
                    tr("No target"),
                    tr("No zone to hold in, and no least energy"),
                    current.is_none(),
                )
                .clicked()
            {
                chosen = Some(None);
            }
            let mine: Vec<&ballistics_store::Target> = data
                .targets
                .iter()
                .filter(|target| target.matches(&query))
                .collect();
            if !mine.is_empty() {
                ui.add_space(6.0);
                ui.weak(tr("MY TARGETS"));
                for target in mine {
                    if row(ui, target) {
                        chosen = Some(Some(target.id.clone()));
                    }
                }
            }
            ui.add_space(6.0);
            crate::targets::catalog_groups(ui, &query, |ui, target| {
                if row(ui, target) {
                    chosen = Some(Some(target.id.clone()));
                }
            });
        });
        if let Some(target) = chosen {
            saved.target_id = target;
            self.close_targets();
        } else if shown.closed {
            self.close_targets();
        }
    }

    /// Puts a deleted comparison back where it was, and opens it.
    pub fn put_back(&mut self, index: usize, saved: Saved) {
        let at = index.min(self.settings.saved.len());
        self.open = Some(saved.id);
        self.settings.saved.insert(at, saved);
    }

    fn add(&mut self, name: String, loads: Loads, target_id: Option<String>, range_m: f64) {
        let id = self.settings.next_id.max(
            self.settings
                .saved
                .iter()
                .map(|saved| saved.id + 1)
                .max()
                .unwrap_or(1),
        );
        self.settings.next_id = id + 1;
        self.settings.saved.insert(
            0,
            Saved {
                id,
                name,
                loads,
                target_id,
                range_m,
                rifle_view: RifleView::default(),
                shot_view: ShotView::default(),
                curve: Curve::default(),
                hold_in: HoldIn::default(),
            },
        );
        self.open = Some(id);
    }

    /// Opens the comparison of a gun's loads: the one kept of that gun
    /// alone, or a new one with every bullet or shell it shoots, at the
    /// target on Calculate and the range kept for that kind of gun. False
    /// when the gun is gone or has nothing to compare.
    pub fn open_for_gun(&mut self, data: &Data, gun_id: &str, inputs: &Inputs) -> bool {
        let kept = self.settings.saved.iter().find(|saved| match &saved.loads {
            Loads::Rifles(loads) => {
                loads.iter().all(|load| load.rifle_id == gun_id)
                    && loads.iter().any(|load| resolve(data, load).is_some())
            }
            Loads::Shotguns(picks) => {
                picks.iter().all(|pick| pick.shotgun_id == gun_id)
                    && picks.iter().any(|pick| shells::stands(pick, data))
            }
        });
        if let Some(kept) = kept {
            self.open = Some(kept.id);
            return true;
        }
        self.new_for_gun(data, gun_id, inputs, inputs.barrel)
    }

    pub fn show(&mut self, ui: &mut egui::Ui, data: &Data, inputs: &Inputs) -> Vec<Action> {
        let context = &ui.ctx().clone();
        let mut actions = Vec::new();
        if self
            .open
            .is_some_and(|open| self.settings.saved.iter().all(|saved| saved.id != open))
        {
            self.open = None;
        }
        if mobile::is_narrow(context) {
            egui::CentralPanel::default().show(ui, |ui| {
                if self.open.is_none() {
                    if mobile::back_button(ui, tr("Calculate")) {
                        actions.push(Action::Back);
                    }
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.list(ui, data, inputs, true));
                } else {
                    if mobile::back_button(ui, tr("Compare")) {
                        actions.push(Action::Back);
                    }
                    egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.comparison(ui, data, inputs, &mut actions));
                }
            });
            if self.target_open {
                self.target_sheet(context, data);
            }
            return actions;
        }
        egui::Panel::left("compare-list")
            .resizable(true)
            .default_size(280.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| self.list(ui, data, inputs, false));
            });
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if self.open.is_some() {
                        self.comparison(ui, data, inputs, &mut actions);
                    } else {
                        widgets::empty_state(
                            ui,
                            tr("Choose a comparison"),
                            tr("Choose a comparison, or start a new one from a gun."),
                        );
                    }
                });
        });
        if self.target_open {
            self.target_sheet(context, data);
        }
        actions
    }

    /// The comparisons kept, and the way to a new one.
    fn list(&mut self, ui: &mut egui::Ui, data: &Data, inputs: &Inputs, phone: bool) {
        ui.heading(tr("Compare"));
        ui.weak(tr(
            "Loads side by side for the same shot. A comparison keeps its loads, target and \
             range on this device.",
        ));
        ui.add_space(4.0);
        if data.example || (data.rifles.is_empty() && data.shotguns.is_empty()) {
            ui.weak(tr(
                "Add a gun and its ammunition first: then compare its loads here.",
            ));
            return;
        }
        let mut gun = None;
        egui::ComboBox::from_id_salt("compare-new")
            .selected_text(tr("+ New comparison…"))
            .width(if phone { ui.available_width() } else { 230.0 })
            .show_ui(ui, |ui| {
                for rifle in &data.rifles {
                    let label = trf!("{} · its bullets", rifle.name);
                    if ui.selectable_label(false, label).clicked() {
                        gun = Some(rifle.id.clone());
                    }
                }
                for shotgun in &data.shotguns {
                    let label = trf!("{} · its shells", shotgun.name);
                    if ui.selectable_label(false, label).clicked() {
                        gun = Some(shotgun.id.clone());
                    }
                }
            });
        if let Some(gun) = gun
            && !self.new_for_gun(data, &gun, inputs, 0)
        {
            self.nothing_to_compare = true;
        }
        if self.nothing_to_compare {
            ui.colored_label(
                theme::palette(ui.ctx()).warning,
                tr("That gun has no ammunition to compare yet: add some under Ammunition."),
            );
        }
        ui.add_space(4.0);
        let u = units::prefs(ui.ctx());
        let mut open = None;
        for saved in &self.settings.saved {
            let detail = summary(saved, data, &u);
            let selected = self.open == Some(saved.id);
            let title = if saved.name.trim().is_empty() {
                tr("Unnamed comparison")
            } else {
                saved.name.as_str()
            };
            let clicked = if phone {
                mobile::list_row(ui, title, &detail, selected).clicked()
            } else {
                widgets::list_item(ui, title, &detail, selected).clicked()
            };
            if clicked {
                open = Some(saved.id);
            }
        }
        if let Some(open) = open {
            self.open = Some(open);
        }
        if self.open.is_some() {
            self.nothing_to_compare = false;
        }
        if self.settings.saved.is_empty() {
            ui.weak(tr(
                "No comparisons yet. Start one from a gun here, or with Compare loads on \
                 Calculate.",
            ));
        }
    }

    /// A new comparison of every load of a gun, whatever is kept already:
    /// at the target on Calculate, and the range kept there for that kind
    /// of gun. False when the gun is gone or has nothing to compare.
    fn new_for_gun(&mut self, data: &Data, gun_id: &str, inputs: &Inputs, barrel: usize) -> bool {
        let (name, loads) = if let Some(rifle) = data.rifles.iter().find(|r| r.id == gun_id) {
            (rifle.name.clone(), Loads::Rifles(rifle_loads(data, rifle)))
        } else if let Some(shotgun) = data.shotguns.iter().find(|gun| gun.id == gun_id) {
            (
                shotgun.name.clone(),
                Loads::Shotguns(shells::picks_for(data, shotgun, barrel)),
            )
        } else {
            return false;
        };
        if loads.len() == 0 {
            return false;
        }
        let range_m = inputs.range_of(matches!(loads, Loads::Shotguns(_)));
        self.add(name, loads, inputs.target_id.clone(), range_m);
        true
    }

    /// The open comparison: its name, target and range, and its loads in
    /// the view chosen.
    fn comparison(
        &mut self,
        ui: &mut egui::Ui,
        data: &Data,
        inputs: &Inputs,
        actions: &mut Vec<Action>,
    ) {
        let Some(index) = self
            .settings
            .saved
            .iter()
            .position(|saved| Some(saved.id) == self.open)
        else {
            return;
        };
        let u = units::prefs(ui.ctx());
        let saved = &mut self.settings.saved[index];
        let mut delete = false;
        ui.horizontal(|ui| {
            let room = ui.available_width() - 90.0;
            ui.add(
                egui::TextEdit::singleline(&mut saved.name)
                    .hint_text(tr("Name"))
                    .font(egui::TextStyle::Heading)
                    .desired_width(room.clamp(120.0, 420.0)),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                delete = widgets::delete_button(ui, tr("Delete"));
            });
        });
        if delete {
            let saved = self.settings.saved.remove(index);
            self.deleted = Some((index, saved));
            self.open = None;
            return;
        }
        let shotguns = matches!(saved.loads, Loads::Shotguns(_));
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Target"));
            let chosen = saved.target_id.as_deref().and_then(|id| data.target(id));
            let name = chosen.as_ref().map_or_else(
                || tr("No target").to_owned(),
                |target| crate::i18n::target_name(target).to_owned(),
            );
            if ui
                .button(format!("{name}  ▾"))
                .on_hover_text(tr("Choose the target the loads are compared on"))
                .clicked()
            {
                self.target_open = true;
            }
            ui.add_space(8.0);
            ui.label(tr("Range"));
            let farthest = if shotguns {
                SHOTGUN_RANGE_M
            } else {
                SOLVE_RANGE_M - 10.0
            };
            saved.range_m = saved.range_m.clamp(1.0, farthest);
            units::drag(
                ui,
                &mut saved.range_m,
                Quantity::Distance,
                1.0..=farthest,
                1.0,
            );
        });
        // The shot as on Calculate, at this comparison's target and range.
        let mut shot = inputs.clone();
        // A target that is gone is no target, not the app's first choice.
        shot.target_id = saved
            .target_id
            .clone()
            .filter(|id| data.target(id).is_some());
        shot.target_range_m = saved.range_m;
        if shot.target_id != inputs.target_id {
            // Limits changed on Calculate are its target's, not this one's.
            shot.min_energy_override_j = None;
            shot.min_velocity_override_mps = None;
        }
        let conditions = shot.conditions();
        ui.weak(trf!(
            "{}, wind {} from {} o'clock: the weather, the wind and the shot's angle are Calculate's.",
            u.format(Quantity::Temperature, conditions.temperature_c),
            u.format(Quantity::WindSpeed, conditions.wind_speed_mps),
            clock(conditions.wind_clock)
        ));
        ui.add_space(6.0);
        let aim = Aim::new(&shot, data);
        let range_m = saved.range_m;
        match &mut saved.loads {
            Loads::Rifles(loads) => {
                // A load whose rifle or bullet is gone is left out, and
                // kept: a delete that is undone brings it back.
                let found: Vec<(usize, &Rifle, &Bullet)> = loads
                    .iter()
                    .enumerate()
                    .filter_map(|(at, load)| {
                        let (rifle, bullet) = resolve(data, load)?;
                        Some((at, rifle, bullet))
                    })
                    .collect();
                // As far as the longest range table, as Calculate solves.
                let max_range = found
                    .iter()
                    .map(|(_, rifle, _)| rifle.table.end_m)
                    .fold(SOLVE_RANGE_M, f64::max);
                let load_of = |rifle: &Rifle, bullet: &Bullet| -> Option<&RifleLoad> {
                    data.loads
                        .iter()
                        .find(|load| load.rifle_id == rifle.id && load.bullet_id == bullet.id)
                };
                let key = Key {
                    scenarios: found
                        .iter()
                        .map(|(_, rifle, bullet)| {
                            ballistics_shot::scenario(
                                rifle,
                                bullet,
                                load_of(rifle, bullet),
                                &conditions,
                            )
                        })
                        .collect(),
                    max_range,
                };
                if self.solved.as_ref().is_none_or(|(known, _)| *known != key) {
                    let solutions = key
                        .scenarios
                        .iter()
                        .map(|scenario| solver::solve(scenario, key.max_range).ok())
                        .collect();
                    self.solved = Some((key, solutions));
                }
                let solutions = &self.solved.as_ref().expect("just solved").1;
                let palette = theme::palette(ui.ctx());
                let one_rifle = found.iter().all(|(_, rifle, _)| rifle.id == found[0].1.id);
                let entries: Vec<Entry<'_>> = found
                    .iter()
                    .zip(solutions)
                    .enumerate()
                    .map(|(index, (&(at, rifle, bullet), solution))| {
                        let min_velocity = aim.min_velocity_mps.unwrap_or_else(|| {
                            ballistics_shot::min_velocity(bullet, inputs.min_velocity)
                        });
                        Entry {
                            rifle,
                            bullet,
                            name: if one_rifle {
                                bullet.display_name()
                            } else {
                                format!("{} · {}", rifle.name, bullet.display_name())
                            },
                            colour: theme::series(palette, index),
                            index,
                            at,
                            solution: solution.as_ref(),
                            ethical: solution.as_ref().zip(aim.min_energy_j).and_then(
                                |(solution, energy)| {
                                    analysis::ethical_limit(solution, energy, min_velocity)
                                },
                            ),
                            min_velocity,
                        }
                    })
                    .collect();
                let mut remove = None;
                let mut add = Vec::new();
                loads_row(ui, data, &entries, actions, &mut remove, &mut add);
                ui.add_space(6.0);
                if entries.is_empty() {
                    ui.weak(tr("Add a load to compare."));
                } else {
                    widgets::segments(
                        ui,
                        &mut saved.rifle_view,
                        &[
                            (RifleView::Curves, tr("Curves")),
                            (RifleView::Ranges, tr("Range by range")),
                            (RifleView::Shot, tr("At the range")),
                        ],
                    );
                    ui.add_space(8.0);
                    match saved.rifle_view {
                        RifleView::Curves => {
                            curves(ui, saved.id, &entries, &aim, range_m, &mut saved.curve);
                        }
                        RifleView::Ranges => {
                            ranges(ui, &entries, range_m, &mut saved.hold_in);
                        }
                        RifleView::Shot => at_the_range(ui, &entries, &aim, range_m, actions),
                    }
                }
                if let Some(index) = remove
                    && index < loads.len()
                {
                    loads.remove(index);
                }
                for load in add {
                    if !loads.contains(&load) {
                        loads.push(load);
                    }
                }
            }
            Loads::Shotguns(picks) => {
                let near = picks.first().map(|pick| pick.shotgun_id.clone());
                widgets::segments(
                    ui,
                    &mut saved.shot_view,
                    &[
                        (ShotView::Patterns, tr("Patterns")),
                        (ShotView::Numbers, tr("Numbers")),
                    ],
                );
                ui.add_space(8.0);
                let target = aim.target.as_ref();
                let asked = match saved.shot_view {
                    ShotView::Patterns => self.shells.patterns(
                        ui,
                        data,
                        picks,
                        target,
                        range_m,
                        inputs.target_speed,
                        &conditions,
                    ),
                    ShotView::Numbers => {
                        self.shells
                            .numbers(ui, data, picks, target, range_m, &conditions)
                    }
                };
                if let Some(pick) = asked.shoot {
                    actions.push(Action::CalculateWithBarrel(
                        pick.shotgun_id,
                        pick.shell_id,
                        pick.barrel,
                    ));
                }
                ui.add_space(8.0);
                self.shells.add_row(ui, data, picks, near.as_deref());
            }
        }
    }
}

/// Every bullet of the rifle's caliber, as its loads.
fn rifle_loads(data: &Data, rifle: &Rifle) -> Vec<RifleLoadRef> {
    data.bullets
        .iter()
        .filter(|bullet| bullet.caliber == rifle.caliber)
        .map(|bullet| RifleLoadRef {
            rifle_id: rifle.id.clone(),
            bullet_id: bullet.id.clone(),
        })
        .collect()
}

/// The rifle and bullet a load stands for; none when one is gone or the
/// bullet is no longer of the rifle's caliber.
fn resolve<'a>(data: &'a Data, load: &RifleLoadRef) -> Option<(&'a Rifle, &'a Bullet)> {
    let rifle = data.rifles.iter().find(|rifle| rifle.id == load.rifle_id)?;
    let bullet = data
        .bullets
        .iter()
        .find(|bullet| bullet.id == load.bullet_id)?;
    (bullet.caliber == rifle.caliber).then_some((rifle, bullet))
}

/// "3 loads · Browning X-Bolt · Moose · 150 m": a comparison in the list.
fn summary(saved: &Saved, data: &Data, u: &units::UnitPrefs) -> String {
    let mut guns: Vec<&str> = Vec::new();
    let mut gun = |id: &str| {
        let name = data
            .rifles
            .iter()
            .map(|rifle| (&rifle.id, &rifle.name))
            .chain(data.shotguns.iter().map(|gun| (&gun.id, &gun.name)))
            .find(|(other, _)| other.as_str() == id)
            .map(|(_, name)| name.as_str());
        if let Some(name) = name
            && !guns.contains(&name)
        {
            guns.push(name);
        }
    };
    match &saved.loads {
        Loads::Rifles(loads) => loads.iter().for_each(|load| gun(&load.rifle_id)),
        Loads::Shotguns(picks) => picks.iter().for_each(|pick| gun(&pick.shotgun_id)),
    }
    let shown = match &saved.loads {
        Loads::Rifles(loads) => loads
            .iter()
            .filter(|load| resolve(data, load).is_some())
            .count(),
        Loads::Shotguns(picks) => picks
            .iter()
            .filter(|pick| shells::stands(pick, data))
            .count(),
    };
    let mut parts = vec![match shown {
        1 => tr("1 load").to_owned(),
        count => trf!("{} loads", count),
    }];
    if !guns.is_empty() {
        parts.push(guns.join(", "));
    }
    if let Some(target) = saved.target_id.as_deref().and_then(|id| data.target(id)) {
        parts.push(crate::i18n::target_name(&target).to_owned());
    }
    parts.push(u.format(Quantity::Distance, saved.range_m));
    parts.join(" · ")
}

/// A clock hour as it is said: 12, 3, 4.5.
fn clock(hour: f64) -> String {
    let hour = if hour < 0.75 { hour + 12.0 } else { hour };
    if (hour - hour.round()).abs() < 0.05 {
        format!("{hour:.0}")
    } else {
        format!("{hour:.1}")
    }
}

/// A short piece of a load's line: its colour, and in the night look, where
/// every colour is red, its dashes.
fn swatch(ui: &mut egui::Ui, colour: Color32, index: usize) {
    let (rect, _) = ui.allocate_exact_size(vec2(22.0, 12.0), egui::Sense::hover());
    let stroke = egui::Stroke::new(2.5_f32, colour);
    let (left, right) = (rect.left_center(), rect.right_center());
    match line_style(ui.ctx(), index) {
        LineStyle::Solid => {
            ui.painter().line_segment([left, right], stroke);
        }
        LineStyle::Dashed { .. } => {
            ui.painter()
                .extend(egui::Shape::dashed_line(&[left, right], stroke, 6.0, 3.0));
        }
        LineStyle::Dotted { .. } => {
            ui.painter()
                .extend(egui::Shape::dotted_line(&[left, right], colour, 5.0, 1.5));
        }
    }
}

/// A load's line: solid by day for the first six, which their colours tell
/// apart; in the night look, where every colour is red, the loads after
/// the first are dashed and dotted.
fn line_style(context: &egui::Context, index: usize) -> LineStyle {
    // By day the colours tell six lines apart; the next six are dashed.
    let turn = if theme::is_night(context) {
        index
    } else {
        index / 6
    };
    match turn % 4 {
        0 => LineStyle::Solid,
        1 => LineStyle::Dashed { length: 10.0 },
        2 => LineStyle::Dotted { spacing: 6.0 },
        _ => LineStyle::Dashed { length: 4.0 },
    }
}

/// The loads, each with its line's colour and a ✖ to take it out; a click
/// on one shoots with it. And the way to add another.
fn loads_row(
    ui: &mut egui::Ui,
    data: &Data,
    entries: &[Entry<'_>],
    actions: &mut Vec<Action>,
    remove: &mut Option<usize>,
    add: &mut Vec<RifleLoadRef>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for entry in entries {
            swatch(ui, entry.colour, entry.index);
            let name = ui
                .add(egui::Label::new(&entry.name).sense(egui::Sense::click()))
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(tr("Shoot with this load"));
            if name.clicked() {
                actions.push(Action::CalculateWith(
                    entry.rifle.id.clone(),
                    entry.bullet.id.clone(),
                ));
            }
            if ui
                .small_button("✖")
                .on_hover_text(tr("Take it out of the comparison"))
                .clicked()
            {
                *remove = Some(entry.at);
            }
            ui.add_space(10.0);
        }
        let has = |rifle: &Rifle, bullet: &Bullet| {
            entries
                .iter()
                .any(|entry| entry.rifle.id == rifle.id && entry.bullet.id == bullet.id)
        };
        egui::ComboBox::from_id_salt("compare-add")
            .selected_text(tr("+ Add a load…"))
            .width(200.0)
            .show_ui(ui, |ui| {
                for rifle in &data.rifles {
                    let missing: Vec<&Bullet> = data
                        .bullets
                        .iter()
                        .filter(|bullet| bullet.caliber == rifle.caliber && !has(rifle, bullet))
                        .collect();
                    if missing.len() > 1
                        && ui
                            .selectable_label(false, trf!("{} · all its bullets", rifle.name))
                            .clicked()
                    {
                        add.extend(missing.iter().map(|bullet| RifleLoadRef {
                            rifle_id: rifle.id.clone(),
                            bullet_id: bullet.id.clone(),
                        }));
                    }
                    for bullet in missing {
                        let label = format!("{} · {}", rifle.name, bullet.display_name());
                        if ui.selectable_label(false, label).clicked() {
                            add.push(RifleLoadRef {
                                rifle_id: rifle.id.clone(),
                                bullet_id: bullet.id.clone(),
                            });
                        }
                    }
                }
            });
    });
}

/// What a curve reads at a range, in base units: metres up, metres right,
/// joules, m/s.
fn value(curve: Curve, solution: &Solution, range: f64) -> Option<f64> {
    let row = solution.at(range)?;
    Some(match curve {
        Curve::Drop => row.drop,
        Curve::Wind => row.windage,
        Curve::Energy => row.energy_j,
        Curve::Velocity => row.velocity,
    })
}

/// The first range where what `reads` makes of the bullet's velocity falls
/// under `least`: 0 when it is under it from the muzzle, none when it never
/// falls under it on the solved path.
fn falls_under(solution: &Solution, least: f64, reads: impl Fn(f64) -> f64) -> Option<f64> {
    let samples = &solution.samples;
    let value = |index: usize| reads(samples[index].velocity);
    if samples.is_empty() {
        return None;
    }
    if value(0) < least {
        return Some(0.0);
    }
    let after = (1..samples.len()).find(|&index| value(index) < least)?;
    let (near, far) = (&samples[after - 1], &samples[after]);
    let (high, low) = (value(after - 1), value(after));
    let share = if high > low {
        (high - least) / (high - low)
    } else {
        0.0
    };
    Some(near.range + (far.range - near.range) * share)
}

/// Every load as a line against the range: its drop, wind drift, energy or
/// velocity, with the zone or the minimum it is held to, and a dot where
/// each load leaves it.
fn curves(
    ui: &mut egui::Ui,
    id: u64,
    entries: &[Entry<'_>],
    aim: &Aim,
    range_m: f64,
    curve: &mut Curve,
) {
    let u = units::prefs(ui.ctx());
    let palette = theme::palette(ui.ctx());
    let phone = mobile::is_narrow(ui.ctx());
    ui.horizontal_wrapped(|ui| {
        for (choice, label) in [
            (Curve::Drop, tr("Drop")),
            (Curve::Wind, tr("Wind drift")),
            (Curve::Energy, tr("Energy")),
            (Curve::Velocity, tr("Velocity")),
        ] {
            ui.selectable_value(curve, choice, label);
        }
    });
    let curve = *curve;
    let quantity = match curve {
        Curve::Drop | Curve::Wind => Quantity::ShortLength,
        Curve::Energy => Quantity::Energy,
        Curve::Velocity => Quantity::Speed,
    };
    // Lengths are solved in metres and shown from centimetres.
    let scale = match curve {
        Curve::Drop | Curve::Wind => 100.0,
        Curve::Energy | Curve::Velocity => 1.0,
    };
    let x = |metres: f64| u.show(Quantity::Distance, metres);
    let y = |base: f64| u.show(quantity, base * scale);
    // As far as the first rifle's range table goes, and past the range.
    let table_end = entries[0].rifle.table.end_m;
    let far = table_end
        .max(range_m * 1.25)
        .clamp(50.0, table_end.max(SOLVE_RANGE_M));
    let zone = aim.vital_diameter_cm.map(|cm| cm / 200.0);
    let energy = |solution: &Solution, velocity: f64| 0.5 * solution.mass_kg * velocity * velocity;

    // Where each load runs out: how far a dead-on hold stays in the zone,
    // or where the bullet falls under the least it is held to.
    let runs_out: Vec<Option<f64>> = entries
        .iter()
        .map(|entry| {
            let solution = entry.solution?;
            match curve {
                Curve::Drop => {
                    Some(analysis::point_blank_with_zero(solution, zone? * 2.0)?.far_limit)
                }
                Curve::Energy => falls_under(
                    solution,
                    aim.min_energy_j.filter(|least| *least > 0.0)?,
                    |velocity| energy(solution, velocity),
                ),
                Curve::Velocity => {
                    aim.min_energy_j?;
                    falls_under(solution, entry.min_velocity, |velocity| velocity)
                }
                Curve::Wind => None,
            }
        })
        .collect();

    let y_label = match curve {
        Curve::Drop => trf!(
            "Height above line of sight ({})",
            u.label(Quantity::ShortLength)
        ),
        Curve::Wind => trf!("Wind drift ({})", u.label(Quantity::ShortLength)),
        Curve::Energy => trf!("Energy ({})", u.label(Quantity::Energy)),
        Curve::Velocity => trf!("Velocity ({})", u.label(Quantity::Speed)),
    };
    let height = if phone { 260.0 } else { 340.0 };
    let context = ui.ctx().clone();
    // A view panned or zoomed is one comparison's view of one curve in one
    // unit: another starts fitted to its own lines.
    let mut plot = Plot::new(("compare-curves", id, curve as u8, u.label(quantity)))
        .height(height)
        .x_axis_label(trf!("Range ({})", u.label(Quantity::Distance)))
        // The page scrolls with the wheel; zooming needs ⌘/Ctrl or a pinch.
        .allow_scroll(false)
        .allow_boxed_zoom(false)
        .include_x(0.0)
        .include_x(x(far));
    if !phone {
        plot = plot.y_axis_label(y_label.clone());
    }
    if let (Curve::Drop, Some(zone)) = (curve, zone) {
        plot = plot.include_y(y(zone) * 2.0);
    }
    let shown = plot.show(ui, |plot_ui| {
        match curve {
            Curve::Drop => {
                if let Some(zone) = zone {
                    let name = capitalised(aim.zone_name());
                    plot_ui.hline(HLine::new(&name, y(zone)).color(palette.good));
                    plot_ui.hline(HLine::new(&name, -y(zone)).color(palette.good));
                }
                plot_ui.hline(HLine::new(tr("Line of sight"), 0.0).color(palette.text_muted));
            }
            Curve::Wind => {
                plot_ui.hline(HLine::new(tr("Line of sight"), 0.0).color(palette.text_muted));
            }
            Curve::Energy => {
                if let Some(least) = aim.min_energy_j.filter(|least| *least > 0.0) {
                    plot_ui.hline(
                        HLine::new(tr("Minimum energy"), u.show(Quantity::Energy, least))
                            .color(palette.alarm),
                    );
                }
            }
            Curve::Velocity => {}
        }
        for entry in entries {
            let Some(solution) = entry.solution else {
                continue;
            };
            // Read as the numbers under the graph are read, so a canted
            // rifle's line and its numbers agree.
            let path: Vec<[f64; 2]> = (0..=CURVE_POINTS)
                .filter_map(|step| {
                    let range = far * step as f64 / CURVE_POINTS as f64;
                    Some([x(range), y(value(curve, solution, range)?)])
                })
                .collect();
            plot_ui.line(
                Line::new(&entry.name, PlotPoints::from(path))
                    .width(2.2_f32)
                    .color(entry.colour)
                    .style(line_style(&context, entry.index)),
            );
        }
        plot_ui.vline(VLine::new(tr("Range"), x(range_m)).color(palette.text));
        // A dot on each line where the load runs out.
        for (entry, at) in entries.iter().zip(&runs_out) {
            let reads = at
                .filter(|at| *at <= far)
                .zip(entry.solution)
                .and_then(|(at, solution)| Some((at, value(curve, solution, at)?)));
            if let Some((at, reads)) = reads {
                plot_ui.points(
                    Points::new(&entry.name, vec![[x(at), y(reads)]])
                        .shape(MarkerShape::Circle)
                        .radius(4.5)
                        .color(entry.colour),
                );
            }
        }
        plot_ui.pointer_coordinate()
    });
    // What every load reads where the pointer is, or at the range.
    let pointed = shown
        .inner
        .filter(|_| shown.response.hovered())
        .map(|point| units::unit_of(ui, Quantity::Distance).base(point.x))
        .filter(|range| (0.0..=far).contains(range));
    let reading = pointed.unwrap_or(range_m);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        ui.label(
            RichText::new(trf!(
                "At {}:",
                u.format(Quantity::Distance, reading.round())
            ))
            .strong(),
        );
        ui.add_space(6.0);
        for entry in entries {
            swatch(ui, entry.colour, entry.index);
            let reads = entry
                .solution
                .and_then(|solution| value(curve, solution, reading.round().max(1.0)));
            let text = match reads {
                Some(reads) => match curve {
                    Curve::Drop | Curve::Wind => u.format_signed(quantity, reads * scale),
                    Curve::Energy | Curve::Velocity => u.format(quantity, reads),
                },
                None => tr("doesn't reach").to_owned(),
            };
            ui.label(format!("{} {}", entry.name, text));
            ui.add_space(10.0);
        }
    });
    // How far each load goes before it runs out, in words beside the dots.
    let limit = match curve {
        Curve::Drop if zone.is_some() => Some(tr("Dead-on hold to:").to_owned()),
        Curve::Energy => aim
            .min_energy_j
            .filter(|least| *least > 0.0)
            .map(|least| trf!("Under {} from:", u.format(Quantity::Energy, least))),
        Curve::Velocity if aim.min_energy_j.is_some() => {
            Some(tr("Too slow to open from:").to_owned())
        }
        _ => None,
    };
    if let Some(limit) = limit {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(RichText::new(limit).strong());
            ui.add_space(6.0);
            for (entry, at) in entries.iter().zip(&runs_out) {
                swatch(ui, entry.colour, entry.index);
                let text = match *at {
                    None => "–".to_owned(),
                    Some(at) if at < 0.5 => tr("the muzzle").to_owned(),
                    Some(at) => u.format(Quantity::Distance, at.round()),
                };
                ui.label(format!("{} {}", entry.name, text));
                ui.add_space(10.0);
            }
        });
    }
    ui.add_space(4.0);
    let note = match curve {
        Curve::Drop if zone.is_some() => trf!(
            "The two thin lines are the edges of the {}. The dot on a load's line is how far a \
             dead-on hold stays inside it.",
            aim.zone_name()
        ),
        Curve::Drop => tr("Where a dead-on hold lands: up positive.").to_owned(),
        Curve::Wind => tr(
            "How far the wind on Calculate moves each bullet, with its spin drift: right positive.",
        )
        .to_owned(),
        Curve::Energy if aim.min_energy_j.is_some_and(|least| least > 0.0) => tr(
            "The level line is the least energy for the target. The dot on a load's line is \
             where it falls under it.",
        )
        .to_owned(),
        Curve::Energy => tr("Each bullet's energy as it flies.").to_owned(),
        Curve::Velocity if aim.min_energy_j.is_some() => {
            tr("The dot on a load's line is where its bullet gets too slow to open as it should.")
                .to_owned()
        }
        Curve::Velocity => tr("Each bullet's velocity as it flies.").to_owned(),
    };
    let how = if phone {
        tr("Drag to pan, pinch to zoom, double-tap to fit.")
    } else {
        tr(
            "Point at the graph to read every load there. Drag to pan, ⌘/Ctrl + scroll to zoom, \
            double-click to fit.",
        )
    };
    ui.small(format!("{note} {how}"));
}

/// "Vital zone" from "vital zone": a name that starts a legend's line.
fn capitalised(text: &str) -> String {
    let mut letters = text.chars();
    match letters.next() {
        Some(first) => first.to_uppercase().chain(letters).collect(),
        None => String::new(),
    }
}

/// Whole clicks with their sign: +3, 0, -2.
fn signed(clicks: i64) -> String {
    if clicks == 0 {
        "0".to_owned()
    } else {
        format!("{clicks:+}")
    }
}

/// A load's hold at a range, as the table shows it.
struct Shown {
    up: String,
    wind: String,
}

/// The loads range by range: what to dial or hold for each, a group of
/// columns a load, and with two loads how far apart they are.
fn ranges(ui: &mut egui::Ui, entries: &[Entry<'_>], range_m: f64, hold_in: &mut HoldIn) {
    let u = units::prefs(ui.ctx());
    let palette = theme::palette(ui.ctx());
    let phone = mobile::is_narrow(ui.ctx());
    let length = u.label(Quantity::ShortLength);
    ui.horizontal_wrapped(|ui| {
        ui.label(tr("Hold in"));
        for (choice, label) in [
            (HoldIn::Clicks, tr("clicks")),
            (HoldIn::Mil, "mil"),
            (HoldIn::Moa, "MOA"),
            (HoldIn::Length, length),
        ] {
            ui.selectable_value(hold_in, choice, label);
        }
    });
    ui.add_space(4.0);
    let hold_in = *hold_in;
    let first = entries[0].rifle;
    // The first rifle's range table gives the ranges; the comparison's own
    // range is among them.
    let mut rows: Vec<f64> = first.table.ranges().filter(|range| *range > 0.0).collect();
    if rows.iter().all(|range| (range - range_m).abs() > 0.5) {
        rows.push(range_m);
    }
    rows.sort_by(f64::total_cmp);

    let angle = |unit: ClickUnit, radians: f64| format!("{:+.2}", from_radians(unit, radians));
    let clicks =
        |rifle: &Rifle, radians: f64| from_radians(rifle.click_unit, radians) / rifle.click_value;
    let shown = |entry: &Entry<'_>, range: f64| -> Option<Shown> {
        let row = entry.solution?.at(range)?;
        Some(match hold_in {
            HoldIn::Clicks => Shown {
                up: signed(clicks(entry.rifle, row.elevation_correction).round() as i64),
                wind: signed(clicks(entry.rifle, row.windage_correction).round() as i64),
            },
            HoldIn::Mil => Shown {
                up: angle(ClickUnit::Mil, row.elevation_correction),
                wind: angle(ClickUnit::Mil, row.windage_correction),
            },
            HoldIn::Moa => Shown {
                up: angle(ClickUnit::Moa, row.elevation_correction),
                wind: angle(ClickUnit::Moa, row.windage_correction),
            },
            HoldIn::Length => Shown {
                up: u.number(Quantity::ShortLength, row.drop * 100.0, true),
                wind: u.number(Quantity::ShortLength, row.windage * 100.0, true),
            },
        })
    };
    // With two loads: the second less the first, and whether they are
    // far enough apart to matter on the first rifle's turret.
    let same_clicks = entries.len() == 2
        && entries[1].rifle.click_unit == first.click_unit
        && (entries[1].rifle.click_value - first.click_value).abs() < 1e-9;
    let apart = |range: f64| -> Option<(Shown, [bool; 2])> {
        if entries.len() != 2 {
            return None;
        }
        let one = entries[0].solution?.at(range)?;
        let other = entries[1].solution?.at(range)?;
        let up = other.elevation_correction - one.elevation_correction;
        let wind = other.windage_correction - one.windage_correction;
        // Whole clicks apart where both rifles click alike, as they are
        // dialled; otherwise the angle between them.
        let dialled = |one: f64, other: f64| {
            if same_clicks {
                (clicks(first, other).round() - clicks(first, one).round()).abs()
            } else {
                clicks(first, other - one).abs()
            }
        };
        let matters = [
            dialled(one.elevation_correction, other.elevation_correction) >= CLICKS_APART,
            dialled(one.windage_correction, other.windage_correction) >= CLICKS_APART,
        ];
        let shown = match hold_in {
            HoldIn::Clicks if same_clicks => {
                let whole = |of: &dyn Fn(&ballistics_core::RangeRow) -> f64| {
                    clicks(entries[1].rifle, of(&other)).round() as i64
                        - clicks(first, of(&one)).round() as i64
                };
                Shown {
                    up: signed(whole(&|row| row.elevation_correction)),
                    wind: signed(whole(&|row| row.windage_correction)),
                }
            }
            // Clicks of two sizes can't be told apart in clicks: the angle,
            // in the first rifle's unit.
            HoldIn::Clicks => Shown {
                up: format!(
                    "{} {}",
                    angle(first.click_unit, up),
                    unit_label(first.click_unit)
                ),
                wind: format!(
                    "{} {}",
                    angle(first.click_unit, wind),
                    unit_label(first.click_unit)
                ),
            },
            HoldIn::Mil => Shown {
                up: angle(ClickUnit::Mil, up),
                wind: angle(ClickUnit::Mil, wind),
            },
            HoldIn::Moa => Shown {
                up: angle(ClickUnit::Moa, up),
                wind: angle(ClickUnit::Moa, wind),
            },
            HoldIn::Length => Shown {
                up: u.number(Quantity::ShortLength, (other.drop - one.drop) * 100.0, true),
                wind: u.number(
                    Quantity::ShortLength,
                    (other.windage - one.windage) * 100.0,
                    true,
                ),
            },
        };
        Some((shown, matters))
    };

    // The table is drawn cell by cell, so a load's name can span its two
    // columns and the row at the range can be filled.
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::FontId::proportional(body.size * 0.84);
    let strong = egui::FontId::proportional(body.size * 1.04);
    let range_width = if phone { 40.0 } else { 64.0 };
    let gap = if phone { 8.0 } else { 22.0 };
    let row_height = if phone { 30.0 } else { 28.0 };
    let groups = entries.len();
    let wide = hold_in == HoldIn::Clicks && groups == 2 && !same_clicks;
    // The columns share the page's width, as far as a name needs: narrower
    // than that the table scrolls sideways.
    let shown_groups = groups + usize::from(groups == 2);
    let room = ui.available_width() - range_width - shown_groups as f32 * gap;
    // On a phone two loads and their difference fit without scrolling.
    let least = if phone { 46.0 } else { 70.0 };
    let cell = (room / (2.0 * shown_groups as f32))
        .clamp(least, 120.0)
        .floor();
    let difference = if wide { cell.max(96.0) } else { cell };
    let total = range_width
        + groups as f32 * (gap + 2.0 * cell)
        + if groups == 2 {
            gap + 2.0 * difference
        } else {
            0.0
        };
    let left_of = |group: usize| range_width + gap + group as f32 * (gap + 2.0 * cell);
    let any_beyond = std::cell::Cell::new(false);
    egui::ScrollArea::horizontal()
        .id_salt("compare-ranges")
        .show(ui, |ui| {
            let height = 46.0 + rows.len() as f32 * row_height;
            let (rect, _) = ui.allocate_exact_size(vec2(total, height), egui::Sense::hover());
            let painter = ui.painter_at(rect);
            let text = |x: f32, y: f32, align: Align2, text: &str, font: &egui::FontId, colour| {
                painter.text(
                    egui::pos2(rect.left() + x, rect.top() + y),
                    align,
                    text,
                    font.clone(),
                    colour,
                );
            };
            // The loads' names over their columns, cut to fit.
            let name = |x: f32, width: f32, name: &str, colour: Color32| {
                let mut job =
                    egui::text::LayoutJob::simple_singleline(name.to_owned(), body.clone(), colour);
                job.wrap = egui::text::TextWrapping::truncate_at_width(width);
                let galley = painter.layout_job(job);
                let at = egui::pos2(
                    rect.left() + x + width - galley.size().x,
                    rect.top() + 11.0 - galley.size().y / 2.0,
                );
                painter.galley(at, galley, colour);
            };
            text(
                range_width,
                33.0,
                Align2::RIGHT_CENTER,
                u.label(Quantity::Distance),
                &small,
                palette.text_muted,
            );
            let heads = |left: f32, width: f32| {
                text(
                    left + width,
                    33.0,
                    Align2::RIGHT_CENTER,
                    tr("up"),
                    &small,
                    palette.text_muted,
                );
                text(
                    left + 2.0 * width,
                    33.0,
                    Align2::RIGHT_CENTER,
                    tr("wind"),
                    &small,
                    palette.text_muted,
                );
            };
            for (group, entry) in entries.iter().enumerate() {
                name(left_of(group), 2.0 * cell, &entry.name, entry.colour);
                heads(left_of(group), cell);
            }
            if groups == 2 {
                name(
                    left_of(2),
                    2.0 * difference,
                    tr("Difference"),
                    palette.text_muted,
                );
                heads(left_of(2), difference);
            }
            painter.hline(
                rect.x_range(),
                rect.top() + 45.0,
                egui::Stroke::new(1.0_f32, palette.stroke),
            );
            for (index, &range) in rows.iter().enumerate() {
                let top = 46.0 + index as f32 * row_height;
                let middle = top + row_height / 2.0;
                let here = (range - range_m).abs() <= 0.5;
                if here {
                    painter.rect_filled(
                        egui::Rect::from_min_size(
                            rect.left_top() + vec2(0.0, top),
                            vec2(total, row_height),
                        ),
                        4.0,
                        palette.raised,
                    );
                }
                let font = if here { &strong } else { &body };
                text(
                    range_width,
                    middle,
                    Align2::RIGHT_CENTER,
                    &format!("{:.0}", u.show(Quantity::Distance, range)),
                    font,
                    if here { palette.accent } else { palette.text },
                );
                for (group, entry) in entries.iter().enumerate() {
                    let left = left_of(group);
                    let beyond = entry.ethical.is_some_and(|limit| range > limit);
                    if beyond {
                        any_beyond.set(true);
                    }
                    let colour = if beyond { palette.alarm } else { palette.text };
                    match shown(entry, range) {
                        Some(shown) => {
                            text(
                                left + cell,
                                middle,
                                Align2::RIGHT_CENTER,
                                &shown.up,
                                font,
                                colour,
                            );
                            text(
                                left + 2.0 * cell,
                                middle,
                                Align2::RIGHT_CENTER,
                                &shown.wind,
                                font,
                                colour,
                            );
                        }
                        None => text(
                            left + 2.0 * cell,
                            middle,
                            Align2::RIGHT_CENTER,
                            tr("doesn't reach"),
                            &small,
                            palette.text_muted,
                        ),
                    }
                }
                if let Some((shown, matters)) = apart(range) {
                    let left = left_of(2);
                    let colour = |matters: bool| {
                        if matters {
                            palette.accent
                        } else {
                            palette.text_muted
                        }
                    };
                    text(
                        left + difference,
                        middle,
                        Align2::RIGHT_CENTER,
                        &shown.up,
                        font,
                        colour(matters[0]),
                    );
                    text(
                        left + 2.0 * difference,
                        middle,
                        Align2::RIGHT_CENTER,
                        &shown.wind,
                        font,
                        colour(matters[1]),
                    );
                }
            }
            // Room for the scroll bar under the last row.
            ui.add_space(12.0);
        });
    let mut notes = vec![match hold_in {
        HoldIn::Clicks => {
            tr("What to dial, in each rifle's own clicks: up and right positive.").to_owned()
        }
        HoldIn::Mil | HoldIn::Moa => tr("What to dial or hold: up and right positive.").to_owned(),
        HoldIn::Length => tr("Where a dead-on hold lands: up and right positive.").to_owned(),
    }];
    if groups == 2 {
        notes.push(trf!(
            "The difference is the second load less the first, in orange where it is {:.0} \
             clicks or more.",
            CLICKS_APART
        ));
    } else if groups > 2 {
        notes.push(tr("With two loads their difference is shown too.").to_owned());
    }
    if any_beyond.get() {
        notes.push(
            tr("Red: past where that load keeps the energy and velocity the target needs.")
                .to_owned(),
        );
    }
    notes.push(trf!(
        "The ranges are those of {}'s range table.",
        first.name
    ));
    ui.small(notes.join(" "));
}

/// Each load's numbers for the shot at the comparison's range.
fn at_the_range(
    ui: &mut egui::Ui,
    entries: &[Entry<'_>],
    aim: &Aim,
    range_m: f64,
    actions: &mut Vec<Action>,
) {
    let palette = theme::palette(ui.ctx());
    let u = units::prefs(ui.ctx());
    let game = aim.min_energy_j.is_some();
    let one_unit = entries
        .iter()
        .all(|entry| entry.rifle.click_unit == entries[0].rifle.click_unit);
    egui::ScrollArea::horizontal()
        .id_salt("compare-loads")
        .show(ui, |ui| {
            egui::Grid::new("compare-loads")
                .spacing(vec2(22.0, 10.0))
                .show(ui, |ui| {
                    let heading = |ui: &mut egui::Ui, text: String| {
                        ui.label(RichText::new(text).small().color(palette.text_muted));
                    };
                    heading(ui, tr("Load").to_owned());
                    if one_unit {
                        let unit = unit_label(entries[0].rifle.click_unit);
                        heading(ui, trf!("Up, {}", unit));
                        heading(ui, tr("clicks").to_owned());
                        heading(ui, trf!("Wind, {}", unit));
                    } else {
                        heading(ui, tr("Up").to_owned());
                        heading(ui, tr("clicks").to_owned());
                        heading(ui, tr("Wind").to_owned());
                    }
                    heading(ui, tr("Dead-on lands").to_owned());
                    heading(ui, u.label(Quantity::Speed).to_owned());
                    heading(ui, u.label(Quantity::Energy).to_owned());
                    heading(ui, "s".to_owned());
                    if game {
                        ui.label(
                            RichText::new(tr("Enough energy to"))
                                .small()
                                .color(palette.text_muted),
                        )
                        .on_hover_text(tr(
                            "How far the bullet keeps the energy and velocity the target \
                             needs. Calculate's ethical range also counts your hit chance.",
                        ));
                    }
                    ui.end_row();
                    for entry in entries {
                        let text = |value: String| RichText::new(value).size(15.0);
                        let name = ui
                            .add(
                                egui::Label::new(text(entry.name.clone()).color(entry.colour))
                                    .sense(egui::Sense::click()),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        if name.on_hover_text(tr("Shoot with this load")).clicked() {
                            actions.push(Action::CalculateWith(
                                entry.rifle.id.clone(),
                                entry.bullet.id.clone(),
                            ));
                        }
                        // Rifles with clicks of different units: each
                        // hold says its own.
                        let unit = entry.rifle.click_unit;
                        let angle = |value: f64| {
                            if one_unit {
                                format!("{value:+.2}")
                            } else {
                                format!("{value:+.2} {}", unit_label(unit))
                            }
                        };
                        match entry.solution.and_then(|solution| solution.at(range_m)) {
                            Some(row) => {
                                let elevation = from_radians(unit, row.elevation_correction);
                                let windage = from_radians(unit, row.windage_correction);
                                let clicks = (elevation / entry.rifle.click_value).round() as i64;
                                ui.label(text(angle(elevation)));
                                ui.label(text(clicks_text(clicks)));
                                ui.label(text(angle(windage)));
                                ui.label(text(
                                    u.format_signed(Quantity::ShortLength, row.drop * 100.0),
                                ));
                                ui.label(text(u.number(Quantity::Speed, row.velocity, false)));
                                ui.label(text(u.number(Quantity::Energy, row.energy_j, false)));
                                ui.label(text(format!("{:.3}", row.time)));
                            }
                            None => {
                                ui.label(text(tr("doesn't reach").to_owned()));
                                for _ in 0..6 {
                                    ui.label("");
                                }
                            }
                        }
                        if game {
                            let beyond = entry.ethical.is_some_and(|limit| range_m > limit);
                            let limit = text(entry.ethical.map_or_else(
                                || "–".to_owned(),
                                |range| u.format(Quantity::Distance, range),
                            ));
                            ui.label(if beyond {
                                limit.color(palette.alarm)
                            } else {
                                limit
                            });
                        }
                        ui.end_row();
                    }
                });
            // Room for the scroll bar, when the table is wider than the
            // page: it mustn't lie over the last row.
            ui.add_space(12.0);
        });
    ui.add_space(6.0);
    ui.small(trf!(
        "Each load for the same shot at {}, with its own velocity and zero in its rifle. Up \
         and right positive. Click a load to shoot with it.",
        u.format(Quantity::Distance, range_m)
    ));
}

#[cfg(test)]
mod tests {
    use ballistics_store::Store;

    use super::*;

    fn demo() -> Data {
        let mut store = Store::open_in_memory().unwrap();
        store.load_demo().unwrap();
        Data {
            rifles: store.rifles().unwrap(),
            bullets: store.bullets().unwrap(),
            loads: store.rifle_loads().unwrap(),
            shotguns: store.shotguns().unwrap(),
            shells: store.shells().unwrap(),
            shotgun_loads: store.shotgun_loads().unwrap(),
            targets: store.targets().unwrap(),
            hunting: true,
            ..Default::default()
        }
    }

    #[test]
    fn a_guns_loads_open_as_a_comparison_that_is_kept() {
        let data = demo();
        let rifle = data.rifles.iter().find(|r| r.caliber == "308-win").unwrap();
        let inputs = Inputs {
            target_range_m: 170.0,
            ..Inputs::default()
        };
        let mut page = ComparePage::new(Settings::default());

        assert!(page.open_for_gun(&data, &rifle.id, &inputs));
        assert_eq!(page.settings.saved.len(), 1);
        let saved = &page.settings.saved[0];
        assert_eq!(page.open, Some(saved.id));
        assert_eq!(saved.name, rifle.name);
        assert_eq!(saved.range_m, 170.0);
        assert_eq!(saved.target_id, inputs.target_id);
        let own = data
            .bullets
            .iter()
            .filter(|b| b.caliber == rifle.caliber)
            .count();
        assert!(own >= 2, "the demo rifle has bullets to compare");
        assert_eq!(saved.loads.len(), own);

        // Asked for again, the one kept opens: no second copy.
        page.back();
        assert_eq!(page.depth(), 0);
        assert!(page.open_for_gun(&data, &rifle.id, &inputs));
        assert_eq!(page.settings.saved.len(), 1);
        assert_eq!(page.depth(), 1);

        // A shotgun's shells make a comparison of their own, first in the list.
        let shotgun = &data.shotguns[0];
        assert!(page.open_for_gun(&data, &shotgun.id, &inputs));
        assert_eq!(page.settings.saved.len(), 2);
        assert!(matches!(page.settings.saved[0].loads, Loads::Shotguns(_)));
        assert_ne!(page.settings.saved[0].id, page.settings.saved[1].id);
        assert!(!page.open_for_gun(&data, "no-such-gun", &inputs));

        // What is kept reads back as it was written.
        let text = serde_json::to_string(&page.settings).unwrap();
        let read: Settings = serde_json::from_str(&text).unwrap();
        assert_eq!(read, page.settings);

        // A deleted comparison goes back where it was; a new one never
        // takes a deleted one's id.
        let gone = page.settings.saved.remove(0);
        assert!(page.new_for_gun(&data, &rifle.id, &inputs, 0));
        assert_ne!(page.settings.saved[0].id, gone.id);
        page.put_back(0, gone.clone());
        assert_eq!(page.settings.saved[0], gone);
        assert_eq!(page.open, Some(gone.id));
    }

    #[test]
    fn a_load_that_is_gone_is_not_resolved() {
        let data = demo();
        let rifle = data.rifles.iter().find(|r| r.caliber == "308-win").unwrap();
        let other = data.rifles.iter().find(|r| r.caliber == "223-rem").unwrap();
        let loads = rifle_loads(&data, rifle);
        assert!(loads.iter().all(|load| resolve(&data, load).is_some()));
        // Another rifle's caliber: not a load of this rifle.
        let wrong = RifleLoadRef {
            rifle_id: other.id.clone(),
            bullet_id: loads[0].bullet_id.clone(),
        };
        assert!(resolve(&data, &wrong).is_none());
        let mut fewer = demo();
        fewer
            .bullets
            .retain(|bullet| bullet.id != loads[0].bullet_id);
        assert!(resolve(&fewer, &loads[0]).is_none());

        // A gun with nothing to shoot has nothing to compare, however
        // often it is asked for.
        let mut page = ComparePage::new(Settings::default());
        let mut bare = demo();
        bare.bullets
            .retain(|bullet| bullet.caliber != rifle.caliber);
        let inputs = Inputs::default();
        assert!(!page.open_for_gun(&bare, &rifle.id, &inputs));
        assert!(page.settings.saved.is_empty());
        assert!(page.open_for_gun(&data, &rifle.id, &inputs));
        assert_eq!(page.settings.saved.len(), 1);
        // Loads whose bullets are gone are counted out, not forgotten: a
        // delete undone brings them back, in the comparison kept.
        let kept = page.settings.saved[0].clone();
        let line = summary(&kept, &bare, &units::UnitPrefs::metric());
        assert!(line.starts_with("0 loads"), "{line}");
        assert!(page.open_for_gun(&data, &rifle.id, &inputs));
        assert_eq!(page.settings.saved, vec![kept]);

        // A shotgun comparison started while a rifle is on Calculate gets
        // the shotgun's range, not the rifle's.
        let inputs = Inputs {
            target_range_m: 250.0,
            ..Inputs::default()
        };
        assert!(page.new_for_gun(&data, &data.shotguns[0].id, &inputs, 0));
        assert!(page.settings.saved[0].range_m < 100.0);
        assert!(page.new_for_gun(&data, &rifle.id, &inputs, 0));
        assert_eq!(page.settings.saved[0].range_m, 250.0);
    }

    #[test]
    fn a_curve_marks_where_a_load_falls_under_the_minimum() {
        let data = demo();
        let rifle = data.rifles.iter().find(|r| r.caliber == "308-win").unwrap();
        let bullet = data
            .bullets
            .iter()
            .find(|b| b.caliber == rifle.caliber)
            .unwrap();
        let scenario =
            ballistics_shot::scenario(rifle, bullet, None, &ballistics_shot::Conditions::default());
        let solution = solver::solve(&scenario, SOLVE_RANGE_M).unwrap();
        let energy = |velocity: f64| 0.5 * solution.mass_kg * velocity * velocity;

        let least = 2000.0;
        let at = falls_under(&solution, least, energy).expect("it falls under 2000 J");
        let there = value(Curve::Energy, &solution, at).unwrap();
        assert!((there - least).abs() < 15.0, "{there} J at {at} m");
        assert!(value(Curve::Energy, &solution, at - 20.0).unwrap() > least);
        assert!(value(Curve::Energy, &solution, at + 20.0).unwrap() < least);
        // Under it from the muzzle is not the same as never under it.
        assert_eq!(falls_under(&solution, 1.0e9, energy), Some(0.0));
        assert!(falls_under(&solution, 0.0, energy).is_none());

        // The drop is what a dead-on hold lands at, the wind what it drifts.
        let row = solution.at(200.0).unwrap();
        assert_eq!(value(Curve::Drop, &solution, 200.0), Some(row.drop));
        assert_eq!(value(Curve::Velocity, &solution, 200.0), Some(row.velocity));
    }

    #[test]
    fn a_comparison_says_what_it_holds() {
        let data = demo();
        let rifle = data.rifles.iter().find(|r| r.caliber == "308-win").unwrap();
        let mut page = ComparePage::new(Settings::default());
        page.open_for_gun(&data, &rifle.id, &Inputs::default());
        let u = units::UnitPrefs::metric();
        let line = summary(&page.settings.saved[0], &data, &u);
        assert!(line.contains(&rifle.name), "{line}");
        assert!(line.contains("loads"), "{line}");
        assert!(line.ends_with('m'), "{line}");
        assert_eq!(clock(0.0), "12");
        assert_eq!(clock(3.0), "3");
        assert_eq!(clock(4.5), "4.5");
    }
}
