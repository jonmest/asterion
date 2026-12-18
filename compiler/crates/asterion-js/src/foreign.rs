//! Functions of foreign code, and how values cross to them and back (FFI-23).

use asterion_core::{FieldShape, Foreign, FunctionShape, Shape, VariantShape, Variants};

use crate::code::statements::Shared;
use crate::effects::calls::HANDLERS;
use crate::values;

/// Imports a function of foreign code. The function around it keeps the handlers of the program and
/// the result to itself, because the foreign function has neither. The functions that foreign code
/// gets use the handlers of the call (FFI-27). The runtime checks what foreign
/// code returns, and changes what it gets, with shapes that are made at the first call. A function
/// that waits is a generator, which waits for the promise that foreign code returns (FFI-12).
pub(crate) fn import(function: &Foreign, shared: &Shared, folder: &str) -> String {
    let name = shared.functions.get(&function.id);
    let name = name.map_or("", String::as_str);
    let imported = &function.name;
    let file = values::string(&format!("{folder}{}", function.file));
    let shapes = Shapes {
        defined: &function.defined,
    };
    let defined = function.defined.iter().map(|shape| shapes.text(shape));
    let passed = function.parameters.iter().map(|shape| shapes.passed(shape));
    let border = format!(
        "$.foreign.border({}, [{}], [{}], {})",
        values::string(imported),
        defined.collect::<Vec<_>>().join(", "),
        passed.collect::<Vec<_>>().join(", "),
        shapes.text(&function.result),
    );
    let names = (0..function.parameters.len()).map(|position| format!("_{position}"));
    let values = names.collect::<Vec<_>>().join(", ");
    let parameters = if values.is_empty() {
        HANDLERS.to_owned()
    } else {
        format!("{values}, {HANDLERS}")
    };
    let call = format!("({name}$border ??= {border}, {name}$js, [{values}], {HANDLERS})");
    let import = format!("import {{ {imported} as {name}$js }} from {file};\nlet {name}$border;\n");
    if function.waits {
        format!(
            "{import}function* {name}({parameters}) {{ return yield* $.foreign.wait{call}; }}\n"
        )
    } else {
        format!("{import}function {name}({parameters}) {{ return $.foreign.call{call}; }}\n")
    }
}

/// Marks a foreign function that waits as a generator, after the runtime (FFI-12). Nothing for
/// another one.
pub(crate) fn mark(function: &Foreign, shared: &Shared) -> String {
    let name = shared.functions.get(&function.id);
    match name {
        Some(name) if function.waits => format!("$.waiting({name});\n"),
        Some(_) | None => String::new(),
    }
}

/// Shapes as JavaScript.
struct Shapes<'foreign> {
    /// The types that contain themselves.
    defined: &'foreign [Shape],
}

