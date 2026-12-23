//! The `[layers]` section of an `asterion.toml` (PKG-09).

use std::collections::BTreeSet;

use asterion_compile::{Layer, LayerForeign};
use toml::{Table, Value};

use crate::packages::manifest::{self, ManifestError};

/// The keys that a layer has.
pub(crate) const KEYS: [&str; 4] = ["modules", "uses", "packages", "foreign"];

/// Reads `[layers]`. `dependencies` are the packages that the manifest names.
pub(crate) fn parse(
    table: &Table,
    dependencies: &BTreeSet<String>,
) -> Result<Vec<Layer>, ManifestError> {
    let layers = match table.get("layers") {
        Some(Value::Table(layers)) => layers,
        Some(
            Value::String(_)
            | Value::Integer(_)
            | Value::Float(_)
            | Value::Boolean(_)
            | Value::Datetime(_)
            | Value::Array(_),
        ) => return Err(ManifestError::Value("layers".to_owned())),
        None => return Ok(Vec::new()),
    };
    let declared: BTreeSet<String> = layers.keys().cloned().collect();
    let mut entries: Vec<_> = layers.iter().collect();
    entries.sort_by(|(left, _), (right, _)| left.cmp(right));
    let mut found: Vec<Layer> = Vec::new();
    let mut covered: Vec<(String, String)> = Vec::new();
    for (name, value) in entries {
        let layer = parse_layer(name, value, dependencies)?;
        for module in &layer.modules {
            check_overlap(name, module, &covered)?;
            covered.push((module.clone(), name.clone()));
        }
        found.push(layer);
    }
    for layer in &found {
        for used in &layer.uses {
            if !declared.contains(used) {
                return Err(ManifestError::UnknownLayer {
                    layer: layer.name.clone(),
                    uses: used.clone(),
                });
            }
        }
    }
    Ok(found)
}

/// Reads one layer of `[layers]`.
fn parse_layer(
    name: &str,
    value: &Value,
    dependencies: &BTreeSet<String>,
) -> Result<Layer, ManifestError> {
    let table = match value {
        Value::Table(table) => table,
        Value::String(_)
        | Value::Integer(_)
        | Value::Float(_)
        | Value::Boolean(_)
        | Value::Datetime(_)
        | Value::Array(_) => {
            return Err(ManifestError::Value(format!("layers.{name}")));
        }
    };
    let place = format!("layers.{name}");
    manifest::only_keys(table, &place)?;
    let modules = strings(&place, table, "modules")?.unwrap_or_default();
    let uses = strings(&place, table, "uses")?.unwrap_or_default();
    let packages = strings(&place, table, "packages")?;
    if let Some(packages) = &packages {
        for package in packages {
            if !dependencies.contains(package) {
                return Err(ManifestError::NotDependency {
                    layer: name.to_owned(),
                    package: package.clone(),
                });
            }
        }
    }
    let foreign = match table.get("foreign") {
        Some(Value::Boolean(true)) => LayerForeign::Allowed,
        None | Some(Value::Boolean(false)) => LayerForeign::Forbidden,
        Some(
            Value::String(_)
            | Value::Integer(_)
            | Value::Float(_)
            | Value::Datetime(_)
            | Value::Array(_)
            | Value::Table(_),
        ) => return Err(ManifestError::Value(format!("{place}.foreign"))),
    };
    Ok(Layer {
        name: name.to_owned(),
        modules,
        uses,
        packages,
        foreign,
    })
}

/// The list of text after `key` in `table`, which is at `place`, if it is there.
fn strings(place: &str, table: &Table, key: &str) -> Result<Option<Vec<String>>, ManifestError> {
    let Some(value) = table.get(key) else {
        return Ok(None);
    };
    let items = match value {
        Value::Array(items) => items,
        Value::String(_)
        | Value::Integer(_)
        | Value::Float(_)
        | Value::Boolean(_)
        | Value::Datetime(_)
        | Value::Table(_) => return Err(ManifestError::Value(format!("{place}.{key}"))),
    };
    let mut found = Vec::new();
    for item in items {
        match item {
            Value::String(text) => found.push(text.clone()),
            Value::Integer(_)
            | Value::Float(_)
            | Value::Boolean(_)
            | Value::Datetime(_)
            | Value::Array(_)
            | Value::Table(_) => return Err(ManifestError::Value(format!("{place}.{key}"))),
        }
    }
    Ok(Some(found))
}

/// Reports a module that two layers both cover, or that lies inside another one's modules.
fn check_overlap(
    layer: &str,
    module: &str,
    covered: &[(String, String)],
) -> Result<(), ManifestError> {
    for (other_module, other_layer) in covered {
        if covers(module, other_module) || covers(other_module, module) {
            return Err(ManifestError::OverlappingModules {
                layer: layer.to_owned(),
                module: module.to_owned(),
                other_layer: other_layer.clone(),
                other_module: other_module.clone(),
            });
        }
    }
    Ok(())
}

