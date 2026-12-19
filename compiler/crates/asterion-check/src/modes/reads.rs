//! Expressions that build or read values (MODE-06).

use asterion_resolve::{BinaryOperator, Expr, ExprId, TextPart};

use crate::modes::values::{Limit, Use, Values};

impl Values<'_> {
    /// A new value that is built from others, which become parts of it. It is never `local`.
    pub(super) fn built(&mut self, id: ExprId) -> Option<Limit> {
        let content = &self.body.expressions[id].content;
        if let Expr::Text(parts) = content {
            for part in parts {
                if let TextPart::Value(value) = part {
                    self.value(*value);
                }
            }
        }
        if let Expr::Display(value) = content {
            // The text is a new value, which cannot hold the one that it shows.
            self.value(*value);
        }
        if let Expr::Embedded(value) = content {
            // The function `embed` can take a `local` value. Without one, the value itself goes
            // into the array.
            if self.passed.stored.contains(value) {
                self.keep(*value, Use::Stored);
            } else if self.passed.kept.contains(value) {
                self.keep(*value, Use::Passed);
            } else {
                self.value(*value);
            }
        }
        if let Expr::Tuple(parts) = content {
            self.keep_all(parts, Use::Stored);
        }
        if let Expr::List { elements, rest } = content {
            self.keep_all(elements, Use::Stored);
            self.keep_all(rest.as_slice(), Use::Stored);
        }
        if let Expr::Record { fields, .. } = content {
            for field in fields {
                self.keep(field.value, Use::Stored);
            }
        }
        if let Expr::Update { base, fields, .. } = content {
            // The parts of a `local` value are ordinary values (MODE-06).
            let copied = self.value(*base);
            let before = self.resumed();
            for field in fields {
                self.keep(field.value, Use::Stored);
            }
            // The other fields are read after the new ones are known.
            self.check_resumed_since(copied, &before);
        }
        if let Expr::Try(value) = content {
            // The value becomes a part of a `Result`.
            self.keep(*value, Use::Stored);
        }
        None
    }

    /// Code that reads values. What is read out of a `local` value is ordinary (MODE-06).
    pub(super) fn read(&mut self, id: ExprId) -> Option<Limit> {
        let content = &self.body.expressions[id].content;
        if let Expr::Return(value) = content {
            self.keep_all(value.as_slice(), Use::Returned);
        }
        if let Expr::Binary {
            operator,
            left,
            right,
        } = content
        {
            // A range holds both of its ends.
            let is_range = matches!(
                operator,
                BinaryOperator::Range | BinaryOperator::RangeInclusive
            );
            if is_range || self.passed.gives_back.contains(&id) {
                self.keep_all(&[*left, *right], Use::Ordinary);
            } else {
                self.value(*left);
                self.value(*right);
            }
        }
        if let Expr::Unary { operand, .. } = content {
            if self.passed.gives_back.contains(&id) {
                self.keep(*operand, Use::Ordinary);
            } else {
                self.value(*operand);
            }
        }
        if let Expr::Field { value, .. } | Expr::Element { value, .. } | Expr::Question(value) =
            content
        {
            self.value(*value);
        }
        if let Expr::Index { value, position } = content {
            let indexed = self.value(*value);
            let before = self.resumed();
            self.keep(*position, Use::Ordinary);
            // The value is read after the position is known.
            self.check_resumed_since(indexed, &before);
        }
        None
    }
}
