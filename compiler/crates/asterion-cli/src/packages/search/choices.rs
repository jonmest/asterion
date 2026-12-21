//! Chooses one version of each package that is asked for by version (PKG-07, PKG-15).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::packages::git::{self, Release, Tag};
use crate::packages::lock::Entry;
use crate::packages::manifest::{Commit, Versioned};
use crate::packages::search::problem::{Asked, NoRelease, PackageError, Stale, TagMoved, What};
use crate::packages::version::{Requirement, Version};

/// How much the versions in `asterion.lock` count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keep {
    /// A build: a version in the file that no longer fits is an error. A package that the file
    /// does not have gets its newest version.
    Always,
    /// The same in an editor, which chooses nothing (PKG-24).
    Only,
    /// `asterion update`: where a version does not fit, the newest one is chosen instead.
    WhereItFits,
}

/// A package that `asterion update name@2` moves to other versions than `asterion.toml` asks for.
#[derive(Debug, Clone)]
pub(crate) struct Raised {
    pub(crate) name: String,
    pub(crate) version: Requirement,
    /// The full paths of the packages whose `asterion.toml` will ask for the new versions.
    pub(crate) programs: Vec<PathBuf>,
}

/// The chosen versions, and everything that decides them.
#[derive(Debug)]
pub(crate) struct Choices {
    locked: Vec<Entry>,
    keep: Keep,
    /// The packages whose version in `asterion.lock` does not count.
    free: BTreeSet<String>,
    raised: Vec<Raised>,
    /// The packages whose Git tags may have moved.
    accepted: Vec<String>,
    /// What was asked for so far, in the order of the search.
    asked: Vec<Asked>,
    taken: BTreeMap<String, Taken>,
    /// The Git tags of each repository that was looked at.
    tags: BTreeMap<String, Vec<Tag>>,
}

/// What was chosen for a package.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Taken {
    commit: Commit,
    /// `None` if `asterion.toml` names the commit.
    release: Option<Release>,
}

/// The package that asks for another one.
pub(crate) struct Asker<'search> {
    /// The way to it from the program, such as `shop -> invoices`.
    pub(crate) way: String,
    /// Whether it is the program itself.
    pub(crate) is_program: bool,
    /// The full path of its folder.
    pub(crate) folder: &'search Path,
    /// Its `asterion.toml`.
    pub(crate) file: &'search Path,
}

/// A newer version than the chosen one, which is not compatible with it.
pub(crate) struct Newer {
    pub(crate) name: String,
    pub(crate) chosen: Version,
    pub(crate) newest: Version,
}

impl Choices {
    pub(crate) fn new(locked: Vec<Entry>, keep: Keep) -> Self {
        Self {
            locked,
            keep,
            free: BTreeSet::new(),
            raised: Vec::new(),
            accepted: Vec::new(),
            asked: Vec::new(),
            taken: BTreeMap::new(),
            tags: BTreeMap::new(),
        }
    }

    /// The choices of `asterion update`, which chooses the packages in `names` anew, or all of
    /// them if there are none.
    pub(crate) fn update(
        locked: Vec<Entry>,
        names: &[String],
        raised: Vec<Raised>,
        accepted: &[String],
    ) -> Self {
        let free = if names.is_empty() {
            locked.iter().map(|entry| entry.name.clone()).collect()
        } else {
            names.iter().cloned().collect()
        };
        Self {
            free,
            raised,
            accepted: accepted.to_vec(),
            ..Self::new(locked, Keep::WhereItFits)
        }
    }

    /// What `asterion.lock` says.
    pub(crate) fn locked(&self) -> &[Entry] {
        &self.locked
    }

    /// Runs a search for packages. If a version in `asterion.lock` turns out not to fit, and that
    /// is no error, the search starts again without this version, because the packages that it
    /// needs were already looked at. Each start drops one version, so this ends.
    pub(crate) fn settle<T>(
        &mut self,
        mut search: impl FnMut(&mut Self) -> Result<T, PackageError>,
    ) -> Result<T, PackageError> {
        loop {
            self.asked.clear();
            self.taken.clear();
            match search(self) {
                Err(PackageError::Stale(stale))
                    if self.keep == Keep::WhereItFits && self.free.insert(stale.name.clone()) => {}
                result => return result,
            }
        }
    }

