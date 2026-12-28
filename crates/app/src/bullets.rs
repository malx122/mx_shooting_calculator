//! The Bullets page: the hunter's collection with an editor, and the base
//! catalog to copy ready-made bullets from.

use std::collections::HashMap;

use ballistics_store::{
    BcBand, BcModel, BcSource, Bullet, BulletKind, Catalog, CatalogBullet, CatalogKind,
    CatalogShell, Construction, Country, DragPoint, GRAMS_PER_GRAIN, Payload, Shell, VelocityAt,
};
use eframe::egui::{self, RichText};
use egui_plot::{Line, Plot, PlotPoints};

use crate::app::{Action, Data};
use crate::i18n::{tr, tr_data, trf};
use crate::mobile;
use crate::number_field::NumberField;
use crate::theme;
use crate::units::{self, Quantity, optional_quantity, quantity};
use crate::widgets::{
    caliber_name, caliber_picker, delete_button, fold, grid, optional_number, text,
};

#[derive(Clone, Copy, PartialEq)]
enum View {
    Collection,
    Catalog,
}

/// What the catalog shows: rifle ammunition and bullets, or shotgun shells.
#[derive(Clone, Copy, PartialEq)]
enum CatalogFor {
    Rifle,
    Shotgun,
}

pub struct BulletsPage {
    view: View,
    /// Caliber shown in the collection list and the catalog; empty for all.
    caliber: String,
    caliber_search: String,
    editor_caliber_search: String,
    /// Text pasted into the drag curve editor.
    curve_paste: String,
    editing: Option<Bullet>,
    /// A bullet added by hand as it was opened, so an untouched one isn't
    /// taken for unsaved changes.
    blank: Option<Bullet>,
    /// A shotgun shell open in the editor instead of a bullet, and as it
    /// was opened when new.
    shell: Option<Shell>,
    blank_shell: Option<Shell>,
    /// The shotgun caliber whose shells are shown alone, as `caliber` for
    /// bullets; in the catalog, the one its shells are shown for.
    shotgun_caliber: Option<String>,
    catalog_for: CatalogFor,
    catalog_text: String,
    catalog_kind: Option<CatalogKind>,
    lead_free_only: bool,
    /// The legal level of catalog bullets, worked out once each.
    levels: HashMap<(String, String, Country), Option<u8>>,
    /// How saving a caliber's cartridge for printing went: the caliber,
    /// the message and whether it failed.
    printed: Option<(String, String, bool)>,
    /// Cut the caliber's name into the printed case.
    engrave: bool,
    /// On a phone: the caliber's cartridge or shell is showing, in a sheet
    /// opened from the button beside the caliber.
    cartridge_open: bool,
}

impl Default for BulletsPage {
    fn default() -> Self {
        Self {
            cartridge_open: false,
            view: View::Collection,
            caliber: String::new(),
            caliber_search: String::new(),
            editor_caliber_search: String::new(),
            curve_paste: String::new(),
            editing: None,
            blank: None,
            shell: None,
            blank_shell: None,
            shotgun_caliber: None,
            catalog_for: CatalogFor::Rifle,
            catalog_text: String::new(),
            catalog_kind: None,
            lead_free_only: false,
            levels: HashMap::new(),
            printed: None,
            engrave: true,
        }
    }
}

impl BulletsPage {
    #[cfg(target_arch = "wasm32")]
    /// Views open over the list on a phone: the editor.
    pub fn depth(&self) -> usize {
        usize::from(
            self.view == View::Collection && (self.editing.is_some() || self.shell.is_some()),
        ) + usize::from(self.cartridge_open)
    }

    /// Back to the list, dropping the open editor's unsaved changes.
    pub fn back(&mut self) {
        if std::mem::take(&mut self.cartridge_open) {
            return;
        }
        self.editing = None;
        self.shell = None;
    }

    /// The open editor has changes that aren't saved.
    pub fn unsaved(&self, data: &Data) -> bool {
        if let Some(shell) = &self.shell {
            return match data.shells.iter().find(|stored| stored.id == shell.id) {
                Some(stored) => stored != shell,
                None => self.blank_shell.as_ref() != Some(shell),
            };
        }
        let Some(bullet) = &self.editing else {
            return false;
        };
        match data.bullets.iter().find(|stored| stored.id == bullet.id) {
            Some(stored) => stored != bullet,
            None => self.blank.as_ref() != Some(bullet),
        }
    }

    pub fn show_caliber(&mut self, caliber: &str) {
        self.caliber = caliber.to_owned();
        self.shotgun_caliber = None;
        self.view = View::Collection;
    }

    /// The collection with the shells that fit a shotgun caliber alone.
    pub fn show_shells_for(&mut self, caliber: &str) {
        self.shotgun_caliber = Some(caliber.to_owned());
        self.catalog_for = CatalogFor::Shotgun;
        self.caliber.clear();
        self.view = View::Collection;
    }

    pub fn shell_saved(&mut self, shell: &Shell) {
        if self.shell.as_ref().is_some_and(|open| open.id == shell.id) {
            self.shell = Some(shell.clone());
        }
    }

    pub fn shell_deleted(&mut self, id: &str) {
        if self.shell.as_ref().is_some_and(|open| open.id == id) {
            self.shell = None;
        }
    }

