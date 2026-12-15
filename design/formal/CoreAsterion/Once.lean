import CoreAsterion.Soundness

/-! # `once` safety [MODE-21], [EFF-14]

`tok n` is a resource with identity `n`. We count how often `n` can be used in any single run
of a program and show that no reduction step ever increases that count: a value that may only
be used once is never duplicated — not by closures, not by handlers, not by paused code. -/

namespace CoreAsterion

/-- Most uses of resource `n` in any one run. Only one branch of a `case` runs, so branches
    count as their maximum; everything else adds up. -/
def Expr.uses (n : Nat) : Expr → Nat
  | .tok i => if i = n then 1 else 0
  | .var _ | .unitVal | .boolVal _ | .i32Val _ | .ref _ => 0
  | .lam _ _ b => b.uses n
  | .app f a => f.uses n + a.uses n
  | .letIn _ r b => r.uses n + b.uses n
  | .pair a b => a.uses n + b.uses n
  | .letPair s b => s.uses n + b.uses n
  | .inl v _ | .inr v _ => v.uses n
  | .case s l r => s.uses n + max (l.uses n) (r.uses n)
  | .region b => b.uses n
  | .perform _ _ a => a.uses n
  | .handle _ b o r => b.uses n + o.uses n + r.uses n

/-- The same count for a variable. -/
def Expr.vuses (k : Nat) : Expr → Nat
  | .var i => if i = k then 1 else 0
  | .tok _ | .unitVal | .boolVal _ | .i32Val _ | .ref _ => 0
  | .lam _ _ b => b.vuses (k + 1)
  | .app f a => f.vuses k + a.vuses k
  | .letIn _ r b => r.vuses k + b.vuses (k + 1)
  | .pair a b => a.vuses k + b.vuses k
  | .letPair s b => s.vuses k + b.vuses (k + 2)
  | .inl v _ | .inr v _ => v.vuses k
  | .case s l r => s.vuses k + max (l.vuses (k + 1)) (r.vuses (k + 1))
  | .region b => b.vuses k
  | .perform _ _ a => a.vuses k
  | .handle _ b o r => b.vuses k + o.vuses (k + 2) + r.vuses (k + 1)

theorem uses_zero {n : Nat} (e : Expr) : e.has .tok = false → e.uses n = 0 := by
  induction e with
  | tok => intro h; simp [Expr.has] at h
  | _ => intro h; simp_all [Expr.has, Expr.uses]

theorem vuses_zero (e : Expr) : ∀ k, e.occurs k = false → e.vuses k = 0 := by
  induction e with
  | _ => intro k h; simp_all [Expr.occurs, Expr.vuses]

theorem uses_shift {n : Nat} (e : Expr) : ∀ d c, (e.shift d c).uses n = e.uses n := by
  induction e with
  | var i => intro d c; simp only [Expr.shift]; split <;> rfl
  | _ => intros; simp_all [Expr.shift, Expr.uses]

theorem uses_ctxShift {n : Nat} (ctx : EvalCtx) (e : Expr) (d c : Nat) :
    ((ctx.shift d c).plug e).uses n = (ctx.plug e).uses n := by
  induction ctx with
  | hole => rfl
  | _ => simp_all [EvalCtx.shift, EvalCtx.plug, Expr.uses, uses_shift]

theorem uses_subst {n : Nat} (e : Expr) :
    ∀ k v, (e.subst k v).uses n ≤ e.uses n + e.vuses k * v.uses n := by
  have two : ∀ {a b x y v p q : Nat}, a ≤ x + p * v → b ≤ y + q * v →
      a + b ≤ x + y + (p + q) * v := by
    intro a b x y v p q h₁ h₂; rw [Nat.add_mul]; omega
  have mx : ∀ {a b x y v p q : Nat}, a ≤ x + p * v → b ≤ y + q * v →
      max a b ≤ max x y + max p q * v := by
    intro a b x y v p q h₁ h₂
    have h3 := Nat.mul_le_mul_right v (Nat.le_max_left p q)
    have h4 := Nat.mul_le_mul_right v (Nat.le_max_right p q)
    omega
  induction e with
  | var i =>
    intro k v; simp only [Expr.subst, Expr.vuses, Expr.uses]
    by_cases h : i = k
    · simp [h]
    · by_cases h2 : i > k <;> simp [h, h2, Expr.uses]
  | tok | unitVal | boolVal | i32Val | ref => intro k v; simp [Expr.subst, Expr.uses, Expr.vuses]
  | lam _ _ b ih =>
    intro k v; have := ih (k + 1) (v.shift 1 0); rw [uses_shift] at this
    simpa [Expr.subst, Expr.uses, Expr.vuses] using this
  | inl _ _ ih | inr _ _ ih | region _ ih | perform _ _ _ ih => intro k v; exact ih k v
  | app _ _ ih₁ ih₂ | pair _ _ ih₁ ih₂ => intro k v; exact two (ih₁ k v) (ih₂ k v)
  | letIn _ _ _ ih₁ ih₂ =>
    intro k v; have := ih₂ (k + 1) (v.shift 1 0); rw [uses_shift] at this
    exact two (ih₁ k v) this
  | letPair _ _ ih₁ ih₂ =>
    intro k v; have := ih₂ (k + 2) (v.shift 2 0); rw [uses_shift] at this
    exact two (ih₁ k v) this
  | case _ _ _ ih₁ ih₂ ih₃ =>
    intro k v
    have h₂ := ih₂ (k + 1) (v.shift 1 0); have h₃ := ih₃ (k + 1) (v.shift 1 0)
    rw [uses_shift] at h₂ h₃
    exact two (ih₁ k v) (mx h₂ h₃)
  | handle _ _ _ _ ih₁ ih₂ ih₃ =>
    intro k v
    have h₂ := ih₂ (k + 2) (v.shift 2 0); have h₃ := ih₃ (k + 1) (v.shift 1 0)
    rw [uses_shift] at h₂ h₃
    exact two (two (ih₁ k v) h₂) h₃

