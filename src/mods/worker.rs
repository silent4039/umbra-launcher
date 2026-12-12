//! Runs network and file work off the UI thread. Searches and checks use one lane, and
//! installs, switches and removals use another, so a long download never blocks a search.

use super::deploy;
use super::http;
use super::nexus::{self, Account, Nexus, NxmLink};
use super::store::{GameSetup, InstalledMod, ModStore};
use super::thunderstore::{self, Thunderstore};
use super::{RemoteMod, Source};
use eframe::egui;
use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

pub enum Job {
    Validate {
        key: String,
    },
    Search {
        game_id: String,
        source: Source,
        query: String,
        setup: GameSetup,
    },
    CheckUpdates {
        game_id: String,
    },
    Install {
        game_id: String,
        item: RemoteMod,
    },
    InstallNxm {
        game_id: String,
        link: NxmLink,
    },
    Update {
        game_id: String,
        key: String,
    },
    SetEnabled {
        game_id: String,
        key: String,
        enabled: bool,
    },
    Remove {
        game_id: String,
        key: String,
    },
}

impl Job {
    fn is_quick(&self) -> bool {
        matches!(
            self,
            Self::Validate { .. } | Self::Search { .. } | Self::CheckUpdates { .. }
        )
    }
}

pub enum Event {
    Account(Result<Account, String>),
    Results {
        game_id: String,
        source: Source,
        query: String,
        result: Result<Vec<RemoteMod>, String>,
    },
    /// Install progress. `None` fraction means the size is not known yet.
    Progress {
        label: String,
        fraction: Option<f32>,
    },
    /// The mod list changed on disk.
    Changed,
    Done(String),
    Failed(String),
    UpdatesChecked(usize),
}

pub struct Worker {
    pub store: Arc<Mutex<ModStore>>,
    /// The Nexus API key used by jobs.
    pub nexus_key: Arc<Mutex<String>>,
    quick: Sender<Job>,
    slow: Sender<Job>,
    events: Receiver<Event>,
}

struct Lane {
    store: Arc<Mutex<ModStore>>,
    nexus_key: Arc<Mutex<String>>,
    events: Sender<Event>,
    ctx: egui::Context,
    agent: ureq::Agent,
}

impl Worker {
    pub fn new(store: ModStore, nexus_key: String, ctx: &egui::Context) -> Self {
        let store = Arc::new(Mutex::new(store));
        let nexus_key = Arc::new(Mutex::new(nexus_key));
        let (event_tx, events) = mpsc::channel();
        let spawn = |name: &str| {
            let (tx, rx) = mpsc::channel::<Job>();
            let lane = Lane {
                store: store.clone(),
                nexus_key: nexus_key.clone(),
                events: event_tx.clone(),
                ctx: ctx.clone(),
                agent: http::agent(),
            };
            std::thread::Builder::new()
                .name(name.into())
                .spawn(move || {
                    while let Ok(job) = rx.recv() {
                        lane.run(job);
                    }
                })
                .expect("start mod worker thread");
            tx
        };
        let quick = spawn("umbra-mods-quick");
        let slow = spawn("umbra-mods-install");
        Self {
            store,
            nexus_key,
            quick,
            slow,
            events,
        }
    }

    pub fn send(&self, job: Job) {
        let lane = if job.is_quick() {
            &self.quick
        } else {
            &self.slow
        };
        let _ = lane.send(job);
    }

    pub fn poll(&self) -> Vec<Event> {
        self.events.try_iter().collect()
    }
}

impl Lane {
    fn emit(&self, event: Event) {
        let _ = self.events.send(event);
        self.ctx.request_repaint();
    }

    fn store(&self) -> MutexGuard<'_, ModStore> {
        self.store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn nexus(&self) -> Result<Nexus, String> {
        let key = self
            .nexus_key
            .lock()
            .map(|key| key.clone())
            .unwrap_or_default();
        Nexus::new(self.agent.clone(), &key)
    }

