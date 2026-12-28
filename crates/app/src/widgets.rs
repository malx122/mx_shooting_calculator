//! Small input helpers shared by the pages.

use std::ops::RangeInclusive;

use ballistics_store::{Caliber, Catalog, FocalPlane, PLAIN_CROSSHAIR, Reticle, Scope, UserScope};
use eframe::egui::{self, RichText};

use crate::i18n::{tr, trf};
use crate::number_field::NumberField;

/// A folded section whose header also tells what is inside, so it needs
/// opening only to change it: "Weather   3.6 °C · 1013 hPa · Mora".
pub fn fold<R>(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    summary: &str,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    fold_with(ui, id, title, summary, false, contents)
}

/// A fold that starts open when `open` is true.
pub fn fold_with<R>(
    ui: &mut egui::Ui,
    id: &str,
    title: &str,
    summary: &str,
    open: bool,
    contents: impl FnOnce(&mut egui::Ui) -> R,
) -> Option<R> {
    let mut job = egui::text::LayoutJob::default();
    let body = egui::TextStyle::Body.resolve(ui.style());
    job.append(
        title,
        0.0,
        egui::TextFormat::simple(body.clone(), ui.visuals().strong_text_color()),
    );
    if !summary.is_empty() {
        job.append(
            summary,
            12.0,
            egui::TextFormat::simple(
                egui::FontId::proportional(body.size * 0.9),
                ui.visuals().weak_text_color(),
            ),
        );
    }
    job.wrap = egui::text::TextWrapping::truncate_at_width(ui.available_width() - 24.0);
    egui::CollapsingHeader::new(job)
        .id_salt(id)
        .default_open(open)
        .show(ui, contents)
        .body_returned
}

pub fn grid(ui: &mut egui::Ui, id: &str, contents: impl FnOnce(&mut egui::Ui)) {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, contents);
}

/// A labelled number in a two-column grid row.
pub fn number(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut f64,
    range: RangeInclusive<f64>,
    speed: f64,
    suffix: &str,
) {
    ui.label(label);
    ui.add(
        NumberField::new(value)
            .range(range)
            .speed(speed)
            .suffix(suffix),
    );
    ui.end_row();
}

/// A number that may be unknown: a checkbox switches it on with `default`.
pub fn optional_number(
    ui: &mut egui::Ui,
    label: &str,
    value: &mut Option<f64>,
    default: f64,
    range: RangeInclusive<f64>,
    speed: f64,
    suffix: &str,
) {
    ui.label(label);
    ui.horizontal(|ui| {
        let mut known = value.is_some();
        if ui.checkbox(&mut known, "").changed() {
            *value = known.then_some(default);
        }
        match value {
            Some(number) => {
                ui.add(
                    NumberField::new(number)
                        .range(range)
                        .speed(speed)
                        .suffix(suffix),
                );
            }
            None => {
                ui.weak(tr("unknown"));
            }
        }
    });
    ui.end_row();
}

pub fn text(ui: &mut egui::Ui, label: &str, value: &mut String) {
    ui.label(label);
    ui.text_edit_singleline(value);
    ui.end_row();
}

pub fn caliber_name(key: &str) -> String {
    Catalog::builtin()
        .caliber(key)
        .map_or_else(|| key.to_owned(), |caliber| caliber.name.clone())
}

/// A drop-down of all calibers with a search box. Returns the newly chosen
/// caliber when the selection changes.
pub fn caliber_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    selected: &str,
    search: &mut String,
) -> Option<&'static Caliber> {
    let catalog = Catalog::builtin();
    let mut chosen = None;
    let label = if selected.is_empty() {
        tr("Choose caliber").to_owned()
    } else {
        caliber_name(selected)
    };
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(label)
        .width(220.0)
        .height(360.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let field =
                ui.add(egui::TextEdit::singleline(search).hint_text(tr("Search, e.g. 6.5 swe")));
            field.request_focus();
            for caliber in catalog.search_calibers(search) {
                let response = ui.selectable_label(caliber.key == selected, &caliber.name);
                let response = if caliber.aliases.is_empty() {
                    response
                } else {
                    response.on_hover_text(caliber.aliases.join(", "))
                };
                if response.clicked() {
                    chosen = Some(caliber);
                    search.clear();
                    // Closes the combo box's popup.
                    ui.close();
                }
            }
        });
    chosen
}