    pub fn saved(&mut self, bullet: &Bullet) {
        if self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.id == bullet.id)
        {
            self.editing = Some(bullet.clone());
        }
    }

    pub fn deleted(&mut self, id: &str) {
        if self
            .editing
            .as_ref()
            .is_some_and(|editing| editing.id == id)
        {
            self.editing = None;
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui, data: &Data) -> Vec<Action> {
        let mut actions = Vec::new();
        let narrow = mobile::is_narrow(ui.ctx());
        egui::Panel::top("bullets-toolbar").show(ui, |ui| {
            // On a phone a row each for where, what kind and which caliber;
            // on a computer they share one.
            let rows = |ui: &mut egui::Ui, row: &mut dyn FnMut(&mut egui::Ui, usize)| {
                if narrow {
                    for index in 0..3 {
                        ui.horizontal(|ui| row(ui, index));
                    }
                } else {
                    ui.horizontal_wrapped(|ui| {
                        for index in 0..3 {
                            row(ui, index);
                        }
                    });
                }
            };
            rows(ui, &mut |ui, index| match index {
                0 => {
                    ui.selectable_value(&mut self.view, View::Collection, tr("My ammunition"));
                    ui.selectable_value(&mut self.view, View::Catalog, tr("Catalog"));
                }
                1 if self.view == View::Catalog => {
                    if !narrow {
                        ui.separator();
                    }
                    ui.selectable_value(&mut self.catalog_for, CatalogFor::Rifle, tr("Rifle"));
                    ui.selectable_value(&mut self.catalog_for, CatalogFor::Shotgun, tr("Shotgun"));
                }
                2 if self.view == View::Catalog => {
                    if !narrow {
                        ui.label(tr("Caliber"));
                    }
                    let catalog = Catalog::builtin();
                    // Whether the caliber has a cartridge or shell to show.
                    let drawn = match self.catalog_for {
                        CatalogFor::Rifle => {
                            if let Some(caliber) = caliber_picker(
                                ui,
                                "bullets-caliber",
                                &self.caliber,
                                &mut self.caliber_search,
                            ) {
                                self.caliber = caliber.key.clone();
                            }
                            catalog
                                .caliber(&self.caliber)
                                .is_some_and(|caliber| caliber.cartridge.is_some())
                        }
                        CatalogFor::Shotgun => {
                            let mut key = self.shotgun_caliber.clone().unwrap_or_default();
                            crate::widgets::shotgun_caliber_picker(ui, "shells-caliber", &mut key);
                            if !key.is_empty() {
                                self.shotgun_caliber = Some(key);
                            }
                            self.shotgun_caliber
                                .as_deref()
                                .and_then(|key| catalog.shotgun_caliber(key))
                                .is_some_and(|caliber| caliber.printed().is_some())
                        }
                    };
                    // On a phone the cartridge is a sheet away, from here:
                    // the page is the ammunition's.
                    if narrow && drawn {
                        let label = match self.catalog_for {
                            CatalogFor::Rifle => tr("Cartridge"),
                            CatalogFor::Shotgun => tr("Shell"),
                        };
                        if ui
                            .button(label)
                            .on_hover_text(tr("in 3D, its measurements, a file to print"))
                            .clicked()
                        {
                            self.cartridge_open = true;
                        }
                    }
                }
                _ => {}
            });
        });
        if !narrow || self.view != View::Catalog {
            self.cartridge_open = false;
        }
        match (self.view, self.catalog_for) {
            (View::Collection, _) => self.collection(ui, data, &mut actions),
            (View::Catalog, CatalogFor::Rifle) => self.catalog(ui, data),
            (View::Catalog, CatalogFor::Shotgun) => self.shell_catalog(ui, data),
        }
        actions
    }

    fn collection(&mut self, ui: &mut egui::Ui, data: &Data, actions: &mut Vec<Action>) {
        let context = &ui.ctx().clone();
        if mobile::is_narrow(context) {
            // On a phone: the list, or one bullet with a way back.
            egui::CentralPanel::default().show(ui, |ui| {
                if self.editing.is_none() && self.shell.is_none() {
                    self.collection_list(ui, data, true);
                } else if mobile::back_button(ui, tr("My ammunition")) {
                    actions.push(Action::Back);
                } else {
                    self.collection_editor(ui, data, actions);
                }
            });
            return;
        }
        egui::Panel::left("bullet-list")
            .resizable(true)
            .default_size(320.0)
            .show(ui, |ui| self.collection_list(ui, data, false));
        egui::CentralPanel::default().show(ui, |ui| self.collection_editor(ui, data, actions));
    }

    /// The hunter's bullets by caliber, with ways to add more. On a phone
    /// each is a big row.
    fn collection_list(&mut self, ui: &mut egui::Ui, data: &Data, phone: bool) {
        let palette = theme::palette(ui.ctx());
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(tr("+ Add from the catalog"))
                            .strong()
                            .color(palette.on_accent),
                    )
                    .fill(palette.accent),
                )
                .on_hover_text(tr(
                    "Factory ammunition and component bullets, with their data",
                ))
                .clicked()
            {
                self.view = View::Catalog;
            }
            if ui.button(tr("Add a bullet by hand")).clicked() {
                let caliber = Catalog::builtin().caliber(&self.caliber);
                let bullet = match caliber {
                    Some(caliber) => Bullet::new_manual(&caliber.key, caliber.bullet_diameter_mm),
                    None => Bullet::new_manual("", 0.0),
                };
                self.blank = Some(bullet.clone());
                self.shell = None;
                self.editing = Some(bullet);
            }
            if ui.button(tr("Add a shotgun shell")).clicked() {
                let shell = Shell::new(self.shotgun_caliber.as_deref().unwrap_or("12-70"));
                self.blank_shell = Some(shell.clone());
                self.editing = None;
                self.shell = Some(shell);
            }
        });
        let only = match &self.shotgun_caliber {
            Some(caliber) => Some(trf!(
                "shells for {}",
                crate::widgets::shotgun_caliber_name(caliber)
            )),
            None => (!self.caliber.is_empty()).then(|| caliber_name(&self.caliber)),
        };
        if let Some(only) = only {
            ui.horizontal_wrapped(|ui| {
                ui.weak(trf!("Showing {} only", only));
                if ui.small_button(tr("Show all")).clicked() {
                    self.caliber.clear();
                    self.shotgun_caliber = None;
                }
            });
        }
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut shown = 0;
            let mut heading = String::new();
            let mut bullets: Vec<&Bullet> = data
                .bullets
                .iter()
                .filter(|bullet| {
                    self.shotgun_caliber.is_none()
                        && (self.caliber.is_empty() || bullet.caliber == self.caliber)
                })
                .collect();
            bullets.sort_by_key(|bullet| caliber_name(&bullet.caliber));
            for bullet in bullets {
                let caliber = caliber_name(&bullet.caliber);
                if caliber != heading {
                    ui.add_space(4.0);
                    ui.strong(&caliber);
                    heading = caliber;
                }
                let selected = self
                    .editing
                    .as_ref()
                    .is_some_and(|editing| editing.id == bullet.id);
                let clicked = if phone {
                    let detail = match bullet.kind {
                        BulletKind::Factory => tr("Factory ammunition"),
                        BulletKind::Handload => tr("Handload"),
                    };
                    mobile::list_row(ui, &bullet.display_name(), detail, selected).clicked()
                } else {
                    crate::widgets::list_item(ui, &bullet.display_name(), "", selected).clicked()
                };
                if clicked {
                    self.shell = None;
                    self.editing = Some(bullet.clone());
                }
                shown += 1;
            }
            let mut shells: Vec<&Shell> = data
                .shells
                .iter()
                .filter(|shell| {
                    let gun = self
                        .shotgun_caliber
                        .as_deref()
                        .and_then(|key| Catalog::builtin().shotgun_caliber(key));
                    self.caliber.is_empty()
                        && gun.is_none_or(|gun| shell.caliber().is_some_and(|own| own.fits(gun)))
                })
                .collect();
            let order = |shell: &&Shell| {
                Catalog::builtin()
                    .shotgun_calibers
                    .iter()
                    .position(|caliber| caliber.key == shell.caliber)
            };
            shells.sort_by_key(order);
            for shell in shells {
                let caliber = crate::widgets::shotgun_caliber_name(&shell.caliber);
                if caliber != heading {
                    ui.add_space(4.0);
                    ui.strong(&caliber);
                    heading = caliber;
                }
                let selected = self.shell.as_ref().is_some_and(|open| open.id == shell.id);
                let clicked = if phone {
                    let detail = if shell.is_slug() {
                        tr("Slug")
                    } else {
                        tr("Shot")
                    };
                    mobile::list_row(ui, &shell.display_name(), detail, selected).clicked()
                } else {
                    crate::widgets::list_item(ui, &shell.display_name(), "", selected).clicked()
                };
                if clicked {
                    self.editing = None;
                    self.shell = Some(shell.clone());
                }
                shown += 1;
            }
            if shown == 0 {
                ui.weak(tr(
                    "No ammunition here yet. Add bullets from the catalog or by hand, or a \
                     shotgun shell.",
                ));
            }
        });
    }

    /// The open bullet's editor, with save, undo and delete.
    fn collection_editor(&mut self, ui: &mut egui::Ui, data: &Data, actions: &mut Vec<Action>) {
        if self.shell.is_some() {
            self.shell_editor(ui, data, actions);
            return;
        }
        let Some(bullet) = &mut self.editing else {
            crate::widgets::empty_state(
                ui,
                tr("Choose ammunition"),
                tr("Choose a bullet or shell, or add one."),
            );
            return;
        };
        let stored = data.bullets.iter().find(|stored| stored.id == bullet.id);
        let mut cancel = false;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.heading(match (stored, &bullet.catalog_id) {
                    (Some(_), _) => tr("Edit bullet"),
                    (None, Some(_)) => tr("New from catalog: check the data and save"),
                    (None, None) => tr("New bullet"),
                });
                ui.add_space(4.0);
                editor(
                    ui,
                    bullet,
                    &mut self.editor_caliber_search,
                    &mut self.curve_paste,
                    data.hunting,
                );
                ui.add_space(8.0);

                let problem = bullet.validate().err();
                let changed = stored != Some(&*bullet);
                ui.horizontal_wrapped(|ui| {
                    let save = ui.add_enabled(
                        problem.is_none() && changed,
                        crate::widgets::primary(ui, tr("Save")),
                    );
                    if save.clicked() {
                        actions.push(Action::SaveBullet(Box::new(bullet.clone())));
                    }
                    if let Some(stored) = stored {
                        if changed && ui.button(tr("Undo changes")).clicked() {
                            *bullet = stored.clone();
                        }
                        if delete_button(ui, tr("Delete")) {
                            actions.push(Action::DeleteBullet(stored.id.clone()));
                        }
                    } else if ui.button(tr("Cancel")).clicked() {
                        cancel = true;
                    }
                });
                if let Some(problem) = problem {
                    ui.colored_label(ui.visuals().warn_fg_color, problem);
                } else if changed {
                    ui.weak(tr("Unsaved changes"));
                }
                if let Some(source) = bullet
                    .catalog_id
                    .as_deref()
                    .and_then(|id| Catalog::builtin().bullet(id))
                {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        if source.data_attribution.is_some() {
                            ui.weak(tr("Copied from a separately licensed data collection."));
                        } else {
                            ui.weak(trf!(
                                "Copied from the catalog (data checked {}).",
                                source.verified_on
                            ));
                        }
                        ui.hyperlink_to(tr("Source"), &source.source_url)
                            .on_hover_text(&source.source_url);
                    });
                    if let Some(provenance) = source.bc_source {
                        ui.label(trf!("Catalog BC source: {}", bc_source_label(provenance)));
                    }
                    if !source.notes.is_empty() {
                        egui::CollapsingHeader::new(tr("Catalog source notes")).show(ui, |ui| {
                            ui.label(&source.notes);
                        });
                    }
                }
                if let Some(attribution) = &bullet.data_attribution {
                    ui.separator();
                    ui.label(&attribution.credit);
                    ui.horizontal_wrapped(|ui| {
                        ui.hyperlink_to(&attribution.license, &attribution.license_url);
                        ui.hyperlink_to(tr("Source"), &attribution.source_url);
                    });
                    egui::CollapsingHeader::new(tr("Data attribution")).show(ui, |ui| {
                        ui.label(&attribution.changes);
                        ui.weak(&attribution.source_revision);
                    });
                }
            });
        if cancel {
            self.editing = None;
        }
    }

    /// The open shell's editor, with save, undo and delete.
    fn shell_editor(&mut self, ui: &mut egui::Ui, data: &Data, actions: &mut Vec<Action>) {
        let Some(shell) = &mut self.shell else {
            return;
        };
        let stored = data.shells.iter().find(|stored| stored.id == shell.id);
        let mut cancel = false;
        egui::ScrollArea::vertical()
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.heading(if stored.is_some() {
                    tr("Edit shotgun shell")
                } else {
                    tr("New shotgun shell")
                });
                ui.add_space(4.0);
                crate::shotguns::shell_fields(ui, shell, data.country);
                ui.add_space(8.0);
                let problem = shell.validate().err();
                let changed = stored != Some(&*shell);
                ui.horizontal_wrapped(|ui| {
                    let save = ui.add_enabled(
                        problem.is_none() && changed,
                        crate::widgets::primary(ui, tr("Save")),
                    );
                    if save.clicked() {
                        actions.push(Action::SaveShell(Box::new(shell.clone())));
                    }
                    if let Some(stored) = stored {
                        if changed && ui.button(tr("Undo changes")).clicked() {
                            *shell = stored.clone();
                        }
                        if delete_button(ui, tr("Delete")) {
                            actions.push(Action::DeleteShell(stored.id.clone()));
                        }
                    } else if ui.button(tr("Cancel")).clicked() {
                        cancel = true;
                    }
                });
                if let Some(problem) = problem {
                    ui.colored_label(ui.visuals().warn_fg_color, problem);
                } else if changed {
                    ui.weak(tr("Unsaved changes"));
                }
                if let Some(source) = shell
                    .catalog_id
                    .as_deref()
                    .and_then(|id| Catalog::builtin().shell(id))
                {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.weak(trf!(
                            "Copied from the catalog (data checked {}).",
                            source.verified_on
                        ));
                        ui.hyperlink_to(tr("Source"), &source.source_url)
                            .on_hover_text(&source.source_url);
                    });
                    if !source.purpose.is_empty() {
                        ui.label(&source.purpose);
                    }
                    if !source.notes.is_empty() {
                        egui::CollapsingHeader::new(tr("Catalog source notes")).show(ui, |ui| {
                            ui.label(&source.notes);
                        });
                    }
                }
                let boards = data
                    .shotgun_loads
                    .iter()
                    .filter(|load| load.shell_id == shell.id && !load.patterns.is_empty())
                    .count();
                if stored.is_some() && boards > 0 {
                    ui.weak(trf!(
                        "Deleting it also deletes its pattern boards in {} guns.",
                        boards
                    ));
                }
            });
        if cancel {
            self.shell = None;
        }
    }

    /// The makers' shells that fit a shotgun caliber, to add to the
    /// collection.
    fn shell_catalog(&mut self, ui: &mut egui::Ui, data: &Data) {
        let catalog = Catalog::builtin();
        let u = units::prefs(ui.ctx());
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(caliber) = self
                .shotgun_caliber
                .as_deref()
                .and_then(|key| catalog.shotgun_caliber(key))
            else {
                ui.heading(tr("Choose a shotgun caliber"));
                ui.label(tr(
                    "The catalog shows the makers' shells that fit a gun of that caliber.",
                ));
                let mut own: Vec<&str> = data
                    .shotguns
                    .iter()
                    .map(|shotgun| shotgun.caliber.as_str())
                    .collect();
                own.sort_unstable();
                own.dedup();
                if !own.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Your shotguns:"));
                        for key in own {
                            if ui
                                .button(crate::widgets::shotgun_caliber_name(key))
                                .clicked()
                            {
                                self.shotgun_caliber = Some(key.to_owned());
                            }
                        }
                    });
                }
                return;
            };
            if let Some(printable) = caliber.printed() {
                // The shell in 3D with its printing under it, as for rifles.
                let (engrave, printed) = (&mut self.engrave, &mut self.printed);
                // On a phone the list comes first, as for rifles.
                let mut view = |ui: &mut egui::Ui| {
                let width = ui.available_width();
                crate::cartridge_drawing::with_3d(ui, printable.cartridge, width, 200.0, 110.0, "shell-catalog", |ui| {
                    ui.vertical_centered(|ui| {
                        ui.weak(format!("{} · {}", caliber.name, printable.cartridge.source));
                        if ui
                            .button(tr("Save for 3D printing (STL)"))
                            .on_hover_text(tr("The shell as large as its drawing allows, in millimetres, standing on its head"))
                            .clicked()
                        {
                            let (message, failed) = crate::cartridge3d::save_stl(printable, *engrave);
                            *printed = Some((caliber.key.clone(), message, failed));
                        }
                        ui.checkbox(engrave, tr("Cut the caliber's name into the side"));
                        if let Some((key, message, failed)) = &*printed
                            && *key == caliber.key
                        {
                            if *failed {
                                ui.colored_label(ui.visuals().error_fg_color, message);
                            } else {
                                ui.weak(message);
                            }
                        }
                    });
                });
                };
                if !mobile::is_narrow(ui.ctx()) {
                    view(ui);
                    ui.separator();
                } else if self.cartridge_open {
                    let shown = mobile::sheet(ui.ctx(), "catalog-shell", &caliber.name, view);
                    if shown.closed {
                        self.cartridge_open = false;
                    }
                }
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.catalog_text)
                        .hint_text(tr("Search maker or product")),
                );
                ui.checkbox(&mut self.lead_free_only, tr("Lead-free only"));
            });
            ui.weak(trf!(
                "Shells that fit a {} chamber: its own and shorter ones of the same gauge.",
                caliber.name
            ));
            ui.separator();
            let query = self.catalog_text.to_lowercase();
            let entries: Vec<&CatalogShell> = catalog
                .shells_for(caliber)
                .filter(|entry| !self.lead_free_only || !entry.to_collection().has_lead())
                .filter(|entry| {
                    query.is_empty()
                        || format!("{} {} {}", entry.manufacturer, entry.product, entry.purpose)
                            .to_lowercase()
                            .contains(&query)
                })
                .collect();
            if entries.is_empty() {
                ui.weak(trf!(
                    "Nothing in the catalog for {} with these filters.",
                    caliber.name
                ));
                return;
            }
            let mut chosen = None;
            if mobile::is_narrow(ui.ctx()) {
                // A row each on a phone, as for bullets.
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for entry in entries {
                            let owned = data.shells.iter().any(|shell| {
                                shell.catalog_id.as_deref() == Some(entry.id.as_str())
                            });
                            let mut facts = Vec::new();
                            if owned {
                                facts.push(tr("✔ added").to_owned());
                            }
                            match entry.payload {
                                Payload::Shot {
                                    material,
                                    pellet_mm,
                                    load_g,
                                } => {
                                    facts.push(tr_data(material.label()).to_owned());
                                    facts.push(format!(
                                        "{} · {pellet_mm:.2} mm",
                                        entry.size_label.as_deref().unwrap_or("–")
                                    ));
                                    facts.push(u.format(Quantity::BulletMass, load_g));
                                }
                                Payload::Slug { mass_g, .. } => {
                                    facts.push(tr("Slug").to_owned());
                                    facts.push(u.format(Quantity::BulletMass, mass_g));
                                }
                            }
                            facts.push(u.format(Quantity::Speed, entry.velocity_mps));
                            let title = format!(
                                "{} {} · {}/{}",
                                entry.manufacturer,
                                entry.product,
                                crate::widgets::shotgun_caliber_name(&entry.caliber)
                                    .split('/')
                                    .next()
                                    .unwrap_or_default(),
                                entry.length_mm
                            );
                            let row = mobile::list_row(ui, &title, &facts.join(" · "), owned);
                            if row.clicked() && !owned {
                                chosen = Some(entry);
                            }
                        }
                    });
            } else {
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Grid::new("shell-catalog")
                    .striped(true)
                    .spacing([12.0, 4.0])
                    .show(ui, |ui| {
                        for header in [
                            "",
                            tr("Maker"),
                            tr("Product"),
                            tr("Caliber"),
                            tr("Shot"),
                            tr("Size"),
                            tr("Load"),
                            tr("Velocity"),
                            tr("Wad"),
                            tr("Source"),
                        ] {
                            ui.strong(header);
                        }
                        ui.end_row();
                        for entry in entries {
                            let owned = data.shells.iter().any(|shell| {
                                shell.catalog_id.as_deref() == Some(entry.id.as_str())
                            });
                            if owned {
                                ui.weak(tr("✔ added"));
                            } else if ui.button(tr("Add")).clicked() {
                                chosen = Some(entry);
                            }
                            ui.label(&entry.manufacturer);
                            ui.label(&entry.product).on_hover_text(&entry.purpose);
                            ui.label(format!(
                                "{}/{}",
                                crate::widgets::shotgun_caliber_name(&entry.caliber)
                                    .split('/')
                                    .next()
                                    .unwrap_or_default(),
                                entry.length_mm
                            ));
                            match entry.payload {
                                Payload::Shot {
                                    material,
                                    pellet_mm,
                                    load_g,
                                } => {
                                    ui.label(tr_data(material.label()));
                                    ui.label(format!(
                                        "{} · {pellet_mm:.2} mm",
                                        entry.size_label.as_deref().unwrap_or("–")
                                    ));
                                    ui.label(u.format(Quantity::BulletMass, load_g));
                                }
                                Payload::Slug { mass_g, .. } => {
                                    ui.label(tr("Slug"));
                                    ui.label("–");
                                    ui.label(u.format(Quantity::BulletMass, mass_g));
                                }
                            }
                            ui.label(format!(
                                "{} {}",
                                u.format(Quantity::Speed, entry.velocity_mps),
                                match entry.velocity_at {
                                    VelocityAt::Muzzle => "V0",
                                    VelocityAt::V1 => "V1",
                                    VelocityAt::V2_5 => "V2.5",
                                    VelocityAt::ThreeFeet => "3 ft",
                                    VelocityAt::Observed => "OV",
                                }
                            ));
                            ui.label(entry.wad.as_deref().map_or("–", |wad| match wad {
                                "fibre" => tr("fibre"),
                                "plastic" => tr("plastic"),
                                "bio" => tr("bio"),
                                other => other,
                            }));
                            ui.hyperlink_to(tr("page"), &entry.source_url)
                                .on_hover_text(&entry.source_url);
                            ui.end_row();
                        }
                    });
            });
            }
            if let Some(entry) = chosen {
                let shell = entry.to_collection();
                // Only looked at, it isn't an unsaved change.
                self.blank_shell = Some(shell.clone());
                self.editing = None;
                self.shell = Some(shell);
                self.view = View::Collection;
            }
        });
    }

    fn catalog(&mut self, ui: &mut egui::Ui, data: &Data) {
        let context = &ui.ctx().clone();
        let catalog = Catalog::builtin();
        let u = units::prefs(context);
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(caliber) = catalog.caliber(&self.caliber) else {
                ui.heading(tr("Choose a caliber"));
                ui.label(tr("The catalog shows factory ammunition in that caliber and component bullets that fit it."));
                let mut own: Vec<&str> = data.rifles.iter().map(|rifle| rifle.caliber.as_str()).collect();
                own.dedup();
                if !own.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(tr("Your rifles:"));
                        for key in own {
                            if ui.button(caliber_name(key)).clicked() {
                                self.caliber = key.to_owned();
                            }
                        }
                    });
                }
                return;
            };

            if let Some(cartridge) = &caliber.cartridge {
                // The 3D view with its printing under it, the measurements beside.
                let (engrave, printed) = (&mut self.engrave, &mut self.printed);
                // On a phone the list comes first: the cartridge is one fold
                // away, or there would be no room left for the ammunition.
                let mut view = |ui: &mut egui::Ui| {
                let width = ui.available_width();
                crate::cartridge_drawing::with_3d(ui, cartridge, width, 200.0, 110.0, "catalog", |ui| {
                    ui.vertical_centered(|ui| {
                        ui.weak(match &cartridge.bullet {
                            Some(bullet) => format!("{} · {} · {}", caliber.name, bullet.name, cartridge.source),
                            None => format!("{} · {}", caliber.name, cartridge.source),
                        });
                        if ui
                            .button(tr("Save for 3D printing (STL)"))
                            .on_hover_text(tr("The case as large as its drawing allows, in millimetres, standing on its head: to try magazines and feeding"))
                            .clicked()
                        {
                            let (message, failed) = match caliber.printed() {
                                Some(printed) => crate::cartridge3d::save_stl(printed, *engrave),
                                None => (String::new(), true),
                            };
                            *printed = Some((caliber.key.clone(), message, failed));
                        }
                        ui.checkbox(engrave, tr("Cut the caliber's name into the side"))
                            .on_hover_text(tr("0.4 mm deep along the case's body, so printed dummies of similar calibers can be told apart"));
                        if let Some((key, message, failed)) = &*printed
                            && *key == caliber.key
                        {
                            if *failed {
                                ui.colored_label(ui.visuals().error_fg_color, message);
                            } else {
                                ui.weak(message);
                            }
                        }
                    });
                });
                };
                if !mobile::is_narrow(ui.ctx()) {
                    view(ui);
                    ui.separator();
                } else if self.cartridge_open {
                    let shown = mobile::sheet(context, "catalog-cartridge", &caliber.name, view);
                    if shown.closed {
                        self.cartridge_open = false;
                    }
                }
            }

            ui.horizontal_wrapped(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.catalog_text).hint_text(tr("Search maker or product")));
                ui.selectable_value(&mut self.catalog_kind, None, tr("All"));
                ui.selectable_value(&mut self.catalog_kind, Some(CatalogKind::Ammunition), tr("Factory ammunition"));
                ui.selectable_value(&mut self.catalog_kind, Some(CatalogKind::Component), tr("Component bullets"));
                ui.checkbox(&mut self.lead_free_only, tr("Lead-free only"));
            });
            ui.separator();

            let query = self.catalog_text.to_lowercase();
            let entries: Vec<&CatalogBullet> = catalog
                .bullets_for(caliber)
                .filter(|entry| self.catalog_kind.is_none_or(|kind| entry.kind == kind))
                .filter(|entry| !self.lead_free_only || entry.lead_free)
                .filter(|entry| {
                    query.is_empty()
                        || format!("{} {}", entry.manufacturer, entry.product).to_lowercase().contains(&query)
                })
                .collect();
            if entries.is_empty() {
                ui.weak(trf!("Nothing in the catalog for {} with these filters.", caliber.name));
                return;
            }
            let mut chosen = None;
            let country = data.country;
            let levels = &mut self.levels;
            if mobile::is_narrow(ui.ctx()) {
                // On a phone a row each, with what tells them apart under
                // the name: a table this wide would hide it off the screen.
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for entry in entries {
                            let owned = data.bullets.iter().any(|b| {
                                b.catalog_id.as_deref() == Some(entry.id.as_str())
                                    && b.caliber == caliber.key
                            });
                            let grains = entry.mass_gr.unwrap_or(entry.mass_g / GRAMS_PER_GRAIN);
                            let mut facts = vec![
                                match entry.kind {
                                    CatalogKind::Ammunition => tr("Factory").to_owned(),
                                    CatalogKind::Component => tr("Component").to_owned(),
                                },
                                format!("{:.1} g / {grains:.0} gr", entry.mass_g),
                            ];
                            if let Some(velocity) = entry.muzzle_velocity_mps {
                                facts.push(u.format(Quantity::Speed, velocity));
                            }
                            if let Some(country) = country {
                                let level = *levels
                                    .entry((entry.id.clone(), caliber.key.clone(), country))
                                    .or_insert_with(|| {
                                        ballistics_shot::level_of(
                                            &entry.to_collection(caliber),
                                            country,
                                        )
                                    });
                                if let Some(level) = level {
                                    facts.push(trf!("{} class", country.code()) + &format!(" {level}"));
                                }
                            }
                            if entry.lead_free {
                                facts.push(tr("lead-free").to_owned());
                            }
                            if owned {
                                facts.insert(0, tr("✔ added").to_owned());
                            }
                            let title = format!("{} {}", entry.manufacturer, entry.product);
                            let row = mobile::list_row(ui, &title, &facts.join(" · "), owned);
                            if row.clicked() && !owned {
                                chosen = Some(entry);
                            }
                        }
                    });
            } else {
            egui::ScrollArea::both().show(ui, |ui| {
                egui::Grid::new("catalog").striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                    let class = country.map(|country| trf!("{} class", country.code()));
                    for header in ["", tr("Maker"), tr("Product"), tr("Type"), tr("Mass"), "BC G1", "BC G7", tr("Velocity")] {
                        ui.strong(header);
                    }
                    if let Some(class) = &class {
                        ui.strong(class).on_hover_text(
                            country.map_or(String::new(), |country| crate::i18n::rules_help(country.rules())),
                        );
                    }
                    for header in [tr("Construction"), "", tr("Source")] {
                        ui.strong(header);
                    }
                    ui.end_row();
                    for entry in entries {
                        let owned = data.bullets.iter().any(|b| {
                            b.catalog_id.as_deref() == Some(entry.id.as_str()) && b.caliber == caliber.key
                        });
                        if owned {
                            ui.weak(tr("✔ added"));
                        } else if ui.button(tr("Add")).clicked() {
                            chosen = Some(entry);
                        }
                        ui.label(&entry.manufacturer);
                        ui.vertical(|ui| {
                            ui.label(&entry.product);
                            if let Some(provenance) = entry.bc_source {
                                ui.small(trf!("BC source: {}", bc_source_label(provenance)))
                                    .on_hover_text(&entry.notes);
                            }
                            if let Some(attribution) = &entry.data_attribution {
                                ui.hyperlink_to(&attribution.license, &attribution.license_url)
                                    .on_hover_text(&attribution.credit);
                            }
                        });
                        ui.label(match entry.kind {
                            CatalogKind::Ammunition => tr("Factory"),
                            CatalogKind::Component => tr("Component"),
                        });
                        let grains = entry.mass_gr.unwrap_or(entry.mass_g / GRAMS_PER_GRAIN);
                        ui.label(format!("{:.1} g / {grains:.0} gr", entry.mass_g));
                        ui.label(entry.bc_g1.map_or("–".to_owned(), |bc| format!("{bc:.3}")));
                        ui.label(entry.bc_g7.map_or("–".to_owned(), |bc| format!("{bc:.3}")));
                        ui.label(match (entry.kind, entry.muzzle_velocity_mps) {
                            (_, Some(velocity)) => u.format(Quantity::Speed, velocity),
                            (CatalogKind::Ammunition, None) => "–".to_owned(),
                            (CatalogKind::Component, None) => tr("your load").to_owned(),
                        });
                        if let Some(country) = country {
                            let level = *levels
                                .entry((entry.id.clone(), caliber.key.clone(), country))
                                .or_insert_with(|| {
                                    ballistics_shot::level_of(&entry.to_collection(caliber), country)
                                });
                            ui.label(match level {
                                Some(level) => level.to_string(),
                                None if entry.muzzle_velocity_mps.is_none() => "–".to_owned(),
                                None => tr("none").to_owned(),
                            })
                            .on_hover_text(match level {
                                Some(level) => trf!(
                                    "Meets {} out of a typical barrel; the load and barrel decide",
                                    crate::i18n::level_name(country.rules(), level).to_lowercase()
                                ),
                                None => tr("No level known").to_owned(),
                            });
                        }
                        ui.label(tr_data(entry.construction.label()));
                        ui.label(if entry.lead_free { tr("lead-free") } else { "" });
                        ui.hyperlink_to(tr("page"), &entry.source_url).on_hover_text(&entry.source_url);
                        ui.end_row();
                    }
                });
            });
            }
            if let Some(entry) = chosen {
                let bullet = entry.to_collection(caliber);
                // Only looked at, it isn't an unsaved change.
                self.blank = Some(bullet.clone());
                self.editing = Some(bullet);
                self.view = View::Collection;
            }
        });
    }
}

