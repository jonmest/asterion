//! Finds which places of the program are read.

use asterion_mir::{
    Block, Class, Convention, Function, FunctionId, Holds, LocalId, MemberId, Program, Statement,
    Static, StaticField, Value, blocks, ownership,
};
use asterion_span::Cores;

use crate::unread::leave_out::Forgotten;

/// A place that can hold a value: a position in one list for the whole program.
type Place = usize;

/// Which places are read.
pub(crate) struct Read {
    places: Places,
    is_read: Vec<bool>,
}

/// Where each function and each function of a trait has its places.
struct Places {
    /// The places of the locals of a function start here.
    locals: Vec<Place>,
    /// Those of what its closure captured start here: first the closure as a whole, then its fields.
    captured: Vec<Place>,
    /// Those of the parameters of a function of a trait.
    members: Vec<Place>,
    /// The parameters of each function.
    parameters: Vec<Vec<LocalId>>,
    count: usize,
}

fn index(id: u32) -> usize {
    usize::try_from(id).unwrap_or(usize::MAX)
}

/// Whether zero can come where a local is, which the check of MIR allows for neither cells nor handlers.
pub(crate) fn can_be_zero(function: &Function, LocalId(local): LocalId) -> bool {
    let local = function.locals.get(index(local));
    local.is_some_and(|local| local.holds == Holds::Value)
}

/// How many values the closure has that each function gets: its own, or that of another one.
fn fields_of_closures(program: &Program, facts: &[Facts]) -> Vec<usize> {
    let mut fields = vec![0; program.functions.len()];
    let made = facts
        .iter()
        .flat_map(|facts| facts.closures.iter().copied());
    let statics = program.statics.iter().filter_map(|object| {
        if let Static::Object { fields, .. } = object
            && let [StaticField::Code(function), captured @ ..] = fields.as_slice()
        {
            Some((*function, captured.len()))
        } else {
            None
        }
    });
    let mut left: Vec<(usize, usize)> = made
        .chain(statics)
        .map(|(FunctionId(id), count)| (index(id), count))
        .collect();
    while let Some((function, count)) = left.pop() {
        if let Some(known) = fields.get_mut(function)
            && *known < count
        {
            *known = count;
            let handed_to = facts.get(function).map(|facts| facts.handed_to.iter());
            left.extend(
                handed_to
                    .into_iter()
                    .flatten()
                    .map(|called| (*called, count)),
            );
        }
    }
    fields
}

impl Places {
    fn of(program: &Program, facts: &[Facts]) -> Self {
        let fields = fields_of_closures(program, facts);
        let mut arguments = vec![0; program.members.len()];
        for function in &program.functions {
            if let Convention::Member(MemberId(member)) = function.convention
                && let Some(arguments) = arguments.get_mut(index(member))
            {
                *arguments = function.parameters.len().max(*arguments);
            }
        }
        let mut count = 0;
        let mut starts = |sizes: &mut dyn Iterator<Item = usize>| {
            let starts = sizes.map(|size| {
                let start = count;
                count += size;
                start
            });
            starts.collect::<Vec<Place>>()
        };
        let locals = starts(
            &mut program
                .functions
                .iter()
                .map(|function| function.locals.len()),
        );
        let captured = starts(&mut fields.iter().map(|fields| fields + 1));
        let members = starts(&mut arguments.iter().copied());
        let parameters = program.functions.iter();
        Self {
            locals,
            captured,
            members,
            parameters: parameters
                .map(|function| function.parameters.clone())
                .collect(),
            count,
        }
    }

    fn local(&self, function: usize, LocalId(local): LocalId) -> Option<Place> {
        self.locals.get(function)?.checked_add(index(local))
    }

    fn parameter(&self, function: usize, at: usize) -> Option<Place> {
        self.local(function, *self.parameters.get(function)?.get(at)?)
    }

    /// The closure of a function as a whole.
    fn closure(&self, function: usize) -> Option<Place> {
        self.captured.get(function).copied()
    }

