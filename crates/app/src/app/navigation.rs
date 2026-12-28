//! Getting around: the same places with the same names everywhere. Only
//! the shape changes with the window's width: tabs along the bottom on a
//! phone, a rail of icons on a tablet or a small window, a sidebar with
//! names on a wide one.

use eframe::egui::{self, Color32, CornerRadius, Pos2, RichText, Sense, Stroke, vec2};

use super::{App, MenuSheet, Page};
use crate::i18n::{tr, trf};
use crate::mobile;
use crate::theme::{self, ThemeChoice};

/// The five places, in the order they are shown everywhere.
pub(super) const PLACES: [Page; 5] = [
    Page::Calculate,
    Page::Rifles,
    Page::Bullets,
    Page::Groups,
    Page::Targets,
];

/// Places with a row of their own in the sidebar; on a phone they are
/// reached from the place they belong to.
const MORE: [Page; 4] = [Page::Compare, Page::Cards, Page::ShotLog, Page::Sessions];

/// From this width (in points) the sidebar shows names beside its icons.
const SIDEBAR_FROM: f32 = 1100.0;
const SIDEBAR_WIDTH: f32 = 196.0;
const RAIL_WIDTH: f32 = 60.0;
/// A sidebar row's height.
const ROW: f32 = 36.0;
/// The height of a gun's row in the sidebar.
const GUN_ROW: f32 = 28.0;

impl Page {
    pub fn name(self) -> &'static str {
        match self {
            Page::Calculate => tr("Calculate"),
            Page::Rifles => tr("Guns"),
            Page::Bullets => tr("Ammunition"),
            Page::Groups => tr("Groups"),
            Page::Targets => tr("Targets"),
            Page::Compare => tr("Compare"),
            Page::Cards => tr("Cards"),
            Page::ShotLog => tr("Shot log"),
            Page::Sessions => tr("Sessions"),
            Page::Settings => tr("Settings"),
        }
    }

    /// What the place is for, shown when the pointer rests on it.
    pub(super) fn hint(self) -> &'static str {
        match self {
            Page::Calculate => tr("Where to hold, at any range"),
            Page::Rifles => tr("Your rifles and shotguns, their scopes and loads"),
            Page::Bullets => tr("The bullets and shells you shoot"),
            Page::Groups => tr("Groups you shot, measured from a photo"),
            Page::Targets => tr("Animals and paper targets"),
            Page::Compare => tr("Loads side by side for the same shot"),
            Page::Cards => tr("Range cards to print"),
            Page::ShotLog => tr("The shots you logged from Calculate"),
            Page::Sessions => tr("Days at the range, with their weather and groups"),
            Page::Settings => tr("The look, units, language, sync and backups"),
        }
    }
}

/// How wide the sidebar or rail is; nothing on a phone.
pub(super) fn width(context: &egui::Context) -> f32 {
    let screen = context.content_rect().width();
    if mobile::is_narrow(context) {
        0.0
    } else if screen < SIDEBAR_FROM {
        RAIL_WIDTH
    } else {
        SIDEBAR_WIDTH
    }
}

/// What a row in the sidebar shows beside its icon.
enum Mark {
    None,
    /// A dot: something new.
    Dot,
}

