//! Undo instead of "Are you sure?": deleting something takes it away at
//! once and offers Undo for a few seconds, which saves it again with what
//! went with it.

use ballistics_store::{
    Analysis, Barrel, Bullet, Clean, Conditions, Rifle, RifleLoad, RoundLogEntry, Session, Shell,
    Shot, Shotgun, ShotgunLoad, Store, StoreError, Target, UserScope, ZeroReset,
};

use super::{App, Data, DeletedGroup};
use crate::cards::stand::Stand;
use crate::cards::{CardSettings, RemovedDesign};
use crate::i18n::tr;

/// What Undo puts back.
pub(super) enum Undo {
    /// A deleted group, with its rounds, framing and photo.
    Group(Box<DeletedGroup>),
    /// Deleted or changed records, put back in this order.
    Records(Vec<Restore>),
    /// A deleted stand, and where it was in the list.
    Stand(usize, Box<Stand>),
    /// A card design deleted from a rifle's (the rifle's key in the card
    /// settings), with its place among them.
    Design(String, Box<RemovedDesign>),
    /// A deleted comparison, and where it was in the list.
    Comparison(usize, Box<crate::compare::Saved>),
}

/// A deleted record, or one that changed when another was deleted.
pub(super) enum Restore {
    Rifle(Rifle),
    Load(RifleLoad),
    Barrel(Barrel),
    Rounds(RoundLogEntry),
    Clean(Clean),
    ZeroReset(ZeroReset),
    Bullet(Box<Bullet>),
    Scope(UserScope),
    Target(Target),
    Shotgun(Box<Shotgun>),
    Shell(Box<Shell>),
    ShotgunLoad(Box<ShotgunLoad>),
    Shot(Box<Shot>),
    Session(Session),
    Analysis(Box<Analysis>),
    /// The scope a rifle lost when its scope was deleted. Only that is put
    /// back: the rifle may have changed since.
    RifleScope {
        rifle_id: String,
        scope_id: Option<String>,
        reticle_id: Option<String>,
    },
    /// When a barrel was retired, before Retire changed it (not at all,
    /// usually). Only that is put back.
    BarrelRetirement {
        barrel_id: String,
        retired_at: Option<i64>,
    },
    /// The barrel a rifle had fitted before it was retired or deleted.
    RifleBarrel {
        rifle_id: String,
        fitted_barrel_id: Option<String>,
    },
    /// A clean just marked: undoing takes it away again.
    RemoveClean(String),
    /// A zero reset just marked: undoing takes it away again.
    RemoveZeroReset(String),
    /// The session a group belonged to, and its own weather before the
    /// session's was handed to it. Only those are put back.
    GroupSession {
        group_id: String,
        session_id: Option<String>,
        conditions: Conditions,
    },
}

impl Restore {
    fn save(self, store: &Store) -> Result<(), StoreError> {
        match self {
            Restore::Rifle(mut rifle) => store.save_rifle(&mut rifle),
            Restore::Load(mut load) => store.save_rifle_load(&mut load),
            Restore::Barrel(mut barrel) => store.save_barrel(&mut barrel),
            Restore::Rounds(mut entry) => store.save_round_log_entry(&mut entry),
            Restore::Clean(mut clean) => store.save_clean(&mut clean),
            Restore::ZeroReset(mut reset) => store.save_zero_reset(&mut reset),
            Restore::Bullet(mut bullet) => store.save_bullet(&mut bullet),
            Restore::Scope(mut scope) => store.save_scope(&mut scope),
            Restore::Target(mut target) => store.save_target(&mut target),
            Restore::Shotgun(mut shotgun) => store.save_shotgun(&mut shotgun),
            Restore::Shell(mut shell) => store.save_shell(&mut shell),
            Restore::ShotgunLoad(mut load) => store.save_shotgun_load(&mut load),
            Restore::Shot(mut shot) => store.save_shot(&mut shot),
            Restore::Session(mut session) => store.save_session(&mut session),
            Restore::Analysis(mut analysis) => store.save_analysis(&mut analysis),
            Restore::RifleScope {
                rifle_id,
                scope_id,
                reticle_id,
            } => match store.rifle(&rifle_id)? {
                Some(mut rifle) => {
                    rifle.scope_id = scope_id;
                    rifle.reticle_id = reticle_id;
                    store.save_rifle(&mut rifle)
                }
                // Deleted since: nothing to give the scope back to.
                None => Ok(()),
            },
            Restore::BarrelRetirement {
                barrel_id,
                retired_at,
            } => match store.barrel(&barrel_id)? {
                Some(mut barrel) => {
                    barrel.retired_at = retired_at;
                    store.save_barrel(&mut barrel)
                }
                None => Ok(()),
            },
            Restore::RifleBarrel {
                rifle_id,
                fitted_barrel_id,
            } => match store.rifle(&rifle_id)? {
                Some(mut rifle) => {
                    rifle.fitted_barrel_id = fitted_barrel_id;
                    store.save_rifle(&mut rifle)
                }
                None => Ok(()),
            },
            Restore::RemoveClean(id) => store.delete_clean(&id),
            Restore::RemoveZeroReset(id) => store.delete_zero_reset(&id),
            Restore::GroupSession {
                group_id,
                session_id,
                conditions,
            } => match store.group(&group_id)? {
                Some(mut group) => {
                    group.session_id = session_id;
                    group.conditions = conditions;
                    store.save_group(&mut group)
                }
                None => Ok(()),
            },
        }
    }
}