    /// A field of the closure of a function. The address of its code is field 0.
    fn captured(&self, function: usize, field: u32) -> Option<Place> {
        let place = self.captured.get(function)?.checked_add(index(field))?;
        let end = self.captured.get(function.checked_add(1)?);
        let end = end.or(self.members.first()).copied().unwrap_or(self.count);
        (place < end).then_some(place)
    }

    fn member(&self, MemberId(member): MemberId, at: usize) -> Option<Place> {
        self.members.get(index(member))?.checked_add(at)
    }
}

/// What the code of one function says of its places, with its own names for them.
#[derive(Default)]
struct Facts {
    /// The locals that are read.
    read: Vec<LocalId>,
    /// If the first is read, the second is.
    needs: Vec<(Name, LocalId)>,
    /// If the local is read, the field of the closure of the function is.
    from_closure: Vec<(LocalId, u32)>,
    /// Whether something else is done with the closure than to read its fields or to hand it on.
    is_closure_read: bool,
    /// The functions that get the closure of the function as theirs.
    handed_to: Vec<usize>,
    /// The locals that get the value of a stop.
    stops: Vec<LocalId>,
    /// The variables that get the value of another local.
    sets: Vec<(LocalId, LocalId)>,
    /// The closures that it makes, with how many values they capture.
    closures: Vec<(FunctionId, usize)>,
}

/// A place, as the code of a function names it.
#[derive(Clone, Copy)]
enum Name {
    Local(LocalId),
    /// A parameter of a function.
    Parameter(FunctionId, usize),
    /// A value that the closure of a function captures.
    Captured(FunctionId, u32),
    /// An argument of a function of a trait.
    Member(MemberId, usize),
}

impl Facts {
    fn of(function: &Function) -> Self {
        let mut facts = Self::default();
        for (id, local) in (0..).map(LocalId).zip(&function.locals) {
            if let Class::Unknown { types, .. } = local.class {
                facts.needs.push((Name::Local(id), types));
            }
        }
        let mut left = vec![&function.body];
        while let Some(Block(statements)) = left.pop() {
            for statement in statements {
                facts.of_closure(function, statement);
                facts.statement(function, statement);
                left.extend(blocks::inner_blocks(statement));
            }
        }
        facts.of_stops();
        facts
    }

    /// The value of a stop is read, and so is each variable that it comes to.
    fn of_stops(&mut self) {
        let mut left = self.stops.clone();
        let mut seen: Vec<LocalId> = Vec::new();
        while let Some(stop) = left.pop() {
            if !seen.contains(&stop) {
                seen.push(stop);
                let sets = self.sets.iter().filter(|(_, from)| *from == stop);
                left.extend(sets.map(|(to, _)| *to));
            }
        }
        self.read.append(&mut seen);
    }

    /// What a statement does with the first parameter, which is the closure if the function is the code of one.
    fn of_closure(&mut self, function: &Function, statement: &Statement) {
        let Some(own) = function.parameters.first() else {
            return;
        };
        if let Statement::Let(local, Value::Field(object, field)) = statement
            && object == own
        {
            self.from_closure.push((*local, *field));
            return;
        }
        let others = if let Statement::Let(_, Value::Call(FunctionId(called), arguments, _)) =
            statement
            && let [first, others @ ..] = arguments.as_slice()
            && first == own
        {
            self.handed_to.push(index(*called));
            others.to_vec()
        } else {
            blocks::locals_of(statement)
        };
        self.is_closure_read |= others.contains(own);
    }

    fn statement(&mut self, function: &Function, statement: &Statement) {
        match statement {
            Statement::Let(local, value) => self.value(function, *local, value),
            Statement::Set(local, value) => {
                self.needs.push((Name::Local(*local), *value));
                self.sets.push((*local, *value));
            }
            Statement::Stopped { value, .. } => self.stops.push(*value),
            Statement::Declare(_)
            | Statement::Loop(..)
            | Statement::Labeled(..)
            | Statement::Break(_)
            | Statement::Continue(_) => {}
            Statement::SetGlobal(..)
            | Statement::Further(_)
            | Statement::If { .. }
            | Statement::Switch { .. }
            | Statement::Return(_)
            | Statement::Unwind { .. }
            | Statement::SetField { .. }
            | Statement::TrySet { .. }
            | Statement::TryPush { .. }
            | Statement::Panic(..)
            | Statement::Dup(_)
            | Statement::Drop(_) => self.read.extend(blocks::locals_of(statement)),
        }
    }

