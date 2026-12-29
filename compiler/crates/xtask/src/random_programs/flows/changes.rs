//! Changes of variables, of their fields, and of what is in their arrays.

use super::parts::{Scope, Type, Writer};

impl Writer {
    /// A change of a variable that can change, if there is one.
    pub(super) fn change(&mut self, scope: &Scope) -> Option<String> {
        let (name, ty) = scope.pick_changing(self)?;
        Some(match ty {
            Type::Int => self.change_number(scope, &name),
            Type::Text => format!(
                "{name} = \"${{{name}}}${{{}}}\".take(40)",
                self.value(scope, Type::Text, 1)
            ),
            Type::Ints => self.change_items(scope, &name),
            Type::Crates => self.change_crates(scope, &name),
            Type::Crate => self.change_crate(scope, &name),
            Type::Table => self.change_table(scope, &name),
            Type::Pair => {
                let number = self.value(scope, Type::Int, 1);
                format!("{name} = (({name}.0 + {number}) % 1009, {name}.1)")
            }
            Type::Tree => {
                let number = self.value(scope, Type::Int, 1);
                format!("if {name}.weight() < 90 {{ {name} = Fork({name}, {number}, Leaf) }}")
            }
            Type::Maybe | Type::Own => format!("{name} = {}", self.value(scope, ty, 2)),
        })
    }

    fn change_number(&mut self, scope: &Scope, name: &str) -> String {
        let number = self.value(scope, Type::Int, 1);
        if self.once_in(2) {
            format!("{name} += ({number}) % 5")
        } else {
            format!("{name} = ({name} * 2 + {number}) % 1009")
        }
    }

    fn change_items(&mut self, scope: &Scope, name: &str) -> String {
        let number = self.value(scope, Type::Int, 1);
        match self.below(5) {
            0 | 1 => format!("{name} = {name}.push({number})"),
            2 => {
                let at = self.below(3);
                format!("if {name}.len() > {at} {{ {name}[{at}] = {number} }}")
            }
            3 => {
                let at = self.below(2);
                format!("if {name}.len() > {at} {{ {name}[{at}] += ({number}) % 7 }}")
            }
            _ => format!("{name} = {}", self.value(scope, Type::Ints, 2)),
        }
    }

    fn change_crate(&mut self, scope: &Scope, name: &str) -> String {
        let number = self.value(scope, Type::Int, 1);
        match self.below(5) {
            0 => format!("{name}.n = {number}"),
            1 | 2 => format!("{name}.items = {name}.items.push({number})"),
            3 => format!("{name}.pair = ({number}, {name}.name)"),
            _ => format!("if {name}.items.len() > 0 {{ {name}.items[0] = {number} }}"),
        }
    }

    fn change_crates(&mut self, scope: &Scope, name: &str) -> String {
        let change = match self.below(4) {
            0 => {
                let one = self.value(scope, Type::Crate, 1);
                return format!("{name} = {name}.push({one}).take(6)");
            }
            1 => {
                let number = self.value(scope, Type::Int, 1);
                format!("{name}[0].n = {number}")
            }
            2 => {
                let number = self.value(scope, Type::Int, 1);
                format!("{name}[0].items = {name}[0].items.push({number})")
            }
            _ => format!("{name}[0] = {}", self.value(scope, Type::Crate, 1)),
        };
        format!("if !{name}.is_empty() {{ {change} }}")
    }

    fn change_table(&mut self, scope: &Scope, name: &str) -> String {
        let key = self.value(scope, Type::Int, 1);
        let mut inner = scope.closed();
        inner.fails = false;
        let number = self.value(&inner, Type::Int, 1);
        match self.below(4) {
            0 => format!("{name} = {name}.remove({key})"),
            1 => format!("{name} = {name}.insert(({key}) % 4, [{number}])"),
            _ => format!(
                "{name} = {name}.update(({key}) % 4, fn(old) old.unwrap_or([]).push({number}))"
            ),
        }
    }
}
