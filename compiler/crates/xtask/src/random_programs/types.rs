//! The record and sum types of a random program.

use super::features::Features;
use super::numbers::{self, Random};

/// A type that a generated value or parameter can have.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Type {
    I32,
    I64,
    F64,
    Bool,
    String,
    Record(usize),
    Sum(usize),
}

impl Type {
    /// The five built-in value types.
    pub(crate) const SCALARS: [Self; 5] =
        [Self::I32, Self::I64, Self::F64, Self::Bool, Self::String];

    /// Whether this is one of the built-in value types.
    pub(crate) fn is_scalar(self) -> bool {
        !matches!(self, Self::Record(_) | Self::Sum(_))
    }

    /// Whether this is a whole number type.
    pub(crate) fn is_integer(self) -> bool {
        matches!(self, Self::I32 | Self::I64)
    }
}

/// A named field of a record or of a named sum variant.
#[derive(Clone)]
pub(crate) struct Field {
    pub(crate) name: String,
    pub(crate) ty: Type,
}

/// A record type declaration.
pub(crate) struct RecordDecl {
    pub(crate) name: String,
    pub(crate) fields: Vec<Field>,
}

/// What a variant carries.
#[derive(Clone)]
pub(crate) enum VariantShape {
    Empty,
    Unnamed(Vec<Type>),
    Named(Vec<Field>),
}

/// A sum type variant.
pub(crate) struct Variant {
    pub(crate) name: String,
    pub(crate) shape: VariantShape,
}

/// A sum type declaration.
pub(crate) struct SumDecl {
    pub(crate) name: String,
    pub(crate) variants: Vec<Variant>,
}

/// All named types of a random program.
pub(crate) struct Decls {
    pub(crate) records: Vec<RecordDecl>,
    pub(crate) sums: Vec<SumDecl>,
}

impl Decls {
    /// Makes a random set of record and sum types.
    pub(crate) fn generate(rng: &mut Random, features: Features) -> Self {
        let mut decls = Self {
            records: Vec::new(),
            sums: Vec::new(),
        };
        if features.records_and_sums() {
            decls.add_records(rng);
            decls.add_sums(rng);
        }
        decls
    }

    fn add_records(&mut self, rng: &mut Random) {
        let count = usize::try_from(rng.below(5)).unwrap_or(0);
        for position in 0..count {
            let name = numbers::type_name(rng, position, "Rec");
            let field_count = 1 + usize::try_from(rng.below(4)).unwrap_or(0);
            let mut fields = Vec::new();
            for field_position in 0..field_count {
                let ty = record_field_type(rng, &self.records);
                fields.push(Field {
                    name: format!("f{field_position}"),
                    ty,
                });
            }
            self.records.push(RecordDecl { name, fields });
        }
    }

    fn add_sums(&mut self, rng: &mut Random) {
        let count = usize::try_from(rng.below(5)).unwrap_or(0);
        for position in 0..count {
            let name = numbers::type_name(rng, position, "Sum");
            let variant_count = 1 + usize::try_from(rng.below(4)).unwrap_or(0);
            let mut variants = Vec::new();
            for variant_position in 0..variant_count {
                let variant_name = format!("{name}V{variant_position}");
                let shape = random_variant_shape(rng, &self.records, &self.sums);
                variants.push(Variant {
                    name: variant_name,
                    shape,
                });
            }
            self.sums.push(SumDecl { name, variants });
        }
    }

    /// The written name of a type.
    pub(crate) fn type_text(&self, ty: Type) -> String {
        match ty {
            Type::I32 => "i32".to_owned(),
            Type::I64 => "i64".to_owned(),
            Type::F64 => "f64".to_owned(),
            Type::Bool => "Bool".to_owned(),
            Type::String => "String".to_owned(),
            Type::Record(index) => self
                .records
                .get(index)
                .map_or_else(|| "i32".to_owned(), |record| record.name.clone()),
            Type::Sum(index) => self
                .sums
                .get(index)
                .map_or_else(|| "i32".to_owned(), |sum| sum.name.clone()),
        }
    }

