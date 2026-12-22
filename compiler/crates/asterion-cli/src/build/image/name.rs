//! The name of an image, such as `ghcr.io/acme/shop:1.4.0`.

use std::fmt::{self, Display, Formatter};

/// The registry that a name without one means, as Docker and others read it.
const USUAL_REGISTRY: &str = "docker.io";

/// The longest name that Docker and registries take, without the tag.
const MOST: usize = 255;

/// The longest tag that they take.
const MOST_OF_TAG: usize = 128;

/// The name of an image.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Name {
    /// The part before the `:`.
    repository: String,
    /// The part after it: the version.
    pub(super) tag: String,
}

impl Name {
    /// The name with these two parts, or `None` if `repository` is not the name of an image.
    pub(super) fn new(repository: &str, tag: String) -> Option<Self> {
        let path = match repository.split_once('/') {
            Some((registry, path)) if is_registry(registry) => path,
            Some(_) | None => repository,
        };
        let name = Self {
            repository: repository.to_owned(),
            tag,
        };
        let is_name = path.split('/').all(is_part)
            && name.tag.len() <= MOST_OF_TAG
            && name.full_repository().len() <= MOST;
        is_name.then_some(name)
    }

    /// The name with its registry, also if it is the usual one.
    pub(super) fn full(&self) -> String {
        format!("{}:{}", self.full_repository(), self.tag)
    }

    /// The same without the tag.
    fn full_repository(&self) -> String {
        let repository = &self.repository;
        match repository.split_once('/') {
            Some((registry, _)) if is_registry(registry) => repository.clone(),
            Some(_) => format!("{USUAL_REGISTRY}/{repository}"),
            None => format!("{USUAL_REGISTRY}/library/{repository}"),
        }
    }
}

impl Display for Name {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.repository, self.tag)
    }
}

/// Whether the first part of a name is the address of a registry: it has a point or a port, or is
/// `localhost`.
fn is_registry(first: &str) -> bool {
    let (host, port) = match first.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (first, None),
    };
    let is_letter = |letter: char| letter.is_ascii_alphanumeric();
    let is_label = |label: &str| {
        let is_ended = label.starts_with(is_letter) && label.ends_with(is_letter);
        is_ended
            && label
                .chars()
                .all(|letter| is_letter(letter) || letter == '-')
    };
    let is_port = |port: &str| !port.is_empty() && port.chars().all(|c| c.is_ascii_digit());
    let is_address = host == "localhost" || host.contains('.') || port.is_some();
    is_address && host.split('.').all(is_label) && port.is_none_or(is_port)
}

/// Whether a part of a name is what registries take: small letters and digits, and between them
/// `.`, `_`, `__`, or any number of `-`.
fn is_part(part: &str) -> bool {
    let is_letter = |letter: char| letter.is_ascii_lowercase() || letter.is_ascii_digit();
    let is_ended = part.starts_with(is_letter) && part.ends_with(is_letter);
    let mut between = part.split(is_letter).filter(|between| !between.is_empty());
    is_ended
        && between.all(|between| {
            matches!(between, "." | "_" | "__") || between.chars().all(|letter| letter == '-')
        })
}

#[cfg(test)]
mod tests {
    use super::Name;

    // [PKG-31]
    #[test]
    fn a_name_is_what_registries_take() {
        for (repository, full) in [
            ("shop", "docker.io/library/shop:1.0.0"),
            ("acme/shop_web", "docker.io/acme/shop_web:1.0.0"),
            ("ghcr.io/acme/shop", "ghcr.io/acme/shop:1.0.0"),
            ("localhost:5000/a--b/c", "localhost:5000/a--b/c:1.0.0"),
        ] {
            let name = Name::new(repository, "1.0.0".to_owned()).unwrap();
            assert_eq!(name.full(), full);
        }
        for wrong in [
            "", "myShop", "_shop", "shop_", "a___b", "a//b", "shop:1", "/shop", "ghcr.io/",
            "shop web",
        ] {
            assert_eq!(Name::new(wrong, String::new()), None, "{wrong}");
        }
    }

    // [PKG-31]
    #[test]
    fn a_name_that_docker_would_not_load_is_none() {
        for wrong in [
            "..x/shop",
            "-x.y/shop",
            "x-.y/shop",
            "x..y/shop",
            ":80/shop",
        ] {
            assert_eq!(Name::new(wrong, String::new()), None, "{wrong}");
        }
        let long = |length| Name::new(&format!("a.b/{}", "a".repeat(length)), "1".to_owned());
        assert!(long(251).is_some() && long(252).is_none());
        assert!(Name::new("shop", "1".repeat(129)).is_none());
    }
}
