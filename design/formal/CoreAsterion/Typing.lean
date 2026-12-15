import CoreAsterion.Syntax

namespace CoreAsterion

/-! ## 4. Typing Context & Resource Splitting -/

/-- Each context slot is either available (`some (mode, ty)`) or already consumed (`none`).
    Keeping consumed slots as `none` preserves de Bruijn indices cleanly. -/
abbrev Entry := Option (Mode × Ty)
abbrev Ctx   := List Entry

/-- Context split `Γ = Γ₁ ⋈ Γ₂`: `unique` and `once` bindings go to at most one side, so
    they cannot be duplicated. Any binding may be left unused. -/
inductive CtxSplit : Ctx → Ctx → Ctx → Prop where
  | nil : CtxSplit [] [] []
  | none {Γ Γ₁ Γ₂} :
      CtxSplit Γ Γ₁ Γ₂ →
      CtxSplit (none :: Γ) (none :: Γ₁) (none :: Γ₂)
  | share {Γ Γ₁ Γ₂ m τ} :
      m.affine = false →
      CtxSplit Γ Γ₁ Γ₂ →
      CtxSplit (some (m, τ) :: Γ) (some (m, τ) :: Γ₁) (some (m, τ) :: Γ₂)
  | left {Γ Γ₁ Γ₂ m τ} :
      CtxSplit Γ Γ₁ Γ₂ →
      CtxSplit (some (m, τ) :: Γ) (some (m, τ) :: Γ₁) (none :: Γ₂)
  | right {Γ Γ₁ Γ₂ m τ} :
      CtxSplit Γ Γ₁ Γ₂ →
      CtxSplit (some (m, τ) :: Γ) (none :: Γ₁) (some (m, τ) :: Γ₂)

/-- Mode of a handler's `resume`: always `once` [EFF-14]. Its locality `ℓ` follows the closure
    rule [EFF-27]: `local` when the paused code uses anything `local`, otherwise free to be
    `global`. -/
def resumeMode (ℓ : Locality) : Mode := ⟨ℓ, .unique, .once⟩

/-! ## 5. Static Semantics: `HasType Sig Γ e m τ E` -/

