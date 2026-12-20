//! Finds which expressions in a body emit `yield*` and which local handlers wait (EFF-26).

use asterion_core::{Body, BuiltIn, Effects, Expr, ExprId, Handler, Return, Ty, Used, VariableId};
use asterion_span::{ItemId, UnorderedSet};

use crate::effects::handlers;
use crate::effects::index::WaitingIndex;
use crate::effects::waiting::{
    Branch, CallSite, ClosureKind, Mode, ValueWaiting, WaitEnv, Waiting, WaitingPlan,
};

/// A function or trait function copy discovered while scanning a body.
pub(crate) struct FunctionCopy {
    pub(crate) id: ItemId,
    pub(crate) waiting: Waiting,
}

/// Reachability facts collected during a single body scan for the planner.
#[derive(Default)]
pub(crate) struct Recorded {
    pub(crate) functions: Vec<FunctionCopy>,
    pub(crate) traits: Vec<FunctionCopy>,
    pub(crate) handled: Vec<ItemId>,
}

/// Which expressions in a body emit `yield*` and which `handle`s wait, per closure branch.
#[derive(Debug, Default)]
pub(crate) struct Yields {
    yielding: UnorderedSet<(ExprId, Branch)>,
    waiting_handles: UnorderedSet<(ExprId, Branch)>,
    waiting_handlers: UnorderedSet<(VariableId, Branch)>,
}

impl Yields {
    /// Computes yielding expressions and waiting handlers for `body` under `plan`.
    pub(crate) fn new(body: &Body, env: &WaitEnv, mode: Mode, plan: &WaitingPlan) -> Self {
        let Some(index) = plan.index() else {
            return Self::default();
        };
        Self::analyze(body, env, mode, index, None)
    }

    /// Runs the shared top-down analysis, optionally recording reachable copies into `recorded`.
    pub(crate) fn analyze(
        body: &Body,
        env: &WaitEnv,
        mode: Mode,
        index: &WaitingIndex,
        recorded: Option<&mut Recorded>,
    ) -> Self {
        let mut analyzer = Analyzer {
            body,
            index,
            yields: Self::default(),
            seen_closures: UnorderedSet::default(),
            recorded,
        };
        let _ = analyzer.visit(body.value, env, mode);
        analyzer.yields
    }

    /// Whether `id` emits `yield*` in `branch`.
    pub(crate) fn contains(&self, id: ExprId, branch: Branch) -> bool {
        self.yielding.contains(&(id, branch))
    }

    /// `Mode::Waiting` if `id` emits `yield*` in `branch`, otherwise `Mode::Plain`.
    pub(crate) fn mode_of(&self, id: ExprId, branch: Branch) -> Mode {
        if self.contains(id, branch) {
            Mode::Waiting
        } else {
            Mode::Plain
        }
    }

    /// Whether a `handle` expression `id` uses `$.handleWaiting` in `branch`.
    pub(crate) fn handle_uses_waiting(&self, id: ExprId, branch: Branch) -> bool {
        self.waiting_handles.contains(&(id, branch))
    }

    /// Whether a local handler `variable` has at least one clause that yields in `branch`.
    pub(crate) fn is_waiting_handler(&self, variable: VariableId, branch: Branch) -> bool {
        self.waiting_handlers.contains(&(variable, branch))
    }
}

struct Analyzer<'body, 'record> {
    body: &'body Body,
    index: &'body WaitingIndex,
    yields: Yields,
    seen_closures: UnorderedSet<(ExprId, Branch)>,
    recorded: Option<&'record mut Recorded>,
}

#[derive(Clone, Copy)]
struct HandleParts<'body> {
    id: ExprId,
    handlers: &'body [Handler],
    value: ExprId,
    on_return: Option<Return>,
}

#[derive(Clone, Copy)]
struct Scan<'body> {
    env: &'body WaitEnv,
    mode: Mode,
}

impl Analyzer<'_, '_> {
    fn visit(&mut self, id: ExprId, env: &WaitEnv, mode: Mode) -> bool {
        let expr = &self.body.expressions[id];
        let yields = if let Expr::Closure { effects, value, .. } = expr {
            self.visit_closure(id, effects, *value, env);
            false
        } else if let Expr::Handle {
            handlers,
            value,
            on_return,
            ..
        } = expr
        {
            let parts = HandleParts {
                id,
                handlers,
                value: *value,
                on_return: *on_return,
            };
            self.visit_handle(parts, env, mode)
        } else if let Expr::Try { value, .. } = expr {
            self.visit(*value, env, mode)
        } else if let Expr::Call {
            used,
            arguments,
            effects,
        } = expr
        {
            self.visit_call(used, arguments, effects, Scan { env, mode })
        } else if let Expr::Apply {
            function,
            arguments,
            effects,
        } = expr
        {
            self.visit_apply(*function, arguments, effects, Scan { env, mode })
        } else if let Expr::Perform {
            arguments, effects, ..
        } = expr
        {
            self.visit_perform(arguments, effects, env, mode)
        } else if let Expr::BuiltIn {
            function,
            arguments,
            effects,
        } = expr
        {
            self.visit_built_in(*function, arguments, effects, Scan { env, mode })
        } else if let Expr::Function(used) = expr {
            self.record_function(used, env);
            false
        } else {
            self.visit_all(&handlers::parts(expr), env, mode)
        };
        if yields {
            self.yields.yielding.insert((id, env.branch()));
        }
        yields
    }

