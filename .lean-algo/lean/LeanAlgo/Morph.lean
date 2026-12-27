/-
  Morph hedefleri. Bir köşenin kayması Σ wᵢ·dᵢ (T hedef). Sayılan işlem: grafik belleğinden okunan 32 bitlik sözcük.
  Saklama: köşe başına bit haritası (hangi hedef onu oynatır) ve yalnız sıfırdan farklı kaymalar, hedef sırasıyla.
  Mesh başına ikinci harita: hangi ağırlık sıfırdan farklı. Gezilen, iki haritanın kesişimidir.
  Kaymanın yeri: kendinden önceki bitlerin sayısı (`countOneBits`).
-/
import LeanAlgo.Cost
namespace LeanAlgo.Morph
open LeanAlgo

/-- Referans: bütün hedeflerin ağırlıklı toplamı. -/
def spec (w d : Nat → Int) : Nat → Int
  | 0 => 0
  | n + 1 => spec w d n + w n * d n

/-- `n`'den küçük, haritada açık hedef sayısı. -/
def rank (p : Nat → Bool) : Nat → Nat
  | 0 => 0
  | n + 1 => rank p n + if p n then 1 else 0

/-- İlk `n` hedefin sıfırdan farklı kaymaları, sırayla. -/
def pack (d : Nat → Int) : Nat → List Int
  | 0 => []
  | n + 1 => if d n ≠ 0 then pack d n ++ [d n] else pack d n

def nonzero (f : Nat → Int) (i : Nat) : Bool := decide (f i ≠ 0)

theorem pack_length (d : Nat → Int) (n : Nat) : (pack d n).length = rank (nonzero d) n := by
  induction n with
  | zero => rfl
  | succ n ih => simp only [pack, rank, nonzero]; split <;> simp_all [nonzero]

/-- Kaymanın yeri, haritada ondan önceki bitlerin sayısıdır. -/
theorem pack_get (d : Nat → Int) (n i : Nat) (hi : i < n) (h : d i ≠ 0) :
    (pack d n)[rank (nonzero d) i]? = some (d i) := by
  induction n with
  | zero => omega
  | succ n ih =>
    by_cases e : i = n
    · subst e; simp [pack, h, ← pack_length]
    · have g := ih (by omega)
      simp only [pack]; split
      · have hl : rank (nonzero d) i < (pack d n).length := by
          rcases Nat.lt_or_ge (rank (nonzero d) i) (pack d n).length with h | h
          · exact h
          · rw [List.getElem?_eq_none h] at g; cases g
        rw [List.getElem?_append_left hl]; exact g
      · exact g

/-- `morph.wgsl`. Kayıt yeri ve başlığı 5 sözcük; 32 hedefte bir satır haritası, ilk sıra ve etkin harita (3); kesişimdeki her
    hedefte ağırlık ve `s` sayılık kayma (1 + s). `T`: paketteki hedef sayısı. -/
def run (s : Nat) (w d : Nat → Int) (T : Nat) : Nat → Costed Int
  | 0 => do tick 5; pure 0
  | n + 1 => do
      let sum ← run s w d T n
      tick (if n % 32 = 0 then 3 else 0)
      if nonzero w n && nonzero d n then do
        tick (1 + s)
        pure (sum + w n * ((pack d T)[rank (nonzero d) n]?.getD 0))
      else pure sum

theorem run_correct (s : Nat) (w d : Nat → Int) (T n : Nat) (h : n ≤ T) : (run s w d T n).val = spec w d n := by
  induction n with
  | zero => rfl
  | succ n ih =>
    have ih := ih (by omega)
    simp only [run, spec, bind_val, ih]
    split
    · rename_i hc; simp only [Bool.and_eq_true, nonzero, decide_eq_true_eq] at hc
      simp [pack_get d T n (by omega) hc.2]
    · rename_i hc; simp only [Bool.and_eq_true, nonzero, decide_eq_true_eq] at hc
      have : w n * d n = 0 := by
        by_cases a : w n = 0
        · simp [a]
        · by_cases b : d n = 0
          · simp [b]
          · exact absurd ⟨a, b⟩ hc
      simp [this]

