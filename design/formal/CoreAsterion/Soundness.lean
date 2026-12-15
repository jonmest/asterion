import CoreAsterion.Substitution

namespace CoreAsterion

/-! ## 1. Inversion & Canonical Forms -/

/-- The head constructor of a value agrees with the head constructor of its type. -/
inductive Shape : Expr → Ty → Prop where
  | unit : Shape .unitVal .unit
  | bool : Shape (.boolVal b) .bool
  | i32  : Shape (.i32Val n) .i32
  | ref  : Shape (.ref n) .buf
  | tok  : Shape (.tok n) .res
  | lam  : Shape (.lam m ty body) (.fn a b c d E)
  | pair : Shape (.pair x y) (.prod s t)
  | inl  : Shape (.inl v ty) (.sum s t)
  | inr  : Shape (.inr v ty) (.sum s t)

/-- Mode subsumption (`tSub`) and mode crossing (`tCross`) never change a value's type,
    so every typed value has the shape its type predicts. -/
theorem HasType.shape {Sig Γ e m τ E} (h : HasType Sig Γ e m τ E) (hv : IsValue e) :
    Shape e τ := by
  induction h with
  | tUnit => exact .unit
  | tBool => exact .bool
  | tI32 => exact .i32
  | tRef => exact .ref
  | tTok => exact .tok
  | tLam => exact .lam
  | tPair => exact .pair
  | tInl => exact .inl
  | tInr => exact .inr
  | tSub _ _ _ ih => exact ih hv
  | tCross _ _ ih => exact ih hv
  | _ => cases hv

