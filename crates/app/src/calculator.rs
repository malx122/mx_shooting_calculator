//! The calculation page: pick a rifle and a bullet from your collection,
//! enter the weather and the shot, read holds, limits and the dope table.

use ballistics_core::analysis::{self, OptimalZero, PointBlank, ZeroFigure};
use ballistics_core::atmosphere::STANDARD_SEA_LEVEL_PRESSURE_HPA;
use ballistics_core::dispersion::{Sensitivities, Uncertainty};
use ballistics_core::{Coriolis, RangeRow, Scenario, Solution, SolveError, solver};
use ballistics_store::{
    BcModel, Bullet, Catalog, ClickUnit, LoadZero, PLAIN_CROSSHAIR, Reticle, Rifle, RifleLoad,
    Scope, TableSettings, Target,
};

use eframe::egui::{self, RichText};
use egui_plot::{HLine, Legend, Line, Plot, PlotBounds, PlotPoints, VLine};
use serde::{Deserialize, Serialize};

use ballistics_shot::{from_radians, unit_label};

use crate::app::{Action, Data, Page};
use crate::figure::Figure;
use crate::hits::{self, Hits};
use crate::i18n::{target_name, tr, trf};
use crate::mobile;
use crate::sight_picture::{SightPicture, magnification_slider, magnification_text};
use crate::theme;
use crate::units::{self, Quantity, UnitPrefs, quantity};
use crate::widgets::{caliber_name, fold, grid, number};

mod answer;
mod field;
mod phone;
mod shotgun;

const RAD_PER_MOA: f64 = std::f64::consts::PI / (180.0 * 60.0);
/// Shortest range the engine flies, so the ethical limit can be found even
/// when it lies past the table.
const SOLVE_RANGE_M: f64 = 1200.0;
/// Muzzle velocity spread when the hunter has no chronograph string: a
/// typical factory load's, m/s.
const TYPICAL_VELOCITY_SD: f64 = 8.0;
/// The target until the hunter picks another, and when theirs is deleted.
const DEFAULT_TARGET: &str = "moose";

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PressureSource {
    Station,
    SeaLevelAndAltitude,
}

/// What the desktop shows under the results: the range table, or the
/// trajectory as a graph.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LowerView {
    /// The range table. (Compare loads, once a tab here, has a page of its
    /// own: a setting that still names it opens the table.)
    #[default]
    #[serde(alias = "compare")]
    Table,
    /// The trajectory as a graph. (The 3D scene that was once here is
    /// gone: a setting that still names it opens the graph.)
    #[serde(alias = "scene")]
    Graph,
}

/// What shows under the hold on a phone: one of them at a time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhoneTab {
    /// The view through the scope.
    #[default]
    Scope,
    /// The range table.
    Table,
    /// The trajectory as a graph.
    Trajectory,
    /// The ethical range, the hit chance, the dead-on hold and the zeros.
    Limits,
}

/// Everything entered on this page. Saved on the device between sessions.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Inputs {
    pub rifle_id: Option<String>,
    pub bullet_id: Option<String>,
    pub temperature_c: f64,
    pub pressure_source: PressureSource,
    pub station_pressure_hpa: f64,
    pub sea_level_pressure_hpa: f64,
    pub altitude_m: f64,
    pub humidity_percent: f64,
    pub powder_follows_air: bool,
    pub powder_temperature_c: f64,
    pub wind_speed: f64,
    pub wind_clock: f64,
    pub inclination_degrees: f64,
    pub coriolis: bool,
    pub latitude_degrees: f64,
    pub azimuth_degrees: f64,
    pub spin_drift: bool,
    /// The jump a crosswind gives the bullet at the muzzle.
    pub aerodynamic_jump: bool,
    /// The rifle tilted, degrees: positive with the scope's top to the right.
    pub cant_degrees: f64,
    pub target_range_m: f64,
    /// Where the hunter is, from the weather lookup: for the daylight.
    pub place: Option<crate::weather::Place>,
    /// The hunter's county or region in their country's law, for seasons.
    pub region: Option<String>,
    /// The target: one of the hunter's own or the catalog's; `None` for
    /// no target (just the reticle and the shot).
    pub target_id: Option<String>,
    /// The targets picked lately, newest first, for quick choices.
    pub recent_targets: Vec<String>,
    /// Ranges picked lately (metres), newest first.
    pub recent_ranges: Vec<f64>,
    /// The hunter's own minimum energy instead of the target's.
    pub min_energy_override_j: Option<f64>,
    /// The hunter's 5-shot group at 100 m from the position they shoot
    /// from, edge to edge, cm: their own spread for the hit chance.
    pub group_cm: f64,
    /// Shot-to-shot muzzle velocity, one standard deviation; `None` takes
    /// the load's chronograph string, or a typical value.
    pub velocity_sd_mps: Option<f64>,
    /// How well the range, the wind's speed and its direction (clock hours)
    /// are known: about one standard deviation each.
    pub range_error_m: f64,
    pub wind_error_mps: f64,
    pub wind_direction_error_hours: f64,
    /// The hit chance a game shot should have, percent: sets how far the
    /// ethical range reaches.
    pub hit_needed_percent: f64,
    /// The hunter's own minimum velocity for a target that sets one.
    pub min_velocity_override_mps: Option<f64>,
    pub target_speed: f64,
    pub min_velocity: f64,
    /// Scope magnification for the sight picture; `None` is the scope's highest.
    pub magnification: Option<f64>,
    /// Show the sight picture with the elevation dialled instead of held.
    pub dial_elevation: bool,
    /// Show the sight picture zoomed in around the aiming point.
    /// Show the reticle's illuminated parts lit.
    pub illumination: bool,
    /// The desktop's view under the results.
    pub lower_view: LowerView,
    /// What shows under the hold on a phone.
    pub phone_tab: PhoneTab,
    /// For a shotgun: which of its barrels, counted from 0.
    pub barrel: usize,
    /// Whether `target_range_m` is a shotgun's range rather than a rifle's.
    pub range_is_shotgun: bool,
    /// The other kind of gun's range, metres: a rifle's while a shotgun is
    /// chosen and a shotgun's while a rifle is, so that each keeps its own.
    pub other_range_m: Option<f64>,
}

/// A shotgun's range before the hunter has chosen one.
const SHOTGUN_RANGE_M: f64 = 30.0;

impl Default for Inputs {
    fn default() -> Self {
        Self {
            rifle_id: None,
            bullet_id: None,
            temperature_c: 5.0,
            pressure_source: PressureSource::SeaLevelAndAltitude,
            station_pressure_hpa: 1000.0,
            sea_level_pressure_hpa: STANDARD_SEA_LEVEL_PRESSURE_HPA,
            altitude_m: 100.0,
            humidity_percent: 70.0,
            powder_follows_air: true,
            powder_temperature_c: 5.0,
            wind_speed: 3.0,
            wind_clock: 3.0,
            inclination_degrees: 0.0,
            coriolis: false,
            latitude_degrees: 60.0,
            azimuth_degrees: 0.0,
            spin_drift: true,
            aerodynamic_jump: true,
            cant_degrees: 0.0,
            target_range_m: 150.0,
            place: None,
            region: None,
            target_id: Some(DEFAULT_TARGET.to_owned()),
            recent_targets: Vec::new(),
            recent_ranges: Vec::new(),
            min_energy_override_j: None,
            group_cm: 4.0,
            velocity_sd_mps: None,
            range_error_m: 2.0,
            wind_error_mps: 1.0,
            wind_direction_error_hours: 1.0,
            hit_needed_percent: 90.0,
            min_velocity_override_mps: None,
            target_speed: 0.0,
            min_velocity: 550.0,
            magnification: None,
            dial_elevation: false,
            illumination: false,
            lower_view: LowerView::Table,
            phone_tab: PhoneTab::Scope,
            barrel: 0,
            range_is_shotgun: false,
            other_range_m: None,
        }
    }
}

impl Inputs {
    /// Takes the range for the kind of gun chosen: a shotgun after a rifle
    /// gets the shotgun's range back (30 m the first time) and the rifle's
    /// is kept for when a rifle is chosen again, and the other way round.
    pub fn range_for(&mut self, shotgun: bool) {
        if self.range_is_shotgun == shotgun {
            return;
        }
        let first_time = if shotgun {
            SHOTGUN_RANGE_M
        } else {
            Inputs::default().target_range_m
        };
        let range = self
            .other_range_m
            .replace(self.target_range_m)
            .unwrap_or(first_time);
        self.target_range_m = range;
        self.range_is_shotgun = shotgun;
    }

    /// The range kept for a kind of gun, whichever kind is chosen now: a
    /// shotgun's when a rifle is on Calculate, and the other way round.
    pub fn range_of(&self, shotgun: bool) -> f64 {
        if self.range_is_shotgun == shotgun {
            self.target_range_m
        } else {
            self.other_range_m.unwrap_or(if shotgun {
                SHOTGUN_RANGE_M
            } else {
                Inputs::default().target_range_m
            })
        }
    }

    /// The weather and the shot, for the engine.
    pub fn conditions(&self) -> ballistics_shot::Conditions {
        ballistics_shot::Conditions {
            temperature_c: self.temperature_c,
            pressure: match self.pressure_source {
                PressureSource::Station => {
                    ballistics_shot::Pressure::Station(self.station_pressure_hpa)
                }
                PressureSource::SeaLevelAndAltitude => ballistics_shot::Pressure::SeaLevel {
                    hpa: self.sea_level_pressure_hpa,
                    altitude_m: self.altitude_m,
                },
            },
            humidity_percent: self.humidity_percent,
            powder_temperature_c: (!self.powder_follows_air).then_some(self.powder_temperature_c),
            wind_speed_mps: self.wind_speed,
            wind_clock: self.wind_clock,
            inclination_degrees: self.inclination_degrees,
            coriolis: self.coriolis.then_some(Coriolis {
                latitude_degrees: self.latitude_degrees,
                azimuth_degrees: self.azimuth_degrees,
            }),
            spin_drift: self.spin_drift,
            aerodynamic_jump: self.aerodynamic_jump,
            cant_degrees: self.cant_degrees,
        }
    }
}

/// The target and what it asks of the shot, with the hunter's changes.
/// Without a target there is no zone and no ethical limit.
pub struct Aim {
    pub target: Option<Target>,
    /// The zone a shot must land in, across.
    pub vital_diameter_cm: Option<f64>,
    /// `None` for sport targets and no target: no ethical limits.
    pub min_energy_j: Option<f64>,
    /// The game's own minimum velocity, when it sets one.
    pub min_velocity_mps: Option<f64>,
    pub figure: Option<Figure>,
    /// Hunting: a game target brings its ethical limits.
    pub hunting: bool,
}

impl Aim {
    pub fn new(inputs: &Inputs, data: &Data) -> Aim {
        let Some(id) = &inputs.target_id else {
            return Aim {
                target: None,
                vital_diameter_cm: None,
                min_energy_j: None,
                min_velocity_mps: None,
                figure: None,
                hunting: data.hunting,
            };
        };
        let target = data
            .target(id)
            .or_else(|| Catalog::builtin().target(DEFAULT_TARGET).cloned())
            .expect("the default target is in the catalog");
        let vital_diameter_cm = target.vital_diameter_cm;
        // Target shooting has no ethical limits, whatever the target.
        let min_energy_j = (data.hunting && target.is_game()).then(|| {
            inputs
                .min_energy_override_j
                .or(target.min_energy_j)
                .unwrap_or(0.0)
        });
        let min_velocity_mps = target
            .min_velocity_mps
            .filter(|_| data.hunting)
            .map(|velocity| inputs.min_velocity_override_mps.unwrap_or(velocity));
        let figure = Figure::new(&target, vital_diameter_cm);
        Aim {
            target: Some(target),
            vital_diameter_cm: Some(vital_diameter_cm),
            min_energy_j,
            min_velocity_mps,
            figure: Some(figure),
            hunting: data.hunting,
        }
    }

    /// A game target, when hunting: for target shooting every target is
    /// just a hit zone.
    pub fn is_game(&self) -> bool {
        self.hunting && self.target.as_ref().is_some_and(Target::is_game)
    }

    /// The target's name, or "No target".
    pub fn name(&self) -> &str {
        self.target.as_ref().map_or(tr("No target"), target_name)
    }

    /// "vital zone" on game, "hit zone" on sport targets.
    pub fn zone_name(&self) -> &'static str {
        if self.target.is_some() && !self.is_game() {
            tr("hit zone")
        } else {
            tr("vital zone")
        }
    }
}

#[derive(Clone, PartialEq)]
struct CacheKey {
    scenario: Scenario,
    vital_diameter: Option<f64>,
    max_range: f64,
    reference: f64,
}

struct Computed {
    solution: Result<Solution, SolveError>,
    optimal: Option<OptimalZero>,
    zeros: Zeros,
    /// The shot flown again with its inputs changed a little: for the hit
    /// chance.
    sensitivities: Option<Sensitivities>,
}

/// A chance as a percentage, never quite certain: "94 %", "> 99 %".
pub fn percent(chance: f64) -> String {
    if chance > 0.995 {
        tr("> 99 %").to_owned()
    } else {
        trf!("{:.0} %", chance * 100.0)
    }
}

/// The load's latest chronograph string's spread, and whether there was
/// one (else a typical value).
fn measured_velocity_sd(load: Option<&RifleLoad>) -> (f64, bool) {
    match load.and_then(|load| load.velocities.iter().rev().find_map(|point| point.shots)) {
        Some(shots) => (shots.sd_mps, true),
        None => (TYPICAL_VELOCITY_SD, false),
    }
}

/// What the range table's hit chances were worked out for.
#[derive(Clone, PartialEq)]
struct RowChancesKey {
    generation: u64,
    uncertainty: Uncertainty,
    zone: Option<hits::Zone>,
    ranges: Vec<f64>,
}

/// What the hit chance was worked out for.
#[derive(Clone, PartialEq)]
struct HitsKey {
    generation: u64,
    uncertainty: Uncertainty,
    zone: Option<hits::Zone>,
    range: f64,
    needed: f64,
    max_range: f64,
    wind: f64,
}

/// The zeros told the way they are shot in: so high at a reference range.
#[derive(Clone, Copy, Default)]
pub struct Zeros {
    /// 100 m, or 100 yd in yards.
    reference: f64,
    /// The rifle's zero.
    figure: Option<ZeroFigure>,
    /// The best point-blank zero's height at the reference range.
    best_height: Option<f64>,
    /// How much higher this load hits than the rifle's zero load, radians.
    offset_up: f64,
}

pub struct CalculatorPage {
    pub inputs: Inputs,
    cache: Option<(CacheKey, Computed)>,
    /// On a phone: the results or the inputs page.
    phone_view: phone::PhoneView,
    /// The picker that is open: a sheet on a phone, a dialog on a desktop.
    picker: Option<phone::Picker>,
    /// The target picker's search text.
    target_search: String,
    /// The weather where the hunter is, when asked for.
    pub weather: crate::weather::Weather,
    /// The range table's settings being changed, for the rifle with this
    /// id: saved to it once the mouse or finger lets go.
    table_edit: Option<(String, TableSettings)>,
    /// The ethical limit and how far the dead-on hold reaches, from the
    /// last results: for the range picker.
    limits: (Option<f64>, Option<f64>),
    /// Counts the solves, so the hit chance knows when to work again.
    generation: u64,
    hits: Option<(HitsKey, Option<Hits>)>,
    /// The hit chance at each of the range table's ranges.
    row_chances: Option<(RowChancesKey, Vec<Option<f64>>)>,
    /// The rifle and bullet's groups pooled, for "Use my groups".
    precision: crate::groups::analyse::Memo<Option<crate::groups::analyse::pool::Precision>>,
    /// A shotgun's results, when one is chosen.
    shotgun: crate::shotguns::ShotgunResults,
    /// Field mode: the hold in huge digits over the range and the wind.
    field: bool,
    /// The hunter asked for the gun's loads side by side: the app opens
    /// the Compare page with them.
    pub compare_asked: bool,
    /// A rifle's hold is worked out on the page, as of the last time it
    /// was shown: field mode has something to show.
    has_hold: bool,
    /// That hold can be kept in the shot log (it isn't the example's).
    loggable: bool,
    /// The app's menu asked to log the shot: done when the page is next
    /// drawn, where the solution is.
    log_asked: bool,
    /// The table or the trajectory has the whole screen: a phone turned on
    /// its side with one of them open. As of the last frame.
    full_screen: bool,
    /// A dialog or sheet of the app is open over the page: its keys (F,
    /// Escape) aren't the page's.
    pub covered: bool,
}

impl CalculatorPage {
    #[cfg(target_arch = "wasm32")]
    /// Views open over the results on a phone: the inputs page, a picker.
    pub fn depth(&self) -> usize {
        usize::from(self.phone_view != phone::PhoneView::Results)
            + usize::from(self.field)
            + usize::from(self.picker.is_some())
    }