fn bc_source_label(source: BcSource) -> &'static str {
    match source {
        BcSource::Estimated => tr("Estimated from published velocities"),
        BcSource::UserSupplied => tr("User supplied"),
        BcSource::Borrowed => tr("Borrowed from another bullet (provisional)"),
        BcSource::Retailer => tr("Retailer published"),
    }
}

fn editor(
    ui: &mut egui::Ui,
    bullet: &mut Bullet,
    caliber_search: &mut String,
    curve_paste: &mut String,
    hunting: bool,
) {
    let u = units::prefs(ui.ctx());
    grid(ui, "bullet-editor", |ui| {
        text(ui, tr("Manufacturer"), &mut bullet.manufacturer);
        text(ui, tr("Name"), &mut bullet.name);
        ui.label(tr("Type"));
        ui.horizontal(|ui| {
            ui.selectable_value(
                &mut bullet.kind,
                BulletKind::Factory,
                tr("Factory ammunition"),
            );
            ui.selectable_value(&mut bullet.kind, BulletKind::Handload, tr("Handload"));
        });
        ui.end_row();
        ui.label(tr("Loaded in"));
        if let Some(caliber) = caliber_picker(ui, "bullet-caliber", &bullet.caliber, caliber_search)
        {
            bullet.caliber = caliber.key.clone();
            bullet.diameter_mm = caliber.bullet_diameter_mm;
        }
        ui.end_row();
        quantity(
            ui,
            tr("Diameter"),
            &mut bullet.diameter_mm,
            Quantity::BulletDiameter,
            1.0..=16.0,
            0.01,
        );
        quantity(
            ui,
            tr("Mass"),
            &mut bullet.mass_g,
            Quantity::BulletMass,
            0.1..=100.0,
            0.05,
        );
        optional_quantity(
            ui,
            tr("Length"),
            &mut bullet.length_mm,
            30.0,
            Quantity::BulletLength,
            5.0..=80.0,
            0.1,
        );
        quantity(
            ui,
            tr("Muzzle velocity"),
            &mut bullet.muzzle_velocity_mps,
            Quantity::Speed,
            0.0..=1600.0,
            1.0,
        );
    });
    // Rifle loads run from about 300 m/s (subsonic) to 1300 (.204 Ruger);
    // outside that, the number was most likely typed in the wrong unit.
    let velocity = bullet.muzzle_velocity_mps;
    // 0 is a new bullet's "not entered yet", which the form already says.
    if velocity > 0.0 && !(250.0..=1300.0).contains(&velocity) {
        let shown = units::prefs(ui.ctx()).format(Quantity::Speed, velocity);
        ui.colored_label(
            ui.visuals().warn_fg_color,
            if velocity > 1300.0 {
                trf!(
                    "{} is faster than any rifle load: check the number and unit.",
                    shown
                )
            } else {
                trf!(
                    "{} is slower than any rifle load: check the number and unit.",
                    shown
                )
            },
        );
    }
    if bullet.length_mm.is_none() {
        ui.weak(tr(
            "Without a length, stability, spin drift and aerodynamic jump are skipped.",
        ));
    }
    ui.add_space(4.0);

    let drag = match bullet.drag_model {
        BcModel::Custom => trf!("own drag curve, {} points", bullet.drag_curve.len()),
        model => {
            let bc = bullet
                .ballistic_coefficient()
                .map_or(tr("no BC").to_owned(), |bc| format!("{bc:.3}"));
            if bullet.bc_bands.is_empty() {
                format!("{model:?} {bc}")
            } else {
                trf!(
                    "{} {}, {} bands",
                    format!("{model:?}"),
                    bc,
                    bullet.bc_bands.len()
                )
            }
        }
    };
    fold(ui, "bullet-drag", tr("Drag model"), &drag, |ui| {
        grid(ui, "bullet-drag-grid", |ui| {
            optional_number(ui, "BC G1", &mut bullet.bc_g1, 0.4, 0.05..=1.2, 0.001, "");
            optional_number(ui, "BC G7", &mut bullet.bc_g7, 0.2, 0.05..=1.2, 0.001, "");
            ui.label(tr("Calculate with"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut bullet.drag_model, BcModel::G1, "G1");
                ui.selectable_value(&mut bullet.drag_model, BcModel::G7, "G7");
                ui.selectable_value(
                    &mut bullet.drag_model,
                    BcModel::Custom,
                    tr("Own drag curve"),
                );
            });
            ui.end_row();
            if bullet.drag_model == BcModel::Custom {
                drag_curve_rows(ui, bullet, curve_paste);
            } else {
                bc_band_rows(ui, bullet);
            }
        });
    });
    let velocity = trf!(
        "measured at {} · {}",
        u.format(Quantity::Temperature, bullet.velocity_temperature_c),
        u.format(Quantity::Sensitivity, bullet.velocity_per_degree)
    );
    fold(
        ui,
        "bullet-velocity",
        tr("Velocity details"),
        &velocity,
        |ui| {
            grid(ui, "bullet-velocity-grid", |ui| {
                quantity(
                    ui,
                    tr("Measured at"),
                    &mut bullet.velocity_temperature_c,
                    Quantity::Temperature,
                    -40.0..=50.0,
                    0.5,
                );
                quantity(
                    ui,
                    tr("Temperature sensitivity"),
                    &mut bullet.velocity_per_degree,
                    Quantity::Sensitivity,
                    0.0..=3.0,
                    0.05,
                );
                optional_quantity(
                    ui,
                    tr("Test barrel"),
                    &mut bullet.test_barrel_mm,
                    610.0,
                    Quantity::BarrelLength,
                    200.0..=1000.0,
                    1.0,
                );
            });
            ui.weak(trf!(
                "A typical {} is filled in; measure your own for cold-weather accuracy.",
                u.format(Quantity::Sensitivity, 0.5)
            ));
            if bullet.test_barrel_mm.is_some() {
                ui.weak(tr(
                    "The velocity is used as given: a test barrel longer or shorter than \
                     yours isn't corrected for. Add the velocity measured in your rifle \
                     under the rifle's Loads.",
                ));
            }
        },
    );
    let construction = |ui: &mut egui::Ui, bullet: &mut Bullet| {
        grid(ui, "bullet-construction", |ui| {
            ui.label(tr("Construction"));
            egui::ComboBox::from_id_salt("construction")
                .selected_text(tr_data(bullet.construction.label()))
                .show_ui(ui, |ui| {
                    for construction in Construction::ALL {
                        ui.selectable_value(
                            &mut bullet.construction,
                            construction,
                            tr_data(construction.label()),
                        );
                    }
                });
            ui.end_row();
            ui.label(tr("Lead-free"));
            ui.checkbox(&mut bullet.lead_free, "");
            ui.end_row();
            optional_quantity(
                ui,
                tr("Min. expansion velocity"),
                &mut bullet.min_expansion_mps,
                550.0,
                Quantity::Speed,
                100.0..=900.0,
                5.0,
            );
        });
    };
    if hunting {
        // They decide the legal class: always in view for a hunter.
        ui.add_space(4.0);
        construction(ui, bullet);
    } else {
        fold(
            ui,
            "bullet-construction-fold",
            tr("Construction"),
            tr_data(bullet.construction.label()),
            |ui| construction(ui, bullet),
        );
    }
    if bullet.kind == BulletKind::Handload {
        recipe(ui, bullet, &u);
    }
    let notes = bullet.notes.lines().next().unwrap_or_default().to_owned();
    fold(
        ui,
        "bullet-notes",
        tr("Notes"),
        &crate::calculator::shortened(&notes, 50),
        |ui| {
            ui.text_edit_multiline(&mut bullet.notes);
        },
    );
}

