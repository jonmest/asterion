//! Imports and changed records in another form: how other languages write them, and how this one did
//! before. The message shows the code as it is written here.

use asterion_span::TextRange;
use asterion_spec::SpecRule;

use crate::parser::written::MAX_SHOWN;
use crate::parser::{Parser, Part};
use crate::{SyntaxFix, SyntaxKind};

/// The parts of an import without its names.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WrittenImport {
    /// `domain/order`
    pub(crate) module: Part,
    /// The name after `as`.
    pub(crate) alias: Option<Part>,
}

/// What stands between the braces of a record.
#[derive(Debug, Clone, Copy)]
pub(crate) enum RecordItem {
    /// `total: 5`, or `total`.
    Field(Part),
    /// `..order`
    Base(Base),
}

/// The record that gives the fields that do not change.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Base {
    /// The token that says what it is: `..`, or a `with` after it.
    pub(crate) mark: usize,
    pub(crate) record: Part,
    pub(crate) has_third_dot: bool,
}

impl RecordItem {
    pub(crate) fn base(&self) -> Option<Base> {
        match self {
            Self::Base(base) => Some(*base),
            Self::Field(_) => None,
        }
    }
}

/// What is wrong with a record that takes over the fields of another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WrongUpdate {
    /// `Order { ..order, total: 5 }`
    Named,
    /// `{ total: 5, ..order }`
    Late,
    /// `{ ..order, ..other }`
    Two,
    /// `{ ...order, total: 5 }`
    ThreeDots,
    /// `{ order with total: 5 }`
    With,
}

impl Parser<'_> {
    /// Reports the `{` of `import { Time } from ...`.
    pub(crate) fn report_names_before_module(&mut self) {
        if self.at(SyntaxKind::LBrace) {
            self.error(
                SpecRule::GRM_21,
                "the names of an import stand in parentheses after its module, as in \
                 `import std/time (Time, Duration)`",
            );
        }
    }

    /// Reports the names of an import that were read from `start` on, and shows the whole import.
    pub(crate) fn report_names_of_import(
        &mut self,
        import: WrittenImport,
        start: usize,
        names: &[Part],
    ) {
        let text = |part: Part| self.input.slice(self.range_of(part));
        let names: Vec<_> = names.iter().map(|name| text(*name)).collect();
        let Some(first) = names.first() else {
            return;
        };
        let alias = import.alias.map(|alias| format!(" as {}", text(alias)));
        let alias = alias.unwrap_or_default();
        let module = self.range_of(import.module);
        let line = self.input.range(self.statement_start).start();
        let before = self.input.slice(TextRange::new(line, module.end()));
        let list = names.join(", ");
        let shown = if before.len() + list.len() + alias.len() > MAX_SHOWN {
            format!("{before} ({first}, ...){alias}")
        } else {
            format!("{before} ({list}){alias}")
        };
        let message = format!(
            "the names of an import stand in parentheses after its module: write `{shown}`"
        );
        let end = self.input.range(self.position.saturating_sub(1)).end();
        let written = TextRange::new(module.end(), end);
        let old = self.input.slice(written);
        let has_comment = old.contains("//") || old.contains("/*");
        let fix = (!has_comment).then(|| SyntaxFix {
            message: "write the names in parentheses".to_owned(),
            ..SyntaxFix::to(&format!(" ({list}){alias}"), written)
        });
        self.error_about(SpecRule::MOD_08, Part::token(start), message, fix);
    }

    /// Reports `{ x: 1 }`, which starts at the token `start`.
    pub(crate) fn report_record_without_name(&mut self, start: usize) {
        let message = "a record starts with the name of its type, as in `Point { x: 1 }`";
        let brace = Part::token(start);
        self.error_about(SpecRule::GRM_21, brace, message.to_owned(), None);
    }

    /// Reports a record that takes over the fields of another one, and shows how it is written.
    pub(crate) fn report_update(&mut self, wrong: WrongUpdate, items: &[RecordItem]) {
        let shown = self.update_text(items);
        let message = match wrong {
            WrongUpdate::Named => format!(
                "the type is that of the record after `..`, so its name is left out: write \
                 `{shown}`"
            ),
            WrongUpdate::Late => {
                format!("the record that gives the other fields comes first: write `{shown}`")
            }
            WrongUpdate::Two => {
                format!("only one record can give the other fields, as in `{shown}`")
            }
            WrongUpdate::ThreeDots => {
                format!("two dots are before the record, not three: write `{shown}`")
            }
            WrongUpdate::With => {
                format!("a record that differs in some fields is written with `..`: `{shown}`")
            }
        };
        let mut bases = items.iter().filter_map(RecordItem::base);
        let base = if wrong == WrongUpdate::Two {
            bases.nth(1)
        } else {
            bases.next()
        };
        let Some(base) = base else { return };
        let fix = (wrong == WrongUpdate::With).then(|| {
            let record = self.range_of(base.record);
            let text = format!("..{},", self.input.slice(record));
            SyntaxFix {
                message: "write the record with `..` before it".to_owned(),
                ..SyntaxFix::to(&text, record.cover(self.input.range(base.mark)))
            }
        });
        self.error_about(SpecRule::EXP_23, Part::token(base.mark), message, fix);
    }

    /// Reports `{ ..order }`, which was read from `start` on.
    pub(crate) fn report_no_changes(&mut self, start: usize, base: Base) {
        let whole = self.part_from(start);
        let base = self.shown(base.record).unwrap_or("order");
        let message = format!(
            "`{{ ..{base} }}` changes nothing: write `{base}`, or the fields that change, as in \
             `{{ ..{base}, name: value }}`"
        );
        self.error_about(SpecRule::EXP_23, whole, message, None);
    }

    /// `{ ..order, total: 5 }` for the first record in `items` and the fields there. What is too long
    /// for a message is left out.
    fn update_text(&self, items: &[RecordItem]) -> String {
        let base = items.iter().find_map(RecordItem::base);
        let base = base.and_then(|base| self.shown(base.record));
        let base = base.unwrap_or("order");
        let fields = items.iter().filter_map(|item| match item {
            RecordItem::Field(field) => Some(self.shown(*field)),
            RecordItem::Base(_) => None,
        });
        let fields: Option<Vec<_>> = fields.collect();
        let fields = fields.map(|fields| fields.join(", "));
        match fields {
            Some(fields) if !fields.is_empty() && base.len() + fields.len() <= MAX_SHOWN => {
                format!("{{ ..{base}, {fields} }}")
            }
            _ => format!("{{ ..{base}, name: value }}"),
        }
    }
}