    /// Field mode is on: the page is the hold and little else.
    pub fn in_field_mode(&self) -> bool {
        self.field
    }

    /// Calculates with another gun; it has its own bullets or shells, so
    /// the one chosen for the last gun goes.
    pub fn set_gun(&mut self, id: String) {
        if self.inputs.rifle_id.as_deref() != Some(id.as_str()) {
            self.inputs.rifle_id = Some(id);
            self.inputs.bullet_id = None;
            self.inputs.barrel = 0;
        }
    }

    /// The table or the trajectory has the whole screen (a phone on its
    /// side): the app leaves out its header and tabs.
    pub fn is_full_screen(&self) -> bool {
        self.full_screen
    }

    /// A rifle's hold is on the page: field mode can show it.
    pub fn has_hold(&self) -> bool {
        self.has_hold
    }

    /// The hold on the page can be kept in the shot log.
    pub fn can_log(&self) -> bool {
        self.loggable
    }

    /// Keeps the shot on the page in the shot log, when the page is next
    /// drawn.
    pub fn log_shot(&mut self) {
        self.log_asked = self.loggable;
    }

    pub fn set_field_mode(&mut self, on: bool) {
        self.field = on;
    }

    /// Shoots at another target (or none): it brings its own hit zone and
    /// energy, so what was set for the last one goes.
    pub fn set_target(&mut self, target: Option<String>) {
        if target != self.inputs.target_id {
            self.inputs.target_id = target;
            self.inputs.min_energy_override_j = None;
            self.inputs.min_velocity_override_mps = None;
        }
    }

    /// Closes the picker, or goes back to the results.
    pub fn back(&mut self) {
        if self.picker.is_some() {
            self.picker = None;
        } else if self.field {
            self.field = false;
        } else {
            self.phone_view = phone::PhoneView::Results;
        }
    }

    pub fn new(inputs: Inputs) -> Self {
        Self {
            inputs,
            cache: None,
            phone_view: phone::PhoneView::default(),
            picker: None,
            target_search: String::new(),
            weather: crate::weather::Weather::default(),
            table_edit: None,
            limits: (None, None),
            generation: 0,
            hits: None,
            row_chances: None,
            precision: crate::groups::analyse::Memo::default(),
            shotgun: crate::shotguns::ShotgunResults::default(),
            field: false,
            compare_asked: false,
            has_hold: false,
            loggable: false,
            log_asked: false,
            full_screen: false,
            covered: false,
        }
    }

    /// What a printed card is for: the chosen rifle, bullet (with its saved
    /// data for the rifle) and target, in today's weather.
    pub fn card_subject(&self, data: &Data) -> Option<crate::cards::Subject> {
        let rifle = self
            .inputs
            .rifle_id
            .as_ref()
            .and_then(|id| data.rifles.iter().find(|rifle| &rifle.id == id))
            .or(data.rifles.first())?;
        let fits = |bullet: &&Bullet| bullet.caliber == rifle.caliber;
        let bullet = self
            .inputs
            .bullet_id
            .as_ref()
            .and_then(|id| {
                data.bullets
                    .iter()
                    .filter(fits)
                    .find(|bullet| &bullet.id == id)
            })
            .or_else(|| data.bullets.iter().find(fits))?;
        Some(self.subject_for(data, rifle, bullet))
    }

    /// Every rifle with each of its loads (a rifle without loads with the
    /// bullet chosen for it here, or the first that fits), for the watch.
    pub fn watch_subjects(&self, data: &Data) -> Vec<crate::cards::Subject> {
        let mut subjects = Vec::new();
        for rifle in &data.rifles {
            let mut bullets: Vec<&Bullet> = data
                .loads
                .iter()
                .filter(|load| load.rifle_id == rifle.id)
                .filter_map(|load| {
                    data.bullets
                        .iter()
                        .find(|bullet| bullet.id == load.bullet_id)
                })
                .collect();
            if bullets.is_empty() {
                let fits = |bullet: &&Bullet| bullet.caliber == rifle.caliber;
                let chosen = (self.inputs.rifle_id.as_ref() == Some(&rifle.id))
                    .then_some(self.inputs.bullet_id.as_ref())
                    .flatten()
                    .and_then(|id| {
                        data.bullets
                            .iter()
                            .filter(fits)
                            .find(|bullet| &bullet.id == id)
                    });
                bullets.extend(chosen.or_else(|| data.bullets.iter().find(fits)));
            }
            subjects.extend(
                bullets
                    .into_iter()
                    .map(|bullet| self.subject_for(data, rifle, bullet)),
            );
        }
        subjects
    }

    /// The card's subject for a rifle and bullet, with the aim and weather
    /// set here.
    fn subject_for(&self, data: &Data, rifle: &Rifle, bullet: &Bullet) -> crate::cards::Subject {
        let aim = Aim::new(&self.inputs, data);
        crate::cards::Subject {
            load: data
                .loads
                .iter()
                .find(|load| load.rifle_id == rifle.id && load.bullet_id == bullet.id)
                .cloned(),
            target: aim
                .target
                .as_ref()
                .map(|target| target_name(target).to_owned()),
            vital_cm: aim.vital_diameter_cm,
            min_energy_j: aim.min_energy_j,
            min_velocity_mps: aim
                .min_velocity_mps
                .unwrap_or_else(|| ballistics_shot::min_velocity(bullet, self.inputs.min_velocity)),
            conditions: self.inputs.conditions(),
            elevation_travel_clicks: rifle
                .scope_id
                .as_deref()
                .and_then(|id| data.scope(id))
                .and_then(|scope| Some(scope.elevation_travel? / scope.click_value?)),
            zero_weather: match data
                .loads
                .iter()
                .find(|load| load.rifle_id == rifle.id && load.bullet_id == bullet.id)
                .map_or(LoadZero::Rifle, |load| load.zero)
            {
                // Zeroed in the shot's weather: the rifle's zero weather
                // is still the one the hunter zeroed in.
                LoadZero::Rifle | LoadZero::SameAsShot => Some(rifle.zero_weather()),
                LoadZero::Recorded(weather) => Some(weather),
            },
            rifle: rifle.clone(),
            bullet: bullet.clone(),
        }
    }

    /// The range table to show for the rifle: as being changed, or its own.
    fn table_for(&self, rifle: &Rifle) -> TableSettings {
        match &self.table_edit {
            Some((id, table)) if *id == rifle.id => *table,
            _ => rifle.table,
        }
    }

    /// Saves a changed range table to its rifle once nothing is held down.
    fn save_table(&mut self, context: &egui::Context, data: &Data, actions: &mut Vec<Action>) {
        let Some((id, table)) = &self.table_edit else {
            return;
        };
        if context.input(|input| input.pointer.any_down()) {
            return;
        }
        if let Some(rifle) = data.rifles.iter().find(|rifle| rifle.id == *id) {
            let mut changed = rifle.clone();
            changed.table = *table;
            if changed.validate().is_err() {
                return;
            }
            if changed.table != rifle.table {
                actions.push(Action::SaveTable(changed));
            }
        }
        self.table_edit = None;
    }

