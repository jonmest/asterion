import CoreAsterion.Typing

/-! # Structural lemmas about contexts: splitting and erasure. -/

namespace CoreAsterion

/-- The context with every slot consumed (same shape, no live bindings). -/
def Ctx.mask (Γ : Ctx) : Ctx := Γ.map (fun _ => none)

@[simp] theorem Ctx.mask_nil : Ctx.mask [] = [] := rfl
@[simp] theorem Ctx.mask_cons (a : Entry) (Γ : Ctx) : Ctx.mask (a :: Γ) = none :: Ctx.mask Γ := rfl

/-! ## Splitting -/

theorem split_length {Γ Γ₁ Γ₂ : Ctx} (h : CtxSplit Γ Γ₁ Γ₂) :
    Γ₁.length = Γ.length ∧ Γ₂.length = Γ.length := by
  induction h with
  | nil => exact ⟨rfl, rfl⟩
  | none _ ih | share _ _ ih | left _ ih | right _ ih => simp [ih.1, ih.2]

/-- Send every live binding left. -/
theorem split_allLeft (Γ : Ctx) : CtxSplit Γ Γ (Ctx.mask Γ) := by
  induction Γ with
  | nil => exact .nil
  | cons a Γ ih =>
    match a with
    | Option.none => exact .none ih
    | Option.some _ => exact .left ih

/-- Send every live binding right. -/
theorem split_allRight (Γ : Ctx) : CtxSplit Γ (Ctx.mask Γ) Γ := by
  induction Γ with
  | nil => exact .nil
  | cons a Γ ih =>
    match a with
    | Option.none => exact .none ih
    | Option.some _ => exact .right ih

theorem split_append {Γ Γ₁ Γ₂ : Ctx} (h : CtxSplit Γ Γ₁ Γ₂) (Θ : Ctx) :
    CtxSplit (Γ ++ Θ) (Γ₁ ++ Θ) (Γ₂ ++ Ctx.mask Θ) := by
  induction h with
  | nil => exact split_allLeft Θ
  | none _ ih => exact .none ih
  | share h₁ _ ih => exact .share h₁ ih
  | left _ ih => exact .left ih
  | right _ ih => exact .right ih

theorem split_eraseIdx {Γ Γ₁ Γ₂ : Ctx} (h : CtxSplit Γ Γ₁ Γ₂) (k : Nat) :
    CtxSplit (Γ.eraseIdx k) (Γ₁.eraseIdx k) (Γ₂.eraseIdx k) := by
  induction h generalizing k with
  | nil => exact .nil
  | none h ih =>
    cases k with
    | zero => simpa using h
    | succ k => simpa using CtxSplit.none (ih k)
  | share h₁ h ih =>
    cases k with
    | zero => simpa using h
    | succ k => simpa using CtxSplit.share h₁ (ih k)
  | left h ih =>
    cases k with
    | zero => simpa using h
    | succ k => simpa using CtxSplit.left (ih k)
  | right h ih =>
    cases k with
    | zero => simpa using h
    | succ k => simpa using CtxSplit.right (ih k)

/-- A slot that is consumed or holds `e₀` splits into slots that are consumed or hold `e₀`. -/
theorem split_slot {Γ Γ₁ Γ₂ : Ctx} (h : CtxSplit Γ Γ₁ Γ₂) {k : Nat} {s : Entry} {e₀}
    (hk : Γ[k]? = some s) (hs : s = Option.none ∨ s = Option.some e₀) :
    (∃ s₁, Γ₁[k]? = some s₁ ∧ (s₁ = Option.none ∨ s₁ = Option.some e₀)) ∧
    (∃ s₂, Γ₂[k]? = some s₂ ∧ (s₂ = Option.none ∨ s₂ = Option.some e₀)) := by
  induction h generalizing k with
  | nil => simp at hk
  | none _ ih | share _ _ ih | left _ ih | right _ ih =>
    cases k with
    | zero =>
      simp at hk; subst hk
      refine ⟨⟨_, rfl, ?_⟩, ⟨_, rfl, ?_⟩⟩ <;> first | exact hs | exact .inl rfl
    | succ k => simpa using ih (by simpa using hk)

theorem split_none {Γ Γ₁ Γ₂ : Ctx} (h : CtxSplit Γ Γ₁ Γ₂) :
    ∀ {k : Nat}, Γ[k]? = some Option.none →
      Γ₁[k]? = some Option.none ∧ Γ₂[k]? = some Option.none := by
  induction h with
  | nil => intro k hk; simp at hk
  | none _ ih | share _ _ ih | left _ ih | right _ ih =>
    intro k hk
    cases k with
    | zero => simp at hk ⊢
    | succ k => simpa using ih (by simpa using hk)

theorem split_nil_inv {Γ₁ Γ₂ : Ctx} (h : CtxSplit [] Γ₁ Γ₂) : Γ₁ = [] ∧ Γ₂ = [] := by
  cases h; exact ⟨rfl, rfl⟩

/-- A binding that must not be duplicated goes to exactly one side. -/
theorem split_affine {Γ Γ₁ Γ₂ : Ctx} (h : CtxSplit Γ Γ₁ Γ₂) {m τ} (hm : m.affine = true) :
    ∀ {k : Nat}, Γ[k]? = some (Option.some (m, τ)) →
      (Γ₁[k]? = some (Option.some (m, τ)) ∧ Γ₂[k]? = some Option.none) ∨
      (Γ₁[k]? = some Option.none ∧ Γ₂[k]? = some (Option.some (m, τ))) := by
  induction h with
  | nil => intro k hk; simp at hk
  | none _ ih =>
    intro k hk
    cases k with
    | zero => simp at hk
    | succ k => simpa using ih (by simpa using hk)
  | share h₁ _ ih =>
    intro k hk
    cases k with
    | zero => simp at hk; rw [hk.1, hm] at h₁; cases h₁
    | succ k => simpa using ih (by simpa using hk)
  | left _ ih | right _ ih =>
    intro k hk
    cases k with
    | zero => simp at hk ⊢; first | exact .inl hk | exact .inr hk | exact hk
    | succ k => simpa using ih (by simpa using hk)

end CoreAsterion
