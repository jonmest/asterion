//! What the functions of a program do with an array that they get.

use asterion_span::{ItemId, UnorderedMap, UnorderedSet};

use crate::built_in::{BuiltIn, CollectionOperation};
use crate::in_place::refusals::added::Added;
use crate::in_place::tree::{self, Tree};
use crate::traits::Used;
use crate::tree::{Body, Expr, ExprId, Function, Program, Step, VariableId};
use crate::ty::Ty;

/// What calls do with an array that is their first argument.
pub(super) struct Library {
    /// The functions that only call a built-in function with their parameters, such as `push` of
    /// the standard library, which only calls `array_push`.
    wrappers: UnorderedMap<ItemId, BuiltIn>,
    /// The functions that only read elements or the length of a parameter, directly or through others like
    /// them, such as `len` and `get`, with the position of that parameter.
    readers: UnorderedSet<(ItemId, usize)>,
    /// The positions of the parameters of each function that are functions.
    given: UnorderedMap<ItemId, Vec<usize>>,
    /// The functions of the program that change an array of a parameter, which copies it
    /// (`reasons::copied_parameters`).
    pub(super) copied: Vec<Copied>,
    /// Those of them that only add to the array.
    pub(super) growing: UnorderedMap<ItemId, Growing>,
}

/// A function of the program that only adds elements to an array of a parameter.
pub(super) struct Growing {
    /// The names of its type parameters.
    pub(super) type_parameters: Vec<String>,
    /// What the elements are.
    pub(super) element: Added,
}

/// A function of the program that changes an array of a parameter.
#[derive(Clone, Copy)]
pub(super) struct Copied {
    pub(super) function: ItemId,
    /// The position of the parameter.
    pub(super) position: usize,
    /// Whether it makes the array shorter.
    pub(super) takes: bool,
}

/// The built-in function that a call runs, directly or through a function that only calls it.
struct Called<'body> {
    /// `None` for a function that does more.
    function: Option<BuiltIn>,
    arguments: &'body [ExprId],
}

/// A call that makes a changed array.
pub(super) struct Changing {
    /// What changes the array in place where it can.
    pub(super) owned: BuiltIn,
    /// What changes it in place where it can, as an array in a record in an array.
    pub(super) held: Option<BuiltIn>,
    /// The argument with the old array.
    pub(super) array: ExprId,
}

impl Library {
    pub(super) fn new(program: &Program) -> Self {
        let mut wrappers = UnorderedMap::default();
        for function in &program.functions {
            if let Some(built_in) = only_calls(&function.body) {
                wrappers.insert(function.id, built_in);
            }
        }
        let mut given = UnorderedMap::default();
        for function in &program.declared.functions {
            let parameters = function.parameters.iter().enumerate();
            let functions = parameters.filter(|(_, ty)| matches!(ty, Ty::Function { .. }));
            given.insert(function.id, functions.map(|(at, _)| at).collect());
        }
        Self {
            wrappers,
            readers: readers(&program.functions),
            given,
            copied: Vec::new(),
            growing: UnorderedMap::default(),
        }
    }

    /// The call `push`, `set`, `concat`, or `take` of an array, or `array_with` of `items[i] = x`.
    pub(super) fn changing(&self, body: &Body, call: ExprId) -> Option<Changing> {
        let called = self.called(body, call)?;
        let function = called.function?;
        Some(Changing {
            owned: owned(function)?,
            held: held(function),
            array: *called.arguments.first()?,
        })
    }

    /// The function of the program that a call runs and that changes an array of its argument, and that
    /// argument.
    pub(super) fn copying(&self, body: &Body, call: ExprId) -> Option<(Copied, ExprId)> {
        let Expr::Call {
            used, arguments, ..
        } = &body.expressions[call]
        else {
            return None;
        };
        let mut copied = self.copied.iter();
        let copied = copied.find(|copied| copied.function == used.function)?;
        Some((*copied, *arguments.get(copied.position)?))
    }