    /// Applies what the results asked for.
    fn apply_requests(
        &mut self,
        requested: ViewRequests,
        rifle: &Rifle,
        context: &egui::Context,
        actions: &mut Vec<Action>,
    ) {
        let zeros = self
            .cache
            .as_ref()
            .map(|(_, computed)| computed.zeros)
            .unwrap_or_default();
        if let Some(rifle) = requested.use_zero(rifle, &zeros) {
            actions.push(Action::SaveRifle(rifle));
        }
        if let Some(magnification) = requested.magnification {
            self.inputs.magnification = Some(magnification);
        }
        if let Some(view) = requested.lower_view {
            self.inputs.lower_view = view;
        }
        if let Some(tab) = requested.phone_tab {
            self.inputs.phone_tab = tab;
        }
        if let Some(range) = requested.range {
            self.inputs.target_range_m = range;
        }
        if let Some(dial) = requested.dial_elevation {
            self.inputs.dial_elevation = dial;
        }
        if let Some(on) = requested.illumination {
            self.inputs.illumination = on;
        }
        if let Some(region) = requested.region {
            self.inputs.region = region;
        }
        if requested.locate {
            self.weather.locate_here(context);
        }
        if let Some(table) = requested.table {
            self.table_edit = Some((rifle.id.clone(), table));
        }
        if let Some(shot) = requested.log_shot {
            actions.push(Action::LogShot(shot));
        }
        if let Some(page) = requested.goto {
            actions.push(Action::Goto(page));
        }
        if requested.choose_country {
            actions.push(Action::ChooseCountry);
        }
        if requested.field {
            self.field = true;
        }
        if requested.compare {
            self.compare_asked = true;
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, data: &Data) -> Vec<Action> {
        let context = &ui.ctx().clone();
        if let Some(report) = self.weather.poll(context) {
            crate::weather::apply(&report, &mut self.inputs);
        }
        let mut actions = Vec::new();
        let shotgun = self.selected_shotgun(data);
        self.inputs.range_for(shotgun.is_some());
        if let Some(shotgun) = shotgun {
            // Field mode and the shot log are for a rifle's hold.
            self.field = false;
            self.has_hold = false;
            self.loggable = false;
            self.log_asked = false;
            self.full_screen = false;
            self.show_shotgun(ui, data, &shotgun, &mut actions);
            return actions;
        }
        let rifle = self.selected_rifle(data).cloned();
        let bullets: Vec<&Bullet> = rifle
            .as_ref()
            .map(|rifle| {
                data.bullets
                    .iter()
                    .filter(|b| b.caliber == rifle.caliber)
                    .collect()
            })
            .unwrap_or_default();
        let bullet = self
            .inputs
            .bullet_id
            .as_ref()
            .and_then(|id| bullets.iter().find(|bullet| &bullet.id == id))
            .or(bullets.first())
            .map(|bullet| (*bullet).clone());
        self.inputs.bullet_id = bullet.as_ref().map(|bullet| bullet.id.clone());
        let load = match (&rifle, &bullet) {
            (Some(rifle), Some(bullet)) => data
                .loads
                .iter()
                .find(|load| load.rifle_id == rifle.id && load.bullet_id == bullet.id)
                .cloned(),
            _ => None,
        };
        let optics = rifle.as_ref().and_then(|rifle| data.optics(rifle));
        let aim = Aim::new(&self.inputs, data);
        self.remember_target();

        // F opens and closes field mode, unless something is being typed or
        // a dialog is open over the page.
        if !self.covered
            && self.picker.is_none()
            && !context.egui_wants_keyboard_input()
            && context.input(|input| input.key_pressed(egui::Key::F) && input.modifiers.is_none())
        {
            self.field = !self.field;
        }
        // Only with a rifle and a bullet to work a hold out for.
        self.field &= rifle.is_some() && bullet.is_some();
        if self.field
            && let (Some(rifle), Some(bullet)) = (&rifle, &bullet)
        {
            self.show_field(
                ui,
                data,
                &Shot {
                    rifle,
                    bullet,
                    load: load.as_ref(),
                    optics: optics.as_ref(),
                    aim: &aim,
                    country: data.country,
                },
                &mut actions,
            );
            return actions;
        }

        if mobile::is_narrow(context) {
            self.show_phone(
                ui,
                data,
                phone::PhoneFrame {
                    rifle: rifle.as_ref(),
                    bullets: &bullets,
                    bullet: bullet.as_ref(),
                    load: load.as_ref(),
                    optics: optics.as_ref(),
                    aim: &aim,
                    country: data.country,
                    example: data.example,
                },
                &mut actions,
            );
            self.save_table(context, data, &mut actions);
            return actions;
        }

        // Work the shot out first, then lend what was worked out to the
        // results while the inputs beside them are still being changed.
        let solved = match (&rifle, &bullet) {
            (Some(rifle), Some(bullet)) => {
                let solved = self.solve(
                    context,
                    &Shot {
                        rifle,
                        bullet,
                        load: load.as_ref(),
                        optics: optics.as_ref(),
                        aim: &aim,
                        country: data.country,
                    },
                );
                Some(solved)
            }
            _ => None,
        };
        let cache = self.cache.take();
        let shown = self.inputs.clone();
        let view = match (&rifle, &bullet, solved, &cache) {
            (Some(rifle), Some(bullet), Some(solved), Some((_, computed))) => Some(results_view(
                &shown,
                &Shot {
                    rifle,
                    bullet,
                    load: load.as_ref(),
                    optics: optics.as_ref(),
                    aim: &aim,
                    country: data.country,
                },
                solved,
                computed,
                data.example,
            )),
            _ => None,
        };
        let mut requested = ViewRequests::default();
        self.full_screen = false;
        self.note_hold(
            view.as_ref().and_then(|view| view.as_ref().ok()),
            &mut requested,
        );

        egui::Panel::left("calculator-inputs")
            .resizable(true)
            .default_size(360.0)
            .max_size(480.0)
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if data.example {
                        get_started(ui, &mut actions);
                        ui.add_space(8.0);
                    }
                    self.equipment(
                        ui,
                        data,
                        rifle.as_ref(),
                        &bullets,
                        bullet.as_ref(),
                        load.as_ref(),
                        &mut actions,
                    );
                    if rifle.is_some()
                        && let Some(bullet) = &bullet
                    {
                        ui.add_space(6.0);
                        self.tiles(ui, &aim);
                        ui.add_space(4.0);
                        self.conditions(ui, data, &aim, Some(bullet), &mut actions);
                    }
                    if let Some(Ok((view, solution, _))) = &view {
                        ui.add_space(10.0);
                        rail_panel(ui, |ui| {
                            let size = ui.available_width().min(380.0);
                            view.sight_picture(ui, solution, size, &mut requested);
                        });
                    }
                });
            });

        egui::CentralPanel::default().show(ui, |ui| match (&rifle, &view) {
            (None, _) => {
                ui.heading(tr("Add a rifle to start"));
                ui.label(tr(
                    "Rifles and the bullets you shoot in them are kept in your own database.",
                ));
                ui.horizontal(|ui| {
                    if ui.button(tr("Go to Guns")).clicked() {
                        actions.push(Action::Goto(Page::Rifles));
                    }
                    if ui
                        .button(tr("Load demo data"))
                        .on_hover_text(tr(
                            "Three rifles with bullets, a scope and a target, to try the app",
                        ))
                        .clicked()
                    {
                        actions.push(Action::LoadDemo);
                    }
                });
            }
            (Some(rifle), None) => {
                ui.heading(trf!(
                    "No {} bullets in your collection",
                    caliber_name(&rifle.caliber)
                ));
                ui.label(tr(
                    "Add factory ammunition or a handload from the catalog, or enter one by hand.",
                ));
                if ui.button(tr("Go to Ammunition")).clicked() {
                    actions.push(Action::ShowBulletsFor(rifle.caliber.clone()));
                }
            }
            (Some(_), Some(Ok((view, solution, optimal)))) => {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| view.show(ui, solution, *optimal, &mut requested));
            }
            (Some(_), Some(Err(error))) => {
                ui.heading(tr("No solution"));
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
        });
        if let Some(Ok((view, solution, _))) = &view {
            let (ethical, point_blank) = view.limits_of(solution);
            self.limits = (ethical, point_blank.map(|blank| blank.far_limit));
        }
        drop(view);
        self.cache = cache;
        if let Some(rifle) = &rifle {
            self.apply_requests(requested, rifle, context, &mut actions);
        }
        if self.inputs != shown {
            // The results were drawn from the inputs as they were.
            context.request_repaint();
        }
        self.picker_sheet(context, data, rifle.as_ref());
        self.save_table(context, data, &mut actions);
        actions
    }

    /// Keeps the target at the front of the recent ones.
    fn remember_target(&mut self) {
        let Some(id) = &self.inputs.target_id else {
            return;
        };
        let recent = &mut self.inputs.recent_targets;
        if recent.first() != Some(id) {
            recent.retain(|other| other != id);
            recent.insert(0, id.clone());
            recent.truncate(3);
        }
    }

    fn selected_rifle<'a>(&mut self, data: &'a Data) -> Option<&'a Rifle> {
        let rifle = self
            .inputs
            .rifle_id
            .as_ref()
            .and_then(|id| data.rifles.iter().find(|rifle| &rifle.id == id))
            .or(data.rifles.first());
        self.inputs.rifle_id = rifle.map(|rifle| rifle.id.clone());
        rifle
    }

    fn refresh(
        &mut self,
        context: &egui::Context,
        scenario: Scenario,
        vital_diameter_cm: Option<f64>,
        max_range: f64,
    ) {
        let reference = units::prefs(context).unit(Quantity::Distance).base(100.0);
        let key = CacheKey {
            scenario,
            vital_diameter: vital_diameter_cm.map(|cm| cm / 100.0),
            max_range,
            reference,
        };
        if self.cache.as_ref().is_none_or(|(cached, _)| *cached != key) {
            let optimal = key
                .vital_diameter
                .and_then(|diameter| analysis::optimal_point_blank(&key.scenario, diameter));
            let solution = solver::solve(&key.scenario, key.max_range);
            let sensitivities = solution.as_ref().ok().and_then(|solution| {
                Sensitivities::new(&key.scenario, solution.clone(), key.max_range).ok()
            });
            let computed = Computed {
                solution,
                sensitivities,
                zeros: Zeros {
                    reference,
                    figure: analysis::zero_figure(&key.scenario, reference, 1000.0).ok(),
                    best_height: optimal.and_then(|best| {
                        analysis::height_at(&key.scenario, best.elevation, reference)
                    }),
                    offset_up: key.scenario.impact_offset[1],
                },
                optimal,
            };
            self.cache = Some((key, computed));
            self.generation += 1;
        }
    }

    /// The muzzle velocity's spread: the hunter's figure, else the load's
    /// latest chronograph string, else a typical 8 m/s.
    pub fn velocity_sd(&self, load: Option<&RifleLoad>) -> (f64, bool) {
        match self.inputs.velocity_sd_mps {
            Some(sd) => (sd, false),
            None => measured_velocity_sd(load),
        }
    }

    /// The hit chance, its range and the wind bracket for this aim, worked
    /// out again only when something it depends on changes.
    fn hits_for(&mut self, aim: &Aim, load: Option<&RifleLoad>) -> Option<Hits> {
        let (key, computed) = self.cache.as_ref()?;
        let sensitivities = computed.sensitivities.as_ref()?;
        let inputs = &self.inputs;
        let uncertainty = hits::uncertainty(
            inputs.group_cm,
            self.velocity_sd(load).0,
            inputs.range_error_m,
            inputs.wind_error_mps,
            inputs.wind_direction_error_hours,
        );
        let hits_key = HitsKey {
            generation: self.generation,
            uncertainty,
            zone: hits::Zone::of(aim),
            range: inputs.target_range_m,
            needed: inputs.hit_needed_percent / 100.0,
            max_range: key.max_range,
            wind: inputs.wind_speed,
        };
        if self
            .hits
            .as_ref()
            .is_none_or(|(cached, _)| *cached != hits_key)
        {
            let result = hits_key.zone.as_ref().and_then(|zone| {
                hits::compute(
                    sensitivities,
                    &uncertainty,
                    zone,
                    hits_key.range,
                    hits_key.needed,
                    hits_key.max_range - 10.0,
                    hits_key.wind,
                    inputs.wind_error_mps,
                )
            });
            self.hits = Some((hits_key, result));
        }
        self.hits.as_ref().and_then(|(_, hits)| *hits)
    }

    /// The hit chance at each of `ranges`, worked out again only when
    /// something it depends on changes; empty without a zone.
    fn row_chances_for(
        &mut self,
        aim: &Aim,
        load: Option<&RifleLoad>,
        ranges: Vec<f64>,
    ) -> Vec<Option<f64>> {
        let Some((_, computed)) = self.cache.as_ref() else {
            return Vec::new();
        };
        let Some(sensitivities) = computed.sensitivities.as_ref() else {
            return Vec::new();
        };
        let inputs = &self.inputs;
        let key = RowChancesKey {
            generation: self.generation,
            uncertainty: hits::uncertainty(
                inputs.group_cm,
                self.velocity_sd(load).0,
                inputs.range_error_m,
                inputs.wind_error_mps,
                inputs.wind_direction_error_hours,
            ),
            zone: hits::Zone::of(aim),
            ranges,
        };
        if self
            .row_chances
            .as_ref()
            .is_none_or(|(cached, _)| *cached != key)
        {
            let chances = match &key.zone {
                Some(zone) => hits::chances_at(sensitivities, &key.uncertainty, zone, &key.ranges),
                None => Vec::new(),
            };
            self.row_chances = Some((key, chances));
        }
        self.row_chances
            .as_ref()
            .map_or(Vec::new(), |(_, chances)| chances.clone())
    }

    /// Works the shot out, cached, and hands the results to `show`; the
    /// error if the bullet can't be solved.
    /// Notes whether there is a hold on the page, for the app's menu, and
    /// does what it asked for: keeping the shot in the log.
    fn note_hold(
        &mut self,
        results: Option<&(ResultsView<'_>, &Solution, Option<&OptimalZero>)>,
        requested: &mut ViewRequests,
    ) {
        let row = results
            .and_then(|(view, solution, _)| Some((view, solution.at(view.inputs.target_range_m)?)));
        self.has_hold = row.is_some();
        self.loggable = row.as_ref().is_some_and(|(view, _)| !view.example);
        if std::mem::take(&mut self.log_asked)
            && self.loggable
            && let Some((view, row)) = &row
        {
            let shot = crate::shot_log::from_solution(view.inputs, view.rifle, view.aim, row);
            requested.log_shot = Some(Box::new(shot));
        }
    }

    /// Works the shot out into the cache, with the hit chances that go
    /// with it.
    fn solve(&mut self, context: &egui::Context, shot: &Shot) -> Solved {
        let table = self.table_for(shot.rifle);
        let scenario = self.scenario(shot.rifle, shot.bullet, shot.load);
        self.refresh(
            context,
            scenario,
            shot.aim.vital_diameter_cm,
            table
                .end_m
                .max(SOLVE_RANGE_M)
                .max(self.inputs.target_range_m + 10.0),
        );
        let hits = self.hits_for(shot.aim, shot.load);
        let row_chances = if table.columns.hit_chance && !mobile::is_narrow(context) {
            self.row_chances_for(shot.aim, shot.load, table.ranges().collect())
        } else {
            Vec::new()
        };
        Solved {
            table,
            hits,
            row_chances,
            min_velocity: shot.aim.min_velocity_mps.unwrap_or_else(|| {
                ballistics_shot::min_velocity(shot.bullet, self.inputs.min_velocity)
            }),
        }
    }

    fn scenario(&self, rifle: &Rifle, bullet: &Bullet, load: Option<&RifleLoad>) -> Scenario {
        ballistics_shot::scenario(rifle, bullet, load, &self.inputs.conditions())
    }

    /// The rifle and bullet, and a line on the bullet in this rifle with a
    /// way to its setup on the Guns page.
    #[allow(clippy::too_many_arguments)]
    fn equipment(
        &mut self,
        ui: &mut egui::Ui,
        data: &Data,
        rifle: Option<&Rifle>,
        bullets: &[&Bullet],
        bullet: Option<&Bullet>,
        load: Option<&RifleLoad>,
        actions: &mut Vec<Action>,
    ) {
        let u = units::prefs(ui.ctx());
        grid(ui, "equipment", |ui| {
            ui.label(tr("Gun"));
            let combo = egui::ComboBox::from_id_salt("rifle")
                .width(240.0)
                .selected_text(
                    rifle.map_or(tr("None").to_owned(), |rifle| shortened(&rifle.name, 40)),
                )
                .show_ui(ui, |ui| self.gun_choices(ui, data));
            if let Some(rifle) = rifle {
                combo.response.on_hover_text(trf!(
                    "{} · zero {} · sight {} · 1:{} {} · clicks {} {}",
                    caliber_name(&rifle.caliber),
                    zero_text(&u, rifle),
                    u.format(Quantity::SightHeight, rifle.sight_height_cm),
                    u.format(Quantity::Twist, rifle.twist_in),
                    if rifle.right_hand_twist {
                        tr("right twist")
                    } else {
                        tr("left twist")
                    },
                    rifle.click_value,
                    unit_label(rifle.click_unit),
                ));
            }
            ui.end_row();
            ui.label(tr("Bullet"));
            let combo = egui::ComboBox::from_id_salt("bullet")
                .width(240.0)
                .selected_text(bullet.map_or(tr("None").to_owned(), |bullet| {
                    shortened(&bullet.display_name(), 40)
                }))
                .show_ui(ui, |ui| {
                    for candidate in bullets {
                        let selected = bullet.is_some_and(|bullet| bullet.id == candidate.id);
                        if ui
                            .selectable_label(selected, candidate.display_name())
                            .clicked()
                        {
                            self.inputs.bullet_id = Some(candidate.id.clone());
                        }
                    }
                });
            if let Some(bullet) = bullet {
                let drag = match bullet.drag_model {
                    BcModel::Custom => {
                        trf!("own drag curve ({} points)", bullet.drag_curve.len())
                    }
                    model => format!(
                        "BC {model:?} {:.3}",
                        bullet.ballistic_coefficient().unwrap_or_default()
                    ),
                };
                combo.response.on_hover_text(format!(
                    "{drag} · {}",
                    bullet
                        .length_mm
                        .map_or(tr("length unknown").to_owned(), |mm| trf!(
                            "{} long",
                            u.format(Quantity::BulletLength, mm)
                        )),
                ));
            }
            ui.end_row();
        });
        let (Some(rifle), Some(bullet)) = (rifle, bullet) else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.weak(crate::loads::summary(
                &u,
                bullet,
                load,
                &self.inputs.conditions(),
            ));
            if !data.example
                && ui
                    .link(tr("Load setup…"))
                    .on_hover_text(tr(
                        "Measured velocities, point of impact, zero weather and truing for this \
                     bullet in this rifle",
                    ))
                    .clicked()
            {
                actions.push(Action::EditLoad(rifle.id.clone(), bullet.id.clone()));
            }
        });
    }

    /// The guns to choose from, rifles and shotguns together.
    fn gun_choices(&mut self, ui: &mut egui::Ui, data: &Data) {
        let mut guns: Vec<(String, String, String)> = data
            .rifles
            .iter()
            .map(|rifle| {
                (
                    rifle.id.clone(),
                    rifle.name.clone(),
                    caliber_name(&rifle.caliber),
                )
            })
            .chain(data.shotguns.iter().map(|shotgun| {
                (
                    shotgun.id.clone(),
                    shotgun.name.clone(),
                    crate::widgets::shotgun_caliber_name(&shotgun.caliber),
                )
            }))
            .collect();
        guns.sort_by_key(|(_, name, _)| name.to_lowercase());
        for (id, name, detail) in guns {
            let selected = self.inputs.rifle_id.as_deref() == Some(id.as_str());
            if ui
                .selectable_label(selected, format!("{name} ({detail})"))
                .clicked()
                && !selected
            {
                self.inputs.rifle_id = Some(id);
                self.inputs.bullet_id = None;
                self.inputs.barrel = 0;
            }
        }
    }

    /// The chosen gun when it is a shotgun (or the only guns are shotguns).
    fn selected_shotgun(&mut self, data: &Data) -> Option<ballistics_store::Shotgun> {
        let chosen = self.inputs.rifle_id.as_deref();
        let shotgun = data
            .shotguns
            .iter()
            .find(|shotgun| Some(shotgun.id.as_str()) == chosen)
            .or_else(|| {
                let a_rifle = data
                    .rifles
                    .iter()
                    .any(|rifle| Some(rifle.id.as_str()) == chosen);
                (data.rifles.is_empty() && !a_rifle)
                    .then(|| data.shotguns.first())
                    .flatten()
            })?;
        self.inputs.rifle_id = Some(shotgun.id.clone());
        Some(shotgun.clone())
    }

    /// Range, angle, wind and target: the inputs that change every shot,
    /// each opening its picker.
    pub(super) fn tiles(&mut self, ui: &mut egui::Ui, aim: &Aim) {
        let u = units::prefs(ui.ctx());
        let gap = 8.0;
        let width = (ui.available_width() - gap) / 2.0;
        // The glyphs: the range on a scale to 500 m, the wind arrow full at
        // 12 m/s.
        let fields = [
            (
                phone::Picker::Range,
                tr("Range").to_owned(),
                u.format(Quantity::Distance, self.inputs.target_range_m),
                phone::Glyph::Range((self.inputs.target_range_m / 500.0) as f32),
            ),
            (
                phone::Picker::Angle,
                if self.inputs.cant_degrees == 0.0 {
                    tr("Angle").to_owned()
                } else {
                    trf!("Angle · cant {:+.0}°", self.inputs.cant_degrees)
                },
                format!("{:+.0}°", self.inputs.inclination_degrees),
                phone::Glyph::Angle(self.inputs.inclination_degrees as f32),
            ),
            (
                phone::Picker::Wind,
                trf!("Wind · {}", phone::clock_text(self.inputs.wind_clock)),
                u.format(Quantity::WindSpeed, self.inputs.wind_speed),
                phone::Glyph::Wind {
                    clock: self.inputs.wind_clock as f32,
                    strength: (self.inputs.wind_speed / 12.0) as f32,
                },
            ),
            (
                phone::Picker::Target,
                match aim.vital_diameter_cm {
                    Some(zone) => trf!("Target · {}", u.format(Quantity::ShortLength, zone)),
                    None => tr("Target").to_owned(),
                },
                aim.name().to_owned(),
                phone::Glyph::Figure(aim.figure.as_ref()),
            ),
        ];
        let [range, angle, wind, target] = fields;
        for pair in [[range, angle], [wind, target]] {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (picker, label, value, glyph) in pair {
                    if phone::quick_field(ui, width, &label, &value, glyph).clicked() {
                        self.picker = Some(picker);
                    }
                }
            });
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
    }

    /// Everything else about the shot, folded with a summary each: the
    /// weather, the fine corrections and the target's own numbers.
    fn conditions(
        &mut self,
        ui: &mut egui::Ui,
        data: &Data,
        aim: &Aim,
        bullet: Option<&Bullet>,
        actions: &mut Vec<Action>,
    ) {
        self.conditions_for(ui, data, aim, bullet, false, actions);
    }

    /// The conditions; for a shotgun only the weather, since the fine
    /// corrections, the precision and the rifle limits don't apply.
    fn conditions_for(
        &mut self,
        ui: &mut egui::Ui,
        data: &Data,
        aim: &Aim,
        bullet: Option<&Bullet>,
        shotgun: bool,
        actions: &mut Vec<Action>,
    ) {
        let u = units::prefs(ui.ctx());
        let inputs = &mut self.inputs;
        let weather = &mut self.weather;
        let precision_memo = &mut self.precision;
        ui.horizontal(|ui| {
            ui.label(if data.hunting {
                tr("Animal crossing at")
            } else {
                tr("Target moving at")
            });
            // Birds fly faster than game runs.
            let fastest = if shotgun { 30.0 } else { 15.0 };
            // A bird's speed set for a shotgun doesn't carry over to a rifle.
            inputs.target_speed = inputs.target_speed.min(fastest);
            units::drag(
                ui,
                &mut inputs.target_speed,
                Quantity::WindSpeed,
                0.0..=fastest,
                0.1,
            )
            .on_hover_text(if shotgun {
                tr("Sideways speed of a crossing bird or animal; 0 for a still one")
            } else if data.hunting {
                tr("Walking moose ≈ 1.5, trotting ≈ 4, running ≈ 8 m/s; 0 for a still animal")
            } else {
                tr("Sideways speed of a moving target; 0 for a still one")
            });
        });
        ui.add_space(4.0);

        let pressure = match inputs.pressure_source {
            PressureSource::Station => u.format(Quantity::Pressure, inputs.station_pressure_hpa),
            PressureSource::SeaLevelAndAltitude => format!(
                "{} · {}",
                u.format(Quantity::Pressure, inputs.sea_level_pressure_hpa),
                u.format(Quantity::Altitude, inputs.altitude_m)
            ),
        };
        let mut summary = format!(
            "{} · {pressure}",
            u.format(Quantity::Temperature, inputs.temperature_c)
        );
        if let Some(place) = &inputs.place {
            summary.push_str(" · ");
            summary.push_str(place.name.split(',').next().unwrap_or(&place.name));
        }
        fold(ui, "fold-weather", tr("Weather"), &summary, |ui| {
            weather.panel(ui, inputs, data.country);
            ui.add_space(4.0);
            grid(ui, "weather", |ui| {
                quantity(
                    ui,
                    tr("Temperature"),
                    &mut inputs.temperature_c,
                    Quantity::Temperature,
                    -45.0..=50.0,
                    0.5,
                );
            });
            let air = trf!(
                "{} · {} % · powder {}",
                match inputs.pressure_source {
                    PressureSource::Station => tr("barometer"),
                    PressureSource::SeaLevelAndAltitude => tr("forecast"),
                },
                inputs.humidity_percent.round(),
                if inputs.powder_follows_air {
                    tr("as the air").to_owned()
                } else {
                    u.format(Quantity::Temperature, inputs.powder_temperature_c)
                }
            );
            fold(ui, "fold-air", tr("Air details"), &air, |ui| {
                grid(ui, "air", |ui| {
                    ui.label(tr("Air pressure"));
                    ui.vertical(|ui| {
                        ui.radio_value(
                            &mut inputs.pressure_source,
                            PressureSource::SeaLevelAndAltitude,
                            tr("Sea-level, from the forecast"),
                        );
                        ui.radio_value(
                            &mut inputs.pressure_source,
                            PressureSource::Station,
                            tr("Barometer at your spot"),
                        );
                    });
                    ui.end_row();
                    match inputs.pressure_source {
                        PressureSource::Station => {
                            quantity(
                                ui,
                                tr("Barometer"),
                                &mut inputs.station_pressure_hpa,
                                Quantity::Pressure,
                                500.0..=1100.0,
                                1.0,
                            );
                        }
                        PressureSource::SeaLevelAndAltitude => {
                            quantity(
                                ui,
                                tr("Sea-level pressure"),
                                &mut inputs.sea_level_pressure_hpa,
                                Quantity::Pressure,
                                900.0..=1100.0,
                                1.0,
                            );
                            quantity(
                                ui,
                                tr("Altitude"),
                                &mut inputs.altitude_m,
                                Quantity::Altitude,
                                -400.0..=5000.0,
                                10.0,
                            );
                        }
                    }
                    number(
                        ui,
                        tr("Humidity"),
                        &mut inputs.humidity_percent,
                        0.0..=100.0,
                        1.0,
                        " %",
                    );
                    ui.label(tr("Powder temperature"));
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut inputs.powder_follows_air, tr("same as air"));
                        if !inputs.powder_follows_air {
                            units::drag(
                                ui,
                                &mut inputs.powder_temperature_c,
                                Quantity::Temperature,
                                -45.0..=60.0,
                                0.5,
                            );
                        }
                    });
                    ui.end_row();
                });
            });
        });

        if shotgun {
            return;
        }
        let mut on = Vec::new();
        if inputs.spin_drift {
            on.push(tr("spin drift"));
        }
        if inputs.aerodynamic_jump {
            on.push(tr("aero jump"));
        }
        if inputs.coriolis {
            on.push("Coriolis");
        }
        let mut summary = if on.is_empty() {
            tr("none").to_owned()
        } else {
            on.join(", ")
        };
        if inputs.cant_degrees != 0.0 {
            summary.push_str(&trf!(" · cant {:+.1}°", inputs.cant_degrees));
        }
        fold(ui, "fold-fine", tr("Fine corrections"), &summary, |ui| {
            grid(ui, "fine", |ui| {
                number(
                    ui,
                    tr("Cant"),
                    &mut inputs.cant_degrees,
                    -30.0..=30.0,
                    0.5,
                    "°",
                );
                ui.label("");
                ui.weak(tr("the rifle tilted: + with the scope's top to the right"));
                ui.end_row();
                ui.label(tr("Spin drift"));
                ui.checkbox(&mut inputs.spin_drift, tr("include"));
                ui.end_row();
                ui.label(tr("Aerodynamic jump"));
                ui.checkbox(&mut inputs.aerodynamic_jump, tr("include"))
                    .on_hover_text(tr(
                        "A crosswind throws a spinning bullet a little up or down as it leaves \
                         the muzzle (with a right-hand twist, wind from the right lifts it). \
                         Needs the bullet's length.",
                    ));
                ui.end_row();
                ui.label("Coriolis");
                ui.checkbox(&mut inputs.coriolis, tr("include"));
                ui.end_row();
                if inputs.coriolis {
                    number(
                        ui,
                        tr("  latitude"),
                        &mut inputs.latitude_degrees,
                        -90.0..=90.0,
                        0.1,
                        "°",
                    );
                    number(
                        ui,
                        tr("  shooting towards"),
                        &mut inputs.azimuth_degrees,
                        0.0..=360.0,
                        1.0,
                        tr("° (0 = north)"),
                    );
                }
            });
        });

        if aim.target.is_some() {
            let load = data.loads.iter().find(|load| {
                Some(&load.rifle_id) == inputs.rifle_id.as_ref()
                    && Some(&load.bullet_id) == inputs.bullet_id.as_ref()
            });
            let (measured_sd, from_chronograph) = measured_velocity_sd(load);
            let summary = trf!(
                "{} group · ±{} · ±{}",
                u.format(Quantity::ShortLength, inputs.group_cm),
                u.format(Quantity::Distance, inputs.range_error_m),
                u.format(Quantity::WindSpeed, inputs.wind_error_mps),
            );
            fold(ui, "fold-precision", tr("Your precision"), &summary, |ui| {
                grid(ui, "precision", |ui| {
                    quantity(
                        ui,
                        tr("Your group"),
                        &mut inputs.group_cm,
                        Quantity::ShortLength,
                        0.5..=40.0,
                        0.1,
                    );
                    ui.label("");
                    ui.weak(tr(
                        "5 shots at 100 m from the position you shoot from, edge to edge",
                    ));
                    ui.end_row();
                    if let (Some(rifle_id), Some(bullet_id)) =
                        (inputs.rifle_id.clone(), inputs.bullet_id.clone())
                    {
                        let key = crate::groups::analyse::key_of(
                            crate::groups::analyse::stamp(data),
                            (&rifle_id, &bullet_id),
                        );
                        let precision = *precision_memo.get(key, || {
                            crate::groups::analyse::pool::precision(data, &rifle_id, &bullet_id)
                        });
                        if let Some(precision) = precision {
                            ui.label("");
                            ui.horizontal(|ui| {
                                ui.weak(trf!(
                                    "Your groups: {}",
                                    u.format(Quantity::ShortLength, precision.group_cm)
                                ));
                                if precision.enough()
                                    && ui
                                        .small_button(tr("Use my groups"))
                                        .on_hover_text(tr(
                                            "The spread of this rifle and bullet's groups, each \
                                             about its own centre, as the 5-shot group at 100 m \
                                             it would give on average",
                                        ))
                                        .clicked()
                                {
                                    use_my_groups(inputs, &precision);
                                }
                            });
                            ui.end_row();
                            ui.label("");
                            ui.weak(trf!(
                                "from {} groups, {} shots",
                                precision.groups,
                                precision.shots
                            ));
                            ui.end_row();
                        }
                    }
                    ui.label(tr("Velocity spread"));
                    ui.horizontal(|ui| match inputs.velocity_sd_mps.as_mut() {
                        Some(sd) => {
                            units::drag(ui, sd, Quantity::Speed, 0.0..=50.0, 0.1);
                            if ui
                                .small_button("↺")
                                .on_hover_text(tr("Back to your chronograph's figure"))
                                .clicked()
                            {
                                inputs.velocity_sd_mps = None;
                            }
                        }
                        None => {
                            ui.label(format!(
                                "{} ({})",
                                u.format(Quantity::Speed, measured_sd),
                                if from_chronograph {
                                    tr("your chronograph")
                                } else {
                                    tr("typical")
                                }
                            ));
                            if ui.small_button(tr("Change")).clicked() {
                                inputs.velocity_sd_mps = Some(measured_sd);
                            }
                        }
                    });
                    ui.end_row();
                    quantity(
                        ui,
                        tr("Range known to ±"),
                        &mut inputs.range_error_m,
                        Quantity::Distance,
                        0.0..=50.0,
                        0.5,
                    );
                    quantity(
                        ui,
                        tr("Wind known to ±"),
                        &mut inputs.wind_error_mps,
                        Quantity::WindSpeed,
                        0.0..=10.0,
                        0.1,
                    );
                    number(
                        ui,
                        tr("Wind direction to ±"),
                        &mut inputs.wind_direction_error_hours,
                        0.0..=6.0,
                        0.25,
                        " h",
                    );
                    if aim.is_game() {
                        number(
                            ui,
                            tr("Hit chance needed"),
                            &mut inputs.hit_needed_percent,
                            50.0..=99.0,
                            1.0,
                            " %",
                        );
                    }
                });
                ui.weak(tr(
                    "Each ± is about one standard deviation: two times in three the truth is \
                     within it. The hit chance assumes you hold as the app tells you.",
                ));
            });
        }

        // Only game has limits to change here; any target is picked and
        // edited from its tile and the Targets page.
        let Some(target) = aim.target.as_ref().filter(|_| aim.is_game()) else {
            return;
        };
        let mut summary = aim
            .vital_diameter_cm
            .map_or(String::new(), |cm| u.format(Quantity::ShortLength, cm));
        if let Some(energy) = aim.min_energy_j {
            summary.push_str(&format!(
                " · {} · {}",
                u.format(Quantity::Energy, energy),
                u.format(
                    Quantity::Speed,
                    aim.min_velocity_mps
                        .unwrap_or_else(|| bullet.map_or(inputs.min_velocity, |bullet| {
                            ballistics_shot::min_velocity(bullet, inputs.min_velocity)
                        }))
                )
            ));
        }
        let changed =
            inputs.min_energy_override_j.is_some() || inputs.min_velocity_override_mps.is_some();
        if changed {
            summary.push_str(tr(" · changed"));
        }
        fold(ui, "fold-target", tr("Target limits"), &summary, |ui| {
            grid(ui, "ethics", |ui| {
                overridable(
                    ui,
                    tr("Minimum energy"),
                    &mut inputs.min_energy_override_j,
                    target.min_energy_j.unwrap_or(0.0),
                    Quantity::Energy,
                    0.0..=8000.0,
                    10.0,
                );
                match (
                    target.min_velocity_mps,
                    bullet.and_then(|bullet| bullet.min_expansion_mps),
                ) {
                    (Some(velocity), _) => overridable(
                        ui,
                        tr("Minimum velocity"),
                        &mut inputs.min_velocity_override_mps,
                        velocity,
                        Quantity::Speed,
                        0.0..=900.0,
                        5.0,
                    ),
                    (None, Some(expansion)) => {
                        ui.label(tr("Minimum velocity"));
                        ui.label(trf!(
                            "{} (bullet data)",
                            u.format(Quantity::Speed, expansion)
                        ));
                        ui.end_row();
                    }
                    (None, None) => quantity(
                        ui,
                        tr("Minimum velocity"),
                        &mut inputs.min_velocity,
                        Quantity::Speed,
                        0.0..=900.0,
                        5.0,
                    ),
                }
            });
            ui.weak(tr(
                "Check your bullet maker's expansion data and your country's legal energy \
                 rules.",
            ));
            if ui
                .button(tr("Targets…"))
                .on_hover_text(tr("See the targets or make your own"))
                .clicked()
            {
                actions.push(Action::Goto(Page::Targets));
            }
        });
    }
}