    fn value(&mut self, function: &Function, local: LocalId, value: &Value) {
        if let Value::Closure(code, captured) = value {
            self.closures.push((*code, captured.len()));
            for (field, captured) in (1..).zip(captured) {
                self.goes_to(function, Name::Captured(*code, field), *captured);
            }
            return;
        }
        if ownership::is_pure(value) {
            let read = blocks::locals_read(value).into_iter();
            self.needs
                .extend(read.map(|read| (Name::Local(local), read)));
            return;
        }
        // What code gives back is let go of also if nobody reads it.
        let class = function.locals.get(index(local.0)).map(|local| local.class);
        if let Some(Class::Unknown { types, .. }) = class {
            self.read.push(types);
        }
        if let Value::Call(called, arguments, _) = value {
            for (at, argument) in arguments.iter().enumerate() {
                self.goes_to(function, Name::Parameter(*called, at), *argument);
            }
        } else if let Value::CallClosure(closure, arguments) = value
            && let Some(member) = member_of(function, *closure)
        {
            self.read.push(*closure);
            for (at, argument) in (1..).zip(arguments) {
                self.goes_to(function, Name::Member(member, at), *argument);
            }
        } else {
            self.read.extend(blocks::locals_read(value));
        }
    }

    /// A value goes to a place of another function.
    fn goes_to(&mut self, function: &Function, to: Name, local: LocalId) {
        if can_be_zero(function, local) {
            self.needs.push((to, local));
        } else {
            self.read.push(local);
        }
    }
}

/// The function of a trait that a closure is.
pub(crate) fn member_of(function: &Function, LocalId(closure): LocalId) -> Option<MemberId> {
    match function.locals.get(index(closure))?.holds {
        Holds::Member(member) => Some(member),
        Holds::Value | Holds::Cell | Holds::Handler(_) | Holds::Kept => None,
    }
}

/// For each place, those that are read if it is.
struct Needs {
    /// Where the places start in `all` that each place needs.
    starts: Vec<usize>,
    all: Vec<Place>,
}

impl Needs {
    fn of(count: usize, pairs: &[(Place, Place)]) -> Self {
        // Where the places of each one start, by how many the ones before it have.
        let mut starts = vec![0; count.saturating_add(2)];
        for (place, _) in pairs {
            if let Some(size) = starts.get_mut(place.saturating_add(2)) {
                *size += 1;
            }
        }
        let mut sum = 0;
        for start in &mut starts {
            sum += *start;
            *start = sum;
        }
        let mut all = vec![0; pairs.len()];
        for (place, needed) in pairs {
            if let Some(next) = starts.get_mut(place.saturating_add(1)) {
                if let Some(slot) = all.get_mut(*next) {
                    *slot = *needed;
                }
                *next += 1;
            }
        }
        Self { starts, all }
    }

    fn of_place(&self, place: Place) -> &[Place] {
        let start = self.starts.get(place).copied();
        let end = self.starts.get(place.saturating_add(1)).copied();
        let range = start
            .zip(end)
            .and_then(|(start, end)| self.all.get(start..end));
        range.unwrap_or(&[])
    }
}

impl Read {
    pub(crate) fn of(program: &Program, forgotten: Option<Forgotten>, cores: Cores) -> Self {
        /// How many functions a processor takes at once.
        const TOGETHER: usize = 64;
        let parts = program.functions.chunks(TOGETHER).collect();
        let facts = cores.map(parts, |part: &[Function]| {
            part.iter().map(Facts::of).collect::<Vec<Facts>>()
        });
        let facts: Vec<Facts> = facts.into_iter().flatten().collect();
        let places = Places::of(program, &facts);
        let mut pairs = Vec::new();
        let mut left = Vec::new();
        for (id, (function, facts)) in program.functions.iter().zip(&facts).enumerate() {
            places.pairs(id, function, facts, &mut pairs);
            left.extend(
                facts
                    .read
                    .iter()
                    .filter_map(|local| places.local(id, *local)),
            );
            if facts.is_closure_read {
                left.extend(places.closure(id));
            }
        }
        let needs = Needs::of(places.count, &pairs);
        let mut read = Self {
            is_read: vec![false; places.count],
            places,
        };
        read.spread(left, &needs);
        if let Some(Forgotten(position)) = forgotten {
            read.forget(program, position);
        }
        read
    }