impl App {
    /// The wide window's navigation, down its left side.
    pub(super) fn sidebar(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        let palette = theme::palette(&context);
        let width = width(&context);
        let named = width > RAIL_WIDTH;
        let frame = egui::Frame::new()
            .fill(palette.chrome)
            .inner_margin(egui::Margin::symmetric(8, 10));
        egui::Panel::left("navigation")
            .frame(frame)
            .resizable(false)
            .exact_size(width)
            .show_separator_line(false)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                brand(ui, named);
                ui.add_space(10.0);
                let mac = matches!(
                    context.os(),
                    egui::os::OperatingSystem::Mac | egui::os::OperatingSystem::IOS
                );
                let keys = if mac { "⌘K" } else { "Ctrl K" };
                let search = trf!("Search  {}", keys);
                if row(
                    ui,
                    named,
                    &search,
                    tr("Type a range, “wind 4 from 9”, a gun, a target or a page"),
                    false,
                    Mark::None,
                    search_icon,
                ) {
                    self.open_palette();
                }
                ui.add_space(6.0);
                for page in PLACES {
                    if row(
                        ui,
                        named,
                        page.name(),
                        page.hint(),
                        self.page == page,
                        Mark::None,
                        |painter, at, colour| icon(painter, at, page, colour),
                    ) {
                        self.page = page;
                    }
                }
                ui.add_space(12.0);
                if named {
                    ui.label(
                        RichText::new(tr("More"))
                            .size(10.5)
                            .color(palette.text_muted)
                            .extra_letter_spacing(0.8),
                    );
                } else {
                    let (line, _) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 5.0), Sense::hover());
                    ui.painter().hline(
                        line.x_range(),
                        line.center().y,
                        theme::hairline(palette.stroke),
                    );
                }
                for page in MORE {
                    if row(
                        ui,
                        named,
                        page.name(),
                        page.hint(),
                        self.page == page,
                        Mark::None,
                        |painter, at, colour| icon(painter, at, page, colour),
                    ) {
                        self.page = page;
                    }
                }
                self.sidebar_guns(ui, named);
                // The rest sits at the bottom.
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let mark = if self.news_unseen {
                        Mark::Dot
                    } else {
                        Mark::None
                    };
                    if row(
                        ui,
                        named,
                        Page::Settings.name(),
                        Page::Settings.hint(),
                        self.page == Page::Settings,
                        mark,
                        |painter, at, colour| icon(painter, at, Page::Settings, colour),
                    ) {
                        self.toggle_settings();
                    }
                    let look = self.theme;
                    let hint = trf!("Look: {}. Click for the next.", look.name());
                    if row(
                        ui,
                        named,
                        look.short_name(),
                        &hint,
                        false,
                        Mark::None,
                        |painter, at, colour| look_icon(painter, at, look, colour),
                    ) {
                        self.set_theme(&context, look.next());
                    }
                    let now = context.input(|input| input.time);
                    let dot = self.sync.colour(palette);
                    if row(
                        ui,
                        named,
                        self.sync.short_status(),
                        &self.sync.status(now),
                        self.sync.window_open,
                        Mark::None,
                        move |painter, at, colour| sync_icon(painter, at, colour, dot),
                    ) {
                        self.sync.window_open = !self.sync.window_open;
                    }
                });
            });
        // A hairline between the navigation and the page.
        let screen = context.content_rect();
        ui.painter().vline(
            screen.left() + width,
            screen.y_range(),
            theme::hairline(palette.stroke),
        );
    }

    /// The hunter's guns in the sidebar, where there is room: a click
    /// calculates with one.
    fn sidebar_guns(&mut self, ui: &mut egui::Ui, named: bool) {
        /// What the rows at the bottom need.
        const BOTTOM: f32 = 3.0 * (ROW + 2.0) + 12.0;
        let room = ((ui.available_height() - BOTTOM - 40.0) / (GUN_ROW + 2.0)).floor();
        if !named || room < 1.0 {
            return;
        }
        let mut guns: Vec<(String, String)> = self
            .data
            .rifles
            .iter()
            .map(|rifle| (rifle.id.clone(), rifle.name.clone()))
            .chain(
                self.data
                    .shotguns
                    .iter()
                    .map(|shotgun| (shotgun.id.clone(), shotgun.name.clone())),
            )
            .collect();
        if guns.len() < 2 {
            return;
        }
        guns.sort_by_key(|(_, name)| name.to_lowercase());
        let palette = theme::palette(ui.ctx());
        ui.add_space(12.0);
        ui.label(
            RichText::new(tr("Your guns"))
                .size(10.5)
                .color(palette.text_muted)
                .extra_letter_spacing(0.8),
        );
        let chosen = self.calculator.inputs.rifle_id.clone();
        for (id, name) in guns.into_iter().take(room as usize) {
            let here = self.page == Page::Calculate && chosen.as_deref() == Some(id.as_str());
            let (rect, response) =
                ui.allocate_exact_size(vec2(ui.available_width(), GUN_ROW), Sense::click());
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let colour = if here {
                palette.accent
            } else if response.hovered() {
                palette.text
            } else {
                palette.text_muted
            };
            if response.hovered() {
                ui.painter()
                    .rect_filled(rect, CornerRadius::same(6), palette.background);
            }
            ui.painter()
                .circle_filled(Pos2::new(rect.left() + 20.0, rect.center().y), 2.5, colour);
            let mut job = egui::text::LayoutJob::simple_singleline(
                name,
                egui::FontId::proportional(13.0),
                colour,
            );
            job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 48.0);
            let galley = ui.painter().layout_job(job);
            ui.painter().galley(
                Pos2::new(rect.left() + 40.0, rect.center().y - galley.size().y / 2.0),
                galley,
                colour,
            );
            if response
                .on_hover_text(tr("Calculate with this gun"))
                .clicked()
            {
                self.calculator.set_gun(id);
                self.page = Page::Calculate;
            }
        }
    }

    /// The phone's header: the logo, the look and Settings.
    pub(super) fn phone_header(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        let palette = theme::palette(&context);
        let header = egui::Frame::new()
            .fill(palette.chrome)
            .inner_margin(egui::Margin::symmetric(12, 4))
            .stroke(theme::hairline(palette.stroke));
        egui::Panel::top("phone-header")
            .frame(header)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::Image::new(theme::icon(palette)).fit_to_exact_size(vec2(28.0, 28.0)),
                    );
                    ui.add(
                        egui::Image::new(theme::wordmark(palette))
                            .fit_to_exact_size(vec2(32.0, 18.0)),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 2.0;
                        let open = self.page == Page::Settings;
                        let settings =
                            icon_button(ui, open, self.news_unseen, |painter, at, colour| {
                                icon(painter, at, Page::Settings, colour);
                            });
                        if settings.on_hover_text(Page::Settings.name()).clicked() {
                            self.toggle_settings();
                        }
                        let look = self.theme;
                        let cycle = icon_button(ui, false, false, |painter, at, colour| {
                            look_icon(painter, at, look, colour);
                        });
                        if cycle
                            .on_hover_text(trf!("Look: {}. Tap for the next.", look.name()))
                            .clicked()
                        {
                            self.set_theme(&context, look.next());
                        }
                        // What isn't a tab: field mode, compare, the shot
                        // log, cards.
                        let elsewhere = MORE.contains(&self.page);
                        let more = icon_button(ui, elsewhere, false, |painter, at, colour| {
                            for dot in [-7.0, 0.0, 7.0] {
                                painter.circle_filled(at + vec2(dot, 0.0), 2.2, colour);
                            }
                        });
                        if more.on_hover_text(tr("More")).clicked() {
                            self.menu = Some(MenuSheet::More);
                        }
                    });
                });
            });
    }

    /// The phone's "more": the pages the sidebar lists under More on a
    /// computer, and what is done with the shot on Calculate. Menu matters,
    /// kept off the calculation itself.
    pub(super) fn more_sheet(&mut self, context: &egui::Context) {
        enum Choice {
            Field,
            Log,
            Goto(Page),
        }
        let field = self.calculator.has_hold();
        let log = self.page == Page::Calculate && self.calculator.can_log();
        let here = self.page;
        let shown = mobile::sheet(context, "more", tr("More"), |ui| {
            let mut choice = None;
            if field
                && mobile::list_row(ui, tr("Field mode"), tr("The hold in huge digits"), false)
                    .clicked()
            {
                choice = Some(Choice::Field);
            }
            if log
                && mobile::list_row(
                    ui,
                    tr("Log this shot"),
                    tr("Keep this hold in the shot log"),
                    false,
                )
                .clicked()
            {
                choice = Some(Choice::Log);
            }
            for page in MORE {
                if mobile::list_row(ui, page.name(), page.hint(), here == page).clicked() {
                    choice = Some(Choice::Goto(page));
                }
            }
            choice
        });
        match shown.inner {
            Some(Choice::Field) => {
                self.calculator.set_field_mode(true);
                self.page = Page::Calculate;
            }
            Some(Choice::Log) => self.calculator.log_shot(),
            Some(Choice::Goto(Page::Compare)) => {
                // From Calculate: straight to the loads of the gun there.
                let inputs = &self.calculator.inputs;
                if here == Page::Calculate
                    && let Some(gun) = inputs.rifle_id.clone()
                {
                    self.compare.open_for_gun(&self.data, &gun, inputs);
                }
                self.page = Page::Compare;
            }
            Some(Choice::Goto(page)) => self.page = page,
            None => {
                if shown.closed {
                    self.menu = None;
                }
                return;
            }
        }
        self.menu = None;
    }

    /// The phone's tab bar: one tab per place.
    pub(super) fn tab_bar(&mut self, ui: &mut egui::Ui) {
        let palette = theme::palette(ui.ctx());
        let frame = egui::Frame::new()
            .fill(palette.chrome)
            .inner_margin(egui::Margin {
                left: 4,
                right: 4,
                top: 4,
                bottom: 10,
            })
            .stroke(theme::hairline(palette.stroke));
        let height = 54.0
            + frame.total_margin().sum().y
            + ui.visuals().widgets.noninteractive.bg_stroke.width.round();
        let panel = egui::Panel::bottom("tabs").frame(frame).exact_size(height);
        panel.show(ui, |ui| {
            let width = ui.available_width() / PLACES.len() as f32;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                for page in PLACES {
                    let (rect, response) =
                        ui.allocate_exact_size(vec2(width, 54.0), Sense::click());
                    // The places reached from a tab light it up too.
                    let here = self.page == page
                        || (page == Page::Calculate
                            && matches!(self.page, Page::Cards | Page::ShotLog | Page::Compare))
                        || (page == Page::Groups && self.page == Page::Sessions);
                    let colour = if here {
                        palette.accent
                    } else {
                        palette.text_muted
                    };
                    icon(ui.painter(), rect.center() - vec2(0.0, 9.0), page, colour);
                    ui.painter().text(
                        rect.center() + vec2(0.0, 15.0),
                        egui::Align2::CENTER_CENTER,
                        page.name(),
                        egui::FontId::proportional(12.0),
                        colour,
                    );
                    if response.clicked() {
                        self.page = page;
                    }
                }
            });
        });
    }
}