/-- Bedel: başlık + harita sözcükleri + iki tarafta da sıfırdan farklı hedefler. -/
theorem run_cost (s : Nat) (w d : Nat → Int) (T n : Nat) :
    (run s w d T n).cost = 5 + 3 * ((n + 31) / 32) + (1 + s) * rank (fun i => nonzero w i && nonzero d i) n := by
  induction n with
  | zero => simp [run, rank]
  | succ n ih =>
    have hw : 3 * ((n + 1 + 31) / 32) = 3 * ((n + 31) / 32) + if n % 32 = 0 then 3 else 0 := by split <;> omega
    simp only [run, rank, bind_cost, tick_cost, ih, hw]
    by_cases c : (nonzero w n && nonzero d n) = true
    · simp only [c, ite_true, bind_cost, tick_cost, pure_cost, Nat.mul_add]; omega
    · simp only [c]; simp; omega

/-- three.js r188: bütün ağırlıklar okunur; sıfırdan farklı ağırlık başına nitelik başına dört sayılık bir doku pikseli. -/
def three (attributes : Nat) (w : Nat → Int) (n : Nat) : Nat := n + 4 * attributes * rank (nonzero w) n

theorem rank_and_le (p q : Nat → Bool) (n : Nat) : rank (fun i => p i && q i) n ≤ rank p n := by
  induction n with
  | zero => simp [rank]
  | succ n ih =>
    simp only [rank]
    have : (if (p n && q n) = true then 1 else 0) ≤ if p n = true then 1 else 0 := by
      by_cases a : p n = true <;> by_cases b : q n = true <;> simp [a, b]
    omega

/-- Sekiz hedeften başlayarak hiçbir girdide three.js'ten çok sözcük okunmaz: konum 3, +normal 6, +renk 10 sayı. -/
theorem run_le_three (s a : Nat) (hs : 1 + s ≤ 4 * a) (w d : Nat → Int) (T n : Nat) (hn : 8 ≤ n) :
    (run s w d T n).cost ≤ three a w n := by
  have h := Nat.mul_le_mul hs (rank_and_le (nonzero w) (nonzero d) n)
  rw [run_cost]; unfold three; omega

/-- Daha az hedefte fark en çok 7 sözcüktür. -/
theorem run_le_three_small (s a : Nat) (hs : 1 + s ≤ 4 * a) (w d : Nat → Int) (T n : Nat) (hn : 0 < n) :
    (run s w d T n).cost ≤ three a w n + 7 := by
  have h := Nat.mul_le_mul hs (rank_and_le (nonzero w) (nonzero d) n)
  rw [run_cost]; unfold three; omega

example : 1 + 3 ≤ 4 * 1 ∧ 1 + 6 ≤ 4 * 2 ∧ 1 + 10 ≤ 4 * 3 := by decide

/-- Alt sınır: kesişimdeki her kayma gerçekten gerekir; biri değişince sonuç değişir. -/
theorem needed (w d d' : Nat → Int) (n i : Nat) (hi : i < n) (hw : w i ≠ 0)
    (same : ∀ j, j ≠ i → d' j = d j) (diff : d' i ≠ d i) : spec w d' n ≠ spec w d n := by
  have before : ∀ m, m ≤ i → spec w d' m = spec w d m := by
    intro m; induction m with
    | zero => intro _; rfl
    | succ m ih => intro h; simp only [spec]; rw [ih (by omega), same m (by omega)]
  have after : ∀ m, i < m → spec w d' m - spec w d m = w i * (d' i - d i) := by
    intro m; induction m with
    | zero => intro h; omega
    | succ m ih =>
      intro h; simp only [spec]
      by_cases e : i = m
      · subst e; rw [before i (Nat.le_refl i), Int.mul_sub]; omega
      · rw [same m (fun h => e h.symm)]; have := ih (by omega); omega
  have := after n hi
  intro h; rw [h, Int.sub_self] at this
  rcases Int.mul_eq_zero.mp this.symm with h | h
  · exact hw h
  · omega

/-- Görünürlük: köşe, duruş konumundan en çok Σ |wᵢ|·mᵢ uzaklaşır; mᵢ hedefin en büyük kayması. -/
def reach (w : Nat → Int) (m : Nat → Nat) : Nat → Nat
  | 0 => 0
  | n + 1 => reach w m n + (w n).natAbs * m n

theorem displaced_within (w d : Nat → Int) (m : Nat → Nat) (n : Nat) (h : ∀ i, (d i).natAbs ≤ m i) :
    (spec w d n).natAbs ≤ reach w m n := by
  induction n with
  | zero => simp [spec, reach]
  | succ n ih =>
    simp only [spec, reach]
    calc _ ≤ (spec w d n).natAbs + (w n * d n).natAbs := Int.natAbs_add_le ..
      _ ≤ _ := by rw [Int.natAbs_mul]; exact Nat.add_le_add ih (Nat.mul_le_mul_left _ (h n))

end LeanAlgo.Morph