    fn spread(&mut self, mut left: Vec<Place>, needs: &Needs) {
        while let Some(place) = left.pop() {
            if let Some(is_read @ false) = self.is_read.get_mut(place) {
                *is_read = true;
                left.extend(needs.of_place(place));
            }
        }
    }

    /// Takes one of the parameters with objects for one that nobody reads.
    fn forget(&mut self, program: &Program, position: usize) {
        let functions = program.functions.iter().enumerate();
        let places = functions.flat_map(|(id, function)| {
            let parameters = function.parameters.iter().filter(|parameter| {
                let local = function.locals.get(index(parameter.0));
                local.is_some_and(|local| local.class == Class::Object)
                    && can_be_zero(function, **parameter)
            });
            parameters.map(move |parameter| (id, *parameter))
        });
        let places = places.filter_map(|(id, parameter)| self.places.local(id, parameter));
        let mut read = places.filter(|place| self.is_read(Some(*place)));
        if let Some(place) = read.nth(position)
            && let Some(is_read) = self.is_read.get_mut(place)
        {
            *is_read = false;
        }
    }

    fn is_read(&self, place: Option<Place>) -> bool {
        let is_read = place.and_then(|place| self.is_read.get(place));
        // Something that is not known is read.
        is_read.is_none_or(|is_read| *is_read)
    }

    pub(crate) fn reads_local(&self, FunctionId(function): FunctionId, local: LocalId) -> bool {
        self.is_read(self.places.local(index(function), local))
    }

    pub(crate) fn reads_parameter(&self, FunctionId(function): FunctionId, at: usize) -> bool {
        self.is_read(self.places.parameter(index(function), at))
    }

    pub(crate) fn reads_captured(&self, FunctionId(function): FunctionId, field: u32) -> bool {
        let function = index(function);
        self.is_read(self.places.closure(function))
            || self.is_read(self.places.captured(function, field))
    }

    pub(crate) fn reads_member(&self, member: MemberId, at: usize) -> bool {
        self.is_read(self.places.member(member, at))
    }
}

impl Places {
    /// Which places a function says are read if others are.
    fn pairs(
        &self,
        id: usize,
        function: &Function,
        facts: &Facts,
        pairs: &mut Vec<(Place, Place)>,
    ) {
        let mut add = |place: Option<Place>, needed: Option<Place>| pairs.extend(place.zip(needed));
        for (name, local) in &facts.needs {
            let needed = self.local(id, *local);
            match *name {
                Name::Local(local) => add(self.local(id, local), needed),
                Name::Parameter(FunctionId(called), at) => {
                    add(self.parameter(index(called), at), needed);
                }
                Name::Captured(FunctionId(code), field) => {
                    let code = index(code);
                    add(self.closure(code), needed);
                    add(self.captured(code, field), needed);
                }
                Name::Member(member, at) => add(self.member(member, at), needed),
            }
        }
        for (local, field) in &facts.from_closure {
            add(self.local(id, *local), self.captured(id, *field));
        }
        // Whoever gets the closure of this function reads what it captured.
        for called in &facts.handed_to {
            add(self.closure(*called), self.closure(id));
            let mut field = 1;
            while let Some(own) = self.captured(id, field) {
                add(self.captured(*called, field), Some(own));
                field += 1;
            }
        }
        if let Convention::Member(member) = function.convention {
            for at in 0..function.parameters.len() {
                add(self.parameter(id, at), self.member(member, at));
            }
        }
    }
}