/// "41.3 gr H4350 · CBTO 56.10 mm": a handload's recipe in one line.
pub fn recipe_summary(recipe: &ballistics_store::Recipe, u: &units::UnitPrefs) -> String {
    let mut parts = Vec::new();
    let powder = recipe.powder.trim();
    match (recipe.charge_g, powder.is_empty()) {
        (Some(charge), false) => parts.push(format!(
            "{} {powder}",
            u.format(Quantity::PowderCharge, charge)
        )),
        (Some(charge), true) => parts.push(u.format(Quantity::PowderCharge, charge)),
        (None, false) => parts.push(powder.to_owned()),
        (None, true) => {}
    }
    if let Some(cbto) = recipe.cbto_mm {
        parts.push(format!("CBTO {}", u.format(Quantity::BulletLength, cbto)));
    } else if let Some(coal) = recipe.coal_mm {
        parts.push(format!("COAL {}", u.format(Quantity::BulletLength, coal)));
    }
    parts.join(" · ")
}

/// How a handload is put together: powder and charge, primer, brass and
/// the cartridge's lengths.
fn recipe(ui: &mut egui::Ui, bullet: &mut Bullet, u: &units::UnitPrefs) {
    let summary = bullet
        .recipe
        .as_ref()
        .map(|recipe| recipe_summary(recipe, u))
        .unwrap_or_default();
    fold(ui, "bullet-recipe", tr("Recipe"), &summary, |ui| {
        let recipe = bullet.recipe.get_or_insert_with(Default::default);
        grid(ui, "bullet-recipe-grid", |ui| {
            text(ui, tr("Powder"), &mut recipe.powder);
            optional_quantity(
                ui,
                tr("Charge"),
                &mut recipe.charge_g,
                2.5,
                Quantity::PowderCharge,
                0.01..=30.0,
                0.005,
            );
            text(ui, tr("Primer"), &mut recipe.primer);
            text(ui, tr("Brass"), &mut recipe.brass);
            optional_quantity(
                ui,
                tr("COAL"),
                &mut recipe.coal_mm,
                70.0,
                Quantity::BulletLength,
                5.0..=200.0,
                0.01,
            );
            optional_quantity(
                ui,
                tr("CBTO"),
                &mut recipe.cbto_mm,
                55.0,
                Quantity::BulletLength,
                5.0..=200.0,
                0.01,
            );
        });
        ui.weak(tr(
            "COAL: cartridge overall length. CBTO: case base to the bullet's ogive, which sets \
             the jump to the rifling.",
        ));
        ui.label(tr("Recipe notes"));
        ui.text_edit_multiline(&mut recipe.notes);
        if *recipe == ballistics_store::Recipe::default() {
            bullet.recipe = None;
        }
    });
}

