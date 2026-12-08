//! SwiftPM records absolute paths: prepare fixed trees and lease them in place.
//! The trees live at stable paths in the cross-process seed cache, so the
//! daemon and desktop binaries of one workspace run build each tree once.
use super::{super::seed_cache, cleanup, projects, tools::Tools, Form};
use std::{
    fs::{File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, OnceLock},
    time::{Duration, Instant},
};

const PER_FORM: usize = 2;
const WAIT: Duration = Duration::from_secs(300);
static KEY: OnceLock<String> = OnceLock::new();
#[cfg(test)]
pub(super) static SEED_ACQUISITIONS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
fn for_form(tools: &Tools, form: Form) -> &'static Arc<Pool> {
    static BUILD: OnceLock<Arc<Pool>> = OnceLock::new();
    static TEST: OnceLock<Arc<Pool>> = OnceLock::new();
    let pool = match form {
        Form::SwiftBuild => &BUILD,
        Form::SwiftTest => &TEST,
        _ => unreachable!("not a Swift fixture: {form:?}"),
    };
    pool.get_or_init(|| Pool::new(tools, form))
}

/// Populate both private, path-bound trees for this form before its scenario.
pub(super) fn prewarm(tools: &Tools, form: Form) {
    let _ = for_form(tools, form);
}

/// Fixture sources plus toolchain identity; one key covers all four trees.
fn key(tools: &Tools) -> &'static str {
    KEY.get_or_init(|| {
        seed_cache::key(&[
            include_str!("projects.rs").as_bytes(),
            include_str!("sources/Body.swift.txt").as_bytes(),
            include_str!("sources/BuildPlugin.swift.txt").as_bytes(),
            include_str!("sources/BuildTool.swift.txt").as_bytes(),
            include_str!("sources/FixtureTests.swift.txt").as_bytes(),
            include_str!("sources/Package.swift.txt").as_bytes(),
            include_str!("sources/TestPackage.swift.txt").as_bytes(),
            tools.receipt().to_string().as_bytes(),
        ])
    })
}

fn member(form: Form, index: usize) -> String {
    format!("{}-{index}", form.id())
}

/// Completed builds of every cached tree of the current key, for exact counts.
#[cfg(test)]
pub(super) fn seed_builds(tools: &Tools) -> Vec<u64> {
    [Form::SwiftBuild, Form::SwiftTest]
        .into_iter()
        .flat_map(|form| (0..PER_FORM).map(move |index| member(form, index)))
        .map(|member| seed_cache::builds("swift", key(tools), &member))
        .collect()
}

struct Slot {
    form: Form,
    project: PathBuf,
    borrower: Option<PathBuf>,
    /// Held by off-lock work rather than a daemon-lock scenario.
    background: bool,
    quarantined: bool,
}

struct Pool {
    slots: Mutex<Vec<Slot>>,
    available: Condvar,
}