/// A rifle and what is deleted with it: its barrels, the loads measured in
/// it, its round log, cleans and zero resets.
pub(super) fn rifle(data: &Data, id: &str) -> Vec<Restore> {
    let Some(rifle) = data.rifles.iter().find(|rifle| rifle.id == id) else {
        return Vec::new();
    };
    let groups = &data.groups;
    let mut records = vec![Restore::Rifle(rifle.clone())];
    records.extend(
        groups
            .barrels
            .iter()
            .filter(|barrel| barrel.rifle_id == id)
            .cloned()
            .map(Restore::Barrel),
    );
    records.extend(
        data.loads
            .iter()
            .filter(|load| load.rifle_id == id)
            .cloned()
            .map(Restore::Load),
    );
    records.extend(
        groups
            .round_log
            .iter()
            .filter(|entry| entry.rifle_id == id)
            .cloned()
            .map(Restore::Rounds),
    );
    records.extend(
        groups
            .cleans
            .iter()
            .filter(|clean| clean.rifle_id == id)
            .cloned()
            .map(Restore::Clean),
    );
    records.extend(
        groups
            .zero_resets
            .iter()
            .filter(|reset| reset.rifle_id == id)
            .cloned()
            .map(Restore::ZeroReset),
    );
    records
}

/// A bullet and the loads measured with it.
pub(super) fn bullet(data: &Data, id: &str) -> Vec<Restore> {
    let Some(bullet) = data.bullets.iter().find(|bullet| bullet.id == id) else {
        return Vec::new();
    };
    let mut records = vec![Restore::Bullet(Box::new(bullet.clone()))];
    records.extend(
        data.loads
            .iter()
            .filter(|load| load.bullet_id == id)
            .cloned()
            .map(Restore::Load),
    );
    records
}

/// A scope of the hunter's own, and the rifles that lose it with it.
pub(super) fn scope(data: &Data, id: &str) -> Vec<Restore> {
    let Some(scope) = data.scopes.iter().find(|scope| scope.id == id) else {
        return Vec::new();
    };
    let mut records = vec![Restore::Scope(scope.clone())];
    records.extend(
        data.rifles
            .iter()
            .filter(|rifle| rifle.scope_id.as_deref() == Some(id))
            .map(|rifle| Restore::RifleScope {
                rifle_id: rifle.id.clone(),
                scope_id: rifle.scope_id.clone(),
                reticle_id: rifle.reticle_id.clone(),
            }),
    );
    records
}

pub(super) fn target(data: &Data, id: &str) -> Vec<Restore> {
    data.targets
        .iter()
        .find(|target| target.id == id)
        .cloned()
        .map(Restore::Target)
        .into_iter()
        .collect()
}

