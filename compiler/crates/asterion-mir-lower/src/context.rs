//! What the lowering of every function can look up in the whole program, and what it adds to it.

use std::collections::VecDeque;

use asterion_abi::Order;
use asterion_core::{
    BuiltIn, Choice, Declarations, Definition, EffectDeclaration, Expr, FunctionType,
    Implementation, Listed, Place, RunOperation, Trait, Ty, TypeDeclaration,
};
use asterion_core::{Function as CoreFunction, Program as CoreProgram};
use asterion_span::{FileId, ItemId, UnorderedMap, UnorderedSet};

use crate::type_words::shapes;

use crate::code::names::Naming;
use crate::effects::{Direct, Handled, KeyNames, Texts};
use crate::evidence::found::declared;
use crate::evidence::objects::{Entry, Made};
use crate::problem::{Feature, Lowered, Problem};
use crate::type_words::layout::FlatKey;
use asterion_mir::ends::Panics;
use asterion_mir::{Function, FunctionId, GlobalId, Site, SiteId, Static, StaticField, StaticId};
use asterion_spec::library::HELD;

/// The whole program while it is lowered.
pub(crate) struct Context<'core> {
    /// The program in Core.
    pub(crate) core: &'core CoreProgram,
    /// The files of the standard library.
    pub(crate) standard: &'core UnorderedSet<FileId>,
    /// The MIR function of each Core function.
    functions: UnorderedMap<ItemId, FunctionId>,
    /// The copies of generic functions for known shapes of their type parameters.
    pub(crate) specialized: UnorderedMap<shapes::Specialization, FunctionId>,
    /// The copies of generic functions that are still to be lowered.
    pub(crate) waiting: VecDeque<shapes::Waiting>,
    /// Whether a function can be copied for the shape of a call.
    pub(crate) specializable: UnorderedMap<ItemId, bool>,
    /// The Core functions, by their IDs.
    pub(crate) code: UnorderedMap<ItemId, &'core CoreFunction>,
    /// The declared types of functions.
    signatures: UnorderedMap<ItemId, &'core FunctionType>,
    /// The declared types.
    types: UnorderedMap<ItemId, &'core TypeDeclaration>,
    /// The declared effects.
    effects: UnorderedMap<ItemId, &'core EffectDeclaration>,
    /// The traits.
    traits: UnorderedMap<ItemId, &'core Trait>,
    /// The implementations.
    implementations: UnorderedMap<ItemId, &'core Implementation>,
    /// The values outside of functions.
    globals: UnorderedMap<ItemId, GlobalId>,
    /// Text that is already a static object.
    texts: UnorderedMap<String, StaticId>,
    /// The functions and implementations whose row variables have keys, in the order of their first
    /// one.
    marked: Vec<ItemId>,
    /// The type parameters that each function gets the text of.
    pub(crate) type_texts: Texts,
    /// The effects whose handlers each function gets as arguments.
    pub(crate) direct: Direct,
    /// What types and effects are called in the keys of handlers.
    pub(crate) key_names: KeyNames,
    /// The static objects of evidence that is known before the program runs, once they are made.
    pub(crate) evidence: Vec<Made>,
    /// The static closure of each function of an implementation, once it is made.
    pub(crate) members: UnorderedMap<Entry, StaticId>,
    /// The function for each function of a trait as a value.
    pub(crate) member_adapters: UnorderedMap<Adapter, FunctionId>,
    /// The function for each function as a value, by the number of values that it captures.
    pub(crate) adapters: UnorderedMap<Adapter, FunctionId>,
    /// The orders of types that were looked for, and `None` for those that only code of the program compares.
    pub(crate) known_orders: UnorderedMap<Ty, Option<StaticField>>,
    /// How the functions compare that are `compare` of `Ord` for a number or a text.
    pub(crate) orders: UnorderedMap<FunctionId, Order>,
    /// The functions of the program. Those of Core come first, in their order.
    pub(crate) output: Vec<Option<Function>>,
    /// The static objects.
    pub(crate) statics: Vec<Static>,
    /// The static object for each variant without fields, by its position.
    variants: UnorderedMap<u16, StaticId>,
    /// The handler of `Async` of the system, once it is made.
    pub(crate) async_handler: Option<StaticId>,
    /// The places of calls, for the calls that a panic lists.
    pub(crate) sites: Sites,
    /// Whether the program can make a profile, which names the types of new objects.
    pub(crate) is_profiled: bool,
    /// The effects that locals have handlers of, for the check of MIR.
    pub(crate) handled: Handled,
    /// What a panic can end.
    panics: Panics,
    /// What a debugger shows, in a program that is built for one.
    pub(crate) naming: Option<Naming>,
    /// The flat two-word types that are lowered as objects, because a place cannot hold them.
    pub(crate) disabled_flats: UnorderedSet<FlatKey>,
    /// Records that stay objects because the runtime library, a trait, or a cell needs one word.
    pub(crate) boxed_records: UnorderedSet<ItemId>,
}

