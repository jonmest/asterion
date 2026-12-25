//! What the parts of the generator share: types, the variables in scope, and the state.

use super::super::numbers::{self, Random};

/// A type that a value of these programs can have.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Type {
    Int,
    Text,
    Ints,
    Crates,
    Crate,
    Tree,
    Maybe,
    Pair,
    Table,
    /// The type parameter of the function, in one that has it.
    Own,
}

impl Type {
    const ALL: [Self; 9] = [
        Self::Int,
        Self::Text,
        Self::Ints,
        Self::Crates,
        Self::Crate,
        Self::Tree,
        Self::Maybe,
        Self::Pair,
        Self::Table,
    ];

    /// The types that implement `Weigh`, which a type parameter can stand for.
    const WEIGHED: [Self; 4] = [Self::Int, Self::Crate, Self::Tree, Self::Crates];

    /// One of all types.
    pub(super) fn any(writer: &mut Writer) -> Self {
        if writer.is_generic && writer.once_in(4) {
            return Self::Own;
        }
        let at = writer.below(Self::ALL.len());
        Self::ALL.get(at).copied().unwrap_or(Self::Int)
    }

    /// One of the types that a type parameter can stand for.
    pub(super) fn weighed(writer: &mut Writer) -> Self {
        let at = writer.below(Self::WEIGHED.len());
        Self::WEIGHED.get(at).copied().unwrap_or(Self::Int)
    }

    /// Whether a type parameter can stand for it.
    pub(super) fn is_weighed(self) -> bool {
        self == Self::Own || Self::WEIGHED.contains(&self)
    }

    /// How it is written.
    pub(super) fn text(self) -> &'static str {
        match self {
            Self::Int => "i32",
            Self::Text => "String",
            Self::Ints => "Array[i32]",
            Self::Crates => "Array[Crate]",
            Self::Crate => "Crate",
            Self::Tree => "Tree",
            Self::Maybe => "Option[i32]",
            Self::Pair => "(i32, String)",
            Self::Table => "Map[i32, Array[i32]]",
            Self::Own => "T",
        }
    }
}

#[derive(Clone)]
struct Variable {
    name: String,
    ty: Type,
    changes: Change,
}

/// Whether a variable can change.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Never,
    Here,
    /// Only outside of the closure that uses it.
    Outside,
}

/// What is around code, up to the function or the closure that it is in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Around {
    Loop,
    Nothing,
}

/// What code at one place can use, and how it can leave.
#[derive(Clone)]
pub(super) struct Scope {
    variables: Vec<Variable>,
    /// The type that `return` gives, where it can stand.
    pub(super) returns: Option<Type>,
    /// What `break` and `continue` leave.
    pub(super) around: Around,
    /// Whether the code can fail.
    pub(super) fails: bool,
    /// How many loops are around it. With several, it has no loop of its own, and calls no function.
    pub(super) loops: u32,
}

impl Scope {
    /// The outside of all functions but `main`, without variables.
    pub(super) fn empty() -> Self {
        Self {
            variables: Vec::new(),
            returns: None,
            around: Around::Nothing,
            fails: false,
            loops: 2,
        }
    }

    /// The start of a function.
    pub(super) fn of_function(result: Type) -> Self {
        Self {
            returns: Some(result),
            fails: true,
            loops: 0,
            ..Self::empty()
        }
    }

    /// The same variables in code that only its end leaves.
    pub(super) fn closed(&self) -> Self {
        Self {
            returns: None,
            around: Around::Nothing,
            ..self.clone()
        }
    }

    /// The same variables in the body of a loop.
    pub(super) fn of_loop(&self) -> Self {
        Self {
            around: Around::Loop,
            loops: self.loops + 1,
            ..self.clone()
        }
    }

    /// The same variables, which cannot change any more.
    pub(super) fn frozen(&self) -> Self {
        let mut scope = self.closed();
        for variable in &mut scope.variables {
            if variable.changes == Change::Here {
                variable.changes = Change::Outside;
            }
        }
        scope
    }

    /// Only the variables that cannot change, which are all that tasks and the clauses of a handler
    /// around tasks can share.
    pub(super) fn unchanging(&self) -> Self {
        let mut scope = self.closed();
        scope
            .variables
            .retain(|variable| variable.changes == Change::Never);
        scope
    }

