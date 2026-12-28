//! Shotgun loads side by side, for the Compare page: a shell from a barrel
//! of a gun, through the barrel's own choke or another. Their patterns on
//! the animal at the range, and their numbers. So a tighter choke, a
//! bigger shot size or another gun can be weighed against each other
//! before anything is changed on the gun.

use ballistics_core::RangeRow;
use serde::{Deserialize, Serialize};

use super::*;

/// A load in a comparison: a shell from a barrel of a gun, through the
/// barrel's own choke or another.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pick {
    pub shotgun_id: String,
    pub barrel: usize,
    /// Another choke than the one in the gun's record, to try it.
    #[serde(default)]
    pub choke: Option<ChokeName>,
    pub shell_id: String,
}

/// Every shell the gun takes, from one of its barrels: where a comparison
/// of a gun's loads starts.
pub fn picks_for(data: &Data, shotgun: &Shotgun, barrel: usize) -> Vec<Pick> {
    data.shells
        .iter()
        .filter(|shell| shotgun.takes(shell))
        .map(|shell| Pick {
            shotgun_id: shotgun.id.clone(),
            barrel: barrel.min(shotgun.barrels.len().saturating_sub(1)),
            choke: None,
            shell_id: shell.id.clone(),
        })
        .collect()
}

/// What a load does at the range.
#[derive(Clone)]
enum Outcome {
    Shot {
        row: Option<shells::ShotRow>,
        /// The pattern in the 30-inch circle at 40 yards, %.
        percent: f64,
    },
    Slug(Option<RangeRow>),
    Failed(String),
}

/// A load worked out, kept while it is in the comparison.
struct Solved {
    key: Key,
    worked: Worked,
    /// The row at a range, worked out when the range changes.
    at: Option<(f64, Outcome)>,
    /// A shot's pellets on the animal, for the pattern's picture.
    seen: Option<(SeenKey, Seen)>,
    /// Still in the comparison this frame.
    used: bool,
}

/// What the Compare page keeps for shotgun loads while it is open: the
/// load being put together to add, what was worked out, and which shot is
/// drawn.
#[derive(Default)]
pub struct Comparison {
    draft: Option<Pick>,
    solved: Vec<Solved>,
    seed: u64,
}

/// A load of the comparison, ready to show.
struct Entry {
    /// Where it is among the comparison's loads.
    at: usize,
    pick: Pick,
    name: String,
    choke: String,
    key: Key,
}

/// What the hunter asked for in a view of the comparison.
#[derive(Default)]
pub struct Asked {
    /// Calculate with this load.
    pub shoot: Option<Pick>,
}

/// The day's conditions as a shell flies in them: shot level, without a
/// rifle's spin or jump, which don't change it.
pub(super) fn flown_in(
    shell: &Shell,
    conditions: &ballistics_shot::Conditions,
) -> ballistics_shot::Conditions {
    if shell.is_slug() {
        conditions.clone()
    } else {
        ballistics_shot::Conditions {
            inclination_degrees: 0.0,
            cant_degrees: 0.0,
            spin_drift: false,
            aerodynamic_jump: false,
            ..conditions.clone()
        }
    }
}

/// The gun, shell and pattern boards a pick stands for, with its choke in
/// the gun; none when one of them is gone or the shell doesn't fit.
fn resolve(pick: &Pick, data: &Data, conditions: &ballistics_shot::Conditions) -> Option<Key> {
    let shotgun = data.shotguns.iter().find(|gun| gun.id == pick.shotgun_id)?;
    let shell = data.shells.iter().find(|shell| shell.id == pick.shell_id)?;
    if pick.barrel >= shotgun.barrels.len() || !shotgun.takes(shell) {
        return None;
    }
    let mut shotgun = shotgun.clone();
    let load = match pick.choke {
        Some(name) => {
            // Another choke has no boards of its own: its nominal pattern.
            shotgun.barrels[pick.barrel].choke = Choke::Name { name };
            None
        }
        None => stored_load(data, &shotgun.id, &shell.id).cloned(),
    };
    Some(Key {
        conditions: flown_in(shell, conditions),
        shell: shell.clone(),
        barrel: pick.barrel,
        shotgun,
        load,
    })
}

