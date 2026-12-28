//! The application shell: navigation, the cached copy of the database, and
//! applying what the pages ask for. Pages never touch the store directly;
//! they return `Action`s, which keeps them easy to reuse on mobile.

use std::collections::HashMap;
use std::rc::Rc;

use ballistics_store::{
    Bullet, Catalog, Country, Group, GroupView, GroupsData, PLAIN_CROSSHAIR, Pending, Photo,
    PhotoStore, Reticle, Rifle, RifleLoad, RoundLogEntry, Scope, Shell, Shot, Shotgun, ShotgunLoad,
    Store, StoreError, Target, UserScope,
};
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use crate::bullets::BulletsPage;
use crate::calculator::{CalculatorPage, Inputs};
use crate::cards::{CardSettings, CardsPage};
use crate::compare::ComparePage;
use crate::groups::rounds::RoundSync;
use crate::groups::{GroupSave, GroupSettings, GroupsPage};
use crate::i18n::{self, Language, tr, trf};
use crate::import::{self, Decision, ImportPreview};
use crate::mobile;
use crate::rifles::RiflesPage;
use crate::sessions::SessionsPage;
use crate::shot_log::ShotLogPage;
use crate::sync::{self, Sync};
use crate::targets::TargetsPage;
use crate::theme::{self, ThemeChoice};
use crate::units::{self, UnitPrefs};

mod navigation;
mod palette;
mod settings;
mod undo;

use undo::Undo;

const CALCULATOR_SETTINGS: &str = "calculator";
/// The card choices and the hunter's stands.
const CARD_SETTINGS: &str = "cards";
/// Whose hunting rules to check: a country, or `null` for none. Absent
/// until the hunter chooses; until then the device's clock and language
/// decide.
const COUNTRY_SETTING: &str = "country";
/// The language the app is shown in, or `null` for the device's.
pub(crate) const LANGUAGE_SETTING: &str = "language";
/// What the app is used for: hunting or target shooting. Absent until the
/// hunter chooses; hunting until then.
const PURPOSE_SETTING: &str = "purpose";
/// The version whose news the hunter has seen, to mark What's new after an
/// update.
const SEEN_VERSION: &str = "seen_version";
/// Dark, Sun or the device's theme.
const THEME_SETTING: &str = "theme";
/// After how many rounds each rifle is due a clean, by rifle id.
const CLEAN_AFTER_SETTING: &str = "clean_after";
const UNIT_SETTINGS: &str = "units";

/// What the app is used for. Target shooting leaves out everything about
/// hunting: ethical limits, legal ammunition, seasons and shooting light.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Purpose {
    Hunting,
    Shooting,
}

