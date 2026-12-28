//! Field mode: Calculate for the stand and the range. The hold fills the
//! top in huge digits; the range and the wind sit under the thumb, on a
//! ruler and a clock; a swipe changes rifle. In the Night look steppers
//! replace the ruler and the clock, so nothing needs a careful drag. On a
//! wide window the range table stands beside it, as a range card.

use ballistics_core::Solution;
use ballistics_shot::{from_radians, unit_label};
use ballistics_store::{ClickUnit, Rifle};
use eframe::egui::{self, RichText, Sense, vec2};

use super::phone::{self, Picker};
use super::{CalculatorPage, ResultsView, Shot, clicks_text, percent, results_view};
use crate::app::{Action, Data};
use crate::i18n::{tr, trf};
use crate::mobile::{self, TOUCH};
use crate::theme;
use crate::units::{self, Quantity};

/// The elevation's digits, and the windage's, in points.
const ELEVATION: f32 = 72.0;
const WINDAGE: f32 = 46.0;
/// How far a swipe must go to change rifle, in points.
const SWIPE: f32 = 60.0;
/// The widest the controls get; beside them a wide window shows the card.
const COLUMN: f32 = 440.0;

/// What the field view shows of a solved shot, taken out of the solution
/// so the controls under it can change the inputs.
struct Answer {
    title: String,
    unit: ClickUnit,
    /// The holds in the rifle's click unit, and in clicks.
    elevation: f64,
    windage: f64,
    elevation_clicks: i64,
    windage_clicks: i64,
    /// Energy and time of flight at the target, as text.
    at_target: String,
    hit_chance: Option<f64>,
    beyond_ethical: bool,
    /// What the law says that the hunter should know now: a closed season,
    /// the light ending.
    notices: Vec<(String, bool)>,
    /// The range card: range (m), elevation and windage in the click unit.
    card: Vec<[f64; 3]>,
}