/// Whether `prefix` is `module` or a folder above it.
fn covers(prefix: &str, module: &str) -> bool {
    module == prefix
        || module
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use asterion_compile::{Layer, LayerForeign};

    use crate::packages::manifest::{ManifestError, parse};

    // [PKG-09]
    #[test]
    fn layers_are_read_with_their_parts() {
        let text = "[package]\nname = \"shop\"\n\n[dependencies]\n\
                    shop_api = { path = \"../shop_api\" }\n\n[layers]\n\
                    domain = { modules = [\"domain\"], uses = [], packages = [\"shop_api\"] }\n\
                    app = { modules = [\"app\"], uses = [\"domain\"] }\n\
                    adapters = { modules = [\"adapters\"], uses = [\"domain\", \"app\"], \
                    foreign = true }\n";
        let layers = parse(text).unwrap().layers;
        assert_eq!(
            layers,
            [
                Layer {
                    name: "adapters".to_owned(),
                    modules: vec!["adapters".to_owned()],
                    uses: vec!["domain".to_owned(), "app".to_owned()],
                    packages: None,
                    foreign: LayerForeign::Allowed,
                },
                Layer {
                    name: "app".to_owned(),
                    modules: vec!["app".to_owned()],
                    uses: vec!["domain".to_owned()],
                    packages: None,
                    foreign: LayerForeign::Forbidden,
                },
                Layer {
                    name: "domain".to_owned(),
                    modules: vec!["domain".to_owned()],
                    uses: Vec::new(),
                    packages: Some(vec!["shop_api".to_owned()]),
                    foreign: LayerForeign::Forbidden,
                },
            ]
        );
    }

    // [PKG-09]
    #[test]
    fn uses_must_name_another_layer() {
        let text = "[package]\nname = \"shop\"\n[layers]\n\
                    app = { modules = [\"app\"], uses = [\"domain\"] }\n";
        assert_eq!(
            parse(text),
            Err(ManifestError::UnknownLayer {
                layer: "app".to_owned(),
                uses: "domain".to_owned(),
            })
        );
    }

    // [PKG-09]
    #[test]
    fn packages_must_name_a_dependency() {
        let text = "[package]\nname = \"shop\"\n[dependencies]\n\
                    money = { path = \"../money\" }\n[layers]\n\
                    app = { modules = [\"app\"], packages = [\"money\", \"ui\"] }\n";
        assert_eq!(
            parse(text),
            Err(ManifestError::NotDependency {
                layer: "app".to_owned(),
                package: "ui".to_owned(),
            })
        );
    }

    // [PKG-09]
    #[test]
    fn a_module_is_in_at_most_one_layer() {
        let same = "[package]\nname = \"shop\"\n[layers]\n\
                    app = { modules = [\"domain\"] }\ndomain = { modules = [\"domain\"] }\n";
        assert_eq!(
            parse(same),
            Err(ManifestError::OverlappingModules {
                layer: "domain".to_owned(),
                module: "domain".to_owned(),
                other_layer: "app".to_owned(),
                other_module: "domain".to_owned(),
            })
        );
        let inside = "[package]\nname = \"shop\"\n[layers]\n\
                      domain = { modules = [\"domain\"] }\n\
                      order = { modules = [\"domain/order\"] }\n";
        assert_eq!(
            parse(inside),
            Err(ManifestError::OverlappingModules {
                layer: "order".to_owned(),
                module: "domain/order".to_owned(),
                other_layer: "domain".to_owned(),
                other_module: "domain".to_owned(),
            })
        );
    }

    // [PKG-09]
    #[test]
    fn a_layer_rejects_unknown_keys_and_wrong_types() {
        let package = "[package]\nname = \"shop\"\n[layers]\n";
        let error = |text: &str| parse(&format!("{package}{text}")).unwrap_err();
        assert_eq!(
            error("app = { modules = [\"app\"], owner = \"me\" }\n"),
            ManifestError::UnknownKey("layers.app.owner".to_owned())
        );
        assert_eq!(
            error("app = { modules = \"app\" }\n"),
            ManifestError::Value("layers.app.modules".to_owned())
        );
        assert_eq!(
            error("app = { modules = [\"app\"], uses = [1] }\n"),
            ManifestError::Value("layers.app.uses".to_owned())
        );
        assert_eq!(
            error("app = { modules = [\"app\"], packages = \"money\" }\n"),
            ManifestError::Value("layers.app.packages".to_owned())
        );
        assert_eq!(
            error("app = { modules = [\"app\"], foreign = \"yes\" }\n"),
            ManifestError::Value("layers.app.foreign".to_owned())
        );
        assert_eq!(
            error("app = \"yes\"\n"),
            ManifestError::Value("layers.app".to_owned())
        );
        assert_eq!(
            parse("layers = [\"app\"]\n[package]\nname = \"shop\"\n"),
            Err(ManifestError::Value("layers".to_owned()))
        );
    }
}