/// A row in the sidebar: an icon, and its name when there is room. Returns
/// true when clicked.
fn row(
    ui: &mut egui::Ui,
    named: bool,
    name: &str,
    hint: &str,
    selected: bool,
    mark: Mark,
    paint_icon: impl FnOnce(&egui::Painter, Pos2, Color32),
) -> bool {
    let palette = theme::palette(ui.ctx());
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    let fill = if selected {
        palette.raised
    } else if response.hovered() {
        palette.background
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(8), fill);
    let colour = if selected {
        palette.accent
    } else if response.hovered() {
        palette.text
    } else {
        palette.text_muted
    };
    let icon_at = if named {
        Pos2::new(rect.left() + 20.0, rect.center().y)
    } else {
        rect.center()
    };
    paint_icon(painter, icon_at, colour);
    if let Mark::Dot = mark {
        painter.circle_filled(icon_at + vec2(9.0, -8.0), 3.5, palette.accent);
    }
    if named {
        let text = if selected { palette.text } else { colour };
        let mut job = egui::text::LayoutJob::simple_singleline(
            name.to_owned(),
            egui::FontId::proportional(14.0),
            text,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(rect.width() - 48.0);
        let galley = painter.layout_job(job);
        painter.galley(
            Pos2::new(rect.left() + 40.0, rect.center().y - galley.size().y / 2.0),
            galley,
            text,
        );
    }
    let hover = if named {
        hint.to_owned()
    } else {
        format!("{name}\n{hint}")
    };
    response.on_hover_text(hover).clicked()
}

/// A round button with an icon, for the phone's header.
fn icon_button(
    ui: &mut egui::Ui,
    selected: bool,
    dot: bool,
    paint_icon: impl FnOnce(&egui::Painter, Pos2, Color32),
) -> egui::Response {
    let palette = theme::palette(ui.ctx());
    let (rect, response) =
        ui.allocate_exact_size(vec2(mobile::TOUCH, mobile::TOUCH), Sense::click());
    let painter = ui.painter();
    if selected || response.is_pointer_button_down_on() {
        painter.circle_filled(rect.center(), 19.0, palette.raised);
    }
    let colour = if selected {
        palette.accent
    } else {
        palette.text
    };
    paint_icon(painter, rect.center(), colour);
    if dot {
        painter.circle_filled(rect.center() + vec2(9.0, -9.0), 4.0, palette.accent);
    }
    response
}

/// The logo: the icon, and the wordmark with its tagline when there is
/// room.
fn brand(ui: &mut egui::Ui, named: bool) {
    let palette = theme::palette(ui.ctx());
    if !named {
        ui.vertical_centered(|ui| {
            ui.add(egui::Image::new(theme::icon(palette)).fit_to_exact_size(vec2(34.0, 34.0)));
        });
        return;
    }
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.add(egui::Image::new(theme::icon(palette)).fit_to_exact_size(vec2(34.0, 34.0)));
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 3.0;
            ui.add(egui::Image::new(theme::wordmark(palette)).fit_to_exact_size(vec2(34.0, 19.0)));
            ui.label(
                RichText::new("SHOOTING CALCULATOR")
                    .size(8.5)
                    .strong()
                    .color(palette.accent)
                    .extra_letter_spacing(1.2),
            );
        });
    });
}

