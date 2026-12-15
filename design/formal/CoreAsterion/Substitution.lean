import CoreAsterion.Weakening

/-! # Substitution of closed values -/

namespace CoreAsterion

/-- Index of variable `j` of `e.subst k v` back in `e`. -/
def liftIdx (k j : Nat) : Nat := if j < k then j else j + 1

theorem liftIdx_succ (k j : Nat) : liftIdx (k + 1) (j + 1) = liftIdx k j + 1 := by
  unfold liftIdx; split <;> split <;> omega

theorem liftIdx_add2 (k j : Nat) : liftIdx (k + 2) (j + 2) = liftIdx k j + 2 := by
  unfold liftIdx; split <;> split <;> omega

/-- Substituting a closed value introduces no free variables. -/
theorem occurs_subst {v : Expr} (hv : Closed v) (e : Expr) :
    ∀ k j, (e.subst k v).occurs j = true → e.occurs (liftIdx k j) = true := by
  induction e with
  | var i =>
    intro k j h
    unfold Expr.subst at h
    by_cases h1 : i = k
    · subst h1; simp [hv j] at h
    · by_cases h2 : i > k
      · simp [h1, h2, Expr.occurs] at h
        simp [Expr.occurs, liftIdx]; split <;> omega
      · simp [h1, h2, Expr.occurs] at h
        simp [Expr.occurs, liftIdx]; split <;> omega
  | unitVal | boolVal | i32Val | ref | tok => intro k j h; simp [Expr.subst, Expr.occurs] at h
  | lam _ _ b ih =>
    intro k j h
    simp only [Expr.subst, Expr.occurs, hv.shift] at h ⊢
    have := ih (k + 1) (j + 1) h; rwa [liftIdx_succ] at this
  | app f a ihf iha =>
    intro k j h
    simp only [Expr.subst, Expr.occurs, Bool.or_eq_true] at h ⊢
    rcases h with h | h
    · exact .inl (ihf k j h)
    · exact .inr (iha k j h)
  | letIn _ r b ihr ihb =>
    intro k j h
    simp only [Expr.subst, Expr.occurs, Bool.or_eq_true, hv.shift] at h ⊢
    rcases h with h | h
    · exact .inl (ihr k j h)
    · have := ihb (k + 1) (j + 1) h; rw [liftIdx_succ] at this; exact .inr this
  | pair a b iha ihb =>
    intro k j h
    simp only [Expr.subst, Expr.occurs, Bool.or_eq_true] at h ⊢
    rcases h with h | h
    · exact .inl (iha k j h)
    · exact .inr (ihb k j h)
  | letPair s b ihs ihb =>
    intro k j h
    simp only [Expr.subst, Expr.occurs, Bool.or_eq_true, hv.shift] at h ⊢
    rcases h with h | h
    · exact .inl (ihs k j h)
    · have := ihb (k + 2) (j + 2) h; rw [liftIdx_add2] at this; exact .inr this
  | inl _ _ ih =>
    intro k j h; simp only [Expr.subst, Expr.occurs] at h ⊢; exact ih k j h
  | inr _ _ ih =>
    intro k j h; simp only [Expr.subst, Expr.occurs] at h ⊢; exact ih k j h
  | case s l r ihs ihl ihr =>
    intro k j h
    simp only [Expr.subst, Expr.occurs, Bool.or_eq_true, hv.shift] at h ⊢
    rcases h with (h | h) | h
    · exact .inl (.inl (ihs k j h))
    · have := ihl (k + 1) (j + 1) h; rw [liftIdx_succ] at this; exact .inl (.inr this)
    · have := ihr (k + 1) (j + 1) h; rw [liftIdx_succ] at this; exact .inr this
  | region _ ih =>
    intro k j h; simp only [Expr.subst, Expr.occurs] at h ⊢; exact ih k j h
  | perform _ _ _ ih =>
    intro k j h; simp only [Expr.subst, Expr.occurs] at h ⊢; exact ih k j h
  | handle _ b o r ihb iho ihr =>
    intro k j h
    simp only [Expr.subst, Expr.occurs, Bool.or_eq_true, hv.shift] at h ⊢
    rcases h with (h | h) | h
    · exact .inl (.inl (ihb k j h))
    · have := iho (k + 2) (j + 2) h; rw [liftIdx_add2] at this; exact .inl (.inr this)
    · have := ihr (k + 1) (j + 1) h; rw [liftIdx_succ] at this; exact .inr this