/// The text cut to `chars` characters with an ellipsis, for narrow places.
pub fn shortened(text: &str, chars: usize) -> String {
    if text.chars().count() <= chars {
        text.to_owned()
    } else {
        format!("{}…", text.chars().take(chars - 1).collect::<String>())
    }
}

/// The longest range to calculate a shot at, on the phone and desktop.
pub const MAX_RANGE_M: f64 = 2000.0;

/// "1 click", "3 clicks".
pub fn clicks_text(clicks: i64) -> String {
    if clicks.abs() == 1 {
        trf!("{} click", clicks)
    } else {
        trf!("{} clicks", clicks)
    }
}

/// "100 m" for a plain zero, "100 m, 4.0 cm high" for one above it.
pub fn zero_text(u: &units::UnitPrefs, rifle: &Rifle) -> String {
    let range = u.format(Quantity::Distance, rifle.zero_range_m);
    if rifle.zero_height_cm.abs() < 0.05 {
        range
    } else {
        trf!(
            "{}, {} {}",
            range,
            u.format(Quantity::ShortLength, rifle.zero_height_cm.abs()),
            if rifle.zero_height_cm > 0.0 {
                tr("high")
            } else {
                tr("low")
            }
        )
    }
}

/// "4.0 cm high at 100 m, on the line of sight again at 213 m".
pub fn zero_figure_text(u: &units::UnitPrefs, figure: &ZeroFigure) -> String {
    let at = if figure.height.abs() < 0.0005 {
        trf!(
            "on the line of sight at {}",
            u.format(Quantity::Distance, figure.reference_range)
        )
    } else {
        trf!(
            "{} {} at {}",
            u.format(Quantity::ShortLength, figure.height.abs() * 100.0),
            if figure.height > 0.0 {
                tr("high")
            } else {
                tr("low")
            },
            u.format(Quantity::Distance, figure.reference_range)
        )
    };
    match figure.far_zero {
        Some(far) if (far - figure.reference_range).abs() > 1.0 => trf!(
            "{}, on the line of sight again at {}",
            at,
            u.format(Quantity::Distance, far)
        ),
        _ => at,
    }
}

/// A value the target sets that the hunter may change. Changing it keeps
/// the hunter's number; the reset button goes back to the target's.
fn overridable(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<f64>,
    target_value: f64,
    quantity: Quantity,
    range: std::ops::RangeInclusive<f64>,
    speed: f64,
) {
    ui.label(label);
    ui.horizontal(|ui| {
        let mut shown = value.unwrap_or(target_value);
        if units::drag(ui, &mut shown, quantity, range, speed).changed() {
            *value = Some(shown);
        }
        if value.is_some() {
            let text = units::prefs(ui.ctx()).format(quantity, target_value);
            if ui
                .small_button("↺")
                .on_hover_text(trf!("Back to the target's {}", text))
                .clicked()
            {
                *value = None;
            }
        } else {
            ui.weak(tr("target's"));
        }
    });
    ui.end_row();
}

/// How high the trajectory's graph is on a page, in points.
const PLOT_HEIGHT: f32 = 280.0;

/// The results are this wide (in points) before what explains the answer
/// stands open beside it, and how wide that is.
const INSPECTOR_FROM: f32 = 1180.0;
const INSPECTOR: f32 = 300.0;

/// What was worked out beside the solution itself.
struct Solved {
    table: TableSettings,
    hits: Option<Hits>,
    row_chances: Vec<Option<f64>>,
    min_velocity: f64,
}

/// The results of a solved shot, read from the cache: the view, the
/// solution and the best zero; or why there is no solution.
fn results_view<'a>(
    inputs: &'a Inputs,
    shot: &Shot<'a>,
    solved: Solved,
    computed: &'a Computed,
    example: bool,
) -> Result<(ResultsView<'a>, &'a Solution, Option<&'a OptimalZero>), String> {
    let solution = computed.solution.as_ref().map_err(ToString::to_string)?;
    let view = ResultsView {
        hits: solved.hits,
        row_chances: solved.row_chances,
        inputs,
        rifle: shot.rifle,
        table: solved.table,
        optics: shot.optics,
        aim: shot.aim,
        min_velocity: solved.min_velocity,
        assessment: shot
            .country
            .map(|country| ballistics_shot::assess(shot.bullet, solution, country)),
        zeros: computed.zeros,
        example,
    };
    Ok((view, solution, computed.optimal.as_ref()))
}

/// The example rifle's card: what it is, and the ways to the hunter's own
/// data. It goes for good once there is a gun.
fn get_started(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    let palette = theme::palette(ui.ctx());
    egui::Frame::new()
        .fill(palette.chrome)
        .stroke(theme::hairline(palette.accent))
        .corner_radius(12)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(tr("This is an example rifle")).strong());
            ui.label(tr(
                "Try things out with it. It goes away when you add a gun of your own.",
            ));
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let add =
                    egui::Button::new(RichText::new(tr("Add your gun")).color(palette.on_accent))
                        .fill(palette.accent);
                if ui.add(add).clicked() {
                    actions.push(Action::Goto(Page::Rifles));
                }
                if ui
                    .button(tr("Import a backup"))
                    .on_hover_text(tr("From this app or Strelok Pro"))
                    .clicked()
                {
                    actions.push(Action::ImportBackup);
                }
                if ui
                    .button(tr("Sync from another device"))
                    .on_hover_text(tr("Your guns from a phone or computer you already use"))
                    .clicked()
                {
                    actions.push(Action::OpenSync);
                }
            });
        });
}

/// View settings changed in the results, applied by the page.
#[derive(Default)]
struct ViewRequests {
    magnification: Option<f64>,
    /// Make this height at the reference range the rifle's zero, metres.
    zero_height: Option<f64>,
    dial_elevation: Option<bool>,
    illumination: Option<bool>,
    /// The range table's ranges or columns changed.
    table: Option<TableSettings>,
    /// The hunter chose their county or region.
    region: Option<Option<String>>,
    /// Find the hunter's position, for the shooting light.
    locate: bool,
    /// Save this shot in the shot log.
    log_shot: Option<Box<ballistics_store::Shot>>,
    lower_view: Option<LowerView>,
    phone_tab: Option<PhoneTab>,
    /// Shoot at this range: a row of the range table was clicked.
    range: Option<f64>,
    /// Open another page: this shot's cards, or the shot log.
    goto: Option<Page>,
    /// Choose whose hunting rules to check.
    choose_country: bool,
    /// Go to field mode.
    field: bool,
    /// Open the Compare page with this rifle's loads.
    compare: bool,
}