/-- The type system's promise: a `unique` or `once` variable is used at most once per run. -/
theorem vuses_le_one {Sig Γ e m τ E} (h : HasType Sig Γ e m τ E) :
    ∀ k mk τk, Γ[k]? = some (some (mk, τk)) → mk.affine = true → e.vuses k ≤ 1 := by
  have split : ∀ {Γ Γ₁ Γ₂ : Ctx} {e₁ e₂ : Expr} {m₁ τ₁ E₁ k mk τk} (j : Nat),
      CtxSplit Γ Γ₁ Γ₂ → Γ[k]? = some (some (mk, τk)) → mk.affine = true →
      HasType Sig Γ₁ e₁ m₁ τ₁ E₁ →
      (Γ₁[k]? = some (some (mk, τk)) → e₁.vuses k ≤ 1) →
      (Γ₂[k]? = some (some (mk, τk)) → e₂.vuses j ≤ 1) →
      (Γ₂[k]? = some Option.none → e₂.vuses j = 0) →
      e₁.vuses k + e₂.vuses j ≤ 1 := by
    intro Γ Γ₁ Γ₂ e₁ e₂ m₁ τ₁ E₁ k mk τk j hs hk ha h₁ i₁ i₂ z₂
    rcases split_affine hs ha hk with ⟨a, b⟩ | ⟨a, b⟩
    · have := i₁ a; have := z₂ b; omega
    · have := vuses_zero _ _ (occurs_consumed h₁ k a); have := i₂ b; omega
  induction h with
  | tVar => intro k _ _ _ _; simp only [Expr.vuses]; split <;> omega
  | tUnit | tBool | tI32 | tRef | tTok => intro k _ _ _ _; simp [Expr.vuses]
  | tSub _ _ _ ih => exact ih
  | tCross _ _ ih => exact ih
  | tLam _ _ _ _ ih => intro k mk τk hk ha; exact ih (k + 1) mk τk (by simpa using hk) ha
  | tRegion _ _ ih | tPerform _ _ _ ih | tInl _ ih | tInr _ ih =>
    intro k mk τk hk ha; exact ih k mk τk hk ha
  | tApp hs h₁ h₂ i₁ i₂ | tPair hs h₁ h₂ i₁ i₂ =>
    intro k mk τk hk ha
    exact split k hs hk ha h₁ (fun h => i₁ _ _ _ h ha) (fun h => i₂ _ _ _ h ha)
      (fun h => vuses_zero _ _ (occurs_consumed h₂ k h))
  | tLet hs h₁ h₂ i₁ i₂ =>
    intro k mk τk hk ha
    exact split (k + 1) hs hk ha h₁ (fun h => i₁ _ _ _ h ha)
      (fun h => i₂ (k + 1) _ _ (by simpa using h) ha)
      (fun h => vuses_zero _ _ (occurs_consumed h₂ (k + 1) (by simpa using h)))
  | tLetPair hs h₁ h₂ i₁ i₂ =>
    intro k mk τk hk ha
    exact split (k + 2) hs hk ha h₁ (fun h => i₁ _ _ _ h ha)
      (fun h => i₂ (k + 2) _ _ (by simpa using h) ha)
      (fun h => vuses_zero _ _ (occurs_consumed h₂ (k + 2) (by simpa using h)))
  | tCase hs h₁ h₂ h₃ i₁ i₂ i₃ =>
    intro k mk τk hk ha
    simp only [Expr.vuses]
    rcases split_affine hs ha hk with ⟨a, b⟩ | ⟨a, b⟩
    · have := i₁ _ _ _ a ha
      have := vuses_zero _ _ (occurs_consumed h₂ (k + 1) (by simpa using b))
      have := vuses_zero _ _ (occurs_consumed h₃ (k + 1) (by simpa using b))
      omega
    · have := vuses_zero _ _ (occurs_consumed h₁ k a)
      have := i₂ (k + 1) _ _ (by simpa using b) ha
      have := i₃ (k + 1) _ _ (by simpa using b) ha
      omega
  | @tHandle _ _ _ _ _ opC retC _ _ _ _ _ _ _ _ _ hs _ _ h₁ _ _ _ _ hcap _ i₁ _ _ =>
    intro k mk τk hk ha
    have hz : (opC.occurs (k + 2) || retC.occurs (k + 1)) = false := by
      cases hc : (opC.occurs (k + 2) || retC.occurs (k + 1)) with
      | false => rfl
      | true => have := hcap k mk τk hk hc; rw [ha] at this; cases this
    simp only [Bool.or_eq_false_iff] at hz
    simp only [Expr.vuses, vuses_zero _ _ hz.1, vuses_zero _ _ hz.2]
    rcases split_affine hs ha hk with ⟨a, _⟩ | ⟨a, _⟩
    · have := i₁ _ _ _ a ha; omega
    · have := vuses_zero _ _ (occurs_consumed h₁ k a); omega

