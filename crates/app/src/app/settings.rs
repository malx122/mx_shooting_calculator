//! Settings: everything that isn't a place. The look, units and language;
//! hunting rules; sync and the watch; backups; what's new. One page, in
//! sections, the same on a phone and a computer.

use eframe::egui::{self, RichText};

use super::{Action, App, MenuSheet, Page, Purpose, flag_in_row};
use crate::i18n::{self, Language, tr, trf};
use crate::mobile;
use crate::theme::{self, ThemeChoice};

/// How wide the settings are at most: a column, not a stretched page.
const COLUMN: f32 = 560.0;

/// What a row asked for, done once the page is drawn.
enum Choice {
    Sheet(MenuSheet),
    Look(ThemeChoice),
    Sync,
    Import,
    Export,
    ExportWithPhotos,
    Demo,
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Install,
}

impl App {
    pub(super) fn settings_page(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        let narrow = mobile::is_narrow(&context);
        let mut choice = None;
        let mut back = false;
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(COLUMN.min(ui.available_width()));
                    if narrow {
                        back = mobile::back_button(ui, self.before_settings.name());
                    }
                    ui.heading(Page::Settings.name());
                    choice = self.settings_rows(ui);
                    ui.add_space(24.0);
                });
        });
        if back {
            self.toggle_settings();
        }
        match choice {
            Some(Choice::Sheet(sheet)) => self.menu = Some(sheet),
            Some(Choice::Look(look)) => self.set_theme(&context, look),
            Some(Choice::Sync) => self.open_sync(),
            Some(Choice::Import) => self.import(&context),
            Some(Choice::Export) => self.export(),
            Some(Choice::ExportWithPhotos) => self.export_with_photos(&context),
            Some(Choice::Demo) => self.apply(Action::LoadDemo),
            Some(Choice::Install) => {
                #[cfg(target_arch = "wasm32")]
                if crate::web::install_state() == crate::web::Install::Prompt {
                    crate::web::prompt_install();
                    return;
                }
                self.menu = Some(MenuSheet::Install);
            }
            None => {}
        }
    }

    fn settings_rows(&mut self, ui: &mut egui::Ui) -> Option<Choice> {
        let mut choice = None;

        section(ui, tr("Look"));
        let mut look = self.theme;
        if crate::widgets::segments(
            ui,
            &mut look,
            &ThemeChoice::ALL.map(|choice| (choice, choice.short_name())),
        ) {
            choice = Some(Choice::Look(look));
        }
        ui.weak(self.theme.detail());

        section(ui, tr("Units and language"));
        pick(
            ui,
            &mut choice,
            tr("Units"),
            tr("Metric or imperial, per quantity"),
            Choice::Sheet(MenuSheet::Units),
        );
        let language = self.language.map_or(tr("System"), Language::own_name);
        pick(
            ui,
            &mut choice,
            tr("Language"),
            language,
            Choice::Sheet(MenuSheet::Language),
        );

        section(ui, tr("Hunting"));
        let purpose = self.purpose.unwrap_or(Purpose::Hunting);
        pick(
            ui,
            &mut choice,
            tr("Use for"),
            purpose.name(),
            Choice::Sheet(MenuSheet::Purpose),
        );
        if self.hunting() {
            let detail = self
                .country
                .map_or(tr("None: no legal checks"), i18n::country_name);
            let rules = mobile::list_row(ui, tr("Hunting rules"), detail, false);
            if let Some(country) = self.country {
                flag_in_row(ui, &rules, country);
            }
            if rules.clicked() {
                choice = Some(Choice::Sheet(MenuSheet::Country));
            }
        }

        section(ui, tr("Your devices"));
        let status = self.sync.status(ui.ctx().input(|input| input.time));
        pick(ui, &mut choice, tr("Sync"), &status, Choice::Sync);
        pick(
            ui,
            &mut choice,
            tr("Garmin watch"),
            self.watch.short_status(),
            Choice::Sheet(MenuSheet::Watch),
        );
        #[cfg(target_arch = "wasm32")]
        if crate::web::install_state() != crate::web::Install::Installed {
            pick(
                ui,
                &mut choice,
                tr("Install on home screen"),
                tr("Opens like an app and works offline"),
                Choice::Install,
            );
        }

        section(ui, tr("Your data"));
        pick(
            ui,
            &mut choice,
            tr("Import backup…"),
            tr("From this app or Strelok Pro"),
            Choice::Import,
        );
        pick(
            ui,
            &mut choice,
            tr("Export backup"),
            tr("Your rifles, bullets, scopes, targets and shots"),
            Choice::Export,
        );
        pick(
            ui,
            &mut choice,
            tr("Export backup with photos"),
            tr("The backup and your groups' photos, as one ZIP"),
            Choice::ExportWithPhotos,
        );
        pick(
            ui,
            &mut choice,
            tr("Groups as CSV"),
            tr("For a spreadsheet: per group or per shot"),
            Choice::Sheet(MenuSheet::GroupsCsv),
        );
        pick(
            ui,
            &mut choice,
            tr("Load demo data"),
            tr("Three rifles with bullets, a scope, a target and groups"),
            Choice::Demo,
        );

        section(ui, tr("About"));
        let news = if self.news_unseen {
            trf!("New in version {}", crate::VERSION)
        } else {
            trf!("Version {} and earlier", crate::VERSION)
        };
        let whats_new = mobile::list_row(ui, tr("What's new"), &news, false);
        if self.news_unseen {
            let palette = theme::palette(ui.ctx());
            ui.painter().circle_filled(
                egui::pos2(whats_new.rect.right() - 40.0, whats_new.rect.center().y),
                4.0,
                palette.accent,
            );
        }
        if whats_new.clicked() {
            choice = Some(Choice::Sheet(MenuSheet::WhatsNew));
        }
        #[cfg(not(target_arch = "wasm32"))]
        pick(
            ui,
            &mut choice,
            tr("Updates"),
            if self.check_updates {
                tr("Checked when the app starts")
            } else {
                tr("Off")
            },
            Choice::Sheet(MenuSheet::Updates),
        );
        pick(
            ui,
            &mut choice,
            crate::APP_NAME,
            &version_text(),
            Choice::Sheet(MenuSheet::About),
        );
        choice
    }
}