impl ViewRequests {
    /// The rifle zeroed as asked, if it was. `zeros` tell the reference
    /// range and how much higher this load hits than the rifle's zero load,
    /// so the rifle's own zero is set that much lower.
    fn use_zero(&self, rifle: &Rifle, zeros: &Zeros) -> Option<Rifle> {
        let height = self.zero_height? - zeros.offset_up * zeros.reference;
        let mut zeroed = rifle.clone();
        zeroed.zero_range_m = zeros.reference;
        // Rounded down to the millimetre, so the peak stays inside the zone.
        zeroed.zero_height_cm = (height * 1000.0).floor() / 10.0;
        Some(zeroed)
    }
}

/// The go/no-go facts of a hunt: legal class, season and light.
struct Statuses {
    country: ballistics_store::Country,
    pills: Vec<crate::hunting::Pill>,
    /// The hunter's region, found from their place if not chosen.
    region: Option<String>,
}

/// What a shot is worked out from.
struct Shot<'a> {
    rifle: &'a Rifle,
    bullet: &'a Bullet,
    load: Option<&'a RifleLoad>,
    optics: Option<&'a (Scope, Reticle)>,
    aim: &'a Aim,
    country: Option<ballistics_store::Country>,
}

struct ResultsView<'a> {
    inputs: &'a Inputs,
    rifle: &'a Rifle,
    /// The range table's settings: the rifle's, or as being changed.
    table: TableSettings,
    optics: Option<&'a (Scope, Reticle)>,
    aim: &'a Aim,
    min_velocity: f64,
    /// How the load fares under the hunter's country's rules, if one is set.
    assessment: Option<ballistics_shot::Assessment>,
    zeros: Zeros,
    /// The hit chance, its range and the wind bracket; none without a zone.
    hits: Option<Hits>,
    /// The hit chance at each of the range table's ranges, in order.
    row_chances: Vec<Option<f64>>,
    /// The rifle is the app's example, not the hunter's: nothing is saved.
    example: bool,
}