/// Several things in one cell of a form's grid: side by side on a
/// computer, one under the other on a phone. A row that wraps inside a
/// grid's cell there would slide under the next row.
pub fn cell_row<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    if crate::mobile::is_narrow(ui.ctx()) {
        ui.vertical(contents).inner
    } else {
        ui.horizontal_wrapped(contents).inner
    }
}

/// A row in a list of the hunter's things on a computer: its name, a line
/// about it, and whether it is the one open. Filled when chosen or under
/// the pointer, with the accent beside the chosen one.
pub fn list_item(ui: &mut egui::Ui, title: &str, detail: &str, selected: bool) -> egui::Response {
    let palette = crate::theme::palette(ui.ctx());
    let width = ui.available_width();
    let height = if detail.is_empty() { 30.0 } else { 46.0 };
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, height), egui::Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, ui.is_enabled(), selected, title)
    });
    let painter = ui.painter();
    if selected || response.hovered() {
        let fill = if selected {
            palette.raised
        } else {
            palette.chrome
        };
        painter.rect(
            rect,
            egui::CornerRadius::same(8),
            fill,
            if selected {
                palette.edge
            } else {
                egui::Stroke::NONE
            },
            egui::StrokeKind::Inside,
        );
    }
    if selected {
        painter.rect_filled(
            egui::Rect::from_min_size(
                rect.left_top() + egui::vec2(0.0, 7.0),
                egui::vec2(3.0, height - 14.0),
            ),
            egui::CornerRadius::same(2),
            palette.accent,
        );
    }
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::FontId::proportional(body.size * 0.86);
    let line = |text: &str, font: egui::FontId, colour: egui::Color32| {
        let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, colour);
        job.wrap = egui::text::TextWrapping::truncate_at_width(width - 22.0);
        ui.painter().layout_job(job)
    };
    let x = rect.left() + 12.0;
    if detail.is_empty() {
        let galley = line(title, body, palette.text);
        painter.galley(
            egui::pos2(x, rect.center().y - galley.size().y / 2.0),
            galley,
            palette.text,
        );
    } else {
        let galley = line(title, body, palette.text);
        painter.galley(egui::pos2(x, rect.top() + 6.0), galley, palette.text);
        let galley = line(detail, small, palette.text_muted);
        painter.galley(
            egui::pos2(x, rect.bottom() - 6.0 - galley.size().y),
            galley,
            palette.text_muted,
        );
    }
    response
}

/// The button a page leads with: Save, or the new thing. Filled with the
/// accent, so there is one of it in view.
pub fn primary(ui: &egui::Ui, label: &str) -> egui::Button<'static> {
    let palette = crate::theme::palette(ui.ctx());
    egui::Button::new(RichText::new(label.to_owned()).color(palette.on_accent)).fill(palette.accent)
}

/// What a page shows where nothing is open: what to do next, in the
/// middle, said once.
pub fn empty_state(ui: &mut egui::Ui, title: &str, hint: &str) {
    ui.add_space((ui.available_height() * 0.18).clamp(24.0, 140.0));
    ui.vertical_centered(|ui| {
        ui.heading(title);
        if !hint.is_empty() {
            ui.weak(hint);
        }
    });
}

/// The card an answer stands in: where to hold, or what a shot shell does
/// at the range. The biggest thing on its page.
pub fn answer_card<R>(ui: &mut egui::Ui, contents: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let palette = crate::theme::palette(ui.ctx());
    let margin = if crate::mobile::is_narrow(ui.ctx()) {
        egui::Margin::symmetric(14, 12)
    } else {
        egui::Margin::symmetric(20, 16)
    };
    egui::Frame::new()
        .fill(palette.raised)
        .stroke(palette.edge)
        .corner_radius(14)
        .inner_margin(margin)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            contents(ui)
        })
        .inner
}

/// The size of an answer's digits, in points: smaller on a phone.
pub fn answer_digits(ui: &egui::Ui) -> f32 {
    if crate::mobile::is_narrow(ui.ctx()) {
        38.0
    } else {
        46.0
    }
}