impl Shapes<'_> {
    /// The shape of a value that the program passes to foreign code. A part that stays as it is
    /// becomes `any`, so that the runtime does not copy it.
    fn passed(&self, shape: &Shape) -> String {
        if !self.changes(shape, &mut Vec::new()) {
            return "$.foreign.any".to_owned();
        }
        match shape {
            Shape::Array(element) => format!("$.foreign.array({})", self.passed(element)),
            Shape::Tuple(parts) => format!("$.foreign.tuple([{}])", self.all_passed(parts)),
            Shape::Record(fields) => format!("$.foreign.record([{}])", self.passed_fields(fields)),
            Shape::Option(inside) => format!("$.foreign.option({})", self.passed(inside)),
            Shape::Variants(variants) => {
                let Variants { name, variants } = &**variants;
                let variants = variants.iter().map(|VariantShape { name, fields }| {
                    format!(
                        "[{}, [{}]]",
                        values::string(name),
                        self.passed_fields(fields)
                    )
                });
                let variants = variants.collect::<Vec<_>>().join(", ");
                format!("$.foreign.variants({}, [{variants}])", values::string(name))
            }
            // What foreign code calls it with is checked, so this needs all of it.
            Shape::Function(_)
            | Shape::Defined(_)
            | Shape::Unit
            | Shape::Bool
            | Shape::Integer(_)
            | Shape::Float(_)
            | Shape::Char
            | Shape::String
            | Shape::Unchecked => self.text(shape),
        }
    }

    fn all_passed(&self, shapes: &[Shape]) -> String {
        let shapes = shapes.iter().map(|shape| self.passed(shape));
        shapes.collect::<Vec<_>>().join(", ")
    }

    fn passed_fields(&self, fields: &[FieldShape]) -> String {
        let fields = fields.iter().map(|FieldShape { name, shape }| {
            format!("[{}, {}]", values::string(name), self.passed(shape))
        });
        fields.collect::<Vec<_>>().join(", ")
    }

    /// Whether a value of this shape looks different in foreign code: it contains an `Option` or a
    /// function.
    fn changes(&self, shape: &Shape, seen: &mut Vec<usize>) -> bool {
        match shape {
            Shape::Option(_) | Shape::Function(_) => true,
            Shape::Array(element) => self.changes(element, seen),
            Shape::Tuple(parts) => parts.iter().any(|part| self.changes(part, seen)),
            Shape::Record(fields) => fields.iter().any(|field| self.changes(&field.shape, seen)),
            Shape::Variants(variants) => {
                let mut fields = variants.variants.iter().flat_map(|variant| &variant.fields);
                fields.any(|field| self.changes(&field.shape, seen))
            }
            Shape::Defined(place) => {
                if seen.contains(place) {
                    return false;
                }
                seen.push(*place);
                let defined = self.defined.get(*place);
                defined.is_some_and(|shape| self.changes(shape, seen))
            }
            Shape::Unit
            | Shape::Bool
            | Shape::Integer(_)
            | Shape::Float(_)
            | Shape::Char
            | Shape::String
            | Shape::Unchecked => false,
        }
    }

    /// The whole shape, as the runtime builds it.
    fn text(&self, shape: &Shape) -> String {
        match shape {
            Shape::Unit => "$.foreign.unit".to_owned(),
            Shape::Bool => "$.foreign.bool".to_owned(),
            Shape::Integer(ty) => format!("$.foreign.{}", ty.name()),
            Shape::Float(ty) => format!("$.foreign.{}", ty.name()),
            Shape::Char => "$.foreign.char".to_owned(),
            Shape::String => "$.foreign.string".to_owned(),
            Shape::Array(element) => format!("$.foreign.array({})", self.text(element)),
            Shape::Tuple(parts) => format!("$.foreign.tuple([{}])", self.all(parts)),
            Shape::Record(fields) => format!("$.foreign.record([{}])", self.fields(fields)),
            Shape::Option(inside) => format!("$.foreign.option({})", self.text(inside)),
            Shape::Variants(variants) => {
                let Variants { name, variants } = &**variants;
                let variants = variants.iter().map(|VariantShape { name, fields }| {
                    format!("[{}, [{}]]", values::string(name), self.fields(fields))
                });
                let variants = variants.collect::<Vec<_>>().join(", ");
                format!("$.foreign.variants({}, [{variants}])", values::string(name))
            }
            Shape::Function(function) => {
                let FunctionShape { parameters, result } = &**function;
                let (parameters, result) = (self.all(parameters), self.text(result));
                format!("$.foreign.function([{parameters}], {result})")
            }
            Shape::Defined(place) => format!("$.foreign.defined({place})"),
            Shape::Unchecked => "$.foreign.any".to_owned(),
        }
    }

    fn all(&self, shapes: &[Shape]) -> String {
        let shapes = shapes.iter().map(|shape| self.text(shape));
        shapes.collect::<Vec<_>>().join(", ")
    }

    fn fields(&self, fields: &[FieldShape]) -> String {
        let fields = fields.iter().map(|FieldShape { name, shape }| {
            format!("[{}, {}]", values::string(name), self.text(shape))
        });
        fields.collect::<Vec<_>>().join(", ")
    }
}