/-- Substituting a value never duplicates a resource it holds. -/
theorem uses_subst_typed {Sig Γ e m τ E v mv τv Ev n k} (hv : IsValue v)
    (htv : HasType Sig [] v mv τv Ev) (h : HasType Sig Γ e m τ E)
    (hk : Γ[k]? = some (some (mv, τv))) :
    (e.subst k v).uses n ≤ e.uses n + v.uses n := by
  have h1 := uses_subst (n := n) e k v
  cases ht : v.has .tok with
  | false => rw [uses_zero v ht] at h1 ⊢; omega
  | true =>
    have h2 := vuses_le_one h k mv τv hk (affine_of_once (value_has htv hv ht).1)
    have h3 := Nat.mul_le_mul_right (v.uses n) h2
    omega

theorem uses_plug {n : Nat} (ctx : EvalCtx) {e e' : Expr} (h : e'.uses n ≤ e.uses n) :
    (ctx.plug e').uses n ≤ (ctx.plug e).uses n := by
  induction ctx with
  | hole => exact h
  | _ => simp only [EvalCtx.plug, Expr.uses]; omega

/-- **No duplication.** No step of a well-typed program increases how often any once-only
    resource can be used. -/
theorem uses_step {Sig e e'} (hs : Step Sig e e') :
    ∀ {m τ E}, HasType Sig [] e m τ E → ∀ n, e'.uses n ≤ e.uses n := by
  induction hs with
  | cong _ ih =>
    intro m τ E h n; obtain ⟨_, _, _, he, _⟩ := decompose _ h; exact uses_plug _ (ih he n)
  | regionVal _ => intro m τ E _ n; exact Nat.le_refl _
  | @beta bm ty body v hv =>
    intro m τ E h n
    generalize hΓ : ([] : Ctx) = Γ at h
    generalize hx : Expr.app (.lam bm ty body) v = x at h
    induction h with
    | tSub _ _ _ ih => exact ih hΓ hx
    | tCross _ _ ih => exact ih hΓ hx
    | tApp hs hf ha =>
      cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      obtain ⟨rfl, rfl, hb⟩ := lam_inv hf rfl rfl
      exact uses_subst_typed hv ha hb rfl
    | _ => cases hx
  | @letVal bm v body hv =>
    intro m τ E h n
    generalize hΓ : ([] : Ctx) = Γ at h
    generalize hx : Expr.letIn bm v body = x at h
    induction h with
    | tSub _ _ _ ih => exact ih hΓ hx
    | tCross _ _ ih => exact ih hΓ hx
    | tLet hs hr hb =>
      cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      have := uses_subst_typed (n := n) (k := 0) hv hr hb rfl
      simp only [Expr.uses]; omega
    | _ => cases hx
  | @letPairVal v₁ v₂ body hv₁ hv₂ =>
    intro m τ E h n
    generalize hΓ : ([] : Ctx) = Γ at h
    generalize hx : Expr.letPair (.pair v₁ v₂) body = x at h
    induction h with
    | tSub _ _ _ ih => exact ih hΓ hx
    | tCross _ _ ih => exact ih hΓ hx
    | tLetPair hs hsc hb =>
      cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      obtain ⟨h₁, h₂⟩ := pair_inv hsc rfl rfl rfl
      have h₁' := row_value h₁ hv₁
      rw [(closed_of_typed h₁').shift]
      have a := uses_subst_typed (n := n) hv₁ h₁ hb (k := 1) rfl
      have b := uses_subst_typed (n := n) hv₂ h₂ (subst_typed hv₁ h₁' hb 1 _ rfl (.inr rfl)) (k := 0) rfl
      simp only [Expr.uses]; omega
    | _ => cases hx
  | @caseInl v ty l r hv =>
    intro m τ E h n
    generalize hΓ : ([] : Ctx) = Γ at h
    generalize hx : Expr.case (.inl v ty) l r = x at h
    induction h with
    | tSub _ _ _ ih => exact ih hΓ hx
    | tCross _ _ ih => exact ih hΓ hx
    | tCase hs hsc hl _ =>
      cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      have := uses_subst_typed (n := n) (k := 0) hv (inl_inv hsc rfl rfl) hl rfl
      simp only [Expr.uses]; omega
    | _ => cases hx
  | @caseInr v ty l r hv =>
    intro m τ E h n
    generalize hΓ : ([] : Ctx) = Γ at h
    generalize hx : Expr.case (.inr v ty) l r = x at h
    induction h with
    | tSub _ _ _ ih => exact ih hΓ hx
    | tCross _ _ ih => exact ih hΓ hx
    | tCase hs hsc _ hr =>
      cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      have := uses_subst_typed (n := n) (k := 0) hv (inr_inv hsc rfl rfl) hr rfl
      simp only [Expr.uses]; omega
    | _ => cases hx
  | @handleRet eff v opC retC hv =>
    intro m τ E h n
    generalize hΓ : ([] : Ctx) = Γ at h
    generalize hx : Expr.handle eff v opC retC = x at h
    induction h with
    | tSub _ _ _ ih => exact ih hΓ hx
    | tCross _ _ ih => exact ih hΓ hx
    | tHandle hs _ _ hb _ hret _ _ _ _ =>
      cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      have := uses_subst_typed (n := n) (k := 0) hv hb hret rfl
      simp only [Expr.uses]; omega
    | _ => cases hx
  | @handlePerform eff eff' op v ctx opC retC argTy retTy hv hn hfree hsigS =>
    intro m τ E h n
    -- the result is typed, so `resume` is substituted for a `once` variable
    generalize hΓ : ([] : Ctx) = Γ at h
    generalize hx : Expr.handle eff (ctx.plug (.perform eff' op v)) opC retC = x at h
    induction h with
    | tSub _ _ _ ih => exact ih hΓ hx
    | tCross _ _ ih => exact ih hΓ hx
    | tHandle hs hsig hE hb hop hret hcl hr hcap ht =>
      cases hx; subst hΓ; obtain ⟨rfl, rfl⟩ := split_nil_inv hs
      obtain ⟨mp, τp, Ep, hp, _⟩ := decompose ctx hb
      obtain ⟨a', r', E', hsigP, hva⟩ := perform_inv hp rfl
      rw [hn, hsig] at hsigP; cases hsigP
      have hva' := row_value hva hv
      simp only [Bool.or_eq_false_iff] at ht
      -- an operation's argument is an ordinary value, so it holds no resource
      have hv0 : v.uses n = 0 := by
        apply uses_zero
        cases hc : v.has .tok with
        | false => rfl
        | true => have : Mode.default.cnt = .once := (value_has hva hv hc).1; cases this
      rw [(closed_of_typed hva').shift]
      have hop' := subst_typed hv hva' hop 1 _ rfl (.inr rfl)
      have a := uses_subst (n := n) (opC.subst 1 v) 0 (resumeCont eff ctx opC retC retTy)
      have b := uses_subst (n := n) opC 1 v
      have c := vuses_le_one hop' 0 _ _ rfl rfl
      rw [hv0, uses_zero opC ht.1] at b
      have d : (resumeCont eff ctx opC retC retTy).uses n ≤
          (ctx.plug (.perform eff' op v)).uses n := by
        simp only [resumeCont, Expr.uses, uses_ctxShift, uses_shift, uses_zero opC ht.1,
          uses_zero retC ht.2]
        exact uses_plug ctx (Nat.zero_le _)
      have e := Nat.mul_le_mul_right ((resumeCont eff ctx opC retC retTy).uses n) c
      simp only [Expr.uses]; omega
    | _ => cases hx

/-- **`once` safety.** A resource that a program can use at most once at the start can be
    used at most once at every later point: nothing the program does creates a second use. -/
theorem once_safety {Sig e e' m τ E n} (h : HasType Sig [] e m τ E) (hs : Steps Sig e e')
    (h₁ : e.uses n ≤ 1) : e'.uses n ≤ 1 := by
  induction hs with
  | refl => exact h₁
  | step s _ ih => exact ih (preservation s h) (Nat.le_trans (uses_step s h n) h₁)

end CoreAsterion
