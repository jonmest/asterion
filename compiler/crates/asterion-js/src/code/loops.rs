//! Loops, and what leaves them: `break`, `continue`, and `return`. Functions that end by calling
//! themselves become loops as well.
//!
//! JavaScript needs functions in places where Asterion does not, such as for the code of a `try`. Its
//! own `break` and `return` cannot leave those, so that takes an exception.

use asterion_core::{Arm, Effects, Expr, ExprId, Literal, LoopId, Pattern, Used};

use crate::code::statements;
use crate::code::statements::{Code, Target};
use crate::effects::calls::HANDLERS;
use crate::effects::waiting::{Branch, CallSite, Mode, ResumeStyle, WaitEnv};

/// What some code is inside of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Around {
    /// A function, closure, or test, and what happens to its result.
    Body(Target),
    Loop(LoopId),
    /// A function that only JavaScript needs.
    Inner,
    /// A block with deferred code.
    Cleanup,
}

/// State pushed onto the frame stack when entering an inner scope or JavaScript function.
pub(crate) struct FrameState {
    pub(crate) around: Around,
    pub(crate) mode: Mode,
    pub(crate) resume: ResumeStyle,
    pub(crate) env: WaitEnv,
}

/// Something around the code that is being written, and what the code needs from it.
#[derive(Debug)]
pub(crate) struct Frame {
    around: Around,
    /// How the code gets here.
    ways: Vec<Way>,
    mode: Mode,
    resume: ResumeStyle,
    env: WaitEnv,
}

/// Code, and what it needs from the code around it.
pub(crate) struct Written {
    pub(crate) code: String,
    ways: Vec<Way>,
}

/// How code gets to a place further out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Direct,
    /// Another loop is in between.
    Labeled,
    /// A function is in between.
    Thrown,
}

/// The object that is thrown to leave a function. Names in Asterion have no `$`, and those of
/// functions get only one.
const RETURN: &str = "$$return";

/// What leaves code.
#[derive(Debug, Clone, Copy)]
enum Jump {
    Break(LoopId),
    Continue(LoopId),
    Return(ExprId),
}

impl Jump {
    fn new(expr: &Expr) -> Option<Self> {
        if let Expr::Break(id) = expr {
            return Some(Self::Break(*id));
        }
        if let Expr::Continue(id) = expr {
            return Some(Self::Continue(*id));
        }
        if let Expr::Return(value) = expr {
            return Some(Self::Return(*value));
        }
        None
    }

    /// Whether it goes to this.
    fn ends_at(self, around: Around) -> bool {
        match self {
            Self::Break(id) | Self::Continue(id) => around == Around::Loop(id),
            Self::Return(_) => matches!(around, Around::Body(_)),
        }
    }
}

pub(crate) fn is_jump(expr: &Expr) -> bool {
    Jump::new(expr).is_some()
}

fn thrown(id: LoopId) -> String {
    format!("$$loop{}", id.0)
}

impl Written {
    /// The code of a function, which catches a `return` from further inside. `start` is the loop
    /// around all of it, if there is one.
    pub(crate) fn in_function(self, start: &str, depth: usize) -> String {
        let (space, code) = (statements::indent(depth), self.code);
        if self.ways.contains(&Way::Thrown) {
            return format!(
                "{space}const {RETURN} = {{}};\n{space}{start}try {{\n{code}{space}}} catch (error) {{\n\
                 {space}  if (error !== {RETURN}) throw error;\n\
                 {space}  return {RETURN}.value;\n{space}}}\n"
            );
        }
        if start.is_empty() {
            return code;
        }
        format!("{space}{start}{{\n{code}{space}}}\n")
    }
}

