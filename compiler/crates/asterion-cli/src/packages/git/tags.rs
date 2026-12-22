//! The Git tags of a repository that name its releases, such as `v2.1.3` (PKG-13).

use std::collections::BTreeMap;

use crate::disk;
use crate::packages::git::GitError;
use crate::packages::git::commits;
use crate::packages::manifest;
use crate::packages::version::Version;

/// A Git tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Tag {
    pub(crate) name: String,
    /// The full ID of the commit that it points to.
    pub(crate) commit: String,
}

/// A version of a package that a Git tag names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Release {
    pub(crate) version: Version,
    pub(crate) tag: Tag,
}

/// The Git tags of the repository at `url`, which can be a folder. Nothing is fetched.
pub(crate) fn tags(url: &str) -> Result<Vec<Tag>, GitError> {
    // Git reads the settings of the repository around the folder that it runs in, so it runs in
    // one that is in no project.
    let cache = disk::cache().ok_or(GitError::NoCache)?;
    let folder = cache.join("git");
    disk::create_folder(&folder).map_err(GitError::Disk)?;
    let mut command = commits::command(&folder);
    command.args(["ls-remote", "--tags", "--", url]);
    // The cache itself can be in a project.
    let cache = disk::full_path(&cache).map_err(GitError::Disk)?;
    command.env("GIT_CEILING_DIRECTORIES", cache);
    let listed = commits::printed(command)?;
    Ok(read(&listed))
}

/// Reads what `git ls-remote --tags` prints. A Git tag with a message is an object of its own. Its
/// commit follows on a line whose name ends in `^{}`.
fn read(listed: &str) -> Vec<Tag> {
    let mut found = BTreeMap::new();
    for line in listed.lines() {
        let Some((commit, name)) = line.split_once("\trefs/tags/") else {
            continue;
        };
        if manifest::is_commit(commit) {
            found.insert(name.strip_suffix("^{}").unwrap_or(name), commit);
        }
    }
    let tags = found.into_iter().map(|(name, commit)| Tag {
        name: name.to_owned(),
        commit: commit.to_owned(),
    });
    tags.collect()
}

/// The releases of the package in `folder` of a repository with these Git tags, from the lowest
/// version to the highest. Other Git tags mean nothing.
pub(crate) fn releases(tags: &[Tag], folder: Option<&str>) -> Vec<Release> {
    let start = tag_name(folder, "");
    let release = |tag: &Tag| {
        let version = Version::parse(tag.name.strip_prefix(&start)?)?;
        let tag = tag.clone();
        Some(Release { version, tag })
    };
    let mut releases: Vec<_> = tags.iter().filter_map(release).collect();
    releases.sort_by(|one, other| one.version.cmp(&other.version));
    releases
}

/// The name of the Git tag for a version of the package in `folder` of its repository.
pub(crate) fn tag_name(folder: Option<&str>, version: &str) -> String {
    folder.map_or_else(
        || format!("v{version}"),
        |folder| format!("{folder}/v{version}"),
    )
}

#[cfg(test)]
mod tests {
    use super::{read, releases};

    // [PKG-13]
    #[test]
    fn the_git_tags_that_name_releases_are_read() {
        let [one, two, three] = ["1", "2", "3"].map(|digit| digit.repeat(40));
        let listed = format!(
            "{one}\trefs/tags/v1.10.0\n{two}\trefs/tags/v1.9.0\n{three}\trefs/tags/v1.9.0^{{}}\n\
             {one}\trefs/tags/packages/json/v3.0.0\n{one}\trefs/tags/v2\n{one}\trefs/tags/new\n"
        );
        let tags = read(&listed);
        let found = |folder| {
            let found = releases(&tags, folder).into_iter();
            let found = found.map(|release| (release.version.to_string(), release.tag.commit));
            found.collect::<Vec<_>>()
        };
        assert_eq!(
            found(None),
            [
                ("1.9.0".to_owned(), three),
                ("1.10.0".to_owned(), one.clone())
            ]
        );
        assert_eq!(found(Some("packages/json")), [("3.0.0".to_owned(), one)]);
    }
}