/// A number in big digits: an arrow or mark before it in the accent
/// colour, its unit after it, and a line under it saying what it is.
pub fn big_number(ui: &mut egui::Ui, size: f32, mark: &str, value: &str, unit: &str, below: &str) {
    let palette = crate::theme::palette(ui.ctx());
    let format = |points: f32, colour: egui::Color32| egui::TextFormat {
        font_id: egui::FontId::proportional(points),
        color: colour,
        valign: egui::Align::BOTTOM,
        ..Default::default()
    };
    let mut job = egui::text::LayoutJob::default();
    let mut gap = 0.0;
    if !mark.is_empty() {
        job.append(mark, 0.0, format(size * 0.62, palette.accent));
        gap = size * 0.14;
    }
    job.append(value, gap, format(size, palette.text));
    if !unit.is_empty() {
        job.append(unit, size * 0.14, format(size * 0.42, palette.text_muted));
    }
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add(egui::Label::new(job).wrap_mode(egui::TextWrapMode::Extend));
        ui.label(RichText::new(below).color(palette.text_muted));
    });
}

/// A number with what it is, in the row under an answer.
pub struct Stat {
    pub label: String,
    pub value: String,
    /// What it was worked out from, shown when the pointer rests on it.
    pub note: String,
    /// Something is wrong with it: shown in the alarm colour.
    pub alarm: bool,
}

impl Stat {
    pub fn new(label: &str, value: String) -> Stat {
        Stat {
            label: label.to_owned(),
            value,
            note: String::new(),
            alarm: false,
        }
    }

    pub fn note(mut self, note: impl Into<String>) -> Stat {
        self.note = note.into();
        self
    }

    pub fn alarm(mut self, alarm: bool) -> Stat {
        self.alarm = alarm;
        self
    }
}

/// The numbers under an answer, each with its label above it. A row that
/// is full wraps between them, never inside one.
pub fn stats(ui: &mut egui::Ui, stats: Vec<Stat>) {
    let palette = crate::theme::palette(ui.ctx());
    let narrow = crate::mobile::is_narrow(ui.ctx());
    let label_font = egui::FontId::proportional(if narrow { 13.0 } else { 11.5 });
    let value_font = egui::FontId::proportional(if narrow { 16.0 } else { 17.0 });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = egui::vec2(if narrow { 20.0 } else { 28.0 }, 8.0);
        for stat in stats {
            let colour = if stat.alarm {
                palette.alarm
            } else {
                palette.text
            };
            let label =
                ui.painter()
                    .layout_no_wrap(stat.label, label_font.clone(), palette.text_muted);
            let value = ui
                .painter()
                .layout_no_wrap(stat.value, value_font.clone(), colour);
            let size = egui::vec2(
                label.size().x.max(value.size().x),
                label.size().y + 1.0 + value.size().y,
            );
            let (rect, shown) = ui.allocate_exact_size(size, egui::Sense::hover());
            let value_at = rect.left_bottom() - egui::vec2(0.0, value.size().y);
            ui.painter().galley(rect.min, label, palette.text_muted);
            ui.painter().galley(value_at, value, colour);
            if !stat.note.is_empty() {
                shown.on_hover_text(stat.note);
            }
        }
    });
}

/// One choice of a few, as a row of buttons sharing the width: the chosen
/// one filled with the accent. Returns true when the choice changed.
pub fn segments<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    value: &mut T,
    options: &[(T, &str)],
) -> bool {
    let palette = crate::theme::palette(ui.ctx());
    let height = if crate::mobile::is_narrow(ui.ctx()) {
        crate::mobile::TOUCH
    } else {
        30.0
    };
    let width = ui.available_width();
    let cell = egui::vec2(width / options.len().max(1) as f32, height);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.painter().rect(
            egui::Rect::from_min_size(ui.cursor().min, egui::vec2(width, height)),
            egui::CornerRadius::same(8),
            palette.raised,
            palette.edge,
            egui::StrokeKind::Inside,
        );
        for (option, label) in options {
            let (rect, response) = ui.allocate_exact_size(cell, egui::Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let chosen = *value == *option;
            let fill = if chosen {
                Some(palette.accent)
            } else if response.hovered() {
                Some(palette.hover)
            } else {
                None
            };
            if let Some(fill) = fill {
                ui.painter()
                    .rect_filled(rect.shrink(2.0), egui::CornerRadius::same(6), fill);
            }
            let colour = if chosen {
                palette.on_accent
            } else {
                palette.text
            };
            // A long word (in another language) is set smaller to fit its
            // cell, and never spills into the next.
            let mut font = egui::TextStyle::Button.resolve(ui.style());
            let room = (cell.x - 10.0).max(1.0);
            let wanted = ui
                .painter()
                .layout_no_wrap((*label).to_owned(), font.clone(), colour)
                .size()
                .x;
            if wanted > room {
                font.size = (font.size * room / wanted).max(9.0);
            }
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                *label,
                font,
                colour,
            );
            if response.clicked() && !chosen {
                *value = *option;
                changed = true;
            }
        }
    });
    changed
}