/// Whether a load stands for something now: its gun and shell are there,
/// and the shell fits the gun.
pub fn stands(pick: &Pick, data: &Data) -> bool {
    data.shotguns
        .iter()
        .find(|gun| gun.id == pick.shotgun_id)
        .zip(data.shells.iter().find(|shell| shell.id == pick.shell_id))
        .is_some_and(|(gun, shell)| pick.barrel < gun.barrels.len() && gun.takes(shell))
}

/// The row at the range: the table's own, or worked out for it.
fn outcome(key: &Key, worked: &Worked, range_m: f64) -> Outcome {
    match worked {
        Worked::Failed(problem) => Outcome::Failed(problem.clone()),
        Worked::Shot(table) => {
            let own = table
                .rows
                .iter()
                .find(|row| (row.range_m - range_m).abs() < 0.01)
                .cloned();
            let row = own.or_else(|| {
                if !(range_m > 0.0 && range_m <= SHOT_TABLE_LIMIT_M) {
                    return None;
                }
                let pellet = shells::pellet(&key.shell)?;
                shells::shot_rows(
                    &pellet,
                    &table.pattern,
                    &key.shell,
                    table.muzzle_velocity_mps,
                    &key.conditions,
                    &[range_m],
                    Some(&table.swarm),
                )
                .ok()?
                .pop()
            });
            Outcome::Shot {
                row,
                percent: table.pattern.percent,
            }
        }
        Worked::Slug(muzzle, rows) => {
            let own = rows
                .iter()
                .find(|row| (row.range - range_m).abs() < 0.01)
                .cloned();
            Outcome::Slug(own.or_else(|| {
                if !(range_m > 0.0 && range_m <= SLUG_TABLE_LIMIT_M) {
                    return None;
                }
                shells::slug_rows(
                    &key.shotgun,
                    &key.shell,
                    &key.conditions,
                    *muzzle,
                    &[range_m],
                )
                .ok()?
                .pop()
            }))
        }
    }
}

/// Whether the law allows the shell from the gun for the species, as far
/// as the rules know it; the shell's own page says why.
fn allowed(shotgun: &Shotgun, shell: &Shell, species: &str, country: Country) -> Option<bool> {
    let law = country.shotgun_law();
    let catalog = Catalog::builtin().target(species)?;
    if !catalog.ammunition.contains_key(&country) {
        return Some(false);
    }
    Some(match shell.payload {
        Payload::Shot { pellet_mm, .. } => {
            matches!(law.shot(species, shotgun.gauge()), ShotVerdict::Allowed)
                && law.max_pellet_mm.is_none_or(|max| pellet_mm <= max + 1e-9)
                && !(shell.has_lead()
                    && law.no_lead_for_waterfowl
                    && catalog.group() == TargetGroup::Waterfowl)
        }
        Payload::Slug { .. } => matches!(
            law.slug(species, shotgun.gauge(), shotgun.barrels.len()),
            SlugVerdict::Allowed { .. }
        ),
    })
}

impl Comparison {
    /// The loads that stand for something now: a gun, a barrel and a
    /// shell that fits it. One whose gun or shell is gone is left out, and
    /// kept: a delete that is undone brings it back.
    fn entries(
        picks: &[Pick],
        data: &Data,
        conditions: &ballistics_shot::Conditions,
    ) -> Vec<Entry> {
        let found: Vec<(usize, &Pick, Key)> = picks
            .iter()
            .enumerate()
            .filter_map(|(at, pick)| Some((at, pick, resolve(pick, data, conditions)?)))
            .collect();
        let one_gun = found
            .iter()
            .all(|(_, pick, _)| pick.shotgun_id == found[0].1.shotgun_id);
        found
            .into_iter()
            .map(|(at, pick, key)| {
                let mut name = Vec::new();
                if !one_gun {
                    name.push(key.shotgun.name.clone());
                }
                if key.shotgun.barrels.len() > 1 {
                    name.push(barrel_names(&key.shotgun)[pick.barrel].clone());
                }
                name.push(key.shell.display_name());
                Entry {
                    at,
                    pick: pick.clone(),
                    name: name.join(" · "),
                    choke: choke_label(key.shotgun.barrels[pick.barrel].choke),
                    key,
                }
            })
            .collect()
    }