impl<'core> Context<'core> {
    /// The context of a program, with an empty place for each of its functions.
    pub(crate) fn new(
        core: &'core CoreProgram,
        standard: &'core UnorderedSet<FileId>,
    ) -> Lowered<Self> {
        Self::with_disabled(core, standard, UnorderedSet::default())
    }

    /// The context with some flat two-word types lowered as objects.
    pub(crate) fn with_disabled(
        core: &'core CoreProgram,
        standard: &'core UnorderedSet<FileId>,
        disabled_flats: UnorderedSet<FlatKey>,
    ) -> Lowered<Self> {
        let mut context = Context {
            core,
            standard,
            functions: UnorderedMap::default(),
            specialized: UnorderedMap::default(),
            waiting: VecDeque::new(),
            specializable: UnorderedMap::default(),
            code: UnorderedMap::default(),
            signatures: UnorderedMap::default(),
            types: UnorderedMap::default(),
            effects: UnorderedMap::default(),
            traits: UnorderedMap::default(),
            implementations: UnorderedMap::default(),
            globals: UnorderedMap::default(),
            texts: UnorderedMap::default(),
            marked: Vec::new(),
            type_texts: Texts::new(core),
            direct: Direct::new(core),
            key_names: KeyNames::new(core),
            evidence: Vec::new(),
            members: UnorderedMap::default(),
            member_adapters: UnorderedMap::default(),
            adapters: UnorderedMap::default(),
            known_orders: UnorderedMap::default(),
            orders: UnorderedMap::default(),
            output: Vec::new(),
            statics: Vec::new(),
            variants: UnorderedMap::default(),
            async_handler: None,
            sites: Sites::default(),
            is_profiled: is_profiled(core, standard),
            handled: Handled::default(),
            panics: panics(core),
            naming: None,
            disabled_flats,
            boxed_records: UnorderedSet::default(),
        };
        for function in &core.functions {
            let id = context.reserve()?;
            context.functions.insert(function.id, id);
            context.code.insert(function.id, function);
        }
        context.index_declarations();
        context.boxed_records = context.collect_boxed_records()?;
        for (position, value) in core.values.iter().enumerate() {
            let global = GlobalId(u32::try_from(position).map_err(|_| too_large())?);
            context.globals.insert(*value, global);
        }
        Ok(context)
    }

    /// Whether it is a program that answers requests: then a panic in one leaves it, and runs the
    /// deferred code on the way (PRG-100).
    pub(crate) fn answers_requests(&self) -> bool {
        self.panics == Panics::EndRequest
    }

    fn index_declarations(&mut self) {
        let declared = &self.core.declared;
        for signature in &declared.functions {
            self.signatures.insert(signature.id, signature);
        }
        for ty in &declared.types {
            self.types.insert(ty.id, ty);
        }
        for effect in &declared.effects {
            self.effects.insert(effect.id, effect);
        }
        for declared in &self.core.traits {
            self.traits.insert(declared.id, declared);
        }
        for implementation in &self.core.implementations {
            self.implementations
                .insert(implementation.id, implementation);
        }
    }

    /// A place for a new function, which `define` fills in.
    pub(crate) fn reserve(&mut self) -> Lowered<FunctionId> {
        let id = FunctionId(u32::try_from(self.output.len()).map_err(|_| too_large())?);
        self.output.push(None);
        Ok(id)
    }

    /// Fills in the place of a function.
    pub(crate) fn define(&mut self, id: FunctionId, function: Function) -> Lowered<()> {
        let place = usize::try_from(id.0).ok();
        let place = place.and_then(|place| self.output.get_mut(place));
        *place.ok_or(Problem::Broken("a function has no place"))? = Some(function);
        Ok(())
    }

    /// The MIR function of a Core function.
    pub(crate) fn function(&self, id: ItemId) -> Lowered<FunctionId> {
        let found = self.functions.get(&id).copied();
        found.ok_or(Problem::Broken("a called function does not exist"))
    }

