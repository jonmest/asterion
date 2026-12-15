import CoreAsterion.Once

/-! # Programs the rules accept, and programs they must reject. -/

namespace CoreAsterion.Examples
open CoreAsterion

abbrev D := Mode.default
abbrev Loc : Mode := ⟨.local, .aliased, .many⟩
abbrev OnceM : Mode := ⟨.global, .aliased, .once⟩

-- (λx:unit. x) ()
example (Sig : EffSig) :
    HasType Sig [] (.app (.lam D .unit (.var 0)) .unitVal) D .unit [] :=
  .tApp .nil (.tLam (fnM := D) (.tVar rfl) (fun _ _ _ h _ => by simp at h) (fun h => by cases h)
    (fun h => by cases h)) .tUnit

/-! ## Saving `resume` [EFF-27] -/

def Wait : Eff := ⟨"Wait"⟩
def wsig : EffSig := fun _ => some (.unit, .unit)
abbrev Thunk : Ty := .fn D .unit D .unit []

/-- Pauses on `Wait`, then evaluates `rest`. The handler saves `resume` in a thunk. -/
def pausing (rest : Expr) : Expr :=
  .handle Wait (.letIn D (.perform Wait "wait" .unitVal) rest)
    (.lam D .unit (.letIn ⟨.local, .aliased, .once⟩ (.app (.var 1) .unitVal) .unitVal))
    (.lam D .unit .unitVal)

/-- Touches a reference into an enclosing block. -/
def usesRef : Expr := .letIn Loc (.ref 7) .unitVal

theorem up {Γ e m τ E} (h : HasType wsig Γ e m τ []) : HasType wsig Γ e m τ E :=
  .tSub h (Mode.le_refl _) (fun _ h => by cases h)

theorem pausing_typed {ℓ rest}
    (hrest : HasType wsig [some (D, .unit)] rest D .unit [Wait])
    (href : (pausing rest).has .ref = true → ℓ = .local) :
    HasType wsig [] (pausing rest) ⟨ℓ, .aliased, .once⟩ Thunk [] := by
  refine .tHandle (ℓ := ℓ) (E := [Wait]) (mBody := D) (τBody := .unit)
    .nil rfl rfl ?_ ?_ ?_ (fun i _ _ hi _ => by simp at hi) href (fun i _ _ hi _ => by simp at hi) rfl
  · exact .tLet (τ₁ := .unit) .nil (.tPerform rfl (by simp) (up .tUnit)) hrest
  · refine .tLam (.tLet (τ₁ := Thunk) (.right (.left (.right .nil)))
      (.tSub (m₁ := ⟨ℓ, .aliased, .once⟩) (.tApp (.none (.left (.none .nil))) (.tVar rfl) .tUnit)
        (by cases ℓ <;> exact ⟨rfl, rfl, rfl⟩) (fun _ h => h)) .tUnit)
      ?_ (fun h => by cases h) (fun h => by cases h)
    intro i m τ hi ho
    match i with
    | 0 => simp at hi; obtain ⟨rfl, _⟩ := hi; exact ⟨by cases ℓ <;> rfl, fun _ => rfl⟩
    | n+1 => simp [Expr.occurs] at ho
  · refine .tLam .tUnit ?_ (fun h => by cases h) (fun h => by cases h)
    intro i m τ _ ho; simp [Expr.occurs] at ho

theorem usesRef_typed : HasType wsig [some (D, .unit)] usesRef D .unit [Wait] :=
  .tLet (τ₁ := .buf) (.right .nil) (up .tRef) (up .tUnit)

/-- Accepted: paused code that uses block memory, saved and continued inside that block. -/
theorem save_then_resume_ok : HasType wsig []
    (.region (.letIn ⟨.local, .aliased, .once⟩ (pausing usesRef) (.app (.var 0) .unitVal))) D .unit [] :=
  .tRegion (.tLet .nil (pausing_typed usesRef_typed (fun _ => rfl))
    (.tApp (.left .nil) (.tVar rfl) .tUnit)) rfl