    /// Chooses the commit for a package that is asked for by version, and its Git tag. All that
    /// ask for the package get the same one.
    pub(super) fn choose(
        &mut self,
        asker: &Asker<'_>,
        name: &str,
        wanted: &Versioned,
    ) -> Result<(Commit, String), PackageError> {
        let is_raised = |raised: &&Raised| {
            raised.name == name
                && raised
                    .programs
                    .iter()
                    .any(|program| program == asker.folder)
        };
        let raised = self.raised.iter().find(is_raised);
        let version =
            raised.map_or_else(|| wanted.version.clone(), |raised| raised.version.clone());
        let wanted = Versioned {
            version,
            ..wanted.clone()
        };
        let what = What::Version(wanted.version.clone());
        self.ask(asker, name, &wanted.url, what);
        // Said first, because no version in `asterion.lock` could change it.
        let disagrees = |asked: &Asked| match &asked.what {
            What::Version(version) => asked.name == name && !version.agrees_with(&wanted.version),
            What::Commit(_) => false,
        };
        if self.asked.iter().any(disagrees) {
            return Err(self.disagreement(name));
        }
        let release = match self.locked_release(asker, name, &wanted)? {
            Some(release) => release,
            None => self.newest(asker, name, &wanted)?,
        };
        let taken = Taken {
            commit: Commit {
                url: wanted.url,
                id: release.tag.commit.clone(),
                folder: wanted.folder,
            },
            release: Some(release.clone()),
        };
        let commit = taken.commit.clone();
        self.take(name, taken)?;
        Ok((commit, release.tag.name))
    }

    /// Records that an `asterion.toml` names this commit of a package.
    pub(super) fn pin(
        &mut self,
        asker: &Asker<'_>,
        name: &str,
        commit: &Commit,
    ) -> Result<(), PackageError> {
        self.ask(asker, name, &commit.url, What::Commit(commit.id.clone()));
        let taken = Taken {
            commit: commit.clone(),
            release: None,
        };
        self.take(name, taken)
    }

    /// Two packages from Git with one name have to be the same, if one is chosen by version. Two
    /// named commits are compared where all packages are.
    fn take(&mut self, name: &str, taken: Taken) -> Result<(), PackageError> {
        let is_chosen = taken.release.is_some();
        let commit = taken.commit.clone();
        let Some(before) = self.taken.insert(name.to_owned(), taken) else {
            return Ok(());
        };
        if before.commit != commit && (is_chosen || before.release.is_some()) {
            return Err(self.disagreement(name));
        }
        Ok(())
    }

    fn ask(&mut self, asker: &Asker<'_>, name: &str, url: &str, what: What) {
        let new = Asked {
            by: asker.way.clone(),
            is_direct: asker.is_program,
            name: name.to_owned(),
            url: url.to_owned(),
            what,
        };
        // The packages of a workspace can lead to the same package twice.
        if !self.asked.contains(&new) {
            self.asked.push(new);
        }
    }

    fn disagreement(&self, name: &str) -> PackageError {
        let asked = self.asked.iter().filter(|asked| asked.name == name);
        PackageError::Disagree(asked.cloned().collect())
    }

    /// The version in `asterion.lock`, if it counts and there is one.
    fn locked_release(
        &self,
        asker: &Asker<'_>,
        name: &str,
        wanted: &Versioned,
    ) -> Result<Option<Release>, PackageError> {
        if self.free.contains(name) {
            return Ok(None);
        }
        let from = asker.file.to_owned();
        let Some(entry) = self.locked.iter().find(|entry| entry.name == name) else {
            return match self.keep {
                Keep::Always | Keep::WhereItFits => Ok(None),
                Keep::Only => Err(PackageError::NotChosen {
                    from,
                    name: name.to_owned(),
                }),
            };
        };
        let release = release_of(entry).filter(|_| is_same_place(entry, wanted));
        let locked = release.as_ref().map(|release| release.version.to_string());
        match release.filter(|release| wanted.version.allows(&release.version)) {
            Some(release) => Ok(Some(release)),
            None => Err(PackageError::Stale(Box::new(Stale {
                from,
                name: name.to_owned(),
                asked: wanted.version.clone(),
                locked,
            }))),
        }
    }

    /// The newest version of a package that is asked for.
    fn newest(
        &mut self,
        asker: &Asker<'_>,
        name: &str,
        wanted: &Versioned,
    ) -> Result<Release, PackageError> {
        let tags = self.tags_of(asker, name, &wanted.url)?;
        self.check_tag(name)?;
        let releases = git::releases(&tags, wanted.folder.as_deref());
        let newest = releases.last().map(|release| release.tag.name.clone());
        let mut fitting = releases.into_iter().rev();
        let fitting = fitting.find(|release| wanted.version.allows(&release.version));
        fitting.ok_or_else(|| {
            PackageError::NoRelease(Box::new(NoRelease {
                from: asker.file.to_owned(),
                name: name.to_owned(),
                asked: wanted.version.clone(),
                newest,
            }))
        })
    }

