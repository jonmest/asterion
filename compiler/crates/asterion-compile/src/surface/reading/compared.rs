//! Whether one side of an API reads what the other side writes, when the two were built from
//! different states of it (PRG-26).

use crate::surface::reading::forms::{self, Form};
use crate::surface::wire::{Api, Call, Field, Payload, Shape, Sum, Ty, Variant};
use crate::surface::{describe, numbers};

/// The two programs, each with the state of the API that it was built with, and how messages
/// name them.
#[derive(Clone, Copy)]
pub(crate) struct Meeting<'api> {
    pub(crate) caller: &'api Api,
    pub(crate) service: &'api Api,
    /// Such as "an older caller".
    pub(crate) caller_name: &'static str,
    /// Such as "the service".
    pub(crate) service_name: &'static str,
}

/// What a caller gets when the service cannot read its call (PRG-21).
const REFUSED: &str = "`Refused`";

/// What a caller gets when it cannot read the answer (PRG-20).
const UNREADABLE: &str = "`Unreadable`";

/// What the caller of `meeting` cannot use, each with why.
pub(crate) fn problems(meeting: Meeting<'_>) -> Vec<String> {
    let Meeting {
        caller,
        service,
        caller_name,
        service_name,
    } = meeting;
    let mut found = Vec::new();
    if let (Some(sent_to), Some(answers_at)) = (&caller.place, &service.place)
        && sent_to.path != answers_at.path
    {
        found.push(format!(
            "{caller_name} sends its calls to `{}`, and {service_name} answers at `{}`: `Refused`",
            sent_to.path, answers_at.path
        ));
    }
    for (operation, call) in &caller.calls {
        let Some(served) = service.calls.get(operation) else {
            found.push(format!(
                "{caller_name} can call `{operation}`, which {service_name} does not have: \
                 `Refused`"
            ));
            continue;
        };
        // The service reads the arguments.
        let mut arguments = Reading::new(service, caller, [service_name, caller_name], REFUSED);
        let owner = Owner::Call(operation);
        // The type of the calls takes no notice of others (PRG-20).
        let parameters = Known {
            fields: &served.parameters,
            ignores_unknown: true,
        };
        arguments.fields(&owner, parameters, &call.parameters);
        found.extend(arguments.found);
        found.extend(answer_problems(meeting, operation, call, served));
    }
    let mut unique = Vec::new();
    for problem in found {
        if !unique.contains(&problem) {
            unique.push(problem);
        }
    }
    unique
}

/// What the caller cannot read of the answer to an operation.
fn answer_problems(
    meeting: Meeting<'_>,
    operation: &str,
    call: &Call,
    served: &Call,
) -> Vec<String> {
    let Meeting {
        caller,
        service,
        caller_name,
        service_name,
    } = meeting;
    let mut answer = Reading::new(caller, service, [caller_name, service_name], UNREADABLE);
    if call.answer == served.answer {
        let place = format!("the result of `{operation}`");
        answer.ty(&place, &call.result, &served.result);
    } else {
        answer.found.push(format!(
            "{service_name} answers `{operation}` with {}, and {caller_name} reads {}: \
                 `Unreadable`",
            served.answer.kind(),
            call.answer.kind()
        ));
    }
    match (&call.failure, &served.failure) {
        (_, None) => {}
        (None, Some(failure)) => answer.found.push(format!(
            "{service_name} can fail `{operation}` with `{failure}`, which {caller_name} \
                 cannot read: `Unreadable`"
        )),
        (Some(read), Some(written)) => {
            let place = format!("the failure of `{operation}`");
            answer.ty(&place, read, written);
        }
    }
    answer.found
}

/// Whose fields are compared.
enum Owner<'name> {
    Call(&'name str),
    Type(&'name str),
    Variant(&'name str, &'name str),
}

impl Owner<'_> {
    fn field(&self, name: &str) -> String {
        match self {
            Self::Call(operation) => format!("the parameter `{name}` of `{operation}`"),
            Self::Type(ty) => format!("the field `{name}` of `{ty}`"),
            Self::Variant(ty, variant) => {
                format!("the field `{name}` of the variant `{variant}` of `{ty}`")
            }
        }
    }
}

/// What the reader knows of an object.
#[derive(Clone, Copy)]
struct Known<'api> {
    fields: &'api [Field],
    /// Whether other fields are no mistake (TYP-103).
    ignores_unknown: bool,
}