    fn visit_apply(
        &mut self,
        function: ExprId,
        arguments: &[ExprId],
        effects: &Effects,
        scan: Scan<'_>,
    ) -> bool {
        let fn_yields = self.visit(function, scan.env, scan.mode);
        let args_yield = self.visit_all(arguments, scan.env, scan.mode);
        let site = CallSite {
            body: self.body,
            effects,
            env: scan.env,
        };
        self.index.effect_is_now(&effects.row, site) || fn_yields || args_yield
    }

    fn visit_all(&mut self, ids: &[ExprId], env: &WaitEnv, mode: Mode) -> bool {
        let mut yields = false;
        for id in ids {
            yields |= self.visit(*id, env, mode);
        }
        yields
    }

    fn visit_closure(&mut self, id: ExprId, effects: &Ty, value: ExprId, env: &WaitEnv) {
        let kind = self.index.closure_kind(effects, env);
        if matches!(kind, ClosureKind::Plain | ClosureKind::Dual)
            && self.seen_closures.insert((id, Branch::Plain))
        {
            let plain = env.closure_plain();
            let _ = self.visit(value, &plain, Mode::Plain);
        }
        if matches!(kind, ClosureKind::Dual | ClosureKind::Waiting)
            && self.seen_closures.insert((id, Branch::Waiting))
        {
            let waiting = env.closure_waiting(effects, self.index);
            let _ = self.visit(value, &waiting, Mode::Waiting);
        }
    }

    fn visit_handle(&mut self, parts: HandleParts<'_>, env: &WaitEnv, mode: Mode) -> bool {
        let branch = env.branch();
        let mut body_env = env.clone();
        let mut any_clause = false;
        let mut any_waiting_or_async = false;
        for handler in parts.handlers {
            let mut handler_waits = false;
            for clause in &handler.clauses {
                if self.visit(clause.value, env, mode) {
                    handler_waits = true;
                    any_clause = true;
                }
            }
            let ty = &self.body.variables[handler.variable].ty;
            if handler_waits {
                self.yields
                    .waiting_handlers
                    .insert((handler.variable, branch));
                body_env.add_waiting_handler(handler.variable);
                any_waiting_or_async = true;
                if let Some(recorded) = self.recorded.as_deref_mut()
                    && let Ty::Effect { id, .. } = ty
                {
                    recorded.handled.push(*id);
                }
            }
            if self.index.is_async_effect(ty) {
                any_waiting_or_async = true;
            }
        }
        let body_mode = if any_waiting_or_async {
            Mode::Waiting
        } else {
            mode
        };
        let body_yields = self.visit(parts.value, &body_env, body_mode);
        let finish_yields = parts
            .on_return
            .is_some_and(|ret| self.visit(ret.value, env, mode));
        let uses_waiting = body_yields || any_clause || finish_yields;
        if uses_waiting {
            self.yields.waiting_handles.insert((parts.id, branch));
        }
        mode.is_waiting() && uses_waiting
    }

    fn visit_call(
        &mut self,
        used: &Used,
        arguments: &[ExprId],
        effects: &Effects,
        scan: Scan<'_>,
    ) -> bool {
        let args_yield = self.visit_all(arguments, scan.env, scan.mode);
        let site = CallSite {
            body: self.body,
            effects,
            env: scan.env,
        };
        let callee = self.index.call_waiting(used, site);
        let yields = self.index.call_yields(used, &callee, site) || args_yield;
        if let Some(recorded) = self.recorded.as_deref_mut() {
            push_used(used, callee, recorded);
        }
        yields
    }

    fn visit_built_in(
        &mut self,
        function: BuiltIn,
        arguments: &[ExprId],
        effects: &Effects,
        scan: Scan<'_>,
    ) -> bool {
        let args_yield = self.visit_all(arguments, scan.env, scan.mode);
        if !function.has_effects() {
            return args_yield;
        }
        let site = CallSite {
            body: self.body,
            effects,
            env: scan.env,
        };
        self.index.effect_is_now(&effects.row, site) || args_yield
    }

    fn visit_perform(
        &mut self,
        arguments: &[ExprId],
        effects: &Effects,
        env: &WaitEnv,
        mode: Mode,
    ) -> bool {
        let args_yield = self.visit_all(arguments, env, mode);
        let site = CallSite {
            body: self.body,
            effects,
            env,
        };
        self.index.effect_is_now(&effects.row, site) || args_yield
    }

    fn record_function(&mut self, used: &Used, env: &WaitEnv) {
        let Some(recorded) = self.recorded.as_deref_mut() else {
            return;
        };
        match self.index.value_waiting(used, env) {
            ValueWaiting::One(waiting) => push_used(used, waiting, recorded),
            ValueWaiting::Pair { plain, waiting } => {
                let needs_waiting = plain != waiting && self.index.may_wait(used, &waiting);
                push_used(used, plain, recorded);
                if needs_waiting {
                    push_used(used, waiting, recorded);
                }
            }
        }
    }
}

fn push_used(used: &Used, waiting: Waiting, recorded: &mut Recorded) {
    let copy = FunctionCopy {
        id: used.function,
        waiting,
    };
    if used.member.is_some() {
        recorded.traits.push(copy);
    } else {
        recorded.functions.push(copy);
    }
}