    /// Where a load is worked out, if it is yet. One load is worked out a
    /// frame, so a long comparison doesn't stall the app; `budget` says
    /// whether this frame's is still to spend.
    fn solve(&mut self, key: &Key, range_m: f64, budget: &mut bool) -> Option<usize> {
        let index = match self.solved.iter().position(|solved| solved.key == *key) {
            Some(index) => index,
            None if std::mem::take(budget) => {
                self.solved.push(Solved {
                    key: key.clone(),
                    worked: work_out(key),
                    at: None,
                    seen: None,
                    used: true,
                });
                self.solved.len() - 1
            }
            None => return None,
        };
        let solved = &mut self.solved[index];
        solved.used = true;
        if solved.at.as_ref().is_none_or(|(at, _)| *at != range_m) {
            solved.at = Some((range_m, outcome(&solved.key, &solved.worked, range_m)));
        }
        Some(index)
    }

    /// What the load does at the range, if it is worked out yet.
    fn outcome(&mut self, key: &Key, range_m: f64, budget: &mut bool) -> Option<Outcome> {
        let index = self.solve(key, range_m, budget)?;
        self.solved[index]
            .at
            .as_ref()
            .map(|(_, outcome)| outcome.clone())
    }

    /// A load's name: a click on it calculates with the load, when it is
    /// one the gun can shoot as it is.
    fn name(ui: &mut egui::Ui, entry: &Entry, text: RichText, asked: &mut Asked) {
        if entry.pick.choke.is_some() {
            ui.label(text);
            return;
        }
        let name = ui
            .add(egui::Label::new(text).sense(egui::Sense::click()))
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(tr("Shoot with this load"));
        if name.clicked() {
            asked.shoot = Some(entry.pick.clone());
        }
    }