    /// The code of a Core function.
    pub(crate) fn code(&self, id: ItemId) -> Option<&'core CoreFunction> {
        self.code.get(&id).copied()
    }

    /// The declared types of a function.
    pub(crate) fn signature(&self, id: ItemId) -> Lowered<&'core FunctionType> {
        let found = self.signatures.get(&id).copied();
        found.ok_or(Problem::Broken("a function has no declared types"))
    }

    /// The declaration of a type.
    pub(crate) fn declaration(&self, id: ItemId) -> Lowered<&'core TypeDeclaration> {
        let found = self.types.get(&id).copied();
        found.ok_or(Problem::Broken("a type has no declaration"))
    }

    /// Whether something in the values of a type can be closed as soon as nobody has it any more.
    pub(crate) fn closes(&self, ty: &Ty) -> bool {
        self.asked(|declarations| declarations.closing(ty).is_some())
    }

    /// The same for the values of a declared type.
    pub(crate) fn closes_in(&self, id: ItemId) -> bool {
        self.asked(|declarations| declarations.closing_in(id).is_some())
    }

    fn asked(&self, ask: impl FnOnce(&Declarations<'_>) -> bool) -> bool {
        ask(&Declarations {
            types: &self.types,
            is_library: &|file| self.standard.contains(&file),
            held: HELD,
        })
    }

    /// The declaration of an effect.
    pub(crate) fn effect(&self, id: ItemId) -> Lowered<&'core EffectDeclaration> {
        let found = self.effects.get(&id).copied();
        found.ok_or(Problem::Broken("an effect has no declaration"))
    }

    /// A trait.
    pub(crate) fn traited(&self, id: ItemId) -> Lowered<&'core Trait> {
        let found = self.traits.get(&id).copied();
        found.ok_or(Problem::Broken("a trait does not exist"))
    }

    /// Whether a function belongs to an implementation of a trait.
    pub(crate) fn is_trait_member(&self, id: ItemId) -> bool {
        self.core.implementations.iter().any(|implementation| {
            implementation
                .functions
                .iter()
                .any(|member| member.used.function == id)
        })
    }

    /// An implementation.
    pub(crate) fn implementation(&self, id: ItemId) -> Lowered<&'core Implementation> {
        let found = self.implementations.get(&id).copied();
        found.ok_or(Problem::Broken("an implementation does not exist"))
    }

    /// The value outside of functions with this ID.
    pub(crate) fn global(&self, id: ItemId) -> Lowered<GlobalId> {
        let found = self.globals.get(&id).copied();
        found.ok_or(Problem::Broken(
            "a value outside of functions does not exist",
        ))
    }

    /// The place of some code, which the program has only once.
    pub(crate) fn site(&mut self, place: Place, listed: Listed) -> Lowered<SiteId> {
        let Place {
            function,
            file,
            line,
            inside,
        } = place;
        let inside = inside.map(|call| self.site(call.place, call.listed));
        let site = Site {
            function,
            file,
            line,
            is_listed: listed == Listed::Yes,
            inside: inside.transpose()?,
        };
        self.sites.add(site).ok_or_else(too_large)
    }

    /// A static object, added to the program.
    pub(crate) fn add_static(&mut self, value: Static) -> Lowered<StaticId> {
        let id = StaticId(u32::try_from(self.statics.len()).map_err(|_| too_large())?);
        self.statics.push(value);
        Ok(id)
    }

    /// Text as a static object, which the program has only once.
    pub(crate) fn text(&mut self, text: &str) -> Lowered<StaticId> {
        if let Some(id) = self.texts.get(text) {
            return Ok(*id);
        }
        let id = self.add_static(Static::Text(text.to_owned()))?;
        self.texts.insert(text.to_owned(), id);
        Ok(id)
    }

    /// The key of the row variable `parameter` of a function or an implementation. The number in it
    /// says how many others had one before, so that it depends on nothing but the program.
    pub(crate) fn mark(&mut self, of: ItemId, parameter: &str) -> Lowered<StaticId> {
        let known = self.marked.iter().position(|item| *item == of);
        let number = known.unwrap_or_else(|| {
            self.marked.push(of);
            self.marked.len() - 1
        });
        self.text(&format!("&{number}.{parameter}"))
    }

    /// The static object of a variant without fields.
    pub(crate) fn empty_variant(&mut self, tag: u16) -> Lowered<StaticId> {
        if let Some(id) = self.variants.get(&tag) {
            return Ok(*id);
        }
        let id = self.add_static(Static::Object {
            kind: asterion_abi::Kind::Fields,
            tag,
            fields: Vec::new(),
        })?;
        self.variants.insert(tag, id);
        Ok(id)
    }

    /// The fields of a record or a variant, and the position of the variant.
    pub(crate) fn fields_of(&self, ty: &Ty, variant: Option<&str>) -> Lowered<Layout<'core>> {
        let Ty::Named { id, arguments, .. } = ty else {
            return Err(Problem::Broken("fields of a type that has none"));
        };
        let declaration = self.declaration(*id)?;
        let (tag, fields) = match (&declaration.definition, variant) {
            (Definition::Record(fields), _) => (0, fields),
            (Definition::Sum(variants), Some(name)) => {
                let position = variants.iter().position(|variant| variant.name == name);
                let position = position.ok_or(Problem::Broken("a variant does not exist"))?;
                let variant = variants
                    .get(position)
                    .ok_or(Problem::Broken("no variant"))?;
                let tag = u16::try_from(position).map_err(|_| too_large())?;
                (tag, &variant.fields)
            }
            (Definition::Wrapper(inner), _) => {
                let inner = self.declared(inner, &declaration.type_parameters, arguments)?;
                return self.fields_of(&inner, variant);
            }
            (Definition::Sum(_), None) => return Err(Problem::Broken("a variant without a name")),
        };
        Ok(Layout {
            tag,
            fields,
            parameters: &declaration.type_parameters,
            arguments: arguments.clone(),
            choices: &self.core.declared.choices,
        })
    }
}

