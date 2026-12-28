import Std

namespace Collector
variable {n : Nat}
abbrev Addr := Fin
structure Obj (n : Nat) where
  payload : Int
  edges : List (Addr n)
  deriving Repr, DecidableEq
abbrev Heap (n : Nat) := Addr n → Option (Obj n)
abbrev Bits (n : Nat) := Addr n → Bool

def allocate (h : Heap n) (i : Addr n) (v : Obj n) : Option (Heap n) :=
  if (h i).isSome then none else some (fun j => if j = i then some v else h j)

def refs (h : Heap n) (i : Addr n) := ((h i).map Obj.edges).getD []

inductive Reach (h : Heap n) (r : Bits n) : Addr n → Prop where
  | root {i} : r i = true → Reach h r i
  | edge {i j} : Reach h r i → j ∈ refs h i → Reach h r j

def Valid (h : Heap n) (r : Bits n) : Prop :=
  (∀ i, r i = true → h i ≠ none) ∧
  (∀ i j, j ∈ refs h i → h j ≠ none)

theorem allAddr (i : Addr n) : i ∈ List.finRange n := by
  simp [List.finRange, List.mem_ofFn]

def step (h : Heap n) (m : Bits n) : Bits n := fun j =>
  m j || (List.finRange n).any (fun i => m i && (refs h i).contains j)

def holes (m : Bits n) := (List.finRange n).filter (fun i => !m i)

def rounds (h : Heap n) : Nat → Bits n → Bits n
  | 0, m => m
  | k+1, m => rounds h k (step h m)

def mark (h : Heap n) (r : Bits n) := rounds h n r

def sweep (h : Heap n) (m : Bits n) : Heap n :=
  fun i => if m i then h i else none

def collect (h : Heap n) (r : Bits n) := sweep h (mark h r)

theorem stepSpec (h : Heap n) (m : Bits n) (j : Addr n) :
    step h m j = true ↔ m j = true ∨ ∃ i, m i = true ∧ j ∈ refs h i := by
  simp [step, List.any_eq_true, allAddr]

theorem progress (h : Heap n) (m : Bits n) (ne : step h m ≠ m) :
    (holes (step h m)).length < (holes m).length := by
  have eq : holes (step h m) = (holes m).filter (fun i => !step h m i) := by
    unfold holes
    rw [List.filter_filter]
    congr 1
    funext i
    cases e : m i <;> simp [step,e]
  rw [eq, List.length_filter_lt_length_iff_exists]
  apply Classical.byContradiction; intro no
  apply ne
  funext i
  cases e : m i with
  | true => exact (stepSpec h m i).mpr (.inl e)
  | false =>
    cases s : step h m i with
    | false => rfl
    | true => exact False.elim (no ⟨i, by simp [holes,allAddr,e], by simp [s]⟩)

theorem fixed (h : Heap n) (k : Nat) (m : Bits n) (bound : (holes m).length ≤ k) :
    step h (rounds h k m) = rounds h k m := by
  induction k generalizing m with
  | zero =>
    change step h m = m
    apply Classical.byContradiction; intro ne
    have := progress h m ne
    omega
  | succ k ih =>
    simp only [rounds]
    by_cases eq : step h m = m
    · rw [eq]
      have same : ∀ t, rounds h t m = m := by
        intro t
        induction t with
        | zero => rfl
        | succ t ih' => simp [rounds,eq,ih']
      rw [same]
      exact eq
    · exact ih _ (by have := progress h m eq; omega)

theorem exactMark (h : Heap n) (r : Bits n) (j : Addr n) :
    mark h r j = true ↔ Reach h r j := by
  constructor
  · have sound : ∀ k (m : Bits n), (∀ i, m i = true → Reach h r i) →
        ∀ i, rounds h k m i = true → Reach h r i := by
      intro k
      induction k with
      | zero => exact fun _ p => p
      | succ k ih =>
        intro m p
        apply ih (step h m)
        intro i hi
        rcases (stepSpec h m i).mp hi with e | ⟨v,hv,edge⟩
        · exact p i e
        · exact .edge (p v hv) edge
    exact sound n r (fun _ => Reach.root) j
  · intro path
    induction path with
    | root e =>
      have keep : ∀ k (m : Bits n) i, m i = true → rounds h k m i = true := by
        intro k
        induction k with
        | zero => exact fun _ _ x => x
        | succ k ih => exact fun m i x => ih (step h m) i ((stepSpec h m i).mpr (.inl x))
      exact keep n r _ e
    | @edge i j _ edge ih =>
      have f : step h (mark h r) = mark h r := fixed h n r (by
        unfold holes
        exact Nat.le_trans List.filter_sublist.length_le (by simp))
      rw [← f]
      exact (stepSpec h _ j).mpr (.inr ⟨i,ih,edge⟩)

variable (h : Heap n) (r : Bits n)

theorem preserved {i} (p : Reach h r i) : collect h r i = h i := by
  simp [collect,sweep,(exactMark h r i).mpr p]

theorem reclaimed {i} (p : ¬Reach h r i) : collect h r i = none := by
  simp [collect,sweep,exactMark,p]

theorem survives (valid : Valid h r) {i} (p : Reach h r i) : collect h r i ≠ none := by
  rw [preserved h r p]
  cases p with
  | root hr => exact valid.1 _ hr
  | edge _ he => exact valid.2 _ _ he

theorem wellFormed (valid : Valid h r) : Valid (collect h r) r := by
  constructor
  · exact fun _ hr => survives h r valid (.root hr)
  · intro i j edge
    by_cases p : Reach h r i
    · unfold refs at edge
      rw [preserved h r p] at edge
      exact survives h r valid (.edge p edge)
    · simp [refs,reclaimed h r p] at edge

theorem idempotent : collect (collect h r) r = collect h r := by
  funext i
  by_cases p : Reach h r i
  · apply preserved
    induction p with
    | root hr => exact .root hr
    | @edge v w path edge ih =>
      apply Reach.edge ih
      unfold refs
      rw [preserved h r path]
      exact edge
  · unfold collect sweep
    simp [exactMark,p]

-- Structural recursion on the finite round count, followed by a finite
-- list traversal for materialization. Both are total functions in Lean.
def run (heap : Heap n) (roots : Bits n) :=
  (List.finRange n).map (collect heap roots)

theorem markTerminates : ∃ k ≤ n, step h (rounds h k r) = rounds h k r :=
  ⟨n, Nat.le_refl n, fixed h n r (Nat.le_trans List.filter_sublist.length_le (by simp))⟩

theorem sweepTerminates : (run h r).length = n := by simp [run]

end Collector

namespace Collector
theorem freshAllocation {n} (h : Heap n) (i : Addr n) (v : Obj n) (free : h i = none) :
    ∃ next, allocate h i v = some next ∧ next i = some v ∧ ∀ j, j ≠ i → next j = h j := by
  refine ⟨fun j => if j = i then some v else h j, ?_, ?_, ?_⟩
  · simp [allocate, free]
  · simp
  · intro j ne
    simp [ne]

def sample : Heap 3 := fun i =>
  if i == 0 then some ⟨42,[1]⟩ else if i == 1 then some ⟨7,[0]⟩ else some ⟨99,[2]⟩
#guard run sample (fun i => i == 0) == [sample 0, sample 1, none]
#guard run sample (fun _ => false) == [none,none,none]
#guard run (n := 0) (fun _ => none) (fun _ => false) == []
#print axioms survives
#print axioms reclaimed
#print axioms preserved
#print axioms wellFormed
#print axioms markTerminates
#print axioms sweepTerminates
#print axioms idempotent
#print axioms freshAllocation
end Collector