/// Optional BCs by velocity for the selected drag model, as some makers
/// publish them. They replace the single BC in the calculation.
fn bc_band_rows(ui: &mut egui::Ui, bullet: &mut Bullet) {
    ui.label(tr("BC by velocity"));
    ui.vertical(|ui| {
        let mut remove = None;
        for (index, band) in bullet.bc_bands.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add(
                    NumberField::new(&mut band.bc)
                        .range(0.05..=1.2)
                        .speed(0.001)
                        .prefix("BC "),
                );
                ui.label(tr("at"));
                units::drag(
                    ui,
                    &mut band.velocity_mps,
                    Quantity::Speed,
                    50.0..=1500.0,
                    1.0,
                );
                if ui.small_button("✖").on_hover_text(tr("Remove")).clicked() {
                    remove = Some(index);
                }
            });
        }
        if let Some(index) = remove {
            bullet.bc_bands.remove(index);
        }
        if bullet.bc_bands.len() < 5 && ui.small_button(tr("+ Add band")).clicked() {
            let bc = bullet.ballistic_coefficient().unwrap_or(0.4);
            let velocity_mps = bullet
                .bc_bands
                .last()
                .map_or(bullet.muzzle_velocity_mps.max(300.0), |band| {
                    (band.velocity_mps - 100.0).max(100.0)
                })
                .round();
            bullet.bc_bands.push(BcBand { velocity_mps, bc });
        }
        if bullet.bc_bands.is_empty() {
            ui.weak(tr("none: one BC for all velocities"));
        } else {
            ui.weak(tr(
                "Each BC applies at its speed and is blended in between. For a maker's \
                 bands, such as \"above 2600 ft/s\", enter each BC at the middle of its band.",
            ));
        }
    });
    ui.end_row();
}