    /// The built-in function that a call runs, and its arguments.
    pub(super) fn runs<'body>(
        &self,
        body: &'body Body,
        call: ExprId,
    ) -> Option<(BuiltIn, &'body [ExprId])> {
        let called = self.called(body, call)?;
        Some((called.function?, called.arguments))
    }

    /// Whether a call only reads the length of its first argument, and that is `read`.
    pub(super) fn counts(&self, body: &Body, call: ExprId, read: ExprId) -> bool {
        self.called(body, call).is_some_and(|called| {
            called.function == Some(BuiltIn::ArrayLength) && called.arguments.first() == Some(&read)
        })
    }

    /// Whether a call only reads elements or the length of its argument `read`.
    pub(super) fn only_reads(&self, body: &Body, call: ExprId, read: ExprId) -> bool {
        let Some(Called {
            function,
            arguments,
        }) = self.called(body, call)
        else {
            return false;
        };
        let Some(position) = arguments.iter().position(|argument| *argument == read) else {
            return false;
        };
        match function {
            Some(function) => only_reads(function) && position == 0,
            None => matches!(
                &body.expressions[call],
                Expr::Call { used, .. } if self.readers.contains(&(used.function, position))
            ),
        }
    }

    /// The built-in function that a call of a function runs, if the function only calls it.
    pub(super) fn wrapped(&self, used: &Used) -> Option<BuiltIn> {
        let function = self.wrappers.get(&used.function).copied();
        function.filter(|_| used.member.is_none())
    }

    /// The arguments of a call that are functions, if they are the only closures that it gets which can share
    /// a variable of the code around it. Such a closure is in no other value (MODE-20), and foreign code
    /// without effects claims to run nothing of the program (FFI-03).
    pub(super) fn given(&self, used: &Used, arguments: &[ExprId]) -> Option<Vec<ExprId>> {
        let positions = self.given.get(&used.function)?;
        // The code around knows the types of its own closures, so none of its type parameters hides one.
        if used.types.iter().any(has_function) {
            return None;
        }
        let given = positions.iter().map(|at| arguments.get(*at).copied());
        given.collect()
    }

    /// What a call runs, if it calls a function or a built-in function.
    fn called<'body>(&self, body: &'body Body, call: ExprId) -> Option<Called<'body>> {
        let expr = &body.expressions[call];
        if let Expr::Call {
            used, arguments, ..
        } = expr
            && used.member.is_none()
        {
            return Some(Called {
                function: self.wrappers.get(&used.function).copied(),
                arguments,
            });
        }
        if let Expr::BuiltIn {
            function,
            arguments,
            ..
        } = expr
        {
            return Some(Called {
                function: Some(*function),
                arguments,
            });
        }
        None
    }
}

/// Whether a type is one of functions, or has one in it.
fn has_function(ty: &Ty) -> bool {
    matches!(ty, Ty::Function { .. }) || ty.parts().any(has_function)
}

/// The built-in function that a body only calls, with its parameters in their order.
fn only_calls(body: &Body) -> Option<BuiltIn> {
    let mut value = body.value;
    while let Expr::Block {
        steps,
        value: inner,
    } = &body.expressions[value]
        && steps.is_empty()
    {
        value = *inner;
    }
    let Expr::BuiltIn {
        function,
        arguments,
        ..
    } = &body.expressions[value]
    else {
        return None;
    };
    let is_parameter = |(argument, parameter): (&ExprId, &_)| {
        body.expressions[*argument] == Expr::Variable(*parameter)
    };
    let all = arguments.len() == body.parameters.len()
        && arguments.iter().zip(&body.parameters).all(is_parameter);
    all.then_some(*function)
}

/// The built-in function that changes an array in place where it can, instead of this one.
fn owned(function: BuiltIn) -> Option<BuiltIn> {
    let pairs = [
        [BuiltIn::ArrayPush, BuiltIn::ArrayPushOwned],
        [BuiltIn::ArrayWith, BuiltIn::ArrayWithOwned],
        [BuiltIn::ArrayConcat, BuiltIn::ArrayConcatOwned],
        [BuiltIn::ArrayTake, BuiltIn::ArrayTakeOwned],
        [
            BuiltIn::ArraySortBy,
            BuiltIn::Collection(CollectionOperation::ArraySortByOwned),
        ],
        [
            BuiltIn::Collection(CollectionOperation::ArraySortByKeys),
            BuiltIn::Collection(CollectionOperation::ArraySortByKeysOwned),
        ],
        [
            BuiltIn::Collection(CollectionOperation::TextAppend),
            BuiltIn::Collection(CollectionOperation::TextAppendOwned),
        ],
        [
            BuiltIn::Collection(CollectionOperation::ArrayInsert),
            BuiltIn::Collection(CollectionOperation::ArrayInsertOwned),
        ],
        [
            BuiltIn::Collection(CollectionOperation::ArrayRemove),
            BuiltIn::Collection(CollectionOperation::ArrayRemoveOwned),
        ],
        [
            BuiltIn::Collection(CollectionOperation::MapPut),
            BuiltIn::Collection(CollectionOperation::MapPutOwned),
        ],
        [
            BuiltIn::Collection(CollectionOperation::MapWithout),
            BuiltIn::Collection(CollectionOperation::MapWithoutOwned),
        ],
    ];
    let found = pairs.into_iter().find(|[copying, _]| *copying == function);
    found.map(|[_, owned]| owned)
}