/// Whether the program can make a profile: whether code that it reaches performs `cpu_profile`
/// or `memory_profile` of `Inspect` (PRG-56, PRG-57).
fn is_profiled(core: &CoreProgram, standard: &UnorderedSet<FileId>) -> bool {
    let bodies = core.functions.iter().map(|function| &function.body);
    let mut all = bodies.chain(core.tests.iter().map(|test| &test.body));
    all.any(|body| {
        body.expressions.iter().any(|(_, expr)| {
            let Expr::Perform {
                operation, effects, ..
            } = expr
            else {
                return false;
            };
            let is_inspect = |effect: &Ty| {
                matches!(effect, Ty::Effect { id, name, .. }
                    if name == "Inspect" && standard.contains(&id.file))
            };
            ["cpu_profile", "memory_profile"].contains(&operation.as_str())
                && effects.row.parts().any(is_inspect)
        })
    })
}

/// What a panic can end besides the program, as far as the lowering cares: the request of a web
/// server or a call of gRPC, if the program answers some. A test is left as every test is.
fn panics(core: &CoreProgram) -> Panics {
    let calls = |expression: &Expr| {
        matches!(
            expression,
            Expr::BuiltIn {
                function: BuiltIn::Run(
                    RunOperation::HttpCallHandler | RunOperation::GrpcCallHandler
                ),
                ..
            }
        )
    };
    let mut bodies = core.functions.iter().map(|function| &function.body);
    let answers = bodies.any(|body| {
        body.expressions
            .iter()
            .any(|(_, expression)| calls(expression))
    });
    if answers && core.tests.is_empty() {
        Panics::EndRequest
    } else {
        Panics::EndProgram
    }
}

/// The places of the code. Each is there once.
#[derive(Default)]
pub(crate) struct Sites {
    pub(crate) all: Vec<Site>,
    known: UnorderedMap<Site, SiteId>,
}

impl Sites {
    /// The number of a place, or `None` if there are too many.
    pub(crate) fn add(&mut self, site: Site) -> Option<SiteId> {
        if let Some(id) = self.known.get(&site) {
            return Some(*id);
        }
        let id = SiteId(u32::try_from(self.all.len()).ok()?);
        self.all.push(site.clone());
        self.known.insert(site, id);
        Some(id)
    }

    /// The place of code that makes an object of a type, around which the code at `at` is.
    pub(crate) fn making(&mut self, what: &str, at: Option<SiteId>) -> Option<SiteId> {
        self.add(Site {
            function: format!("new {what}"),
            file: String::new(),
            line: 0,
            is_listed: false,
            inside: at,
        })
    }
}

/// A function that calls a function of the program, for its value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct Adapter {
    /// The function that it calls.
    pub(crate) target: ItemId,
    /// How many values it passes on from those that it captured.
    pub(crate) hidden: usize,
}

/// The fields of a record or a variant of a type.
pub(crate) struct Layout<'core> {
    /// The position of the variant.
    pub(crate) tag: u16,
    /// The fields, in their order in memory.
    pub(crate) fields: &'core [asterion_core::FieldType],
    /// The type parameters of the type.
    pub(crate) parameters: &'core [String],
    /// What they stand for.
    pub(crate) arguments: Box<[Ty]>,
    /// What the chosen types in the fields are.
    pub(crate) choices: &'core [Choice],
}

impl Layout<'_> {
    /// The position and type of a field.
    pub(crate) fn field(&self, name: &str) -> Lowered<(u32, Ty)> {
        let position = self.fields.iter().position(|field| field.name == name);
        let position = position.ok_or(Problem::Broken("a field does not exist"))?;
        let field = self
            .fields
            .get(position)
            .ok_or(Problem::Broken("no field"))?;
        let given = (self.parameters, &self.arguments[..]);
        let ty = declared(self.choices, &field.ty, given)?;
        Ok((u32::try_from(position).map_err(|_| too_large())?, ty))
    }
}

/// The error for a program that has more of something than fits.
pub(crate) fn too_large() -> Problem {
    Problem::NotYet(Feature::LargeProgram)
}