/// The bullet's own drag curve: a plot, the points, and a box to paste a
/// whole table (for example a maker's Doppler-radar data).
fn drag_curve_rows(ui: &mut egui::Ui, bullet: &mut Bullet, paste: &mut String) {
    ui.label(tr("Drag curve"));
    ui.vertical(|ui| {
        ui.weak(trf!(
            "{} points. With its own curve the bullet needs no BC: mass and diameter are used instead.",
            bullet.drag_curve.len()
        ));
        if bullet.drag_curve.len() >= 2 {
            let points: PlotPoints<'_> = bullet.drag_curve.iter().map(|point| [point.mach, point.cd]).collect();
            let accent = theme::palette(ui.ctx()).accent;
            Plot::new("drag-curve")
                .height(140.0)
                .width(360.0)
                .allow_drag(false)
                .allow_zoom(false)
                .allow_scroll(false)
                .allow_boxed_zoom(false)
                .x_axis_label("Mach")
                .y_axis_label("Cd")
                .show(ui, |plot_ui| plot_ui.line(Line::new("Cd", points).color(accent)));
        }
        egui::CollapsingHeader::new(tr("Points")).id_salt("drag-curve-points").show(ui, |ui| {
            egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                let mut remove = None;
                for (index, point) in bullet.drag_curve.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add(NumberField::new(&mut point.mach).range(0.0..=10.0).speed(0.005).prefix("Mach "));
                        ui.add(NumberField::new(&mut point.cd).range(0.001..=2.999).speed(0.001).prefix("Cd "));
                        if ui.small_button("✖").on_hover_text(tr("Remove")).clicked() {
                            remove = Some(index);
                        }
                    });
                }
                if let Some(index) = remove {
                    bullet.drag_curve.remove(index);
                }
            });
            if ui.small_button(tr("+ Add point")).clicked() {
                let mach = bullet.drag_curve.last().map_or(0.5, |point| point.mach + 0.1);
                let cd = bullet.drag_curve.last().map_or(0.3, |point| point.cd);
                bullet.drag_curve.push(DragPoint { mach, cd });
            }
        });
        egui::CollapsingHeader::new(tr("Paste a table")).id_salt("drag-curve-paste").show(ui, |ui| {
            ui.weak(tr("One point per line: Mach and drag coefficient, separated by spaces, tabs, commas or semicolons."));
            ui.add(egui::TextEdit::multiline(paste).desired_rows(6).hint_text("0.50 0.231\n0.80 0.238\n1.00 0.392"));
            ui.horizontal(|ui| match parse_drag_curve(paste) {
                Ok(points) => {
                    if ui.button(trf!("Use these {} points", points.len())).clicked() {
                        bullet.drag_curve = points;
                        paste.clear();
                    }
                }
                Err(problem) if !paste.trim().is_empty() => {
                    ui.colored_label(ui.visuals().warn_fg_color, problem);
                }
                Err(_) => {}
            });
        });
    });
    ui.end_row();
}