impl ResultsView<'_> {
    fn field_answer(&self, ui: &egui::Ui, solution: &Solution) -> Option<Answer> {
        let row = solution.at(self.inputs.target_range_m)?;
        let unit = self.unit();
        let u = units::prefs(ui.ctx());
        let elevation = from_radians(unit, row.elevation_correction);
        let windage = from_radians(unit, row.windage_correction);
        let (ethical, _) = self.limits_of(solution);
        let notices = self
            .statuses()
            .map(|statuses| {
                statuses
                    .pills
                    .iter()
                    .filter(|pill| {
                        !pill.needs_position
                            && (pill.what == "light"
                                || matches!(
                                    pill.tone,
                                    crate::hunting::Tone::Closed | crate::hunting::Tone::Warn
                                ))
                    })
                    .map(|pill| {
                        (
                            pill.text.clone(),
                            matches!(pill.tone, crate::hunting::Tone::Closed),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let card = self
            .table
            .ranges()
            .filter_map(|range| solution.at(range))
            .map(|row| {
                [
                    row.range,
                    from_radians(unit, row.elevation_correction),
                    from_radians(unit, row.windage_correction),
                ]
            })
            .collect();
        Some(Answer {
            title: self.title(ui),
            unit,
            elevation,
            windage,
            elevation_clicks: self.clicks(elevation),
            windage_clicks: self.clicks(windage),
            at_target: format!(
                "{} · {:.2} s",
                u.format(Quantity::Energy, row.energy_j),
                row.time
            ),
            hit_chance: self.hits.map(|hits| hits.chance),
            beyond_ethical: ethical.is_some_and(|limit| row.range > limit),
            notices,
            card,
        })
    }
}

impl CalculatorPage {
    /// The field view, in place of the page.
    pub(super) fn show_field(
        &mut self,
        ui: &mut egui::Ui,
        data: &Data,
        shot: &Shot,
        actions: &mut Vec<Action>,
    ) {
        let context = ui.ctx().clone();
        let solved = self.solve(&context, shot);
        // The hold, or why there is none.
        let answer: Result<Answer, String> = match &self.cache {
            Some((_, computed)) => results_view(&self.inputs, shot, solved, computed, data.example)
                .and_then(|(view, solution, _)| {
                    view.field_answer(ui, solution)
                        .ok_or_else(|| tr("The bullet does not reach this range.").to_owned())
                }),
            None => Err(String::new()),
        };
        let before = self.inputs.clone();
        let night = theme::is_night(&context);
        let mut leave = false;
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .id_salt("field")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let wide = ui.available_width() > COLUMN + 320.0;
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width().min(COLUMN));
                            leave = self.field_top(ui, data, shot.rifle);
                            self.field_hold(ui, data, answer.as_ref().map_err(String::as_str));
                            ui.add_space(4.0);
                            self.field_range(ui, shot.rifle, night);
                            ui.add_space(4.0);
                            self.field_wind(ui, night);
                        });
                        if wide && let Ok(answer) = &answer {
                            ui.add_space(28.0);
                            ui.vertical(|ui| self.field_card(ui, shot.rifle, answer));
                        }
                    });
                });
        });
        if !self.covered
            && self.picker.is_none()
            && context.input(|input| input.key_pressed(egui::Key::Escape))
        {
            leave = true;
        }
        if leave {
            self.field = false;
            // The range just used is offered next time.
            let range = (self.inputs.target_range_m * 10.0).round() / 10.0;
            let recent = &mut self.inputs.recent_ranges;
            recent.retain(|other| (other - range).abs() > 0.5);
            recent.insert(0, range);
            recent.truncate(3);
        }
        if self.inputs != before {
            // The hold above was drawn for the inputs as they were.
            context.request_repaint();
        }
        self.picker_sheet(&context, data, Some(shot.rifle));
        let _ = actions;
    }

    /// The bar on top: back to the page, the rifle (tap for the next), and
    /// the target. Returns true when the hunter leaves field mode.
    fn field_top(&mut self, ui: &mut egui::Ui, data: &Data, rifle: &Rifle) -> bool {
        let palette = theme::palette(ui.ctx());
        let mut leave = false;
        ui.horizontal(|ui| {
            leave = mobile::back_button(ui, tr("Calculate"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let target = self
                    .inputs
                    .target_id
                    .as_ref()
                    .and_then(|id| data.target(id))
                    .map_or(tr("No target").to_owned(), |target| {
                        crate::i18n::target_name(&target).to_owned()
                    });
                if ui
                    .add(
                        egui::Button::new(format!("{target} ▾")).min_size(vec2(TOUCH, TOUCH - 8.0)),
                    )
                    .clicked()
                {
                    self.picker = Some(Picker::Target);
                }
            });
        });
        // The rifle, with a dot each: tap for the next, or swipe the hold.
        let rifles = data.rifles.len();
        let row = ui
            .horizontal(|ui| {
                ui.label(RichText::new(&rifle.name).size(18.0).strong());
                if rifles > 1 {
                    let position = data
                        .rifles
                        .iter()
                        .position(|other| other.id == rifle.id)
                        .unwrap_or(0);
                    let (dots, _) = ui.allocate_exact_size(
                        vec2(12.0 * rifles.min(8) as f32, 18.0),
                        Sense::hover(),
                    );
                    for index in 0..rifles.min(8) {
                        ui.painter().circle_filled(
                            dots.left_center() + vec2(6.0 + 12.0 * index as f32, 0.0),
                            3.0,
                            if index == position {
                                palette.accent
                            } else {
                                palette.line
                            },
                        );
                    }
                }
            })
            .response
            .interact(Sense::click());
        if rifles > 1 && row.on_hover_text(tr("Tap for the next rifle")).clicked() {
            self.next_rifle(data, 1);
        }
        leave
    }

    /// The hold in huge digits; a swipe across it changes rifle.
    fn field_hold(&mut self, ui: &mut egui::Ui, data: &Data, answer: Result<&Answer, &str>) {
        let palette = theme::palette(ui.ctx());
        let shown = egui::Frame::new()
            .fill(palette.raised)
            .stroke(palette.edge)
            .corner_radius(16)
            .inner_margin(egui::Margin::symmetric(18, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let answer = match answer {
                    Ok(answer) => answer,
                    Err(problem) => {
                        ui.heading(tr("No solution"));
                        ui.colored_label(ui.visuals().error_fg_color, problem);
                        return;
                    }
                };
                ui.label(RichText::new(&answer.title).color(palette.text_muted));
                field_number(
                    ui,
                    ELEVATION,
                    if answer.elevation >= 0.0 {
                        "↑"
                    } else {
                        "↓"
                    },
                    answer.elevation.abs(),
                    &format!(
                        "{} {} · {}",
                        unit_label(answer.unit),
                        if answer.elevation >= 0.0 {
                            tr("up")
                        } else {
                            tr("down")
                        },
                        clicks_text(answer.elevation_clicks.abs())
                    ),
                );
                field_number(
                    ui,
                    WINDAGE,
                    if answer.windage >= 0.0 { "→" } else { "←" },
                    answer.windage.abs(),
                    &format!(
                        "{} {} · {}",
                        unit_label(answer.unit),
                        if answer.windage >= 0.0 {
                            tr("right")
                        } else {
                            tr("left")
                        },
                        clicks_text(answer.windage_clicks.abs())
                    ),
                );
                ui.add_space(4.0);
                if answer.beyond_ethical {
                    ui.colored_label(palette.alarm, tr("⚠ Beyond your ethical range"));
                }
                let mut facts = answer.at_target.clone();
                if let Some(chance) = answer.hit_chance {
                    facts.push_str(&trf!(" · hit chance {}", percent(chance)));
                }
                ui.label(RichText::new(facts).color(palette.text_muted));
                for (notice, closed) in &answer.notices {
                    ui.colored_label(
                        if *closed {
                            palette.alarm
                        } else {
                            palette.warning
                        },
                        notice,
                    );
                }
            })
            .response
            .interact(Sense::drag());
        // How far the finger has gone sideways since it came down.
        let id = shown.id.with("swipe");
        if shown.drag_started() {
            // A swipe that never ended (the view closed under it) is over.
            ui.data_mut(|data| data.remove_temp::<f32>(id));
        }
        if shown.dragged() {
            // Read before the memory is written: both lock the context.
            let moved = shown.drag_delta().x;
            let so_far: f32 = ui.data(|data| data.get_temp(id)).unwrap_or(0.0);
            ui.data_mut(|data| data.insert_temp(id, so_far + moved));
        }
        if shown.drag_stopped() {
            let swiped: f32 = ui.data_mut(|data| data.remove_temp(id)).unwrap_or(0.0);
            if swiped.abs() > SWIPE {
                self.next_rifle(data, if swiped < 0.0 { 1 } else { -1 });
            }
        }
    }

    /// The rifle after this one (or before it), in the list's order.
    fn next_rifle(&mut self, data: &Data, step: isize) {
        let count = data.rifles.len() as isize;
        if count < 2 {
            return;
        }
        let position = data
            .rifles
            .iter()
            .position(|rifle| Some(&rifle.id) == self.inputs.rifle_id.as_ref())
            .unwrap_or(0) as isize;
        let next = &data.rifles[(position + step).rem_euclid(count) as usize];
        self.inputs.rifle_id = Some(next.id.clone());
        self.inputs.bullet_id = None;
        self.inputs.barrel = 0;
    }

    /// The range: steppers either side of it, the ranges used lately, and
    /// the ruler to drag.
    fn field_range(&mut self, ui: &mut egui::Ui, rifle: &Rifle, night: bool) {
        let u = units::prefs(ui.ctx());
        let unit = u.unit(Quantity::Distance);
        let value = u.format(Quantity::Distance, self.inputs.target_range_m);
        if let Some(pressed) = stepper(ui, tr("Range"), &value, ["−25", "−5", "+5", "+25"]) {
            let by = [-25.0, -5.0, 5.0, 25.0][pressed];
            let shown = ((unit.show(self.inputs.target_range_m) + by) / 5.0).round() * 5.0;
            self.inputs.target_range_m = unit.base(shown.clamp(5.0, unit.show(super::MAX_RANGE_M)));
        }
        // The ranges of the rifle's table that come round often, and the
        // ones used lately.
        let table = rifle.table;
        let every = if table.end_m - table.start_m > 300.0 {
            100.0
        } else {
            50.0
        };
        let mut presets: Vec<f64> = self.inputs.recent_ranges.clone();
        let mut preset = (table.start_m / every).ceil().max(1.0) * every;
        while preset <= table.end_m + 0.5 && presets.len() < 6 {
            if !presets.iter().any(|other| (other - preset).abs() < 0.5) {
                presets.push(preset);
            }
            preset += every;
        }
        presets.sort_by(f64::total_cmp);
        let width = (ui.available_width() - 8.0 * (presets.len().max(1) - 1) as f32)
            / presets.len().max(1) as f32;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            for preset in presets {
                let selected = (preset - self.inputs.target_range_m).abs() < 0.5;
                let label = format!("{:.0}", unit.show(preset));
                if ui
                    .add_sized(
                        vec2(width, TOUCH),
                        egui::Button::new(label).selected(selected),
                    )
                    .clicked()
                {
                    self.inputs.target_range_m = preset;
                }
            }
        });
        if !night {
            phone::ruler(ui, &mut self.inputs.target_range_m, unit);
        }
    }

    /// The wind: its speed on steppers, and where it comes from on a clock
    /// to tap (steppers in the Night look).
    fn field_wind(&mut self, ui: &mut egui::Ui, night: bool) {
        let u = units::prefs(ui.ctx());
        let unit = u.unit(Quantity::WindSpeed);
        let value = u.format(Quantity::WindSpeed, self.inputs.wind_speed);
        if let Some(pressed) = stepper(ui, tr("Wind"), &value, ["−1", "−½", "+½", "+1"]) {
            let shown = unit.show(self.inputs.wind_speed) + [-1.0, -0.5, 0.5, 1.0][pressed];
            self.inputs.wind_speed = unit.base(shown.max(0.0));
        }
        let from = trf!(
            "From {} · {}",
            phone::clock_text(self.inputs.wind_clock),
            super::wind_description(self.inputs.wind_clock)
        );
        if night {
            let clock = phone::clock_text(self.inputs.wind_clock);
            if let Some(pressed) = stepper(ui, tr("From"), &clock, ["−1", "−½", "+½", "+1"]) {
                let clock = self.inputs.wind_clock + [-1.0, -0.5, 0.5, 1.0][pressed];
                let clock = clock.rem_euclid(12.0);
                self.inputs.wind_clock = if clock < 0.25 { 12.0 } else { clock };
            }
            ui.vertical_centered(|ui| {
                ui.weak(super::wind_description(self.inputs.wind_clock));
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.allocate_ui(vec2(150.0, 150.0), |ui| {
                phone::wind_clock(ui, &mut self.inputs.wind_clock);
            });
            ui.vertical(|ui| {
                ui.add_space(40.0);
                ui.label(RichText::new(from).strong());
                ui.weak(tr(
                    "Tap where the wind comes from. 12 is towards the target.",
                ));
            });
        });
    }

    /// The range card beside the controls on a wide window: the hold at
    /// each of the rifle's table ranges, the one shot at marked.
    fn field_card(&mut self, ui: &mut egui::Ui, rifle: &Rifle, answer: &Answer) {
        let palette = theme::palette(ui.ctx());
        let u = units::prefs(ui.ctx());
        ui.label(
            RichText::new(trf!("Range card · {}", rifle.name))
                .size(18.0)
                .strong(),
        );
        ui.add_space(6.0);
        let unit = unit_label(answer.unit);
        let range_unit = u.unit(Quantity::Distance);
        egui::Grid::new("field-card")
            .num_columns(3)
            .spacing(vec2(28.0, 6.0))
            .show(ui, |ui| {
                for heading in [
                    range_unit.label.to_owned(),
                    trf!("{} up", unit),
                    trf!("{} wind", unit),
                ] {
                    ui.label(RichText::new(heading).small().color(palette.text_muted));
                }
                ui.end_row();
                for [range, elevation, windage] in &answer.card {
                    let here = (range - self.inputs.target_range_m).abs() < 0.5;
                    let text = |value: String| {
                        let text = RichText::new(value).size(20.0);
                        if here {
                            text.color(palette.accent).strong()
                        } else {
                            text
                        }
                    };
                    let shown = ui.add(
                        egui::Label::new(text(format!("{:.0}", range_unit.show(*range))))
                            .sense(Sense::click()),
                    );
                    ui.label(text(format!("{elevation:+.2}")));
                    ui.label(text(format!("{windage:+.2}")));
                    ui.end_row();
                    if shown
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        self.inputs.target_range_m = *range;
                    }
                }
            });
        ui.add_space(8.0);
        ui.weak(tr("Up and right positive. Click a range to shoot at it."));
    }
}

