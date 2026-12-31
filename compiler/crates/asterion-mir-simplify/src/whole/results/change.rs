//! Changes the functions whose results come in words, and their calls.

use std::collections::BTreeMap;
use std::mem;

use asterion_mir::{
    Block, Class, Compared, Comparison, Function, Holds, Local, LocalId, Program, Statement,
    Static, StaticId, Value, change,
};
use asterion_span::Cores;

use super::direct::{self, Direct};
use super::find::{self, Found};
use super::layout::{Layout, Part, Slot, Word, WordClass, Words};
use super::origins::Origins;
use crate::order;

/// Changes a program. Says of each function whether it changed. `blank` is an object without fields, which stands where
/// a variant has no such field.
pub(crate) fn give_parts(program: &mut Program, blank: StaticId, cores: Cores) -> Vec<bool> {
    let Found { layouts, calls } = find::find_in(program, cores);
    let changed: Vec<bool> = (layouts.iter().zip(calls))
        .map(|(own, calls)| own.is_some() || calls)
        .collect();
    let functions = program.functions.iter_mut().zip(&layouts).zip(&changed);
    let functions = functions.filter(|(_, has_changed)| **has_changed);
    let mut functions: Vec<Changing<'_>> = functions
        .map(|((function, own), _)| Changing {
            function,
            own: own.as_ref(),
        })
        .collect();
    let shared = Shared {
        layouts: &layouts,
        statics: &program.statics,
        blank,
    };
    cores.each(&mut functions, |changing| {
        shared.change(changing.function, changing.own);
    });
    changed
}

struct Changing<'program> {
    function: &'program mut Function,
    own: Option<&'program Layout>,
}

/// What all functions need to know.
#[derive(Clone, Copy)]
pub(crate) struct Shared<'program> {
    layouts: &'program [Option<Layout>],
    pub(crate) statics: &'program [Static],
    pub(crate) blank: StaticId,
}

impl<'program> Shared<'program> {
    fn of_call(self, value: &Value) -> Option<&'program Layout> {
        let Value::Call(called, ..) = value else {
            return None;
        };
        self.layouts.get(order::position(*called)?)?.as_ref()
    }

    fn change(self, function: &mut Function, own: Option<&Layout>) {
        let before = function.clone();
        let origins = Origins::of(&before);
        let mut change = Change {
            shared: self,
            own,
            direct: Direct::of(&origins),
            before: origins,
            locals: &mut function.locals,
            opened: BTreeMap::new(),
            given: BTreeMap::new(),
            output: Vec::new(),
        };
        function.body = change.block(before.body.clone());
        if let Some(own) = own {
            let words = own.words();
            let further = words.iter().skip(1).map(|word| change.class(word.class()));
            function.further = further.collect();
        }
    }
}

/// What a call gives back: the list, as the function around it would say it, and the locals with the words.
pub(crate) struct Given {
    pub(crate) layout: Option<Layout>,
    pub(crate) words: Vec<LocalId>,
}

/// An object of which there are only the words: what it consists of, and the arguments of the call that gave it.
#[derive(Clone)]
struct Opened {
    layout: Layout,
    words: Words,
    arguments: Vec<LocalId>,
}

/// The code for one variant.
pub(crate) struct Case {
    pub(crate) tag: u16,
    pub(crate) code: Vec<Statement>,
}

/// Changes one function.
pub(crate) struct Change<'function> {
    pub(crate) shared: Shared<'function>,
    own: Option<&'function Layout>,
    /// The function as it was.
    pub(crate) before: Origins<'function>,
    locals: &'function mut Vec<Local>,
    direct: Direct,
    /// The results of calls of which only words are left.
    opened: BTreeMap<LocalId, Opened>,
    /// The words of the results of calls, by the locals of the objects.
    pub(crate) given: BTreeMap<LocalId, Given>,
    /// The code so far of the block that is changed.
    output: Vec<Statement>,
}