/// Reads "Mach Cd" pairs, one per line. Lines that don't start with two
/// numbers (headers, comments) are skipped. Decimal commas are understood
/// when the columns are separated by spaces, tabs or semicolons.
fn parse_drag_curve(text: &str) -> Result<Vec<DragPoint>, String> {
    let mut points = Vec::new();
    for line in text.lines() {
        let fields: Vec<&str> = line
            .split(|c: char| c.is_whitespace() || c == ';')
            .filter(|f| !f.is_empty())
            .collect();
        let fields: Vec<String> = if fields.len() >= 2 {
            fields.iter().map(|field| field.replace(',', ".")).collect()
        } else {
            line.split(',')
                .map(|field| field.trim().to_owned())
                .collect()
        };
        let numbers: Vec<f64> = fields
            .iter()
            .take(2)
            .filter_map(|field| field.parse().ok())
            .collect();
        if let [mach, cd] = numbers[..] {
            points.push(DragPoint { mach, cd });
        }
    }
    if points.len() < 2 {
        return Err(tr("Found fewer than two points.").to_owned());
    }
    points.sort_by(|a, b| a.mach.total_cmp(&b.mach));
    if points.windows(2).any(|pair| pair[0].mach == pair[1].mach) {
        return Err(tr("Two points have the same Mach number.").to_owned());
    }
    if points
        .iter()
        .any(|point| !(0.0..=10.0).contains(&point.mach) || !(point.cd > 0.0 && point.cd < 3.0))
    {
        return Err(tr("Mach must be 0–10 and the drag coefficient between 0 and 3.").to_owned());
    }
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pasted_drag_tables_are_read_in_common_formats() {
        let spaces = "Mach Cd\n0.50 0.231\n1.00 0.392\n0.80 0.238\n";
        let points = parse_drag_curve(spaces).unwrap();
        assert_eq!(
            points.iter().map(|p| p.mach).collect::<Vec<_>>(),
            [0.5, 0.8, 1.0]
        );
        let csv = "mach,cd\n0.5,0.231\n1.0,0.392";
        assert_eq!(parse_drag_curve(csv).unwrap().len(), 2);
        let european = "0,5;0,231\n1,0;0,392";
        assert_eq!(
            parse_drag_curve(european).unwrap()[1],
            DragPoint {
                mach: 1.0,
                cd: 0.392
            }
        );
        assert!(parse_drag_curve("0.5 0.2").is_err());
        assert!(parse_drag_curve("0.5 0.2\n0.5 0.3").is_err());
        assert!(parse_drag_curve("0.5 0.2\n1.0 7.0").is_err());
    }
}