/// A shotgun and the pattern boards shot with it.
pub(super) fn shotgun(data: &Data, id: &str) -> Vec<Restore> {
    let Some(shotgun) = data.shotguns.iter().find(|shotgun| shotgun.id == id) else {
        return Vec::new();
    };
    let mut records = vec![Restore::Shotgun(Box::new(shotgun.clone()))];
    records.extend(
        data.shotgun_loads
            .iter()
            .filter(|load| load.shotgun_id == id)
            .cloned()
            .map(|load| Restore::ShotgunLoad(Box::new(load))),
    );
    records
}

/// A shell and the pattern boards shot with it.
pub(super) fn shell(data: &Data, id: &str) -> Vec<Restore> {
    let Some(shell) = data.shells.iter().find(|shell| shell.id == id) else {
        return Vec::new();
    };
    let mut records = vec![Restore::Shell(Box::new(shell.clone()))];
    records.extend(
        data.shotgun_loads
            .iter()
            .filter(|load| load.shell_id == id)
            .cloned()
            .map(|load| Restore::ShotgunLoad(Box::new(load))),
    );
    records
}

pub(super) fn shotgun_load(data: &Data, id: &str) -> Vec<Restore> {
    data.shotgun_loads
        .iter()
        .find(|load| load.id == id)
        .cloned()
        .map(|load| Restore::ShotgunLoad(Box::new(load)))
        .into_iter()
        .collect()
}

pub(super) fn rifle_load(data: &Data, id: &str) -> Vec<Restore> {
    data.loads
        .iter()
        .find(|load| load.id == id)
        .cloned()
        .map(Restore::Load)
        .into_iter()
        .collect()
}

pub(super) fn shot(data: &Data, id: &str) -> Vec<Restore> {
    data.shots
        .iter()
        .find(|shot| shot.id == id)
        .cloned()
        .map(|shot| Restore::Shot(Box::new(shot)))
        .into_iter()
        .collect()
}

pub(super) fn rounds(data: &Data, id: &str) -> Vec<Restore> {
    data.groups
        .round_log
        .iter()
        .find(|entry| entry.id == id)
        .cloned()
        .map(Restore::Rounds)
        .into_iter()
        .collect()
}

/// The rifles that had the barrel fitted: retiring or deleting it takes it
/// off them.
fn fitted_to(data: &Data, id: &str) -> impl Iterator<Item = Restore> {
    data.rifles
        .iter()
        .filter(move |rifle| rifle.fitted_barrel_id.as_deref() == Some(id))
        .map(|rifle| Restore::RifleBarrel {
            rifle_id: rifle.id.clone(),
            fitted_barrel_id: rifle.fitted_barrel_id.clone(),
        })
}

/// What retiring a barrel changes: when it was retired, and the rifle it
/// was fitted to.
pub(super) fn retired_barrel(data: &Data, id: &str) -> Vec<Restore> {
    let Some(barrel) = data.groups.barrels.iter().find(|barrel| barrel.id == id) else {
        return Vec::new();
    };
    let mut records = vec![Restore::BarrelRetirement {
        barrel_id: barrel.id.clone(),
        retired_at: barrel.retired_at,
    }];
    records.extend(fitted_to(data, id));
    records
}

/// A barrel and what is deleted with it: its cleans and zero resets. Its
/// rounds stay in the log. The rifle it was fitted to comes last: what was
/// deleted is put back first.
pub(super) fn deleted_barrel(data: &Data, id: &str) -> Vec<Restore> {
    let Some(barrel) = data.groups.barrels.iter().find(|barrel| barrel.id == id) else {
        return Vec::new();
    };
    let groups = &data.groups;
    let mut records = vec![Restore::Barrel(barrel.clone())];
    records.extend(
        groups
            .cleans
            .iter()
            .filter(|clean| clean.barrel_id.as_deref() == Some(id))
            .cloned()
            .map(Restore::Clean),
    );
    records.extend(
        groups
            .zero_resets
            .iter()
            .filter(|reset| reset.barrel_id.as_deref() == Some(id))
            .cloned()
            .map(Restore::ZeroReset),
    );
    records.extend(fitted_to(data, id));
    records
}

pub(super) fn analysis(data: &Data, id: &str) -> Vec<Restore> {
    data.groups
        .analyses
        .iter()
        .find(|analysis| analysis.id == id)
        .cloned()
        .map(|analysis| Restore::Analysis(Box::new(analysis)))
        .into_iter()
        .collect()
}