impl Code<'_> {
    /// All statements. A function that ends by calling itself becomes a loop, so that it needs no
    /// stack (EXP-30).
    pub(crate) fn body(&self, depth: usize) -> String {
        let value = self.body.value;
        let around = Around::Body(Target::Result);
        if !self.repeats() {
            let write = || self.statements(value, Target::Result, depth);
            return self.inside(around, write).in_function("", depth);
        }
        let mut written = self.inside(around, || self.statements(value, Target::Result, depth + 1));
        let mut copies = String::new();
        if let Some(changing) = &self.changing {
            let count = self.hidden_parameters.len();
            let pairs = self.kept_inputs().into_iter().zip(changing).enumerate();
            for (position, (name, value)) in pairs {
                let parameter = position.checked_sub(count);
                let parameter = parameter.and_then(|position| self.body.parameters.get(position));
                let is_mutable = parameter.is_some_and(|id| self.body.variables[*id].is_mutable);
                let word = if is_mutable { "let" } else { "const" };
                let copy = format!(
                    "{}{word} {name} = {value};\n",
                    statements::indent(depth + 1)
                );
                copies.push_str(&copy);
            }
        }
        written.code = copies + &written.code;
        let label = if written.ways.contains(&Way::Labeled) {
            "again: "
        } else {
            ""
        };
        written.in_function(&format!("{label}while (true) "), depth)
    }

    /// Whether the function calls itself as the last thing that it does.
    pub(crate) fn repeats(&self) -> bool {
        self.ends_with_itself(self.body.value)
            || self.body.expressions.iter().any(
                |(_, expr)| matches!(expr, Expr::Return(value) if self.ends_with_itself(*value)),
            )
    }

    /// Whether the innermost enclosing JavaScript function forwards `Async` waits.
    pub(crate) fn mode(&self) -> Mode {
        self.frames
            .borrow()
            .last()
            .map_or(self.body_mode, |frame| frame.mode)
    }

    /// How `resume` yields in the innermost enclosing clause.
    pub(crate) fn resume_style(&self) -> ResumeStyle {
        self.frames
            .borrow()
            .last()
            .map_or(ResumeStyle::Plain, |frame| frame.resume)
    }

    /// The waiting environment active at the innermost enclosing frame.
    pub(crate) fn env(&self) -> WaitEnv {
        self.frames
            .borrow()
            .last()
            .map_or_else(|| self.root_env.clone(), |frame| frame.env.clone())
    }

    /// Which closure branch (or function root) is active at the innermost enclosing frame.
    pub(crate) fn branch(&self) -> Branch {
        self.frames
            .borrow()
            .last()
            .map_or_else(|| self.root_env.branch(), |frame| frame.env.branch())
    }

    /// Writes code that is inside of something, keeping the current waiting mode and environment.
    pub(crate) fn inside(&self, around: Around, write: impl FnOnce() -> String) -> Written {
        self.inside_with(around, self.mode(), self.resume_style(), write)
    }

    /// Writes code that is inside of something with an explicit waiting mode and `resume` style.
    pub(crate) fn inside_with(
        &self,
        around: Around,
        mode: Mode,
        resume: ResumeStyle,
        write: impl FnOnce() -> String,
    ) -> Written {
        let state = FrameState {
            around,
            mode,
            resume,
            env: self.env(),
        };
        self.inside_env(state, write)
    }

    /// Writes code that is inside of something with an explicit mode, `resume` style, and waiting
    /// environment.
    pub(crate) fn inside_env(&self, state: FrameState, write: impl FnOnce() -> String) -> Written {
        self.frames.borrow_mut().push(Frame {
            around: state.around,
            ways: Vec::new(),
            mode: state.mode,
            resume: state.resume,
            env: state.env,
        });
        let code = write();
        let frame = self.frames.borrow_mut().pop();
        let ways = frame.map_or_else(Vec::new, |frame| frame.ways);
        Written { code, ways }
    }

    /// Finds out how to get to something around the code.
    fn way(&self, is_end: impl Fn(Around) -> bool) -> Way {
        let mut way = Way::Direct;
        let mut frames = self.frames.borrow_mut();
        for frame in frames.iter_mut().rev() {
            if is_end(frame.around) {
                frame.ways.push(way);
                break;
            }
            way = match frame.around {
                Around::Inner => Way::Thrown,
                Around::Loop(_) if way == Way::Direct => Way::Labeled,
                Around::Loop(_) | Around::Body(_) | Around::Cleanup => way,
            };
        }
        way
    }

    pub(crate) fn loop_(&self, id: LoopId, body: ExprId, depth: usize) -> String {
        let (condition, body) = match self.condition(id, body) {
            Some((condition, body)) => (self.expr(condition, depth), body),
            None => ("true".to_owned(), body),
        };
        let write = || self.statements(body, Target::Ignored, depth + 1);
        self.counted_loop(id, &condition, depth, write)
    }

    /// Writes a loop with a condition that is already JavaScript text.
    pub(crate) fn counted_loop(
        &self,
        id: LoopId,
        condition: &str,
        depth: usize,
        write: impl FnOnce() -> String,
    ) -> String {
        let space = statements::indent(depth);
        let written = self.inside(Around::Loop(id), write);
        let label = if written.ways.contains(&Way::Labeled) {
            format!("loop{}: ", id.0)
        } else {
            String::new()
        };
        let (start, code) = (format!("{label}while ({condition})"), written.code);
        if !written.ways.contains(&Way::Thrown) {
            return format!("{space}{start} {{\n{code}{space}}}\n");
        }
        let thrown = thrown(id);
        format!(
            "{space}const {thrown} = {{ next: {{}} }};\n{space}{start} try {{\n{code}{space}}} catch (error) {{\n\
             {space}  if (error === {thrown}) break;\n\
             {space}  if (error !== {thrown}.next) throw error;\n{space}}}\n"
        )
    }

    /// The condition of a loop, and what it repeats, if it starts with a condition.
    fn condition(&self, id: LoopId, body: ExprId) -> Option<(ExprId, ExprId)> {
        let Expr::Match { value, arms } = &self.body.expressions[body] else {
            return None;
        };
        let [
            Arm {
                pattern,
                value: then,
                ..
            },
            Arm { value: end, .. },
        ] = arms[..]
        else {
            return None;
        };
        let is_condition = self.body.patterns[pattern] == Pattern::Literal(Literal::Bool(true))
            && self.body.expressions[end] == Expr::Break(id);
        is_condition.then_some((*value, then))
    }

    /// `break`, `continue`, or `return` as a statement.
    pub(crate) fn jump(&self, id: ExprId, depth: usize) -> String {
        let space = statements::indent(depth);
        let Some(jump) = Jump::new(&self.body.expressions[id]) else {
            return String::new();
        };
        let way = self.way(|around| jump.ends_at(around));
        if way == Way::Thrown {
            return format!("{space}{};\n", self.throw(id, depth));
        }
        let (word, around) = match jump {
            Jump::Break(around) => ("break", around),
            Jump::Continue(around) => ("continue", around),
            Jump::Return(value) => return self.statements(value, self.result(), depth),
        };
        match way {
            Way::Labeled => format!("{space}{word} loop{};\n", around.0),
            Way::Direct | Way::Thrown => format!("{space}{word};\n"),
        }
    }

    /// What happens to the result of the function or closure around the code.
    fn result(&self) -> Target {
        for frame in self.frames.borrow().iter().rev() {
            match frame.around {
                Around::Body(target) => return target,
                // Calling the same function again is not the last thing that happens (EXP-38).
                Around::Cleanup => return Target::Block,
                Around::Loop(_) | Around::Inner => {}
            }
        }
        Target::Block
    }

    /// `break`, `continue`, or `return` in the middle of an expression, or in a function that only
    /// JavaScript needs.
    pub(crate) fn throw(&self, id: ExprId, depth: usize) -> String {
        let Some(jump) = Jump::new(&self.body.expressions[id]) else {
            return String::new();
        };
        let mut frames = self.frames.borrow_mut();
        let mut around = frames.iter_mut().rev();
        if let Some(frame) = around.find(|frame| jump.ends_at(frame.around)) {
            frame.ways.push(Way::Thrown);
        }
        drop(frames);
        match jump {
            Jump::Break(id) => format!("$.leave({})", thrown(id)),
            Jump::Continue(id) => format!("$.leave({}.next)", thrown(id)),
            Jump::Return(value) => format!("$.leave({RETURN}, {})", self.expr(value, depth)),
        }
    }

    /// Whether this is the exact version of the function that contains the code. Through a trait,
    /// it could be another one.
    pub(crate) fn is_itself(&self, used: &Used, effects: &Effects) -> bool {
        let env = self.env();
        let site = CallSite {
            body: self.body,
            effects,
            env: &env,
        };
        Some(used.function) == self.own
            && used.member.is_none()
            && effects.handlers.is_empty()
            && self.shared.waiting.call_waiting(used, site) == self.waiting
    }

    /// Whether calling the same function again is the last thing that can happen.
    pub(crate) fn ends_with_itself(&self, id: ExprId) -> bool {
        match &self.body.expressions[id] {
            // Deferred code still has to run after the call (EXP-38).
            Expr::Block { value, .. } => {
                self.deferred.get(&id).is_none() && self.ends_with_itself(*value)
            }
            Expr::Match { arms, .. } => arms.iter().any(|arm| self.ends_with_itself(arm.value)),
            Expr::Call { used, effects, .. } => self.is_itself(used, effects),
            Expr::Return(value) => self.ends_with_itself(*value),
            Expr::Literal(_)
            | Expr::Variable(_)
            | Expr::Apply { .. }
            | Expr::Function(_)
            | Expr::Value(_)
            | Expr::Closure { .. }
            | Expr::Tuple(_)
            | Expr::Create { .. }
            | Expr::Array { .. }
            | Expr::List { .. }
            | Expr::Wrap { .. }
            | Expr::Element { .. }
            | Expr::Field { .. }
            | Expr::Arithmetic { .. }
            | Expr::Negate { .. }
            | Expr::Compare { .. }
            | Expr::Not(_)
            | Expr::Text { .. }
            | Expr::BuiltIn { .. }
            | Expr::Join(_)
            | Expr::Perform { .. }
            | Expr::Handle { .. }
            | Expr::Resume(_)
            | Expr::Defer(_)
            | Expr::Try { .. }
            | Expr::Assign { .. }
            | Expr::Loop { .. }
            | Expr::Break(_)
            | Expr::Continue(_)
            | Expr::Panic(_) => false,
        }
    }

    /// Starts the function again with other arguments.
    pub(crate) fn repeat(
        &self,
        hidden: Vec<String>,
        arguments: &[ExprId],
        effects: &Effects,
        depth: usize,
    ) -> String {
        let space = statements::indent(depth);
        let mut names = self.inputs();
        let is_same = hidden == self.hidden_parameters;
        let mut values = hidden;
        if is_same {
            names.drain(..values.len());
            values.clear();
        }
        values.extend(arguments.iter().map(|id| self.expr(*id, depth)));
        // With the same types, the next round also has the same handlers.
        if !is_same && !effects.row.is_pure() {
            names.push(HANDLERS);
            values.push(self.handlers(effects));
        }
        let again = match self.way(|frame| matches!(frame, Around::Body(_))) {
            Way::Labeled => "continue again",
            Way::Direct | Way::Thrown => "continue",
        };
        let (names, count, values) = (names.join(", "), values.len(), values.join(", "));
        match count {
            0 => format!("{space}{again};\n"),
            1 => format!("{space}{names} = {values};\n{space}{again};\n"),
            _ => format!("{space}[{names}] = [{values}];\n{space}{again};\n"),
        }
    }
}
