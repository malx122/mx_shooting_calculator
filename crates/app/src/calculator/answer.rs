//! The answer: where to hold. It is the biggest thing on the page; what
//! explains it is smaller, and one fold away.

use ballistics_core::analysis::{self, OptimalZero, PointBlank};
use ballistics_core::{RangeRow, Solution};
use ballistics_shot::{from_radians, unit_label};
use eframe::egui::{self, RichText};

use super::{ResultsView, ViewRequests, clicks_text, percent, point_blank_short};
use crate::app::Page;
use crate::i18n::{tr, trf};
use crate::mobile;
use crate::theme;
use crate::units::{self, Quantity};
use crate::widgets::{Stat, answer_card, answer_digits, big_number};

impl ResultsView<'_> {
    /// The card with the hold, the numbers that go with it and, with
    /// `folds`, what explains them folded under. Returns a zero the hunter
    /// asked for from the details (a height at the reference range,
    /// metres).
    pub(super) fn answer(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        optimal: Option<&OptimalZero>,
        ethical: Option<f64>,
        point_blank: Option<PointBlank>,
        folds: bool,
    ) -> Option<f64> {
        let palette = theme::palette(ui.ctx());
        let narrow = mobile::is_narrow(ui.ctx());
        let mut use_zero = None;
        answer_card(ui, |ui| {
            ui.label(RichText::new(self.title(ui)).color(palette.text_muted));
            let Some(row) = solution.at(self.inputs.target_range_m) else {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    tr("The bullet does not reach this range."),
                );
                return;
            };
            self.holds(ui, &row, answer_digits(ui));
            if ethical.is_some_and(|limit| row.range > limit) {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    tr(
                        "⚠ Beyond your ethical range: the bullet is too slow or has too \
                             little energy here.",
                    ),
                );
            }
            ui.add_space(6.0);
            self.stats(ui, solution, &row, ethical, point_blank);
            if folds && !narrow {
                ui.add_space(4.0);
                egui::CollapsingHeader::new(tr("How it lands"))
                    .id_salt("answer-lands")
                    .show(ui, |ui| self.landing(ui, &row));
                egui::CollapsingHeader::new(tr("Zero and stability"))
                    .id_salt("limit-details")
                    .show(ui, |ui| {
                        use_zero = self.zero_details(ui, solution, optimal);
                    });
            }
        });
        use_zero
    }

    /// The hold alone, for a phone: up or down and left or right, with the
    /// lead for a moving animal and a warning past the ethical range. What
    /// the shot is stands on the tiles above it; the limits, the hit chance
    /// and what the bullet has left are in the folds below.
    pub(super) fn hold_card(&self, ui: &mut egui::Ui, solution: &Solution, ethical: Option<f64>) {
        answer_card(ui, |ui| {
            let Some(row) = solution.at(self.inputs.target_range_m) else {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    tr("The bullet does not reach this range."),
                );
                return;
            };
            self.holds(ui, &row, answer_digits(ui));
            if self.inputs.target_speed > 0.0 {
                let u = units::prefs(ui.ctx());
                let unit = self.unit();
                let lead = analysis::moving_target_lead(&row, self.inputs.target_speed);
                ui.label(trf!(
                    "Lead {} ({:.2} {})",
                    u.format(Quantity::ShortLength, lead.distance * 100.0),
                    from_radians(unit, lead.angle),
                    unit_label(unit)
                ));
            }
            if ethical.is_some_and(|limit| row.range > limit) {
                ui.colored_label(
                    ui.visuals().error_fg_color,
                    tr("⚠ Beyond your ethical range"),
                );
            }
        });
    }

    /// The two holds side by side: up or down, and left or right.
    fn holds(&self, ui: &mut egui::Ui, row: &RangeRow, size: f32) {
        let unit = self.unit();
        let elevation = from_radians(unit, row.elevation_correction);
        let windage = from_radians(unit, row.windage_correction);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = egui::vec2(size * 0.9, 2.0);
            big_number(
                ui,
                size,
                if elevation >= 0.0 { "↑" } else { "↓" },
                &format!("{:.2}", elevation.abs()),
                unit_label(unit),
                &format!(
                    "{} {}",
                    clicks_text(self.clicks(elevation).abs()),
                    if elevation >= 0.0 {
                        tr("up")
                    } else {
                        tr("down")
                    }
                ),
            );
            big_number(
                ui,
                size,
                if windage >= 0.0 { "→" } else { "←" },
                &format!("{:.2}", windage.abs()),
                unit_label(unit),
                &format!(
                    "{} {}",
                    clicks_text(self.clicks(windage).abs()),
                    if windage >= 0.0 {
                        tr("right")
                    } else {
                        tr("left")
                    }
                ),
            );
        });
    }

    /// The numbers under the hold: how far the shot is ethical, the hit
    /// chance, how far a dead-on hold reaches, and what the bullet has
    /// left at the target.
    fn stats(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        row: &RangeRow,
        ethical: Option<f64>,
        point_blank: Option<PointBlank>,
    ) {
        let u = units::prefs(ui.ctx());
        let mut stats = Vec::new();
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
            stats.push(
                Stat::new(tr("Ethical max"), value)
                    .note(note)
                    .alarm(ethical.is_some_and(|limit| row.range > limit)),
            );
        }
        if let Some(hits) = self.hits {
            stats.push(
                Stat::new(tr("Hit chance"), percent(hits.chance))
                    .note(trf!("in the {}, holding as told", self.zone_word())),
            );
        }
        if self.aim.vital_diameter_cm.is_some() {
            stats.push(
                Stat::new(
                    tr("Dead-on hold"),
                    point_blank_short(&u, point_blank, self.aim),
                )
                .note(tr("with your zero")),
            );
        }
        if self.inputs.target_speed > 0.0 {
            let unit = self.unit();
            let lead = analysis::moving_target_lead(row, self.inputs.target_speed);
            stats.push(
                Stat::new(
                    tr("Lead"),
                    format!(
                        "{} · {:.2} {}",
                        u.format(Quantity::ShortLength, lead.distance * 100.0),
                        from_radians(unit, lead.angle),
                        unit_label(unit)
                    ),
                )
                .note(tr("ahead of the vital zone, for a crossing animal")),
            );
        }
        stats.push(
            Stat::new(
                tr("At the target"),
                format!(
                    "{} · {} · {:.2} s",
                    u.format(Quantity::Speed, row.velocity),
                    u.format(Quantity::Energy, row.energy_j),
                    row.time
                ),
            )
            .note(tr("speed, energy and time of flight")),
        );
        crate::widgets::stats(ui, stats);
    }

    /// Where a dead-on hold would land, and what the wind does: the lines
    /// that explain the hold.
    pub(super) fn landing(&self, ui: &mut egui::Ui, row: &RangeRow) {
        let u = units::prefs(ui.ctx());
        ui.label(trf!(
            "Dead-on hold hits {} {}, {} {}.",
            u.format(Quantity::ShortLength, row.drop.abs() * 100.0),
            if row.drop >= 0.0 {
                tr("high")
            } else {
                tr("low")
            },
            u.format(Quantity::ShortLength, row.windage.abs() * 100.0),
            if row.windage >= 0.0 {
                tr("right")
            } else {
                tr("left")
            },
        ));
        if let Some(figure) = self
            .aim
            .figure
            .as_ref()
            .filter(|figure| !figure.zones.is_empty())
        {
            // The figure's x runs towards the head, to the right in the view.
            let hit = figure.hit([row.windage, row.drop]);
            let ring = hit
                .score
                .map_or(String::new(), |score| trf!(", ring {}", score));
            match hit.zone {
                Some(zone) => ui.label(trf!(
                    "A dead-on hold lands in the {zone}{ring}.",
                    zone = crate::i18n::tr_data(&zone),
                    ring = ring
                )),
                None => ui.colored_label(
                    ui.visuals().warn_fg_color,
                    trf!("A dead-on hold misses the hit area{}.", ring),
                ),
            };
        }
        self.bracket_line(ui);
    }

    /// Under the answer: log the shot, and the ways to its cards and log.
    pub(super) fn answer_actions(
        &self,
        ui: &mut egui::Ui,
        solution: &Solution,
        requested: &mut ViewRequests,
    ) {
        ui.horizontal_wrapped(|ui| {
            if !self.example
                && let Some(row) = solution.at(self.inputs.target_range_m)
            {
                self.log_button(ui, &row, requested);
            }
            if !self.example
                && ui
                    .button(Page::Cards.name())
                    .on_hover_text(tr("A range card for this rifle, load and target, to print"))
                    .clicked()
            {
                requested.goto = Some(Page::Cards);
            }
            if ui
                .button(Page::ShotLog.name())
                .on_hover_text(tr("The shots you logged from Calculate"))
                .clicked()
            {
                requested.goto = Some(Page::ShotLog);
            }
            if !self.example
                && ui
                    .button(tr("Compare loads"))
                    .on_hover_text(tr(
                        "This rifle's bullets side by side, with any other rifle's: their curves, \
                         and what to dial range by range",
                    ))
                    .clicked()
            {
                requested.compare = true;
            }
        });
    }
}