/// A magnifying glass.
fn search_icon(painter: &egui::Painter, center: Pos2, colour: Color32) {
    let stroke = Stroke::new(1.8_f32, colour);
    painter.circle_stroke(center - vec2(1.5, 1.5), 5.5, stroke);
    painter.line_segment([center + vec2(2.6, 2.6), center + vec2(7.5, 7.5)], stroke);
}

/// The sync row's icon: a ring round a dot in the status's colour.
fn sync_icon(painter: &egui::Painter, center: Pos2, colour: Color32, dot: Color32) {
    painter.circle_stroke(center, 7.5, Stroke::new(1.8_f32, colour));
    painter.circle_filled(center, 3.2, dot);
}

/// The look's icon: a sun, a half moon for Dark, a dot for Night, and a
/// half-filled circle for following the system.
fn look_icon(painter: &egui::Painter, center: Pos2, look: ThemeChoice, colour: Color32) {
    let stroke = Stroke::new(1.8_f32, colour);
    match look {
        ThemeChoice::Sun => {
            painter.circle_stroke(center, 4.0, stroke);
            for ray in 0..8 {
                let angle = (ray as f32 * 45.0).to_radians();
                let direction = vec2(angle.cos(), angle.sin());
                painter.line_segment([center + direction * 6.5, center + direction * 9.5], stroke);
            }
        }
        ThemeChoice::Dark => {
            // A crescent: the lit edge of a disc.
            let points = (0..=24)
                .map(|step| {
                    let angle = (60.0 + 240.0 * step as f32 / 24.0).to_radians();
                    center + vec2(angle.cos(), angle.sin()) * 8.0
                })
                .chain((0..=24).map(|step| {
                    let angle = (232.0 - 104.0 * step as f32 / 24.0).to_radians();
                    center + vec2(5.2, 0.0) + vec2(angle.cos(), angle.sin()) * 8.8
                }))
                .collect();
            painter.add(egui::Shape::closed_line(points, stroke));
        }
        ThemeChoice::Night => {
            painter.circle_stroke(center, 8.0, stroke);
            painter.circle_filled(center, 3.5, colour);
        }
        ThemeChoice::System => {
            painter.circle_stroke(center, 8.0, stroke);
            let half = (0..=12)
                .map(|step| {
                    let angle = (90.0 + 180.0 * step as f32 / 12.0).to_radians();
                    center + vec2(angle.cos(), angle.sin()) * 8.0
                })
                .collect();
            painter.add(egui::Shape::convex_polygon(half, colour, Stroke::NONE));
        }
    }
}

