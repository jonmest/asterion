namespace CoreAsterion

/-! ## 1. Modes & Effect Rows -/

inductive Locality where
  | global
  | local
  deriving DecidableEq, Repr

inductive Uniqueness where
  | aliased
  | unique
  deriving DecidableEq, Repr

/-- How often a value may be used [MODE-21]. Ordinary values are `many`; `once` values
    may be used at most once, and may always be left unused. -/
inductive Count where
  | many
  | once
  deriving DecidableEq, Repr

structure Mode where
  loc : Locality
  unq : Uniqueness
  cnt : Count
  deriving DecidableEq, Repr

def Mode.default : Mode := ⟨.global, .aliased, .many⟩

/-- Mode subtyping (weakening) [MODE-17]: `global` ≤ `local`, `unique` ≤ `aliased`, and an
    ordinary value may stand in for a `once` one. `once` never weakens to `many`. -/
def Locality.le : Locality → Locality → Bool
  | .global, _      => true
  | .local,  .local => true
  | .local,  .global => false

def Uniqueness.le : Uniqueness → Uniqueness → Bool
  | .unique,  _        => true
  | .aliased, .aliased => true
  | .aliased, .unique  => false

def Count.le : Count → Count → Bool
  | .many, _     => true
  | .once, .once => true
  | .once, .many => false

def Mode.le (m₁ m₂ : Mode) : Prop :=
  m₁.loc.le m₂.loc ∧ m₁.unq.le m₂.unq ∧ m₁.cnt.le m₂.cnt

/-- Values that must not be duplicated: `unique` ones and `once` ones. -/
def Mode.affine (m : Mode) : Bool := m.unq == .unique || m.cnt == .once

abbrev EffName := String
abbrev OpName  := String

structure Eff where
  name : EffName
  deriving DecidableEq, Repr

abbrev EffRow := List Eff

def EffRow.sub (e₁ e₂ : EffRow) : Prop :=
  ∀ eff, eff ∈ e₁ → eff ∈ e₂

def EffRow.remove (e : EffRow) (target : EffName) : EffRow :=
  e.filter (fun eff => eff.name != target)

/-! ## 2. Types & Mode Crossing -/

inductive Ty where
  | unit
  | bool
  | i32
  | prod (a b : Ty)
  | sum  (a b : Ty)
  | fn   (argMode : Mode) (argTy : Ty) (retMode : Mode) (retTy : Ty) (eff : EffRow)
  | res               -- a resource that may be used at most once; only made by `tok`
  | buf               -- data living in a block's own memory; only reachable through `ref`
  deriving Repr

/-- Mode crossing [MODE-18]: pure scalars cross every mode. -/
def Ty.crossesMode : Ty → Bool
  | .unit     => true
  | .bool     => true
  | .i32      => true
  | .prod a b => a.crossesMode && b.crossesMode
  | .sum  a b => a.crossesMode && b.crossesMode
  | .fn ..    => false
  | .res      => false
  | .buf      => false

/-- Effect signature environment: maps an effect to its operation's `(argTy, retTy)`.
    Core Asterion has one operation per effect: multi-operation effects desugar to a
    single operation over a sum of payloads, so `OpName` in `perform` is only a label. -/
abbrev EffSig := EffName → Option (Ty × Ty)

/-! ## 3. Core Expressions (de Bruijn Indexed) -/

inductive Expr where
  | var     (idx : Nat)
  | unitVal
  | boolVal (b : Bool)
  | i32Val  (n : Int)
  | ref     (addr : Nat)  -- reference into the memory of an enclosing `region` [MODE-07]
  | tok     (id : Nat)    -- a once-only resource with an identity, to observe duplication
  | lam     (argMode : Mode) (argTy : Ty) (body : Expr)
  | app     (f arg : Expr)
  | letIn   (bindMode : Mode) (rhs body : Expr)
  | pair    (fst snd : Expr)
  | letPair (scrut body : Expr)
  | inl     (val : Expr) (rightTy : Ty)
  | inr     (val : Expr) (leftTy : Ty)
  | case    (scrut leftBranch rightBranch : Expr)
  | region  (body : Expr)                                       -- Lexical frame for `local` [MODE-04]
  | perform (eff : Eff) (op : OpName) (arg : Expr)              -- [EFF-03]
  | handle  (eff : Eff) (body opClause retClause : Expr)        -- [EFF-11]
  deriving Repr

/-- `e.occurs k`: de Bruijn variable `k` occurs free in `e`. -/
def Expr.occurs (k : Nat) : Expr → Bool
  | .var i => i == k
  | .unitVal | .boolVal _ | .i32Val _ | .ref _ | .tok _ => false
  | .lam _ _ b => b.occurs (k + 1)
  | .app f a => f.occurs k || a.occurs k
  | .letIn _ r b => r.occurs k || b.occurs (k + 1)
  | .pair a b => a.occurs k || b.occurs k
  | .letPair s b => s.occurs k || b.occurs (k + 2)
  | .inl v _ | .inr v _ => v.occurs k
  | .case s l r => s.occurs k || l.occurs (k + 1) || r.occurs (k + 1)
  | .region b => b.occurs k
  | .perform _ _ a => a.occurs k
  | .handle _ b o r => b.occurs k || o.occurs (k + 2) || r.occurs (k + 1)

/-- Leaves whose movement the safety theorems track. -/
inductive Mark where
  | ref
  | tok
  deriving DecidableEq

/-- `e` contains a leaf of kind `q` at any depth (including under binders, so this also sees
    what closures and captured continuations hold). -/
def Expr.has (q : Mark) : Expr → Bool
  | .ref _ => q == .ref
  | .tok _ => q == .tok
  | .var _ | .unitVal | .boolVal _ | .i32Val _ => false
  | .lam _ _ b => b.has q
  | .app f a => f.has q || a.has q
  | .letIn _ r b => r.has q || b.has q
  | .pair a b => a.has q || b.has q
  | .letPair s b => s.has q || b.has q
  | .inl v _ | .inr v _ => v.has q
  | .case s l r => s.has q || l.has q || r.has q
  | .region b => b.has q
  | .perform _ _ a => a.has q
  | .handle _ b o r => b.has q || o.has q || r.has q

end CoreAsterion