    fn run(&self, job: Job) {
        match job {
            Job::Validate { key } => {
                let result =
                    Nexus::new(self.agent.clone(), &key).and_then(|nexus| nexus.validate());
                self.emit(Event::Account(result));
            }
            Job::Search {
                game_id,
                source,
                query,
                setup,
            } => {
                let result = match source {
                    Source::Nexus => self
                        .nexus()
                        .and_then(|nexus| nexus.search(&setup.nexus_domain, &query)),
                    Source::Thunderstore => {
                        let cache = self.store().root().join("cache");
                        Thunderstore::new(self.agent.clone()).search(
                            &setup.thunderstore_community,
                            &cache,
                            &query,
                        )
                    }
                };
                self.emit(Event::Results {
                    game_id,
                    source,
                    query,
                    result,
                });
            }
            Job::CheckUpdates { game_id } => match self.check_updates(&game_id) {
                Ok(available) => self.emit(Event::UpdatesChecked(available)),
                Err(error) => self.emit(Event::Failed(format!(
                    "Could not check for updates. {error}"
                ))),
            },
            Job::Install { game_id, item } => {
                let name = item.name.clone();
                let result = self.install(&game_id, &item);
                self.finish(result.map(|()| format!("Installed {name}.")));
            }
            Job::InstallNxm { game_id, link } => {
                let result = self.install_nxm(&game_id, &link);
                self.finish(result.map(|name| format!("Installed {name}.")));
            }
            Job::Update { game_id, key } => {
                let result = self.update(&game_id, &key);
                self.finish(result.map(|name| format!("Updated {name}.")));
            }
            Job::SetEnabled {
                game_id,
                key,
                enabled,
            } => {
                let result = self.store().set_enabled(&game_id, &key, enabled);
                self.finish(result.map(|()| String::new()).map_err(|e| e.to_string()));
            }
            Job::Remove { game_id, key } => {
                let name = self
                    .store()
                    .installed(&game_id, &key)
                    .map(|item| item.name.clone())
                    .unwrap_or_default();
                let result = self
                    .store()
                    .remove(&game_id, &key)
                    .map_err(|e| e.to_string());
                self.finish(result.map(|()| format!("Removed {name}.")));
            }
        }
    }

    fn finish(&self, result: Result<String, String>) {
        self.emit(Event::Changed);
        match result {
            Ok(message) => self.emit(Event::Done(message)),
            Err(error) => self.emit(Event::Failed(error)),
        }
    }

    /// Downloads, unpacks and arranges one archive, then hands it to the store.
    fn install_from(
        &self,
        game_id: &str,
        record: InstalledMod,
        url: &str,
        setup: &GameSetup,
    ) -> Result<(), String> {
        let scratch = self.store().scratch().map_err(|e| e.to_string())?;
        let archive = scratch.path().join("download");
        let label = format!("Downloading {}", record.name);
        let mut last = Instant::now() - Duration::from_secs(1);
        http::download(&self.agent, url, &archive, |received, total| {
            if last.elapsed() >= Duration::from_millis(150) || total == Some(received) {
                last = Instant::now();
                let fraction = total.filter(|t| *t > 0).map(|t| received as f32 / t as f32);
                self.emit(Event::Progress {
                    label: label.clone(),
                    fraction,
                });
            }
        })?;
        self.emit(Event::Progress {
            label: format!("Installing {}", record.name),
            fraction: None,
        });
        let extracted = scratch.path().join("extracted");
        let staged = scratch.path().join("staged");
        deploy::extract(&archive, &extracted).map_err(|e| e.to_string())?;
        match record.source {
            Source::Nexus => deploy::layout_nexus(&extracted, &staged, &setup.nexus_subfolder),
            Source::Thunderstore => {
                deploy::layout_thunderstore(&extracted, &staged, &record.remote_id)
            }
        }
        .map_err(|e| e.to_string())?;
        self.store()
            .install(game_id, record, &staged)
            .map_err(|e| e.to_string())?;
        self.emit(Event::Changed);
        Ok(())
    }

    fn install(&self, game_id: &str, item: &RemoteMod) -> Result<(), String> {
        let setup = self.store().setup(game_id);
        match item.source {
            Source::Thunderstore => {
                let mut visited = HashSet::new();
                self.install_thunderstore(game_id, item, &setup, &mut visited)
            }
            Source::Nexus => {
                let nexus = self.nexus()?;
                let domain = &setup.nexus_domain;
                let files = nexus.files(domain, &item.id)?;
                let file = nexus::pick_main_file(&files)
                    .ok_or("This mod has no main file to install. Pick one on its Nexus page.")?;
                let mod_id: u64 = item.id.parse().map_err(|_| "Unknown Nexus mod.")?;
                let url = nexus.download_url(domain, mod_id, file.file_id, None)?;
                let mut record = InstalledMod::new(
                    Source::Nexus,
                    &item.id,
                    &item.name,
                    &item.author,
                    file.version
                        .as_deref()
                        .filter(|v| !v.is_empty())
                        .unwrap_or(&item.version),
                    &item.page_url,
                );
                record.file_id = Some(file.file_id);
                self.install_from(game_id, record, &url, &setup)
            }
        }
    }

