import Std

namespace Index
inductive Expr where
  | lit (n : Nat)
  | add (a b : Expr)
  | mul (a b : Expr)

def meaning : Expr → Nat
  | .lit n => n
  | .add a b => meaning a + meaning b
  | .mul a b => meaning a * meaning b

def checked (n : Nat) := if n < 2^32 then some n else none

def normalize : Expr → Option Nat
  | .lit n => checked n
  | .add a b => do checked ((← normalize a) + (← normalize b))
  | .mul a b => do checked ((← normalize a) * (← normalize b))

theorem bounded {x n : Nat} (h : checked x = some n) : x = n ∧ n < 2^32 := by
  unfold checked at h
  split at h
  · cases h
    exact ⟨rfl, by assumption⟩
  · contradiction

theorem sound {e : Expr} {n : Nat} (h : normalize e = some n) :
    meaning e = n ∧ n < 2^32 := by
  induction e generalizing n with
  | lit x => exact bounded h
  | add a b ha hb | mul a b ha hb =>
    cases hx : normalize a <;> cases hy : normalize b <;>
      simp [normalize, hx, hy] at h
    simp only [meaning, (ha hx).1, (hb hy).1]
    exact bounded h

theorem reflection {a b : Expr} {n : Nat} (x : normalize a = some n)
    (y : normalize b = some n) : meaning a = meaning b :=
  (sound x).1.trans (sound y).1.symm

theorem indexing {e : Expr} {n i : Nat} (h : normalize e = some n) (k : i < n) :
    i < meaning e := by
  rw [(sound h).1]
  exact k

#guard normalize (.mul (.lit 65536) (.lit 65536)) == none
#guard normalize (.add (.lit 1) (.mul (.lit 2) (.lit 3))) == some 7
#print axioms reflection
#print axioms indexing
end Index