    fn tags_of(
        &mut self,
        asker: &Asker<'_>,
        name: &str,
        url: &str,
    ) -> Result<Vec<Tag>, PackageError> {
        if let Some(tags) = self.tags.get(url) {
            return Ok(tags.clone());
        }
        let tags = git::tags(url).map_err(|error| PackageError::Tags {
            from: asker.file.to_owned(),
            name: name.to_owned(),
            error,
        })?;
        self.tags.insert(url.to_owned(), tags.clone());
        Ok(tags)
    }

    /// Reports a commit of a version that is not in its repository any more. Often its Git tag was
    /// moved, which says more than what Git said.
    pub(super) fn why_missing(
        &mut self,
        asker: &Asker<'_>,
        name: &str,
        url: &str,
    ) -> Option<PackageError> {
        self.tags_of(asker, name, url).ok()?;
        self.check_tag(name).err()
    }

    /// Whether the Git tag of the version in `asterion.lock` is still at its commit, as far as the
    /// Git tags of its repository were read.
    fn check_tag(&self, name: &str) -> Result<(), PackageError> {
        let locked = self.locked.iter().find(|entry| entry.name == name);
        let Some(entry) = locked.filter(|_| !self.accepted.iter().any(|other| other == name))
        else {
            return Ok(());
        };
        let tags = self.tags.get(&entry.commit.url).into_iter().flatten();
        let mut same = tags.filter(|tag| entry.tag.as_ref() == Some(&tag.name));
        match same.find(|tag| tag.commit != entry.commit.id) {
            Some(tag) => Err(PackageError::TagMoved(Box::new(TagMoved {
                name: name.to_owned(),
                tag: tag.name.clone(),
                locked: entry.commit.id.clone(),
                now: tag.commit.clone(),
            }))),
            None => Ok(()),
        }
    }

    /// The packages that the program itself asks for by version, and that have a newer finished
    /// version which is not compatible with the chosen one. Only the Git tags that were read say
    /// something about that.
    pub(crate) fn newer(&self) -> Vec<Newer> {
        let direct = self.asked.iter().filter(|asked| asked.is_direct);
        let names: BTreeSet<_> = direct.map(|asked| &asked.name).collect();
        let newer = |name: &String| {
            let taken = self.taken.get(name)?;
            let chosen = &taken.release.as_ref()?.version;
            let tags = self.tags.get(&taken.commit.url)?;
            let mut releases = git::releases(tags, taken.commit.folder.as_deref()).into_iter();
            let newest = releases.rfind(|release| release.version.is_finished())?;
            let is_newer = newest.version > *chosen && !newest.version.is_compatible(chosen);
            is_newer.then(|| Newer {
                name: name.clone(),
                chosen: chosen.clone(),
                newest: newest.version,
            })
        };
        names.into_iter().filter_map(newer).collect()
    }
}

/// The version of a package in `asterion.lock`. `None` if it was not chosen by version.
fn release_of(entry: &Entry) -> Option<Release> {
    Some(Release {
        version: Version::parse(entry.version.as_ref()?)?,
        tag: Tag {
            name: entry.tag.clone()?,
            commit: entry.commit.id.clone(),
        },
    })
}

/// Whether the file has the package from the repository and the folder that are asked for.
fn is_same_place(entry: &Entry, wanted: &Versioned) -> bool {
    entry.commit.url == wanted.url && entry.commit.folder == wanted.folder
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{Asker, Choices, Keep, PackageError, Requirement, Versioned};

    // [PKG-24]
    #[test]
    fn an_editor_chooses_no_version() {
        let mut choices = Choices::new(Vec::new(), Keep::Only);
        let asker = Asker {
            way: "shop".to_owned(),
            is_program: true,
            folder: Path::new("/shop"),
            file: Path::new("/shop/asterion.toml"),
        };
        let wanted = Versioned {
            url: "https://example.com/json.git".to_owned(),
            folder: None,
            version: Requirement::parse("2.1").unwrap(),
        };
        let chosen = choices.settle(|choices| choices.choose(&asker, "json", &wanted));
        assert!(matches!(chosen, Err(PackageError::NotChosen { .. })));
    }
}
