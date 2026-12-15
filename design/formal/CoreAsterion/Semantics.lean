import CoreAsterion.Syntax

namespace CoreAsterion

/-! ## 1. Values -/

inductive IsValue : Expr → Prop where
  | unit  : IsValue .unitVal
  | bool  : IsValue (.boolVal b)
  | i32   : IsValue (.i32Val n)
  | ref   : IsValue (.ref a)
  | tok   : IsValue (.tok a)
  | lam   : IsValue (.lam m ty body)
  | pair  : IsValue v₁ → IsValue v₂ → IsValue (.pair v₁ v₂)
  | inl   : IsValue v → IsValue (.inl v ty)
  | inr   : IsValue v → IsValue (.inr v ty)

/-! ## 2. de Bruijn Shifting & Substitution -/

/-- Shift free variables `≥ cutoff` by `delta`. -/
def Expr.shift (delta cutoff : Nat) : Expr → Expr
  | .var idx => if idx >= cutoff then .var (idx + delta) else .var idx
  | .unitVal => .unitVal
  | .boolVal b => .boolVal b
  | .i32Val n => .i32Val n
  | .ref a => .ref a
  | .tok a => .tok a
  | .lam m ty body => .lam m ty (body.shift delta (cutoff + 1))
  | .app f arg => .app (f.shift delta cutoff) (arg.shift delta cutoff)
  | .letIn m rhs body => .letIn m (rhs.shift delta cutoff) (body.shift delta (cutoff + 1))
  | .pair a b => .pair (a.shift delta cutoff) (b.shift delta cutoff)
  | .letPair s b => .letPair (s.shift delta cutoff) (b.shift delta (cutoff + 2))
  | .inl v ty => .inl (v.shift delta cutoff) ty
  | .inr v ty => .inr (v.shift delta cutoff) ty
  | .case s l r =>
      .case (s.shift delta cutoff) (l.shift delta (cutoff + 1)) (r.shift delta (cutoff + 1))
  | .region b => .region (b.shift delta cutoff)
  | .perform eff op arg => .perform eff op (arg.shift delta cutoff)
  | .handle eff b opC retC =>
      .handle eff (b.shift delta cutoff)
        (opC.shift delta (cutoff + 2))
        (retC.shift delta (cutoff + 1))

/-- `e.subst target sub`: replace variable `target` in `e` with `sub` and remove that binder
    (variables above `target` are decremented). `sub` lives in the context *after*
    removal, so it is shifted when going under binders. -/
def Expr.subst : Expr → (target : Nat) → (sub : Expr) → Expr
  | .var idx, target, sub =>
      if idx == target then sub
      else if idx > target then .var (idx - 1)
      else .var idx
  | .unitVal, _, _ => .unitVal
  | .boolVal b, _, _ => .boolVal b
  | .i32Val n, _, _ => .i32Val n
  | .ref a, _, _ => .ref a
  | .tok a, _, _ => .tok a
  | .lam m ty body, target, sub => .lam m ty (body.subst (target + 1) (sub.shift 1 0))
  | .app f arg, target, sub => .app (f.subst target sub) (arg.subst target sub)
  | .letIn m rhs body, target, sub =>
      .letIn m (rhs.subst target sub) (body.subst (target + 1) (sub.shift 1 0))
  | .pair a b, target, sub => .pair (a.subst target sub) (b.subst target sub)
  | .letPair s b, target, sub =>
      .letPair (s.subst target sub) (b.subst (target + 2) (sub.shift 2 0))
  | .inl v ty, target, sub => .inl (v.subst target sub) ty
  | .inr v ty, target, sub => .inr (v.subst target sub) ty
  | .case s l r, target, sub =>
      .case (s.subst target sub)
        (l.subst (target + 1) (sub.shift 1 0))
        (r.subst (target + 1) (sub.shift 1 0))
  | .region b, target, sub => .region (b.subst target sub)
  | .perform eff op arg, target, sub => .perform eff op (arg.subst target sub)
  | .handle eff b opC retC, target, sub =>
      .handle eff (b.subst target sub)
        (opC.subst (target + 2) (sub.shift 2 0))
        (retC.subst (target + 1) (sub.shift 1 0))

/-! ## 3. Evaluation Contexts (Left-to-Right [EXP-03]) -/

inductive EvalCtx where
  | hole
  | appL     (ctx : EvalCtx) (arg : Expr)
  | appR     (fVal : Expr) (ctx : EvalCtx)
  | letRhs   (m : Mode) (ctx : EvalCtx) (body : Expr)
  | pairL    (ctx : EvalCtx) (snd : Expr)
  | pairR    (fstVal : Expr) (ctx : EvalCtx)
  | letPairS (ctx : EvalCtx) (body : Expr)
  | inl      (ctx : EvalCtx) (ty : Ty)
  | inr      (ctx : EvalCtx) (ty : Ty)
  | caseS    (ctx : EvalCtx) (l r : Expr)
  | region   (ctx : EvalCtx)
  | perform  (eff : Eff) (op : OpName) (ctx : EvalCtx)
  | handle   (eff : Eff) (ctx : EvalCtx) (opC retC : Expr)

