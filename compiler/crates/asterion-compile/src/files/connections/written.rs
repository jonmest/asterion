//! Writes the file that connects the two sides of an API (PRG-20). `asterion fmt` lays it out.

use std::fmt::{self, Display, Formatter};

use crate::files::connections::MADE;
use crate::files::connections::declared::{Answer, Declared, Operation};

/// What the code of `at` calls the service, so that no parameter of an operation can have this name.
const SERVICE: &str = "service";

/// The text of the file for the effect of the module `module`.
pub(crate) fn file(module: &str, declared: &Declared) -> String {
    let last = module.rsplit('/').next().unwrap_or(module);
    let effect = &declared.effect;
    let mut operations = declared.operations.iter();
    let has_feed = operations.any(|operation| operation.answer == Answer::Feed);
    let (waits, names, does) = if has_feed {
        (
            "import std/async (Async)\n",
            "Http, HttpStream, Request, Response",
            format!("{effect}, Http, HttpStream, Async"),
        )
    } else {
        ("", "Http, Request, Response", effect.clone())
    };
    let sent = declared
        .operations
        .iter()
        .map(|operation| Sent { effect, operation });
    let taken = declared
        .operations
        .iter()
        .map(|operation| Taken { effect, operation });
    format!(
        "{MADE}{last}.ast`. Change that file, and not this one.\n\n\
         {waits}import std/net/http ({names})\nimport std/net/remote\n\nimport {module} ({effect})\n\n\
         /// `{effect}`, answered by the service at `address`, which has 30 seconds for each call.\n\
         pub(pkg) fn at[T, E](address: String, body: fn() -> T does ({effect}, E)) -> T does Http, E {{\n\
         let {SERVICE} = remote.service({last}.api, address)\nhandle body() {{\n{}\n}}\n}}\n\n\
         /// The answer to a request that calls `{effect}`.\n\
         pub(pkg) fn answer(request: Request) -> Response does {does} {{\n\
         with call = remote.answer({last}.api, request)\nmatch call.operation() {{\n{}\n\
         _ => call.unknown()\n}}\n}}\n",
        lines(sent),
        lines(taken),
    )
}

fn lines(all: impl Iterator<Item = impl Display>) -> String {
    let lines: Vec<_> = all.map(|line| line.to_string()).collect();
    lines.join("\n")
}

/// The clause that sends a call.
struct Sent<'file> {
    effect: &'file str,
    operation: &'file Operation,
}

impl Display for Sent<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Operation {
            name,
            parameters,
            answer,
            ..
        } = self.operation;
        let own = |parameter: &str| {
            let is_taken = parameter == SERVICE;
            format!("{parameter}{}", if is_taken { "_" } else { "" })
        };
        let named: Vec<_> = parameters.iter().map(|parameter| own(parameter)).collect();
        let named = named.join(", ");
        write!(
            f,
            "{}.{name}({named}) => resume({SERVICE}.call(\"{name}\")",
            self.effect
        )?;
        for parameter in parameters {
            write!(f, ".argument(\"{parameter}\", {})", own(parameter))?;
        }
        f.write_str(match answer {
            Answer::Value => ".send())",
            Answer::Result => ".send_result())",
            Answer::Feed => ".send_feed())",
        })
    }
}

/// The arm that answers a call.
struct Taken<'file> {
    effect: &'file str,
    operation: &'file Operation,
}

impl Display for Taken<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        let Operation {
            name,
            parameters,
            answer,
            ..
        } = self.operation;
        let reply = match answer {
            Answer::Value => "reply",
            Answer::Result => "reply_result",
            Answer::Feed => "reply_feed",
        };
        let arguments = parameters.iter();
        let arguments = arguments.map(|name| format!("call.argument(\"{name}\")?"));
        let arguments: Vec<_> = arguments.collect();
        write!(
            f,
            "\"{name}\" => call.{reply}({}.{name}({}))",
            self.effect,
            arguments.join(", ")
        )
    }
}