/// One hold in field mode: an arrow and the number, with its unit, way and
/// clicks under it.
fn field_number(ui: &mut egui::Ui, size: f32, arrow: &str, value: f64, below: &str) {
    let palette = theme::palette(ui.ctx());
    let format = |points: f32, colour: egui::Color32| egui::TextFormat {
        font_id: egui::FontId::proportional(points),
        color: colour,
        valign: egui::Align::BOTTOM,
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    job.append(arrow, 0.0, format(size * 0.6, palette.accent));
    job.append(
        &format!("{value:.2}"),
        size * 0.14,
        format(size, palette.text),
    );
    ui.spacing_mut().item_spacing.y = 0.0;
    ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
    ui.label(RichText::new(below).size(15.0).color(palette.text_muted));
    ui.add_space(2.0);
}

/// "Range  [−25] [−5]  180 m  [+5] [+25]": a value with two steps down on
/// its left and two up on its right, each big enough for a gloved thumb.
/// Returns which of the four was pressed.
fn stepper(ui: &mut egui::Ui, label: &str, value: &str, steps: [&str; 4]) -> Option<usize> {
    let palette = theme::palette(ui.ctx());
    let mut pressed = None;
    let side = vec2(50.0, TOUCH + 4.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        for (index, step) in steps.iter().enumerate().take(2) {
            if ui
                .add_sized(side, egui::Button::new(RichText::new(*step).size(16.0)))
                .clicked()
            {
                pressed = Some(index);
            }
        }
        let middle = (ui.available_width() - 2.0 * (side.x + 6.0)).max(60.0);
        let (rect, _) = ui.allocate_exact_size(vec2(middle, side.y), Sense::hover());
        ui.painter().text(
            rect.center_top() + vec2(0.0, 2.0),
            egui::Align2::CENTER_TOP,
            label,
            egui::FontId::proportional(11.5),
            palette.text_muted,
        );
        let size = if value.chars().count() > 12 {
            15.0
        } else {
            22.0
        };
        ui.painter().text(
            rect.center_bottom() - vec2(0.0, 2.0),
            egui::Align2::CENTER_BOTTOM,
            value,
            egui::FontId::proportional(size),
            palette.text,
        );
        for (index, step) in steps.iter().enumerate().skip(2) {
            if ui
                .add_sized(side, egui::Button::new(RichText::new(*step).size(16.0)))
                .clicked()
            {
                pressed = Some(index);
            }
        }
    });
    pressed
}