/// One side reads what the other side writes.
struct Reading<'api> {
    reader: &'api Api,
    writer: &'api Api,
    reader_name: &'static str,
    writer_name: &'static str,
    /// What the caller gets when the reader cannot read a value.
    outcome: &'static str,
    /// The pairs of types that are compared already, or are being compared.
    seen: Vec<(Ty, Ty)>,
    /// How many types are being compared inside each other.
    depth: usize,
    found: Vec<String>,
}

impl<'api> Reading<'api> {
    /// `names` are those of the reader and the writer.
    fn new(
        reader: &'api Api,
        writer: &'api Api,
        names: [&'static str; 2],
        outcome: &'static str,
    ) -> Self {
        let [reader_name, writer_name] = names;
        Self {
            reader,
            writer,
            reader_name,
            writer_name,
            outcome,
            seen: Vec::new(),
            depth: 0,
            found: Vec::new(),
        }
    }

    /// Whether the reader reads `writer` as `reader`. `place` says where the value is.
    fn ty(&mut self, place: &str, reader: &Ty, writer: &Ty) {
        let pair = (reader.clone(), writer.clone());
        if self.seen.contains(&pair) || self.depth > forms::DEPTH {
            return;
        }
        self.seen.push(pair);
        let read = forms::resolve(self.reader, reader);
        let written = forms::resolve(self.writer, writer);
        self.depth += 1;
        let is_read = self.forms(place, read, written, writer);
        self.depth -= 1;
        if !is_read {
            let (reader_name, writer_name) = (self.reader_name, self.writer_name);
            self.found.push(format!(
                "{writer_name} sends {place} as `{writer}`, which {reader_name} reads as \
                 `{reader}`: {}",
                self.outcome
            ));
        }
    }

    /// Compares two types after their aliases. `false` if they do not read the same JSON, which
    /// the caller reports; other problems are reported here.
    fn forms(&mut self, place: &str, read: Form, written: Form, writer: &Ty) -> bool {
        match (read, written) {
            (
                Form::Own {
                    shape: Shape::Checked(checked),
                    name,
                },
                written,
            ) => {
                let read = forms::form_of(self.reader, name, checked.inner);
                self.forms(place, read, written, writer)
            }
            (
                read,
                Form::Own {
                    shape: Shape::Checked(checked),
                    name,
                },
            ) => {
                let written = forms::form_of(self.writer, name, checked.inner);
                self.forms(place, read, written, writer)
            }
            // A notice asks a person to look at them (PRG-26).
            (
                Form::Own {
                    shape: Shape::ByHand(_),
                    ..
                },
                _,
            )
            | (
                _,
                Form::Own {
                    shape: Shape::ByHand(_),
                    ..
                },
            ) => true,
            (read @ Form::Library { .. }, written) => self.library(place, read, written, writer),
            // It takes every name (TYP-80), so every text.
            (Form::Own { shape, .. }, Form::Library { name: other, .. })
                if other == "String" && shape.reads_every_text() =>
            {
                true
            }
            (Form::Own { name, shape }, Form::Own { shape: other, .. }) => {
                self.shapes(&name, shape, other)
            }
            (Form::Param(read), Form::Param(written)) => read == written,
            (Form::Tuple(read), Form::Tuple(written)) => {
                let is_same_length = read.len() == written.len();
                for (index, (read, written)) in read.iter().zip(&written).enumerate() {
                    self.ty(&format!("the part {index} of {place}"), read, written);
                }
                is_same_length
            }
            (Form::Own { .. } | Form::Param(_) | Form::Tuple(_), _) => false,
        }
    }

    /// Whether a type of the standard library reads what is written.
    fn library(&mut self, place: &str, read: Form, written: Form, writer: &Ty) -> bool {
        let Form::Library { name, arguments } = read else {
            return false;
        };
        match (name.as_str(), arguments.as_slice(), written) {
            (
                _,
                _,
                Form::Library {
                    name: other,
                    arguments: others,
                },
            ) if other == name && others.len() == arguments.len() => {
                if name == "Array"
                    && are_bytes(self.writer, &others)
                    && !are_bytes(self.reader, &arguments)
                {
                    return false;
                }
                for (read, written) in arguments.iter().zip(&others) {
                    self.ty(place, read, written);
                }
                true
            }
            (_, _, Form::Library { name: other, .. }) if numbers::is_wider(&name, &other) => true,
            // The JSON of a variant is its name if none holds anything (TYP-26).
            ("String", [], Form::Own { shape, .. }) if shape.is_text() => true,
            // `Option[T]` reads the JSON of `T`, which is never `null`.
            ("Option", [inner], written) if !self.is_nullable(&written) => {
                self.ty(place, inner, writer);
                true
            }
            (_, _, Form::Library { .. } | Form::Own { .. } | Form::Param(_) | Form::Tuple(_)) => {
                false
            }
        }
    }

    fn is_nullable(&self, form: &Form) -> bool {
        match form {
            Form::Library { name, arguments } => {
                let ty = Ty::named(name.clone(), arguments.clone());
                describe::is_nullable(&self.writer.types, &ty, 0)
            }
            Form::Own { .. } | Form::Param(_) | Form::Tuple(_) => false,
        }
    }

    fn shapes(&mut self, name: &str, read: Shape, written: Shape) -> bool {
        match (read, written) {
            (Shape::Record(read), Shape::Record(written)) => {
                let known = Known {
                    fields: &read.fields,
                    ignores_unknown: read.ignores_unknown,
                };
                self.fields(&Owner::Type(name), known, &written.fields);
                true
            }
            // The name of the variant is in another place (TYP-102).
            (Shape::Sum(read), Shape::Sum(written)) if read.tag != written.tag => false,
            (Shape::Sum(read), Shape::Sum(written)) => {
                self.variants(name, &read, &written.variants);
                true
            }
            (
                Shape::Record(_) | Shape::Sum(_) | Shape::Alias(_) | Shape::Checked(_),
                Shape::Record(_) | Shape::Sum(_) | Shape::Alias(_) | Shape::Checked(_),
            )
            | (Shape::ByHand(_), _)
            | (_, Shape::ByHand(_)) => false,
        }
    }

    /// The reader needs each of its fields that may not be missing, and knows each that is sent or takes
    /// no notice of it.
    fn fields(&mut self, owner: &Owner<'_>, read: Known<'_>, written: &[Field]) {
        let (reader_name, writer_name) = (self.reader_name, self.writer_name);
        for field in written {
            let is_known = |other: &Field| other.name == field.name;
            if !read.ignores_unknown && !read.fields.iter().any(is_known) {
                let place = owner.field(&field.name);
                self.found.push(format!(
                    "{writer_name} sends {place}, which {reader_name} does not know, and its type \
                     has no `unknown: Ignored`: {}",
                    self.outcome
                ));
            }
        }
        for field in read.fields {
            let place = owner.field(&field.name);
            match written.iter().find(|other| other.name == field.name) {
                Some(other) => self.ty(&place, &field.ty, &other.ty),
                None if field.may_be_missing => {}
                None => {
                    self.found.push(format!(
                        "{reader_name} needs {place}, which {writer_name} does not send: {}",
                        self.outcome
                    ));
                }
            }
        }
    }

    /// The reader knows each variant that the writer can send, or takes all other names.
    fn variants(&mut self, name: &str, read: &Sum, written: &[Variant]) {
        let (reader_name, writer_name) = (self.reader_name, self.writer_name);
        let takes_others = read
            .variants
            .iter()
            .any(|it| it.payload == Payload::OtherNames);
        for variant in written {
            let is_known = |other: &&Variant| other.name == variant.name;
            let Some(known) = read.variants.iter().find(is_known) else {
                if takes_others {
                    continue;
                }
                if variant.payload == Payload::OtherNames {
                    self.found.push(format!(
                        "{writer_name} can send every name as a variant of `{name}`, and \
                         {reader_name} knows only some: {}",
                        self.outcome
                    ));
                    continue;
                }
                self.found.push(format!(
                    "{writer_name} can send the variant `{}` of `{name}`, which {reader_name} \
                     does not know: {}",
                    variant.name, self.outcome
                ));
                continue;
            };
            let owner = Owner::Variant(name, &variant.name);
            let known = Known {
                fields: known.payload.fields(),
                ignores_unknown: read.ignores_unknown,
            };
            self.fields(&owner, known, variant.payload.fields());
        }
    }
}

impl Payload {
    /// The fields beside the name of the variant.
    fn fields(&self) -> &[Field] {
        match self {
            Self::Labeled(fields) => fields,
            Self::Nothing | Self::OtherNames => &[],
        }
    }
}

/// Whether an array of `elements` is one text in JSON, which only one of bytes is (TYP-26).
fn are_bytes(api: &Api, elements: &[Ty]) -> bool {
    matches!(
        elements,
        [element] if matches!(forms::resolve(api, element), Form::Library { name, .. } if name == "u8")
    )
}