impl ResultsView<'_> {
    /// The ethical range (none for sport targets and no target) and the
    /// point-blank range with the current zero (none without a zone).
    fn limits_of(&self, solution: &Solution) -> (Option<f64>, Option<PointBlank>) {
        let aim = self.aim;
        // Game: as far as the energy and speed hold up and the hit chance
        // stays at what the hunter asks for.
        let ethical = aim.min_energy_j.and_then(|energy| {
            let by_energy = analysis::ethical_limit(solution, energy, self.min_velocity);
            match (by_energy, self.hits.and_then(|hits| hits.limit)) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            }
        });
        let point_blank = aim
            .vital_diameter_cm
            .and_then(|cm| analysis::point_blank_with_zero(solution, cm / 100.0));
        (ethical, point_blank)
    }

    /// What the zone is called in the hit chance: "hit area" for a drawn
    /// one, else the vital or hit zone.
    fn zone_word(&self) -> &'static str {
        match hits::Zone::of(self.aim) {
            Some(hits::Zone::Shape(_)) => tr("hit area"),
            _ => self.aim.zone_name(),
        }
    }

    /// The wind bracket: how far the bullet goes across for the lowest and
    /// highest likely wind, and whether the middle hold covers it.
    fn bracket_line(&self, ui: &mut egui::Ui) {
        let Some(bracket) = self.hits.and_then(|hits| hits.bracket) else {
            return;
        };
        let u = units::prefs(ui.ctx());
        let side = |drift: f64| {
            if drift >= 0.0 {
                tr("right")
            } else {
                tr("left")
            }
        };
        let text = trf!(
            "Wind {}–{}: the bullet goes {} {} to {} {}",
            u.number(Quantity::WindSpeed, bracket.low_speed, false),
            u.format(Quantity::WindSpeed, bracket.high_speed),
            u.format(Quantity::ShortLength, bracket.low_drift.abs() * 100.0),
            side(bracket.low_drift),
            u.format(Quantity::ShortLength, bracket.high_drift.abs() * 100.0),
            side(bracket.high_drift),
        );
        if bracket.fits {
            ui.label(trf!(
                "{text}; holding for the middle keeps both in the {zone}.",
                text = text,
                zone = self.zone_word()
            ));
        } else {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                trf!(
                    "{text}: more than the {zone} allows. Get closer or wait for steadier wind.",
                    text = text,
                    zone = self.zone_word()
                ),
            );
        }
    }

    /// "Moose at 150 m", or "Shot at 150 m" without a target.
    fn title(&self, ui: &egui::Ui) -> String {
        let range = units::prefs(ui.ctx()).format(Quantity::Distance, self.inputs.target_range_m);
        match &self.aim.target {
            Some(target) => trf!("{} at {}", target_name(target), range),
            None => trf!("Shot at {}", range),
        }
    }

    /// The legal class, the season and the light, for a game target when
    /// the hunter's country is set.
    fn statuses(&self) -> Option<Statuses> {
        let target = self.aim.target.as_ref().filter(|_| self.aim.is_game())?;
        let assessment = self.assessment.as_ref()?;
        let country = assessment.country;
        let species = target.catalog_id.as_deref().unwrap_or(&target.id);
        let mut region = self.inputs.region.clone();
        crate::hunting::resolve_region(country, &mut region, self.inputs.place.as_ref());
        let mut pills = Vec::new();
        if let Some(needed) = target.ammunition_level(country) {
            let (allowed, text) = crate::i18n::short_verdict(assessment, needed);
            let full = crate::i18n::verdict(assessment, needed, target_name(target));
            let tone = match allowed {
                ballistics_shot::Allowed::Yes => crate::hunting::Tone::Open,
                ballistics_shot::Allowed::IfExpanding => crate::hunting::Tone::Warn,
                ballistics_shot::Allowed::No => crate::hunting::Tone::Closed,
            };
            pills.push(crate::hunting::Pill {
                what: "class",
                text,
                tone,
                detail: format!("{full}\n\n{}", crate::i18n::rules_help(country.rules())),
                needs_position: false,
            });
        }
        for pill in crate::hunting::pills(
            country,
            species,
            target_name(target),
            region.as_deref(),
            self.inputs.place.as_ref(),
        ) {
            pills.push(pill);
        }
        Some(Statuses {
            country,
            pills,
            region,
        })
    }

    /// The statuses as pills, with the region to choose and a way to find
    /// the hunter's position.
    fn go_no_go(&self, ui: &mut egui::Ui, statuses: &Statuses, requested: &mut ViewRequests) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 6.0);
            crate::flags::show(ui, statuses.country, 11.0);
            if ui
                .small_button(trf!(
                    "Rules: {}",
                    crate::i18n::country_name(statuses.country)
                ))
                .on_hover_text(tr(
                    "Whose hunting rules are checked: legal ammunition, seasons and shooting \
                     light. Click to change.",
                ))
                .clicked()
            {
                requested.choose_country = true;
            }
            for pill in &statuses.pills {
                if pill.what == "season" {
                    // Without a region the drop-down asks for it instead.
                    if statuses.region.is_some() {
                        crate::hunting::pill(ui, &pill.text, pill.tone, &pill.detail);
                    }
                    let mut region = statuses.region.clone();
                    crate::hunting::region_menu(ui, statuses.country, &mut region);
                    if region != statuses.region {
                        requested.region = Some(region);
                    }
                } else if pill.needs_position && crate::sensors::can_locate() {
                    if ui
                        .button(tr("Shooting light: use my position"))
                        .on_hover_text(&pill.detail)
                        .clicked()
                    {
                        requested.locate = true;
                    }
                } else {
                    crate::hunting::pill(ui, &pill.text, pill.tone, &pill.detail);
                }
            }
        });
        if statuses.region != self.inputs.region && requested.region.is_none() {
            requested.region = Some(statuses.region.clone());
        }
    }

    /// The answer, then what is allowed, then the table or the trajectory.
    /// Notes in `requested` what the hunter changed.
    fn show(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        optimal: Option<&OptimalZero>,
        requested: &mut ViewRequests,
    ) {
        let (ethical, point_blank) = self.limits_of(solution);
        // A very wide window has room for what explains the answer beside
        // it, open; otherwise it is folded into the answer's card.
        let beside = ui.available_width() >= INSPECTOR_FROM;
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                if beside {
                    let gap = 16.0 + 2.0 * ui.spacing().item_spacing.x;
                    ui.set_width(ui.available_width() - INSPECTOR - gap);
                }
                if let Some(height) =
                    self.answer(ui, solution, optimal, ethical, point_blank, !beside)
                {
                    requested.zero_height = Some(height);
                }
                ui.add_space(6.0);
                self.answer_actions(ui, solution, requested);
                ui.add_space(2.0);
                self.rules(ui, requested);
                self.warnings(ui, solution);
                ui.add_space(8.0);
                self.lower_view(ui, solution, ethical, point_blank, requested);
            });
            if beside {
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.set_width(INSPECTOR);
                    rail_panel(ui, |ui| {
                        ui.label(RichText::new(tr("How it lands")).strong());
                        if let Some(row) = solution.at(self.inputs.target_range_m) {
                            self.landing(ui, &row);
                        }
                        ui.add_space(8.0);
                        ui.label(RichText::new(tr("Zero and stability")).strong());
                        if let Some(height) = self.zero_details(ui, solution, optimal) {
                            requested.zero_height = Some(height);
                        }
                    });
                });
            }
        });
    }

    /// What the law says of this shot, with whose law it is; or, for game
    /// with no country chosen, the way to choose one.
    fn rules(&self, ui: &mut egui::Ui, requested: &mut ViewRequests) {
        if let Some(statuses) = self.statuses() {
            self.go_no_go(ui, &statuses, requested);
            ui.add_space(4.0);
        } else if self.aim.is_game()
            && self.assessment.is_none()
            && ui
                .small_button(tr("Hunting rules: none…"))
                .on_hover_text(tr(
                    "Choose a country to check the legal ammunition, the seasons and the \
                     shooting light",
                ))
                .clicked()
        {
            requested.choose_country = true;
        }
    }

    /// The range table or the trajectory as a graph, under tabs.
    fn lower_view(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        ethical: Option<f64>,
        point_blank: Option<PointBlank>,
        requested: &mut ViewRequests,
    ) {
        let inputs = self.inputs;
        let view = inputs.lower_view;
        ui.horizontal(|ui| {
            for (choice, label) in [
                (LowerView::Table, tr("Range table")),
                (LowerView::Graph, tr("Trajectory")),
            ] {
                let text = RichText::new(label).size(16.0);
                if ui.selectable_label(view == choice, text).clicked() && view != choice {
                    requested.lower_view = Some(choice);
                }
            }
            if view == LowerView::Table {
                ui.add_space(12.0);
                self.table_heading(ui, requested);
            }
        });
        ui.separator();
        if view == LowerView::Table {
            egui::ScrollArea::horizontal()
                .id_salt("range-table")
                .show(ui, |ui| {
                    self.rich_table(ui, solution, ethical, point_blank, requested);
                });
            ui.add_space(6.0);
            ui.small(Self::table_notes(ethical, point_blank));
        } else {
            let vital_radius = self.aim.vital_diameter_cm.map(|cm| cm / 200.0);
            self.plot(ui, solution, vital_radius, ethical, PLOT_HEIGHT);
        }
    }

    /// "Range table  100–400 m every 25 m  [Columns…]", the button opening
    /// the table's ranges and columns.
    fn table_heading(&self, ui: &mut egui::Ui, requested: &mut ViewRequests) {
        let u = units::prefs(ui.ctx());
        let table = self.table;
        ui.horizontal(|ui| {
            ui.weak(trf!(
                "{}–{} every {}",
                u.format(Quantity::Distance, table.start_m),
                u.format(Quantity::Distance, table.end_m),
                u.format(Quantity::Distance, table.step_m)
            ));
            if self.example {
                // Kept for a rifle, and the example isn't one.
                return;
            }
            let button = ui
                .button(tr("Columns…"))
                .on_hover_text(tr("The table's ranges and columns, kept for this rifle"));
            let mut changed = table;
            egui::Popup::from_toggle_button_response(&button)
                .id(ui.make_persistent_id("table-columns"))
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| {
                    ui.set_min_width(280.0);
                    table_settings(ui, &mut changed, self.rifle.click_unit);
                });
            if changed != table {
                requested.table = Some(changed);
            }
        });
    }

    /// The limits that matter at a glance, and the rest folded.
    fn limits(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        optimal: Option<&OptimalZero>,
        ethical: Option<f64>,
        point_blank: Option<PointBlank>,
    ) -> Option<f64> {
        let u = units::prefs(ui.ctx());
        // On a computer, a row each: what it is on the left, the value on
        // the right.
        let rows = !mobile::is_narrow(ui.ctx());
        let fact = |ui: &mut egui::Ui, label: &str, value: String, note: String| {
            if rows {
                let value = RichText::new(value).size(19.0);
                let galley = egui::WidgetText::from(value.clone()).into_galley(
                    ui,
                    Some(egui::TextWrapMode::Extend),
                    f32::INFINITY,
                    egui::TextStyle::Body,
                );
                ui.horizontal(|ui| {
                    let text_width = ui.available_width() - galley.size().x - 12.0;
                    ui.allocate_ui_with_layout(
                        egui::vec2(text_width, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            ui.set_width(text_width);
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.weak(label);
                            if !note.is_empty() {
                                ui.weak(RichText::new(note).small());
                            }
                        },
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(galley);
                    });
                });
                ui.separator();
                return;
            }
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                ui.weak(label);
                ui.label(RichText::new(value).size(17.0));
                if !note.is_empty() {
                    ui.weak(RichText::new(note).small());
                }
            });
        };
        let facts = |ui: &mut egui::Ui| {
            if let Some(min_energy) = self.aim.min_energy_j {
                let value = match ethical {
                    Some(range) => u.format(Quantity::Distance, range),
                    None => trf!(
                        "beyond {}",
                        u.format(
                            Quantity::Distance,
                            solution.samples.last().map_or(0.0, |sample| sample.range)
                        )
                    ),
                };
                let mut note = if self.min_velocity > 0.0 {
                    format!(
                        "≥ {}, ≥ {}",
                        u.format(Quantity::Energy, min_energy),
                        u.format(Quantity::Speed, self.min_velocity)
                    )
                } else {
                    format!("≥ {}", u.format(Quantity::Energy, min_energy))
                };
                if self.hits.is_some() {
                    note.push_str(&trf!(", ≥ {:.0} % hits", self.inputs.hit_needed_percent));
                }
                fact(ui, tr("Ethical max"), value, note);
            }
            if let Some(hits) = self.hits {
                fact(
                    ui,
                    tr("Hit chance"),
                    percent(hits.chance),
                    trf!("in the {}, holding as told", self.zone_word()),
                );
            }
            if self.aim.vital_diameter_cm.is_some() {
                fact(
                    ui,
                    tr("Dead-on hold"),
                    point_blank_short(&u, point_blank, self.aim),
                    tr("with your zero").to_owned(),
                );
            }
            if let Some(row) = solution.at(self.inputs.target_range_m) {
                fact(
                    ui,
                    tr("At the target"),
                    format!(
                        "{} · {} · {:.2} s",
                        u.format(Quantity::Speed, row.velocity),
                        u.format(Quantity::Energy, row.energy_j),
                        row.time
                    ),
                    tr("speed, energy and time of flight").to_owned(),
                );
            }
        };
        facts(ui);
        let mut use_zero = None;
        egui::CollapsingHeader::new(tr("Details"))
            .id_salt("limit-details")
            .show(ui, |ui| use_zero = self.zero_details(ui, solution, optimal));
        use_zero
    }

    /// The zero as it stands, the best point-blank zero with a way to make
    /// it the rifle's, today's muzzle velocity and the bullet's stability.
    /// Returns the zero asked for: a height at the reference range, metres.
    fn zero_details(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        optimal: Option<&OptimalZero>,
    ) -> Option<f64> {
        let u = units::prefs(ui.ctx());
        let zeros = self.zeros;
        let reference = zeros.reference;
        let mut use_zero = None;
        let row = |ui: &mut egui::Ui, label: &str, add: &mut dyn FnMut(&mut egui::Ui)| {
            ui.weak(label);
            add(ui);
            ui.add_space(2.0);
        };
        {
            if let Some(figure) = zeros.figure {
                row(ui, tr("Your zero"), &mut |ui| {
                    ui.label(zero_figure_text(&u, &figure));
                });
            }
            if self.aim.vital_diameter_cm.is_some() {
                row(ui, tr("Best point-blank zero"), &mut |ui| match optimal {
                    Some(best) => {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(trf!(
                                "{}: {}; highest at {}",
                                match zeros.best_height {
                                    Some(height) => trf!(
                                        "{} {} at {} (zero at {})",
                                        u.format(Quantity::ShortLength, height.abs() * 100.0),
                                        if height >= 0.0 { tr("high") } else { tr("low") },
                                        u.format(Quantity::Distance, reference),
                                        u.format(Quantity::Distance, best.zero_range),
                                    ),
                                    None => trf!(
                                        "zero at {}",
                                        u.format(Quantity::Distance, best.zero_range)
                                    ),
                                },
                                point_blank_text(&u, Some(best.point_blank), self.aim),
                                u.format(Quantity::Distance, best.peak_range)
                            ));
                            if let Some(height) = zeros.best_height
                                && !self.example
                                && ui
                                    .small_button(tr("Make it my zero"))
                                    .on_hover_text(make_zero_hint(&u, &zeros, height))
                                    .clicked()
                            {
                                use_zero = Some(height);
                            }
                        });
                    }
                    None => {
                        ui.label(tr("not found"));
                    }
                });
            }
            row(ui, tr("Muzzle velocity today"), &mut |ui| {
                ui.label(u.format(Quantity::Speed, solution.muzzle_velocity));
            });
            row(ui, tr("Stability (Miller Sg)"), &mut |ui| {
                ui.label(
                    solution
                        .stability
                        .map_or(tr("unknown: enter the bullet length").to_owned(), |sg| {
                            format!("{sg:.2}")
                        }),
                );
            });
        }
        use_zero
    }

    /// The view through the scope, with its magnification and what it
    /// shows: held or dialled, lit or not.
    fn sight_picture(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        size: f32,
        requested: &mut ViewRequests,
    ) {
        ui.heading(tr("Through the scope"));
        let Some((scope, reticle)) = self.optics else {
            ui.weak(tr(
                "Choose a scope and reticle for this rifle (Guns page) to see the sight picture \
                 here.",
            ));
            return;
        };
        let Some(row) = solution.at(self.inputs.target_range_m) else {
            return;
        };
        let magnification =
            scope.clamp_magnification(self.inputs.magnification.unwrap_or(scope.magnification_max));
        let click_mrad = match self.rifle.click_unit {
            ClickUnit::Mil => self.rifle.click_value,
            ClickUnit::Moa => self.rifle.click_value * RAD_PER_MOA * 1000.0,
        };
        let (impact_mrad, dialled_clicks) =
            sight_impact(&row, click_mrad, self.inputs.dial_elevation);
        let picture = SightPicture {
            scope,
            reticle,
            magnification,
            impact_mrad,
            figure: self.aim.figure.as_ref(),
            range_m: row.range,
            illumination: self.inputs.illumination,
            spread_mrad: self.hits.map(|hits| {
                let per_metre = 1000.0 / row.range.max(1.0);
                [hits.spread.across * per_metre, hits.spread.up * per_metre]
            }),
        };
        let drawn = picture.show(ui, size);
        let mut chosen = magnification;
        if magnification_slider(ui, &mut chosen, scope, size).changed() {
            requested.magnification = Some(chosen);
        }
        view_toggles(ui, self.inputs, scope, requested);
        ui.label(RichText::new(trf!(
            "{} · {:.1} mrad across ({:.1} m at 100 m)",
            magnification_text(magnification),
            drawn.field_of_view_mrad,
            drawn.field_of_view_mrad / 10.0
        )));

        ui.add_space(4.0);
        ui.label(RichText::new(format!("{} · {}", scope.display_name(), reticle.name)).small());
        if self.inputs.dial_elevation {
            ui.small(trf!(
                "Dial {} {}, then hold the orange dot on the target.",
                clicks_text(dialled_clicks.abs() as i64),
                if dialled_clicks >= 0.0 {
                    tr("up")
                } else {
                    tr("down")
                }
            ));
        } else {
            ui.small(tr(
                "Hold the orange dot on the target: the crosshair then sits where the picture \
                 shows it.",
            ));
        }
        let u = units::prefs(ui.ctx());
        if let (Some(target), Some(zone)) = (&self.aim.target, self.aim.vital_diameter_cm) {
            let zones = self
                .aim
                .figure
                .as_ref()
                .filter(|figure| !figure.zones.is_empty());
            let key = match zones {
                Some(figure) if figure.rings.is_some() => {
                    tr("green: the hit area, with the moose test figure's rings").to_owned()
                }
                Some(_) => tr("green: the hit area").to_owned(),
                None => trf!(
                    "green circle: the {size} {zone}",
                    size = u.format(Quantity::ShortLength, zone),
                    zone = self.aim.zone_name()
                ),
            };
            ui.small(trf!(
                "{} at {}, true size; {}.",
                target_name(target),
                u.format(Quantity::Distance, row.range),
                key,
            ));
        }
        if !drawn.impact_in_view {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr("The impact is outside the view: zoom out or dial."),
            );
        }
        let scale = scope.reticle_scale(magnification);
        // A plain crosshair has no marks whose size could be off.
        if reticle.id != PLAIN_CROSSHAIR && (scale - 1.0).abs() > 0.01 {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                trf!(
                    "Second focal plane: the reticle's marks are true only at {reference}×. At \
                     {magnification:.1}× each mark spans {scale:.2}× its stated value; the picture \
                     accounts for this.",
                    reference = scope
                        .reticle_reference_magnification
                        .unwrap_or(scope.magnification_max),
                    magnification = magnification,
                    scale = scale,
                ),
            );
        }
        if !drawn.field_of_view_known {
            ui.small(trf!(
                "Field of view not published; estimated as {:.0} mrad from the magnification. \
                 Enter the scope's field of view (Guns, My scopes) for a true picture.",
                drawn.field_of_view_mrad
            ));
        }
    }

    fn unit(&self) -> ClickUnit {
        self.rifle.click_unit
    }

    /// "Log this shot": keeps the solution at the range in the shot log.
    fn log_button(&self, ui: &mut egui::Ui, row: &RangeRow, requested: &mut ViewRequests) {
        if ui
            .button(tr("Log this shot"))
            .on_hover_text(tr(
                "Keep this hold, the weather and the range in the shot log, to add what came \
                 of it and where the animal stood",
            ))
            .clicked()
        {
            let shot = crate::shot_log::from_solution(self.inputs, self.rifle, self.aim, row);
            requested.log_shot = Some(Box::new(shot));
        }
    }

    fn clicks(&self, angle: f64) -> i64 {
        (angle / self.rifle.click_value).round() as i64
    }

    fn warnings(&self, ui: &mut egui::Ui, solution: &Solution) {
        let cant = self.inputs.cant_degrees;
        if cant != 0.0
            && let Some((right, up)) = solution.cant_shift(self.inputs.target_range_m)
        {
            let u = units::prefs(ui.ctx());
            ui.colored_label(
                ui.visuals().warn_fg_color,
                trf!(
                    "Canted {:.1}° {}: a dead-on hold lands {} {} and {} {} of a level one. \
                     The holds above are for the tilted reticle; better to hold the rifle level.",
                    cant.abs(),
                    if cant > 0.0 { tr("right") } else { tr("left") },
                    u.format(Quantity::ShortLength, right.abs() * 100.0),
                    if right >= 0.0 {
                        tr("right")
                    } else {
                        tr("left")
                    },
                    u.format(Quantity::ShortLength, up.abs() * 100.0),
                    if up >= 0.0 { tr("higher") } else { tr("lower") },
                ),
            );
        }
        match solution.stability {
            Some(sg) if sg < 1.0 => {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    trf!(
                        "⚠ Sg {sg:.2}: this twist will not stabilise the bullet, so it may tumble.",
                        sg = sg
                    ),
                );
            }
            Some(sg) if sg < 1.4 => {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    trf!(
                        "Sg {sg:.2} is marginal; BC and accuracy may suffer, especially in cold air.",
                        sg = sg
                    ),
                );
            }
            _ => {}
        }
        if let Some(row) = solution.at(self.inputs.target_range_m)
            && (0.8..1.2).contains(&row.mach)
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                trf!(
                    "Mach {:.2} at the target: near the sound barrier drag changes fast, so \
                     predictions get less certain.",
                    row.mach
                ),
            );
        }
    }

    fn plot(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        vital_radius: Option<f64>,
        ethical: Option<f64>,
        height: f32,
    ) {
        let u = units::prefs(ui.ctx());
        let palette = theme::palette(ui.ctx());
        let x = |metres: f64| u.show(Quantity::Distance, metres);
        let y = |metres: f64| u.show(Quantity::ShortLength, metres * 100.0);
        let max_range = self.table.end_m.max(self.inputs.target_range_m);
        let path: Vec<[f64; 2]> = solution
            .samples
            .iter()
            .filter(|sample| sample.range <= max_range)
            .map(|sample| [x(sample.range), y(sample.drop)])
            .collect();
        // Without a zone the view is framed as for a 20 cm one.
        let zone = vital_radius.map(y);
        let zone_cm = zone.unwrap_or_else(|| y(0.1));
        let world = plot_world(&path, x(max_range), zone_cm);
        let target = x(self.inputs.target_range_m);
        let target_drop_cm = solution
            .at(self.inputs.target_range_m)
            .map(|row| y(row.drop));

        let mut command = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(tr("Fit"))
                .on_hover_text(tr("Show the whole trajectory (or double-click the graph)"))
                .clicked()
            {
                command = Some(PlotCommand::Fit);
            }
            if ui.button(tr("Zoom in")).clicked() {
                command = Some(PlotCommand::ZoomIn);
            }
            if ui.button(tr("Zoom out")).clicked() {
                command = Some(PlotCommand::ZoomOut);
            }
            let to_target = ui.add_enabled(
                target_drop_cm.is_some(),
                egui::Button::new(tr("Zoom to target")),
            );
            if to_target
                .on_hover_text(tr("Close-up of the bullet path around the target range"))
                .clicked()
            {
                command = Some(PlotCommand::Target);
            }
            // Not on a phone: the buttons say enough, and the line would
            // wrap into the graph.
            if !mobile::is_narrow(ui.ctx()) {
                ui.weak(tr(
                    "Drag to pan · ⌘/Ctrl + scroll or pinch to zoom · double-click to fit",
                ));
            }
        });

        Plot::new("hunting-trajectory")
            .height(height)
            .legend(Legend::default())
            .x_axis_label(trf!("Range ({})", u.label(Quantity::Distance)))
            .y_axis_label(trf!(
                "Height above line of sight ({})",
                u.label(Quantity::ShortLength)
            ))
            // The page scrolls with the wheel; zooming needs ⌘/Ctrl or a pinch.
            .allow_scroll(false)
            .allow_boxed_zoom(false)
            .include_x(world.min()[0])
            .include_x(world.max()[0])
            .include_y(world.min()[1])
            .include_y(world.max()[1])
            .show(ui, |plot_ui| {
                match command {
                    Some(PlotCommand::Fit) => plot_ui.set_auto_bounds(true),
                    Some(PlotCommand::ZoomIn) => {
                        let center = plot_ui.plot_bounds().center();
                        plot_ui.zoom_bounds(egui::vec2(ZOOM_STEP, ZOOM_STEP), center);
                    }
                    Some(PlotCommand::ZoomOut) => {
                        let center = plot_ui.plot_bounds().center();
                        plot_ui.zoom_bounds(egui::vec2(1.0 / ZOOM_STEP, 1.0 / ZOOM_STEP), center);
                    }
                    Some(PlotCommand::Target) => {
                        if let Some(drop_cm) = target_drop_cm {
                            plot_ui.set_plot_bounds(target_view(target, drop_cm, zone_cm));
                        }
                    }
                    None => {}
                }
                // Keep any panned or zoomed view on the trajectory.
                if !plot_ui.auto_bounds().any() {
                    let view = plot_ui.plot_bounds();
                    let clamped = clamp_view(view, world);
                    if clamped != view {
                        plot_ui.set_plot_bounds(clamped);
                    }
                }

                if let Some(zone) = zone {
                    let zone_name = capitalised(self.aim.zone_name());
                    plot_ui.hline(HLine::new(&zone_name, zone).color(palette.good));
                    plot_ui.hline(HLine::new(&zone_name, -zone).color(palette.good));
                }
                plot_ui.hline(HLine::new(tr("Line of sight"), 0.0).color(palette.text_muted));
                plot_ui.line(
                    Line::new(tr("Bullet"), PlotPoints::from(path))
                        .width(2.0_f32)
                        .color(palette.accent),
                );
                plot_ui.vline(VLine::new(tr("Target"), target).color(palette.text));
                if let Some(limit) = ethical.filter(|limit| *limit <= max_range) {
                    plot_ui.vline(VLine::new(tr("Ethical limit"), x(limit)).color(palette.alarm));
                }
            });
    }

    /// The range table, with at most `limit` columns besides the range.
    /// Returns true when some were left out.
    fn table(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        ethical: Option<f64>,
        limit: Option<usize>,
    ) -> bool {
        let settings = self.table;
        let u = units::prefs(ui.ctx());
        let header = |name: &str, quantity: Quantity| format!("{name} {}", u.label(quantity));
        let (range_header, drop_header, wind_header, speed_header, energy_header, lead_header) = (
            header(tr("Range"), Quantity::Distance),
            header(tr("Height"), Quantity::ShortLength),
            header(tr("Wind"), Quantity::ShortLength),
            u.label(Quantity::Speed).to_owned(),
            header(tr("Energy"), Quantity::Energy),
            header(tr("Lead"), Quantity::ShortLength),
        );
        let show = settings.columns;
        let target_speed = self.inputs.target_speed;
        // Each column: header and the cell text for a row (None at the muzzle
        // for corrections, which are undefined at zero range).
        type Cell<'a> = Box<dyn Fn(&RangeRow) -> String + 'a>;
        let angle = |unit: ClickUnit, radians: f64| format!("{:+.2}", from_radians(unit, radians));
        let candidates: Vec<(bool, &str, bool, Cell<'_>)> = vec![
            (
                true,
                &range_header,
                false,
                Box::new(|row| format!("{:.0}", u.show(Quantity::Distance, row.range))),
            ),
            (
                show.drop_length,
                &drop_header,
                false,
                Box::new(|row| u.number(Quantity::ShortLength, row.drop * 100.0, true)),
            ),
            (
                show.drop_clicks,
                tr("Elev clicks"),
                true,
                Box::new(|row| {
                    format!(
                        "{:+}",
                        self.clicks(from_radians(self.unit(), row.elevation_correction))
                    )
                }),
            ),
            (
                show.drop_mil,
                tr("Elev mil"),
                true,
                Box::new(move |row| angle(ClickUnit::Mil, row.elevation_correction)),
            ),
            (
                show.drop_moa,
                tr("Elev MOA"),
                true,
                Box::new(move |row| angle(ClickUnit::Moa, row.elevation_correction)),
            ),
            (
                show.wind_length,
                &wind_header,
                false,
                Box::new(|row| u.number(Quantity::ShortLength, row.windage * 100.0, true)),
            ),
            (
                show.wind_clicks,
                tr("Wind clicks"),
                true,
                Box::new(|row| {
                    format!(
                        "{:+}",
                        self.clicks(from_radians(self.unit(), row.windage_correction))
                    )
                }),
            ),
            (
                show.wind_mil,
                tr("Wind mil"),
                true,
                Box::new(move |row| angle(ClickUnit::Mil, row.windage_correction)),
            ),
            (
                show.wind_moa,
                tr("Wind MOA"),
                true,
                Box::new(move |row| angle(ClickUnit::Moa, row.windage_correction)),
            ),
            (
                show.velocity,
                &speed_header,
                false,
                Box::new(|row| u.number(Quantity::Speed, row.velocity, false)),
            ),
            (
                show.energy,
                &energy_header,
                false,
                Box::new(|row| u.number(Quantity::Energy, row.energy_j, false)),
            ),
            (
                show.time,
                tr("Time s"),
                false,
                Box::new(|row| format!("{:.3}", row.time)),
            ),
            (
                target_speed > 0.0,
                &lead_header,
                false,
                Box::new(|row| {
                    u.number(
                        Quantity::ShortLength,
                        analysis::moving_target_lead(row, target_speed).distance * 100.0,
                        false,
                    )
                }),
            ),
        ];
        let mut columns: Vec<(&str, bool, Cell<'_>)> = candidates
            .into_iter()
            .filter(|column| column.0)
            .map(|(_, header, correction, cell)| (header, correction, cell))
            .collect();
        let left_out = limit.is_some_and(|limit| columns.len() > limit + 1);
        if let Some(limit) = limit
            && left_out
        {
            // Keep the columns that matter most for a shot: the clicks, the
            // angles in the scope's unit, the lead, the energy.
            let (elevation, wind, other) = match self.unit() {
                ClickUnit::Mil => (tr("Elev mil"), tr("Wind mil"), tr("Elev MOA")),
                ClickUnit::Moa => (tr("Elev MOA"), tr("Wind MOA"), tr("Elev mil")),
            };
            let rank = |header: &str| match header {
                _ if header == tr("Elev clicks") => 0,
                _ if header == elevation => 1,
                _ if header == wind => 2,
                _ if header == lead_header => 3,
                _ if header == energy_header => 4,
                _ if header == tr("Wind clicks") => 5,
                _ if header == drop_header => 6,
                _ if header == other => 7,
                _ => 8,
            };
            let mut order: Vec<usize> = (1..columns.len()).collect();
            order.sort_by_key(|&index| rank(columns[index].0));
            order.truncate(limit);
            columns = columns
                .into_iter()
                .enumerate()
                .filter(|(index, _)| *index == 0 || order.contains(index))
                .map(|(_, column)| column)
                .collect();
        }

        egui::Grid::new("dope")
            .striped(true)
            .spacing([14.0, 3.0])
            .show(ui, |ui| {
                for (header, _, _) in &columns {
                    ui.strong(*header);
                }
                ui.end_row();
                for range in settings.ranges() {
                    let Some(row) = solution.at(range) else { break };
                    let unethical = ethical.is_some_and(|limit| range > limit);
                    for (_, correction, cell) in &columns {
                        let text = if *correction && range <= 0.0 {
                            "–".to_owned()
                        } else {
                            cell(&row)
                        };
                        if unethical {
                            ui.colored_label(ui.visuals().error_fg_color, text);
                        } else {
                            ui.label(text);
                        }
                    }
                    ui.end_row();
                }
            });
        left_out
    }

    /// How to read the phone's table, under it: outside what scrolls
    /// sideways, so it stays in view.
    fn table_note(ui: &mut egui::Ui, ethical: Option<f64>) {
        ui.small(if ethical.is_some() {
            tr(
                "Elevation and wind are corrections: up and right positive. Red rows are past \
                 your ethical range. Confirm the table on paper at real distances before hunting.",
            )
        } else {
            tr(
                "Elevation and wind are corrections: up and right positive. Confirm the table on \
                 paper at real distances.",
            )
        });
    }
}