/// A session, and what its groups lose with it: deleting it hands them
/// its weather and lets them go.
pub(super) fn session(data: &Data, id: &str) -> Vec<Restore> {
    let Some(session) = data.groups.sessions.iter().find(|session| session.id == id) else {
        return Vec::new();
    };
    let mut records = vec![Restore::Session(session.clone())];
    records.extend(
        data.groups
            .groups
            .iter()
            .filter(|group| group.session_id.as_deref() == Some(id))
            .map(|group| Restore::GroupSession {
                group_id: group.id.clone(),
                session_id: group.session_id.clone(),
                conditions: group.conditions,
            }),
    );
    records
}

impl App {
    /// Puts back what a delete took away.
    pub(super) fn undo(&mut self, undo: Undo) {
        match undo {
            Undo::Group(deleted) => self.undo_delete(*deleted),
            Undo::Records(records) => {
                // An open rifle with nothing unsaved follows what is put
                // back. One being edited keeps its edits, and takes only
                // what Undo gave the rifle back: its barrel, its scope.
                let follow = !self.rifles.unsaved(&self.data);
                let mut barrels_back = Vec::new();
                let mut scopes_back = Vec::new();
                let mut loads = false;
                let mut boards = false;
                for record in &records {
                    match record {
                        Restore::RifleBarrel { rifle_id, .. } => {
                            barrels_back.push(rifle_id.clone())
                        }
                        Restore::RifleScope { rifle_id, .. } => scopes_back.push(rifle_id.clone()),
                        Restore::Rifle(_) | Restore::Bullet(_) | Restore::Load(_) => loads = true,
                        Restore::Shotgun(_) | Restore::Shell(_) | Restore::ShotgunLoad(_) => {
                            boards = true;
                        }
                        _ => {}
                    }
                }
                // Every record is tried: one that fails doesn't leave the
                // rest deleted. The first problem is the one told.
                let mut problem = None;
                let mut restored = false;
                for record in records {
                    match record.save(&self.store) {
                        Ok(()) => restored = true,
                        Err(error) => {
                            problem.get_or_insert(error);
                        }
                    }
                }
                self.data_changed |= restored;
                self.report(match problem {
                    None => Ok(tr("Undone").to_owned()),
                    Some(error) => Err(error),
                });
                // Drafts of what came back are read again; others are kept.
                if loads {
                    self.rifles.forget_load_draft();
                }
                if boards {
                    self.rifles.shotgun_boards_saved();
                }
                self.reload();
                if follow {
                    self.rifles.reopen(&self.data);
                } else {
                    for rifle in &self.data.rifles {
                        if barrels_back.contains(&rifle.id) {
                            self.rifles.history_changed(rifle);
                        }
                        if scopes_back.contains(&rifle.id) {
                            self.rifles.scope_restored(rifle);
                        }
                    }
                }
            }
            Undo::Stand(index, stand) => {
                let settings = &mut self.cards.settings;
                let at = index.min(settings.stands.len());
                settings.stands.insert(at, *stand);
                settings.stand_index = at;
                self.report(Ok(tr("Undone").to_owned()));
            }
            Undo::Comparison(index, saved) => {
                self.compare.put_back(index, *saved);
                self.report(Ok(tr("Undone").to_owned()));
            }
            Undo::Design(key, removed) => {
                self.cards
                    .settings
                    .label_designs
                    .entry(key)
                    .or_default()
                    .put_back(*removed);
                self.report(Ok(tr("Undone").to_owned()));
            }
        }
    }
}

/// What a frame of the Cards page deleted, if anything: a stand, or one of
/// a rifle's card designs, with the words for it.
pub(super) fn card_delete(before: &CardSettings, after: &CardSettings) -> Option<(String, Undo)> {
    if after.stands.len() < before.stands.len() {
        let index = before.stand_index.min(before.stands.len() - 1);
        return Some((
            tr("Stand deleted").to_owned(),
            Undo::Stand(index, Box::new(before.stands[index].clone())),
        ));
    }
    before.label_designs.iter().find_map(|(key, designs)| {
        let removed = after.label_designs.get(key)?.removed_since(designs)?;
        Some((
            tr("Design deleted").to_owned(),
            Undo::Design(key.clone(), Box::new(removed)),
        ))
    })
}