impl Pool {
    fn new(tools: &Tools, form: Form) -> Arc<Self> {
        let key = key(tools);
        // Each tree is prepared at its final absolute path in the seed cache.
        // Independent trees compile concurrently, and no scenario may acquire
        // a partial tree: the cache publishes a tree only once it is built.
        let slots = std::thread::scope(|scope| {
            let jobs: Vec<_> = (0..PER_FORM)
                .map(|index| {
                    scope.spawn(move || {
                        let member = member(form, index);
                        let project = seed_cache::hold("swift", key, &member, |tree| {
                            super::super::timing::measure(&member, "seed", || {
                                projects::build_tree(tree, tools, form)
                            })
                        });
                        #[cfg(test)]
                        SEED_ACQUISITIONS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        Slot {
                            form,
                            project,
                            borrower: None,
                            background: false,
                            quarantined: false,
                        }
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|job| job.join().expect("SwiftPM pool preparation failed"))
                .collect()
        });
        Arc::new(Self {
            slots: Mutex::new(slots),
            available: Condvar::new(),
        })
    }

    fn lease(self: &Arc<Self>, form: Form, destination: &Path) -> Lease {
        self.lease_matching(form, destination, None, false)
    }

    fn lease_matching(
        self: &Arc<Self>,
        form: Form,
        destination: &Path,
        project: Option<&Path>,
        background: bool,
    ) -> Lease {
        let end = Instant::now() + WAIT;
        let mut slots = self.slots.lock().unwrap_or_else(|error| error.into_inner());
        loop {
            if let Some(mut lease) = self.take(&mut slots, form, destination, project, background) {
                drop(slots);
                lease.lock_slot(end);
                return lease;
            }
            let now = Instant::now();
            assert!(
                now < end,
                "SwiftPM lease watchdog: {form:?}, requested {project:?}, background {background}; borrowers: {:?}",
                slots
                    .iter()
                    .map(|slot| (&slot.project, &slot.borrower, slot.background, slot.quarantined))
                    .collect::<Vec<_>>()
            );
            slots = self
                .available
                .wait_timeout(slots, end.saturating_duration_since(now))
                .unwrap_or_else(|error| error.into_inner())
                .0;
        }
    }

    /// Take a free tree now, or none. Background (off-lock) work may hold at
    /// most all but one healthy tree of a form, so the scenario that holds the
    /// daemon fixture lock never waits behind daemon-independent compiles.
    fn take(
        self: &Arc<Self>,
        slots: &mut [Slot],
        form: Form,
        destination: &Path,
        project: Option<&Path>,
        background: bool,
    ) -> Option<Lease> {
        if background {
            let healthy = slots
                .iter()
                .filter(|slot| slot.form == form && !slot.quarantined)
                .count();
            let held = slots
                .iter()
                .filter(|slot| slot.form == form && slot.borrower.is_some() && slot.background)
                .count();
            if held >= healthy.saturating_sub(1).max(1) {
                return None;
            }
        }
        let (index, slot) = slots.iter_mut().enumerate().find(|(_, slot)| {
            slot.form == form
                && slot.borrower.is_none()
                && !slot.quarantined
                && project.is_none_or(|path| slot.project == path)
        })?;
        slot.borrower = Some(destination.to_owned());
        slot.background = background;
        Some(Lease {
            pool: Arc::clone(self),
            index,
            project: slot.project.clone(),
            destination: destination.to_owned(),
            slot_lock: None,
        })
    }
}

struct Lease {
    pool: Arc<Pool>,
    index: usize,
    project: PathBuf,
    destination: PathBuf,
    /// The exclusive per-slot file lease across processes; None until held.
    slot_lock: Option<File>,
}

impl Lease {
    /// Exclude every other process from this tree for the lease's lifetime.
    fn lock_slot(&mut self, end: Instant) {
        let path = seed_cache::lease_path(&self.project);
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .unwrap_or_else(|error| panic!("SwiftPM slot lease {}: {error}", path.display()));
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(TryLockError::WouldBlock) => assert!(
                    Instant::now() < end,
                    "SwiftPM slot lease watchdog: {} is held by another process",
                    path.display()
                ),
                Err(TryLockError::Error(error)) => panic!("SwiftPM slot lease: {error}"),
            }
            super::super::pause_between_observations();
        }
        self.slot_lock = Some(file);
        // A tree reused from the cache may carry an earlier binary's
        // observations; clear them only once this process holds the lease.
        projects::reset_tree(&self.project).expect("reset a leased SwiftPM tree");
    }

    fn preserve(&self) -> io::Result<()> {
        cleanup::capture_failure(&self.project, &self.destination)
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        let failed = std::thread::panicking();
        // Never touch a tree whose file lease another process still holds.
        let result = if self.slot_lock.is_none() {
            Ok(())
        } else if failed {
            self.preserve()
        } else {
            Ok(())
        }
        .and_then(|()| match self.slot_lock {
            Some(_) => projects::reset_tree(&self.project),
            None => Ok(()),
        });
        drop(self.slot_lock.take());
        let mut slots = self
            .pool
            .slots
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let slot = &mut slots[self.index];
        if let Err(error) = result {
            // Do not hand out a dirty tree or discard its only diagnostics:
            // keep the cache this run, and make the next user rebuild the tree.
            seed_cache::retain();
            seed_cache::invalidate(&self.project);
            slot.quarantined = true;
            eprintln!(
                "cannot preserve/reset SwiftPM lease {}: {error}",
                self.project.display()
            );
            if !failed {
                panic!("SwiftPM lease cleanup failed");
            }
        } else {
            slot.borrower = None;
            slot.background = false;
        }
        self.pool.available.notify_all();
    }
}

#[derive(Default)]
pub(super) struct Leases {
    held: Mutex<Vec<Lease>>,
}

impl Leases {
    pub(super) fn acquire(
        &self,
        tools: &Tools,
        form: Form,
        destination: &Path,
        background: bool,
    ) -> PathBuf {
        let lease = for_form(tools, form).lease_matching(form, destination, None, background);
        self.record(lease)
    }

    #[cfg(test)]
    pub(super) fn reacquire(
        &self,
        tools: &Tools,
        form: Form,
        destination: &Path,
        project: &Path,
        background: bool,
    ) -> PathBuf {
        let lease =
            for_form(tools, form).lease_matching(form, destination, Some(project), background);
        self.record(lease)
    }

    fn record(&self, lease: Lease) -> PathBuf {
        let project = lease.project.clone();
        self.held
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .push(lease);
        project
    }

    pub(super) fn release_baseline(&self, path: &Path) {
        self.release(path, true);
    }

    pub(super) fn release_success(&self, path: &Path) {
        self.release(path, false);
    }

    fn release(&self, path: &Path, preserve: bool) {
        let mut held = self.held.lock().unwrap_or_else(|error| error.into_inner());
        let index = held
            .iter()
            .position(|lease| lease.project == path)
            .expect("owned Swift baseline");
        // The enclosing managed comparison can still fail. Save this completed
        // baseline before returning its tree, and keep it until case.done().
        if preserve {
            held[index]
                .preserve()
                .expect("preserve Swift baseline diagnostics");
        }
        let lease = held.swap_remove(index);
        drop(held);
        drop(lease);
    }
}

#[cfg(test)]
#[path = "pool_tests.rs"]
mod tests;