    /// Every user type and every scalar type.
    pub(crate) fn all_types(&self) -> Vec<Type> {
        let mut types: Vec<Type> = Type::SCALARS.to_vec();
        for position in 0..self.records.len() {
            types.push(Type::Record(position));
        }
        for position in 0..self.sums.len() {
            types.push(Type::Sum(position));
        }
        types
    }

    /// A random type from all available ones.
    pub(crate) fn random_type(&self, rng: &mut Random) -> Type {
        let types = self.all_types();
        let at = usize::try_from(rng.below(u64::try_from(types.len()).unwrap_or(1))).unwrap_or(0);
        types.get(at).copied().unwrap_or(Type::I32)
    }

    /// The record declarations as Asterion source.
    pub(crate) fn records_source(&self) -> String {
        let mut text = String::new();
        for record in &self.records {
            text.push_str(&record_source(record, self));
        }
        text
    }

    /// The sum declarations as Asterion source.
    pub(crate) fn sums_source(&self) -> String {
        let mut text = String::new();
        for sum in &self.sums {
            text.push_str(&sum_source(sum, self));
        }
        text
    }
}

fn pick_type(rng: &mut Random, types: &[Type]) -> Type {
    let at = usize::try_from(rng.below(u64::try_from(types.len()).unwrap_or(1))).unwrap_or(0);
    types.get(at).copied().unwrap_or(Type::I32)
}

fn record_field_type(rng: &mut Random, records: &[RecordDecl]) -> Type {
    let mut types: Vec<Type> = Type::SCALARS.to_vec();
    for position in 0..records.len() {
        types.push(Type::Record(position));
    }
    pick_type(rng, &types)
}

fn payload_type(rng: &mut Random, records: &[RecordDecl], sums: &[SumDecl]) -> Type {
    let mut types: Vec<Type> = Type::SCALARS.to_vec();
    for position in 0..records.len() {
        types.push(Type::Record(position));
    }
    for position in 0..sums.len() {
        types.push(Type::Sum(position));
    }
    pick_type(rng, &types)
}

fn random_variant_shape(
    rng: &mut Random,
    records: &[RecordDecl],
    sums: &[SumDecl],
) -> VariantShape {
    match rng.below(3) {
        0 => VariantShape::Empty,
        1 => {
            let count = 1 + usize::try_from(rng.below(3)).unwrap_or(0);
            let types = (0..count)
                .map(|_| payload_type(rng, records, sums))
                .collect();
            VariantShape::Unnamed(types)
        }
        _ => {
            let count = 1 + usize::try_from(rng.below(3)).unwrap_or(0);
            let fields = (0..count)
                .map(|position| Field {
                    name: format!("f{position}"),
                    ty: payload_type(rng, records, sums),
                })
                .collect();
            VariantShape::Named(fields)
        }
    }
}

fn record_source(record: &RecordDecl, decls: &Decls) -> String {
    let fields: Vec<String> = record
        .fields
        .iter()
        .map(|field| format!("{}: {}", field.name, decls.type_text(field.ty)))
        .collect();
    format!(
        "type {} = {{ {} }} deriving (Debug)\n\n",
        record.name,
        fields.join(", ")
    )
}

fn sum_source(sum: &SumDecl, decls: &Decls) -> String {
    let mut text = format!("type {} =\n", sum.name);
    for variant in &sum.variants {
        text.push_str(&variant_line(variant, decls));
        text.push('\n');
    }
    text.push_str("  deriving (Debug)\n\n");
    text
}

fn variant_line(variant: &Variant, decls: &Decls) -> String {
    match &variant.shape {
        VariantShape::Empty => format!("  | {}", variant.name),
        VariantShape::Unnamed(types) => {
            let parts: Vec<String> = types.iter().map(|ty| decls.type_text(*ty)).collect();
            format!("  | {}({})", variant.name, parts.join(", "))
        }
        VariantShape::Named(fields) => {
            let parts: Vec<String> = fields
                .iter()
                .map(|field| format!("{}: {}", field.name, decls.type_text(field.ty)))
                .collect();
            format!("  | {} {{ {} }}", variant.name, parts.join(", "))
        }
    }
}