    /// The loads' numbers at the range, a row each; the ✖ takes a load out.
    pub fn numbers(
        &mut self,
        ui: &mut egui::Ui,
        data: &Data,
        picks: &mut Vec<Pick>,
        target: Option<&Target>,
        range_m: f64,
        conditions: &ballistics_shot::Conditions,
    ) -> Asked {
        let prefs = units::prefs(ui.ctx());
        let palette = theme::palette(ui.ctx());
        let entries = Self::entries(picks, data, conditions);
        // The rules know the catalog's species, and copies of them.
        let law = target
            .filter(|target| data.hunting && target.is_game())
            .and_then(|target| {
                let species = target.catalog_id.as_deref().unwrap_or(&target.id);
                Catalog::builtin().target(species)?;
                Some((species.to_owned(), data.country?))
            });
        for solved in &mut self.solved {
            solved.used = false;
        }
        let mut asked = Asked::default();
        let mut budget = true;
        let mut waiting = false;
        let mut remove = None;
        egui::ScrollArea::horizontal()
            .id_salt("compare-shells")
            .show(ui, |ui| {
                egui::Grid::new("compare-shells")
                    .spacing(vec2(20.0, 10.0))
                    .show(ui, |ui| {
                        let heading = |ui: &mut egui::Ui, text: String, hint: &str| {
                            let shown =
                                ui.label(RichText::new(text).small().color(palette.text_muted));
                            if !hint.is_empty() {
                                shown.on_hover_text(hint);
                            }
                        };
                        heading(ui, tr("Load").to_owned(), "");
                        heading(ui, tr("Choke").to_owned(), "");
                        heading(
                            ui,
                            tr("Pattern").to_owned(),
                            tr("The share of the load in the 30-inch circle at 40 yards"),
                        );
                        heading(
                            ui,
                            trf!("Spread, {}", prefs.label(Quantity::ShortLength)),
                            tr("spread, 85 % of the pellets"),
                        );
                        heading(
                            ui,
                            tr("In 75 cm").to_owned(),
                            tr("the share of the load in the Nordic test's circle"),
                        );
                        heading(
                            ui,
                            tr("Per dm² in the middle").to_owned(),
                            tr("pellets on each 10 × 10 cm in the pattern's middle"),
                        );
                        heading(ui, "J".to_owned(), tr("Energy a pellet, or the slug's"));
                        heading(ui, prefs.label(Quantity::Speed).to_owned(), "");
                        if law.is_some() {
                            heading(ui, tr("Allowed").to_owned(), "");
                        }
                        ui.end_row();
                        for entry in &entries {
                            let text = |value: String| RichText::new(value).size(15.0);
                            Self::name(ui, entry, text(entry.name.clone()), &mut asked);
                            ui.label(text(entry.choke.clone()));
                            let dash = || "–".to_owned();
                            match self.outcome(&entry.key, range_m, &mut budget) {
                                None => {
                                    waiting = true;
                                    ui.label(text("…".to_owned()));
                                    for _ in 0..5 {
                                        ui.label("");
                                    }
                                }
                                Some(Outcome::Failed(problem)) => {
                                    ui.colored_label(palette.alarm, problem);
                                    for _ in 0..5 {
                                        ui.label("");
                                    }
                                }
                                Some(Outcome::Shot { row, percent }) => {
                                    ui.label(text(format!("{percent:.0} %")));
                                    match row {
                                        Some(row) => {
                                            ui.label(text(prefs.number(
                                                Quantity::ShortLength,
                                                row.spread_cm,
                                                false,
                                            )));
                                            ui.label(text(format!(
                                                "{:.0} %",
                                                row.in_75_cm_percent
                                            )));
                                            ui.label(text(format!("{:.1}", row.middle_per_dm2)));
                                            ui.label(text(format!("{:.1}", row.pellet_energy_j)));
                                            ui.label(text(prefs.number(
                                                Quantity::Speed,
                                                row.velocity_mps,
                                                false,
                                            )));
                                        }
                                        None => {
                                            ui.label(text(tr("too far").to_owned()));
                                            for _ in 0..4 {
                                                ui.label("");
                                            }
                                        }
                                    }
                                }
                                Some(Outcome::Slug(row)) => {
                                    ui.label(text(tr("slug").to_owned()));
                                    match row {
                                        Some(row) => {
                                            for _ in 0..3 {
                                                ui.label(text(dash()));
                                            }
                                            ui.label(text(format!("{:.0}", row.energy_j)));
                                            ui.label(text(prefs.number(
                                                Quantity::Speed,
                                                row.velocity,
                                                false,
                                            )));
                                        }
                                        None => {
                                            ui.label(text(tr("too far").to_owned()));
                                            for _ in 0..4 {
                                                ui.label("");
                                            }
                                        }
                                    }
                                }
                            }
                            if let Some((species, country)) = &law {
                                match allowed(
                                    &entry.key.shotgun,
                                    &entry.key.shell,
                                    species,
                                    *country,
                                ) {
                                    Some(true) => ui.colored_label(palette.good, tr("yes")),
                                    Some(false) => ui.colored_label(palette.alarm, tr("no")),
                                    None => ui.label(""),
                                };
                            }
                            if ui
                                .small_button("✖")
                                .on_hover_text(tr("Take it out of the comparison"))
                                .clicked()
                            {
                                remove = Some(entry.at);
                            }
                            ui.end_row();
                        }
                    });
                // Room for the scroll bar, when the table is wider than
                // the page: it mustn't lie over the last row.
                ui.add_space(12.0);
            });
        if waiting {
            // The rest are worked out in the frames that follow.
            ui.ctx().request_repaint();
        }
        self.solved.retain(|solved| solved.used);
        if let Some(index) = remove
            && index < picks.len()
        {
            picks.remove(index);
        }
        ui.add_space(6.0);
        ui.small(trf!(
            "Each load at {}, in today's weather. A choke the gun hasn't is shown with its \
             nominal pattern; your own pattern boards count for the choke they were shot with. \
             Click a load to shoot with it.",
            prefs.format(Quantity::Distance, range_m)
        ));
        asked
    }