/// A place's icon, drawn in a 24-point box around `center`.
pub(super) fn icon(painter: &egui::Painter, center: Pos2, page: Page, colour: Color32) {
    let stroke = Stroke::new(1.8_f32, colour);
    let at = |x: f32, y: f32| center + vec2(x - 12.0, y - 12.0);
    let line = |points: &[(f32, f32)]| {
        egui::Shape::line(points.iter().map(|&(x, y)| at(x, y)).collect(), stroke)
    };
    match page {
        Page::Calculate => {
            painter.circle_stroke(center, 8.0, stroke);
            for points in [
                [(12.0, 2.0), (12.0, 8.0)],
                [(12.0, 16.0), (12.0, 22.0)],
                [(2.0, 12.0), (8.0, 12.0)],
                [(16.0, 12.0), (22.0, 12.0)],
            ] {
                painter.add(line(&points));
            }
        }
        Page::Rifles => {
            painter.add(line(&[
                (2.0, 14.0),
                (15.0, 14.0),
                (18.0, 11.0),
                (22.0, 11.0),
            ]));
            painter.add(line(&[(5.0, 14.0), (4.0, 19.0), (8.0, 19.0), (9.0, 14.0)]));
            painter.add(line(&[(10.0, 11.0), (14.0, 11.0)]));
        }
        Page::Bullets => {
            painter.add(line(&[
                (9.0, 21.0),
                (9.0, 9.0),
                (10.5, 5.0),
                (12.0, 2.0),
                (13.5, 5.0),
                (15.0, 9.0),
                (15.0, 21.0),
                (9.0, 21.0),
            ]));
            painter.add(line(&[(9.0, 15.0), (15.0, 15.0)]));
        }
        Page::Targets => {
            painter.circle_stroke(center, 9.0, stroke);
            painter.circle_stroke(center, 5.0, stroke);
            painter.circle_filled(center, 1.5, colour);
        }
        Page::Groups => {
            // A sheet of paper with a group of holes on it.
            painter.add(line(&[
                (4.0, 3.0),
                (20.0, 3.0),
                (20.0, 21.0),
                (4.0, 21.0),
                (4.0, 3.0),
            ]));
            for (x, y) in [(9.5, 10.0), (13.5, 8.5), (14.5, 13.5), (10.0, 15.0)] {
                painter.circle_filled(at(x, y), 1.7, colour);
            }
        }
        Page::Compare => {
            // Two curves from one muzzle, falling apart.
            painter.add(line(&[(4.0, 7.5), (9.0, 7.0), (14.0, 8.5), (20.0, 12.0)]));
            painter.add(line(&[(4.0, 7.5), (9.0, 8.5), (14.0, 12.5), (20.0, 19.5)]));
            painter.circle_filled(at(4.0, 7.5), 1.7, colour);
        }
        Page::Cards => {
            // A card with a table's lines.
            painter.add(line(&[
                (4.0, 5.0),
                (20.0, 5.0),
                (20.0, 19.0),
                (4.0, 19.0),
                (4.0, 5.0),
            ]));
            for y in [9.5, 14.0] {
                painter.add(line(&[(7.0, y), (17.0, y)]));
            }
            painter.add(line(&[(10.0, 7.5), (10.0, 17.0)]));
        }
        Page::ShotLog => {
            // A list: three shots, each a dot and a line.
            for y in [6.5, 12.0, 17.5] {
                painter.circle_filled(at(5.5, y), 1.7, colour);
                painter.add(line(&[(9.5, y), (20.0, y)]));
            }
        }
        Page::Sessions => {
            // A calendar: a day at the range.
            painter.add(line(&[
                (4.0, 6.0),
                (20.0, 6.0),
                (20.0, 20.0),
                (4.0, 20.0),
                (4.0, 6.0),
            ]));
            painter.add(line(&[(4.0, 10.5), (20.0, 10.5)]));
            for x in [8.5, 15.5] {
                painter.add(line(&[(x, 3.5), (x, 7.5)]));
            }
            painter.circle_filled(at(12.0, 15.2), 1.7, colour);
        }
        Page::Settings => {
            // A gear: a ring with eight teeth.
            painter.circle_stroke(center, 3.2, stroke);
            painter.circle_stroke(center, 6.6, stroke);
            for tooth in 0..8 {
                let angle = (tooth as f32 * 45.0).to_radians();
                let direction = vec2(angle.cos(), angle.sin());
                painter.line_segment(
                    [center + direction * 6.6, center + direction * 9.6],
                    Stroke::new(2.6_f32, colour),
                );
            }
        }
    }
}
