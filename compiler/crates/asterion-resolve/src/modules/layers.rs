//! The layers of a package, and what they forbid (PKG-09).

use asterion_diag::{Location, Report};
use asterion_span::FileId;
use asterion_spec::SpecRule;

use crate::modules::packages::{Modules, PackageId};

/// A layer of a package (PKG-09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    /// The name that `uses` and messages use.
    pub name: String,
    /// The modules that belong to this layer, including everything below them.
    pub modules: Vec<String>,
    /// The other layers whose modules this layer may import.
    pub uses: Vec<String>,
    /// The dependencies that this layer may import. `None` allows all of them.
    pub packages: Option<Vec<String>>,
    /// Whether this layer may contain `extern` declarations.
    pub foreign: Foreign,
}

/// Whether a layer may contain `extern` declarations (PKG-09).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Foreign {
    /// The layer may not contain `extern` declarations.
    Forbidden,
    /// The layer may contain `extern` declarations.
    Allowed,
}

/// Why the layers of a package forbid something (PKG-09).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LayerDenial {
    /// A module that is neither `main`, `lib`, nor a test file is in no layer.
    Unlayered {
        /// The path of the module.
        module: String,
    },
    /// A module imports from a layer that its layer does not list in `uses`.
    Uses {
        /// The layer of the module that imports.
        layer: String,
        /// The layer of the imported module.
        target: String,
    },
    /// A module imports a dependency that its layer does not list in `packages`.
    Package {
        /// The layer of the module that imports.
        layer: String,
        /// The name of the dependency.
        package: String,
    },
    /// An `extern` declaration is in a layer without `foreign = true`.
    Foreign {
        /// The layer that contains the declaration.
        layer: String,
    },
    /// An `extern` declaration is in `main`, `lib`, or a test file, which are in no layer.
    ForeignOutside,
}

impl Modules {
    /// Gives a package its layers (PKG-09).
    pub fn set_layers(&mut self, package: PackageId, layers: Vec<Layer>) {
        self.layers.insert(package, layers);
    }

    /// The module that is in no layer, if its package declares layers and it is not `main`, `lib`,
    /// or a test file.
    #[must_use]
    pub fn unlayered(&self, file: FileId) -> Option<LayerDenial> {
        let package = self.package_of(file);
        self.layers_of(package)?;
        let module = self.module_path(file)?;
        let outside = is_main_or_lib(module) || self.is_test_file(file);
        if outside || self.layer_of(package, module).is_some() {
            return None;
        }
        Some(LayerDenial::Unlayered {
            module: module.to_owned(),
        })
    }

    /// Why the module in `file` cannot import `path` because of its layer (PKG-09).
    #[must_use]
    pub fn forbidden_import(&self, from: FileId, path: &str) -> Option<LayerDenial> {
        let package = self.package_of(from);
        self.layers_of(package)?;
        let module = self.module_path(from)?;
        let outside = is_main_or_lib(module) || self.is_test_file(from);
        if outside {
            return None;
        }
        let layer = self.layer_of(package, module)?;
        if is_standard(path) {
            return None;
        }
        let first = path.split_once('/').map_or(path, |(first, _)| first);
        if self.has_dependency(package, first) {
            return Self::check_package(layer, first);
        }
        let target = self.layer_of(package, path)?;
        let allowed = target.name == layer.name || layer.uses.contains(&target.name);
        (!allowed).then(|| LayerDenial::Uses {
            layer: layer.name.clone(),
            target: target.name.clone(),
        })
    }

    /// Why the module in `file` cannot contain an `extern` declaration because of its layer
    /// (PKG-09).
    #[must_use]
    pub fn forbidden_foreign(&self, file: FileId) -> Option<LayerDenial> {
        let package = self.package_of(file);
        self.layers_of(package)?;
        let module = self.module_path(file)?;
        if is_main_or_lib(module) || self.is_test_file(file) {
            return Some(LayerDenial::ForeignOutside);
        }
        let Some(layer) = self.layer_of(package, module) else {
            return Some(LayerDenial::ForeignOutside);
        };
        match layer.foreign {
            Foreign::Allowed => None,
            Foreign::Forbidden => Some(LayerDenial::Foreign {
                layer: layer.name.clone(),
            }),
        }
    }

    fn check_package(layer: &Layer, package: &str) -> Option<LayerDenial> {
        let allowed = layer
            .packages
            .as_ref()
            .is_none_or(|names| names.iter().any(|name| name == package));
        (!allowed).then(|| LayerDenial::Package {
            layer: layer.name.clone(),
            package: package.to_owned(),
        })
    }

    /// The layers of `package`, or `None` if it declares none.
    fn layers_of(&self, package: PackageId) -> Option<&[Layer]> {
        let layers = self.layers.get(&package)?;
        (!layers.is_empty()).then_some(layers.as_slice())
    }

    /// The layer that covers `module` in `package`.
    fn layer_of(&self, package: PackageId, module: &str) -> Option<&Layer> {
        let layers = self.layers_of(package)?;
        layers
            .iter()
            .find(|layer| layer.modules.iter().any(|prefix| covers(prefix, module)))
    }
}

/// Whether a module is `main` or `lib`, which are in no layer and may import from all of them.
fn is_main_or_lib(module: &str) -> bool {
    matches!(module, "main" | "lib")
}

/// Whether `prefix` is `module` or a folder above it.
pub(super) fn covers(prefix: &str, module: &str) -> bool {
    module == prefix
        || module
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.starts_with('/'))
}

/// Whether an import path belongs to the standard library (PKG-05).
fn is_standard(path: &str) -> bool {
    path == "std" || path.starts_with("std/")
}

/// An error about the layers of a package (PKG-09).
pub(crate) fn report(denial: LayerDenial, place: Location) -> Report {
    match denial {
        LayerDenial::Unlayered { module } => Report::new(
            SpecRule::PKG_09,
            place,
            format!("the module `{module}` is in no layer"),
        )
        .note(format!(
            "add `{module}` to `modules` of a layer under `[layers]` in `asterion.toml`"
        )),
        LayerDenial::Uses { layer, target } => Report::new(
            SpecRule::PKG_09,
            place,
            format!("the layer `{layer}` cannot import from the layer `{target}`"),
        )
        .note(format!(
            "add `{target}` to `uses` of `{layer}` in `[layers]` in `asterion.toml`"
        )),
        LayerDenial::Package { layer, package } => Report::new(
            SpecRule::PKG_09,
            place,
            format!("the layer `{layer}` cannot import the dependency `{package}`"),
        )
        .note(format!(
            "add `{package}` to `packages` of `{layer}` in `[layers]` in `asterion.toml`"
        )),
        LayerDenial::ForeignOutside => Report::new(
            SpecRule::PKG_09,
            place,
            "this module is in no layer, so it cannot contain `extern` declarations",
        )
        .note("move the declaration to a module of a layer with `foreign = true`"),
        LayerDenial::Foreign { layer } => Report::new(
            SpecRule::PKG_09,
            place,
            format!("the layer `{layer}` cannot contain `extern` declarations"),
        )
        .note(format!(
            "set `foreign = true` on `{layer}` in `[layers]` in `asterion.toml`, or move the \
             declaration to a layer that has it"
        )),
    }
}