impl Purpose {
    pub fn name(self) -> &'static str {
        match self {
            Purpose::Hunting => tr("Hunting"),
            Purpose::Shooting => tr("Target shooting"),
        }
    }

    fn detail(self) -> &'static str {
        match self {
            Purpose::Hunting => tr("Ethical range, legal ammo, seasons, light"),
            Purpose::Shooting => tr("Just the ballistics: holds, tables, cards"),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Page {
    Calculate,
    Groups,
    Rifles,
    Bullets,
    Targets,
    /// Loads side by side, reached from Calculate and from the sidebar.
    Compare,
    /// Reached from Calculate, and from the sidebar on a computer.
    Cards,
    /// Reached from Calculate, and from the sidebar on a computer.
    ShotLog,
    /// Range sessions, reached from Groups and from the sidebar.
    Sessions,
    /// The look, units, language, sync, backups and what's new.
    Settings,
}

pub enum Action {
    Goto(Page),
    /// Back one view, as the ‹ links and the browser's Back do.
    Back,
    ShowBulletsFor(String),
    /// Open a bullet's setup in a rifle (rifle id, bullet id).
    EditLoad(String, String),
    SaveRifle(Rifle),
    /// Save a rifle whose range table changed, without a message.
    SaveTable(Rifle),
    DeleteRifle(String),
    SaveBullet(Box<Bullet>),
    DeleteBullet(String),
    SaveLoad(RifleLoad),
    DeleteLoad(String),
    SaveScope(UserScope),
    DeleteScope(String),
    SaveTarget(Target),
    DeleteTarget(String),
    SaveShotgun(Box<Shotgun>),
    DeleteShotgun(String),
    SaveShell(Box<Shell>),
    DeleteShell(String),
    SaveShotgunLoad(Box<ShotgunLoad>),
    DeleteShotgunLoad(String),
    /// The Ammunition page with the shells that fit a shotgun caliber.
    ShowShellsFor(String),
    /// Calculate with a gun and its ammunition (gun id, bullet or shell id).
    CalculateWith(String, String),
    /// Calculate with a shotgun, a shell and one of its barrels.
    CalculateWithBarrel(String, String, usize),
    /// Open the Compare page with the loads of the gun on Calculate.
    CompareLoads,
    /// Open a page that is about the gun on Calculate, with this gun there
    /// (gun id): Calculate itself, its cards, the shot log.
    ShowGun(String, Page),
    /// Open a shotgun with a shell's pattern boards (gun id, shell id).
    EditShotgunLoad(String, String),
    /// Save a shot from Calculate in the log and open it there.
    LogShot(Box<Shot>),
    SaveShot(Box<Shot>),
    DeleteShot(String),
    /// Load the built-in demo rifles, bullets, scope, target and groups.
    LoadDemo,
    /// Choose a backup to bring in.
    ImportBackup,
    /// Open the sync settings.
    OpenSync,
    /// Choose whose hunting rules to check.
    ChooseCountry,
    /// Keep a photo just brought in: its bytes and thumbnail in the photo
    /// store. Its record is saved with the first group on it; until then
    /// the bytes go when the app next starts.
    KeepPhoto(Box<groups_vision::ImportedPhoto>),
    /// Save a group, then what goes with it: its session, its photo's
    /// record, its round log entry and its framing.
    SaveGroup(Box<GroupSave>),
    /// Delete a group with its round log entry, offering Undo.
    DeleteGroup(String),
    /// A change to a rifle's history, a session or a load's velocities.
    Record(Box<crate::records::Change>),
    /// Clean a rifle after this many rounds (rifle id), kept on this device.
    SetCleanAfter(String, u32),
    /// Open a group's page in Groups.
    OpenGroup(String),
    /// Save a file the app made on the device.
    SaveFile(Box<crate::files::FileOut>),
    /// Say that something couldn't be done.
    Problem(String),
    /// Delete several groups at once; Undo puts them all back.
    DeleteGroups(Vec<String>),
    /// Save a comparison or composite of groups, to open again.
    SaveAnalysis(ballistics_store::Analysis),
    DeleteAnalysis(String),
    SaveLadder(ballistics_store::Ladder),
    /// Make a ladder's run a load: the handload first, then its data in the
    /// rifle and the ladder naming it, only once the handload is saved.
    PromoteLadder(Box<crate::groups::analyse::pool::Promotion>),
    /// Mark that a rifle's zero was set again: zero checks start from it.
    SaveZeroReset(ballistics_store::ZeroReset),
}

/// The hunter's records, reloaded from the store after every change.
#[derive(Default)]
pub struct Data {
    pub rifles: Vec<Rifle>,
    pub bullets: Vec<Bullet>,
    pub loads: Vec<RifleLoad>,
    pub scopes: Vec<UserScope>,
    pub targets: Vec<Target>,
    /// The shot log, newest first.
    pub shots: Vec<Shot>,
    pub shotguns: Vec<Shotgun>,
    pub shells: Vec<Shell>,
    pub shotgun_loads: Vec<ShotgunLoad>,
    /// Whose hunting rules to check, if any (none when target shooting).
    pub country: Option<Country>,
    /// Hunting: ethical limits and the rules apply. Off for target shooting.
    pub hunting: bool,
    /// The hunter's county or region (chosen in Calculate), for seasons.
    pub region: Option<String>,
    /// The weather and shot set on Calculate: a truing shot's weather.
    pub today: ballistics_shot::Conditions,
    /// Groups, sessions, photos, barrels and the round log.
    pub groups: GroupsData,
    /// How each group was last framed while marking, on this device.
    pub group_views: HashMap<String, GroupView>,
    /// After how many rounds a rifle is due a clean, by rifle id, where the
    /// hunter changed it; kept on this device.
    pub clean_after: HashMap<String, u32>,
    /// The first rifle and its bullet are the app's example, shown on
    /// Calculate until the hunter has a gun of their own. Not saved.
    pub example: bool,
}

impl Data {
    /// A rifle's scope: one of the hunter's own, or from the catalog.
    pub fn scope(&self, id: &str) -> Option<Scope> {
        match self.scopes.iter().find(|scope| scope.id == id) {
            Some(custom) => Some(custom.to_scope()),
            None => Catalog::builtin().scope(id).cloned(),
        }
    }

    /// A target: one of the hunter's own, or from the catalog.
    pub fn target(&self, id: &str) -> Option<Target> {
        match self.targets.iter().find(|target| target.id == id) {
            Some(custom) => Some(custom.clone()),
            None => Catalog::builtin().target(id).cloned(),
        }
    }

    /// The rifle's scope and reticle, if both can be found.
    pub fn optics(&self, rifle: &Rifle) -> Option<(Scope, Reticle)> {
        let scope = self.scope(rifle.scope_id.as_deref()?)?;
        let reticle = match rifle.reticle_id.as_deref()? {
            PLAIN_CROSSHAIR => Reticle::plain_crosshair(),
            id => Catalog::builtin().reticle(id)?.clone(),
        };
        Some((scope, reticle))
    }
}

/// The dialogs Settings opens: sheets on a phone.
#[derive(Clone, Copy, Debug, PartialEq)]
enum MenuSheet {
    /// The phone's "more": what isn't a tab or a setting. Field mode,
    /// logging the shot, cards, the shot log and sessions.
    More,
    Units,
    Language,
    Country,
    Purpose,
    Sync,
    /// The rifles on the Garmin watch app.
    Watch,
    WhatsNew,
    About,
    /// How to put the app on the home screen by hand.
    #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
    Install,
    /// Groups or their shots as CSV.
    GroupsCsv,
    #[cfg(not(target_arch = "wasm32"))]
    Updates,
}

/// A photo or thumbnail being written to the photo store.
enum PhotoWrite {
    Photo(Pending<String>),
    Thumbnail(Pending<()>),
}

impl PhotoWrite {
    /// How the write went, once the store answers.
    fn take(&self) -> Option<Result<(), ballistics_store::PhotoError>> {
        match self {
            PhotoWrite::Photo(pending) => pending.take().map(|answer| answer.map(|_| ())),
            PhotoWrite::Thumbnail(pending) => pending.take(),
        }
    }
}

struct Status {
    text: String,
    error: bool,
    /// What Undo puts back.
    undo: Option<Undo>,
}

/// A deleted group, with what went with it.
struct DeletedGroup {
    group: Group,
    rounds: Option<RoundLogEntry>,
    view: Option<GroupView>,
    /// Its photo's record, when no other group was marked on it.
    photo: Option<Photo>,
    /// Deleted with it, from a selection.
    with: Vec<DeletedGroup>,
}

/// How long a message that isn't an error stays, seconds.
const STATUS_SECONDS: f64 = 10.0;
/// How long Undo is offered after a group is deleted, seconds.
const UNDO_SECONDS: f64 = 10.0;
/// The phone's Undo button in the status bar.
const UNDO_BUTTON_WIDTH: f32 = 72.0;

pub struct App {
    store: Store,
    data: Data,
    page: Page,
    calculator: CalculatorPage,
    rifles: RiflesPage,
    bullets: BulletsPage,
    targets: TargetsPage,
    shot_log: ShotLogPage,
    groups: GroupsPage,
    sessions: SessionsPage,
    saved_group_settings: GroupSettings,
    /// Where photos are kept; made on the first frame (the browser's needs
    /// the context).
    photos: Option<Rc<dyn PhotoStore>>,
    /// Photo writes the store hasn't answered yet.
    photo_writes: Vec<PhotoWrite>,
    /// A backup with photos waiting for the photos to be read.
    photo_export: Option<crate::backup::PhotoExport>,
    /// Photos from an imported backup, put back one a frame.
    photo_restore: crate::backup::PhotoRestore,
    cards: CardsPage,
    saved_cards: CardSettings,
    compare: ComparePage,
    saved_compare: crate::compare::Settings,
    saved_inputs: Inputs,
    units: UnitPrefs,
    /// The language chosen in Settings; `None` follows the device.
    language: Option<Language>,
    theme: ThemeChoice,
    /// The theme last handed to egui.
    theme_shown: Option<ThemeChoice>,
    /// The theme the web page around the app was last told about.
    #[cfg(target_arch = "wasm32")]
    page_theme: Option<(ThemeChoice, egui::Theme)>,
    status: Option<Status>,
    /// An import being previewed.
    import: Option<ImportPreview>,
    /// The phone menu, when open.
    menu: Option<MenuSheet>,
    sync: Sync,
    watch: crate::watch::WatchSync,
    country: Option<Country>,
    /// Hunting or target shooting; `None` until the hunter chooses, and
    /// hunting until then.
    purpose: Option<Purpose>,
    /// The message shown and since when (seconds, egui time).
    status_seen: Option<(String, f64)>,
    /// The app was updated and What's new hasn't been opened since.
    news_unseen: bool,
    /// The page Settings was opened from, to go back to.
    before_settings: Page,
    /// The window is phone-sized, as of the last frame.
    narrow: bool,
    /// The command palette (Ctrl/⌘K).
    palette: palette::Palette,
    /// A backup was asked for from a page: choose one next frame.
    import_asked: bool,
    /// The phone layout has told egui to scroll by dragging.
    drag_scrolls: bool,
    /// The example rifle and bullet, shown on Calculate while the hunter
    /// has no gun.
    example: Option<(Rifle, Bullet)>,
    /// When Back was asked for with unsaved changes: the dialog is open.
    discard_asked: Option<f64>,
    /// This frame's time (egui's clock).
    now: f64,
    /// The hunter's data changed this frame: sync it.
    data_changed: bool,
    /// A backup picked in the browser, waiting to be previewed.
    #[cfg(target_arch = "wasm32")]
    picked: crate::web::PickedSlot,
    #[cfg(not(target_arch = "wasm32"))]
    updates: crate::updates::Updater,
    /// Look for a new version when the app starts: off until the hunter
    /// turns it on.
    #[cfg(not(target_arch = "wasm32"))]
    check_updates: bool,
    /// The check at start was made (or wasn't wanted).
    #[cfg(not(target_arch = "wasm32"))]
    updates_started: bool,
}

impl App {
    /// A message that stays until the hunter closes it.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn keep_message(&mut self, text: String) {
        self.status = Some(Status {
            text,
            error: true,
            undo: None,
        });
    }

    pub fn new(store: Store) -> Self {
        let inputs: Inputs = store
            .setting(CALCULATOR_SETTINGS)
            .ok()
            .flatten()
            .unwrap_or_default();
        let units: UnitPrefs = store
            .setting(UNIT_SETTINGS)
            .ok()
            .flatten()
            .unwrap_or_default();
        let cards: CardSettings = store
            .setting(CARD_SETTINGS)
            .ok()
            .flatten()
            .unwrap_or_default();
        let compare: crate::compare::Settings = store
            .setting(crate::compare::SETTINGS)
            .ok()
            .flatten()
            .unwrap_or_default();
        let group_settings: GroupSettings = store
            .setting(crate::groups::SETTINGS)
            .ok()
            .flatten()
            .unwrap_or_default();
        #[allow(unused_mut)]
        let mut sync = Sync::new(&store);
        #[cfg(target_arch = "wasm32")]
        {
            sync.offered = crate::web::take_sync_link();
        }
        let country = match store.setting::<Option<Country>>(COUNTRY_SETTING) {
            Ok(Some(chosen)) => chosen,
            _ => Country::guess(
                sys_locale::get_locale().as_deref(),
                crate::sensors::time_zone().as_deref(),
            ),
        };
        let purpose = store.setting::<Purpose>(PURPOSE_SETTING).ok().flatten();
        let language = store
            .setting::<Option<Language>>(LANGUAGE_SETTING)
            .ok()
            .flatten()
            .flatten();
        i18n::set(Language::chosen(language));
        let theme = store
            .setting(THEME_SETTING)
            .ok()
            .flatten()
            .unwrap_or_default();
        let mut app = Self {
            sync,
            watch: crate::watch::WatchSync::load(&store),
            country,
            purpose,
            news_unseen: false,
            before_settings: Page::Calculate,
            narrow: false,
            drag_scrolls: false,
            palette: Default::default(),
            import_asked: false,
            example: Store::example(),
            discard_asked: None,
            now: 0.0,
            status_seen: None,
            data_changed: false,
            store,
            data: Data::default(),
            page: Page::Calculate,
            calculator: CalculatorPage::new(inputs.clone()),
            rifles: RiflesPage::default(),
            bullets: BulletsPage::default(),
            targets: TargetsPage::default(),
            shot_log: ShotLogPage::default(),
            groups: GroupsPage::new(group_settings.clone()),
            sessions: SessionsPage::default(),
            saved_group_settings: group_settings,
            photos: None,
            photo_writes: Vec::new(),
            photo_export: None,
            photo_restore: Default::default(),
            cards: CardsPage::new(cards.clone()),
            saved_cards: cards,
            compare: ComparePage::new(compare.clone()),
            saved_compare: compare,
            saved_inputs: inputs,
            units,
            language,
            theme,
            theme_shown: None,
            #[cfg(target_arch = "wasm32")]
            page_theme: None,
            status: None,
            import: None,
            menu: None,
            #[cfg(target_arch = "wasm32")]
            picked: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            updates: Default::default(),
            #[cfg(not(target_arch = "wasm32"))]
            check_updates: false,
            #[cfg(not(target_arch = "wasm32"))]
            updates_started: false,
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            app.check_updates = app
                .store
                .setting(crate::updates::SETTING)
                .ok()
                .flatten()
                .unwrap_or(false);
        }
        app.reload();
        app.note_version();
        app
    }

    /// Marks What's new after an update (not on the very first start), until
    /// the hunter has opened it. Nothing pops up.
    fn note_version(&mut self) {
        let seen: Option<String> = self.store.setting(SEEN_VERSION).ok().flatten();
        if seen.as_deref() == Some(crate::VERSION) {
            return;
        }
        let used_before = seen.is_some() || !self.data.rifles.is_empty();
        if used_before {
            self.news_unseen = true;
        } else {
            let _ = self.store.set_setting(SEEN_VERSION, &crate::VERSION);
        }
    }

    /// The hunter has opened What's new.
    fn news_seen(&mut self) {
        if std::mem::take(&mut self.news_unseen) {
            let _ = self.store.set_setting(SEEN_VERSION, &crate::VERSION);
        }
    }

    fn reload(&mut self) {
        let loaded = (|| {
            let groups = self.store.groups_data()?;
            let mut group_views = HashMap::new();
            for group in &groups.groups {
                if let Some(view) = self.store.group_view(&group.id)? {
                    group_views.insert(group.id.clone(), view);
                }
            }
            Ok::<_, StoreError>(Data {
                groups,
                group_views,
                clean_after: self.store.setting(CLEAN_AFTER_SETTING)?.unwrap_or_default(),
                rifles: self.store.rifles()?,
                bullets: self.store.bullets()?,
                loads: self.store.rifle_loads()?,
                scopes: self.store.scopes()?,
                targets: self.store.targets()?,
                shots: self.store.shots()?,
                shotguns: self.store.shotguns()?,
                shells: self.store.shells()?,
                shotgun_loads: self.store.shotgun_loads()?,
                country: self.rules_country(),
                hunting: self.hunting(),
                region: None,
                today: self.calculator.inputs.conditions(),
                example: false,
            })
        })();
        match loaded {
            Ok(data) => self.data = data,
            Err(error) => self.report(Err(error)),
        }
    }

    fn hunting(&self) -> bool {
        self.purpose != Some(Purpose::Shooting)
    }

    /// The country whose rules apply: none when target shooting.
    fn rules_country(&self) -> Option<Country> {
        self.country.filter(|_| self.hunting())
    }

    fn set_purpose(&mut self, purpose: Purpose) {
        self.purpose = Some(purpose);
        self.data.hunting = self.hunting();
        self.data.country = self.rules_country();
        if let Err(error) = self.store.set_setting(PURPOSE_SETTING, &purpose) {
            self.report(Err(error));
        }
    }

    fn report(&mut self, result: Result<String, StoreError>) {
        // A new message gets its own time on screen, even with the same
        // words as the last.
        self.status_seen = None;
        self.status = Some(match result {
            Ok(text) => Status {
                text,
                error: false,
                undo: None,
            },
            Err(error) => Status {
                text: error.to_string(),
                error: true,
                undo: None,
            },
        });
    }

    /// Deletes a group with its round log entry, and its photo's record when
    /// no other group is marked on it, offering Undo for a while. Once the
    /// group is gone Undo is offered even if what goes with it couldn't be.
    fn delete_group(&mut self, id: &str) {
        self.delete_groups(&[id.to_owned()]);
    }

    /// Deletes groups with their round log entries, and their photos'
    /// records where no other group is marked on them, offering Undo.
    fn delete_groups(&mut self, ids: &[String]) {
        let mut deleted: Vec<DeletedGroup> = Vec::new();
        let mut problem = None;
        for id in ids {
            let Some(group) = self
                .data
                .groups
                .groups
                .iter()
                .find(|g| &g.id == id)
                .cloned()
            else {
                continue;
            };
            let rounds = crate::groups::rounds::entry_for(&self.data.groups.round_log, id).cloned();
            let view = self.data.group_views.get(id).copied();
            let photo = crate::groups::photo_of(&group, &self.data).cloned();
            if let Err(error) = self.store.delete_group(id) {
                problem = Some(error);
                break;
            }
            let rest = (|| {
                if let Some(entry) = &rounds {
                    self.store.delete_round_log_entry(&entry.id)?;
                }
                Ok::<_, StoreError>(match &photo {
                    Some(photo) if self.store.delete_photo(&photo.id)? => Some(photo.clone()),
                    _ => None,
                })
            })();
            let photo = match rest {
                Ok(photo) => photo,
                Err(error) => {
                    problem = Some(error);
                    photo
                }
            };
            self.groups.deleted(id);
            deleted.push(DeletedGroup {
                group,
                rounds,
                view,
                photo,
                with: Vec::new(),
            });
        }
        if deleted.is_empty() {
            if let Some(error) = problem {
                self.report(Err(error));
            }
            return;
        }
        let text = match (&problem, deleted.len()) {
            (None, 1) => tr("Group deleted").to_owned(),
            (None, count) => trf!("{} groups deleted", count),
            (Some(error), _) => trf!("Group deleted, but not all that went with it: {}", error),
        };
        let mut first = deleted.remove(0);
        first.with = deleted;
        self.data_changed = true;
        self.status_seen = None;
        self.status = Some(Status {
            text,
            error: problem.is_some(),
            undo: Some(Undo::Group(Box::new(first))),
        });
        self.reload();
    }

    /// Puts a deleted group back as it was.
    fn undo_delete(&mut self, deleted: DeletedGroup) {
        let DeletedGroup {
            mut group,
            rounds,
            view,
            photo,
            with,
        } = deleted;
        let several = !with.is_empty();
        let mut result = (|| {
            if let Some(mut photo) = photo {
                self.store.save_photo(&mut photo)?;
            }
            self.store.save_group(&mut group)?;
            if let Some(mut entry) = rounds {
                self.store.save_round_log_entry(&mut entry)?;
            }
            if let Some(view) = view {
                self.store.set_group_view(&group.id, &view)?;
            }
            Ok::<_, StoreError>(())
        })();
        for other in with {
            if result.is_ok() {
                result = self.put_back(other);
            }
        }
        self.data_changed |= result.is_ok();
        self.report(result.map(|()| {
            if several {
                tr("The groups are back").to_owned()
            } else {
                tr("The group is back").to_owned()
            }
        }));
        self.reload();
        if several {
            self.page = Page::Groups;
        } else if let Some(group) = self.data.groups.groups.iter().find(|g| g.id == group.id) {
            self.groups.open(group);
            self.page = Page::Groups;
        }
    }

    /// Saves a deleted group and what went with it again.
    fn put_back(&mut self, deleted: DeletedGroup) -> Result<(), StoreError> {
        let DeletedGroup {
            mut group,
            rounds,
            view,
            photo,
            ..
        } = deleted;
        if let Some(mut photo) = photo {
            self.store.save_photo(&mut photo)?;
        }
        self.store.save_group(&mut group)?;
        if let Some(mut entry) = rounds {
            self.store.save_round_log_entry(&mut entry)?;
        }
        if let Some(view) = view {
            self.store.set_group_view(&group.id, &view)?;
        }
        Ok(())
    }

    /// Keeps a photo just brought in, in the photo store; the browser's
    /// answers later.
    fn keep_photo(&mut self, imported: groups_vision::ImportedPhoto) {
        let Some(photos) = &self.photos else {
            return;
        };
        let groups_vision::ImportedPhoto {
            id,
            jpeg,
            thumbnail,
            ..
        } = imported;
        self.photo_writes.push(PhotoWrite::Photo(photos.put(jpeg)));
        self.photo_writes
            .push(PhotoWrite::Thumbnail(photos.put_thumbnail(&id, thumbnail)));
        self.collect_photo_writes();
    }

    /// Says plainly when a photo couldn't be kept, as the store answers.
    fn collect_photo_writes(&mut self) {
        let mut failed = None;
        self.photo_writes.retain(|write| match write.take() {
            Some(Err(error)) => {
                failed = Some(error);
                false
            }
            Some(Ok(())) => false,
            None => true,
        });
        if let Some(error) = failed {
            self.report(Err(StoreError::Invalid(trf!(
                "The photo couldn't be kept on this device ({}). The storage may be full, or \
                 the browser in a private window that keeps nothing: free some space or use a \
                 normal window, then bring the photo in again.",
                error
            ))));
        }
    }

    /// Saves a group, then what goes with it, which is skipped if the group
    /// couldn't be saved.
    fn save_group(&mut self, save: GroupSave) {
        let GroupSave {
            mut group,
            session,
            photo,
            rounds,
            view,
        } = save;
        let new = !self.data.groups.groups.iter().any(|g| g.id == group.id);
        if let Err(error) = self.store.save_group(&mut group) {
            self.report(Err(error));
            return;
        }
        let rest = (|| {
            if let Some(mut session) = session {
                self.store.save_session(&mut session)?;
            }
            if let Some(mut photo) = photo {
                self.store.save_photo(&mut photo)?;
            }
            match rounds {
                RoundSync::Save(mut entry) => self.store.save_round_log_entry(&mut entry)?,
                RoundSync::Delete(id) => self.store.delete_round_log_entry(&id)?,
                RoundSync::Nothing => {}
            }
            if let Some(view) = view {
                self.store.set_group_view(&group.id, &view)?;
            }
            Ok::<_, StoreError>(())
        })();
        self.data_changed = true;
        self.reload();
        self.groups.saved(&group);
        self.report(rest.map(|()| {
            if new {
                tr("Saved the group").to_owned()
            } else {
                tr("Saved").to_owned()
            }
        }));
    }

    /// Where photos are kept: beside the database on a computer, in the
    /// browser's storage on the web, in memory for a database in memory.
    fn photo_store(&mut self, context: &egui::Context) -> Rc<dyn PhotoStore> {
        if let Some(photos) = &self.photos {
            return photos.clone();
        }
        #[cfg(not(target_arch = "wasm32"))]
        let photos: Rc<dyn PhotoStore> = match self.store.file_path() {
            Some(database) => Rc::new(crate::photos::desktop::FilePhotos::beside(&database)),
            None => Rc::new(ballistics_store::MemoryPhotos::default()),
        };
        #[cfg(target_arch = "wasm32")]
        let photos: Rc<dyn PhotoStore> =
            Rc::new(crate::photos::web::BrowserPhotos::new(context.clone()));
        #[cfg(not(target_arch = "wasm32"))]
        let _ = context;
        self.photos = Some(photos.clone());
        photos
    }

    /// A photo dropped on the window starts a group.
    fn take_dropped_files(&mut self, context: &egui::Context) {
        let dropped = context.input(|input| input.raw.dropped_files.clone());
        for file in dropped {
            let name = file
                .path()
                .file_name()
                .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
            if !crate::groups::import::is_photo_name(&name) {
                continue;
            }
            self.page = Page::Groups;
            #[cfg(not(target_arch = "wasm32"))]
            match file.bytes() {
                Ok(bytes) => {
                    self.groups.drop_file((name, bytes));
                }
                Err(error) => self.report(Err(StoreError::Invalid(error))),
            }
            #[cfg(target_arch = "wasm32")]
            {
                let slot = self.groups.photo_slot();
                let context = context.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    if let Ok(bytes) = file.bytes_async().await {
                        slot.put((name, bytes));
                        context.request_repaint();
                    }
                });
            }
            break;
        }
    }

    fn apply(&mut self, action: Action) {
        // What a delete takes away, for Undo.
        let deleted = match &action {
            Action::DeleteRifle(id) => undo::rifle(&self.data, id),
            Action::DeleteBullet(id) => undo::bullet(&self.data, id),
            Action::DeleteScope(id) => undo::scope(&self.data, id),
            Action::DeleteTarget(id) => undo::target(&self.data, id),
            Action::DeleteShotgun(id) => undo::shotgun(&self.data, id),
            Action::DeleteShell(id) => undo::shell(&self.data, id),
            Action::DeleteShotgunLoad(id) => undo::shotgun_load(&self.data, id),
            Action::DeleteLoad(id) => undo::rifle_load(&self.data, id),
            Action::DeleteShot(id) => undo::shot(&self.data, id),
            Action::DeleteAnalysis(id) => undo::analysis(&self.data, id),
            Action::Record(change) => {
                use crate::records::Change;
                match &**change {
                    Change::DeleteSession(id) => undo::session(&self.data, id),
                    Change::DeleteRounds(id) => undo::rounds(&self.data, id),
                    Change::RetireBarrel(id) => undo::retired_barrel(&self.data, id),
                    Change::DeleteBarrel(id) => undo::deleted_barrel(&self.data, id),
                    Change::MarkCleaned(clean) => {
                        vec![undo::Restore::RemoveClean(clean.id.clone())]
                    }
                    _ => Vec::new(),
                }
            }
            Action::SaveZeroReset(reset) => {
                vec![undo::Restore::RemoveZeroReset(reset.id.clone())]
            }
            _ => Vec::new(),
        };
        let result = match action {
            Action::Goto(page) => {
                self.page = page;
                return;
            }
            Action::Back => {
                self.back();
                return;
            }
            Action::EditLoad(rifle_id, bullet_id) => {
                if let Some(rifle) = self.data.rifles.iter().find(|rifle| rifle.id == rifle_id) {
                    self.rifles.edit_load(rifle, &bullet_id);
                }
                self.page = Page::Rifles;
                return;
            }
            Action::ShowBulletsFor(caliber) => {
                self.bullets.show_caliber(&caliber);
                self.page = Page::Bullets;
                return;
            }
            Action::SaveRifle(mut rifle) => self.store.save_rifle(&mut rifle).map(|()| {
                self.rifles.saved(&rifle);
                trf!("Saved {}", rifle.name)
            }),
            Action::SaveTable(mut rifle) => {
                let result = self.store.save_rifle(&mut rifle);
                match result {
                    Ok(()) => {
                        self.rifles.table_saved(&rifle);
                        self.data_changed = true;
                    }
                    Err(error) => self.report(Err(error)),
                }
                self.reload();
                return;
            }
            Action::DeleteRifle(id) => self.store.delete_rifle(&id).map(|()| {
                self.rifles.deleted(&id);
                tr("Rifle deleted").to_owned()
            }),
            Action::SaveBullet(mut bullet) => self.store.save_bullet(&mut bullet).map(|()| {
                self.bullets.saved(&bullet);
                trf!("Saved {}", bullet.display_name())
            }),
            Action::DeleteBullet(id) => self.store.delete_bullet(&id).map(|()| {
                self.bullets.deleted(&id);
                tr("Bullet deleted").to_owned()
            }),
            Action::SaveLoad(mut load) => self
                .store
                .save_rifle_load(&mut load)
                .map(|()| tr("Saved this bullet's data for the rifle").to_owned()),
            Action::SaveScope(mut scope) => self.store.save_scope(&mut scope).map(|()| {
                self.rifles.scope_saved(&scope);
                trf!("Saved {}", scope.display_name())
            }),
            Action::DeleteScope(id) => self.store.delete_scope(&id).map(|()| {
                self.rifles.scope_deleted(&id);
                tr("Scope deleted; rifles that had it now have none").to_owned()
            }),
            Action::SaveTarget(mut target) => self.store.save_target(&mut target).map(|()| {
                self.targets.saved(&target);
                trf!("Saved {}", target.name)
            }),
            Action::DeleteTarget(id) => self.store.delete_target(&id).map(|()| {
                self.targets.deleted(&id);
                tr("Target deleted").to_owned()
            }),
            Action::SaveShotgun(mut shotgun) => self.store.save_shotgun(&mut shotgun).map(|()| {
                self.rifles.shotgun_saved(&shotgun);
                trf!("Saved {}", shotgun.name)
            }),
            Action::DeleteShotgun(id) => self.store.delete_shotgun(&id).map(|()| {
                self.rifles.shotgun_deleted(&id);
                tr("Shotgun deleted").to_owned()
            }),
            Action::SaveShell(mut shell) => self.store.save_shell(&mut shell).map(|()| {
                self.bullets.shell_saved(&shell);
                trf!("Saved {}", shell.display_name())
            }),
            Action::DeleteShell(id) => self.store.delete_shell(&id).map(|()| {
                self.bullets.shell_deleted(&id);
                tr("Shell deleted").to_owned()
            }),
            Action::SaveShotgunLoad(mut load) => {
                self.store.save_shotgun_load(&mut load).map(|()| {
                    self.rifles.shotgun_boards_saved();
                    tr("Saved the pattern boards").to_owned()
                })
            }
            Action::DeleteShotgunLoad(id) => self.store.delete_shotgun_load(&id).map(|()| {
                self.rifles.shotgun_boards_saved();
                tr("Pattern boards removed: the chokes' nominal patterns again").to_owned()
            }),
            Action::ShowShellsFor(caliber) => {
                self.bullets.show_shells_for(&caliber);
                self.page = Page::Bullets;
                return;
            }
            Action::EditShotgunLoad(gun, shell) => {
                if let Some(shotgun) = self.data.shotguns.iter().find(|stored| stored.id == gun) {
                    self.rifles.edit_shotgun_load(shotgun, &shell);
                }
                self.page = Page::Rifles;
                return;
            }
            Action::ShowGun(gun, page) => {
                self.calculator.set_gun(gun);
                self.page = page;
                return;
            }
            Action::CalculateWith(gun, ammunition) => {
                self.calculator.inputs.rifle_id = Some(gun);
                self.calculator.inputs.bullet_id = Some(ammunition);
                self.page = Page::Calculate;
                return;
            }
            Action::CalculateWithBarrel(gun, shell, barrel) => {
                self.calculator.set_gun(gun);
                self.calculator.inputs.bullet_id = Some(shell);
                self.calculator.inputs.barrel = barrel;
                self.page = Page::Calculate;
                return;
            }
            Action::CompareLoads => {
                let inputs = &self.calculator.inputs;
                if let Some(gun) = inputs.rifle_id.clone()
                    && self.compare.open_for_gun(&self.data, &gun, inputs)
                {
                    self.page = Page::Compare;
                }
                return;
            }
            Action::LogShot(mut shot) => {
                if let Some(bullet) = self.data.bullets.iter().find(|b| b.id == shot.bullet_id) {
                    shot.bullet_name = bullet.display_name();
                }
                self.store.save_shot(&mut shot).map(|()| {
                    self.shot_log.open(&shot);
                    self.page = Page::ShotLog;
                    tr("Shot logged: add what came of it, and where the animal stood").to_owned()
                })
            }
            Action::SaveShot(mut shot) => self.store.save_shot(&mut shot).map(|()| {
                self.shot_log.saved(&shot);
                tr("Saved the shot").to_owned()
            }),
            Action::DeleteShot(id) => self.store.delete_shot(&id).map(|()| {
                self.shot_log.deleted(&id);
                tr("Shot deleted").to_owned()
            }),
            Action::LoadDemo => {
                // No message when it works: Calculate opens with a demo rifle.
                let loaded = self.store.load_demo().and_then(|_| {
                    crate::groups::demo::load(&self.store)?;
                    crate::rifle_history::load_demo(&self.store)
                });
                match loaded {
                    Ok(()) => {
                        self.page = Page::Calculate;
                        self.data_changed = true;
                        self.status = None;
                    }
                    Err(error) => self.report(Err(error)),
                }
                self.reload();
                return;
            }
            Action::ImportBackup => {
                self.import_asked = true;
                return;
            }
            Action::OpenSync => {
                self.open_sync();
                return;
            }
            Action::ChooseCountry => {
                self.menu = Some(MenuSheet::Country);
                return;
            }
            Action::DeleteLoad(id) => self.store.delete_rifle_load(&id).map(|()| {
                self.rifles.forget_load_draft();
                tr("Using the bullet's own data again").to_owned()
            }),
            Action::SaveGroup(save) => {
                self.save_group(*save);
                return;
            }
            Action::DeleteGroup(id) => {
                self.delete_group(&id);
                return;
            }
            Action::DeleteGroups(ids) => {
                self.delete_groups(&ids);
                return;
            }
            Action::SaveAnalysis(mut analysis) => self
                .store
                .save_analysis(&mut analysis)
                .map(|()| trf!("Saved {}", crate::groups::analyse::analysis_name(&analysis))),
            Action::DeleteAnalysis(id) => self
                .store
                .delete_analysis(&id)
                .map(|()| tr("Analysis deleted; its groups are kept").to_owned()),
            Action::SaveLadder(mut ladder) => self
                .store
                .save_ladder(&mut ladder)
                .map(|()| tr("Saved the ladder").to_owned()),
            Action::PromoteLadder(promotion) => {
                let crate::groups::analyse::pool::Promotion {
                    mut bullet,
                    mut ladder,
                    load,
                } = *promotion;
                self.store.save_bullet(&mut bullet).and_then(|()| {
                    self.bullets.saved(&bullet);
                    if let Some(mut load) = load {
                        self.store.save_rifle_load(&mut load)?;
                    }
                    ladder.promoted_bullet_id = Some(bullet.id.clone());
                    self.store.save_ladder(&mut ladder)?;
                    Ok(trf!("{} is your load now", bullet.display_name()))
                })
            }
            Action::SaveZeroReset(mut reset) => self
                .store
                .save_zero_reset(&mut reset)
                .map(|()| tr("Zero reset marked: zero checks start from now").to_owned()),
            Action::KeepPhoto(imported) => {
                self.keep_photo(*imported);
                return;
            }
            Action::Record(change) => self.apply_record(*change),
            Action::SetCleanAfter(rifle_id, rounds) => {
                self.data.clean_after.insert(rifle_id, rounds);
                if let Err(error) = self
                    .store
                    .set_setting(CLEAN_AFTER_SETTING, &self.data.clean_after)
                {
                    self.report(Err(error));
                }
                return;
            }
            Action::OpenGroup(id) => {
                if let Some(group) = self.data.groups.groups.iter().find(|g| g.id == id) {
                    self.groups.open(group);
                    self.page = Page::Groups;
                }
                return;
            }
            Action::SaveFile(file) => {
                match crate::files::save(&file) {
                    Ok(Some(said)) => self.report(Ok(said)),
                    Ok(None) => {}
                    Err(error) => self.report(Err(StoreError::Invalid(error))),
                }
                return;
            }
            Action::Problem(text) => {
                self.report(Err(StoreError::Invalid(text)));
                return;
            }
        };
        self.data_changed |= result.is_ok();
        let restorable = result.is_ok() && !deleted.is_empty();
        // An Undo still on offer isn't lost to the next delete: this one
        // is undone first, then that.
        let mut records = deleted;
        if restorable
            && let Some(Undo::Records(earlier)) =
                self.status.as_mut().and_then(|status| status.undo.take())
        {
            records.extend(earlier);
        }
        self.report(result);
        if restorable && let Some(status) = &mut self.status {
            status.undo = Some(Undo::Records(records));
        }
        self.reload();
    }

    /// Applies a change from the Rifles or Sessions page or a group's
    /// velocities, and keeps the open editors in step with it.
    fn apply_record(&mut self, change: crate::records::Change) -> Result<String, StoreError> {
        let applied = crate::records::apply(&self.store, &self.data, change)?;
        if let Some(rifle) = &applied.rifle {
            self.rifles.history_changed(rifle);
        }
        if applied.load {
            self.rifles.forget_load_draft();
        }
        if let Some(session) = &applied.session {
            self.sessions.saved(session);
        }
        if let Some(id) = &applied.session_deleted {
            self.sessions.deleted(id);
        }
        Ok(applied.message)
    }

    /// Starts the backup with photos: the photos are read first.
    fn export_with_photos(&mut self, context: &egui::Context) {
        let json = match self.store.export_json() {
            Ok(json) => json,
            Err(error) => return self.report(Err(error)),
        };
        let ids = self
            .data
            .groups
            .photos
            .iter()
            .map(|photo| photo.id.clone())
            .collect();
        match crate::backup::PhotoExport::start(&json, ids) {
            Ok(export) => {
                self.photo_export = Some(export);
                self.report(Ok(tr("Gathering the photos…").to_owned()));
            }
            Err(error) => self.report(Err(StoreError::Invalid(error))),
        }
        self.collect_photo_export(context);
    }

    /// Adds the photos to the backup with photos as they are read, and
    /// saves it once they are in.
    fn collect_photo_export(&mut self, context: &egui::Context) {
        if self.photo_export.is_none() {
            return;
        }
        let photos = self.photo_store(context);
        let Some(done) = self
            .photo_export
            .as_mut()
            .and_then(|export| export.poll(photos.as_ref()))
        else {
            return;
        };
        self.photo_export = None;
        match done {
            Ok((file, said)) => match crate::files::save(&file) {
                Ok(Some(saved)) => self.report(Ok(format!("{saved}. {said}"))),
                Ok(None) => self.status = None,
                Err(error) => self.report(Err(StoreError::Invalid(error))),
            },
            Err(error) => self.report(Err(StoreError::Invalid(error))),
        }
    }

    /// Puts back the next photo a backup with photos brought, with a new
    /// thumbnail: one a frame, so a phone isn't held up.
    fn restore_photos(&mut self, context: &egui::Context) {
        let photos = self.photo_store(context);
        if let Some((photo, thumbnail)) = self.photo_restore.next(photos.as_ref()) {
            self.photo_writes.push(PhotoWrite::Photo(photo));
            if let Some(thumbnail) = thumbnail {
                self.photo_writes.push(PhotoWrite::Thumbnail(thumbnail));
            }
            self.collect_photo_writes();
            context.request_repaint();
        }
    }

    /// The sheet that saves the groups as CSV: per group or per shot.
    fn groups_csv_sheet(&mut self, context: &egui::Context) {
        use crate::groups::details::export;
        let groups: Vec<&Group> = self.data.groups.groups.iter().collect();
        let shown = mobile::sheet(context, "groups-csv", tr("Groups as CSV"), |ui| {
            ui.weak(trf!(
                "{} groups, in metric units, for a spreadsheet.",
                groups.len()
            ));
            let mut file = None;
            if mobile::list_row(
                ui,
                tr("One row per group"),
                tr("With its load and weather"),
                false,
            )
            .clicked()
            {
                file = Some(("mxsc-groups.csv", export::groups_csv(&groups, &self.data)));
            }
            if mobile::list_row(
                ui,
                tr("One row per shot"),
                tr("mm and mrad, from the aim and from the centre"),
                false,
            )
            .clicked()
            {
                file = Some(("mxsc-shots.csv", export::shots_csv(&groups, &self.data)));
            }
            file
        });
        if let Some((name, csv)) = shown.inner {
            self.menu = None;
            self.apply(Action::SaveFile(Box::new(crate::files::FileOut {
                name: name.to_owned(),
                bytes: csv.into_bytes(),
                mime: "text/csv",
            })));
        } else if shown.closed {
            self.menu = None;
        }
    }

    fn export(&mut self) {
        let json = match self.store.export_json() {
            Ok(json) => json,
            Err(error) => return self.report(Err(error)),
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = rfd::FileDialog::new()
                .set_file_name("mxsc-backup.json")
                .add_filter("JSON", &["json"])
                .save_file()
            else {
                return;
            };
            let result = std::fs::write(&path, json)
                .map(|()| trf!("Exported to {}", path.display()))
                .map_err(|error| {
                    StoreError::Invalid(trf!("could not write {}: {}", path.display(), error))
                });
            self.report(result);
        }
        #[cfg(target_arch = "wasm32")]
        self.report(
            crate::web::download("mxsc-backup.json", &json)
                .map(|()| tr("Exported: saved as mxsc-backup.json in your downloads").to_owned())
                .map_err(StoreError::Invalid),
        );
    }

    /// Opens a backup for the import window: this app's JSON export or a
    /// Strelok Pro backup.
    #[cfg(not(target_arch = "wasm32"))]
    fn import(&mut self, _context: &egui::Context) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter(tr("Backups"), &["json", "zip", "srl"])
            .add_filter("MX Shooting Calculator (JSON)", &["json"])
            .add_filter(tr("Backup with photos (ZIP)"), &["zip"])
            .add_filter("Strelok Pro (.srl)", &["srl"])
            .pick_file()
        else {
            return;
        };
        match ImportPreview::open(&mut self.store, &path) {
            Ok(preview) => self.import = Some(preview),
            Err(error) => self.report(Err(error)),
        }
    }

    /// In the browser the picker answers later: the file is collected by
    /// `collect_picked_file` on a following frame.
    #[cfg(target_arch = "wasm32")]
    fn import(&mut self, context: &egui::Context) {
        crate::web::pick_backup(self.picked.clone(), context.clone());
    }

    #[cfg(target_arch = "wasm32")]
    fn collect_picked_file(&mut self) {
        let Some(file) = self.picked.borrow_mut().take() else {
            return;
        };
        match ImportPreview::from_bytes(
            &mut self.store,
            file.name,
            file.bytes,
            Some(file.modified_ms),
        ) {
            Ok(preview) => self.import = Some(preview),
            Err(error) => self.report(Err(error)),
        }
    }

    fn import_window(&mut self, context: &egui::Context) {
        let Some(preview) = &mut self.import else {
            return;
        };
        match preview.show(context, &mut self.store) {
            Ok(Decision::Undecided) => {}
            Ok(Decision::Cancel) => self.import = None,
            Ok(Decision::Imported(report, selected)) => {
                let photos = self
                    .import
                    .take()
                    .map(|mut preview| preview.take_photos())
                    .unwrap_or_default();
                let restored = crate::backup::restored_text(photos.len());
                self.photo_restore.add(photos);
                self.reload();
                self.data_changed = true;
                if let Some((rifle_id, bullet_id)) = selected {
                    self.calculator.inputs.rifle_id = Some(rifle_id);
                    self.calculator.inputs.bullet_id = bullet_id;
                    self.page = Page::Calculate;
                }
                let mut said = trf!("Imported: {}", import::summary(&report));
                if !restored.is_empty() {
                    said = format!("{said}. {restored}");
                }
                self.report(Ok(said));
            }
            Err(error) => {
                self.import = None;
                self.report(Err(error));
            }
        }
    }

    /// Saves the calculator inputs when they change, but not mid-drag.
    fn persist_inputs(&mut self, context: &egui::Context) {
        let inputs = &self.calculator.inputs;
        let dragging = context.input(|input| input.pointer.any_down());
        if *inputs != self.saved_inputs && !dragging {
            match self.store.set_setting(CALCULATOR_SETTINGS, inputs) {
                Ok(()) => self.saved_inputs = inputs.clone(),
                Err(error) => self.report(Err(error)),
            }
        }
        let groups = &self.groups.settings;
        if *groups != self.saved_group_settings && !dragging {
            match self.store.set_setting(crate::groups::SETTINGS, groups) {
                Ok(()) => self.saved_group_settings = groups.clone(),
                Err(error) => self.report(Err(error)),
            }
        }
        let compare = &self.compare.settings;
        if *compare != self.saved_compare && !dragging {
            match self.store.set_setting(crate::compare::SETTINGS, compare) {
                Ok(()) => self.saved_compare = compare.clone(),
                Err(error) => self.report(Err(error)),
            }
        }
        let cards = &self.cards.settings;
        if *cards != self.saved_cards && !dragging {
            match self.store.set_setting(CARD_SETTINGS, cards) {
                Ok(()) => self.saved_cards = cards.clone(),
                Err(error) => self.report(Err(error)),
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let context = &ui.ctx().clone();
        self.show_theme(context);
        self.units.install(context);
        mobile::apply_style(context);
        let narrow = mobile::is_narrow(context);
        self.narrow = narrow;
        self.now = context.input(|input| input.time);
        #[cfg(target_arch = "wasm32")]
        for _ in 0..crate::web::take_backs() {
            self.back();
        }
        if std::mem::take(&mut self.import_asked) {
            self.import(context);
        }
        // Before the pages, so its keys are its own.
        self.palette(context);
        if narrow {
            let calculate = self.page == Page::Calculate;
            // The table or the trajectory on a phone turned on its side
            // has the whole screen.
            let full_screen = calculate && self.calculator.is_full_screen();
            // Field mode takes the header's room for the hold.
            if !full_screen && !(calculate && self.calculator.in_field_mode()) {
                self.phone_header(ui);
            }
            if !full_screen {
                self.tab_bar(ui);
            }
        } else {
            self.sidebar(ui);
        }
        self.status_bar(ui);
        #[cfg(not(target_arch = "wasm32"))]
        {
            if !std::mem::replace(&mut self.updates_started, true) && self.check_updates {
                self.updates.check(context);
            }
            self.updates.notice(ui);
        }

        self.calculator.covered = self.menu.is_some()
            || self.import.is_some()
            || self.sync.window_open
            || self.sync.dialog_open()
            || self.sync.offered.is_some()
            || self.discard_asked.is_some()
            || self.palette.is_open();
        self.data.region = self.calculator.inputs.region.clone();
        self.data.today = self.calculator.inputs.conditions();
        let photos = self.photo_store(context);
        self.take_dropped_files(context);
        self.collect_photo_writes();
        let actions = match self.page {
            Page::Calculate => self.calculate(ui),
            Page::Settings => {
                self.settings_page(ui);
                Vec::new()
            }
            Page::Groups => self.groups.show_with_tools(ui, &self.data, photos.as_ref()),
            Page::Sessions => self.sessions.show(ui, &self.data),
            Page::Rifles => self.rifles.show(ui, &self.data),
            Page::Bullets => self.bullets.show(ui, &self.data),
            Page::Targets => self.targets.show(ui, &self.data),
            Page::ShotLog => {
                let place = self.calculator.inputs.place.as_ref();
                self.shot_log.show(ui, &self.data, place)
            }
            Page::Compare => {
                let actions = self.compare.show(ui, &self.data, &self.calculator.inputs);
                // A comparison deleted there can be put back.
                if let Some((index, saved)) = self.compare.deleted.take() {
                    self.status_seen = None;
                    self.status = Some(Status {
                        text: tr("Comparison deleted").to_owned(),
                        error: false,
                        undo: Some(Undo::Comparison(index, Box::new(saved))),
                    });
                }
                actions
            }
            Page::Cards => {
                let subject = self.calculator.card_subject(&self.data);
                let before = self.cards.settings.clone();
                let actions = self.cards.show(ui, subject, self.data.hunting);
                // A stand or a design deleted there can be put back.
                if let Some((text, undo)) = undo::card_delete(&before, &self.cards.settings) {
                    self.status_seen = None;
                    self.status = Some(Status {
                        text,
                        error: false,
                        undo: Some(undo),
                    });
                }
                actions
            }
        };
        for action in actions {
            self.apply(action);
        }
        if self.page != Page::ShotLog {
            self.shot_log.leave();
        }
        if self.page != Page::Groups {
            self.groups.leave();
        }
        crate::groups::drop_hint(context);
        self.collect_photo_export(context);
        self.restore_photos(context);
        // The phone menu's sheets; on wider screens the desktop menu opens
        // the ones it has no room for.
        self.menu_sheet(context);
        #[cfg(target_arch = "wasm32")]
        self.collect_picked_file();
        self.import_window(context);
        self.discard_dialog(context);
        self.persist_inputs(context);
        self.run_sync(context);
        self.run_watch(context);
        #[cfg(target_arch = "wasm32")]
        crate::web::navigation(context, self.depth(context), self.unsaved());
        // Last, once everything is painted.
        theme::redden_frame(context);
    }

    /// In the phone layout lists and tables are scrolled by dragging them,
    /// up, down and sideways, as on any phone. egui only lets a drag scroll
    /// once it has seen a touch, which is too late for the first swipe and
    /// never comes with a mouse in a narrow window. So the first time the
    /// layout is a phone's, it is told there is a touch screen: an ended
    /// touch that touches nothing.
    fn raw_input_hook(&mut self, context: &egui::Context, raw_input: &mut egui::RawInput) {
        let size = raw_input
            .screen_rect
            .map_or_else(|| context.content_rect().size(), |screen| screen.size());
        if mobile::is_narrow_size(size) && !std::mem::replace(&mut self.drag_scrolls, true) {
            raw_input.events.push(egui::Event::Touch {
                device_id: egui::TouchDeviceId(u64::MAX),
                id: egui::TouchId(0),
                phase: egui::TouchPhase::Cancel,
                pos: egui::Pos2::ZERO,
                force: None,
            });
        }
    }
}

impl App {
    #[cfg(target_arch = "wasm32")]
    /// Views open over the page on a phone, each one a step for Back.
    fn depth(&self, context: &egui::Context) -> usize {
        if !mobile::is_narrow(context) {
            return 0;
        }
        let overlays = usize::from(self.menu.is_some())
            + usize::from(self.import.is_some())
            + usize::from(self.sync.dialog_open());
        overlays
            + match self.page {
                Page::Calculate => self.calculator.depth(),
                Page::Groups => self.groups.depth(),
                Page::Rifles => self.rifles.depth(),
                Page::Bullets => self.bullets.depth(),
                Page::Targets => self.targets.depth(),
                // Over Calculate, where Back goes.
                Page::Cards => 1,
                Page::Compare => 1 + self.compare.depth(),
                Page::ShotLog => 1 + self.shot_log.depth(),
                // Over Groups.
                Page::Sessions => 1 + self.sessions.depth(),
                // Over the page it was opened from.
                Page::Settings => 1,
            }
    }

    /// Back one view: an open dialog or sheet first. Asks first when
    /// that would drop unsaved changes.
    fn back(&mut self) {
        if self.discard_asked.is_some() {
            return;
        }
        if self.sync.dialog_open() {
            self.sync.close_dialog();
            return;
        }
        if self.import.take().is_some() {
            return;
        }
        if self.menu.take().is_some() {
            return;
        }
        let unsaved = match self.page {
            Page::Groups => self.groups.unsaved(&self.data),
            Page::Rifles => self.rifles.unsaved(&self.data),
            Page::Bullets => self.bullets.unsaved(&self.data),
            Page::Targets => self.targets.unsaved(&self.data),
            Page::ShotLog => self.shot_log.unsaved(&self.data),
            Page::Sessions => self.sessions.unsaved(&self.data),
            Page::Calculate | Page::Cards | Page::Compare | Page::Settings => false,
        };
        if unsaved {
            self.discard_asked = Some(self.now);
        } else {
            self.go_back();
        }
    }

    fn go_back(&mut self) {
        match self.page {
            Page::Calculate => self.calculator.back(),
            Page::Groups => self.groups.back(&self.data),
            Page::Rifles => self.rifles.back(),
            Page::Bullets => self.bullets.back(),
            Page::Targets => self.targets.back(),
            Page::Cards => self.page = Page::Calculate,
            Page::Compare if self.compare.depth() > 0 => self.compare.back(),
            Page::Compare => self.page = Page::Calculate,
            Page::ShotLog if self.shot_log.depth() > 0 => self.shot_log.back(),
            Page::ShotLog => self.page = Page::Calculate,
            Page::Sessions if self.sessions.depth() > 0 => self.sessions.back(),
            Page::Sessions => self.page = Page::Groups,
            Page::Settings => self.page = self.before_settings,
        }
    }

    /// Opens Settings, or closes it again from there.
    fn toggle_settings(&mut self) {
        if self.page == Page::Settings {
            self.page = self.before_settings;
        } else {
            self.before_settings = self.page;
            self.page = Page::Settings;
        }
    }

    /// Opens the sync settings: a sheet on a phone, a window otherwise.
    fn open_sync(&mut self) {
        if self.narrow {
            self.menu = Some(MenuSheet::Sync);
        } else {
            self.sync.window_open = true;
        }
    }

    /// Calculate, with the example rifle while the hunter has no gun of
    /// their own. The example is only shown: nothing it asks to save is.
    fn calculate(&mut self, ui: &mut egui::Ui) -> Vec<Action> {
        let example = self.data.rifles.is_empty() && self.data.shotguns.is_empty();
        let Some((mut rifle, bullet)) = self.example.clone().filter(|_| example) else {
            let mut actions = self.calculator.show(ui, &self.data);
            if std::mem::take(&mut self.calculator.compare_asked) {
                actions.push(Action::CompareLoads);
            }
            return actions;
        };
        rifle.name = tr("Example rifle").to_owned();
        let own_bullets = self.data.bullets.len();
        self.data.rifles.push(rifle);
        self.data.bullets.push(bullet);
        self.data.example = true;
        let mut actions = self.calculator.show(ui, &self.data);
        self.calculator.compare_asked = false;
        self.data.example = false;
        self.data.rifles.clear();
        self.data.bullets.truncate(own_bullets);
        actions.retain(|action| {
            !matches!(
                action,
                Action::SaveTable(_)
                    | Action::SaveRifle(_)
                    | Action::SaveLoad(_)
                    | Action::LogShot(_)
                    | Action::Record(_)
                    | Action::EditLoad(..)
            )
        });
        actions
    }

    #[cfg(target_arch = "wasm32")]
    /// Some editor has changes that aren't saved.
    fn unsaved(&self) -> bool {
        self.groups.has_unsaved(&self.data)
            || self.rifles.unsaved(&self.data)
            || self.bullets.unsaved(&self.data)
            || self.targets.unsaved(&self.data)
            || self.shot_log.unsaved(&self.data)
            || self.sessions.unsaved(&self.data)
    }

    /// "Discard your changes?", when Back would drop them.
    fn discard_dialog(&mut self, context: &egui::Context) {
        let Some(asked_at) = self.discard_asked else {
            return;
        };
        let width = (context.content_rect().width() - 48.0).min(400.0);
        let mut keep = false;
        let mut discard = false;
        let modal = egui::Modal::new(egui::Id::unique("discard-changes")).show(context, |ui| {
            ui.set_width(width);
            ui.heading(tr("Discard your changes?"));
            ui.label(tr("They aren't saved yet."));
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                keep = ui.button(tr("Keep editing")).clicked();
                let ready = crate::widgets::confirm_ready(ui, asked_at);
                discard = ui
                    .add_enabled(
                        ready,
                        egui::Button::new(
                            egui::RichText::new(tr("Discard")).color(ui.visuals().error_fg_color),
                        ),
                    )
                    .clicked();
            });
        });
        if keep || discard || modal.should_close() {
            self.discard_asked = None;
        }
        if discard {
            self.go_back();
        }
    }
}