/// A button that deletes at once: Undo is offered after, so nothing asks
/// "are you sure?". Returns true when clicked.
pub fn delete_button(ui: &mut egui::Ui, label: &str) -> bool {
    delete_button_with(ui, label, tr("Undo is offered for a few seconds after"))
}

/// A delete button that says, under the pointer, what goes with the thing
/// deleted.
pub fn delete_button_with(ui: &mut egui::Ui, label: &str, hint: &str) -> bool {
    let colour = ui.visuals().error_fg_color;
    let clicked = ui
        .button(RichText::new(label).color(colour))
        .on_hover_text(hint)
        .clicked();
    once(ui, clicked)
}

/// Lets a click on something that acts at once through, unless another
/// such click came just before it: the second click of a double click
/// would land on whatever moved under the pointer, and delete that too.
pub fn once(ui: &egui::Ui, clicked: bool) -> bool {
    if !clicked {
        return false;
    }
    let id = egui::Id::unique("acted-at-once");
    let now = ui.input(|input| input.time);
    let last: Option<f64> = ui.data(|data| data.get_temp(id));
    if last.is_some_and(|last| (0.0..CONFIRM_AFTER_S).contains(&(now - last))) {
        return false;
    }
    ui.data_mut(|data| data.insert_temp(id, now));
    true
}

/// How long a confirm button ignores clicks after it appears, so that the
/// second click of a double click (or tap) can't confirm.
const CONFIRM_AFTER_S: f64 = 0.6;

/// Whether a confirm button shown at `shown_at` (egui time) takes clicks yet.
pub fn confirm_ready(ui: &egui::Ui, shown_at: f64) -> bool {
    let waited = ui.input(|input| input.time) - shown_at;
    if waited < CONFIRM_AFTER_S {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_secs_f64(CONFIRM_AFTER_S - waited));
        false
    } else {
        true
    }
}

/// What the scope picker changed: a scope was chosen, or the scope removed.
pub enum ScopeChoice {
    Mounted(Box<Scope>),
    Removed,
}

