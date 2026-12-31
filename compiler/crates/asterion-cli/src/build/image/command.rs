//! Builds a program for each machine, and writes its image.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::slice;

use asterion_codegen_native::Machine;
use asterion_compile::PackageTarget;
use toml::Table;

use crate::build::app::{self, App};
use crate::build::dist;
use crate::build::image::commit::{self, Commit};
use crate::build::image::content::{self, Certificates, FOLDER, Files};
use crate::build::image::layout::{self, Digest, Image, Layer, Written};
use crate::build::image::name::Name;
use crate::build::image::settings::{self, Settings, Variable};
use crate::build::image::tar::{self, Item, Kind};
use crate::build::native::{self, Prepared};
use crate::build::record::{self, Build, File, Made};
use crate::build::{self, Aim};
use crate::disk::{self, Use};
use crate::packages::manifest;
use crate::packages::search::targets::{self, Purpose};
use crate::program::Session;
use crate::text;

/// The user and the group that the program runs as: not root, and by number, so that the image
/// needs no list of users and Kubernetes can see that it is not root.
const USER: &str = "65532:65532";

/// The folder in the image with the files of the page of an app.
const PAGE: &str = "page";

/// The program that an image is made of.
struct Subject<'build> {
    /// Its package, or its single file.
    program: &'build Path,
    /// The app that it is the service of.
    app: Option<&'build App>,
    /// The folder that the image is written into.
    dist: PathBuf,
    settings: Settings,
    /// The files of the page of the app.
    page: Files,
}

/// Writes the image of the program at `path` into its `dist`, for `machine` or for every machine
/// whose runtime library is installed.
pub(crate) fn build(
    path: &Path,
    machine: Option<Machine>,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    if let Err(problem) = targets::chosen(path, Some(PackageTarget::Native), Purpose::Program) {
        writeln!(err, "{problem}")?;
        return Ok(ExitCode::FAILURE);
    }
    let subject = Subject {
        program: path,
        app: None,
        dist: native::folder_of(path).join("dist"),
        settings: settings(path),
        page: Files::default(),
    };
    write(&subject, machine, library, err)
}

/// Writes the image of an app into the `dist` of its workspace: its service with the files of its
/// page.
pub(crate) fn build_app(
    app: &App,
    machine: Option<Machine>,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    if let Err(error) = app.check() {
        writeln!(err, "{error}")?;
        return Ok(ExitCode::FAILURE);
    }
    let mut settings = settings(&app.service);
    let variables = &mut settings.environment;
    if variables.iter().any(|variable| variable.name == app.files) {
        writeln!(
            err,
            "error: the image of an app sets `{0}` to the folder of the page: remove `{0}` from \
             `environment` of `[image]` in {1}",
            app.files,
            app.service.join(manifest::FILE).display()
        )?;
        return Ok(ExitCode::FAILURE);
    }
    variables.push(Variable {
        name: app.files.clone(),
        value: Some(format!("/{PAGE}")),
    });
    // The service needs its address in any case. Without one here, whoever starts the image sets it.
    if !variables
        .iter()
        .any(|variable| variable.name == app.address)
    {
        variables.push(Variable {
            name: app.address.clone(),
            value: None,
        });
    }
    if build::run(&app.page, library, Aim::Finished, err)? != ExitCode::SUCCESS {
        return Ok(ExitCode::FAILURE);
    }
    let app::Page {
        files,
        from,
        hidden,
    } = app::page(app)?;
    let items = files.into_iter().map(|file| Item {
        path: format!("{PAGE}/{}", file.name),
        kind: Kind::File(file.content),
    });
    let page = Files {
        items: items.collect(),
        from,
        hidden,
    };
    let subject = Subject {
        program: &app.service,
        app: Some(app),
        dist: app.root.join("dist"),
        settings,
        page,
    };
    write(&subject, machine, library, err)
}

/// What the package in the folder `path` says about its image. A mistake in the file is shown when
/// the package is compiled.
fn settings(path: &Path) -> Settings {
    let text = disk::read(&path.join(manifest::FILE)).unwrap_or_default();
    let table = String::from_utf8_lossy(&text).parse::<Table>();
    settings::parse(&table.unwrap_or_default()).unwrap_or_default()
}

