//! All files that the wanted ones need, with the whole names of their types.

use std::collections::{BTreeMap, BTreeSet};

use crate::problem::{Problem, ProblemKind};
use crate::read::tree::{
    Enum, Extension, Field, File, Kind, Label, Message, Presence, Side, Syntax,
};
use crate::{Load, library, read};

/// Files with their paths as imports name them, and where each type is.
#[derive(Debug, Default)]
pub(crate) struct Files {
    /// The files, each one after those that it imports.
    pub(crate) all: Vec<File>,
    types: BTreeMap<String, Found>,
}

/// Where a type is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Found {
    /// The path of its file.
    pub(crate) path: String,
    is_message: bool,
}

/// Reads the wanted files and all that they import.
pub(crate) fn read(wanted: &[String], load: &Load<'_>) -> Result<Files, Problem> {
    let mut reading = Reading {
        load,
        files: Files::default(),
        done: BTreeSet::new(),
        open: Vec::new(),
        missing: None,
    };
    for path in wanted {
        reading.file(path, None)?;
    }
    let missing = reading.missing;
    let mut files = reading.files;
    files.types = types(&files.all)?;
    let mut all = Vec::new();
    for file in &files.all {
        all.push(resolved(file.clone(), &files.types).map_err(|problem| {
            let is_unknown = matches!(problem.kind, ProblemKind::NoType(_));
            missing.clone().filter(|_| is_unknown).unwrap_or(problem)
        })?);
    }
    files.all = all;
    Ok(files)
}

impl Files {
    /// The file with a type.
    pub(crate) fn of_type(&self, name: &str) -> Option<&Found> {
        self.types.get(name)
    }

    /// The paths of the files whose types a file uses, in the order of the alphabet.
    pub(crate) fn used_by(&self, file: &File) -> BTreeSet<&str> {
        let mut names: Vec<&str> = Vec::new();
        let mut messages: Vec<&Message> = file.messages.iter().collect();
        while let Some(message) = messages.pop() {
            messages.extend(&message.messages);
            let added = message.extensions.iter().map(|extension| &extension.field);
            let fields = message.fields.iter().chain(added);
            names.extend(fields.filter_map(|field| type_of(&field.kind)));
        }
        let added = file.extensions.iter().map(|extension| &extension.field);
        names.extend(added.filter_map(|field| type_of(&field.kind)));
        let methods = file.services.iter().flat_map(|service| &service.methods);
        for method in methods {
            names.extend([
                method.request.message.as_str(),
                method.answer.message.as_str(),
            ]);
        }
        let found = names.into_iter().filter_map(|name| self.types.get(name));
        found
            .map(|found| found.path.as_str())
            .filter(|path| *path != file.path)
            .collect()
    }
}

/// The name of the type of a field, if it is not a plain one.
fn type_of(kind: &Kind) -> Option<&str> {
    match kind {
        Kind::Plain(_) => None,
        Kind::Written(name) | Kind::Message(name) | Kind::Enum(name) | Kind::Group(name) => {
            Some(name)
        }
    }
}

/// Reads files, each after its imports.
struct Reading<'load> {
    load: &'load Load<'load>,
    files: Files,
    done: BTreeSet<String>,
    /// The files whose imports are being read.
    open: Vec<String>,
    /// The first import that is in none of the folders.
    missing: Option<Problem>,
}

impl Reading<'_> {
    /// Reads a file. `from` is the path and the line of the import that names it.
    fn file(&mut self, path: &str, from: Option<(&str, u32)>) -> Result<(), Problem> {
        if self.done.contains(path) {
            return Ok(());
        }
        let (importer, line) = from.unwrap_or((path, 0));
        let problem = |kind| Problem {
            path: importer.to_owned(),
            line,
            kind,
        };
        if self.open.iter().any(|open| open == path) {
            return Err(problem(ProblemKind::Circle(path.to_owned())));
        }
        let known = library::known(path).map(|known| known.text.to_owned());
        let Some(text) = known.or_else(|| (self.load)(path)) else {
            // Many files import what only the options of other tools need. So it is a problem only
            // if there is a type that cannot be found.
            let missing = problem(ProblemKind::NoFile(path.to_owned()));
            if importer == path {
                return Err(missing);
            }
            self.missing.get_or_insert(missing);
            return Ok(());
        };
        let file = read::read(path, &text)?;
        self.open.push(path.to_owned());
        for import in &file.imports {
            self.file(&import.path, Some((path, import.line)))?;
        }
        self.open.pop();
        self.done.insert(path.to_owned());
        self.files.all.push(file);
        Ok(())
    }
}

/// A name inside of another one.
pub(crate) fn within(outer: &str, name: &str) -> String {
    if outer.is_empty() {
        name.to_owned()
    } else {
        format!("{outer}.{name}")
    }
}

/// The types of all files by their whole names.
fn types(files: &[File]) -> Result<BTreeMap<String, Found>, Problem> {
    let mut types = BTreeMap::new();
    for file in files {
        add_types(
            file,
            &file.package,
            (&file.messages, &file.enums),
            &mut types,
        )?;
    }
    Ok(types)
}

fn add_types(
    file: &File,
    outer: &str,
    inside: (&[Message], &[Enum]),
    types: &mut BTreeMap<String, Found>,
) -> Result<(), Problem> {
    let (messages, enums) = inside;
    let mut add = |name: &str, line: u32, is_message: bool| {
        let path = file.path.clone();
        let whole = within(outer, name);
        let kind = ProblemKind::Twice(whole.clone());
        let found = Found { path, is_message };
        match types.insert(whole, found) {
            Some(_) => Err(Problem {
                path: file.path.clone(),
                line,
                kind,
            }),
            None => Ok(()),
        }
    };
    for message in messages {
        add(&message.name, message.line, true)?;
    }
    for found in enums {
        add(&found.name, found.line, false)?;
    }
    for message in messages {
        let outer = within(outer, &message.name);
        add_types(file, &outer, (&message.messages, &message.enums), types)?;
    }
    Ok(())
}