theorem canonical_fn {Sig Γ f m a b c d E' E} (hv : IsValue f)
    (h : HasType Sig Γ f m (.fn a b c d E') E) : ∃ m' ty body, f = .lam m' ty body := by
  cases h.shape hv; exact ⟨_, _, _, rfl⟩

theorem canonical_prod {Sig Γ e m s t E} (hv : IsValue e)
    (h : HasType Sig Γ e m (.prod s t) E) : ∃ v₁ v₂, e = .pair v₁ v₂ := by
  cases h.shape hv; exact ⟨_, _, rfl⟩

theorem canonical_sum {Sig Γ e m s t E} (hv : IsValue e)
    (h : HasType Sig Γ e m (.sum s t) E) :
    (∃ v ty, e = .inl v ty) ∨ (∃ v ty, e = .inr v ty) := by
  cases h.shape hv
  · exact .inl ⟨_, _, rfl⟩
  · exact .inr ⟨_, _, rfl⟩

/-! ## 2. Progress -/

/-- `e` is blocked on an operation of an effect in `E` that no handler inside `e` catches. -/
def Stuck (Sig : EffSig) (e : Expr) (E : EffRow) : Prop :=
  ∃ (ctx : EvalCtx) (eff : Eff) (op : OpName) (v : Expr) (argT retT : Ty),
    e = ctx.plug (.perform eff op v) ∧ IsValue v ∧ ctx.freeOf eff.name ∧
    eff ∈ E ∧ Sig eff.name = some (argT, retT)

/-- Generalised progress: a closed well-typed term is a value, steps, or is blocked on an
    unhandled operation of an effect in its row. -/
theorem progress_gen {Sig Γ e m τ E} (h : HasType Sig Γ e m τ E) :
    Γ = [] → IsValue e ∨ (∃ e', Step Sig e e') ∨ Stuck Sig e E := by
  induction h with
  | tVar hl => intro hΓ; subst hΓ; simp at hl
  | tUnit => intro; exact .inl .unit
  | tBool => intro; exact .inl .bool
  | tI32 => intro; exact .inl .i32
  | tRef => intro; exact .inl .ref
  | tTok => intro; exact .inl .tok
  | tLam => intro; exact .inl .lam
  | tSub _ _ hsub ih =>
      intro hΓ
      rcases ih hΓ with hv | hs | ⟨ctx, eff, op, v, a, r, rfl, hv, hf, hmem, hsig⟩
      · exact .inl hv
      · exact .inr (.inl hs)
      · exact .inr (.inr ⟨ctx, eff, op, v, a, r, rfl, hv, hf, hsub eff hmem, hsig⟩)
  | tCross _ _ ih => exact ih
  | tApp hs hf ha ihf iha =>
      intro hΓ; subst hΓ
      obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      rcases ihf rfl with hvf | ⟨f', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
      · rcases iha rfl with hva | ⟨x', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
        · obtain ⟨_, _, _, rfl⟩ := canonical_fn hvf hf
          exact .inr (.inl ⟨_, .beta hva⟩)
        · exact .inr (.inl ⟨_, Step.cong (ctx := .appR _ .hole) hst⟩)
        · exact .inr (.inr ⟨.appR _ ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .appL .hole _) hst⟩)
      · exact .inr (.inr ⟨.appL ctx _, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
  | tLet hs _ _ ihr _ =>
      intro hΓ; subst hΓ
      obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      rcases ihr rfl with hv | ⟨r', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
      · exact .inr (.inl ⟨_, .letVal hv⟩)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .letRhs _ .hole _) hst⟩)
      · exact .inr (.inr ⟨.letRhs _ ctx _, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
  | tRegion _ _ ih =>
      intro hΓ
      rcases ih hΓ with hv | ⟨b', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
      · exact .inr (.inl ⟨_, .regionVal hv⟩)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .region .hole) hst⟩)
      · exact .inr (.inr ⟨.region ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
  | tPerform hsig hmem _ ih =>
      intro hΓ
      rcases ih hΓ with hv | ⟨x', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem', hsig'⟩
      · exact .inr (.inr ⟨.hole, _, _, _, _, _, rfl, hv, trivial, hmem, hsig⟩)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .perform _ _ .hole) hst⟩)
      · exact .inr (.inr ⟨.perform _ _ ctx, eff, op, v, a, r, rfl, hv, hfr, hmem', hsig'⟩)
  | tPair hs _ _ iha ihb =>
      intro hΓ; subst hΓ
      obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      rcases iha rfl with hva | ⟨a', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
      · rcases ihb rfl with hvb | ⟨b', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
        · exact .inl (.pair hva hvb)
        · exact .inr (.inl ⟨_, Step.cong (ctx := .pairR _ .hole) hst⟩)
        · exact .inr (.inr ⟨.pairR _ ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .pairL .hole _) hst⟩)
      · exact .inr (.inr ⟨.pairL ctx _, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
  | tLetPair hs hsc _ ihs _ =>
      intro hΓ; subst hΓ
      obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      rcases ihs rfl with hv | ⟨s', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
      · obtain ⟨_, _, rfl⟩ := canonical_prod hv hsc
        cases hv with
        | pair h₁ h₂ => exact .inr (.inl ⟨_, .letPairVal h₁ h₂⟩)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .letPairS .hole _) hst⟩)
      · exact .inr (.inr ⟨.letPairS ctx _, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
  | tInl _ ih =>
      intro hΓ
      rcases ih hΓ with hv | ⟨x', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
      · exact .inl (.inl hv)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .inl .hole _) hst⟩)
      · exact .inr (.inr ⟨.inl ctx _, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
  | tInr _ ih =>
      intro hΓ
      rcases ih hΓ with hv | ⟨x', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
      · exact .inl (.inr hv)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .inr .hole _) hst⟩)
      · exact .inr (.inr ⟨.inr ctx _, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
  | tCase hs hsc _ _ ihs _ _ =>
      intro hΓ; subst hΓ
      obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      rcases ihs rfl with hv | ⟨s', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
      · rcases canonical_sum hv hsc with ⟨_, _, rfl⟩ | ⟨_, _, rfl⟩
        · cases hv with | inl h => exact .inr (.inl ⟨_, .caseInl h⟩)
        · cases hv with | inr h => exact .inr (.inl ⟨_, .caseInr h⟩)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .caseS .hole _ _) hst⟩)
      · exact .inr (.inr ⟨.caseS ctx _ _, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩)
  | @tHandle _ _ _ hEff _ _ _ _ _ _ _ _ _ E _ _ hs _ hE _ _ _ _ _ _ _ ihb =>
      intro hΓ; subst hΓ
      obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      rcases ihb rfl with hv | ⟨b', hst⟩ | ⟨ctx, eff, op, v, a, r, rfl, hv, hfr, hmem, hsig⟩
      · exact .inr (.inl ⟨_, .handleRet hv⟩)
      · exact .inr (.inl ⟨_, Step.cong (ctx := .handle _ .hole _ _) hst⟩)
      · by_cases hn : eff.name = hEff.name
        · rw [hn] at hfr hsig
          exact .inr (.inl ⟨_, .handlePerform hv hn hfr hsig⟩)
        · refine .inr (.inr ⟨.handle hEff ctx _ _, eff, op, v, a, r, rfl, hv,
            ⟨fun h => hn h.symm, hfr⟩, ?_, hsig⟩)
          subst hE
          simp [EffRow.remove, List.mem_filter, hmem, hn]

/-- **Progress.** A closed, well-typed term with an empty effect row is a value or steps. -/
theorem progress {Sig e m τ} (h : HasType Sig [] e m τ []) :
    IsValue e ∨ ∃ e', Step Sig e e' := by
  rcases progress_gen h rfl with hv | hs | ⟨_, _, _, _, _, _, _, _, _, hmem, _⟩
  · exact .inl hv
  · exact .inr hs
  · cases hmem


/-! ## 3. Inversion (through `tSub` / `tCross`) -/

theorem lam_inv {Sig Γ x fm τ E₁ am aty body a b c d E}
    (h : HasType Sig Γ x fm τ E₁) :
    x = .lam am aty body → τ = .fn a b c d E →
      a = am ∧ b = aty ∧ HasType Sig (some (am, aty) :: Γ) body c d E := by
  induction h with
  | tSub _ _ _ ih => exact ih
  | tCross _ hc _ => intro _ hτ; subst hτ; simp [Ty.crossesMode] at hc
  | tLam hb _ _ _ => intro hx hτ; cases hx; cases hτ; exact ⟨rfl, rfl, hb⟩
  | _ => intro hx; cases hx

