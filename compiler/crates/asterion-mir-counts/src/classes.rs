//! Tells functions that only pass values on which of them are objects.
//!
//! The function that stands for another one as a value calls that one with the arguments that it gets. The lowering
//! makes it without the types, so its locals say that they hold numbers. As long as every call only borrows its
//! arguments, that is right. For an argument that the called function takes over, it has to add a reference.

use std::collections::BTreeMap;

use asterion_mir::blocks;
use asterion_mir::{
    Block, Class, Function, FunctionId, LocalId, Program, Statement, TypeBit, Value,
};

/// A local that gets the class of the parameter that it is an argument for.
struct Change {
    local: LocalId,
    class: Class,
}

/// Gives the arguments of all calls the classes of the parameters.
pub(crate) fn of_arguments(program: &mut Program) {
    let changes = program.functions.iter().map(|function| {
        let mut caller = Caller {
            program,
            function,
            types: BTreeMap::new(),
            changes: Vec::new(),
        };
        caller.scan(&function.body);
        caller.changes
    });
    let changes: Vec<Vec<Change>> = changes.collect();
    for (function, changes) in program.functions.iter_mut().zip(changes) {
        for Change { local, class } in changes {
            let position = usize::try_from(local.0).ok();
            if let Some(local) = position.and_then(|position| function.locals.get_mut(position)) {
                local.class = class;
            }
        }
    }
}

struct Caller<'program> {
    program: &'program Program,
    function: &'program Function,
    /// The words with bits for type parameters that the function made, by their locals.
    types: BTreeMap<LocalId, &'program [TypeBit]>,
    changes: Vec<Change>,
}

impl<'program> Caller<'program> {
    fn scan(&mut self, Block(statements): &'program Block) {
        for statement in statements {
            if let Statement::Let(local, Value::Types(bits)) = statement {
                self.types.insert(*local, bits);
            }
            if let Statement::Let(_, Value::Call(function, arguments, _)) = statement {
                self.arguments(*function, arguments);
            }
            for inner in blocks::inner_blocks(statement) {
                self.scan(inner);
            }
        }
    }

    fn arguments(&mut self, function: FunctionId, arguments: &[LocalId]) {
        for (position, local) in arguments.iter().copied().enumerate() {
            if self.is_number(local)
                && let Some(class) = self.class_of(function, position, arguments)
            {
                self.changes.push(Change { local, class });
            }
        }
    }

    fn is_number(&self, LocalId(local): LocalId) -> bool {
        let position = usize::try_from(local).ok();
        let local = position.and_then(|position| self.function.locals.get(position));
        local.is_some_and(|local| local.class == Class::Number)
    }

    /// The class of a parameter, as this function says it, if its values can be objects.
    fn class_of(
        &self,
        FunctionId(function): FunctionId,
        position: usize,
        arguments: &[LocalId],
    ) -> Option<Class> {
        let called = self
            .program
            .functions
            .get(usize::try_from(function).ok()?)?;
        let LocalId(parameter) = *called.parameters.get(position)?;
        let class = called.locals.get(usize::try_from(parameter).ok()?)?.class;
        let Class::Unknown { types, bit } = class else {
            return class.is_counted().then_some(class);
        };
        let mut parameters = called.parameters.iter();
        let types = parameters.position(|parameter| *parameter == types)?;
        let types = *arguments.get(types)?;
        let Some(bits) = self.types.get(&types) else {
            return Some(Class::Unknown { types, bit });
        };
        match *bits.get(usize::try_from(bit).ok()?)? {
            TypeBit::Number => None,
            TypeBit::Object | TypeBit::Closing | TypeBit::Nullable => Some(Class::Object),
            TypeBit::From { types, bit } => Some(Class::Unknown { types, bit }),
        }
    }
}