/// A row that asks for `then` when tapped.
fn pick(ui: &mut egui::Ui, choice: &mut Option<Choice>, title: &str, detail: &str, then: Choice) {
    if mobile::list_row(ui, title, detail, false).clicked() {
        *choice = Some(then);
    }
}

/// A section's heading in Settings.
fn section(ui: &mut egui::Ui, title: &str) {
    ui.add_space(14.0);
    ui.label(
        RichText::new(title)
            .size(if mobile::is_narrow(ui.ctx()) {
                14.0
            } else {
                12.0
            })
            .color(theme::palette(ui.ctx()).text_muted),
    );
}

fn version_text() -> String {
    if crate::COMMIT.is_empty() {
        trf!("Version {}", crate::VERSION)
    } else {
        trf!("Version {} ({})", crate::VERSION, crate::COMMIT)
    }
}

/// What the app is, its licence and whose data it carries.
pub(super) fn about(ui: &mut egui::Ui) {
    ui.label(RichText::new(crate::APP_NAME).strong().size(16.0));
    ui.label(version_text());
    ui.add_space(4.0);
    ui.label(tr("Free software under the MIT or Apache-2.0 licence."));
    egui::CollapsingHeader::new(tr("Catalog data attribution")).show(ui, |ui| {
        ui.label(ballistics_store::catalog::CHAMBERSIM_DATA_NOTICE);
        ui.hyperlink_to(
            "ChamberSim Reloaded project database",
            "https://github.com/Schildkroet/ChamberSim-Reloaded",
        );
        ui.hyperlink_to(
            "CC BY-SA 4.0",
            "https://creativecommons.org/licenses/by-sa/4.0/",
        );
    });
    ui.weak(tr(
        "Your rifles, bullets, targets and shot log stay on this device, and on your other \
         devices if you sync them.",
    ));
}