/-- Marked leaves in `e.subst k v` come from `e`, or from `v` at an occurrence of `k`. -/
theorem has_subst {q : Mark} {v : Expr} (hv : Closed v) (e : Expr) :
    ∀ k, (e.subst k v).has q = true → e.has q = true ∨ (e.occurs k = true ∧ v.has q = true) := by
  induction e with
  | var i =>
    intro k h
    unfold Expr.subst at h
    by_cases h1 : i = k
    · subst h1; simp at h; exact .inr ⟨by simp [Expr.occurs], h⟩
    · by_cases h2 : i > k <;> simp [h1, h2, Expr.has] at h
  | unitVal | boolVal | i32Val => intro k h; simp [Expr.subst, Expr.has] at h
  | ref | tok => intro k h; exact .inl h
  | lam _ _ b ih =>
    intro k h; simp only [Expr.subst, Expr.has, Expr.occurs, hv.shift] at h ⊢; exact ih _ h
  | inl _ _ ih | inr _ _ ih | region _ ih | perform _ _ _ ih =>
    intro k h; simp only [Expr.subst, Expr.has, Expr.occurs] at h ⊢; exact ih _ h
  | app _ _ ih₁ ih₂ | pair _ _ ih₁ ih₂ | letIn _ _ _ ih₁ ih₂ | letPair _ _ ih₁ ih₂ =>
    intro k h
    simp only [Expr.subst, Expr.has, Expr.occurs, hv.shift, Bool.or_eq_true] at h ⊢
    rcases h with h | h
    · rcases ih₁ _ h with h | h
      · exact .inl (.inl h)
      · exact .inr ⟨.inl h.1, h.2⟩
    · rcases ih₂ _ h with h | h
      · exact .inl (.inr h)
      · exact .inr ⟨.inr h.1, h.2⟩
  | case _ _ _ ih₁ ih₂ ih₃ | handle _ _ _ _ ih₁ ih₂ ih₃ =>
    intro k h
    simp only [Expr.subst, Expr.has, Expr.occurs, hv.shift, Bool.or_eq_true] at h ⊢
    rcases h with (h | h) | h
    · rcases ih₁ _ h with h | h
      · exact .inl (.inl (.inl h))
      · exact .inr ⟨.inl (.inl h.1), h.2⟩
    · rcases ih₂ _ h with h | h
      · exact .inl (.inl (.inr h))
      · exact .inr ⟨.inl (.inr h.1), h.2⟩
    · rcases ih₃ _ h with h | h
      · exact .inl (.inr h)
      · exact .inr ⟨.inr h.1, h.2⟩

theorem eraseIdx_cons2 {α} (a b : α) (l : List α) (k : Nat) :
    (a :: b :: l).eraseIdx (k + 2) = a :: b :: l.eraseIdx k := rfl

theorem getElem?_cons2 {α} (a b : α) (l : List α) (k : Nat) :
    (a :: b :: l)[k + 2]? = l[k]? := by simp

/-- **Substitution.** Replacing variable `k` — whose slot is consumed or holds `(mv, τv)` —
    by a closed value of that mode and type preserves typing, and erases the slot. -/