/// How much a range table column stands out.
#[derive(Clone, Copy, PartialEq)]
enum Weight {
    /// The range.
    Range,
    /// What to dial or hold: large.
    Key,
    /// The rest: small and muted.
    Other,
}

impl ResultsView<'_> {
    /// The desktop's range table: what to dial or hold stands out, the row
    /// for this shot is outlined, the dead-on ranges have a green bar, rows
    /// past the ethical limit are red, and clicking a row shoots at it.
    fn rich_table(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        ethical: Option<f64>,
        point_blank: Option<PointBlank>,
        requested: &mut ViewRequests,
    ) {
        let prefs = units::prefs(ui.ctx());
        let u = &prefs;
        let palette = theme::palette(ui.ctx());
        let show = self.table.columns;
        let unit = self.unit();
        let (other_unit, unit_name, other_name) = match unit {
            ClickUnit::Mil => (ClickUnit::Moa, "mil", "MOA"),
            ClickUnit::Moa => (ClickUnit::Mil, "MOA", "mil"),
        };
        let shows = |unit: ClickUnit, mil: bool, moa: bool| match unit {
            ClickUnit::Mil => mil,
            ClickUnit::Moa => moa,
        };
        type Cell<'a> = Box<dyn Fn(&RangeRow, usize) -> String + 'a>;
        // (group, header, weight, cell)
        let mut columns: Vec<(u8, String, Weight, Cell<'_>)> = vec![(
            0,
            u.label(Quantity::Distance).to_owned(),
            Weight::Range,
            Box::new(|row, _| format!("{:.0}", u.show(Quantity::Distance, row.range))),
        )];
        let angle = |unit: ClickUnit, radians: f64| format!("{:+.2}", from_radians(unit, radians));
        for (group, clicks, mil, moa, length, correction, length_of) in [
            (
                1,
                show.drop_clicks,
                show.drop_mil,
                show.drop_moa,
                show.drop_length,
                (|row: &RangeRow| row.elevation_correction) as fn(&RangeRow) -> f64,
                (|row: &RangeRow| row.drop) as fn(&RangeRow) -> f64,
            ),
            (
                2,
                show.wind_clicks,
                show.wind_mil,
                show.wind_moa,
                show.wind_length,
                |row: &RangeRow| row.windage_correction,
                |row: &RangeRow| row.windage,
            ),
        ] {
            if clicks {
                columns.push((
                    group,
                    tr("clicks").to_owned(),
                    Weight::Key,
                    Box::new(move |row, _| {
                        format!("{:+}", self.clicks(from_radians(unit, correction(row))))
                    }),
                ));
            }
            if shows(unit, mil, moa) {
                columns.push((
                    group,
                    unit_name.to_owned(),
                    if clicks { Weight::Other } else { Weight::Key },
                    Box::new(move |row, _| angle(unit, correction(row))),
                ));
            }
            if shows(other_unit, mil, moa) {
                columns.push((
                    group,
                    other_name.to_owned(),
                    Weight::Other,
                    Box::new(move |row, _| angle(other_unit, correction(row))),
                ));
            }
            if length {
                columns.push((
                    group,
                    u.label(Quantity::ShortLength).to_owned(),
                    Weight::Other,
                    Box::new(move |row, _| {
                        u.number(Quantity::ShortLength, length_of(row) * 100.0, true)
                    }),
                ));
            }
        }
        if show.hit_chance && !self.row_chances.is_empty() {
            columns.push((
                3,
                tr("hit chance").to_owned(),
                Weight::Other,
                Box::new(|_, index| {
                    self.row_chances
                        .get(index)
                        .copied()
                        .flatten()
                        .map_or(String::new(), percent)
                }),
            ));
        }
        let target_speed = self.inputs.target_speed;
        for (wanted, header, cell) in [
            (
                show.velocity,
                u.label(Quantity::Speed).to_owned(),
                Box::new(|row: &RangeRow, _: usize| u.number(Quantity::Speed, row.velocity, false))
                    as Cell<'_>,
            ),
            (
                show.energy,
                u.label(Quantity::Energy).to_owned(),
                Box::new(|row: &RangeRow, _: usize| {
                    u.number(Quantity::Energy, row.energy_j, false)
                }),
            ),
            (
                show.time,
                "s".to_owned(),
                Box::new(|row: &RangeRow, _: usize| format!("{:.3}", row.time)),
            ),
            (
                target_speed > 0.0,
                trf!("lead {}", u.label(Quantity::ShortLength)),
                Box::new(move |row: &RangeRow, _: usize| {
                    u.number(
                        Quantity::ShortLength,
                        analysis::moving_target_lead(row, target_speed).distance * 100.0,
                        false,
                    )
                }),
            ),
        ] {
            if wanted {
                columns.push((3, header, Weight::Other, cell));
            }
        }

        let rows: Vec<(f64, RangeRow)> = self
            .table
            .ranges()
            .map_while(|range| solution.at(range).map(|row| (range, row)))
            .collect();
        // The row for this shot, if the range is one of the table's; else
        // the row it comes after, marked by a line under it.
        let target = self.inputs.target_range_m;
        let current = rows
            .iter()
            .position(|(range, _)| (range - target).abs() <= self.table.step_m * 0.01);
        let before = rows
            .windows(2)
            .position(|pair| pair[0].0 < target && target < pair[1].0)
            .filter(|_| current.is_none());
        // The bottom of the row before and the top of the row after.
        let mut gap = (None, None);

        let font = |weight: Weight| match weight {
            Weight::Range => egui::FontId::proportional(16.0),
            Weight::Key => egui::FontId::proportional(18.0),
            Weight::Other => egui::FontId::proportional(12.5),
        };
        let header_font = egui::FontId::proportional(12.0);
        let painter = ui.painter().clone();
        let measure = |text: &str, font: egui::FontId| {
            painter
                .layout_no_wrap(text.to_owned(), font, palette.text)
                .size()
                .x
        };
        let widths: Vec<f32> = columns
            .iter()
            .map(|(_, header, weight, cell)| {
                rows.iter()
                    .enumerate()
                    .map(|(index, (_, row))| measure(&cell(row, index), font(*weight)))
                    .fold(measure(header, header_font.clone()), f32::max)
                    + 18.0
            })
            .collect();
        let total: f32 = widths.iter().sum::<f32>() + 12.0;

        // The group headings over their columns, then the column headings.
        let wind = trf!(
            "Wind {}, {}",
            u.format(Quantity::WindSpeed, self.inputs.wind_speed),
            phone::clock_text(self.inputs.wind_clock)
        );
        let (rect, _) = ui.allocate_exact_size(egui::vec2(total, 34.0), egui::Sense::hover());
        let mut x = rect.left() + 12.0;
        let mut group_start = (0u8, x);
        let mut groups = Vec::new();
        for ((group, header, weight, _), width) in columns.iter().zip(&widths) {
            if *group != group_start.0 {
                groups.push((group_start.0, group_start.1, x));
                group_start = (*group, x);
            }
            let align = if *weight == Weight::Range {
                egui::Align2::LEFT_BOTTOM
            } else {
                egui::Align2::RIGHT_BOTTOM
            };
            let at = if *weight == Weight::Range {
                x
            } else {
                x + width - 18.0
            };
            painter.text(
                egui::pos2(at, rect.bottom() - 2.0),
                align,
                header,
                header_font.clone(),
                palette.text_muted,
            );
            x += width;
        }
        groups.push((group_start.0, group_start.1, x));
        for (group, from, to) in groups {
            let title = match group {
                1 => tr("Elevation, up").to_owned(),
                2 => trf!("{}, right", wind),
                _ => continue,
            };
            painter.text(
                egui::pos2(from, rect.top() + 2.0),
                egui::Align2::LEFT_TOP,
                title,
                egui::FontId::proportional(13.0),
                palette.text,
            );
            painter.line_segment(
                [
                    egui::pos2(from, rect.top() + 18.0),
                    egui::pos2(to - 18.0, rect.top() + 18.0),
                ],
                egui::Stroke::new(1.0_f32, palette.stroke),
            );
        }

        let dead_on = |range: f64| {
            point_blank.is_some_and(|blank| range >= blank.near_limit && range <= blank.far_limit)
        };
        for (index, (range, row)) in rows.iter().enumerate() {
            let (rect, response) =
                ui.allocate_exact_size(egui::vec2(total, 30.0), egui::Sense::click());
            if before == Some(index) {
                gap.0 = Some((rect.left(), rect.bottom()));
            } else if before.is_some_and(|before| before + 1 == index) {
                gap.1 = Some(rect.top());
            }
            let response = response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(trf!("Shoot at {}", u.format(Quantity::Distance, *range)));
            if response.clicked() {
                requested.range = Some(*range);
            }
            let is_current = current == Some(index);
            let fill = if is_current {
                palette.raised
            } else if response.hovered() {
                palette.hover
            } else if index % 2 == 1 {
                palette.background
            } else {
                egui::Color32::TRANSPARENT
            };
            painter.rect_filled(rect, 5.0, fill);
            if is_current {
                painter.rect_stroke(
                    rect.shrink(1.0),
                    5.0,
                    egui::Stroke::new(2.0_f32, palette.accent),
                    egui::StrokeKind::Inside,
                );
            }
            if dead_on(*range) {
                painter.rect_filled(
                    egui::Rect::from_min_size(
                        rect.left_top() + egui::vec2(3.0, 4.0),
                        egui::vec2(4.0, rect.height() - 8.0),
                    ),
                    2.0,
                    palette.good,
                );
            }
            let beyond = ethical.is_some_and(|limit| *range > limit);
            let mut x = rect.left() + 12.0;
            for ((_, _, weight, cell), width) in columns.iter().zip(&widths) {
                let text = if *weight != Weight::Range && *range <= 0.0 {
                    "–".to_owned()
                } else {
                    cell(row, index)
                };
                let colour = match (beyond, weight) {
                    (true, Weight::Other) if palette.dark => palette.alarm.gamma_multiply(0.8),
                    (true, _) => palette.alarm,
                    (false, Weight::Other) => palette.text_muted,
                    (false, _) => palette.text,
                };
                let (align, at) = if *weight == Weight::Range {
                    (egui::Align2::LEFT_CENTER, x)
                } else {
                    (egui::Align2::RIGHT_CENTER, x + width - 18.0)
                };
                painter.text(
                    egui::pos2(at, rect.center().y),
                    align,
                    text,
                    font(*weight),
                    colour,
                );
                x += width;
            }
        }
        // Between two rows: a line where the shot's range falls, over both.
        if let (Some((left, bottom)), Some(top)) = gap {
            let y = (bottom + top) / 2.0;
            painter.line_segment(
                [egui::pos2(left, y), egui::pos2(left + total, y)],
                egui::Stroke::new(2.0_f32, palette.accent),
            );
            painter.add(egui::Shape::convex_polygon(
                vec![
                    egui::pos2(left, y - 5.0),
                    egui::pos2(left + 7.0, y),
                    egui::pos2(left, y + 5.0),
                ],
                palette.accent,
                egui::Stroke::NONE,
            ));
        }
    }

    /// What the range table's colours and signs mean.
    fn table_notes(ethical: Option<f64>, point_blank: Option<PointBlank>) -> String {
        let mut notes = vec![tr(
            "Corrections: up and right positive. Click a row to shoot at that range.",
        )];
        if point_blank.is_some() {
            notes.push(tr("Green: hold dead on."));
        }
        if ethical.is_some() {
            notes.push(tr("Red: past your ethical range."));
        }
        notes.push(tr("Confirm the table on paper at real distances."));
        notes.join(" ")
    }
}

/// A quiet panel in the results' right rail: darker than the page, unlike
/// the input tiles, which are buttons.
fn rail_panel(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    let chrome = theme::palette(ui.ctx()).chrome;
    egui::Frame::new()
        .fill(chrome)
        .corner_radius(6)
        .inner_margin(12)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // The scope view masks its corners in the panel's colour.
            ui.visuals_mut().panel_fill = chrome;
            add(ui);
        });
}

/// Where the bullet lands relative to the crosshair, in mrad (x right, y
/// up), and the elevation clicks dialled. Windage is always held: hunters
/// rarely dial wind.
fn sight_impact(row: &RangeRow, click_mrad: f64, dial_elevation: bool) -> ([f64; 2], f64) {
    let elevation_mrad = row.elevation_correction * 1000.0;
    let clicks = if dial_elevation {
        (elevation_mrad / click_mrad).round()
    } else {
        0.0
    };
    (
        [
            -row.windage_correction * 1000.0,
            -(elevation_mrad - clicks * click_mrad),
        ],
        clicks,
    )
}

#[derive(Clone, Copy)]
enum PlotCommand {
    Fit,
    ZoomIn,
    ZoomOut,
    Target,
}

const ZOOM_STEP: f32 = 1.5;
/// The closest the trajectory graph zooms: 10 m of range by 2 cm of height.
const MIN_VIEW: [f64; 2] = [10.0, 2.0];

/// The area the graph may show: the whole path out to `max_range`, the
/// vital zone and a little margin, and nothing beyond.
fn plot_world(path: &[[f64; 2]], max_range: f64, zone_cm: f64) -> PlotBounds {
    let heights = path.iter().map(|point| point[1]);
    let low = heights.clone().fold(-zone_cm * 3.0, f64::min);
    let high = heights.fold(zone_cm * 1.5, f64::max);
    let margin = (high - low) * 0.08;
    PlotBounds::from_min_max(
        [0.0, low - margin],
        [max_range.max(MIN_VIEW[0]), high + margin],
    )
}

/// A close-up around the target: ±25 % of the range (at least ±50 m), high
/// enough to show the bullet against the vital zone.
fn target_view(target: f64, drop_cm: f64, zone_cm: f64) -> PlotBounds {
    let half_width = (target * 0.25).max(50.0);
    let half_height = (zone_cm * 2.0).max(drop_cm.abs() * 0.4).max(15.0);
    PlotBounds::from_min_max(
        [target - half_width, drop_cm - half_height],
        [target + half_width, drop_cm + half_height],
    )
}

/// Moves and resizes `view` so it stays inside `world`, no larger than it
/// and no smaller than `MIN_VIEW`.
fn clamp_view(view: PlotBounds, world: PlotBounds) -> PlotBounds {
    let axis = |index: usize| {
        let (world_low, world_high) = (world.min()[index], world.max()[index]);
        let span = (view.max()[index] - view.min()[index])
            .max(MIN_VIEW[index])
            .min(world_high - world_low);
        let center = (view.min()[index] + view.max()[index]) / 2.0;
        let low = (center - span / 2.0).clamp(world_low, world_high - span);
        (low, low + span)
    };
    let (x, y) = (axis(0), axis(1));
    PlotBounds::from_min_max([x.0, y.0], [x.1, y.1])
}

/// "Use my groups": the measured groups' expected 5-shot group at 100 m,
/// edge to edge, as "Your group".
fn use_my_groups(inputs: &mut Inputs, precision: &crate::groups::analyse::pool::Precision) {
    inputs.group_cm = precision.group_cm.clamp(0.5, 40.0);
}

fn capitalised(text: &str) -> String {
    let mut characters = text.chars();
    characters
        .next()
        .map(|first| first.to_uppercase().chain(characters).collect())
        .unwrap_or_default()
}