/-- Rejected: letting that paused code leave the block. No mode, type or row types it. -/
theorem escape_rejected {m τ E} : ¬ HasType wsig [] (.region (pausing usesRef)) m τ E := by
  intro h
  have := region_no_escape h (.step (.handlePerform (eff := Wait) (eff' := Wait) (op := "wait")
    (v := .unitVal) (ctx := .letRhs D .hole usesRef)
    (argTy := .unit) (retTy := .unit) .unit rfl trivial rfl) .refl) .lam
  revert this; decide

/-- Accepted: the scheduler case. The `handle` sits in an inner block (a loop body, or a
    helper function); its paused code uses nothing `local`, so it may be handed to the
    outer block and continued there. -/
theorem leaves_inner_block_ok : HasType wsig []
    (.region (.letIn OnceM (.region (pausing .unitVal)) (.app (.var 0) .unitVal))) D .unit [] :=
  .tRegion (.tLet .nil (.tRegion (pausing_typed (up .tUnit) (fun h => by cases h)) rfl)
    (.tApp (.left .nil) (.tVar rfl) .tUnit)) rfl

/-! ## Returning a container that holds `local` arguments (`push`) [MODE-06] -/

/-- `push (old, x) = (x, old)`: takes `local` values, returns a `local` container of them. -/
def push : Expr := .lam Loc (.prod .buf .buf) (.letPair (.var 0) (.pair (.var 0) (.var 1)))

theorem push_typed : HasType wsig [] push D (.fn Loc (.prod .buf .buf) Loc (.prod .buf .buf) []) [] := by
  refine .tLam (.tLetPair (.left .nil) (.tVar rfl)
    (.tPair (.left (.right (.none .nil))) (.tVar rfl) (.tVar rfl)))
    ?_ (fun h => by cases h) (fun h => by cases h)
  intro i _ _ hi _; simp at hi

/-- Rejected: the container returned by `push` still may not leave the block. -/
theorem push_result_cannot_escape {m τ E} :
    ¬ HasType wsig [] (.region (.app push (.pair (.ref 1) (.ref 2)))) m τ E := by
  intro h
  have := region_no_escape h (v := .pair (.ref 2) (.ref 1))
    (.step (.beta (.pair .ref .ref)) (.step (.letPairVal .ref .ref) .refl)) (.pair .ref .ref)
  revert this; decide

/-! ## `once` [MODE-21], [EFF-14], [EFF-29] -/

/-- Accepted: a `once` closure may use a once-only value *and* ordinary ones. -/
theorem once_closure_ok : HasType wsig [some (OnceM, .res), some (D, .i32)]
    (.lam D .unit (.pair (.var 1) (.var 2))) OnceM (.fn D .unit OnceM (.prod .res .i32) []) [] := by
  refine .tLam (.tPair (.left (.left (.right .nil))) (.tVar rfl)
    (.tSub (.tVar (m := D) rfl) ⟨rfl, rfl, rfl⟩ (fun _ h => h))) ?_ (fun h => by cases h) (fun h => by cases h)
  intro i m τ hi _
  match i with
  | 0 => simp at hi; obtain ⟨rfl, _⟩ := hi; exact ⟨rfl, fun _ => rfl⟩
  | 1 => simp at hi; obtain ⟨rfl, _⟩ := hi; exact ⟨rfl, fun h => by cases h⟩
  | n+2 => simp at hi

/-- Rejected: calling a closure twice when it uses up a once-only value. -/
theorem call_twice_rejected {bm m τ E} : ¬ HasType wsig []
    (.letIn bm (.lam D .unit (.tok 0))
      (.pair (.app (.var 0) .unitVal) (.app (.var 0) .unitVal))) m τ E := by
  intro h
  have := once_safety (n := 0) h (.step (.letVal .lam) .refl) (by simp [Expr.uses])
  revert this; decide

/-- Rejected: calling `resume` twice. -/
theorem resume_twice_rejected {m τ E} : ¬ HasType wsig []
    (.handle Wait (.letIn D (.perform Wait "wait" .unitVal) (.tok 0))
      (.pair (.app (.var 0) .unitVal) (.app (.var 0) .unitVal)) (.var 0)) m τ E := by
  intro h
  have := once_safety (n := 0) h (.step (.handlePerform (eff := Wait) (eff' := Wait)
    (op := "wait") (v := .unitVal) (ctx := .letRhs D .hole (.tok 0))
    (argTy := .unit) (retTy := .unit) .unit rfl trivial rfl) .refl) (by decide)
  revert this; decide

/-- Rejected: the operation clause and the return clause both using up one outside value.
    Both run when the handler resumes. -/
theorem clauses_share_rejected {bm m τ E} : ¬ HasType wsig []
    (.letIn bm (.tok 0) (.handle Wait (.perform Wait "wait" .unitVal)
      (.letIn D (.app (.var 0) .unitVal) (.var 3)) (.var 1))) m τ E := by
  intro h
  have := once_safety (n := 0) h (.step (.letVal .tok) .refl) (by simp [Expr.uses])
  revert this; decide

end CoreAsterion.Examples