/// The built-in function that changes an array in a record in an array in place where it can,
/// instead of this one.
fn held(function: BuiltIn) -> Option<BuiltIn> {
    let pairs = [
        [BuiltIn::ArrayPush, BuiltIn::ArrayPushHeld],
        [BuiltIn::ArrayWith, BuiltIn::ArrayWithHeld],
        [BuiltIn::ArrayConcat, BuiltIn::ArrayConcatHeld],
    ];
    let found = pairs.into_iter().find(|[copying, _]| *copying == function);
    found.map(|[_, held]| held)
}

/// Whether a built-in function only reads from an array that is its first argument, and keeps
/// nothing.
fn only_reads(function: BuiltIn) -> bool {
    matches!(
        function,
        BuiltIn::ArrayElement
            | BuiltIn::ArrayLength
            | BuiltIn::ArraySortBy
            | BuiltIn::Collection(
                CollectionOperation::ArraySortByKeys
                    | CollectionOperation::ArraySortByOwned
                    | CollectionOperation::ArraySortByKeysOwned
                    | CollectionOperation::MapFind
                    | CollectionOperation::MapValue
                    | CollectionOperation::MapTake
                    | CollectionOperation::MapKey
                    | CollectionOperation::MapEntries
                    | CollectionOperation::MapUnsorted
                    | CollectionOperation::MapRevalued
                    | CollectionOperation::MapPicked
                    | CollectionOperation::MapWalk
                    | CollectionOperation::MapWalkCount
                    | CollectionOperation::MapWalkLeft
                    | CollectionOperation::MapWalkKey
                    | CollectionOperation::MapWalkValue
                    | CollectionOperation::MapLeaf
                    | CollectionOperation::MapNextLeaf
            )
    )
}

/// The functions that only read elements or the length of a parameter, each with the position of it. One that
/// passes it on to another function counts once that one is known to.
fn readers(functions: &[Function]) -> UnorderedSet<(ItemId, usize)> {
    let mut passing = Vec::new();
    for function in functions {
        let tree = Tree::of(&function.body);
        for (position, parameter) in function.body.parameters.iter().enumerate() {
            if let Some(others) = passed_to(&function.body, &tree, *parameter) {
                passing.push(((function.id, position), others));
            }
        }
    }
    let mut readers = UnorderedSet::default();
    let mut has_grown = true;
    while has_grown {
        has_grown = false;
        for (reader, others) in &passing {
            if !readers.contains(reader) && others.iter().all(|other| readers.contains(other)) {
                readers.insert(*reader);
                has_grown = true;
            }
        }
    }
    readers
}

/// The functions that a body passes a parameter to, each with the position there, if it otherwise only reads
/// elements or the length of it, also through a `let` that stands for it, as a `for` over it has.
fn passed_to(body: &Body, tree: &Tree, parameter: VariableId) -> Option<Vec<(ItemId, usize)>> {
    let mut others = Vec::new();
    let mut names = vec![parameter];
    while let Some(name) = names.pop() {
        for read in tree.reads(body, name) {
            let parent = tree.parent(read)?;
            if tree.is_repeated(read) {
                return None;
            }
            if let Expr::Block { steps, .. } = &body.expressions[parent] {
                names.push(other_name(body, steps, read)?);
                continue;
            }
            others.extend(passed_to_call(body, parent, read)?);
        }
    }
    Some(others)
}

/// The variable that a step only gives the value `read` to, and that never gets another one.
fn other_name(body: &Body, steps: &[Step], read: ExprId) -> Option<VariableId> {
    let step = steps.iter().find(|step| step.value == read)?;
    tree::kept(body, *step)
}

/// The function that `call` gives its argument `read` to, with the position there, or nothing if it only reads
/// from it. `None` if it does something else with it.
fn passed_to_call(body: &Body, call: ExprId, read: ExprId) -> Option<Vec<(ItemId, usize)>> {
    let call = &body.expressions[call];
    if let Expr::BuiltIn {
        function,
        arguments,
        ..
    } = call
        && only_reads(*function)
    {
        return (arguments.first() == Some(&read)).then(Vec::new);
    }
    if let Expr::Call {
        used, arguments, ..
    } = call
        && used.member.is_none()
    {
        let position = arguments.iter().position(|argument| *argument == read)?;
        return Some(vec![(used.function, position)]);
    }
    None
}