/// "never inside the vital zone", or the hit zone on sport targets.
fn never_inside(aim: &Aim) -> &'static str {
    if aim.target.is_some() && !aim.is_game() {
        tr("never inside the hit zone")
    } else {
        tr("never inside the vital zone")
    }
}

fn point_blank_text(u: &UnitPrefs, point_blank: Option<PointBlank>, aim: &Aim) -> String {
    let distance = |metres: f64| u.format(Quantity::Distance, metres);
    let zone = u.format(
        Quantity::ShortLength,
        aim.vital_diameter_cm.unwrap_or_default() / 2.0,
    );
    match point_blank {
        Some(PointBlank {
            near_limit,
            far_limit,
        }) if near_limit > 0.5 => {
            trf!(
                "{}–{} inside ±{}",
                distance(near_limit),
                distance(far_limit),
                zone
            )
        }
        Some(PointBlank { far_limit, .. }) => {
            trf!("out to {} inside ±{}", distance(far_limit), zone)
        }
        None => never_inside(aim).to_owned(),
    }
}

/// "to 305 m (±15 cm)", "25–262 m (±15 cm)".
fn point_blank_short(u: &UnitPrefs, point_blank: Option<PointBlank>, aim: &Aim) -> String {
    let distance = |metres: f64| u.format(Quantity::Distance, metres);
    let zone = u.format(
        Quantity::ShortLength,
        aim.vital_diameter_cm.unwrap_or_default() / 2.0,
    );
    match point_blank {
        Some(PointBlank {
            near_limit,
            far_limit,
        }) if near_limit > 0.5 => {
            format!("{}–{} (±{zone})", distance(near_limit), distance(far_limit))
        }
        Some(PointBlank { far_limit, .. }) => trf!("to {} (±{})", distance(far_limit), zone),
        None => never_inside(aim).to_owned(),
    }
}

/// What "Make it my zero" does, for its hover text.
fn make_zero_hint(u: &UnitPrefs, zeros: &Zeros, height: f64) -> String {
    let told = |height: f64| {
        trf!(
            "{} {}",
            u.format(Quantity::ShortLength, height.abs() * 100.0),
            if height >= 0.0 { tr("high") } else { tr("low") }
        )
    };
    let reference = zeros.reference;
    let rifle = height - zeros.offset_up * reference;
    if zeros.offset_up == 0.0 {
        trf!(
            "After you have zeroed the rifle {} at {}: saves it as the rifle's zero.",
            told(height),
            u.format(Quantity::Distance, reference),
        )
    } else {
        trf!(
            "This bullet hits {} at {} with the rifle zeroed {} with its zero load. After \
             zeroing like that, saves it as the rifle's zero.",
            told(height),
            u.format(Quantity::Distance, reference),
            told(rifle),
        )
    }
}

/// Dial or hold, and the reticle lit: how the sight picture shows the shot.
fn view_toggles(ui: &mut egui::Ui, inputs: &Inputs, scope: &Scope, requested: &mut ViewRequests) {
    ui.horizontal_wrapped(|ui| {
        let mut dial = inputs.dial_elevation;
        if ui
            .checkbox(&mut dial, tr("Dial the elevation"))
            .on_hover_text(tr("Otherwise the picture shows the hold over"))
            .changed()
        {
            requested.dial_elevation = Some(dial);
        }
        if scope.illuminated {
            let mut lit = inputs.illumination;
            if ui.checkbox(&mut lit, tr("Illumination")).changed() {
                requested.illumination = Some(lit);
            }
        }
    });
}

/// The range table's ranges and columns.
fn table_settings(ui: &mut egui::Ui, table: &mut TableSettings, unit: ClickUnit) {
    grid(ui, "table-range", |ui| {
        quantity(
            ui,
            tr("From"),
            &mut table.start_m,
            Quantity::Distance,
            0.0..=2900.0,
            5.0,
        );
        quantity(
            ui,
            tr("To"),
            &mut table.end_m,
            Quantity::Distance,
            10.0..=3000.0,
            10.0,
        );
        ui.label(tr("Every"));
        ui.horizontal_wrapped(|ui| {
            let u = units::prefs(ui.ctx());
            let distance = u.unit(Quantity::Distance);
            for every in [10.0, 25.0, 50.0, 100.0] {
                let metres = distance.base(every);
                if ui
                    .selectable_label((table.step_m - metres).abs() < 0.01, format!("{every:.0}"))
                    .clicked()
                {
                    table.step_m = metres;
                }
            }
            units::drag(ui, &mut table.step_m, Quantity::Distance, 1.0..=500.0, 1.0);
        });
        ui.end_row();
    });
    ui.separator();
    let columns = &mut table.columns;
    let length = units::prefs(ui.ctx())
        .label(Quantity::ShortLength)
        .to_owned();
    let (angle, other) = match unit {
        ClickUnit::Mil => ("mil", "MOA"),
        ClickUnit::Moa => ("MOA", "mil"),
    };
    grid(ui, "table-columns", |ui| {
        ui.label(tr("Elevation"));
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut columns.drop_clicks, tr("clicks"));
            match unit {
                ClickUnit::Mil => {
                    ui.checkbox(&mut columns.drop_mil, angle);
                    ui.checkbox(&mut columns.drop_moa, other);
                }
                ClickUnit::Moa => {
                    ui.checkbox(&mut columns.drop_moa, angle);
                    ui.checkbox(&mut columns.drop_mil, other);
                }
            }
            ui.checkbox(&mut columns.drop_length, &length)
                .on_hover_text(tr("Where a dead-on hold hits: + above the aim, − below"));
        });
        ui.end_row();
        ui.label(tr("Wind"));
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut columns.wind_clicks, tr("clicks"));
            match unit {
                ClickUnit::Mil => {
                    ui.checkbox(&mut columns.wind_mil, angle);
                    ui.checkbox(&mut columns.wind_moa, other);
                }
                ClickUnit::Moa => {
                    ui.checkbox(&mut columns.wind_moa, angle);
                    ui.checkbox(&mut columns.wind_mil, other);
                }
            }
            ui.checkbox(&mut columns.wind_length, &length);
        });
        ui.end_row();
        ui.label(tr("Also"));
        ui.horizontal_wrapped(|ui| {
            ui.checkbox(&mut columns.hit_chance, tr("hit chance"));
            ui.checkbox(&mut columns.velocity, tr("speed"));
            ui.checkbox(&mut columns.energy, tr("energy"));
            ui.checkbox(&mut columns.time, tr("time of flight"));
        });
        ui.end_row();
    });
}

fn wind_description(clock: f64) -> &'static str {
    let hour = clock.rem_euclid(12.0);
    match hour {
        h if !(0.75..11.25).contains(&h) => tr("headwind"),
        h if h < 2.25 => tr("from front right"),
        h if h < 3.75 => tr("full value from right"),
        h if h < 5.25 => tr("from rear right"),
        h if h < 6.75 => tr("tailwind"),
        h if h < 8.25 => tr("from rear left"),
        h if h < 9.75 => tr("full value from left"),
        _ => tr("from front left"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ballistics_core::DragModel;
    use ballistics_store::{VelocityPoint, ZeroWeather};

    #[test]
    fn inputs_saved_with_the_3d_view_open_still_load() {
        // The 3D scene is gone; what was saved while it showed opens the
        // graph, and nothing else of the inputs is lost.
        let mut saved = serde_json::to_value(Inputs::default()).unwrap();
        saved["lower_view"] = "scene".into();
        saved["trajectory_3d"] = true.into();
        saved["target_range_m"] = 275.0.into();
        let inputs: Inputs = serde_json::from_value(saved).unwrap();
        assert!(inputs.lower_view == LowerView::Graph);
        assert_eq!(inputs.target_range_m, 275.0);

        // Compare loads was a tab here before it had a page of its own:
        // what was saved with it open opens the range table.
        let mut saved = serde_json::to_value(Inputs::default()).unwrap();
        saved["lower_view"] = "compare".into();
        saved["target_range_m"] = 180.0.into();
        let inputs: Inputs = serde_json::from_value(saved).unwrap();
        assert!(inputs.lower_view == LowerView::Table);
        assert_eq!(inputs.target_range_m, 180.0);
    }

    #[test]
    fn rifles_and_shotguns_keep_their_own_ranges() {
        let mut inputs = Inputs {
            target_range_m: 200.0,
            ..Inputs::default()
        };
        inputs.range_for(false);
        assert_eq!(inputs.target_range_m, 200.0);

        // The first shotgun starts close, not at the rifle's 200 m.
        inputs.range_for(true);
        assert_eq!(inputs.target_range_m, SHOTGUN_RANGE_M);
        inputs.target_range_m = 25.0;
        inputs.range_for(true);
        assert_eq!(inputs.target_range_m, 25.0);

        inputs.range_for(false);
        assert_eq!(inputs.target_range_m, 200.0);
        inputs.range_for(true);
        assert_eq!(inputs.target_range_m, 25.0);
    }

    #[test]
    fn velocity_measured_in_the_rifle_overrides_the_box() {
        let rifle = Rifle::new("Tikka", "6-5x55-se", 8.0);
        let mut bullet = Bullet::new_manual("6-5x55-se", 6.71);
        bullet.mass_g = 9.1;
        bullet.bc_g7 = Some(0.25);
        bullet.drag_model = BcModel::G7;
        bullet.muzzle_velocity_mps = 800.0;
        let page = CalculatorPage::new(Inputs::default());

        let from_box = page.scenario(&rifle, &bullet, None);
        assert_eq!(from_box.load.muzzle_velocity, 800.0);
        assert_eq!(from_box.bullet.drag_model, DragModel::G7);
        assert_eq!(from_box.bullet.ballistic_coefficient, 0.25);
        assert_eq!(from_box.bullet.length_m, None);

        let mut measured = RifleLoad::new(&rifle.id, &bullet.id);
        measured.velocities.push(VelocityPoint {
            temperature_c: -5.0,
            velocity_mps: 781.0,
            shots: None,
        });
        let scenario = page.scenario(&rifle, &bullet, Some(&measured));
        assert_eq!(scenario.load.muzzle_velocity, 781.0);
        assert_eq!(scenario.load.reference_temperature_c, -5.0);
        assert!((scenario.rifle.twist_m - 8.0 * 0.0254).abs() < 1e-12);
        // Without its own zero weather the load uses the rifle's.
        assert_eq!(
            scenario.zero_atmosphere.temperature_c,
            rifle.zero_temperature_c
        );
        assert_eq!(scenario.zero_powder_temperature_c, rifle.zero_temperature_c);
    }

    #[test]
    fn load_zero_weather_offset_and_bc_bands_reach_the_engine() {
        let rifle = Rifle::new("Tikka", "308-win", 10.0);
        let mut bullet = Bullet::new_manual("308-win", 7.82);
        bullet.mass_g = 11.7;
        bullet.bc_g1 = Some(0.45);
        bullet.muzzle_velocity_mps = 790.0;
        bullet.bc_bands = vec![
            ballistics_store::BcBand {
                velocity_mps: 800.0,
                bc: 0.45,
            },
            ballistics_store::BcBand {
                velocity_mps: 500.0,
                bc: 0.40,
            },
        ];
        let page = CalculatorPage::new(Inputs {
            temperature_c: -10.0,
            ..Inputs::default()
        });
        let mut load = RifleLoad::new(&rifle.id, &bullet.id);
        load.impact_offset_mrad = [0.2, -0.5];
        load.zero = LoadZero::SameAsShot;

        let scenario = page.scenario(&rifle, &bullet, Some(&load));
        assert_eq!(scenario.impact_offset, [0.0002, -0.0005]);
        assert_eq!(scenario.zero_atmosphere.temperature_c, -10.0);
        assert_eq!(scenario.zero_powder_temperature_c, -10.0);
        assert!((scenario.bullet.bc_at(650.0) - 0.425).abs() < 1e-12);

        let weather = ZeroWeather {
            temperature_c: 3.0,
            powder_temperature_c: 8.0,
            pressure_hpa: 980.0,
            humidity_percent: 40.0,
        };
        load.zero = LoadZero::Recorded(weather);
        let scenario = page.scenario(&rifle, &bullet, Some(&load));
        assert_eq!(scenario.zero_atmosphere.pressure_hpa, 980.0);
        assert_eq!(scenario.zero_powder_temperature_c, 8.0);

        bullet.drag_model = BcModel::Custom;
        bullet.drag_curve = vec![
            ballistics_store::DragPoint { mach: 0.5, cd: 0.2 },
            ballistics_store::DragPoint { mach: 2.0, cd: 0.3 },
        ];
        let scenario = page.scenario(&rifle, &bullet, Some(&load));
        let curve = scenario
            .bullet
            .drag_curve
            .expect("the curve reaches the engine");
        assert_eq!(curve.points(), [(0.5, 0.2), (2.0, 0.3)]);
    }

    #[test]
    fn target_shooting_has_no_ethical_limits() {
        let inputs = Inputs::default();
        let hunting = Data {
            hunting: true,
            ..Data::default()
        };
        let aim = Aim::new(&inputs, &hunting);
        assert!(aim.is_game() && aim.min_energy_j.is_some());
        assert_eq!(aim.zone_name(), "vital zone");
        let shooting = Data::default();
        let aim = Aim::new(&inputs, &shooting);
        assert!(!aim.is_game());
        assert_eq!(aim.min_energy_j, None);
        assert_eq!(aim.min_velocity_mps, None);
        assert_eq!(aim.zone_name(), "hit zone");
        assert!(aim.vital_diameter_cm.is_some(), "the hit zone stays");
    }

    #[test]
    fn panned_or_zoomed_views_stay_on_the_trajectory() {
        let world = PlotBounds::from_min_max([0.0, -120.0], [400.0, 20.0]);
        let clamp = |min: [f64; 2], max: [f64; 2]| {
            let view = clamp_view(PlotBounds::from_min_max(min, max), world);
            (view.min(), view.max())
        };
        // Panned far away: pulled back to the edge, size kept.
        assert_eq!(
            clamp([900.0, 500.0], [1000.0, 540.0]),
            ([300.0, -20.0], [400.0, 20.0])
        );
        // Zoomed out past everything: shows the whole world.
        assert_eq!(
            clamp([-5000.0, -9000.0], [9000.0, 9000.0]),
            ([0.0, -120.0], [400.0, 20.0])
        );
        // Zoomed in too far: grows to the minimum around the same centre.
        assert_eq!(
            clamp([199.9, -50.01], [200.1, -49.99]),
            ([195.0, -51.0], [205.0, -49.0])
        );
        // Already inside: untouched.
        assert_eq!(
            clamp([100.0, -60.0], [200.0, 0.0]),
            ([100.0, -60.0], [200.0, 0.0])
        );
    }

    #[test]
    fn world_covers_the_path_and_the_vital_zone() {
        let path = [[0.0, -4.5], [100.0, 0.0], [400.0, -110.0]];
        let world = plot_world(&path, 400.0, 10.0);
        assert_eq!(world.min()[0], 0.0);
        assert_eq!(world.max()[0], 400.0);
        assert!(world.min()[1] < -110.0 && world.max()[1] > 15.0);
    }

    #[test]
    fn held_shots_land_below_the_crosshair_and_dialled_ones_on_it() {
        let row = RangeRow {
            range: 300.0,
            time: 0.4,
            drop: -0.5,
            windage: -0.12,
            elevation_correction: 0.5 / 300.0,
            windage_correction: 0.12 / 300.0,
            velocity: 620.0,
            mach: 1.8,
            energy_j: 2200.0,
        };
        let (held, clicks) = sight_impact(&row, 0.1, false);
        assert_eq!(clicks, 0.0);
        assert!((held[1] + 1.6667).abs() < 1e-3, "{held:?}");
        assert!(
            (held[0] + 0.4).abs() < 1e-9,
            "wind pushes the impact left: {held:?}"
        );

        let (dialled, clicks) = sight_impact(&row, 0.1, true);
        assert_eq!(clicks, 17.0);
        assert!(
            dialled[1].abs() < 0.05,
            "only the click rounding remains: {dialled:?}"
        );
        assert_eq!(dialled[0], held[0]);
    }

    #[test]
    fn use_my_groups_sets_the_five_shot_group_at_100_m_edge_to_edge() {
        use crate::groups::analyse::pool::{Precision, five_shot_group_cm};
        // σ 0.1 mrad with a .308: 3.07 cm centre to centre, plus 0.782 cm.
        let precision = Precision {
            sigma_mrad: 0.1,
            groups: 2,
            shots: 10,
            group_cm: five_shot_group_cm(0.1, Some(7.82)),
        };
        let mut inputs = Inputs::default();
        use_my_groups(&mut inputs, &precision);
        assert!(
            (inputs.group_cm - 3.852).abs() < 1e-9,
            "{}",
            inputs.group_cm
        );
    }
}