impl App {
    /// Keeps the Garmin watch's rifles up to date.
    fn run_watch(&mut self, context: &egui::Context) {
        let calculator = &self.calculator;
        let data = &self.data;
        self.watch.poll(
            &self.store,
            context,
            || calculator.watch_subjects(data),
            &self.units,
        );
    }

    /// Syncs with the hunter's other devices, and shows the sync window
    /// and any pairing offer.
    fn run_sync(&mut self, context: &egui::Context) {
        if std::mem::take(&mut self.data_changed) {
            self.sync.changed(context.input(|input| input.time));
        }
        match self.sync.poll(&mut self.store, context) {
            Some(sync::Event::Merged(report)) => {
                self.reload();
                let changes = report.added + report.updated + report.deleted;
                // An Undo on offer stays: it matters more than the news.
                let undo_offered = self
                    .status
                    .as_ref()
                    .is_some_and(|status| status.undo.is_some());
                if !undo_offered {
                    self.report(Ok(if changes == 1 {
                        tr("Synced: 1 change from your other devices").to_owned()
                    } else {
                        trf!("Synced: {} changes from your other devices", changes)
                    }));
                }
            }
            Some(sync::Event::Stopped(message)) => self.report(Ok(message)),
            None => {}
        }
        let mut open = self.sync.window_open;
        egui::Window::new(tr("Sync"))
            .id(egui::Id::unique("sync"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_width(420.0)
            // Beside the sidebar's sync row, where it stays when its content
            // changes.
            .anchor(
                egui::Align2::LEFT_BOTTOM,
                egui::vec2(navigation::width(context) + 12.0, -12.0),
            )
            .show(context, |ui| self.sync.panel(ui, &self.store));
        self.sync.window_open = open;
        self.sync.offer_window(context, &self.store);
    }

    fn set_country(&mut self, country: Option<Country>) {
        self.country = country;
        self.data.country = self.rules_country();
        if let Err(error) = self.store.set_setting(COUNTRY_SETTING, &country) {
            self.report(Err(error));
        }
    }

    /// Shows the app in `language`, or in the device's for `None`.
    fn set_language(&mut self, language: Option<Language>) {
        self.language = language;
        i18n::set(Language::chosen(language));
        if let Err(error) = self.store.set_setting(LANGUAGE_SETTING, &language) {
            self.report(Err(error));
        }
    }

    /// Hands the chosen theme to egui (and to the web page) when it changed.
    pub fn show_theme(&mut self, context: &egui::Context) {
        if self.theme_shown != Some(self.theme) {
            theme::choose(context, self.theme);
            self.theme_shown = Some(self.theme);
            context.request_repaint();
        }
        #[cfg(target_arch = "wasm32")]
        {
            let shown = (self.theme, context.theme());
            // Before the first frame egui doesn't know the system's theme yet.
            let known = self.theme != ThemeChoice::System || context.system_theme().is_some();
            if known && self.page_theme != Some(shown) {
                crate::web::show_theme(self.theme, theme::palette(context));
                self.page_theme = Some(shown);
            }
        }
    }

    fn set_theme(&mut self, context: &egui::Context, choice: ThemeChoice) {
        self.theme = choice;
        self.show_theme(context);
        if let Err(error) = self.store.set_setting(THEME_SETTING, &choice) {
            self.report(Err(error));
        }
    }

    fn units_changed(&mut self, context: &egui::Context) {
        self.units.install(context);
        if let Err(error) = self.store.set_setting(UNIT_SETTINGS, &self.units) {
            self.report(Err(error));
        }
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        // Messages go away by themselves after a while; errors stay.
        let now = context.input(|input| input.time);
        match &self.status {
            Some(status) if !status.error => {
                if self
                    .status_seen
                    .as_ref()
                    .is_none_or(|(text, _)| *text != status.text)
                {
                    self.status_seen = Some((status.text.clone(), now));
                }
                let since = self.status_seen.as_ref().map_or(now, |(_, since)| *since);
                let shown_for = if status.undo.is_some() {
                    UNDO_SECONDS
                } else {
                    STATUS_SECONDS
                };
                if now - since > shown_for {
                    self.status = None;
                } else {
                    context.request_repaint_after(std::time::Duration::from_secs(1));
                }
            }
            _ => self.status_seen = None,
        }
        if let Some(status) = &self.status {
            let mut dismiss = false;
            let mut undo = false;
            if mobile::is_narrow(&context) {
                let frame = egui::Frame::side_top_panel(ui.style());
                let undo_width = if status.undo.is_some() {
                    UNDO_BUTTON_WIDTH + ui.spacing().item_spacing.x
                } else {
                    0.0
                };
                let text_width = (ui.available_width()
                    - frame.total_margin().sum().x
                    - mobile::TOUCH
                    - ui.spacing().item_spacing.x
                    - undo_width)
                    .max(1.0);
                let colour = if status.error {
                    ui.visuals().error_fg_color
                } else {
                    ui.visuals().text_color()
                };
                let text = ui.painter().layout(
                    status.text.clone(),
                    egui::TextStyle::Body.resolve(ui.style()),
                    colour,
                    text_width,
                );
                // Bottom panels otherwise start with an estimated height and can
                // paint their wrapped contents underneath the navigation bar.
                let height = text.size().y.max(mobile::TOUCH)
                    + frame.total_margin().sum().y
                    + ui.visuals().widgets.noninteractive.bg_stroke.width.round();
                egui::Panel::bottom("status")
                    .frame(frame)
                    .exact_size(height)
                    .show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.add(egui::Label::new(text));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                                dismiss = ui
                                    .add_sized(
                                        egui::vec2(mobile::TOUCH, mobile::TOUCH),
                                        egui::Button::new("✖").small(),
                                    )
                                    .clicked();
                                if status.undo.is_some() {
                                    undo =
                                        ui.add(egui::Button::new(tr("Undo")).min_size(egui::vec2(
                                            UNDO_BUTTON_WIDTH,
                                            mobile::TOUCH,
                                        )))
                                        .clicked();
                                }
                            });
                        });
                    });
            } else {
                egui::Panel::bottom("status").show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let text = RichText::new(&status.text);
                        if status.error {
                            ui.colored_label(ui.visuals().error_fg_color, text);
                        } else {
                            ui.label(text);
                        }
                        if status.undo.is_some() {
                            undo = ui.button(tr("Undo")).clicked();
                        }
                        dismiss = ui.small_button("✖").clicked();
                    });
                });
            }
            if undo && let Some(undo) = self.status.take().and_then(|status| status.undo) {
                self.undo(undo);
            } else if dismiss {
                self.status = None;
            }
        }
    }

    /// The dialogs Settings opens.
    fn menu_sheet(&mut self, context: &egui::Context) {
        let Some(sheet) = self.menu else {
            return;
        };
        match sheet {
            MenuSheet::More => self.more_sheet(context),
            MenuSheet::GroupsCsv => self.groups_csv_sheet(context),
            MenuSheet::Install => {
                let shown = mobile::sheet(context, "install", tr("Install on home screen"), |ui| {
                    ui.label(RichText::new(tr("iPhone and iPad (Safari)")).strong());
                    ui.label(tr("Tap the Share button, then Add to Home Screen."));
                    ui.add_space(8.0);
                    ui.label(RichText::new("Android (Chrome)").strong());
                    ui.label(tr(
                        "Open the menu (⋮), then Install app or Add to Home screen.",
                    ));
                    ui.add_space(8.0);
                    ui.weak(tr(
                        "The app then opens full screen from its icon, works without a \
                         connection and keeps your data on this device. Export a backup now \
                         and then.",
                    ));
                });
                if shown.closed {
                    self.menu = None;
                }
            }
            MenuSheet::Watch => {
                let subjects = self.calculator.watch_subjects(&self.data);
                let units = &self.units;
                let watch = &mut self.watch;
                let store = &self.store;
                let shown = mobile::sheet(context, "watch", tr("Garmin watch"), |ui| {
                    watch.panel(ui, store, &subjects, units)
                });
                if shown.closed {
                    self.menu = None;
                }
            }
            MenuSheet::Sync => {
                let shown = mobile::sheet(context, "sync", tr("Sync"), |ui| {
                    self.sync.panel(ui, &self.store)
                });
                if shown.closed {
                    self.menu = None;
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            MenuSheet::Updates => {
                let mut enabled = self.check_updates;
                let mut check = false;
                let updates = &mut self.updates;
                let shown = mobile::sheet(context, "updates", tr("Updates"), |ui| {
                    ui.checkbox(&mut enabled, tr("Check for updates when the app starts"));
                    ui.weak(tr(
                        "The app then asks GitHub, where its releases are kept, for the latest \
                         version. Nothing else is sent. An update is installed only when you \
                         say so, and only if it is signed by the app's maker.",
                    ));
                    ui.add_space(8.0);
                    ui.label(trf!("This is version {}.", crate::VERSION));
                    let busy = matches!(
                        updates.state(),
                        crate::updates::State::Checking | crate::updates::State::Downloading(_)
                    );
                    if ui
                        .add_enabled(!busy, egui::Button::new(tr("Check now")))
                        .clicked()
                    {
                        check = true;
                    }
                    updates.show(ui);
                });
                if enabled != self.check_updates {
                    self.check_updates = enabled;
                    let _ = self.store.set_setting(crate::updates::SETTING, &enabled);
                    check |= enabled;
                }
                if check {
                    self.updates.check(context);
                }
                if shown.closed {
                    self.menu = None;
                }
            }
            MenuSheet::Country => {
                let current = self.country;
                let shown = mobile::sheet(context, "country", tr("Hunting rules"), |ui| {
                    let mut chosen = None;
                    for country in Country::ALL.map(Some).into_iter().chain([None]) {
                        let (title, detail) = country_choice(country);
                        let row = mobile::list_row(ui, title, detail, current == country);
                        if let Some(country) = country {
                            flag_in_row(ui, &row, country);
                        }
                        if row.clicked() {
                            chosen = Some(country);
                        }
                    }
                    chosen
                });
                if let Some(country) = shown.inner {
                    self.set_country(country);
                    self.menu = None;
                } else if shown.closed {
                    self.menu = None;
                }
            }
            MenuSheet::Purpose => {
                let current = self.purpose.unwrap_or(Purpose::Hunting);
                let shown = mobile::sheet(context, "purpose", tr("Use for"), |ui| {
                    let mut chosen = None;
                    for purpose in [Purpose::Hunting, Purpose::Shooting] {
                        if mobile::list_row(
                            ui,
                            purpose.name(),
                            purpose.detail(),
                            current == purpose,
                        )
                        .clicked()
                        {
                            chosen = Some(purpose);
                        }
                    }
                    chosen
                });
                if let Some(purpose) = shown.inner {
                    self.set_purpose(purpose);
                    self.menu = None;
                } else if shown.closed {
                    self.menu = None;
                }
            }
            MenuSheet::About => {
                let shown = mobile::sheet(context, "about", tr("About"), settings::about);
                if shown.closed {
                    self.menu = None;
                }
            }
            MenuSheet::WhatsNew => {
                self.news_seen();
                let shown = mobile::sheet(
                    context,
                    "whats-new",
                    tr("What's new"),
                    crate::changelog::show,
                );
                if shown.closed {
                    self.menu = None;
                }
            }
            MenuSheet::Units => {
                let shown = mobile::sheet(context, "units", tr("Units"), |ui| {
                    units::menu(ui, &mut self.units)
                });
                if shown.inner {
                    self.units_changed(context);
                }
                if shown.closed {
                    self.menu = None;
                }
            }
            MenuSheet::Language => {
                let current = self.language;
                let shown = mobile::sheet(context, "language", tr("Language"), |ui| {
                    let mut chosen = None;
                    let system = Language::system().own_name();
                    if mobile::list_row(ui, tr("System"), system, current.is_none()).clicked() {
                        chosen = Some(None);
                    }
                    for language in Language::ALL {
                        let row = mobile::list_row(
                            ui,
                            language.own_name(),
                            "",
                            current == Some(language),
                        );
                        if row.clicked() {
                            chosen = Some(Some(language));
                        }
                    }
                    chosen
                });
                if let Some(language) = shown.inner {
                    self.set_language(language);
                    self.menu = None;
                } else if shown.closed {
                    self.menu = None;
                }
            }
        }
    }
}

/// A flag at the right of a phone list row, before its chevron.
fn flag_in_row(ui: &egui::Ui, row: &egui::Response, country: Country) {
    let height = 16.0;
    let left = row.rect.right() - 34.0 - crate::flags::width(country, height);
    crate::flags::paint(
        ui.painter(),
        egui::pos2(left, row.rect.center().y),
        country,
        height,
    );
}

/// A country choice's name and what it means.
fn country_choice(country: Option<Country>) -> (&'static str, &'static str) {
    match country {
        Some(country) => (i18n::country_name(country), country.rules().law),
        None => (
            tr("None"),
            tr("No legal checks, just the ethical guidelines"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mobile_notice_fits_above_navigation_from_the_first_frame() {
        for language in Language::ALL {
            for (width, height) in [(320.0, 568.0), (390.0, 844.0), (600.0, 800.0)] {
                let context = egui::Context::default();
                theme::apply(&context);
                let store = Store::open_in_memory().unwrap();
                store
                    .set_setting(LANGUAGE_SETTING, &Some(language))
                    .unwrap();
                let mut app = App::new(store);
                assert!(app.status.is_none(), "nothing is said at the start");
                let message = tr("Scope deleted; rifles that had it now have none").repeat(2);
                app.report(Ok(message.clone()));
                for time in [0.0, 1.0, STATUS_SECONDS + 0.1] {
                    let expired = time > STATUS_SECONDS;
                    let mut output = context.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(width, height),
                            )),
                            time: Some(time),
                            ..Default::default()
                        },
                        |ui| {
                            mobile::apply_style(&context);
                            app.phone_header(ui);
                            app.tab_bar(ui);
                            let above_tabs = ui.available_rect_before_wrap();
                            app.status_bar(ui);
                            let tabs = egui::containers::panel::PanelState::load(
                                &context,
                                ui.scope_id().with_salt(egui::IdSalt::new("tabs")),
                            )
                            .unwrap()
                            .outer_rect;
                            assert!(
                                (tabs.bottom() - height).abs() <= 0.5,
                                "navigation must stay on screen from the first frame"
                            );
                            if expired {
                                assert_eq!(
                                    ui.available_rect_before_wrap(),
                                    above_tabs,
                                    "expired notice must release all of its space"
                                );
                            } else {
                                let status = egui::containers::panel::PanelState::load(
                                    &context,
                                    ui.scope_id().with_salt(egui::IdSalt::new("status")),
                                )
                                .unwrap()
                                .outer_rect;
                                assert!(
                                    status.bottom() <= tabs.top() + 0.5,
                                    "notice overlaps the navigation"
                                );
                            }
                        },
                    );
                    let rendered = output.shapes.iter().find_map(|shape| {
                        if let egui::epaint::Shape::Text(text) = &shape.shape
                            && text.galley.job.text == message
                        {
                            return Some((
                                shape.clip_rect,
                                egui::Rect::from_min_size(text.pos, text.galley.size()),
                            ));
                        }
                        None
                    });
                    if expired {
                        assert!(app.status.is_none());
                        assert!(rendered.is_none());
                    } else {
                        let (clip, text) = rendered.expect("the update message must be painted");
                        assert!(
                            clip.expand(0.5).contains_rect(text),
                            "message is clipped: {language:?}, {width}x{height}, {time}: text={text:?}, clip={clip:?}"
                        );
                    }
                    output.textures_delta.clear();
                }
            }
        }
    }

    /// Every text the frame painted.
    fn painted(output: &egui::FullOutput) -> Vec<String> {
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                egui::epaint::Shape::Text(text) => Some(text.galley.job.text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn rifle_history_sessions_and_velocities_draw_in_both_themes() {
        for choice in [ThemeChoice::Dark, ThemeChoice::Sun] {
            for width in [1200.0, 390.0] {
                let context = egui::Context::default();
                theme::apply(&context);
                let store = Store::open_in_memory().unwrap();
                store.set_setting(THEME_SETTING, &choice).unwrap();
                store
                    .set_setting(PURPOSE_SETTING, &Purpose::Shooting)
                    .unwrap();
                let mut app = App::new(store);
                app.apply(Action::LoadDemo);
                let mut frame = eframe::Frame::_new_kittest();
                let mut run = |app: &mut App| {
                    let mut texts = Vec::new();
                    for _ in 0..3 {
                        let mut output = context.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(width, 2400.0),
                                )),
                                ..Default::default()
                            },
                            |ui| eframe::App::ui(app, ui, &mut frame),
                        );
                        texts = painted(&output);
                        output.textures_delta.clear();
                    }
                    texts
                };
                let rifle = app
                    .data
                    .rifles
                    .iter()
                    .find(|rifle| rifle.fitted_barrel_id.is_some())
                    .cloned()
                    .expect("the demo has a rifle with barrels");
                app.rifles.edit_load(&rifle, "");
                app.page = Page::Rifles;
                let texts = run(&mut app);
                if width < 640.0 {
                    let right: f32 = context
                        .data(|memory| {
                            memory.get_temp(egui::Id::unique(crate::rifles::EDITOR_RIGHT))
                        })
                        .expect("the editor was drawn");
                    assert!(right <= width + 0.5, "the rifle editor ends at {right}");
                }
                for expected in ["Round counts", "Since clean", "Barrels", "Recent rounds"] {
                    assert!(texts.iter().any(|t| t == expected), "{expected} at {width}");
                }

                let session = app.data.groups.sessions[0].clone();
                app.page = Page::Sessions;
                app.sessions.open(&session, &app.data);
                let texts = run(&mut app);
                assert!(texts.iter().any(|t| t == "Edit session"), "at {width}");

                let group = app
                    .data
                    .groups
                    .groups
                    .iter()
                    .find(|group| {
                        crate::groups::details::velocity::shot_velocities(&group.marks)
                            .iter()
                            .flatten()
                            .count()
                            >= 5
                    })
                    .cloned()
                    .expect("a demo group has velocities");
                app.apply(Action::OpenGroup(group.id.clone()));
                assert!(app.page == Page::Groups);
                let texts = run(&mut app);
                assert!(
                    texts.iter().any(|t| t == "Velocity × vertical"),
                    "the chart at {width}"
                );
            }
        }
    }

    #[test]
    fn every_page_draws_in_both_themes_on_a_desktop_and_a_phone() {
        for choice in [ThemeChoice::Dark, ThemeChoice::Sun] {
            for width in [1200.0, 390.0] {
                let context = egui::Context::default();
                theme::apply(&context);
                let store = Store::open_in_memory().unwrap();
                store.set_setting(THEME_SETTING, &choice).unwrap();
                store
                    .set_setting(PURPOSE_SETTING, &Purpose::Hunting)
                    .unwrap();
                let mut app = App::new(store);
                app.apply(Action::LoadDemo);
                assert!(!app.data.rifles.is_empty(), "the demo data loads");
                let mut frame = eframe::Frame::_new_kittest();
                let views = [
                    (Page::Calculate, None),
                    (Page::Groups, None),
                    (Page::Rifles, None),
                    (Page::Bullets, None),
                    (Page::Targets, None),
                    (Page::Cards, None),
                    (Page::Compare, None),
                    (Page::ShotLog, None),
                    (Page::Sessions, None),
                    (Page::Settings, None),
                    (Page::Calculate, Some(MenuSheet::GroupsCsv)),
                    (Page::Settings, Some(MenuSheet::About)),
                    (Page::Settings, Some(MenuSheet::WhatsNew)),
                    (Page::Settings, Some(MenuSheet::Country)),
                ];
                for (page, menu) in views {
                    app.page = page;
                    app.menu = menu;
                    for _ in 0..2 {
                        let mut output = context.run_ui(
                            egui::RawInput {
                                screen_rect: Some(egui::Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(width, 844.0),
                                )),
                                ..Default::default()
                            },
                            |ui| eframe::App::ui(&mut app, ui, &mut frame),
                        );
                        output.textures_delta.clear();
                    }
                }
                let expected = match choice {
                    ThemeChoice::Sun => &theme::SUN,
                    _ => &theme::DARK,
                };
                assert_eq!(theme::palette(&context), expected, "{choice:?}");
                assert_eq!(context.global_style().visuals.dark_mode, expected.dark);
            }
        }
    }

    #[test]
    fn the_theme_is_kept_on_the_device() {
        let context = egui::Context::default();
        theme::apply(&context);
        let store = Store::open_in_memory().unwrap();
        let mut app = App::new(store);
        assert_eq!(
            app.theme,
            ThemeChoice::System,
            "as the device is set until a look is chosen"
        );
        app.set_theme(&context, ThemeChoice::Sun);
        assert_eq!(theme::palette(&context), &theme::SUN);
        let saved: Option<ThemeChoice> = app.store.setting(THEME_SETTING).unwrap();
        assert_eq!(saved, Some(ThemeChoice::Sun));
        app.set_theme(&context, ThemeChoice::System);
        assert_eq!(
            theme::palette(&context),
            &theme::DARK,
            "no system theme: Dark"
        );
    }

    #[test]
    fn a_deleted_group_comes_back_with_undo_and_its_rounds_follow_it() {
        use crate::groups::rounds::{self, RoundSync};
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        assert_eq!(
            app.data.groups.groups.len(),
            crate::groups::demo::GROUP_COUNT,
            "the demo groups"
        );
        let mut group = app.data.groups.groups[0].clone();
        group.count_rounds = true;
        let entry = rounds::sync(&group, None, true);
        assert!(
            matches!(entry, RoundSync::Save(_)),
            "a counted group logs its rounds"
        );
        app.apply(Action::SaveGroup(Box::new(GroupSave {
            group: group.clone(),
            session: None,
            photo: None,
            rounds: entry,
            view: None,
        })));
        let logged = rounds::entry_for(&app.data.groups.round_log, &group.id).cloned();
        assert_eq!(
            logged.as_ref().map(|entry| entry.rounds as usize),
            Some(group.shot_count())
        );

        app.apply(Action::DeleteGroup(group.id.clone()));
        assert!(app.data.groups.groups.iter().all(|g| g.id != group.id));
        assert!(rounds::entry_for(&app.data.groups.round_log, &group.id).is_none());
        let status = app.status.take().expect("Undo is offered");
        assert!(!status.error);
        app.undo(status.undo.expect("with the group"));
        let back = app.data.groups.groups.iter().find(|g| g.id == group.id);
        assert_eq!(back.map(|g| &g.marks), Some(&group.marks));
        assert_eq!(
            rounds::entry_for(&app.data.groups.round_log, &group.id).map(|e| e.rounds),
            logged.map(|entry| entry.rounds)
        );
        assert!(app.page == Page::Groups, "the group is shown again");
    }

    #[test]
    fn a_failed_group_save_saves_nothing_that_goes_with_it() {
        use crate::groups::rounds;
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        let logged = app.data.groups.round_log.clone();
        let mut group = app.data.groups.groups[0].clone();
        group.id = String::new();
        group.count_rounds = true;
        let entry = rounds::sync(&group, None, true);
        app.apply(Action::SaveGroup(Box::new(GroupSave {
            group,
            session: Some(ballistics_store::Session::new(1_000)),
            photo: None,
            rounds: entry,
            view: None,
        })));
        assert!(app.status.as_ref().is_some_and(|status| status.error));
        assert_eq!(
            app.data.groups.round_log, logged,
            "no orphan round log entry"
        );
        assert_eq!(app.data.groups.sessions.len(), 1, "only the demo's session");
    }

    #[test]
    fn a_photo_keeps_its_record_only_with_a_group_on_it() {
        let context = egui::Context::default();
        let mut app = App::new(Store::open_in_memory().unwrap());
        let photos = app.photo_store(&context);
        let jpeg = b"not really a jpeg".to_vec();
        let id = ballistics_store::photo_id(&jpeg);
        app.apply(Action::KeepPhoto(Box::new(groups_vision::ImportedPhoto {
            id: id.clone(),
            jpeg: jpeg.clone(),
            width_px: 40,
            height_px: 30,
            thumbnail: b"small".to_vec(),
            taken: None,
        })));
        assert!(app.data.groups.photos.is_empty(), "no record while marking");
        assert_eq!(photos.get(&id).take(), Some(Ok(Some(jpeg))));
        assert_eq!(
            photos.get_thumbnail(&id).take(),
            Some(Ok(Some(b"small".to_vec())))
        );

        let mut photo = Photo::new(id.clone(), 40, 30);
        photo.taken_at = Some(1_000);
        app.apply(Action::SaveGroup(Box::new(GroupSave {
            group: Group::on_photo(&id, 1_000),
            session: None,
            photo: Some(photo),
            rounds: RoundSync::Nothing,
            view: None,
        })));
        let kept = app.data.groups.photos.iter().find(|photo| photo.id == id);
        assert_eq!(kept.map(|photo| photo.taken_at), Some(Some(1_000)));

        // A record left without a group goes at the next start.
        let mut orphan = Photo::new(ballistics_store::photo_id(b"other"), 10, 10);
        app.store.save_photo(&mut orphan).unwrap();
        crate::groups::forget_unmarked_photos(&app.store);
        let left: Vec<String> = app
            .store
            .photos()
            .unwrap()
            .into_iter()
            .map(|p| p.id)
            .collect();
        assert_eq!(left, [id]);
    }

    #[test]
    fn mobile_errors_stay_visible_after_the_notice_timeout() {
        let context = egui::Context::default();
        theme::apply(&context);
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.status = Some(Status {
            text: "An error that needs attention".into(),
            error: true,
            undo: None,
        });
        for time in [0.0, STATUS_SECONDS + 1.0] {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(390.0, 844.0),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    mobile::apply_style(&context);
                    app.phone_header(ui);
                    app.tab_bar(ui);
                    app.status_bar(ui);
                },
            );
            assert!(app.status.as_ref().is_some_and(|status| status.error));
            output.textures_delta.clear();
        }
    }
    /// Runs the app for a few frames at a size, returning the texts of the
    /// last one.
    fn frames(app: &mut App, context: &egui::Context, width: f32) -> Vec<String> {
        let mut frame = eframe::Frame::_new_kittest();
        let mut texts = Vec::new();
        for _ in 0..3 {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(width, 844.0),
                    )),
                    ..Default::default()
                },
                |ui| eframe::App::ui(app, ui, &mut frame),
            );
            texts = painted(&output);
            output.textures_delta.clear();
        }
        texts
    }

    #[test]
    fn the_first_start_asks_nothing_and_already_answers() {
        for width in [1280.0, 390.0] {
            let context = egui::Context::default();
            theme::apply(&context);
            let mut app = App::new(Store::open_in_memory().unwrap());
            assert!(app.page == Page::Calculate, "the first page is Calculate");
            assert!(app.status.is_none() && app.menu.is_none());
            assert!(app.purpose.is_none(), "hunting or not is never asked");
            assert!(app.hunting(), "hunting until the hunter says otherwise");
            let texts = frames(&mut app, &context, width);
            let shown = |text: &str| texts.iter().any(|painted| painted.contains(text));
            assert!(shown("This is an example rifle"), "at {width}: {texts:?}");
            // The example gives an answer: a hold in clicks. (On a phone
            // the card says only that; the tiles say what the shot is.)
            assert!(shown("click"), "the example gives a hold: {texts:?}");
            assert_eq!(shown("Moose at 150 m"), width >= 640.0);
            assert!(
                !shown("Welcome") && !shown("Where do you hunt?"),
                "no question at the start"
            );
            assert!(!shown("Log this shot"), "the example's shots aren't logged");
            // The example is shown, never saved.
            assert!(app.data.rifles.is_empty() && app.data.bullets.is_empty());
            assert!(app.store.rifles().unwrap().is_empty());
            assert!(app.store.bullets().unwrap().is_empty());
        }
    }

    #[test]
    fn the_example_goes_when_there_is_a_gun() {
        let context = egui::Context::default();
        theme::apply(&context);
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        assert!(app.status.is_none(), "loading the demo says nothing");
        let texts = frames(&mut app, &context, 1280.0);
        assert!(texts.iter().all(|text| !text.contains("example rifle")));
        assert!(texts.iter().any(|text| text == "Log this shot"));
    }

    #[test]
    fn an_update_marks_whats_new_and_says_nothing() {
        let store = Store::open_in_memory().unwrap();
        store.set_setting(SEEN_VERSION, &"0.8.7").unwrap();
        let mut app = App::new(store);
        assert!(app.status.is_none(), "no notice pops up");
        assert!(app.news_unseen);
        let seen: Option<String> = app.store.setting(SEEN_VERSION).unwrap();
        assert_eq!(seen.as_deref(), Some("0.8.7"), "until What's new is opened");
        let context = egui::Context::default();
        theme::apply(&context);
        app.page = Page::Settings;
        app.menu = Some(MenuSheet::WhatsNew);
        frames(&mut app, &context, 390.0);
        assert!(!app.news_unseen);
        let seen: Option<String> = app.store.setting(SEEN_VERSION).unwrap();
        assert_eq!(seen.as_deref(), Some(crate::VERSION));
        // A first start has nothing to catch up on.
        let fresh = App::new(Store::open_in_memory().unwrap());
        assert!(!fresh.news_unseen);
    }

    #[test]
    fn a_deleted_rifle_comes_back_with_its_loads_barrels_and_rounds() {
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        let rifle = app
            .data
            .rifles
            .iter()
            .find(|rifle| {
                rifle.fitted_barrel_id.is_some()
                    && app.data.loads.iter().any(|load| load.rifle_id == rifle.id)
            })
            .cloned()
            .expect("a demo rifle has a barrel and a load");
        let of_rifle = |app: &App| {
            (
                app.data
                    .loads
                    .iter()
                    .filter(|l| l.rifle_id == rifle.id)
                    .count(),
                app.data
                    .groups
                    .barrels
                    .iter()
                    .filter(|b| b.rifle_id == rifle.id)
                    .count(),
                app.data
                    .groups
                    .round_log
                    .iter()
                    .filter(|e| e.rifle_id == rifle.id)
                    .count(),
                app.data
                    .groups
                    .cleans
                    .iter()
                    .filter(|c| c.rifle_id == rifle.id)
                    .count(),
            )
        };
        let before = of_rifle(&app);
        assert!(before.0 > 0 && before.1 > 0, "{before:?}");

        app.apply(Action::DeleteRifle(rifle.id.clone()));
        assert!(app.data.rifles.iter().all(|other| other.id != rifle.id));
        assert_eq!(of_rifle(&app), (0, 0, 0, 0), "what belongs to it goes too");
        let status = app.status.take().expect("the delete is reported");
        assert!(!status.error);
        app.undo(status.undo.expect("Undo is offered"));
        let back = app.data.rifles.iter().find(|other| other.id == rifle.id);
        assert_eq!(back.map(|rifle| &rifle.name), Some(&rifle.name));
        assert_eq!(
            back.and_then(|rifle| rifle.fitted_barrel_id.clone()),
            rifle.fitted_barrel_id
        );
        assert_eq!(of_rifle(&app), before, "all of it is back");
    }

    #[test]
    fn deletes_of_every_kind_can_be_undone() {
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        let counts = |app: &App| {
            [
                app.data.bullets.len(),
                app.data.loads.len(),
                app.data.scopes.len(),
                app.data
                    .rifles
                    .iter()
                    .filter(|r| r.scope_id.is_some())
                    .count(),
                app.data.targets.len(),
                app.data.shotguns.len(),
                app.data.shells.len(),
                app.data.shotgun_loads.len(),
                app.data.groups.sessions.len(),
                app.data
                    .groups
                    .groups
                    .iter()
                    .filter(|g| g.session_id.is_some())
                    .count(),
            ]
        };
        let before = counts(&app);
        let bullet = app
            .data
            .loads
            .first()
            .map(|load| load.bullet_id.clone())
            .expect("a demo load");
        let deletes = [
            Action::DeleteBullet(bullet),
            Action::DeleteScope(app.data.scopes[0].id.clone()),
            Action::DeleteTarget(app.data.targets[0].id.clone()),
            Action::DeleteShotgun(app.data.shotguns[0].id.clone()),
            Action::DeleteShell(app.data.shotgun_loads[0].shell_id.clone()),
            Action::DeleteShotgunLoad(app.data.shotgun_loads[0].id.clone()),
            Action::DeleteLoad(app.data.loads[0].id.clone()),
            Action::Record(Box::new(crate::records::Change::DeleteSession(
                app.data.groups.sessions[0].id.clone(),
            ))),
        ];
        for delete in deletes {
            app.apply(delete);
            assert_ne!(counts(&app), before, "something was deleted");
            let status = app.status.take().expect("the delete is reported");
            assert!(!status.error, "{}", status.text);
            app.undo(status.undo.expect("Undo is offered"));
            assert!(!app.status.as_ref().is_some_and(|status| status.error));
            assert_eq!(counts(&app), before, "and Undo put it back");
        }
    }

    #[test]
    fn the_night_look_paints_nothing_but_red() {
        for width in [1280.0, 390.0] {
            let context = egui::Context::default();
            theme::apply(&context);
            let store = Store::open_in_memory().unwrap();
            store
                .set_setting(THEME_SETTING, &ThemeChoice::Night)
                .unwrap();
            let mut app = App::new(store);
            app.apply(Action::LoadDemo);
            let mut frame = eframe::Frame::_new_kittest();
            for page in [Page::Calculate, Page::Rifles, Page::Groups, Page::Settings] {
                app.page = page;
                let mut meshes = Vec::new();
                for _ in 0..3 {
                    let mut output = context.run_ui(
                        egui::RawInput {
                            screen_rect: Some(egui::Rect::from_min_size(
                                egui::Pos2::ZERO,
                                egui::vec2(width, 844.0),
                            )),
                            ..Default::default()
                        },
                        |ui| eframe::App::ui(&mut app, ui, &mut frame),
                    );
                    output.textures_delta.clear();
                    meshes = context.tessellate(output.shapes, output.pixels_per_point);
                }
                assert_eq!(theme::palette(&context), &theme::NIGHT);
                let mut vertices = 0;
                for primitive in &meshes {
                    let egui::epaint::Primitive::Mesh(mesh) = &primitive.primitive else {
                        continue;
                    };
                    for vertex in &mesh.vertices {
                        vertices += 1;
                        assert_eq!(
                            (vertex.color.g(), vertex.color.b()),
                            (0, 0),
                            "{:?} at {:?} isn't red",
                            vertex.color,
                            vertex.pos
                        );
                    }
                }
                assert!(vertices > 100, "the page was painted");
            }
        }
    }

    #[test]
    fn settings_opens_over_a_page_and_goes_back_to_it() {
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.page = Page::Groups;
        app.toggle_settings();
        assert!(app.page == Page::Settings);
        app.toggle_settings();
        assert!(app.page == Page::Groups, "back where it was opened from");
        app.toggle_settings();
        app.back();
        assert!(app.page == Page::Groups, "Back leaves Settings too");
        // Sessions belong to Groups, cards and the shot log to Calculate.
        app.page = Page::Sessions;
        app.back();
        assert!(app.page == Page::Groups);
        app.page = Page::Cards;
        app.back();
        assert!(app.page == Page::Calculate);
    }
    #[test]
    fn undoing_a_scope_delete_keeps_what_the_rifle_changed_since() {
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        let scope = app.data.scopes[0].id.clone();
        let mut rifle = app.data.rifles[0].clone();
        rifle.scope_id = Some(scope.clone());
        rifle.reticle_id = Some(PLAIN_CROSSHAIR.to_owned());
        app.apply(Action::SaveRifle(rifle.clone()));

        app.apply(Action::DeleteScope(scope.clone()));
        let after_delete = app.data.rifles.iter().find(|r| r.id == rifle.id).unwrap();
        assert_eq!(after_delete.scope_id, None, "the rifle loses the scope");
        // The range table changes while Undo is still on offer.
        let mut changed = after_delete.clone();
        changed.table.end_m += 100.0;
        app.apply(Action::SaveTable(changed.clone()));
        let status = app.status.take().expect("Undo still stands");
        app.undo(status.undo.expect("Undo is offered"));

        let back = app.data.rifles.iter().find(|r| r.id == rifle.id).unwrap();
        assert_eq!(back.scope_id, Some(scope), "the scope is back on the rifle");
        assert_eq!(back.reticle_id.as_deref(), Some(PLAIN_CROSSHAIR));
        assert_eq!(
            back.table.end_m, changed.table.end_m,
            "and the edit is kept"
        );
    }

    #[test]
    fn a_message_said_twice_gets_its_time_twice() {
        let context = egui::Context::default();
        theme::apply(&context);
        let mut app = App::new(Store::open_in_memory().unwrap());
        let show = |app: &mut App, time: f64| {
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(390.0, 844.0),
                    )),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| app.status_bar(ui),
            );
            output.textures_delta.clear();
        };
        app.report(Ok("Shot deleted".to_owned()));
        show(&mut app, 0.0);
        // The same words again, just before the first would go.
        app.report(Ok("Shot deleted".to_owned()));
        show(&mut app, STATUS_SECONDS - 1.0);
        show(&mut app, STATUS_SECONDS + 1.0);
        assert!(app.status.is_some(), "the second message has its own time");
        show(&mut app, 2.0 * STATUS_SECONDS);
        assert!(app.status.is_none());
    }

    #[test]
    fn field_mode_is_only_on_where_it_is_drawn() {
        let context = egui::Context::default();
        theme::apply(&context);
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        app.calculator.set_field_mode(true);
        let texts = frames(&mut app, &context, 390.0);
        assert!(app.calculator.in_field_mode());
        assert!(
            texts.iter().any(|text| text == "‹ Calculate"),
            "the field view is shown, with its way back to the page"
        );
        // A shotgun has no hold: the page comes back, with its header.
        let shotgun = app.data.shotguns[0].id.clone();
        app.calculator.inputs.rifle_id = Some(shotgun);
        frames(&mut app, &context, 390.0);
        assert!(!app.calculator.in_field_mode());
        // And it doesn't come back by itself with the next rifle.
        app.calculator.inputs.rifle_id = Some(app.data.rifles[0].id.clone());
        app.calculator.inputs.bullet_id = None;
        let texts = frames(&mut app, &context, 390.0);
        assert!(!app.calculator.in_field_mode());
        assert!(texts.iter().all(|text| text != "‹ Calculate"));
    }

    #[test]
    fn the_phones_more_menu_logs_the_shot_and_opens_field_mode() {
        let context = egui::Context::default();
        theme::apply(&context);
        // The example rifle has a hold, but its shots aren't kept.
        let mut fresh = App::new(Store::open_in_memory().unwrap());
        frames(&mut fresh, &context, 390.0);
        assert!(fresh.calculator.has_hold() && !fresh.calculator.can_log());
        fresh.calculator.log_shot();
        frames(&mut fresh, &context, 390.0);
        assert!(fresh.data.shots.is_empty() && fresh.page == Page::Calculate);

        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        let texts = frames(&mut app, &context, 390.0);
        assert!(
            texts
                .iter()
                .all(|text| text != "Field mode" && text != "Log this shot" && text != "Cards"),
            "the menu's matters are off the calculation: {texts:?}"
        );
        assert!(app.calculator.can_log());
        // The menu lists them.
        app.menu = Some(MenuSheet::More);
        let texts = frames(&mut app, &context, 390.0);
        for row in [
            "Field mode",
            "Log this shot",
            "Cards",
            "Shot log",
            "Sessions",
        ] {
            assert!(texts.iter().any(|text| text == row), "{row} in More");
        }
        app.menu = None;
        // Log this shot, as the menu asks for it.
        app.calculator.log_shot();
        frames(&mut app, &context, 390.0);
        assert_eq!(app.data.shots.len(), 1, "the shot is in the log");
        assert!(app.page == Page::ShotLog, "and open there");
        // A shotgun has no hold to log or to show in field mode.
        app.page = Page::Calculate;
        app.calculator.inputs.rifle_id = Some(app.data.shotguns[0].id.clone());
        frames(&mut app, &context, 390.0);
        assert!(!app.calculator.has_hold() && !app.calculator.can_log());
    }
    #[test]
    fn compare_opens_from_calculate_draws_every_view_and_is_kept() {
        use crate::compare::{Curve, HoldIn, Loads, RifleView, Settings, ShotView};
        for choice in [ThemeChoice::Dark, ThemeChoice::Sun, ThemeChoice::Night] {
            for width in [1300.0, 390.0] {
                let context = egui::Context::default();
                theme::apply(&context);
                let store = Store::open_in_memory().unwrap();
                store.set_setting(THEME_SETTING, &choice).unwrap();
                store
                    .set_setting(PURPOSE_SETTING, &Purpose::Hunting)
                    .unwrap();
                let mut app = App::new(store);
                app.apply(Action::LoadDemo);
                frames(&mut app, &context, width);

                // The rifle on Calculate: its bullets side by side.
                let rifle = app
                    .data
                    .rifles
                    .iter()
                    .find(|rifle| rifle.caliber == "308-win")
                    .unwrap()
                    .clone();
                app.calculator.set_gun(rifle.id.clone());
                app.apply(Action::CompareLoads);
                assert!(app.page == Page::Compare);
                assert_eq!(app.compare.settings.saved.len(), 1);
                assert_eq!(app.compare.depth(), 1, "open over the list");
                for view in [RifleView::Curves, RifleView::Ranges, RifleView::Shot] {
                    for (curve, hold_in) in [
                        (Curve::Drop, HoldIn::Clicks),
                        (Curve::Wind, HoldIn::Mil),
                        (Curve::Energy, HoldIn::Moa),
                        (Curve::Velocity, HoldIn::Length),
                    ] {
                        let saved = &mut app.compare.settings.saved[0];
                        (saved.rifle_view, saved.curve, saved.hold_in) = (view, curve, hold_in);
                        let texts = frames(&mut app, &context, width);
                        assert!(
                            texts.iter().any(|text| text.contains(&rifle.name)),
                            "{view:?} {curve:?} {width}: {texts:?}"
                        );
                    }
                }
                // Two loads have their difference; none, or no target, still draw.
                let saved = &mut app.compare.settings.saved[0];
                saved.rifle_view = RifleView::Ranges;
                let Loads::Rifles(loads) = &mut saved.loads else {
                    panic!("rifle loads");
                };
                loads.truncate(2);
                let texts = frames(&mut app, &context, width);
                assert!(texts.iter().any(|text| text == "Difference"), "{texts:?}");
                let saved = &mut app.compare.settings.saved[0];
                saved.target_id = None;
                for view in [RifleView::Curves, RifleView::Ranges, RifleView::Shot] {
                    app.compare.settings.saved[0].rifle_view = view;
                    frames(&mut app, &context, width);
                }
                let Loads::Rifles(loads) = &mut app.compare.settings.saved[0].loads else {
                    panic!("rifle loads");
                };
                loads.clear();
                frames(&mut app, &context, width);

                // A shotgun's shells: their patterns on a bird, and their numbers.
                app.page = Page::Calculate;
                let shotgun = app.data.shotguns[0].id.clone();
                app.calculator.set_gun(shotgun);
                app.apply(Action::CompareLoads);
                assert_eq!(app.compare.settings.saved.len(), 2);
                app.compare.settings.saved[0].target_id = Some("mallard".to_owned());
                for view in [ShotView::Patterns, ShotView::Numbers] {
                    app.compare.settings.saved[0].shot_view = view;
                    // A load is worked out a frame.
                    for _ in 0..3 {
                        frames(&mut app, &context, width);
                    }
                }
                app.compare.settings.saved[0].shot_view = ShotView::Patterns;
                let texts = frames(&mut app, &context, width);
                assert!(
                    texts
                        .iter()
                        .any(|text| text.contains("pellets on the hit area")),
                    "{texts:?}"
                );

                // It is kept on the device, and read again at the next start.
                let kept: Settings = app
                    .store
                    .setting(crate::compare::SETTINGS)
                    .unwrap()
                    .expect("kept");
                assert_eq!(kept, app.compare.settings);

                // A deleted comparison comes back with Undo, where it was.
                let before = app.compare.settings.clone();
                let gone = app.compare.settings.saved.remove(1);
                app.compare.deleted = Some((1, gone));
                frames(&mut app, &context, width);
                let status = app.status.take().expect("Undo is offered");
                assert_eq!(status.text, "Comparison deleted");
                app.undo(status.undo.expect("an undo"));
                assert_eq!(app.compare.settings, before);

                // Back: to the list, then to Calculate.
                app.go_back();
                assert!(app.page == Page::Compare && app.compare.depth() == 0);
                app.go_back();
                assert!(app.page == Page::Calculate);
            }
        }
    }

    #[test]
    fn the_phones_menu_opens_the_comparison_of_the_gun_on_calculate() {
        let context = egui::Context::default();
        theme::apply(&context);
        let mut app = App::new(Store::open_in_memory().unwrap());
        // With the example rifle alone there is nothing of the hunter's to
        // compare: the page says so, and keeps nothing.
        app.apply(Action::CompareLoads);
        assert!(app.page == Page::Calculate && app.compare.settings.saved.is_empty());
        app.page = Page::Compare;
        let texts = frames(&mut app, &context, 390.0);
        assert!(
            texts.iter().any(|text| text.starts_with("Add a gun")),
            "{texts:?}"
        );
        app.page = Page::Calculate;

        app.apply(Action::LoadDemo);
        frames(&mut app, &context, 390.0);
        app.menu = Some(MenuSheet::More);
        let texts = frames(&mut app, &context, 390.0);
        assert!(
            texts.iter().any(|text| text == "Compare"),
            "Compare in More"
        );
        assert!(
            texts.iter().all(|text| text != "Compare loads"),
            "the phone's page has no button for it: {texts:?}"
        );
    }

    #[test]
    fn marks_and_barrel_changes_can_be_undone() {
        use crate::records::Change;
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        let rifle = app
            .data
            .rifles
            .iter()
            .find(|rifle| rifle.fitted_barrel_id.is_some())
            .cloned()
            .expect("a demo rifle has a barrel fitted");
        let barrel = rifle.fitted_barrel_id.clone().unwrap();
        let state = |app: &App| {
            let groups = &app.data.groups;
            let fitted = app
                .data
                .rifles
                .iter()
                .find(|other| other.id == rifle.id)
                .and_then(|rifle| rifle.fitted_barrel_id.clone());
            let retired = groups
                .barrels
                .iter()
                .find(|other| other.id == barrel)
                .map(|barrel| barrel.retired_at.is_some());
            (
                groups.cleans.len(),
                groups.zero_resets.len(),
                groups.round_log.len(),
                groups.barrels.len(),
                fitted,
                retired,
            )
        };
        let before = state(&app);
        let entry = app
            .data
            .groups
            .round_log
            .iter()
            .find(|entry| entry.group_id.is_none())
            .or(app.data.groups.round_log.first())
            .expect("the demo has a round log")
            .id
            .clone();
        let changes = [
            Action::Record(Box::new(Change::MarkCleaned(ballistics_store::Clean::new(
                &rifle.id,
                Some(&barrel),
                ballistics_store::model::now_ms(),
            )))),
            Action::SaveZeroReset(ballistics_store::ZeroReset::new(
                &rifle.id,
                Some(&barrel),
                ballistics_store::model::now_ms(),
            )),
            Action::Record(Box::new(Change::DeleteRounds(entry))),
            Action::Record(Box::new(Change::RetireBarrel(barrel.clone()))),
            Action::Record(Box::new(Change::DeleteBarrel(barrel.clone()))),
        ];
        for change in changes {
            app.apply(change);
            assert_ne!(state(&app), before, "something changed");
            let status = app.status.take().expect("the change is reported");
            assert!(!status.error, "{}", status.text);
            app.undo(status.undo.expect("Undo is offered"));
            assert!(!app.status.as_ref().is_some_and(|status| status.error));
            assert_eq!(state(&app), before, "and Undo put it back");
        }
    }

    #[test]
    fn a_deleted_stand_or_card_design_can_be_put_back() {
        use crate::cards::stand::Stand;
        let mut app = App::new(Store::open_in_memory().unwrap());
        let named = |name: &str| Stand {
            name: name.to_owned(),
            ..Default::default()
        };
        app.cards.settings.stands = vec![named("North"), named("Bog"), named("Ridge")];
        app.cards.settings.stand_index = 1;
        let before = app.cards.settings.clone();
        assert!(
            undo::card_delete(&before, &before).is_none(),
            "nothing deleted"
        );

        app.cards.settings.stands.remove(1);
        app.cards.settings.stand_index = 0;
        let (text, undo) = undo::card_delete(&before, &app.cards.settings).expect("a delete");
        assert_eq!(text, "Stand deleted");
        // Another stand is renamed before Undo: that edit is kept.
        app.cards.settings.stands[0].name = "North tower".to_owned();
        app.undo(undo);
        let names: Vec<&str> = app
            .cards
            .settings
            .stands
            .iter()
            .map(|stand| stand.name.as_str())
            .collect();
        assert_eq!(names, ["North tower", "Bog", "Ridge"]);
        assert_eq!(app.cards.settings.stand_index, 1, "and it is the one shown");
    }

    #[test]
    fn a_swipe_across_the_hold_changes_rifle_in_field_mode() {
        let context = egui::Context::default();
        theme::apply(&context);
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        let first = app.data.rifles[0].id.clone();
        app.calculator.inputs.rifle_id = Some(first.clone());
        app.calculator.set_field_mode(true);
        let mut frame = eframe::Frame::_new_kittest();
        let mut time = 0.0;
        let mut run = |app: &mut App, events: Vec<egui::Event>| {
            time += 0.05;
            let mut output = context.run_ui(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(390.0, 844.0),
                    )),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| eframe::App::ui(app, ui, &mut frame),
            );
            // Where the hold's big digits were painted.
            let hold = output.shapes.iter().find_map(|shape| match &shape.shape {
                egui::epaint::Shape::Text(text)
                    if text
                        .galley
                        .job
                        .sections
                        .iter()
                        .any(|s| s.format.font_id.size > 60.0) =>
                {
                    Some(text.pos + text.galley.size() / 2.0)
                }
                _ => None,
            });
            output.textures_delta.clear();
            hold
        };
        for _ in 0..3 {
            run(&mut app, Vec::new());
        }
        let at = run(&mut app, Vec::new()).expect("the hold is shown in huge digits");
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        run(
            &mut app,
            vec![egui::Event::PointerMoved(at), button(at, true)],
        );
        for step in 1..=6 {
            let to = at - egui::vec2(25.0 * step as f32, 0.0);
            run(&mut app, vec![egui::Event::PointerMoved(to)]);
        }
        let end = at - egui::vec2(150.0, 0.0);
        run(&mut app, vec![button(end, false)]);
        run(&mut app, Vec::new());
        let second = app.data.rifles[1].id.clone();
        assert_eq!(
            app.calculator.inputs.rifle_id,
            Some(second),
            "a swipe to the left brings the next rifle"
        );
        assert!(app.calculator.in_field_mode());
    }
    #[test]
    fn undoing_a_retire_gives_an_edited_rifle_its_barrel_back() {
        use crate::records::Change;
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        let rifle = app
            .data
            .rifles
            .iter()
            .find(|rifle| rifle.fitted_barrel_id.is_some())
            .cloned()
            .unwrap();
        let barrel = rifle.fitted_barrel_id.clone().unwrap();
        // The rifle is open with a change that isn't saved.
        app.rifles.edit_load(&rifle, "");
        let mut renamed = rifle.clone();
        renamed.name = "Renamed, not saved".to_owned();
        app.rifles.set_draft(renamed);
        assert!(app.rifles.unsaved(&app.data));

        app.apply(Action::Record(Box::new(Change::RetireBarrel(
            barrel.clone(),
        ))));
        assert_eq!(app.rifles.draft().unwrap().fitted_barrel_id, None);
        let status = app.status.take().unwrap();
        app.undo(status.undo.expect("Undo is offered"));
        let draft = app.rifles.draft().expect("the rifle is still open");
        assert_eq!(draft.name, "Renamed, not saved", "the edit is kept");
        assert_eq!(
            draft.fitted_barrel_id,
            Some(barrel.clone()),
            "and saving it won't take the barrel off again"
        );
        let stored = app.data.groups.barrels.iter().find(|b| b.id == barrel);
        assert_eq!(stored.and_then(|barrel| barrel.retired_at), None);
    }

    #[test]
    fn one_undo_puts_back_every_delete_made_while_it_was_on_offer() {
        use crate::records::Change;
        let mut app = App::new(Store::open_in_memory().unwrap());
        app.apply(Action::LoadDemo);
        let entries: Vec<String> = app
            .data
            .groups
            .round_log
            .iter()
            .take(2)
            .map(|entry| entry.id.clone())
            .collect();
        assert_eq!(entries.len(), 2, "the demo logs rounds");
        let before = app.data.groups.round_log.len();
        for entry in &entries {
            app.apply(Action::Record(Box::new(Change::DeleteRounds(
                entry.clone(),
            ))));
        }
        assert_eq!(app.data.groups.round_log.len(), before - 2);
        let status = app.status.take().unwrap();
        app.undo(status.undo.expect("Undo is offered"));
        assert_eq!(app.data.groups.round_log.len(), before, "both are back");
    }

    #[test]
    fn a_second_click_right_after_one_that_acts_is_ignored() {
        let context = egui::Context::default();
        let mut acted = Vec::new();
        for time in [0.0, 0.1, 0.3, 1.0, 1.2, 2.0] {
            let mut output = context.run_ui(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    if crate::widgets::once(ui, true) {
                        acted.push(time);
                    }
                    assert!(!crate::widgets::once(ui, false));
                },
            );
            output.textures_delta.clear();
        }
        assert_eq!(acted, [0.0, 1.0, 2.0]);
    }
    #[test]
    fn the_phone_layout_scrolls_by_dragging_from_the_first_drag() {
        let screen = |width: f32| egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 844.0),
            )),
            ..Default::default()
        };
        // A wide window: a drag with the mouse doesn't scroll.
        let context = egui::Context::default();
        let mut app = App::new(Store::open_in_memory().unwrap());
        let mut wide = screen(1280.0);
        eframe::App::raw_input_hook(&mut app, &context, &mut wide);
        assert!(wide.events.is_empty());
        let mut output = context.run_ui(wide, |_| {});
        output.textures_delta.clear();
        assert!(!context.input(|input| input.has_touch_screen()));

        // The phone layout: egui is told once that drags scroll, before any
        // finger or mouse has moved.
        let mut narrow = screen(390.0);
        eframe::App::raw_input_hook(&mut app, &context, &mut narrow);
        assert_eq!(narrow.events.len(), 1);
        let mut output = context.run_ui(narrow, |_| {});
        output.textures_delta.clear();
        assert!(context.input(|input| input.has_touch_screen()));
        assert!(egui::containers::scroll_area::DragScroll::OnTouch.enabled(&context));
        let mut again = screen(390.0);
        eframe::App::raw_input_hook(&mut app, &context, &mut again);
        assert!(again.events.is_empty(), "told once");
    }
}