    /// The same shot drawn for each load on the animal: the same aim, each
    /// load's own pellets, with those on the hit area counted (this shot
    /// and on average) and the spread and a pellet's energy under it.
    #[allow(clippy::too_many_arguments)]
    pub fn patterns(
        &mut self,
        ui: &mut egui::Ui,
        data: &Data,
        picks: &mut Vec<Pick>,
        target: Option<&Target>,
        range_m: f64,
        speed: f64,
        conditions: &ballistics_shot::Conditions,
    ) -> Asked {
        let prefs = units::prefs(ui.ctx());
        let palette = theme::palette(ui.ctx());
        let mut asked = Asked::default();
        let Some(target) = target else {
            ui.weak(tr("Choose a target to see each load's pattern on it."));
            return asked;
        };
        if !(range_m > 0.0 && range_m <= SHOT_TABLE_LIMIT_M) {
            ui.colored_label(
                palette.alarm,
                trf!(
                    "{} is too far for shot: patterns are worked out to {} at most.",
                    prefs.format(Quantity::Distance, range_m),
                    prefs.format(Quantity::Distance, SHOT_TABLE_LIMIT_M)
                ),
            );
            return asked;
        }
        let entries = Self::entries(picks, data, conditions);
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("New shot")).clicked() {
                self.seed = self.seed.wrapping_add(1);
            }
            ui.weak(tr(
                "The same shot for each: the same aim, each load's own pellets. A shot is chance; \
                 the average is over many.",
            ));
        });
        ui.add_space(4.0);
        for solved in &mut self.solved {
            solved.used = false;
        }
        let figure = Figure::new(target, target.vital_diameter_cm);
        let vital_radius = target.vital_diameter_cm / 200.0;
        let [low, high] = figure.bounds;
        let (span_x, span_y) = ((high[0] - low[0]) * 1.15, (high[1] - low[1]) * 1.2);
        // As many beside each other as fit at a size worth looking at.
        let gap = 12.0;
        let room = ui.available_width();
        let columns = ((room + gap) / (250.0 + gap))
            .floor()
            .clamp(1.0, 4.0)
            .min(entries.len().max(1) as f32);
        let width = ((room - gap * (columns - 1.0)) / columns)
            .min(440.0)
            .floor();
        let height = (f64::from(width) * span_y / span_x).clamp(120.0, 300.0) as f32;
        let seed = self.seed;
        let mut budget = true;
        let mut waiting = false;
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(gap, gap);
            for entry in &entries {
                let found = self.solve(&entry.key, range_m, &mut budget);
                ui.allocate_ui_with_layout(
                    vec2(width, height + 84.0),
                    egui::Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing = vec2(6.0, 3.0);
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
                        let painter = ui.painter_at(rect);
                        ui.horizontal(|ui| {
                            if ui
                                .small_button("✖")
                                .on_hover_text(tr("Take it out of the comparison"))
                                .clicked()
                            {
                                remove = Some(entry.at);
                            }
                            let text = RichText::new(&entry.name).strong();
                            Self::name(ui, entry, text, &mut asked);
                        });
                        let Some(found) = found else {
                            waiting = true;
                            painter.rect_filled(rect, 6.0, palette.chrome);
                            ui.weak("…");
                            return;
                        };
                        let solved = &mut self.solved[found];
                        let (Worked::Shot(table), Some((_, Outcome::Shot { row, .. }))) =
                            (&solved.worked, &solved.at)
                        else {
                            painter.rect_filled(rect, 6.0, palette.chrome);
                            match &solved.worked {
                                Worked::Failed(problem) => {
                                    ui.colored_label(palette.alarm, problem);
                                }
                                _ => {
                                    ui.weak(tr("A slug: one hole, no pattern."));
                                }
                            }
                            return;
                        };
                        let shooting = Shooting {
                            target,
                            species: None,
                            swarm: &table.swarm,
                            // A load is worked out once for its key.
                            generation: 0,
                            percent: table.pattern.percent,
                            pellets: table.pellets,
                            range_m,
                            speed,
                            seed,
                        };
                        let key = shooting.key();
                        if solved.seen.as_ref().is_none_or(|(known, _)| *known != key) {
                            solved.seen = Some((key, see(&figure, &shooting)));
                        }
                        let Some((_, seen)) = solved.seen.as_ref() else {
                            return;
                        };
                        paint_pattern(&painter, rect, &figure, vital_radius, seen, None);
                        ui.weak(&entry.choke);
                        ui.label(trf!(
                            "{} pellets on the hit area · on average {:.1}",
                            seen.hits,
                            seen.average
                        ));
                        if let Some(row) = row {
                            ui.weak(trf!(
                                "{} spread · {:.1} J a pellet",
                                prefs.format(Quantity::ShortLength, row.spread_cm),
                                row.pellet_energy_j
                            ));
                        }
                    },
                );
            }
        });
        if waiting {
            ui.ctx().request_repaint();
        }
        self.solved.retain(|solved| solved.used);
        if let Some(index) = remove
            && index < picks.len()
        {
            picks.remove(index);
        }
        ui.add_space(4.0);
        ui.small(tr(
            "The app shows what a pattern does; it doesn't judge how many pellets an animal \
             needs. Click a load to shoot with it.",
        ));
        asked
    }

    /// "Add: [gun] [barrel] [choke] [shell] [Add]": another load for the
    /// comparison, from any shotgun. `near` is the gun to start from.
    pub fn add_row(
        &mut self,
        ui: &mut egui::Ui,
        data: &Data,
        picks: &mut Vec<Pick>,
        near: Option<&str>,
    ) {
        let Some(first) = data.shotguns.first() else {
            return;
        };
        let start = near
            .and_then(|id| data.shotguns.iter().find(|gun| gun.id == id))
            .unwrap_or(first);
        let draft = self.draft.get_or_insert_with(|| Pick {
            shotgun_id: start.id.clone(),
            barrel: 0,
            choke: None,
            shell_id: String::new(),
        });
        // A gun that is gone: back to one that is there.
        let gun = match data.shotguns.iter().find(|gun| gun.id == draft.shotgun_id) {
            Some(gun) => gun,
            None => {
                draft.shotgun_id = start.id.clone();
                start
            }
        };
        draft.barrel = draft.barrel.min(gun.barrels.len().saturating_sub(1));
        let fits: Vec<&Shell> = data
            .shells
            .iter()
            .filter(|other| gun.takes(other))
            .collect();
        if !fits.iter().any(|other| other.id == draft.shell_id)
            && let Some(first) = fits.first()
        {
            draft.shell_id = first.id.clone();
        }
        let barrels = barrel_names(gun);
        ui.horizontal_wrapped(|ui| {
            ui.label(tr("Add:"));
            if data.shotguns.len() > 1 {
                egui::ComboBox::from_id_salt("compare-shotgun")
                    .selected_text(&gun.name)
                    .show_ui(ui, |ui| {
                        for other in &data.shotguns {
                            ui.selectable_value(
                                &mut draft.shotgun_id,
                                other.id.clone(),
                                &other.name,
                            );
                        }
                    });
            }
            if barrels.len() > 1 {
                egui::ComboBox::from_id_salt("compare-barrel")
                    .selected_text(&barrels[draft.barrel])
                    .show_ui(ui, |ui| {
                        for (index, name) in barrels.iter().enumerate() {
                            ui.selectable_value(&mut draft.barrel, index, name);
                        }
                    });
            }
            let fitted = gun
                .barrels
                .get(draft.barrel)
                .map(|barrel| choke_label(barrel.choke))
                .unwrap_or_default();
            let as_fitted = trf!("Its choke ({})", fitted);
            egui::ComboBox::from_id_salt("compare-choke")
                .selected_text(match draft.choke {
                    Some(name) => i18n::tr_data(name.label()).to_owned(),
                    None => as_fitted.clone(),
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut draft.choke, None, as_fitted);
                    for name in ChokeName::ALL {
                        ui.selectable_value(
                            &mut draft.choke,
                            Some(name),
                            i18n::tr_data(name.label()),
                        );
                    }
                });
            let chosen = fits
                .iter()
                .find(|other| other.id == draft.shell_id)
                .map_or_else(|| tr("No shell").to_owned(), |other| other.display_name());
            egui::ComboBox::from_id_salt("compare-shell")
                .selected_text(chosen)
                .width(220.0)
                .show_ui(ui, |ui| {
                    for other in &fits {
                        ui.selectable_value(
                            &mut draft.shell_id,
                            other.id.clone(),
                            other.display_name(),
                        );
                    }
                });
            let shown = fits.is_empty() || picks.contains(draft);
            if ui
                .add_enabled(!shown, egui::Button::new(tr("Add to the comparison")))
                .on_disabled_hover_text(tr("It is in the comparison already"))
                .clicked()
            {
                picks.push(draft.clone());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use ballistics_store::Store;

    use super::*;

    fn demo() -> Data {
        let mut store = Store::open_in_memory().unwrap();
        store.load_demo().unwrap();
        Data {
            shotguns: store.shotguns().unwrap(),
            shells: store.shells().unwrap(),
            shotgun_loads: store.shotgun_loads().unwrap(),
            targets: store.targets().unwrap(),
            hunting: true,
            ..Default::default()
        }
    }

    #[test]
    fn a_guns_shells_are_compared_and_a_tighter_choke_can_be_tried() {
        let data = demo();
        let shotgun = &data.shotguns[0];
        let shell = data
            .shells
            .iter()
            .find(|shell| shotgun.takes(shell) && !shell.is_slug())
            .unwrap();
        let conditions = ballistics_shot::Conditions::default();
        let mut comparison = Comparison::default();

        // Where a comparison of a gun starts: every shell it takes.
        let mut picks = picks_for(&data, shotgun, 0);
        let fits = data
            .shells
            .iter()
            .filter(|other| shotgun.takes(other))
            .count();
        assert!(fits >= 2, "the demo gun has shells to compare");
        assert_eq!(picks.len(), fits);
        // The same shell through an open and a tight choke.
        for name in [ChokeName::Cylinder, ChokeName::Full] {
            picks.push(Pick {
                shotgun_id: shotgun.id.clone(),
                barrel: 0,
                choke: Some(name),
                shell_id: shell.id.clone(),
            });
        }
        let entries = Comparison::entries(&picks, &data, &conditions);
        assert_eq!(entries.len(), fits + 2);
        assert!(picks.iter().all(|pick| stands(pick, &data)));
        let spread = |comparison: &mut Comparison, entry: &Entry| {
            let mut budget = true;
            match comparison.outcome(&entry.key, 30.0, &mut budget) {
                Some(Outcome::Shot { row: Some(row), .. }) => row.spread_cm,
                _ => panic!("{} has a pattern at 30 m", entry.name),
            }
        };
        let open = spread(&mut comparison, &entries[fits]);
        let tight = spread(&mut comparison, &entries[fits + 1]);
        assert!(tight < open, "full {tight} cm, cylinder {open} cm");
        assert_eq!(comparison.solved.len(), 2, "worked out once each");

        // One load a frame: with the frame's turn spent, the next waits.
        let mut spent = false;
        assert!(
            comparison
                .outcome(&entries[0].key, 30.0, &mut spent)
                .is_none()
        );
        // Another range reads the same swarm again.
        let mut budget = true;
        assert!(
            comparison
                .outcome(&entries[fits].key, 22.0, &mut budget)
                .is_some()
        );
        assert!(budget, "nothing new was worked out");
        assert_eq!(comparison.solved.len(), 2);

        // The tight choke puts more of the same load on a hare's hit area,
        // on average: what the pictures of the patterns count.
        let hare = Catalog::builtin().target("brown-hare").expect("a hare");
        let figure = Figure::new(hare, hare.vital_diameter_cm);
        let average = |entry: &Entry| {
            let solved = comparison
                .solved
                .iter()
                .find(|solved| solved.key == entry.key)
                .unwrap();
            let Worked::Shot(table) = &solved.worked else {
                panic!("a shot shell");
            };
            let seen = see(
                &figure,
                &Shooting {
                    target: hare,
                    species: None,
                    swarm: &table.swarm,
                    generation: 0,
                    percent: table.pattern.percent,
                    pellets: table.pellets,
                    range_m: 30.0,
                    speed: 0.0,
                    seed: 1,
                },
            );
            assert_eq!(seen.places.len(), seen.on_zone.len());
            assert_eq!(seen.hits, seen.on_zone.iter().filter(|&&on| on).count());
            seen.average
        };
        let (open, tight) = (average(&entries[fits]), average(&entries[fits + 1]));
        assert!(
            tight > open,
            "full {tight}, cylinder {open} pellets on a hare"
        );

        // A shell that is gone is left out, and kept: deleting it can
        // be undone.
        let mut fewer = demo();
        fewer.shells.retain(|other| other.id != shell.id);
        let entries = Comparison::entries(&picks, &fewer, &conditions);
        assert!(entries.iter().all(|entry| entry.pick.shell_id != shell.id));
        assert!(!entries.is_empty() && entries.len() < picks.len());
        assert!(entries.iter().all(|entry| picks[entry.at] == entry.pick));
        assert!(picks.iter().any(|pick| !stands(pick, &fewer)));
    }
}