theorem subst_typed {Sig v mv τv} (hval : IsValue v) (hv : HasType Sig [] v mv τv []) {Γ e m τ E}
    (h : HasType Sig Γ e m τ E) :
    ∀ k s, Γ[k]? = some s → (s = Option.none ∨ s = Option.some (mv, τv)) →
      HasType Sig (Γ.eraseIdx k) (e.subst k v) m τ E := by
  have hvc := closed_of_typed hv
  induction h with
  | @tVar Γ x m τ hl =>
    intro k s hk hs
    by_cases hx : x = k
    · subst hx
      rw [hk] at hl; cases hl
      rcases hs with h | h
      · cases h
      · cases h; simpa [Expr.subst] using weaken_closed hv _
    · by_cases h1 : x < k
      · have h2 : ¬ x > k := by omega
        simp only [Expr.subst, beq_iff_eq, hx, h2, ite_false]
        exact .tVar (by rw [List.getElem?_eraseIdx]; simp [h1, hl])
      · have h2 : x > k := by omega
        simp only [Expr.subst, beq_iff_eq, hx, h2, ite_false, ite_true]
        refine .tVar ?_
        rw [List.getElem?_eraseIdx]
        have h3 : ¬ x - 1 < k := by omega
        have h4 : x - 1 + 1 = x := by omega
        simp [h3, h4, hl]
  | tUnit => intro k _ _ _; exact .tUnit
  | tBool => intro k _ _ _; exact .tBool
  | tI32 => intro k _ _ _; exact .tI32
  | tRef => intro k _ _ _; exact .tRef
  | tTok => intro k _ _ _; exact .tTok
  | tSub _ hle hsub ih => intro k s hk hs; exact .tSub (ih k s hk hs) hle hsub
  | tCross _ hc ih => intro k s hk hs; exact .tCross (ih k s hk hs) hc
  | @tLam Γ argM argT retM retT body fnM E hb hcl hr ht ih =>
    intro k s hk hs
    simp only [Expr.subst, hvc.shift]
    have hb' := ih (k + 1) s (by simpa using hk) hs
    rw [List.eraseIdx_cons_succ] at hb'
    -- if `v` is put under this binder, the closure captured variable `k`
    have cap : body.occurs (k + 1) = true →
        mv.loc.le fnM.loc = true ∧ (mv.affine = true → fnM.cnt = .once) := by
      intro hocc
      rcases hs with rfl | rfl
      · rw [occurs_consumed hb (k + 1) (by simpa using hk)] at hocc; cases hocc
      · exact hcl k mv τv hk hocc
    refine .tLam hb' ?_ ?_ ?_
    · intro i m' τ' hi hocc
      rw [List.getElem?_eraseIdx] at hi
      have := occurs_subst hvc body (k + 1) (i + 1) hocc
      rw [liftIdx_succ] at this
      unfold liftIdx at this
      by_cases hik : i < k
      · simp [hik] at hi this; exact hcl i m' τ' hi this
      · simp [hik] at hi this; exact hcl (i + 1) m' τ' hi this
    · intro href
      rcases has_subst hvc body (k + 1) href with h | ⟨hocc, hvr⟩
      · exact hr h
      · have h1 := (cap hocc).1
        have h2 : mv.loc = .local := (value_has hv hval hvr).1
        rw [h2] at h1
        cases h3 : fnM.loc with
        | «local» => rfl
        | global => rw [h3] at h1; simp [Locality.le] at h1
    · intro htok
      rcases has_subst hvc body (k + 1) htok with h | ⟨hocc, hvr⟩
      · exact ht h
      · exact (cap hocc).2 (affine_of_once (value_has hv hval hvr).1)
  | tApp hs _ _ ihf iha =>
    intro k s hk hs'
    obtain ⟨⟨s₁, hk₁, hs₁⟩, ⟨s₂, hk₂, hs₂⟩⟩ := split_slot hs hk hs'
    exact .tApp (split_eraseIdx hs k) (ihf k s₁ hk₁ hs₁) (iha k s₂ hk₂ hs₂)
  | tLet hs _ _ ihr ihb =>
    intro k s hk hs'
    obtain ⟨⟨s₁, hk₁, hs₁⟩, ⟨s₂, hk₂, hs₂⟩⟩ := split_slot hs hk hs'
    simp only [Expr.subst, hvc.shift]
    have hb' := ihb (k + 1) s₂ (by simpa using hk₂) hs₂
    rw [List.eraseIdx_cons_succ] at hb'
    exact .tLet (split_eraseIdx hs k) (ihr k s₁ hk₁ hs₁) hb'
  | tRegion _ hl ih => intro k s hk hs; exact .tRegion (ih k s hk hs) hl
  | tPerform hsig hm _ ih => intro k s hk hs; exact .tPerform hsig hm (ih k s hk hs)
  | tPair hs _ _ iha ihb =>
    intro k s hk hs'
    obtain ⟨⟨s₁, hk₁, hs₁⟩, ⟨s₂, hk₂, hs₂⟩⟩ := split_slot hs hk hs'
    exact .tPair (split_eraseIdx hs k) (iha k s₁ hk₁ hs₁) (ihb k s₂ hk₂ hs₂)
  | tLetPair hs _ _ ihs ihb =>
    intro k s hk hs'
    obtain ⟨⟨s₁, hk₁, hs₁⟩, ⟨s₂, hk₂, hs₂⟩⟩ := split_slot hs hk hs'
    simp only [Expr.subst, hvc.shift]
    have hb' := ihb (k + 2) s₂ (by rw [getElem?_cons2]; exact hk₂) hs₂
    rw [eraseIdx_cons2] at hb'
    exact .tLetPair (split_eraseIdx hs k) (ihs k s₁ hk₁ hs₁) hb'
  | tInl _ ih => intro k s hk hs; exact .tInl (ih k s hk hs)
  | tInr _ ih => intro k s hk hs; exact .tInr (ih k s hk hs)
  | tCase hs _ _ _ ihs ihl ihr =>
    intro k s hk hs'
    obtain ⟨⟨s₁, hk₁, hs₁⟩, ⟨s₂, hk₂, hs₂⟩⟩ := split_slot hs hk hs'
    simp only [Expr.subst, hvc.shift]
    have hl' := ihl (k + 1) s₂ (by simpa using hk₂) hs₂
    have hr' := ihr (k + 1) s₂ (by simpa using hk₂) hs₂
    rw [List.eraseIdx_cons_succ] at hl' hr'
    exact .tCase (split_eraseIdx hs k) (ihs k s₁ hk₁ hs₁) hl' hr'
  | @tHandle Γ _ _ eff body opC retC _ _ _ _ _ _ _ _ ℓ hs hsig hE hb hop hret hcl hr hcap ht ihb ihop ihret =>
    intro k s hk hs'
    have horig := HasType.tHandle hs hsig hE hb hop hret hcl hr hcap ht
    have hcl' : ∀ i m τ, (Γ.eraseIdx k)[i]? = some (some (m, τ)) →
        ((Expr.handle eff body opC retC).subst k v).occurs i = true → m.loc.le ℓ = true := by
      intro i m' τ' hi hocc
      rw [List.getElem?_eraseIdx] at hi
      have := occurs_subst hvc _ k i hocc
      unfold liftIdx at this
      by_cases hik : i < k
      · simp only [hik, ite_true] at hi this; exact hcl i m' τ' hi this
      · simp only [hik, ite_false] at hi this; exact hcl (i + 1) m' τ' hi this
    have hr' : ((Expr.handle eff body opC retC).subst k v).has .ref = true → ℓ = .local := by
      intro href
      rcases has_subst hvc _ k href with h | ⟨hocc, hvr⟩
      · exact hr h
      · rcases hs' with rfl | rfl
        · rw [occurs_consumed horig k hk] at hocc; cases hocc
        · have h1 := hcl k mv τv hk hocc
          have h2 : mv.loc = .local := (value_has hv hval hvr).1
          rw [h2] at h1
          cases ℓ with
          | «local» => rfl
          | global => simp [Locality.le] at h1
    have hcap' : ∀ i m τ, (Γ.eraseIdx k)[i]? = some (some (m, τ)) →
        ((opC.subst (k + 2) v).occurs (i + 2) || (retC.subst (k + 1) v).occurs (i + 1)) = true →
        m.affine = false := by
      intro i m' τ' hi hocc
      rw [List.getElem?_eraseIdx] at hi
      have hocc' : (opC.occurs (liftIdx k i + 2) || retC.occurs (liftIdx k i + 1)) = true := by
        simp only [Bool.or_eq_true] at hocc ⊢
        rcases hocc with h | h
        · have := occurs_subst hvc _ _ _ h; rw [liftIdx_add2] at this; exact .inl this
        · have := occurs_subst hvc _ _ _ h; rw [liftIdx_succ] at this; exact .inr this
      unfold liftIdx at hocc'
      by_cases hik : i < k
      · simp only [hik, ite_true] at hi hocc'; exact hcap i m' τ' hi hocc'
      · simp only [hik, ite_false] at hi hocc'; exact hcap (i + 1) m' τ' hi hocc'
    have ht' : ((opC.subst (k + 2) v).has .tok || (retC.subst (k + 1) v).has .tok) = false := by
      cases hc : ((opC.subst (k + 2) v).has .tok || (retC.subst (k + 1) v).has .tok) with
      | false => rfl
      | true =>
        exfalso
        have key : (opC.occurs (k + 2) || retC.occurs (k + 1)) = true ∧ v.has .tok = true := by
          simp only [Bool.or_eq_true, Bool.or_eq_false_iff] at hc ht ⊢
          rcases hc with h | h
          · rcases has_subst hvc _ _ h with h | h
            · rw [ht.1] at h; cases h
            · exact ⟨.inl h.1, h.2⟩
          · rcases has_subst hvc _ _ h with h | h
            · rw [ht.2] at h; cases h
            · exact ⟨.inr h.1, h.2⟩
        rcases hs' with rfl | rfl
        · have := occurs_consumed horig k hk
          simp only [Expr.occurs, Bool.or_eq_false_iff] at this
          simp [this.1.2, this.2] at key
        · have := hcap k mv τv hk key.1
          rw [affine_of_once (value_has hv hval key.2).1] at this; cases this
    simp only [Expr.subst, hvc.shift] at hcl' hr'
    obtain ⟨⟨s₁, hk₁, hs₁⟩, ⟨s₂, hk₂, hs₂⟩⟩ := split_slot hs hk hs'
    simp only [Expr.subst, hvc.shift]
    have hop' := ihop (k + 2) s₂ (by rw [getElem?_cons2]; exact hk₂) hs₂
    have hret' := ihret (k + 1) s₂ (by simpa using hk₂) hs₂
    rw [eraseIdx_cons2] at hop'
    rw [List.eraseIdx_cons_succ] at hret'
    exact .tHandle (split_eraseIdx hs k) hsig hE (ihb k s₁ hk₁ hs₁) hop' hret' hcl' hr' hcap' ht'

/-- Substitution for the innermost binder of a one-binding context. -/
theorem subst_typed0 {Sig v mv τv e m τ E} (hval : IsValue v) (hv : HasType Sig [] v mv τv [])
    (h : HasType Sig [some (mv, τv)] e m τ E) : HasType Sig [] (e.subst 0 v) m τ E :=
  subst_typed hval hv h 0 _ rfl (.inr rfl)

end CoreAsterion