    /// Installs a package after the packages it depends on, skipping ones already there.
    fn install_thunderstore(
        &self,
        game_id: &str,
        item: &RemoteMod,
        setup: &GameSetup,
        visited: &mut HashSet<String>,
    ) -> Result<(), String> {
        if !visited.insert(item.id.clone()) {
            return Ok(());
        }
        let cache = self.store().root().join("cache");
        let thunderstore = Thunderstore::new(self.agent.clone());
        for dependency in &item.dependencies {
            let Some((full_name, _)) = thunderstore::split_dependency(dependency) else {
                continue;
            };
            let key = super::mod_key(Source::Thunderstore, &full_name);
            if visited.contains(&full_name) || self.store().installed(game_id, &key).is_some() {
                continue;
            }
            let listed = thunderstore
                .listing(&setup.thunderstore_community, &cache, false)
                .ok()
                .and_then(|packages| {
                    packages
                        .iter()
                        .find(|package| package.full_name == full_name)
                        .map(|package| package.to_remote())
                });
            let dependency = match listed {
                Some(found) => found,
                None => thunderstore.package(&full_name)?,
            };
            self.install_thunderstore(game_id, &dependency, setup, visited)?;
        }
        let url = item
            .download_url
            .as_deref()
            .filter(|url| url.starts_with("https://"))
            .ok_or("Thunderstore gave an unexpected download link.")?;
        let record = InstalledMod::new(
            Source::Thunderstore,
            &item.id,
            &item.name,
            &item.author,
            &item.version,
            &item.page_url,
        );
        self.install_from(game_id, record, url, setup)
    }

    fn install_nxm(&self, game_id: &str, link: &NxmLink) -> Result<String, String> {
        let nexus = self.nexus()?;
        let setup = self.store().setup(game_id);
        let mod_id = link.mod_id.to_string();
        let info = nexus.mod_info(&link.domain, &mod_id)?;
        let version = nexus
            .files(&link.domain, &mod_id)
            .ok()
            .and_then(|files| files.into_iter().find(|file| file.file_id == link.file_id))
            .and_then(|file| file.version)
            .filter(|version| !version.is_empty())
            .unwrap_or_else(|| info.version.clone());
        let url = nexus.download_url(&link.domain, link.mod_id, link.file_id, Some(link))?;
        let mut record = InstalledMod::new(
            Source::Nexus,
            &mod_id,
            &info.name,
            &info.author,
            &version,
            &info.page_url,
        );
        record.file_id = Some(link.file_id);
        self.install_from(game_id, record, &url, &setup)?;
        Ok(info.name)
    }

    fn update(&self, game_id: &str, key: &str) -> Result<String, String> {
        let installed = self
            .store()
            .installed(game_id, key)
            .cloned()
            .ok_or("That mod is not installed.")?;
        let setup = self.store().setup(game_id);
        let latest = match installed.source {
            Source::Nexus => self
                .nexus()?
                .mod_info(&setup.nexus_domain, &installed.remote_id)?,
            Source::Thunderstore => {
                Thunderstore::new(self.agent.clone()).package(&installed.remote_id)?
            }
        };
        self.install(game_id, &latest)?;
        Ok(installed.name)
    }

    fn check_updates(&self, game_id: &str) -> Result<usize, String> {
        let (mods, setup) = {
            let store = self.store();
            (store.mods(game_id).to_vec(), store.setup(game_id))
        };
        let thunderstore = Thunderstore::new(self.agent.clone());
        let cache = self.store().root().join("cache");
        let listing = if mods.iter().any(|item| item.source == Source::Thunderstore) {
            thunderstore
                .listing(&setup.thunderstore_community, &cache, true)
                .ok()
        } else {
            None
        };
        let nexus = if mods.iter().any(|item| item.source == Source::Nexus) {
            Some(self.nexus()?)
        } else {
            None
        };
        let mut available = 0;
        for item in mods {
            let latest = match item.source {
                Source::Nexus => nexus
                    .as_ref()
                    .map(|nexus| nexus.mod_info(&setup.nexus_domain, &item.remote_id))
                    .transpose()?
                    .map(|found| found.version),
                Source::Thunderstore => match listing.as_ref().and_then(|packages| {
                    packages
                        .iter()
                        .find(|package| package.full_name == item.remote_id)
                }) {
                    Some(package) => Some(package.latest.version_number.clone()),
                    None => Some(thunderstore.package(&item.remote_id)?.version),
                },
            };
            let latest = latest.filter(|latest| super::is_newer(&item.version, latest));
            available += usize::from(latest.is_some());
            self.store()
                .set_latest(game_id, &item.key, latest)
                .map_err(|e| e.to_string())?;
        }
        self.emit(Event::Changed);
        Ok(available)
    }
}