    /// The start of a task.
    pub(super) fn of_task(&self) -> Self {
        let mut scope = self.unchanging();
        scope.fails = false;
        scope.loops += 1;
        scope
    }

    /// Adds a variable, which hides an older one with its name.
    pub(super) fn add(&mut self, name: &str, ty: Type) {
        self.variables.retain(|variable| variable.name != name);
        self.variables.push(Variable {
            name: name.to_owned(),
            ty,
            changes: Change::Never,
        });
    }

    /// Lets the variable that was added last change.
    pub(super) fn let_change(&mut self) {
        if let Some(variable) = self.variables.last_mut() {
            variable.changes = Change::Here;
        }
    }

    /// A variable of the type.
    pub(super) fn pick(&self, writer: &mut Writer, ty: Type) -> Option<String> {
        let names: Vec<&str> = self
            .variables
            .iter()
            .filter(|variable| variable.ty == ty)
            .map(|variable| variable.name.as_str())
            .collect();
        let at = writer.below(names.len());
        names.get(at).map(|name| (*name).to_owned())
    }

    /// A variable that can change, with its type.
    pub(super) fn pick_changing(&self, writer: &mut Writer) -> Option<(String, Type)> {
        let changing: Vec<&Variable> = self
            .variables
            .iter()
            .filter(|variable| variable.changes == Change::Here)
            .collect();
        let at = writer.below(changing.len());
        changing
            .get(at)
            .map(|variable| (variable.name.clone(), variable.ty))
    }
}

/// A function that was written already.
#[derive(Clone)]
pub(super) struct Signature {
    pub(super) name: String,
    pub(super) parameters: Vec<Type>,
    pub(super) result: Type,
    /// Then its first parameter says how often.
    pub(super) calls_itself: bool,
}

/// Whether the program has tasks, which `async.simulate` runs in a fixed order.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tasks {
    Never,
    /// It has, and this code can start some.
    Here,
    /// It has, but not in this code.
    Elsewhere,
}

/// What the clauses of a handler may do.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Clauses {
    /// Something after `resume`, too.
    GoOn,
    /// `resume` is the last step.
    End,
}

/// The state of the generator.
pub(super) struct Writer {
    rng: Random,
    names: usize,
    pub(super) tasks: Tasks,
    /// What the clauses that come next may do.
    pub(super) clauses: Clauses,
    /// Whether the function has a type parameter.
    pub(super) is_generic: bool,
    /// How many statements the function can still have.
    pub(super) budget: u32,
    pub(super) functions: Vec<Signature>,
}

impl Writer {
    /// Starts with the numbers of `rng`.
    pub(super) fn new(rng: Random) -> Self {
        Self {
            rng,
            names: 0,
            tasks: Tasks::Never,
            clauses: Clauses::GoOn,
            is_generic: false,
            budget: 0,
            functions: Vec::new(),
        }
    }

    /// A number from 0 to `bound - 1`, and 0 if there is none.
    pub(super) fn below(&mut self, bound: usize) -> usize {
        let bound = u64::try_from(bound).unwrap_or(1);
        usize::try_from(self.rng.below(bound)).unwrap_or(0)
    }

    /// Whether something happens that happens once in `times`.
    pub(super) fn once_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }

    /// A whole number as it is written in a program.
    pub(super) fn number(&mut self) -> String {
        let number = self.rng.range(-4, 12);
        if number < 0 {
            format!("({number})")
        } else {
            number.to_string()
        }
    }

    /// A short word.
    pub(super) fn word(&mut self) -> &'static str {
        numbers::text_word(&mut self.rng)
    }

    /// A name that nothing else has.
    pub(super) fn fresh(&mut self) -> String {
        self.names += 1;
        format!("x{}", self.names)
    }

    /// A name for a `let`, which now and then hides an older variable.
    pub(super) fn name(&mut self, scope: &Scope) -> String {
        if self.once_in(6) {
            let ty = Type::any(self);
            if let Some(name) = scope
                .pick(self, ty)
                .filter(|name| name != "rounds" && name != "own")
            {
                return name;
            }
        }
        self.fresh()
    }

    /// Takes one statement off what is left, if there is one.
    pub(super) fn spend(&mut self) -> bool {
        let left = self.budget > 0;
        self.budget = self.budget.saturating_sub(1);
        left
    }
}
