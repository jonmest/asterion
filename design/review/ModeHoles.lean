import CoreAsterion.Soundness

/-! HISTORICAL: counterexamples to the original model of 2026-12-15. They no longer compile
    against `formal/`, because the rules they exploit were fixed. -/
namespace CoreAsterion.Holes
open CoreAsterion

abbrev Dm := Mode.default
abbrev Um : Mode := ⟨.global, .unique, .unrestricted⟩
abbrev Lm : Mode := ⟨.local, .aliased, .unrestricted⟩
def Fail : Eff := ⟨"Fail", true⟩
def FailLie : Eff := ⟨"Fail", false⟩
def Ask : Eff := ⟨"Ask", false⟩
def sig : EffSig := fun _ => some (.unit, .unit)
abbrev U (E : EffRow) : Ty := .fn Dm .unit Dm .unit E
def idU : Expr := .lam Dm .unit (.var 0)

theorem le_refl' (m : Mode) : Mode.le m m := by
  rcases m with ⟨l,u,n⟩; cases l <;> cases u <;> cases n <;> exact ⟨rfl, rfl, rfl⟩
theorem up {Γ e m τ E} (h : HasType sig Γ e m τ []) : HasType sig Γ e m τ E :=
  .tSub h (le_refl' _) (fun _ h => by cases h)
theorem idU_ty {m : Mode} {Γ : Ctx} {E} (h : CtxUnrestricted Γ) : HasType sig Γ idU m (U E) [] := by
  refine .tLam (up (.tVar (.here h))) ?_ (fun h => by cases h)
  intro i m τ _ ho; simp [Expr.occurs] at ho

/-! H1: `tApp` has no abort guard: a live linear is dropped. -/
def h1 : Expr := .handle Fail
  (.letIn Mode.linear idU (.app (.var 0) (.perform Fail "raise" .unitVal))) .unitVal (.var 0)
theorem h1_typed : HasType sig [] h1 Dm .unit [] := by
  refine .tHandle (E := [Fail]) (mBody := Dm) (τBody := .unit) .nil rfl rfl ?_ ?_ (.tVar (.here .nil))
  · refine .tLet (τ₁ := U [Fail]) .nil (up (idU_ty .nil)) (fun _ => .nil) ?_
    exact .tApp (.left .nil) (up (.tVar (.here .nil)))
      (.tPerform rfl (by simp) (up (.tUnit (.none .nil))))
  · exact .tUnit (.some rfl (.some rfl .nil))
theorem h1_drops : Steps sig h1 .unitVal := by
  refine .step (.cong (ctx := .handle Fail .hole .unitVal (.var 0)) (.letVal .lam)) ?_
  refine .step (.handlePerform (eff := Fail) (eff' := Fail) (op := "raise") (v := .unitVal)
    (ctx := .appR idU .hole) (argTy := .unit) (retTy := .unit) .unit rfl trivial rfl) .refl

/-! H2: handler/perform match by name only, so `canAbort` can disagree. -/
def h2 : Expr := .handle Fail
  (.letIn Mode.linear idU (.letIn Dm (.perform FailLie "raise" .unitVal) (.app (.var 1) .unitVal)))
  .unitVal (.var 0)
theorem h2_typed : HasType sig [] h2 Dm .unit [] := by
  refine .tHandle (E := [FailLie]) (mBody := Dm) (τBody := .unit) .nil rfl rfl ?_ ?_ (.tVar (.here .nil))
  · refine .tLet (τ₁ := U [FailLie]) .nil (up (idU_ty .nil)) (fun _ => .nil) ?_
    refine .tLet (τ₁ := .unit) (.right .nil) (.tPerform rfl (by simp) (up (.tUnit (.none .nil))))
      (fun h => by simp [EffRow.isAborting, FailLie] at h) ?_
    exact .tApp (.right (.left .nil)) (up (.tVar (.thereNone (.here .nil))))
      (up (.tUnit (.some rfl (.none .nil))))
  · exact .tUnit (.some rfl (.some rfl .nil))
theorem h2_drops : Steps sig h2 .unitVal := by
  refine .step (.cong (ctx := .handle Fail .hole .unitVal (.var 0)) (.letVal .lam)) ?_
  exact .step (.handlePerform (eff := Fail) (eff' := FailLie) (op := "raise") (v := .unitVal)
    (ctx := .letRhs Dm .hole (.app idU .unitVal)) (argTy := .unit) (retTy := .unit)
    .unit rfl trivial rfl) .refl

/-! H3: a closure capturing a `unique` is typeable as `aliased`, then called twice. -/
def h3 : Expr := .letIn Dm (.lam Dm .unit (.app (.var 1) .unitVal))
  (.letIn Dm (.app (.var 0) .unitVal) (.app (.var 1) .unitVal))
theorem h3_typed : HasType sig [some (Um, U [])] h3 Dm .unit [] := by
  refine .tLet (τ₁ := U []) (.left .nil) ?_ (fun _ => .none .nil) ?_
  · refine .tLam (.tApp (.right (.left .nil)) (.tVar (.thereNone (.here .nil)))
      (.tUnit (.some rfl (.none .nil)))) ?_ (fun h => by cases h)
    intro i m τ hi _
    match i with
    | 0 => simp at hi; obtain ⟨rfl, _⟩ := hi; exact ⟨rfl, rfl, rfl⟩
    | n+1 => simp at hi
  · refine .tLet (τ₁ := .unit) (.share rfl rfl (.none .nil))
      (.tApp (.left (.none .nil)) (.tVar (.here (.none .nil))) (.tUnit (.none (.none .nil))))
      (fun _ => .some rfl (.none .nil)) ?_
    exact .tApp (.right (.left (.none .nil))) (.tVar (.thereNone (.here (.none .nil))))
      (.tUnit (.some rfl (.none (.none .nil))))

/-! H4: op clause and return clause share Γ₂, but a resumed deep handler runs BOTH. -/
def h4 : Expr := .handle Ask (.perform Ask "ask" .unitVal)
  (.letIn Dm (.app (.var 0) .unitVal) (.app (.var 3) .unitVal)) (.app (.var 1) .unitVal)
theorem h4_typed : HasType sig [some (Mode.linear, U [])] h4 Dm .unit [] := by
  refine .tHandle (E := [Ask]) (mBody := Dm) (τBody := .unit) (.right .nil) rfl rfl
    (.tPerform rfl (by simp) (up (.tUnit (.none .nil)))) ?_ ?_
  · refine .tLet (τ₁ := .unit) (.left (.right (.right .nil)))
      (.tApp (.left (.none (.none .nil))) (.tVar (.here (.none (.none .nil))))
        (.tUnit (.none (.none (.none .nil))))) (fun h => by simp [EffRow.isAborting, EffRow.remove] at h) ?_
    exact .tApp (.right (.none (.right (.left .nil))))
      (.tVar (.thereNone (.thereNone (.thereNone (.here .nil)))))
      (.tUnit (.some rfl (.none (.some rfl (.none .nil)))))
  · exact .tApp (.right (.left .nil)) (.tVar (.thereNone (.here .nil)))
      (.tUnit (.some rfl (.none .nil)))
/-- After substituting a linear value `v := idU`, both uses are executed. -/
theorem h4_twice : Steps sig (h4.subst 0 idU)
    (.letIn Dm (.app idU .unitVal) (.app idU .unitVal)) := by
  refine .step (.handlePerform (eff := Ask) (eff' := Ask) (op := "ask") (v := .unitVal)
    (ctx := .hole) (argTy := .unit) (retTy := .unit) .unit rfl trivial rfl) ?_
  refine .step (.cong (ctx := .letRhs Dm .hole (.app idU .unitVal)) (.beta .unit)) ?_
  exact .step (.cong (ctx := .letRhs Dm .hole (.app idU .unitVal)) (.handleRet .unit)) .refl

/-! H5 (a `local` escaping through `resume`) is fixed by [EFF-27]:
    see `region_no_escape` and `Examples.escape_rejected` in `formal/`. -/

/-! H6: a closure capturing a linear AND an ordinary binding has no type at all. -/
theorem h6 {Sig Γ am at' b m τ E i j mi τi mj τj}
    (h : HasType Sig Γ (.lam am at' b) m τ E)
    (hi : Γ[i]? = some (some (mi, τi))) (oi : b.occurs (i+1) = true) (li : mi.lin = .linear)
    (hj : Γ[j]? = some (some (mj, τj))) (oj : b.occurs (j+1) = true) (lj : mj.lin = .unrestricted) :
    False := by
  generalize hx : Expr.lam am at' b = x at h
  induction h with
  | tSub _ _ _ ih => exact ih hi hj hx
  | tCross _ _ _ _ ih => exact ih hi hj hx
  | tLam _ hc _ =>
    cases hx
    have a := (hc i _ _ hi oi).2.2; have c := (hc j _ _ hj oj).2.2
    rename_i fnM _ _ _ _; rw [li] at a; rw [lj] at c
    cases hf : fnM.lin <;> simp [hf, Linearity.le] at a c
  | _ => cases hx

#print axioms h1_typed
#print axioms h4_typed
#print axioms h1_drops
#print axioms h2_typed
#print axioms h2_drops
#print axioms h3_typed
#print axioms h4_twice
#print axioms h6
#print axioms CoreAsterion.type_safety
end CoreAsterion.Holes