def EvalCtx.plug (e : Expr) : EvalCtx → Expr
  | .hole => e
  | .appL c arg => .app (c.plug e) arg
  | .appR f c => .app f (c.plug e)
  | .letRhs m c b => .letIn m (c.plug e) b
  | .pairL c snd => .pair (c.plug e) snd
  | .pairR fst c => .pair fst (c.plug e)
  | .letPairS c b => .letPair (c.plug e) b
  | .inl c ty => .inl (c.plug e) ty
  | .inr c ty => .inr (c.plug e) ty
  | .caseS c l r => .case (c.plug e) l r
  | .region c => .region (c.plug e)
  | .perform eff op c => .perform eff op (c.plug e)
  | .handle eff c opC retC => .handle eff (c.plug e) opC retC

/-- Shift the free variables of every expression stored in the context.
    The hole is never under a binder; sibling sub-terms are shifted at their own depth. -/
def EvalCtx.shift (delta cutoff : Nat) : EvalCtx → EvalCtx
  | .hole => .hole
  | .appL c arg => .appL (c.shift delta cutoff) (arg.shift delta cutoff)
  | .appR f c => .appR (f.shift delta cutoff) (c.shift delta cutoff)
  | .letRhs m c b => .letRhs m (c.shift delta cutoff) (b.shift delta (cutoff + 1))
  | .pairL c snd => .pairL (c.shift delta cutoff) (snd.shift delta cutoff)
  | .pairR fst c => .pairR (fst.shift delta cutoff) (c.shift delta cutoff)
  | .letPairS c b => .letPairS (c.shift delta cutoff) (b.shift delta (cutoff + 2))
  | .inl c ty => .inl (c.shift delta cutoff) ty
  | .inr c ty => .inr (c.shift delta cutoff) ty
  | .caseS c l r =>
      .caseS (c.shift delta cutoff) (l.shift delta (cutoff + 1)) (r.shift delta (cutoff + 1))
  | .region c => .region (c.shift delta cutoff)
  | .perform eff op c => .perform eff op (c.shift delta cutoff)
  | .handle eff c opC retC =>
      .handle eff (c.shift delta cutoff) (opC.shift delta (cutoff + 2)) (retC.shift delta (cutoff + 1))

/-- True if `ctx` does not contain a handler for `effName` (nearest-enclosing-handler rule). -/
def EvalCtx.freeOf (effName : EffName) : EvalCtx → Prop
  | .hole => True
  | .appL c _ | .appR _ c | .letRhs _ c _ | .pairL c _ | .pairR _ c | .letPairS c _
  | .inl c _ | .inr c _ | .caseS c _ _ | .region c | .perform _ _ c => c.freeOf effName
  | .handle eff c _ _ => eff.name ≠ effName ∧ c.freeOf effName

/-- The one-shot continuation captured by `handlePerform`: `ctx` re-wrapped in the same
    (deep) handler, abstracted over the operation's result. Everything placed under the
    new binder is shifted by 1 (clauses at their own binder depth). -/
def resumeCont (eff : Eff) (ctx : EvalCtx) (opC retC : Expr) (retTy : Ty) : Expr :=
  .lam Mode.default retTy
    (.handle eff ((ctx.shift 1 0).plug (.var 0)) (opC.shift 1 2) (retC.shift 1 1))

/-! ## 4. Small-Step Operational Semantics -/

/-- Small-step reduction. Parameterised by the effect signature so that `handlePerform`
    annotates the captured continuation with the operation's declared result type. -/
inductive Step (Sig : EffSig) : Expr → Expr → Prop where
  | beta {m ty body v} :
      IsValue v →
      Step Sig (.app (.lam m ty body) v) (body.subst 0 v)

  | letVal {m v body} :
      IsValue v →
      Step Sig (.letIn m v body) (body.subst 0 v)

  /-- `letPair` binds `fst` at idx 1 and `snd` at idx 0. -/
  | letPairVal {v₁ v₂ body} :
      IsValue v₁ → IsValue v₂ →
      Step Sig (.letPair (.pair v₁ v₂) body) ((body.subst 1 (v₁.shift 1 0)).subst 0 v₂)

  | caseInl {v ty l r} :
      IsValue v →
      Step Sig (.case (.inl v ty) l r) (l.subst 0 v)

  | caseInr {v ty l r} :
      IsValue v →
      Step Sig (.case (.inr v ty) l r) (r.subst 0 v)

  | regionVal {v} :
      IsValue v →
      Step Sig (.region v) v

  | handleRet {eff v opC retC} :
      IsValue v →
      Step Sig (.handle eff v opC retC) (retC.subst 0 v)

  /-- Deep handler reduction: the nearest handler whose effect has the same *name* as the
      performed one catches it. Instantiates `opC` with `arg := v` (idx 1) and
      `resume := resumeCont …` (idx 0), typed at the signature's result type. -/
  | handlePerform {eff eff' : Eff} {op v} {ctx : EvalCtx} {opC retC argTy retTy} :
      IsValue v →
      eff'.name = eff.name →
      ctx.freeOf eff.name →
      Sig eff.name = some (argTy, retTy) →
      Step Sig (.handle eff (ctx.plug (.perform eff' op v)) opC retC)
           ((opC.subst 1 (v.shift 1 0)).subst 0 (resumeCont eff ctx opC retC retTy))

  | cong {ctx : EvalCtx} {e e'} :
      Step Sig e e' →
      Step Sig (ctx.plug e) (ctx.plug e')

end CoreAsterion
