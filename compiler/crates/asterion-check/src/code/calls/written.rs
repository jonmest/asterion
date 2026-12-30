//! Calls as they are written, for messages that show what to write.

use asterion_resolve::{Definition, Expr, ExprId, FunctionOwner, LocalId, Pattern, Statement};
use asterion_span::{ItemId, Symbol};

use crate::checker::Checker;

impl Checker<'_, '_> {
    /// A call as it is written, with `...` in place of its arguments.
    pub(crate) fn call_text(&self, id: ExprId) -> String {
        let content = &self.body.expressions[id].content;
        let has_arguments = matches!(
            content,
            Expr::Call { arguments, .. } | Expr::MethodCall { arguments, .. }
                if !arguments.is_empty()
        );
        let arguments = if has_arguments { "..." } else { "" };
        format!("{}({arguments})", self.called_text(id))
    }

    /// What a call calls as it is written: `i32.parse`, `load`, or `text.trim().parsed`.
    pub(crate) fn called_text(&self, id: ExprId) -> String {
        let content = &self.body.expressions[id].content;
        if let Expr::Call { function, .. } = content {
            return self.name_text(*function);
        }
        if let Expr::MethodCall { receiver, name, .. } = content {
            return format!("{}.{}", self.name_text(*receiver), self.text(*name));
        }
        "...".to_owned()
    }

    /// A name, or what else is before a dot, as it is written.
    pub(crate) fn name_text(&self, id: ExprId) -> String {
        let content = &self.body.expressions[id].content;
        if let Expr::Call { .. } | Expr::MethodCall { .. } = content {
            return self.call_text(id);
        }
        if let Expr::Local(local) = content {
            return self.local_text(*local);
        }
        if let Expr::Function(item) | Expr::Const(item) = content {
            return self.item_text(*item);
        }
        if let Expr::Operation { effect, name } = content {
            return format!("{}.{}", self.text(effect.name), self.text(*name));
        }
        if let Expr::Field { value, name } = content {
            return format!("{}.{}", self.name_text(*value), self.text(*name));
        }
        if let Expr::FunctionOf { of, name } = content {
            return self.function_of_text(*of, *name);
        }
        "...".to_owned()
    }

    /// The name of a variable, or for one that the code does not write, the value that it has.
    pub(crate) fn local_text(&self, local: LocalId) -> String {
        if let Some(name) = self.written_name(local) {
            return self.text(name);
        }
        let blocks = self.body.expressions.iter();
        let statements = blocks.filter_map(|(_, expression)| {
            let Expr::Block { statements, .. } = &expression.content else {
                return None;
            };
            Some(statements)
        });
        let value = statements.flatten().find_map(|statement| match *statement {
            Statement::Let { pattern, value, .. } => (self.body.patterns[pattern].content
                == Pattern::Variable(local, None))
            .then_some(value),
            Statement::Defer(_) | Statement::Expression(_) => None,
        });
        value.map_or_else(|| "_".to_owned(), |value| self.name_text(value))
    }

    fn function_of_text(&self, of: FunctionOwner, name: Symbol) -> String {
        let owner = match of {
            FunctionOwner::Declared(of)
            | FunctionOwner::Trait(of)
            | FunctionOwner::Effect { effect: of, .. } => self.text(of.name),
            FunctionOwner::Primitive(of) => of.name().to_owned(),
            FunctionOwner::Array => "Array".to_owned(),
            FunctionOwner::Own => "Self".to_owned(),
            FunctionOwner::Param(of) => {
                let generic = self.signature.generics.get(of.position());
                generic.map_or_else(String::new, |generic| self.text(generic.name))
            }
        };
        format!("{owner}.{}", self.text(name))
    }

    /// How a function is called by its own name: `time.clock_at`, or only its name if this
    /// module declares or imports that.
    pub(crate) fn item_text(&self, item: ItemId) -> String {
        let name = self.text(item.name);
        let here = self.context.names.find(item.name);
        let is_known = matches!(
            here,
            Some(Definition::Function(known) | Definition::Const(known)) if known == item
        );
        let path = self.context.program().import_path(item, self.item.file);
        match path {
            Some(path) if !is_known => {
                format!("{}.{name}", path.rsplit('/').next().unwrap_or(&path))
            }
            _ => name,
        }
    }
}
