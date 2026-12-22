//! The name of an image, such as `ghcr.io/acme/shop:1.4.0`.

use std::fmt::{self, Display, Formatter};

/// The registry that a name without one means, as Docker and others read it.
const USUAL_REGISTRY: &str = "docker.io";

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
        path.split('/').all(is_part).then(|| Self {
            repository: repository.to_owned(),
            tag,
        })
    }

    /// The name with its registry, also if it is the usual one.
    pub(super) fn full(&self) -> String {
        match self.repository.split_once('/') {
            Some((registry, _)) if is_registry(registry) => self.to_string(),
            Some(_) => format!("{USUAL_REGISTRY}/{self}"),
            None => format!("{USUAL_REGISTRY}/library/{self}"),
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
    let is_host = |letter: char| letter.is_ascii_alphanumeric() || letter == '.' || letter == '-';
    let is_port = |port: &str| !port.is_empty() && port.chars().all(|c| c.is_ascii_digit());
    let is_address = host == "localhost" || host.contains('.') || port.is_some();
    is_address && !host.is_empty() && host.chars().all(is_host) && port.is_none_or(is_port)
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
}