inductive HasType (Sig : EffSig) : Ctx → Expr → Mode → Ty → EffRow → Prop where
  | tVar {Γ x m τ} :
      Γ[x]? = some (some (m, τ)) →
      HasType Sig Γ (.var x) m τ []

  | tUnit {Γ} :
      HasType Sig Γ .unitVal Mode.default .unit []

  | tBool {Γ b} :
      HasType Sig Γ (.boolVal b) Mode.default .bool []

  | tI32 {Γ n} :
      HasType Sig Γ (.i32Val n) Mode.default .i32 []

  /-- A reference into block memory is always `local` [MODE-04]. -/
  | tRef {Γ a} :
      HasType Sig Γ (.ref a) ⟨.local, .aliased, .many⟩ .buf []

  /-- A once-only resource. -/
  | tTok {Γ n} :
      HasType Sig Γ (.tok n) ⟨.global, .aliased, .once⟩ .res []

  /-- Subtyping / Weakening on modes and effect rows [MODE-17], [EFF-09]. -/
  | tSub {Γ e m₁ m₂ τ E₁ E₂} :
      HasType Sig Γ e m₁ τ E₁ →
      Mode.le m₁ m₂ →
      EffRow.sub E₁ E₂ →
      HasType Sig Γ e m₂ τ E₂

  /-- Mode crossing for pure scalars [MODE-18], [MODE-19]. -/
  | tCross {Γ e m₁ m₂ τ E} :
      HasType Sig Γ e m₁ τ E →
      τ.crossesMode = true →
      HasType Sig Γ e m₂ τ E

  /-- Lambda abstraction. A closure is `local` if it captures anything `local` [MODE-20], and
      `once` if it captures anything `unique` or `once` [MODE-21]. -/
  | tLam {Γ argM argT retM retT body fnM E} :
      HasType Sig (some (argM, argT) :: Γ) body retM retT E →
      (∀ i m τ, Γ[i]? = some (some (m, τ)) → body.occurs (i + 1) = true →
        m.loc.le fnM.loc = true ∧ (m.affine = true → fnM.cnt = .once)) →
      -- the same for references and resources written directly in the body
      (body.has .ref = true → fnM.loc = .local) →
      (body.has .tok = true → fnM.cnt = .once) →
      HasType Sig Γ (.lam argM argT body) fnM (.fn argM argT retM retT E) []

  /-- Function application with disjoint context splitting. -/
  | tApp {Γ Γ₁ Γ₂ f arg fnM argM argT retM retT E} :
      CtxSplit Γ Γ₁ Γ₂ →
      HasType Sig Γ₁ f fnM (.fn argM argT retM retT E) E →
      HasType Sig Γ₂ arg argM argT E →
      HasType Sig Γ (.app f arg) retM retT E

  /-- `let` binding. -/
  | tLet {Γ Γ₁ Γ₂ rhs body m₁ τ₁ m₂ τ₂ E} :
      CtxSplit Γ Γ₁ Γ₂ →
      HasType Sig Γ₁ rhs m₁ τ₁ E →
      HasType Sig (some (m₁, τ₁) :: Γ₂) body m₂ τ₂ E →
      HasType Sig Γ (.letIn m₁ rhs body) m₂ τ₂ E

  /-- Lexical region for `local` allocations [MODE-04], [MODE-05]:
      result mode MUST be `global` so no `local` reference escapes the frame. -/
  | tRegion {Γ body m τ E} :
      HasType Sig Γ body m τ E →
      m.loc = .global →
      HasType Sig Γ (.region body) m τ E

  /-- Effect invocation [EFF-03]. -/
  | tPerform {Γ eff op arg argT retT E} :
      Sig eff.name = some (argT, retT) →
      eff ∈ E →
      HasType Sig Γ arg Mode.default argT E →
      HasType Sig Γ (.perform eff op arg) Mode.default retT E

  /-- Pair construction: components use disjoint resources and share the pair's mode. -/
  | tPair {Γ Γ₁ Γ₂ a b m τa τb E} :
      CtxSplit Γ Γ₁ Γ₂ →
      HasType Sig Γ₁ a m τa E →
      HasType Sig Γ₂ b m τb E →
      HasType Sig Γ (.pair a b) m (.prod τa τb) E

  /-- Pair elimination: binds `fst` (idx 1) and `snd` (idx 0) at the scrutinee's mode. -/
  | tLetPair {Γ Γ₁ Γ₂ scrut body mS τ₁ τ₂ mRes τRes E} :
      CtxSplit Γ Γ₁ Γ₂ →
      HasType Sig Γ₁ scrut mS (.prod τ₁ τ₂) E →
      HasType Sig (some (mS, τ₂) :: some (mS, τ₁) :: Γ₂) body mRes τRes E →
      HasType Sig Γ (.letPair scrut body) mRes τRes E

  /-- Left injection; the annotation supplies the right summand. -/
  | tInl {Γ v m τL τR E} :
      HasType Sig Γ v m τL E →
      HasType Sig Γ (.inl v τR) m (.sum τL τR) E

  /-- Right injection; the annotation supplies the left summand. -/
  | tInr {Γ v m τL τR E} :
      HasType Sig Γ v m τR E →
      HasType Sig Γ (.inr v τL) m (.sum τL τR) E

  /-- Pattern matching on sums: only one branch runs, so both may use the same bindings. -/
  | tCase {Γ Γ₁ Γ₂ scrut lBranch rBranch mS τL τR mRes τRes E} :
      CtxSplit Γ Γ₁ Γ₂ →
      HasType Sig Γ₁ scrut mS (.sum τL τR) E →
      HasType Sig (some (mS, τL) :: Γ₂) lBranch mRes τRes E →
      HasType Sig (some (mS, τR) :: Γ₂) rBranch mRes τRes E →
      HasType Sig Γ (.case scrut lBranch rBranch) mRes τRes E

  /-- Effect handler [EFF-11]–[EFF-14]:
      Removes `eff` from the body's effect row.
      `opClause` binds `arg` (idx 1) and one-shot `resume` (idx 0).
      `retClause` binds the normal return value (idx 0).
      Clauses may run many times (once per operation, and the return clause as well), so they
      may not use up `unique` or `once` values from outside [EFF-29]. -/
  | tHandle {Γ Γ₁ Γ₂ eff body opClause retClause argT retT mBody τBody mRes τRes E E_out ℓ} :
      CtxSplit Γ Γ₁ Γ₂ →
      Sig eff.name = some (argT, retT) →
      E_out = EffRow.remove E eff.name →
      -- Body runs with `eff` available
      HasType Sig Γ₁ body mBody τBody E →
      -- Handler clauses share `Γ₂`
      HasType Sig (some (resumeMode ℓ, .fn Mode.default retT mRes τRes E_out) ::
                   some (Mode.default, argT) :: Γ₂)
        opClause mRes τRes E_out →
      HasType Sig (some (mBody, τBody) :: Γ₂) retClause mRes τRes E_out →
      -- `resume` is as short-lived as the shortest-lived thing the paused code uses
      (∀ i m τ, Γ[i]? = some (some (m, τ)) →
        (Expr.handle eff body opClause retClause).occurs i = true → m.loc.le ℓ = true) →
      ((Expr.handle eff body opClause retClause).has .ref = true → ℓ = .local) →
      -- clauses use up nothing from outside [EFF-29]
      (∀ i m τ, Γ[i]? = some (some (m, τ)) →
        (opClause.occurs (i + 2) || retClause.occurs (i + 1)) = true → m.affine = false) →
      (opClause.has .tok || retClause.has .tok) = false →
      HasType Sig Γ (.handle eff body opClause retClause) mRes τRes E_out

end CoreAsterion
