import CoreAsterion.Context
import CoreAsterion.Semantics

/-! # Free variables, shifting, weakening, and effect rows of values. -/

namespace CoreAsterion

theorem Mode.le_refl (m : Mode) : Mode.le m m := by
  obtain ⟨l, u, n⟩ := m
  cases l <;> cases u <;> cases n <;> exact ⟨rfl, rfl, rfl⟩

/-! ## Free variables of typed terms -/

/-- A term typed in `Γ` mentions no variable at or beyond `Γ.length`. -/
theorem occurs_typed {Sig Γ e m τ E} (h : HasType Sig Γ e m τ E) :
    ∀ j, Γ.length ≤ j → e.occurs j = false := by
  induction h with
  | @tVar Γ x _ _ hl =>
    intro j hj
    have : x < Γ.length := by
      rcases Nat.lt_or_ge x Γ.length with h | h
      · exact h
      · rw [List.getElem?_eq_none h] at hl; cases hl
    simp [Expr.occurs]; omega
  | tUnit | tBool | tI32 | tRef | tTok => intro j _; simp [Expr.occurs]
  | tSub _ _ _ ih => exact ih
  | tCross _ _ ih => exact ih
  | tLam _ _ _ _ ih => intro j hj; simpa [Expr.occurs] using ih (j + 1) (by simp; omega)
  | tApp hs _ _ ihf iha =>
    intro j hj; have := split_length hs
    simp [Expr.occurs, ihf j (by omega), iha j (by omega)]
  | tLet hs _ _ ihr ihb =>
    intro j hj; have := split_length hs
    simp [Expr.occurs, ihr j (by omega), ihb (j + 1) (by simp; omega)]
  | tRegion _ _ ih => intro j hj; simpa [Expr.occurs] using ih j hj
  | tPerform _ _ _ ih => intro j hj; simpa [Expr.occurs] using ih j hj
  | tPair hs _ _ iha ihb =>
    intro j hj; have := split_length hs
    simp [Expr.occurs, iha j (by omega), ihb j (by omega)]
  | tLetPair hs _ _ ihs ihb =>
    intro j hj; have := split_length hs
    simp [Expr.occurs, ihs j (by omega), ihb (j + 2) (by simp; omega)]
  | tInl _ ih => intro j hj; simpa [Expr.occurs] using ih j hj
  | tInr _ ih => intro j hj; simpa [Expr.occurs] using ih j hj
  | tCase hs _ _ _ ihs ihl ihr =>
    intro j hj; have := split_length hs
    simp [Expr.occurs, ihs j (by omega), ihl (j + 1) (by simp; omega),
      ihr (j + 1) (by simp; omega)]
  | tHandle hs _ _ _ _ _ _ _ _ _ ihb ihop ihret =>
    intro j hj; have := split_length hs
    simp [Expr.occurs, ihb j (by omega), ihop (j + 2) (by simp; omega),
      ihret (j + 1) (by simp; omega)]

/-- No free variables at all. -/
def Closed (e : Expr) : Prop := ∀ j, e.occurs j = false

theorem closed_of_typed {Sig e m τ E} (h : HasType Sig [] e m τ E) : Closed e :=
  fun j => occurs_typed h j (Nat.zero_le _)

/-! ## Shifting above the free variables is the identity -/

