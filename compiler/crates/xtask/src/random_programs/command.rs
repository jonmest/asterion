//! `cargo xtask random-programs`.

use std::path::{self, Path, PathBuf};
use std::process::Command;

use super::{chains, floats, flows, keys, places, program, requests, results, shared};
use crate::Result;
use crate::files::{self, Repository};

struct Options {
    seed: u64,
    count: usize,
    out: PathBuf,
    kind: Kind,
    /// Whether each program runs in a request.
    in_request: bool,
}

/// What the programs are about.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Values,
    /// The order in which things happen.
    Flows,
    /// Variables that closures and clauses share.
    Shared,
    /// Steps that change something inside of a variable.
    Places,
    /// Numbers with a point.
    Floats,
    /// What functions give back.
    Results,
    /// Loops that hand their elements on in arrays.
    Chains,
    /// Values that are sorted, and keys of maps.
    Keys,
}

impl Options {
    fn parse(arguments: &[String]) -> Result<Self> {
        let mut seed = None;
        let mut count = None;
        let mut out = None;
        let mut kind = Kind::Values;
        let mut in_request = false;
        let mut parts = arguments.iter();
        while let Some(flag) = parts.next() {
            if flag == "--in-request" {
                in_request = true;
                continue;
            }
            let value = parts
                .next()
                .ok_or_else(|| format!("{flag} needs a value"))?;
            match flag.as_str() {
                "--seed" => {
                    let parsed = value
                        .parse::<u64>()
                        .map_err(|_| format!("--seed needs a number, not `{value}`"))?;
                    seed = Some(parsed);
                }
                "--count" => {
                    let parsed = value
                        .parse::<usize>()
                        .map_err(|_| format!("--count needs a number, not `{value}`"))?;
                    count = Some(parsed);
                }
                "--out" => out = Some(PathBuf::from(value)),
                "--kind" => {
                    kind = match value.as_str() {
                        "values" => Kind::Values,
                        "flows" => Kind::Flows,
                        "shared" => Kind::Shared,
                        "chains" => Kind::Chains,
                        "places" => Kind::Places,
                        "floats" => Kind::Floats,
                        "results" => Kind::Results,
                        "keys" => Kind::Keys,
                        _ => {
                            let kinds = "`values`, `flows`, `shared`, `places`, `floats`, `chains`, `results`, or `keys`";
                            return Err(format!("--kind is {kinds}").into());
                        }
                    };
                }
                _ => return Err(format!("unknown argument `{flag}`").into()),
            }
        }
        Ok(Self {
            seed: seed.ok_or("random-programs needs --seed <n>")?,
            count: count.ok_or("random-programs needs --count <k>")?,
            out: out.ok_or("random-programs needs --out <folder>")?,
            kind,
            in_request,
        })
    }
}

/// Writes the programs that `arguments` ask for.
pub(crate) fn run(repository: &Repository, arguments: &[String]) -> Result<()> {
    let options = Options::parse(arguments)?;
    let out = path::absolute(&options.out)
        .map_err(|error| format!("{}: {error}", options.out.display()))?;
    for position in 0..options.count {
        write_package(&out, &options, position)?;
    }
    format_programs(repository, &out)?;
    Ok(())
}

fn write_package(out: &Path, options: &Options, position: usize) -> Result<()> {
    let number = u64::try_from(position).unwrap_or(0);
    let name = format!("p{position:03}");
    let seed = options.seed.wrapping_add(number);
    let manifest = format!("[package]\nname = \"{name}\"\n");
    let package = out.join(&name);
    let program = match options.kind {
        Kind::Values => program::generate(seed),
        Kind::Flows => flows::generate(seed),
        Kind::Shared => shared::generate(seed),
        Kind::Places => places::generate(seed),
        Kind::Floats => floats::generate(seed),
        Kind::Results => results::generate(seed),
        Kind::Chains => chains::generate(seed),
        Kind::Keys => keys::generate(seed),
    };
    let program = if options.in_request {
        requests::in_request(&program, seed)
    } else {
        program
    };
    files::write_file(&package.join("asterion.toml"), &manifest)?;
    files::write_file(&package.join("src/main.ast"), &program)?;
    if options.kind == Kind::Flows {
        files::write_file(&package.join("src/names.ast"), flows::NAMES)?;
    }
    Ok(())
}

fn format_programs(repository: &Repository, out: &Path) -> Result<()> {
    let compiler = repository.path("compiler");
    let output = Command::new(env!("CARGO"))
        .args([
            "run",
            "--quiet",
            "--locked",
            "--package",
            "asterion-cli",
            "--",
            "fmt",
        ])
        .arg(out)
        .current_dir(&compiler)
        .output()
        .map_err(|error| format!("cannot run the formatter: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(format!("the formatter failed:\n{message}").into());
    }
    Ok(())
}