/// Compiles the program and writes its image.
fn write(
    subject: &Subject<'_>,
    machine: Option<Machine>,
    library: &Session,
    err: &mut impl Write,
) -> io::Result<ExitCode> {
    let Some(prepared) = native::prepared(subject.program, library, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(name) = name(subject, &prepared, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(shared) = shared(subject, &prepared, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(made) = executables(&prepared, machine, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let Some(locked) = dist::locked(subject.program, err)? else {
        return Ok(ExitCode::FAILURE);
    };
    let commit = commit(subject, &shared.from, err)?;
    let start = start(subject, &prepared, commit.as_deref());
    let read = [
        File {
            name: "image".to_owned(),
            content: format!("{name}\n{start}").into_bytes(),
        },
        File {
            name: "shared layer".to_owned(),
            content: shared.tar.clone(),
        },
    ];
    let written = layout::written(Image {
        name: &name,
        start: &start,
        shared: shared.tar,
        executables: made.layers,
    });
    let described = described(subject, &name, commit.as_deref(), &written);
    let file = Made::new(File {
        name: format!("{}.tar", prepared.name),
        content: written.tar,
    });
    let build = Build {
        compiled: &prepared.compiled,
        target: &made.target,
        library: &made.library,
        locked: &locked,
        foreign: &[],
        read: &read,
        image: Some(&described),
        made: slice::from_ref(&file),
    };
    dist::write(&subject.dist, &build, Use::Reading)?;
    let file = subject.dist.join(&file.file.name);
    writeln!(err, "wrote {}", file.display())?;
    say_what(
        &name,
        &written.machines,
        shared.certificates.as_deref(),
        err,
    )?;
    say_how(subject, &name, &file, err)?;
    Ok(ExitCode::SUCCESS)
}

/// The name of the image: that of `[image]` or of the package, with the version of the package.
fn name(
    subject: &Subject<'_>,
    prepared: &Prepared,
    err: &mut impl Write,
) -> io::Result<Option<Name>> {
    let repository = subject.settings.name.as_ref().unwrap_or(&prepared.name);
    let version = prepared.compiled.version.as_ref();
    let tag = version.map_or_else(|| "latest".to_owned(), ToString::to_string);
    let name = Name::new(repository, tag);
    if name.is_none() {
        writeln!(
            err,
            "error: `{repository}` cannot be the name of an image, which has small letters, \
             digits, and single `.`, `_`, and `-` between them, at most 255 characters, and no \
             version: write another one as `name` under `[image]` in `{}`",
            manifest::FILE
        )?;
    }
    Ok(name)
}

/// The layer that is the same for all machines.
struct Shared {
    tar: Vec<u8>,
    /// Where the files of the packages in it are.
    from: Vec<PathBuf>,
    /// Where its root certificates are from, if the program needs them.
    certificates: Option<PathBuf>,
}

/// The layer with the root certificates, the files of the package, and those of the page. `None`
/// after the problem was shown.
fn shared(
    subject: &Subject<'_>,
    prepared: &Prepared,
    err: &mut impl Write,
) -> io::Result<Option<Shared>> {
    let folder = Item {
        path: FOLDER.to_owned(),
        kind: Kind::Folder,
    };
    let mut items = vec![folder];
    items.extend(subject.page.items.iter().cloned());
    let mut from = subject.page.from.clone();
    let mut hidden = subject.page.hidden.clone();
    let named = content::files(subject.program, &subject.settings.files);
    let read = named.and_then(|files| {
        items.extend(files.items);
        from.extend(files.from);
        hidden.extend(files.hidden);
        let needed = prepared.has_tls().then(content::certificates);
        needed.transpose()
    });
    let certificates = match read {
        Ok(certificates) => {
            text::say_left_out(&hidden, err)?;
            certificates
        }
        Err(error) => {
            writeln!(err, "error: {error}")?;
            return Ok(None);
        }
    };
    let certificates = certificates.map(|Certificates { from, item }| {
        items.push(item);
        from
    });
    Ok(Some(Shared {
        tar: tar::written(items),
        from,
        certificates,
    }))
}

/// The commit that the image is of. If something else than the last one is in it, it says so, and
/// the image names none. `taken` are the files besides the code.
fn commit(
    subject: &Subject<'_>,
    taken: &[PathBuf],
    err: &mut impl Write,
) -> io::Result<Option<String>> {
    let mut programs = vec![subject.program];
    programs.extend(subject.app.map(|app| &*app.page));
    match commit::of(native::folder_of(subject.program), &programs, taken) {
        Commit::Id(id) => Ok(Some(id)),
        Commit::None => Ok(None),
        Commit::Other(why) => {
            writeln!(err, "{why}")?;
            Ok(None)
        }
    }
}

/// How the image is started, as JSON.
fn start(subject: &Subject<'_>, prepared: &Prepared, commit: Option<&str>) -> String {
    let Settings {
        ports, environment, ..
    } = &subject.settings;
    let ports: Vec<_> = ports
        .iter()
        .map(|port| format!("\"{port}/tcp\":{{}}"))
        .collect();
    let set = environment.iter().filter_map(|variable| {
        let value = variable.value.as_ref()?;
        Some(format!("{}={value}", variable.name))
    });
    let set: Vec<_> = set.collect();
    let version = prepared.compiled.version.as_ref().map(ToString::to_string);
    let asked = asked(&subject.settings).join(",");
    let labels = [
        (
            "asterion.environment",
            Some(asked).filter(|asked| !asked.is_empty()),
        ),
        (
            "org.opencontainers.image.revision",
            commit.map(str::to_owned),
        ),
        (
            "org.opencontainers.image.title",
            Some(prepared.name.clone()),
        ),
        ("org.opencontainers.image.version", version),
    ];
    let labels = labels.into_iter().filter_map(|(key, value)| {
        let value = value?;
        Some(format!("{}:{}", record::text(key), record::text(&value)))
    });
    let labels: Vec<_> = labels.collect();
    format!(
        "{{\"User\":\"{USER}\",\"ExposedPorts\":{{{}}},\"Env\":{},\"Entrypoint\":{},\
         \"WorkingDir\":\"/{FOLDER}\",\"Labels\":{{{}}},\"StopSignal\":\"SIGTERM\"}}",
        ports.join(","),
        record::list(&set),
        record::list(&[format!("/bin/{}", prepared.name)]),
        labels.join(",")
    )
}

/// The variables that whoever starts the image sets.
fn asked(settings: &Settings) -> Vec<String> {
    let variables = settings.environment.iter();
    let asked = variables.filter(|variable| variable.value.is_none());
    asked.map(|variable| variable.name.clone()).collect()
}

/// The program for each machine.
struct Programs {
    layers: Vec<Layer>,
    /// The hash of the library with the start program for each of the machines.
    library: String,
    /// The names of the machines.
    target: String,
}

/// The layers with the executables for `asked`, or for each machine whose runtime library is
/// installed. `None` after the problems were shown.
fn executables(
    prepared: &Prepared,
    asked: Option<Machine>,
    err: &mut impl Write,
) -> io::Result<Option<Programs>> {
    let machines = asked.map_or_else(|| prepared.machines(), |machine| vec![machine]);
    let (mut layers, mut starts) = (Vec::new(), Vec::new());
    for machine in &machines {
        let Some(executable) = prepared.executable(*machine, err)? else {
            return Ok(None);
        };
        starts.push(executable.start().to_vec());
        let item = Item {
            path: format!("bin/{}", prepared.name),
            kind: Kind::Executable(executable.bytes),
        };
        layers.push(Layer {
            machine: *machine,
            tar: tar::written(vec![item]),
        });
    }
    let starts: Vec<_> = starts.iter().map(Vec::as_slice).collect();
    let names: Vec<_> = machines.iter().map(|machine| machine.name()).collect();
    Ok(Some(Programs {
        layers,
        library: record::Library::new().with(&starts),
        target: names.join(", "),
    }))
}

/// What `build.json` says about the image (PKG-19).
fn described(
    subject: &Subject<'_>,
    name: &Name,
    commit: Option<&str>,
    written: &Written,
) -> String {
    let platforms = written.machines.iter().map(|one| {
        let (platform, digest) = (record::text(&one.platform), record::text(&one.digest));
        format!("{platform}: {digest}")
    });
    let platforms: Vec<_> = platforms.collect();
    format!(
        "{{\n    \"name\": {},\n    \"digest\": {},\n    \"platforms\": {{ {} }},\n    \
         \"commit\": {},\n    \"environment\": {}\n  }}",
        record::text(&name.to_string()),
        record::text(&written.digest),
        platforms.join(", "),
        record::optional(commit),
        record::list(&asked(&subject.settings))
    )
}

/// Says which image it is, and where its root certificates are from.
fn say_what(
    name: &Name,
    machines: &[Digest],
    certificates: Option<&Path>,
    err: &mut impl Write,
) -> io::Result<()> {
    let platforms: Vec<_> = machines.iter().map(|one| &*one.platform).collect();
    writeln!(
        err,
        "it is the image {name} for {}",
        platforms.join(" and ")
    )?;
    if let Some(from) = certificates {
        let from = from.display();
        writeln!(err, "its root certificates are those in {from}")?;
    }
    Ok(())
}

/// Says how to load and start the image.
fn say_how(
    subject: &Subject<'_>,
    name: &Name,
    file: &Path,
    err: &mut impl Write,
) -> io::Result<()> {
    let file = text::shell_word(&file.to_string_lossy());
    writeln!(err, "load it with: docker load --input {file}")?;
    let ports = subject.settings.ports.iter();
    let mut options: Vec<_> = ports
        .map(|port| format!("--publish {port}:{port} "))
        .collect();
    let asked = asked(&subject.settings).into_iter();
    options.extend(asked.map(|name| format!("--env {name}=... ")));
    writeln!(
        err,
        "start it with: docker run --read-only --cap-drop ALL {}{name}",
        options.concat()
    )
}