theorem Expr.shift_id (e : Expr) :
    ∀ d c, (∀ j, c ≤ j → e.occurs j = false) → e.shift d c = e := by
  induction e with
  | var i =>
    intro d c h
    by_cases hi : c ≤ i
    · have := h i hi; simp [Expr.occurs] at this
    · simp [Expr.shift]; omega
  | unitVal | boolVal | i32Val | ref | tok => intro _ _ _; rfl
  | lam _ _ b ih =>
    intro d c h; simp only [Expr.shift]; congr 1
    apply ih; intro j hj
    obtain ⟨j', rfl⟩ : ∃ j', j = j' + 1 := ⟨j - 1, by omega⟩
    simpa [Expr.occurs] using h j' (by omega)
  | app f a ihf iha =>
    intro d c h; simp only [Expr.shift]
    have h' := fun j hj => (by simpa [Expr.occurs] using h j hj :
      f.occurs j = false ∧ a.occurs j = false)
    rw [ihf d c (fun j hj => (h' j hj).1), iha d c (fun j hj => (h' j hj).2)]
  | letIn _ r b ihr ihb =>
    intro d c h; simp only [Expr.shift]
    have h' := fun j hj => (by simpa [Expr.occurs] using h j hj :
      r.occurs j = false ∧ b.occurs (j + 1) = false)
    rw [ihr d c (fun j hj => (h' j hj).1)]
    rw [ihb d (c + 1) (fun j hj => by
      obtain ⟨j', rfl⟩ : ∃ j', j = j' + 1 := ⟨j - 1, by omega⟩
      exact (h' j' (by omega)).2)]
  | pair a b iha ihb =>
    intro d c h; simp only [Expr.shift]
    have h' := fun j hj => (by simpa [Expr.occurs] using h j hj :
      a.occurs j = false ∧ b.occurs j = false)
    rw [iha d c (fun j hj => (h' j hj).1), ihb d c (fun j hj => (h' j hj).2)]
  | letPair s b ihs ihb =>
    intro d c h; simp only [Expr.shift]
    have h' := fun j hj => (by simpa [Expr.occurs] using h j hj :
      s.occurs j = false ∧ b.occurs (j + 2) = false)
    rw [ihs d c (fun j hj => (h' j hj).1)]
    rw [ihb d (c + 2) (fun j hj => by
      obtain ⟨j', rfl⟩ : ∃ j', j = j' + 2 := ⟨j - 2, by omega⟩
      exact (h' j' (by omega)).2)]
  | inl v _ ih =>
    intro d c h; simp only [Expr.shift]
    rw [ih d c (fun j hj => by simpa [Expr.occurs] using h j hj)]
  | inr v _ ih =>
    intro d c h; simp only [Expr.shift]
    rw [ih d c (fun j hj => by simpa [Expr.occurs] using h j hj)]
  | case s l r ihs ihl ihr =>
    intro d c h; simp only [Expr.shift]
    have h' := fun j hj => (by simpa [Expr.occurs, and_assoc] using h j hj :
      s.occurs j = false ∧ l.occurs (j + 1) = false ∧ r.occurs (j + 1) = false)
    rw [ihs d c (fun j hj => (h' j hj).1)]
    rw [ihl d (c + 1) (fun j hj => by
      obtain ⟨j', rfl⟩ : ∃ j', j = j' + 1 := ⟨j - 1, by omega⟩
      exact (h' j' (by omega)).2.1)]
    rw [ihr d (c + 1) (fun j hj => by
      obtain ⟨j', rfl⟩ : ∃ j', j = j' + 1 := ⟨j - 1, by omega⟩
      exact (h' j' (by omega)).2.2)]
  | region b ih =>
    intro d c h; simp only [Expr.shift]
    rw [ih d c (fun j hj => by simpa [Expr.occurs] using h j hj)]
  | perform _ _ a ih =>
    intro d c h; simp only [Expr.shift]
    rw [ih d c (fun j hj => by simpa [Expr.occurs] using h j hj)]
  | handle _ b o r ihb iho ihr =>
    intro d c h; simp only [Expr.shift]
    have h' := fun j hj => (by simpa [Expr.occurs, and_assoc] using h j hj :
      b.occurs j = false ∧ o.occurs (j + 2) = false ∧ r.occurs (j + 1) = false)
    rw [ihb d c (fun j hj => (h' j hj).1)]
    rw [iho d (c + 2) (fun j hj => by
      obtain ⟨j', rfl⟩ : ∃ j', j = j' + 2 := ⟨j - 2, by omega⟩
      exact (h' j' (by omega)).2.1)]
    rw [ihr d (c + 1) (fun j hj => by
      obtain ⟨j', rfl⟩ : ∃ j', j = j' + 1 := ⟨j - 1, by omega⟩
      exact (h' j' (by omega)).2.2)]

theorem Closed.shift {e : Expr} (h : Closed e) (d c : Nat) : e.shift d c = e :=
  e.shift_id d c (fun j _ => h j)

theorem EvalCtx.shift_id (ctx : EvalCtx) (e : Expr) (d c : Nat)
    (h : ∀ j, c ≤ j → (ctx.plug e).occurs j = false) : ctx.shift d c = ctx := by
  have up : ∀ (n : Nat) (P : Nat → Prop), (∀ j, c ≤ j → P (j + n)) → ∀ j, c + n ≤ j → P j :=
    fun n P hP j hj => by
      obtain ⟨j', rfl⟩ : ∃ j', j = j' + n := ⟨j - n, by omega⟩
      exact hP j' (by omega)
  induction ctx with
  | hole => rfl
  | appL c' a ih =>
    simp only [EvalCtx.plug, Expr.occurs, Bool.or_eq_false_iff] at h
    simp only [EvalCtx.shift]
    rw [ih (fun j hj => (h j hj).1), a.shift_id d c (fun j hj => (h j hj).2)]
  | appR f c' ih =>
    simp only [EvalCtx.plug, Expr.occurs, Bool.or_eq_false_iff] at h
    simp only [EvalCtx.shift]
    rw [ih (fun j hj => (h j hj).2), f.shift_id d c (fun j hj => (h j hj).1)]
  | letRhs _ c' b ih =>
    simp only [EvalCtx.plug, Expr.occurs, Bool.or_eq_false_iff] at h
    simp only [EvalCtx.shift]
    rw [ih (fun j hj => (h j hj).1),
      b.shift_id d (c + 1) (up 1 (fun j => b.occurs j = false) (fun j hj => (h j hj).2))]
  | pairL c' b ih =>
    simp only [EvalCtx.plug, Expr.occurs, Bool.or_eq_false_iff] at h
    simp only [EvalCtx.shift]
    rw [ih (fun j hj => (h j hj).1), b.shift_id d c (fun j hj => (h j hj).2)]
  | pairR a c' ih =>
    simp only [EvalCtx.plug, Expr.occurs, Bool.or_eq_false_iff] at h
    simp only [EvalCtx.shift]
    rw [ih (fun j hj => (h j hj).2), a.shift_id d c (fun j hj => (h j hj).1)]
  | letPairS c' b ih =>
    simp only [EvalCtx.plug, Expr.occurs, Bool.or_eq_false_iff] at h
    simp only [EvalCtx.shift]
    rw [ih (fun j hj => (h j hj).1),
      b.shift_id d (c + 2) (up 2 (fun j => b.occurs j = false) (fun j hj => (h j hj).2))]
  | inl c' _ ih =>
    simp only [EvalCtx.plug, Expr.occurs] at h
    simp only [EvalCtx.shift]; rw [ih h]
  | inr c' _ ih =>
    simp only [EvalCtx.plug, Expr.occurs] at h
    simp only [EvalCtx.shift]; rw [ih h]
  | caseS c' l r ih =>
    simp only [EvalCtx.plug, Expr.occurs, Bool.or_eq_false_iff] at h
    simp only [EvalCtx.shift]
    rw [ih (fun j hj => (h j hj).1.1),
      l.shift_id d (c + 1) (up 1 (fun j => l.occurs j = false) (fun j hj => (h j hj).1.2)),
      r.shift_id d (c + 1) (up 1 (fun j => r.occurs j = false) (fun j hj => (h j hj).2))]
  | region c' ih =>
    simp only [EvalCtx.plug, Expr.occurs] at h
    simp only [EvalCtx.shift]; rw [ih h]
  | perform _ _ c' ih =>
    simp only [EvalCtx.plug, Expr.occurs] at h
    simp only [EvalCtx.shift]; rw [ih h]
  | handle _ c' o r ih =>
    simp only [EvalCtx.plug, Expr.occurs, Bool.or_eq_false_iff] at h
    simp only [EvalCtx.shift]
    rw [ih (fun j hj => (h j hj).1.1),
      o.shift_id d (c + 2) (up 2 (fun j => o.occurs j = false) (fun j hj => (h j hj).1.2)),
      r.shift_id d (c + 1) (up 1 (fun j => r.occurs j = false) (fun j hj => (h j hj).2))]

/-! ## Weakening: appending outer bindings -/

/-- Adding bindings at the outer end of the context needs no shifting and preserves typing:
    any binding may be left unused. -/
theorem weaken_append {Sig Γ e m τ E} (h : HasType Sig Γ e m τ E) :
    ∀ (Θ : Ctx), HasType Sig (Γ ++ Θ) e m τ E := by
  induction h with
  | @tVar Γ x _ _ hl =>
    intro Θ
    have : x < Γ.length := by
      rcases Nat.lt_or_ge x Γ.length with h | h
      · exact h
      · rw [List.getElem?_eq_none h] at hl; cases hl
    exact .tVar (by rw [List.getElem?_append_left this]; exact hl)
  | tUnit => intro Θ; exact .tUnit
  | tBool => intro Θ; exact .tBool
  | tI32 => intro Θ; exact .tI32
  | tRef => intro Θ; exact .tRef
  | tTok => intro Θ; exact .tTok
  | tSub _ hle hsub ih => intro Θ; exact .tSub (ih Θ) hle hsub
  | tCross _ hc ih => intro Θ; exact .tCross (ih Θ) hc
  | @tLam Γ _ _ _ _ _ _ _ hb hcl hr ht ih =>
    intro Θ
    refine .tLam (ih Θ) ?_ hr ht
    intro i m τ hi hocc
    by_cases hlt : i < Γ.length
    · rw [List.getElem?_append_left hlt] at hi
      exact hcl i m τ hi hocc
    · have := occurs_typed hb (i + 1) (by simp; omega)
      rw [this] at hocc; contradiction
  | tApp hs _ _ ihf iha => intro Θ; exact .tApp (split_append hs Θ) (ihf Θ) (iha _)
  | tLet hs _ _ ihr ihb => intro Θ; exact .tLet (split_append hs Θ) (ihr Θ) (ihb _)
  | tRegion _ hl ih => intro Θ; exact .tRegion (ih Θ) hl
  | tPerform hs hm _ ih => intro Θ; exact .tPerform hs hm (ih Θ)
  | tPair hs _ _ iha ihb => intro Θ; exact .tPair (split_append hs Θ) (iha Θ) (ihb _)
  | tLetPair hs _ _ ihs ihb => intro Θ; exact .tLetPair (split_append hs Θ) (ihs Θ) (ihb _)
  | tInl _ ih => intro Θ; exact .tInl (ih Θ)
  | tInr _ ih => intro Θ; exact .tInr (ih Θ)
  | tCase hs _ _ _ ihs ihl ihr =>
    intro Θ; exact .tCase (split_append hs Θ) (ihs Θ) (ihl _) (ihr _)
  | @tHandle Γ _ _ _ _ opC retC _ _ _ _ _ _ _ _ _ hs hsig hE hb hop hret hcl hr hcap ht ihb ihop ihret =>
    intro Θ
    have horig := HasType.tHandle hs hsig hE hb hop hret hcl hr hcap ht
    have big : ∀ i, Γ.length ≤ i → (opC.occurs (i + 2) || retC.occurs (i + 1)) = false := by
      intro i hi
      have := occurs_typed horig i hi
      simp only [Expr.occurs, Bool.or_eq_false_iff] at this ⊢
      exact ⟨this.1.2, this.2⟩
    refine .tHandle (split_append hs Θ) hsig hE (ihb Θ) (ihop _) (ihret _) ?_ hr ?_ ht
    · intro i m τ hi hocc
      by_cases hlt : i < Γ.length
      · rw [List.getElem?_append_left hlt] at hi; exact hcl i m τ hi hocc
      · rw [occurs_typed horig i (by omega)] at hocc; contradiction
    · intro i m τ hi hocc
      by_cases hlt : i < Γ.length
      · rw [List.getElem?_append_left hlt] at hi; exact hcap i m τ hi hocc
      · rw [big i (by omega)] at hocc; contradiction

/-- A closed term typed in `[]` can be used in any context. -/
theorem weaken_closed {Sig e m τ E} (h : HasType Sig [] e m τ E) (Θ : Ctx) :
    HasType Sig Θ e m τ E :=
  weaken_append h Θ

/-! ## Consumed variables do not occur -/

/-- A typed term never mentions a variable whose slot is already consumed. -/
theorem occurs_consumed {Sig Γ e m τ E} (h : HasType Sig Γ e m τ E) :
    ∀ j, Γ[j]? = some Option.none → e.occurs j = false := by
  induction h with
  | @tVar Γ x _ _ hl =>
    intro j hj; have := hl
    by_cases hx : x = j
    · subst hx; rw [hj] at this; cases this
    · simp [Expr.occurs, hx]
  | tUnit | tBool | tI32 | tRef | tTok => intro j _; simp [Expr.occurs]
  | tSub _ _ _ ih => exact ih
  | tCross _ _ ih => exact ih
  | tLam _ _ _ _ ih => intro j hj; simpa [Expr.occurs] using ih (j + 1) (by simpa using hj)
  | tApp hs _ _ ih₁ ih₂ | tPair hs _ _ ih₁ ih₂ =>
    intro j hj; obtain ⟨h₁, h₂⟩ := split_none hs hj
    simp [Expr.occurs, ih₁ j h₁, ih₂ j h₂]
  | tLet hs _ _ ih₁ ih₂ =>
    intro j hj; obtain ⟨h₁, h₂⟩ := split_none hs hj
    simp [Expr.occurs, ih₁ j h₁, ih₂ (j + 1) (by simpa using h₂)]
  | tLetPair hs _ _ ih₁ ih₂ =>
    intro j hj; obtain ⟨h₁, h₂⟩ := split_none hs hj
    simp [Expr.occurs, ih₁ j h₁, ih₂ (j + 2) (by simpa using h₂)]
  | tRegion _ _ ih => intro j hj; simpa [Expr.occurs] using ih j hj
  | tPerform _ _ _ ih => intro j hj; simpa [Expr.occurs] using ih j hj
  | tInl _ ih => intro j hj; simpa [Expr.occurs] using ih j hj
  | tInr _ ih => intro j hj; simpa [Expr.occurs] using ih j hj
  | tCase hs _ _ _ ih₁ ih₂ ih₃ =>
    intro j hj; obtain ⟨h₁, h₂⟩ := split_none hs hj
    simp [Expr.occurs, ih₁ j h₁, ih₂ (j + 1) (by simpa using h₂), ih₃ (j + 1) (by simpa using h₂)]
  | tHandle hs _ _ _ _ _ _ _ _ _ ih₁ ih₂ ih₃ =>
    intro j hj; obtain ⟨h₁, h₂⟩ := split_none hs hj
    simp [Expr.occurs, ih₁ j h₁, ih₂ (j + 2) (by simpa using h₂), ih₃ (j + 1) (by simpa using h₂)]

/-! ## What a value holds determines its mode -/

theorem Mode.le_local {m₁ m₂ : Mode} (h : Mode.le m₁ m₂) (h₁ : m₁.loc = .local) :
    m₂.loc = .local := by
  have := h.1; rw [h₁] at this
  cases h₂ : m₂.loc with
  | «local» => rfl
  | global => rw [h₂] at this; simp [Locality.le] at this

theorem Mode.le_once {m₁ m₂ : Mode} (h : Mode.le m₁ m₂) (h₁ : m₁.cnt = .once) :
    m₂.cnt = .once := by
  have := h.2.2; rw [h₁] at this
  cases h₂ : m₂.cnt with
  | once => rfl
  | many => rw [h₂] at this; simp [Count.le] at this

/-- The mode a value must have if it holds a leaf of kind `q`. -/
def Mark.forces : Mark → Mode → Prop
  | .ref, m => m.loc = .local
  | .tok, m => m.cnt = .once

theorem Mark.forces_le {q : Mark} {m₁ m₂ : Mode} (h : Mode.le m₁ m₂) (h₁ : q.forces m₁) :
    q.forces m₂ := by
  cases q with
  | ref => exact Mode.le_local h h₁
  | tok => exact Mode.le_once h h₁

/-- A value that holds a reference is `local`; one that holds a resource is `once`. -/
theorem value_has {Sig Γ v m τ E q} (h : HasType Sig Γ v m τ E) (hv : IsValue v)
    (hr : v.has q = true) : q.forces m ∧ τ.crossesMode = false := by
  induction h with
  | tRef => cases q <;> simp [Expr.has] at hr; exact ⟨rfl, rfl⟩
  | tTok => cases q <;> simp [Expr.has] at hr; exact ⟨rfl, rfl⟩
  | tUnit | tBool | tI32 => simp [Expr.has] at hr
  | tSub _ hle _ ih => exact ⟨Mark.forces_le hle (ih hv hr).1, (ih hv hr).2⟩
  | tCross _ hc ih => rw [(ih hv hr).2] at hc; cases hc
  | tLam _ _ hl ht _ =>
    cases q with
    | ref => exact ⟨hl hr, rfl⟩
    | tok => exact ⟨ht hr, rfl⟩
  | tPair _ _ _ iha ihb =>
    cases hv with
    | pair h₁ h₂ =>
      simp only [Expr.has, Bool.or_eq_true] at hr
      rcases hr with hr | hr
      · have := iha h₁ hr; exact ⟨this.1, by simp [Ty.crossesMode, this.2]⟩
      · have := ihb h₂ hr; exact ⟨this.1, by simp [Ty.crossesMode, this.2]⟩
  | tInl _ ih => cases hv with | inl h₁ => have := ih h₁ hr; exact ⟨this.1, by simp [Ty.crossesMode, this.2]⟩
  | tInr _ ih => cases hv with | inr h₁ => have := ih h₁ hr; exact ⟨this.1, by simp [Ty.crossesMode, this.2]⟩
  | _ => cases hv

theorem affine_of_once {m : Mode} (h : m.cnt = .once) : m.affine = true := by
  simp [Mode.affine, h]

/-! ## Values are pure -/

theorem row_value {Sig Γ v m τ E} (h : HasType Sig Γ v m τ E) (hv : IsValue v) :
    HasType Sig Γ v m τ [] := by
  induction h with
  | tUnit => exact .tUnit
  | tBool => exact .tBool
  | tI32 => exact .tI32
  | tRef => exact .tRef
  | tTok => exact .tTok
  | tLam hb hcl hr ht => exact .tLam hb hcl hr ht
  | tSub _ hle _ ih => exact .tSub (ih hv) hle (fun _ h => h)
  | tCross _ hc ih => exact .tCross (ih hv) hc
  | tPair hs _ _ iha ihb => cases hv with | pair h₁ h₂ => exact .tPair hs (iha h₁) (ihb h₂)
  | tInl _ ih => cases hv with | inl h₁ => exact .tInl (ih h₁)
  | tInr _ ih => cases hv with | inr h₁ => exact .tInr (ih h₁)
  | _ => cases hv

end CoreAsterion
