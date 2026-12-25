/-
  Çizim grubu yerleşimi. Her grubun GPU'da yazacağı aralık: [base k, base k + count k).
  Sayılan işlem: bir toplama. Yalnız sahne yapısı değişince çalışır; kare başına maliyeti 0'dır.
-/
import LeanAlgo.Cost
namespace LeanAlgo.Layout
open LeanAlgo

/-- Spec: k'den önceki sayıların toplamı. -/
def base (c : Nat → Nat) : Nat → Nat
  | 0 => 0
  | k + 1 => base c k + c k

/-- Aday: tek geçişte önek toplamı (tabanlar, toplam). -/
def bases (c : Nat → Nat) : Nat → Costed (List Nat × Nat)
  | 0 => pure ([], 0)
  | k + 1 => do
      let (bs, s) ← bases c k
      tick
      pure (bs ++ [s], s + c k)

theorem bases_correct (c : Nat → Nat) (k : Nat) :
    (bases c k).val = ((List.range k).map (base c), base c k) := by
  induction k with
  | zero => rfl
  | succ k ih => simp [bases, ih, base, List.range_succ]

theorem bases_cost (c : Nat → Nat) (k : Nat) : (bases c k).cost = k := by
  induction k with
  | zero => rfl
  | succ k ih => simp [bases, ih, tick]

theorem base_mono (c : Nat → Nat) {i j : Nat} (h : i ≤ j) : base c i ≤ base c j := by
  induction h with
  | refl => exact Nat.le_refl _
  | step _ ih => exact Nat.le_trans ih (Nat.le_add_right _ _)

/-- Aralıklar ayrıktır: GPU'daki atomik yazmalar başka grubun alanına giremez. -/
theorem disjoint (c : Nat → Nat) {i j : Nat} (h : i < j) : base c i + c i ≤ base c j :=
  base_mono c (Nat.succ_le_of_lt h)

/-- Her yazma tamponun içindedir. -/
theorem in_bounds (c : Nat → Nat) {i k x : Nat} (h : i < k) (hx : x < c i) :
    base c i + x < base c k :=
  Nat.lt_of_lt_of_le (Nat.add_lt_add_left hx _) (disjoint c h)

end LeanAlgo.Layout