theorem pair_inv {Sig Γ x m τ E a b τ₁ τ₂} (h : HasType Sig Γ x m τ E) :
    Γ = [] → x = .pair a b → τ = .prod τ₁ τ₂ →
      HasType Sig [] a m τ₁ E ∧ HasType Sig [] b m τ₂ E := by
  induction h with
  | tSub _ hle hsub ih =>
    intro hΓ hx hτ; obtain ⟨ha, hb⟩ := ih hΓ hx hτ
    exact ⟨.tSub ha hle hsub, .tSub hb hle hsub⟩
  | tCross _ hc ih =>
    intro hΓ hx hτ; obtain ⟨ha, hb⟩ := ih hΓ hx hτ
    subst hτ; simp [Ty.crossesMode] at hc
    exact ⟨.tCross ha hc.1, .tCross hb hc.2⟩
  | tPair hs ha hb =>
    intro hΓ hx hτ; cases hx; cases hτ; subst hΓ
    obtain ⟨rfl, rfl⟩ := split_nil_inv hs; exact ⟨ha, hb⟩
  | _ => intro _ hx; cases hx

theorem inl_inv {Sig Γ x m τ E v ty τL τR} (h : HasType Sig Γ x m τ E) :
    x = .inl v ty → τ = .sum τL τR → HasType Sig Γ v m τL E := by
  induction h with
  | tSub _ hle hsub ih => intro hx hτ; exact .tSub (ih hx hτ) hle hsub
  | tCross _ hc ih =>
    intro hx hτ; have := ih hx hτ; subst hτ; simp [Ty.crossesMode] at hc
    exact .tCross this hc.1
  | tInl hv => intro hx hτ; cases hx; cases hτ; exact hv
  | _ => intro hx; cases hx

theorem inr_inv {Sig Γ x m τ E v ty τL τR} (h : HasType Sig Γ x m τ E) :
    x = .inr v ty → τ = .sum τL τR → HasType Sig Γ v m τR E := by
  induction h with
  | tSub _ hle hsub ih => intro hx hτ; exact .tSub (ih hx hτ) hle hsub
  | tCross _ hc ih =>
    intro hx hτ; have := ih hx hτ; subst hτ; simp [Ty.crossesMode] at hc
    exact .tCross this hc.2
  | tInr hv => intro hx hτ; cases hx; cases hτ; exact hv
  | _ => intro hx; cases hx

theorem perform_inv {Sig Γ x m τ E eff op v} (h : HasType Sig Γ x m τ E) :
    x = .perform eff op v →
      ∃ a r E', Sig eff.name = some (a, r) ∧ HasType Sig Γ v Mode.default a E' := by
  induction h with
  | tSub _ _ _ ih => exact ih
  | tCross _ _ ih => exact ih
  | tPerform hsig _ ha => intro hx; cases hx; exact ⟨_, _, _, hsig, ha⟩
  | _ => intro hx; cases hx

/-- A `perform` whose operation returns `r` can be replaced by a variable of type `r`:
    every typing of the `perform` is also a typing of that variable. -/
theorem perform_to_var {Sig Γ x m τ E eff op v a r} (hsig : Sig eff.name = some (a, r))
    (h : HasType Sig Γ x m τ E) :
    x = .perform eff op v → HasType Sig [some (Mode.default, r)] (.var 0) m τ E := by
  induction h with
  | tSub _ hle hsub ih => intro hx; exact .tSub (ih hx) hle hsub
  | tCross _ hc ih => intro hx; exact .tCross (ih hx) hc
  | tPerform hsig' _ _ =>
    intro hx; cases hx
    rw [hsig] at hsig'; cases hsig'
    exact .tSub (.tVar rfl) (Mode.le_refl _) (fun _ h => by cases h)
  | _ => intro hx; cases hx

/-! ## 4. Evaluation-context decomposition

`Decomp Sig e m τ E F`: inside the closed, well-typed `F e`, the hole `e` has some typing,
and *any* term with that typing — in any context `Γx` — can be plugged back. The general
`Γx` is what lets `handlePerform` plug the continuation's bound variable into the hole. -/

/-- `e'` may stand in for the closed term `e` without making anything shorter-lived: it
    mentions only `global` variables, and holds a reference only if `e` already did. -/