impl Change<'_> {
    fn block(&mut self, Block(statements): Block) -> Block {
        let outside = mem::take(&mut self.output);
        let mut statements = statements.into_iter().peekable();
        while let Some(mut statement) = statements.next() {
            self.inner_blocks(&mut statement);
            if let Statement::Let(object, value) = &statement
                && let Some(layout) = self.shared.of_call(value)
            {
                let mut then = statements.next_if(|next| matches!(next, Statement::Stopped { .. }));
                if let Some(then) = &mut then {
                    self.inner_blocks(then);
                }
                self.call(*object, value, layout, then);
            } else if let (Statement::Return(object), Some(own)) = (&statement, self.own) {
                let words = self.open(*object, &Part::whole(own));
                let locals = own.words().into_iter();
                let mut locals = locals.filter_map(|word| words.get(&word).copied());
                let first = locals.next().unwrap_or(*object);
                self.add(Statement::Further(locals.collect()));
                self.add(Statement::Return(first));
            } else if !self.reads_word(&statement) {
                self.add(statement);
            }
        }
        Block(mem::replace(&mut self.output, outside))
    }

    fn inner_blocks(&mut self, statement: &mut Statement) {
        for inner in change::inner_blocks(statement) {
            *inner = self.block(mem::take(inner));
        }
    }

    pub(crate) fn add(&mut self, statement: Statement) {
        self.output.push(statement);
    }

    /// The code that `write` adds, apart from what is there.
    pub(crate) fn apart(&mut self, write: impl FnOnce(&mut Self)) -> Vec<Statement> {
        let outside = mem::take(&mut self.output);
        write(self);
        mem::replace(&mut self.output, outside)
    }

    /// The class of a word that the function gives back.
    pub(crate) fn class(&self, class: WordClass) -> Class {
        let parameters = &self.before.function.parameters;
        let class = self.before.class_here(class, parameters);
        class.unwrap_or(Class::Number)
    }

    /// A new local with the name of another one.
    pub(crate) fn beside(&mut self, like: LocalId, class: Class) -> LocalId {
        let like = self.before.local(like);
        let id = LocalId(u32::try_from(self.locals.len()).unwrap_or(u32::MAX));
        self.locals.push(Local {
            name: like.map(|like| like.name.clone()).unwrap_or_default(),
            class,
            site: like.and_then(|like| like.site),
            holds: Holds::Value,
        });
        id
    }

    /// A new local with a value.
    pub(crate) fn define(&mut self, like: LocalId, class: Class, value: Value) -> LocalId {
        let local = self.beside(like, class);
        self.add(Statement::Let(local, value));
        local
    }

    /// A call that gives back words, and the object that is made of them.
    fn call(&mut self, object: LocalId, value: &Value, layout: &Layout, then: Option<Statement>) {
        let Value::Call(_, arguments, _) = value else {
            return;
        };
        let words = layout.words();
        let mut locals = Vec::new();
        for word in &words {
            let class = self.before.class_here(word.class(), arguments);
            locals.push(self.beside(object, class.unwrap_or(Class::Number)));
        }
        let Some((first, further)) = locals.split_first() else {
            return;
        };
        self.add(Statement::Let(*first, value.clone()));
        self.output.extend(then);
        for (at, local) in (0..).zip(further) {
            self.add(Statement::Let(*local, Value::Further(*first, at)));
        }
        let opened = Opened {
            layout: layout.clone(),
            words: words.into_iter().zip(locals.iter().copied()).collect(),
            arguments: arguments.clone(),
        };
        self.give(object, opened);
        let here = |class| {
            let class = self.before.class_here(class, arguments)?;
            self.before.word_class(class)
        };
        let given = Given {
            layout: layout.with_classes(&here),
            words: locals,
        };
        self.given.insert(object, given);
    }

    /// Gives a local an object that is there in words. If all that happens to it can be done with those, there is none.
    fn give(&mut self, object: LocalId, opened: Opened) {
        let class = |slot: &Slot| self.class_of(slot, &opened.arguments);
        if self.direct.is_enough(object, &opened.layout, &class) {
            self.opened.insert(object, opened);
        } else {
            self.make(object, &Part::whole(&opened.layout), &opened.words);
        }
    }

    /// The class of a field that a call with these arguments gave.
    fn class_of(&self, slot: &Slot, arguments: &[LocalId]) -> Option<Class> {
        match slot {
            Slot::Word(class) => self.before.class_here(*class, arguments),
            Slot::Inside(_) => Some(Class::Object),
        }
    }

    /// Gives a local the variant or the field of an object that is there in words. Says whether the statement does that.
    fn reads_word(&mut self, statement: &Statement) -> bool {
        let Statement::Let(local, value @ (Value::Tag(object) | Value::Field(object, _))) =
            statement
        else {
            return false;
        };
        let Some(opened) = self.opened.get(object).cloned() else {
            return false;
        };
        let Value::Field(_, field) = value else {
            let only = opened.layout.0.keys().next().copied().unwrap_or_default();
            let tag = opened.words.get(&Word::Tag(Vec::new()));
            let value = tag.map_or(Value::Number(only.into()), |tag| Value::Copy(*tag));
            self.add(Statement::Let(*local, value));
            return true;
        };
        let wanted = self.before.local(*local).map(|local| local.class);
        let class = |slot: &Slot| self.class_of(slot, &opened.arguments);
        let slot =
            wanted.and_then(|wanted| direct::slot_for(&opened.layout, *field, wanted, &class));
        let Some(slot) = slot else {
            return false;
        };
        let words = direct::words_of_field(&opened.words, *field);
        match slot {
            Slot::Word(class) => {
                if let Some(word) = words.get(&Word::Field(Vec::new(), *class)) {
                    self.add(Statement::Let(*local, Value::Copy(*word)));
                }
            }
            Slot::Inside(inside) => {
                let inside = Opened {
                    layout: inside.clone(),
                    words,
                    arguments: opened.arguments.clone(),
                };
                self.give(*local, inside);
            }
        }
        true
    }

    /// Runs the code of the variant that `tag` has. The first one stands for all others.
    pub(crate) fn by_variant(&mut self, tag: LocalId, cases: Vec<Case>) {
        let mut cases = cases.into_iter();
        let mut code = cases.next().map(|case| case.code).unwrap_or_default();
        for case in cases {
            let wanted = self.beside(tag, Class::Number);
            let is_it = self.beside(tag, Class::Number);
            let compared = Value::Compare {
                operator: Comparison::Equal,
                compared: Compared::Word,
                left: tag,
                right: wanted,
            };
            code = vec![
                Statement::Let(wanted, Value::Number(case.tag.into())),
                Statement::Let(is_it, compared),
                Statement::If {
                    condition: is_it,
                    then: Block(case.code),
                    otherwise: Block(code),
                },
            ];
        }
        self.output.append(&mut code);
    }
}
