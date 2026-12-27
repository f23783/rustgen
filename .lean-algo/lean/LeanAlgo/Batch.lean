/-
  Toplu sahne değişikliği. Sayılan işlem: bir düğümün ziyareti.
  1) Toplu silme: k ağacı tek süpürmede siler (n ziyaret); tek tek silmek k·n ziyarettir.
  2) Toplu ebeveyn değiştirme: derinlikler bellekli yürüyüşle bulunur; bütün yürüyüşler toplam ≤ n düğüm açar.
-/
import LeanAlgo.World
namespace LeanAlgo.Batch
open LeanAlgo

variable (T : World.Tree)

/-- Spec: düğümün kendisi ya da bir atası köklerden biriyse silinir. -/
abbrev dead (roots : Nat → Bool) := World.affected T roots

/-- Aday: baştan sona tek geçiş; ebeveynin işareti hazırdır, çünkü sırası daha küçüktür. -/
def sweep (roots : Nat → Bool) : Nat → Costed (List Bool)
  | 0 => pure []
  | n + 1 => do
      let marks ← sweep roots n
      tick
      pure (marks ++ [roots n || match T.par n with
        | none => false
        | some p => marks.getD p false])

theorem sweep_correct (roots : Nat → Bool) (n : Nat) :
    (sweep T roots n).val = (List.range n).map (dead T roots) := by
  induction n with
  | zero => rfl
  | succ n ih =>
    simp only [sweep, bind_val, pure_val, ih, List.range_succ, List.map_append, List.map_cons,
      List.map_nil]
    congr 2
    conv => rhs; unfold dead World.affected
    split
    · rename_i hp; split
      · simp
      · rename_i q hq; simp [hp] at hq
    · rename_i p hp
      have hlt := T.topo n p hp
      split
      · rename_i hq; simp [hp] at hq
      · rename_i q hq
        have e : p = q := by rw [hp] at hq; exact Option.some.inj hq
        subst e
        simp [List.getD, hlt]

theorem sweep_cost (roots : Nat → Bool) (n : Nat) : (sweep T roots n).cost = n := by
  induction n with
  | zero => rfl
  | succ n ih => simp [sweep, ih]

/-- Tek tek silme: kök başına bir süpürme. -/
def oneByOne (n : Nat) : List (Nat → Bool) → Costed PUnit
  | [] => pure ⟨⟩
  | r :: rs => do let _ ← sweep T r n; oneByOne n rs

theorem oneByOne_cost (n : Nat) (rs : List (Nat → Bool)) :
    (oneByOne T n rs).cost = rs.length * n := by
  induction rs with
  | nil => simp [oneByOne]
  | cons r rs ih => simp [oneByOne, ih, sweep_cost, Nat.add_mul, Nat.add_comm]

/-- Toplu silme, en az iki kökte her zaman daha ucuzdur. -/
theorem batch_wins (n : Nat) (hn : 0 < n) (all : Nat → Bool) (rs : List (Nat → Bool))
    (h : 2 ≤ rs.length) : (sweep T all n).cost < (oneByOne T n rs).cost := by
  rw [sweep_cost, oneByOne_cost]
  calc n < 2 * n := by omega
    _ ≤ rs.length * n := Nat.mul_le_mul_right n h

/-- Bellekli yürüyüş soyutlaması: her adım yalnız yeni açtığı düğüm kadar öder. -/
def walks (opened : Nat → Nat) : Nat → Costed Nat
  | 0 => pure 0
  | k + 1 => do
      let known ← walks opened k
      tick (opened k)
      pure (known + opened k)

theorem walks_amortized (opened : Nat → Nat) (k : Nat) :
    (walks opened k).cost = (walks opened k).val := by
  induction k with
  | zero => rfl
  | succ k ih => simp [walks, ih]

/-- Bilinen düğüm sayısı n'i aşamayacağı için bütün yürüyüşler toplam en çok n ziyarettir. -/
theorem walks_linear (opened : Nat → Nat) (k n : Nat) (h : (walks opened k).val ≤ n) :
    (walks opened k).cost ≤ n := by rw [walks_amortized]; exact h

end LeanAlgo.Batch
