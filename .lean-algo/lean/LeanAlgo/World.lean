/-
  Dünya matrisi yayılımı. Sayılan işlem: bir matris bileşimi (yerel TRS → dünya).
  Değişmez: ebeveynin sırası çocuktan küçüktür (topolojik dizi).
-/
import LeanAlgo.Cost
namespace LeanAlgo.World
open LeanAlgo

structure Tree where
  par : Nat → Option Nat
  topo : ∀ i p, par i = some p → p < i

variable {M : Type} [Inhabited M] (mul : M → M → M) (T : Tree)

/-- Spec: köke kadar özyineleme. -/
def world (loc : Nat → M) (i : Nat) : M :=
  match h : T.par i with
  | none => loc i
  | some p => have := T.topo i p h; mul (world loc p) (loc i)
termination_by i

/-- Bir düğüm, kendisi ya da bir atası kirliyse etkilenir. -/
def affected (dirty : Nat → Bool) (i : Nat) : Bool :=
  match h : T.par i with
  | none => dirty i
  | some p => have := T.topo i p h; dirty i || affected dirty p
termination_by i

/-- Seçilen aday: diziyi bir kez baştan sona gez; yalnız etkilenen düğümü yeniden hesapla. -/
def pass (loc : Nat → M) (old : Nat → M) (dirty : Nat → Bool) : Nat → Costed (List M)
  | 0 => pure []
  | n + 1 => do
      let ws ← pass loc old dirty n
      if affected T dirty n then do
        tick
        pure (ws ++ [match T.par n with
          | none => loc n
          | some p => mul (ws.getD p default) (loc n)])
      else pure (ws ++ [old n])

/-- Etkilenmeyen düğümün dünya matrisi, yereller değişse de aynı kalır. -/
theorem world_unaffected (loc loc' : Nat → M) (dirty : Nat → Bool)
    (hd : ∀ i, dirty i = false → loc' i = loc i) (i : Nat)
    (h : affected T dirty i = false) : world mul T loc' i = world mul T loc i := by
  induction i using Nat.strongRecOn with
  | _ i ih =>
    unfold affected at h
    unfold world
    split at h
    · exact hd i h
    · rename_i p hp
      simp only [Bool.or_eq_false_iff] at h
      show mul (world mul T loc' p) (loc' i) = mul (world mul T loc p) (loc i)
      rw [ih p (T.topo i p hp) h.2, hd i h.1]

/-- Doğruluk: geçiş, spec'in ilk n değerini üretir. -/
theorem pass_correct (loc loc' : Nat → M) (dirty : Nat → Bool)
    (hd : ∀ i, dirty i = false → loc' i = loc i) (n : Nat) :
    (pass mul T loc' (world mul T loc) dirty n).val = (List.range n).map (world mul T loc') := by
  induction n with
  | zero => rfl
  | succ n ih =>
    simp only [pass, bind_val, List.range_succ, List.map_append, List.map_cons, List.map_nil]
    split
    · simp only [bind_val, pure_val, ih]
      congr 1
      conv => rhs; unfold world
      split
      · rename_i hp; split
        · rfl
        · rename_i q hq; simp [hp] at hq
      · rename_i p hp
        have hlt := T.topo n p hp
        split
        · rename_i hq; simp [hp] at hq
        · rename_i q hq
          have e : p = q := by rw [hp] at hq; exact Option.some.inj hq
          subst e
          simp [List.getD, hlt]
    · rename_i h
      have h' : affected T dirty n = false := by simpa using h
      simp only [pure_val, ih, world_unaffected mul T loc loc' dirty hd n h']

/-- Maliyet: tam olarak etkilenen düğüm sayısı. -/
theorem pass_cost (loc old : Nat → M) (dirty : Nat → Bool) (n : Nat) :
    (pass mul T loc old dirty n).cost = ((List.range n).filter (affected T dirty)).length := by
  induction n with
  | zero => rfl
  | succ n ih =>
    simp only [pass, bind_cost, List.range_succ, List.filter_append, List.length_append, ih]
    by_cases h : affected T dirty n = true <;> simp [h, tick]

theorem pass_cost_le (loc old : Nat → M) (dirty : Nat → Bool) (n : Nat) :
    (pass mul T loc old dirty n).cost ≤ n := by
  rw [pass_cost]; have := List.length_filter_le (affected T dirty) (List.range n); simpa using this

end LeanAlgo.World
