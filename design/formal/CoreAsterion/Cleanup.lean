/-! # Cleanup of paused code [EFF-28], [EXP-33], [EXP-34]

An abstract machine for *ownership only*: what the running program still has to clean up,
and who holds paused code. It has no types or values, and treats each cleanup as one atomic
action. `Once.lean` proves separately that well-typed programs never copy paused code, which
is why no step here copies any. -/

namespace CoreAsterion.Cleanup

/-- What a stretch of running code still holds, most recently declared first. -/
inductive Held where
  | nil
  | cleanup (id : Nat) (rest : Held)          -- a pending `defer`
  | paused  (code : Held) (rest : Held)       -- a variable owning paused code
  | block   (rest : Held)                     -- start of a block
  | handler (rest : Held)                     -- start of a handled computation

def Held.append : Held → Held → Held
  | .nil, b => b
  | .cleanup i r, b => .cleanup i (r.append b)
  | .paused c r, b => .paused c (r.append b)
  | .block r, b => .block (r.append b)
  | .handler r, b => .handler (r.append b)

/-- Stopping a stretch of code: its cleanups run, last declared first. Paused code it owns
    is stopped at the point where the owning variable was declared. -/
def Held.stop : Held → List Nat
  | .nil => []
  | .cleanup i r => i :: r.stop
  | .paused c r => c.stop ++ r.stop
  | .block r | .handler r => r.stop

theorem stop_append (a b : Held) : (a.append b).stop = a.stop ++ b.stop := by
  induction a with
  | nil => rfl
  | paused _ _ _ ih => simp [Held.append, Held.stop, ih]
  | _ _ => simp_all [Held.append, Held.stop]

structure State where
  held : Held
  /-- Cleanups registered so far. -/
  registered : List Nat
  /-- Cleanups that have run, oldest first. -/
  ran : List Nat

inductive Step : State → State → Prop where
  | defer {h reg ran} (id) : Step ⟨h, reg, ran⟩ ⟨.cleanup id h, id :: reg, ran⟩
  | enterBlock {h reg ran} : Step ⟨h, reg, ran⟩ ⟨.block h, reg, ran⟩
  | enterHandler {h reg ran} : Step ⟨h, reg, ran⟩ ⟨.handler h, reg, ran⟩
  /-- A block ends, normally or through `return`, `break`, `continue`, `?`. -/
  | endBlock {a b : Held} {reg ran} : Step ⟨a.append (.block b), reg, ran⟩ ⟨b, reg, ran ++ a.stop⟩
  /-- The handler neither calls nor saves `resume` [EFF-13]. -/
  | stopped {a b : Held} {reg ran} : Step ⟨a.append (.handler b), reg, ran⟩ ⟨b, reg, ran ++ a.stop⟩
  /-- The handler saves `resume`: everything the computation held moves into one variable. -/
  | pause {a b : Held} {reg ran} : Step ⟨a.append (.handler b), reg, ran⟩ ⟨.paused a b, reg, ran⟩
  /-- Saved code is continued; its variable is used up. -/
  | resume {a c b : Held} {reg ran} :
      Step ⟨a.append (.paused c b), reg, ran⟩ ⟨c.append (.handler (a.append b)), reg, ran⟩
  /-- The variable is overwritten, or the container holding it goes away. -/
  | lose {a c b : Held} {reg ran} :
      Step ⟨a.append (.paused c b), reg, ran⟩ ⟨a.append b, reg, ran ++ c.stop⟩
  /-- Paused code moves to another variable, e.g. one in an outer block. -/
  | move {a c b a' b' : Held} {reg ran} : a.append b = a'.append b' →
      Step ⟨a.append (.paused c b), reg, ran⟩ ⟨a'.append (.paused c b'), reg, ran⟩

inductive Steps : State → State → Prop where
  | refl {s} : Steps s s
  | step {s s' s''} : Step s s' → Steps s' s'' → Steps s s''

/-- Every registered cleanup is either still pending or has run, and never both. -/
def Balanced (s : State) : Prop :=
  ∀ n, s.held.stop.count n + s.ran.count n = s.registered.count n

theorem balanced_step {s s'} (h : Step s s') (hb : Balanced s) : Balanced s' := by
  intro n
  have := hb n
  cases h with
  | defer id => simp only [Held.stop, List.count_cons] at *; omega
  | enterBlock | enterHandler => simpa [Held.stop] using this
  | move he =>
    have e := congrArg (fun h => h.stop.count n) he
    simp only [stop_append, Held.stop, List.count_append] at *; omega
  | _ => simp only [stop_append, Held.stop, List.count_append] at *; omega

/-- **Cleanup runs exactly once.** When a program that started with nothing has nothing left,
    every `defer` it reached has run exactly as often as it was registered — including those
    in paused code that was stopped, lost, moved, or never continued. -/
theorem cleanup_exactly_once {reg ran} (h : Steps ⟨.nil, [], []⟩ ⟨.nil, reg, ran⟩) (n : Nat) :
    ran.count n = reg.count n := by
  have key : ∀ {s s'}, Steps s s' → Balanced s → Balanced s' := by
    intro s s' h; induction h with
    | refl => exact id
    | step hs _ ih => exact fun hb => ih (balanced_step hs hb)
  have := key h (fun _ => rfl) n
  simpa [Held.stop] using this

/-- A whole run: pause a computation holding cleanup 1, declare cleanup 2, then end the
    block without continuing it. Both run, last declared first. -/
example : Steps ⟨.block .nil, [], []⟩ ⟨.nil, [2, 1], [2, 1]⟩ :=
  .step .enterHandler (.step (.defer 1) (.step (.pause (a := .cleanup 1 .nil) (b := .block .nil))
    (.step (.defer 2) (.step (.endBlock (a := .cleanup 2 (.paused (.cleanup 1 .nil) .nil)) (b := .nil)) .refl))))

/-- Why `once` matters: were paused code copied, its cleanup would run twice. -/
example : (Held.paused (.cleanup 1 .nil) (.paused (.cleanup 1 .nil) .nil)).stop = [1, 1] := rfl

end CoreAsterion.Cleanup