/// The file with the whole names of its types.
fn resolved(mut file: File, types: &BTreeMap<String, Found>) -> Result<File, Problem> {
    let resolving = Resolving {
        path: file.path.clone(),
        types,
    };
    let package = file.package.clone();
    resolving.extensions(&mut file.extensions, &package);
    for message in &mut file.messages {
        let outer = within(&package, &message.name);
        resolving.message(message, &outer)?;
    }
    for service in &mut file.services {
        let mut names = BTreeSet::new();
        for method in &mut service.methods {
            if !names.insert(method.name.clone()) {
                let kind = ProblemKind::Twice(method.name.clone());
                return Err(resolving.problem(method.line, kind));
            }
            resolving.side(&mut method.request, &package, method.line)?;
            resolving.side(&mut method.answer, &package, method.line)?;
        }
    }
    Ok(file)
}

/// Looks up the names in a file.
struct Resolving<'types> {
    path: String,
    types: &'types BTreeMap<String, Found>,
}

impl Resolving<'_> {
    fn problem(&self, line: u32, kind: ProblemKind) -> Problem {
        Problem {
            path: self.path.clone(),
            line,
            kind,
        }
    }

    fn message(&self, message: &mut Message, outer: &str) -> Result<(), Problem> {
        let mut names = BTreeSet::new();
        let mut numbers = BTreeSet::new();
        for field in &mut message.fields {
            let is_new = names.insert(field.name.clone()) && numbers.insert(field.number);
            if !is_new {
                let name = format!("{} = {}", field.name, field.number);
                return Err(self.problem(field.line, ProblemKind::Twice(name)));
            }
            self.field(field, outer)?;
        }
        self.extensions(&mut message.extensions, outer);
        for inside in &mut message.messages {
            let outer = within(outer, &inside.name);
            self.message(inside, &outer)?;
        }
        Ok(())
    }

    /// Leaves out the extensions of what is not known, which are most often options of other tools.
    fn extensions(&self, extensions: &mut Vec<Extension>, outer: &str) {
        extensions.retain_mut(|extension| {
            let Ok((of, _)) = self.find(&extension.of, outer, extension.field.line) else {
                return false;
            };
            extension.of = of;
            self.field(&mut extension.field, outer).is_ok()
        });
    }

    fn field(&self, field: &mut Field, outer: &str) -> Result<(), Problem> {
        let is_group = matches!(field.kind, Kind::Group(_))
            || field.options.features.is_delimited == Some(true)
                && !matches!(field.kind, Kind::Plain(_));
        let Some(written) = type_of(&field.kind) else {
            return Ok(());
        };
        let (name, found) = self.find(written, outer, field.line)?;
        field.kind = match (found.is_message, is_group) {
            (true, false) => Kind::Message(name),
            (true, true) => Kind::Group(name),
            (false, _) => Kind::Enum(name),
        };
        Ok(())
    }

    fn side(&self, side: &mut Side, outer: &str, line: u32) -> Result<(), Problem> {
        let (name, found) = self.find(&side.message, outer, line)?;
        if !found.is_message {
            return Err(self.problem(line, ProblemKind::NotAMessage(name)));
        }
        side.message = name;
        Ok(())
    }

    /// The type that a name means at a place: the one in the innermost message or package that has
    /// it. A name that starts with a dot is whole.
    fn find(&self, written: &str, outer: &str, line: u32) -> Result<(String, &Found), Problem> {
        let mut scope = if written.starts_with('.') { "" } else { outer };
        let name = written.trim_start_matches('.');
        loop {
            let whole = within(scope, name);
            if let Some(found) = self.types.get(&whole) {
                return Ok((whole, found));
            }
            if scope.is_empty() {
                return Err(self.problem(line, ProblemKind::NoType(written.to_owned())));
            }
            scope = scope.rsplit_once('.').map_or("", |(outer, _)| outer);
        }
    }
}

/// How a field is there or not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Form {
    /// Without a sign whether it is there.
    One,
    Optional,
    Required,
    Repeated {
        is_packed: bool,
    },
}

/// How a field of a file is there or not.
pub(crate) fn form(file: &File, field: &Field) -> Form {
    let features = field.options.features.or(file.features);
    let is_message = matches!(field.kind, Kind::Message(_) | Kind::Group(_));
    let is_proto2 = file.syntax == Syntax::Proto2;
    match field.label {
        Label::Repeated => {
            let can_be_packed = match &field.kind {
                Kind::Plain(plain) => plain.can_be_packed(),
                Kind::Enum(_) => true,
                Kind::Written(_) | Kind::Message(_) | Kind::Group(_) => false,
            };
            Form::Repeated {
                is_packed: can_be_packed && features.is_packed.unwrap_or(!is_proto2),
            }
        }
        Label::Required => Form::Required,
        Label::Optional => Form::Optional,
        Label::None => match (file.syntax, features.presence) {
            (Syntax::Edition(_), Some(Presence::Required)) => Form::Required,
            _ if is_message => Form::Optional,
            (Syntax::Edition(_), None | Some(Presence::Explicit)) => Form::Optional,
            (Syntax::Proto2 | Syntax::Proto3 | Syntax::Edition(_), _) => Form::One,
        },
    }
}