def Fits (Γx : Ctx) (e' e : Expr) : Prop :=
  (∀ i m τ, Γx[i]? = some (some (m, τ)) → e'.occurs i = true → m.loc = .global) ∧
  (e'.has .ref = true → e.has .ref = true)

theorem plug_occurs (ctx : EvalCtx) {e e' : Expr} {i : Nat} :
    (ctx.plug e').occurs i = true → (ctx.plug e).occurs i = true ∨ e'.occurs i = true := by
  induction ctx with
  | hole => exact .inr
  | _ => simp only [EvalCtx.plug, Expr.occurs, Bool.or_eq_true] at *; grind

theorem plug_has {q : Mark} (ctx : EvalCtx) {e e' : Expr} (h : e'.has q = true → e.has q = true) :
    (ctx.plug e').has q = true → (ctx.plug e).has q = true := by
  induction ctx with
  | hole => exact h
  | _ => simp only [EvalCtx.plug, Expr.has, Bool.or_eq_true] at *; grind

theorem Fits.plug {Γx e' e} (f : Fits Γx e' e) (ctx : EvalCtx) (hc : Closed (ctx.plug e)) :
    Fits Γx (ctx.plug e') (ctx.plug e) := by
  refine ⟨fun i m τ hi ho => ?_, plug_has ctx f.2⟩
  rcases plug_occurs ctx (e := e) ho with h | h
  · rw [hc i] at h; cases h
  · exact f.1 i m τ hi h

def Decomp (Sig : EffSig) (e : Expr) (m : Mode) (τ : Ty) (E : EffRow) (F : Expr → Expr) : Prop :=
  ∃ m' τ' E', HasType Sig [] e m' τ' E' ∧
    ∀ (Γx : Ctx) e', HasType Sig Γx e' m' τ' E' → Fits Γx e' e → HasType Sig Γx (F e') m τ E

theorem Decomp.sub {Sig e m₁ m₂ τ E₁ E₂ F} (d : Decomp Sig e m₁ τ E₁ F)
    (hle : Mode.le m₁ m₂) (hsub : EffRow.sub E₁ E₂) : Decomp Sig e m₂ τ E₂ F := by
  obtain ⟨m', τ', E', h, k⟩ := d
  exact ⟨m', τ', E', h, fun Γx e' h' f => .tSub (k Γx e' h' f) hle hsub⟩

theorem Decomp.cross {Sig e m₁ m₂ τ E F} (d : Decomp Sig e m₁ τ E F)
    (hc : τ.crossesMode = true) :
    Decomp Sig e m₂ τ E F := by
  obtain ⟨m', τ', E', h, k⟩ := d
  exact ⟨m', τ', E', h, fun Γx e' h' f => .tCross (k Γx e' h' f) hc⟩

theorem Decomp.comp {Sig e m τ E F} {c : EvalCtx} (d : Decomp Sig (c.plug e) m τ E F)
    (ih : ∀ {m τ E}, HasType Sig [] (c.plug e) m τ E → Decomp Sig e m τ E (fun x => c.plug x)) :
    Decomp Sig e m τ E (fun x => F (c.plug x)) := by
  obtain ⟨m₁, τ₁, E₁, h₁, k₁⟩ := d
  obtain ⟨m₂, τ₂, E₂, h₂, k₂⟩ := ih h₁
  exact ⟨m₂, τ₂, E₂, h₂, fun Γx e' h' f =>
    k₁ Γx _ (k₂ Γx e' h' f) (f.plug c (closed_of_typed h₁))⟩

theorem frame_appL {Sig f a m τ E} (h : HasType Sig [] (.app f a) m τ E) :
    Decomp Sig f m τ E (fun x => .app x a) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.app f a = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tApp hs hf ha =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact ⟨_, _, _, hf, fun Γx _ h' _ =>
      .tApp (split_allLeft Γx) h' (weaken_closed ha (Ctx.mask Γx))⟩
  | _ => cases hx

theorem frame_appR {Sig f a m τ E} (h : HasType Sig [] (.app f a) m τ E) :
    Decomp Sig a m τ E (fun x => .app f x) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.app f a = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tApp hs hf ha =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact ⟨_, _, _, ha, fun Γx _ h' _ =>
      .tApp (split_allRight Γx) (weaken_closed hf (Ctx.mask Γx)) h'⟩
  | _ => cases hx

theorem frame_letRhs {Sig bm r b m τ E} (h : HasType Sig [] (.letIn bm r b) m τ E) :
    Decomp Sig r m τ E (fun x => .letIn bm x b) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.letIn bm r b = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tLet hs hr hb =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact ⟨_, _, _, hr, fun Γx _ h' _ =>
      .tLet (split_allLeft Γx) h' (weaken_append hb (Ctx.mask Γx))⟩
  | _ => cases hx

theorem frame_pairL {Sig a b m τ E} (h : HasType Sig [] (.pair a b) m τ E) :
    Decomp Sig a m τ E (fun x => .pair x b) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.pair a b = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tPair hs ha hb =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact ⟨_, _, _, ha, fun Γx _ h' _ =>
      .tPair (split_allLeft Γx) h' (weaken_closed hb (Ctx.mask Γx))⟩
  | _ => cases hx

theorem frame_pairR {Sig a b m τ E} (h : HasType Sig [] (.pair a b) m τ E) :
    Decomp Sig b m τ E (fun x => .pair a x) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.pair a b = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tPair hs ha hb =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact ⟨_, _, _, hb, fun Γx _ h' _ =>
      .tPair (split_allRight Γx) (weaken_closed ha (Ctx.mask Γx)) h'⟩
  | _ => cases hx

theorem frame_letPairS {Sig s b m τ E} (h : HasType Sig [] (.letPair s b) m τ E) :
    Decomp Sig s m τ E (fun x => .letPair x b) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.letPair s b = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tLetPair hs hsc hb =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact ⟨_, _, _, hsc, fun Γx _ h' _ =>
      .tLetPair (split_allLeft Γx) h' (weaken_append hb (Ctx.mask Γx))⟩
  | _ => cases hx

theorem frame_inl {Sig v ty m τ E} (h : HasType Sig [] (.inl v ty) m τ E) :
    Decomp Sig v m τ E (fun x => .inl x ty) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.inl v ty = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tInl hv => cases hx; subst hΓ; exact ⟨_, _, _, hv, fun _ _ h' _ => .tInl h'⟩
  | _ => cases hx

theorem frame_inr {Sig v ty m τ E} (h : HasType Sig [] (.inr v ty) m τ E) :
    Decomp Sig v m τ E (fun x => .inr x ty) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.inr v ty = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tInr hv => cases hx; subst hΓ; exact ⟨_, _, _, hv, fun _ _ h' _ => .tInr h'⟩
  | _ => cases hx

theorem frame_caseS {Sig s l r m τ E} (h : HasType Sig [] (.case s l r) m τ E) :
    Decomp Sig s m τ E (fun x => .case x l r) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.case s l r = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tCase hs hsc hl hr =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact ⟨_, _, _, hsc, fun Γx _ h' _ =>
      .tCase (split_allLeft Γx) h' 
        (weaken_append hl (Ctx.mask Γx)) (weaken_append hr (Ctx.mask Γx))⟩
  | _ => cases hx

theorem frame_region {Sig b m τ E} (h : HasType Sig [] (.region b) m τ E) :
    Decomp Sig b m τ E (fun x => .region x) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.region b = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tRegion hb hl => cases hx; subst hΓ; exact ⟨_, _, _, hb, fun _ _ h' _ => .tRegion h' hl⟩
  | _ => cases hx

theorem frame_perform {Sig eff op a m τ E} (h : HasType Sig [] (.perform eff op a) m τ E) :
    Decomp Sig a m τ E (fun x => .perform eff op x) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.perform eff op a = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tPerform hsig hm ha =>
    cases hx; subst hΓ; exact ⟨_, _, _, ha, fun _ _ h' _ => .tPerform hsig hm h'⟩
  | _ => cases hx

theorem frame_handle {Sig eff b o r m τ E} (h : HasType Sig [] (.handle eff b o r) m τ E) :
    Decomp Sig b m τ E (fun x => .handle eff x o r) := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.handle eff b o r = x at h
  induction h with
  | tSub _ hle hsub ih => exact (ih hΓ hx).sub hle hsub
  | tCross _ hc ih => exact (ih hΓ hx).cross hc
  | tHandle hs hsig hE hb hop hret hcl hr hcap ht =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact ⟨_, _, _, hb, fun Γx e' h' f => by
      refine .tHandle (split_allLeft Γx) hsig hE h'
        (weaken_append hop (Ctx.mask Γx)) (weaken_append hret (Ctx.mask Γx)) ?_ ?_ ?_ ht
      · intro i m τ hi ho
        have ho₁ := occurs_typed hop (i + 2) (by simp)
        have ho₂ := occurs_typed hret (i + 1) (by simp)
        simp only [Expr.occurs, ho₁, ho₂, Bool.or_false] at ho
        rw [f.1 i m τ hi ho]; rfl
      · intro href
        exact hr (plug_has (.handle _ .hole _ _) f.2 href)
      · intro i m τ _ ho
        simp [occurs_typed hop (i + 2) (by simp), occurs_typed hret (i + 1) (by simp)] at ho⟩
  | _ => cases hx

theorem decompose {Sig} (ctx : EvalCtx) :
    ∀ {e m τ E}, HasType Sig [] (ctx.plug e) m τ E → Decomp Sig e m τ E (fun x => ctx.plug x) := by
  induction ctx with
  | hole => intro e m τ E h; exact ⟨_, _, _, h, fun _ _ h' _ => h'⟩
  | appL c a ih => intro e m τ E h; exact Decomp.comp (c := c) (frame_appL h) ih
  | appR f c ih => intro e m τ E h; exact Decomp.comp (c := c) (frame_appR h) ih
  | letRhs bm c b ih =>
    intro e m τ E h; exact Decomp.comp (c := c) (frame_letRhs h) ih
  | pairL c b ih => intro e m τ E h; exact Decomp.comp (c := c) (frame_pairL h) ih
  | pairR a c ih => intro e m τ E h; exact Decomp.comp (c := c) (frame_pairR h) ih
  | letPairS c b ih =>
    intro e m τ E h; exact Decomp.comp (c := c) (frame_letPairS h) ih
  | inl c ty ih => intro e m τ E h; exact Decomp.comp (c := c) (frame_inl h) ih
  | inr c ty ih => intro e m τ E h; exact Decomp.comp (c := c) (frame_inr h) ih
  | caseS c l r ih => intro e m τ E h; exact Decomp.comp (c := c) (frame_caseS h) ih
  | region c ih => intro e m τ E h; exact Decomp.comp (c := c) (frame_region h) ih
  | perform eff op c ih =>
    intro e m τ E h; exact Decomp.comp (c := c) (frame_perform h) ih
  | handle eff c o r ih =>
    intro e m τ E h; exact Decomp.comp (c := c) (frame_handle h) ih

/-! ## 5. Preservation for each reduction -/

theorem pres_beta {Sig am aty body v m τ E} (hv : IsValue v)
    (h : HasType Sig [] (.app (.lam am aty body) v) m τ E) :
    HasType Sig [] (body.subst 0 v) m τ E := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.app (.lam am aty body) v = x at h
  induction h with
  | tSub _ hle hsub ih => exact .tSub (ih hΓ hx) hle hsub
  | tCross _ hc ih => exact .tCross (ih hΓ hx) hc
  | tApp hs hf ha =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    obtain ⟨rfl, rfl, hb⟩ := lam_inv hf rfl rfl
    exact subst_typed0 hv (row_value ha hv) hb
  | _ => cases hx

theorem pres_letVal {Sig bm v body m τ E} (hv : IsValue v)
    (h : HasType Sig [] (.letIn bm v body) m τ E) :
    HasType Sig [] (body.subst 0 v) m τ E := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.letIn bm v body = x at h
  induction h with
  | tSub _ hle hsub ih => exact .tSub (ih hΓ hx) hle hsub
  | tCross _ hc ih => exact .tCross (ih hΓ hx) hc
  | tLet hs hr hb =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact subst_typed0 hv (row_value hr hv) hb
  | _ => cases hx

theorem pres_letPairVal {Sig v₁ v₂ body m τ E} (hv₁ : IsValue v₁) (hv₂ : IsValue v₂)
    (h : HasType Sig [] (.letPair (.pair v₁ v₂) body) m τ E) :
    HasType Sig [] ((body.subst 1 (v₁.shift 1 0)).subst 0 v₂) m τ E := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.letPair (.pair v₁ v₂) body = x at h
  induction h with
  | tSub _ hle hsub ih => exact .tSub (ih hΓ hx) hle hsub
  | tCross _ hc ih => exact .tCross (ih hΓ hx) hc
  | tLetPair hs hsc hb =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    obtain ⟨h₁, h₂⟩ := pair_inv hsc rfl rfl rfl
    have h₁' := row_value h₁ hv₁
    rw [(closed_of_typed h₁').shift]
    exact subst_typed0 hv₂ (row_value h₂ hv₂) (subst_typed hv₁ h₁' hb 1 _ rfl (.inr rfl))
  | _ => cases hx

theorem pres_caseInl {Sig v ty l r m τ E} (hv : IsValue v)
    (h : HasType Sig [] (.case (.inl v ty) l r) m τ E) :
    HasType Sig [] (l.subst 0 v) m τ E := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.case (.inl v ty) l r = x at h
  induction h with
  | tSub _ hle hsub ih => exact .tSub (ih hΓ hx) hle hsub
  | tCross _ hc ih => exact .tCross (ih hΓ hx) hc
  | tCase hs hsc hl _ =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact subst_typed0 hv (row_value (inl_inv hsc rfl rfl) hv) hl
  | _ => cases hx

theorem pres_caseInr {Sig v ty l r m τ E} (hv : IsValue v)
    (h : HasType Sig [] (.case (.inr v ty) l r) m τ E) :
    HasType Sig [] (r.subst 0 v) m τ E := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.case (.inr v ty) l r = x at h
  induction h with
  | tSub _ hle hsub ih => exact .tSub (ih hΓ hx) hle hsub
  | tCross _ hc ih => exact .tCross (ih hΓ hx) hc
  | tCase hs hsc _ hr =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact subst_typed0 hv (row_value (inr_inv hsc rfl rfl) hv) hr
  | _ => cases hx

theorem pres_regionVal {Sig v m τ E} (h : HasType Sig [] (.region v) m τ E) :
    HasType Sig [] v m τ E := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.region v = x at h
  induction h with
  | tSub _ hle hsub ih => exact .tSub (ih hΓ hx) hle hsub
  | tCross _ hc ih => exact .tCross (ih hΓ hx) hc
  | tRegion hb _ => cases hx; subst hΓ; exact hb
  | _ => cases hx

theorem pres_handleRet {Sig eff v opC retC m τ E} (hv : IsValue v)
    (h : HasType Sig [] (.handle eff v opC retC) m τ E) :
    HasType Sig [] (retC.subst 0 v) m τ E := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.handle eff v opC retC = x at h
  induction h with
  | tSub _ hle hsub ih => exact .tSub (ih hΓ hx) hle hsub
  | tCross _ hc ih => exact .tCross (ih hΓ hx) hc
  | tHandle hs _ _ hb _ hret _ _ _ _ =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    exact subst_typed0 hv (row_value hb hv) hret
  | _ => cases hx

/-- Deep-handler reduction preserves types: the captured continuation is a closed lambda
    whose body re-installs the handler around `ctx`, typed at `resume`'s mode and type. -/
theorem pres_handlePerform {Sig eff eff' op v ctx opC retC argTy retTy m τ E}
    (hv : IsValue v) (hn : eff'.name = eff.name)
    (hsigS : Sig eff.name = some (argTy, retTy))
    (h : HasType Sig [] (.handle eff (ctx.plug (.perform eff' op v)) opC retC) m τ E) :
    HasType Sig [] ((opC.subst 1 (v.shift 1 0)).subst 0 (resumeCont eff ctx opC retC retTy))
      m τ E := by
  generalize hΓ : ([] : Ctx) = Γ at h
  generalize hx : Expr.handle eff (ctx.plug (.perform eff' op v)) opC retC = x at h
  induction h with
  | tSub _ hle hsub ih => exact .tSub (ih hΓ hx) hle hsub
  | tCross _ hc ih => exact .tCross (ih hΓ hx) hc
  | @tHandle _ _ _ _ _ _ _ _ _ _ _ _ _ _ _ ℓ hs hsig hE hb hop hret hcl hr hcap ht =>
    cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
    -- the hole is `perform eff' op v`
    obtain ⟨mp, τp, Ep, hp, kp⟩ := decompose ctx hb
    obtain ⟨a', r', E', hsigP, hva⟩ := perform_inv hp rfl
    have hvar := perform_to_var hsigP hp rfl
    rw [hn, hsig] at hsigP
    rw [hsig] at hsigS
    cases hsigS; cases hsigP
    -- everything captured by the continuation is closed, so the shifts are no-ops
    have hctx : ctx.shift 1 0 = ctx :=
      EvalCtx.shift_id ctx _ 1 0 (fun j _ => closed_of_typed hb j)
    have hopc : opC.shift 1 2 = opC :=
      opC.shift_id 1 2 (fun j hj => occurs_typed hop j (by simpa using hj))
    have hretc : retC.shift 1 1 = retC :=
      retC.shift_id 1 1 (fun j hj => occurs_typed hret j (by simpa using hj))
    have hva' := row_value hva hv
    -- the continuation's body: the handler re-installed around `ctx[x]`
    have fit : Fits [some (Mode.default, retTy)] (.var 0) (.perform eff' op v) := by
      refine ⟨fun i m τ hi ho => ?_, fun h => by cases h⟩
      simp [Expr.occurs] at ho; subst ho; simp at hi; rw [← hi.1]; rfl
    have hr' : (Expr.handle eff (ctx.plug (.var 0)) opC retC).has .ref = true → ℓ = .local :=
      fun h => hr (plug_has (.handle eff ctx opC retC) fit.2 h)
    have hbody := HasType.tHandle (ℓ := ℓ) (split_allLeft [some (Mode.default, retTy)]) hsig hE
      (kp _ _ hvar fit) (weaken_append hop (Ctx.mask _)) (weaken_append hret (Ctx.mask _))
      (fun i m τ hi _ => by
        cases i with
        | zero => simp at hi; rw [← hi.1]; rfl
        | succ i => simp at hi) hr'
      (fun i m τ _ ho => by
        simp [occurs_typed hop (i + 2) (by simp), occurs_typed hret (i + 1) (by simp)] at ho) ht
    have hk := HasType.tLam (Γ := []) (fnM := resumeMode ℓ) hbody
      (fun i _ _ hi _ => by simp at hi) hr' (fun _ => rfl)
    unfold resumeCont
    rw [hctx, hopc, hretc, (closed_of_typed hva').shift]
    exact subst_typed0 .lam hk (subst_typed hv hva' hop 1 _ rfl (.inr rfl))
  | _ => cases hx

/-! Reduction never creates references. -/

theorem has_shift {q : Mark} (e : Expr) : ∀ d c, (e.shift d c).has q = e.has q := by
  induction e with
  | var i => intro d c; simp only [Expr.shift]; split <;> rfl
  | _ => intros; simp_all [Expr.shift, Expr.has]

theorem has_subst' {q : Mark} (e : Expr) :
    ∀ k v, (e.subst k v).has q = true → e.has q = true ∨ v.has q = true := by
  induction e with
  | var i => intro k v h; simp only [Expr.subst] at h; grind [Expr.has]
  | _ => intro k v h; simp only [Expr.subst, Expr.has, Bool.or_eq_true] at *; grind [has_shift]

theorem has_ctxShift {q : Mark} (ctx : EvalCtx) (e : Expr) (d c : Nat) :
    ((ctx.shift d c).plug e).has q = (ctx.plug e).has q := by
  induction ctx with
  | hole => rfl
  | _ => simp_all [EvalCtx.shift, EvalCtx.plug, Expr.has, has_shift]

theorem has_plug {q : Mark} (ctx : EvalCtx) {e : Expr} (h : e.has q = true) :
    (ctx.plug e).has q = true := by
  induction ctx with
  | hole => exact h
  | _ => simp_all [EvalCtx.plug, Expr.has]

theorem step_has {q : Mark} {Sig e e'} (h : Step Sig e e') : e'.has q = true → e.has q = true := by
  induction h with
  | cong _ ih => exact plug_has _ ih
  | @handlePerform eff eff' op v ctx opC retC _ _ _ _ _ _ =>
    intro h
    have hp : (ctx.plug (.var 0)).has q = true → (ctx.plug (.perform eff' op v)).has q = true :=
      plug_has ctx (fun h => by cases h)
    have hv : v.has q = true → (ctx.plug (.perform eff' op v)).has q = true :=
      fun hv => has_plug ctx hv
    simp only [Expr.has, Bool.or_eq_true]
    rcases has_subst' _ _ _ h with h | h
    · rcases has_subst' _ _ _ h with h | h
      · exact .inl (.inr h)
      · rw [has_shift] at h; exact .inl (.inl (hv h))
    · simp only [resumeCont, Expr.has, has_ctxShift, has_shift, Bool.or_eq_true] at h
      rcases h with (h | h) | h
      · exact .inl (.inl (hp h))
      · exact .inl (.inr h)
      · exact .inr h
  | regionVal _ => exact id
  | beta _ | letVal _ | caseInl _ | caseInr _ | handleRet _ =>
    intro h; have := has_subst' _ _ _ h
    simp only [Expr.has, Bool.or_eq_true]; rcases this with h | h <;> simp [h]
  | letPairVal _ _ =>
    intro h; simp only [Expr.has, Bool.or_eq_true]
    rcases has_subst' _ _ _ h with h | h
    · rcases has_subst' _ _ _ h with h | h
      · simp [h]
      · rw [has_shift] at h; simp [h]
    · simp [h]

/-! ## 6. Preservation and type safety -/

/-- **Preservation.** Reduction preserves the type, mode and effect row of closed terms. -/
theorem preservation {Sig e e'} (hs : Step Sig e e') :
    ∀ {m τ E}, HasType Sig [] e m τ E → HasType Sig [] e' m τ E := by
  induction hs with
  | beta hv => intro _ _ _ h; exact pres_beta hv h
  | letVal hv => intro _ _ _ h; exact pres_letVal hv h
  | letPairVal hv₁ hv₂ => intro _ _ _ h; exact pres_letPairVal hv₁ hv₂ h
  | caseInl hv => intro _ _ _ h; exact pres_caseInl hv h
  | caseInr hv => intro _ _ _ h; exact pres_caseInr hv h
  | regionVal _ => intro _ _ _ h; exact pres_regionVal h
  | handleRet hv => intro _ _ _ h; exact pres_handleRet hv h
  | handlePerform hv hn _ hsig => intro _ _ _ h; exact pres_handlePerform hv hn hsig h
  | cong hst ih =>
    intro _ _ _ h
    obtain ⟨_, _, _, he, k⟩ := decompose _ h
    exact k [] _ (ih he) ⟨fun i _ _ hi _ => by simp at hi, step_has hst⟩

/-- Reflexive-transitive closure of `Step`. -/
inductive Steps (Sig : EffSig) : Expr → Expr → Prop where
  | refl {e} : Steps Sig e e
  | step {e e' e''} : Step Sig e e' → Steps Sig e' e'' → Steps Sig e e''

theorem Steps.preservation {Sig e e'} (hs : Steps Sig e e') :
    ∀ {m τ E}, HasType Sig [] e m τ E → HasType Sig [] e' m τ E := by
  induction hs with
  | refl => exact id
  | step h₁ _ ih => exact fun h => ih (CoreAsterion.preservation h₁ h)

/-- **Type safety.** A closed, well-typed program with no unhandled effects never gets
    stuck: everything it reduces to is a value or can step again. -/
theorem type_safety {Sig e e' m τ} (h : HasType Sig [] e m τ []) (hs : Steps Sig e e') :
    IsValue e' ∨ ∃ e'', Step Sig e' e'' :=
  progress (hs.preservation h)

/-! ## 7. Block memory safety [MODE-04], [EFF-27] -/

theorem region_inv {Sig Γ x m τ E b} (h : HasType Sig Γ x m τ E) :
    x = .region b → ∃ m' E', m'.loc = .global ∧ HasType Sig Γ b m' τ E' := by
  induction h with
  | tSub _ _ _ ih => exact ih
  | tCross _ _ ih => exact ih
  | tRegion hb hl => intro hx; cases hx; exact ⟨_, _, hl, hb⟩
  | _ => intro hx; cases hx

/-- **No reference outlives its block.** Whatever a block's body evaluates to, the value
    leaving the block holds no reference into block memory — not directly, not in a
    closure, and not inside paused code captured by `resume`. -/
theorem region_no_escape {Sig b v m τ E} (h : HasType Sig [] (.region b) m τ E)
    (hs : Steps Sig b v) (hv : IsValue v) : v.has .ref = false := by
  obtain ⟨m', E', hg, hb⟩ := region_inv h rfl
  cases hr : v.has .ref with
  | false => rfl
  | true => have h2 : m'.loc = .local := (value_has (hs.preservation hb) hv hr).1; rw [hg] at h2; cases h2

/-- The same guarantee for every block in a running program: at whatever point a block is
    about to end, the value leaving it holds no reference into block memory. -/
theorem no_escape_anywhere {Sig e m τ E} {ctx : EvalCtx} {v} (h : HasType Sig [] e m τ E)
    (hs : Steps Sig e (ctx.plug (.region v))) (hv : IsValue v) : v.has .ref = false := by
  obtain ⟨_, _, _, hb, _⟩ := decompose ctx (hs.preservation h)
  exact region_no_escape hb .refl hv

end CoreAsterion