/// A drop-down of the hunter's own scopes and the catalog's, with a search
/// box.
pub fn scope_picker(
    ui: &mut egui::Ui,
    id_salt: &str,
    selected: Option<&str>,
    search: &mut String,
    own: &[UserScope],
) -> Option<ScopeChoice> {
    let catalog = Catalog::builtin();
    let label = match selected {
        None => tr("No scope").to_owned(),
        Some(id) => own
            .iter()
            .find(|scope| scope.id == id)
            .map(UserScope::display_name)
            .or_else(|| catalog.scope(id).map(Scope::display_name))
            .unwrap_or_else(|| tr("Unknown scope").to_owned()),
    };
    let mut choice = None;
    egui::ComboBox::from_id_salt(id_salt)
        .selected_text(label)
        .width(260.0)
        .height(360.0)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            ui.add(
                egui::TextEdit::singleline(search).hint_text(tr("Search maker, model or reticle")),
            )
            .request_focus();
            if ui
                .selectable_label(selected.is_none(), tr("No scope"))
                .clicked()
            {
                choice = Some(ScopeChoice::Removed);
            }
            let words: Vec<String> = search.split_whitespace().map(str::to_lowercase).collect();
            let matches = |name: &str| {
                let name = name.to_lowercase();
                words.iter().all(|word| name.contains(word.as_str()))
            };
            let mine: Vec<_> = own
                .iter()
                .filter(|scope| matches(&scope.display_name()))
                .collect();
            if !mine.is_empty() {
                ui.separator();
                ui.weak(tr("My scopes"));
                for scope in mine {
                    if ui
                        .selectable_label(selected == Some(scope.id.as_str()), scope.display_name())
                        .clicked()
                    {
                        choice = Some(ScopeChoice::Mounted(Box::new(scope.to_scope())));
                    }
                }
                ui.separator();
                ui.weak(tr("Catalog"));
            }
            // Catalog scopes are also found by any name of their reticles.
            let by_reticle = |scope: &Scope| {
                !search.trim().is_empty()
                    && scope.reticles.iter().any(|id| {
                        catalog
                            .reticle(id)
                            .is_some_and(|reticle| reticle.matches(search))
                    })
            };
            for scope in catalog
                .scopes
                .iter()
                .filter(|scope| matches(&scope.display_name()) || by_reticle(scope))
            {
                if ui
                    .selectable_label(selected == Some(scope.id.as_str()), scope.display_name())
                    .clicked()
                {
                    choice = Some(ScopeChoice::Mounted(Box::new(scope.clone())));
                }
            }
            if choice.is_some() {
                search.clear();
                // Closes the combo box's popup.
                ui.close();
            }
        });
    choice
}

/// A reticle's name from its id: a catalog reticle or the plain crosshair.
pub fn reticle_name(id: &str) -> String {
    if id == PLAIN_CROSSHAIR {
        return Reticle::plain_crosshair().name;
    }
    Catalog::builtin()
        .reticle(id)
        .map_or_else(|| id.to_owned(), |reticle| reticle.name.clone())
}

/// "2.5–15×56 · first focal plane · 0.1 mrad clicks · illuminated"
pub fn scope_summary(scope: &Scope) -> String {
    let plane = match scope.focal_plane {
        FocalPlane::Ffp => tr("first focal plane").to_owned(),
        FocalPlane::Sfp => match scope.reticle_reference_magnification {
            Some(reference) => trf!(
                "second focal plane (marks true at {reference}×)",
                reference = reference
            ),
            None => tr("second focal plane").to_owned(),
        },
    };
    let mut parts = vec![
        if scope.objective_mm > 0.0 {
            format!(
                "{}–{}×{}",
                scope.magnification_min, scope.magnification_max, scope.objective_mm
            )
        } else {
            format!("{}–{}×", scope.magnification_min, scope.magnification_max)
        },
        plane,
        match scope.click_value {
            Some(value) => trf!(
                "{value} {unit} clicks",
                value = value,
                unit = scope.click_unit.label()
            ),
            None => tr("click value not published").to_owned(),
        },
    ];
    if let Some(travel) = scope.elevation_travel {
        parts.push(trf!(
            "{travel} {unit} elevation",
            travel = travel,
            unit = scope.click_unit.label()
        ));
    }
    if scope.illuminated {
        parts.push(tr("illuminated").to_owned());
    }
    parts.join(" · ")
}

/// A shotgun caliber's name ("12/76"), or the key when the catalog doesn't
/// know it.
pub fn shotgun_caliber_name(key: &str) -> String {
    Catalog::builtin()
        .shotgun_caliber(key)
        .map_or_else(|| key.to_owned(), |caliber| caliber.name.clone())
}

/// A choice of shotgun caliber, common ones marked, others by gauge.
pub fn shotgun_caliber_picker(ui: &mut egui::Ui, id: &str, key: &mut String) -> egui::Response {
    egui::ComboBox::from_id_salt(id)
        .selected_text(shotgun_caliber_name(key))
        .height(360.0)
        .show_ui(ui, |ui| {
            for caliber in &Catalog::builtin().shotgun_calibers {
                let common = caliber.nordic_use == ballistics_store::NordicUse::Common;
                let label = if common {
                    RichText::new(&caliber.name).strong()
                } else {
                    RichText::new(&caliber.name)
                };
                ui.selectable_value(key, caliber.key.clone(), label)
                    .on_hover_text(caliber.aliases.join(" · "));
            }
        })
        .response
}
