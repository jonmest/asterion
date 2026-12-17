//! Patterns for lists and arrays, seen as the variants of `List`.

use crate::checked::Creator;
use crate::checker::Checker;
use crate::matches::usefulness::{Head, Shape};

impl Checker<'_, '_> {
    pub(crate) fn is_list(&self, creator: Creator) -> bool {
        let list = self.context.list();
        list.is_some_and(|list| list.item == creator.item)
    }

    /// The list that starts with `elements`, and then continues with `rest` or ends.
    pub(crate) fn list_shape(&self, elements: Vec<Shape>, rest: Option<Shape>) -> Option<Shape> {
        let list = self.context.list()?;
        let creator = |variant| {
            let variant = Some(variant);
            let item = list.item;
            Head::Creator(Creator { item, variant })
        };
        let end = rest.unwrap_or_else(|| Shape::One(creator(list.empty), Vec::new()));
        let elements = elements.into_iter();
        Some(elements.rfold(end, |rest, first| {
            Shape::One(creator(list.link), vec![first, rest])
        }))
    }

    /// Writes a forgotten list, as in `[_, ..]`.
    pub(crate) fn list_example(&self, mut shape: &Shape) -> String {
        let mut elements = Vec::new();
        while let Shape::One(_, parts) = shape
            && let [first, rest] = &parts[..]
        {
            elements.push(self.example(first));
            shape = rest;
        }
        if !matches!(shape, Shape::One(..)) {
            elements.push("..".to_owned());
        }
        format!("[{}]", elements.join(", "))
    }
}
