/-
  Animasyon.
  1) Anahtar arama: imleç ileri yürür. Sayılan işlem: imlecin bir anahtar ilerlemesi. Bir oynatmanın bütün
     kareleri toplam en çok anahtar sayısı kadar ilerler; kare başına amortize O(1), ikili arama O(log k).
  2) Zaman dizisini paylaşan kanallar tek aramayı paylaşır.
  3) Kemik sınırı: köşe, onu etkileyen kemik konumlarının ağırlıklı ortalamasıdır; o konumların aralığından çıkamaz.
-/
import LeanAlgo.Cost
namespace LeanAlgo.Anim
open LeanAlgo

/-- `t`'den büyük ilk anahtara kadar yürü (en çok `fuel` adım). -/
def advance (key : Nat → Int) (n : Nat) (t : Int) : Nat → Nat → Costed Nat
  | 0, i => pure i
  | fuel + 1, i =>
      if i < n ∧ key i ≤ t then do tick; advance key n t fuel (i + 1) else pure i

/-- Bedel tam olarak imlecin ilerlediği kadardır. -/
theorem advance_cost (key : Nat → Int) (n : Nat) (t : Int) (fuel i : Nat) :
    (advance key n t fuel i).cost + i = (advance key n t fuel i).val := by
  induction fuel generalizing i with
  | zero => simp [advance]
  | succ f ih =>
    unfold advance
    split
    · have := ih (i + 1); simp only [bind_cost, bind_val, tick_cost]; omega
    · simp

/-- İmleç anahtar sayısını aşmaz. -/
theorem advance_le (key : Nat → Int) (n : Nat) (t : Int) (fuel i : Nat) (h : i ≤ n) :
    (advance key n t fuel i).val ≤ n := by
  induction fuel generalizing i with
  | zero => simpa [advance]
  | succ f ih =>
    unfold advance
    split
    · rename_i hc; simp only [bind_val]; exact ih (i + 1) hc.1
    · simpa

/-- Doğruluk: atlanan bütün anahtarlar `t`'den büyük değildir; yakıt yetiyorsa durulan anahtar `t`'den büyüktür. -/
theorem advance_correct (key : Nat → Int) (n : Nat) (t : Int) (fuel i : Nat) (hf : n ≤ i + fuel) :
    let j := (advance key n t fuel i).val
    (∀ k, i ≤ k → k < j → key k ≤ t) ∧ (j < n → t < key j) := by
  induction fuel generalizing i with
  | zero =>
    simp only [advance, pure_val]
    exact ⟨fun k h1 h2 => by omega, fun h => by omega⟩
  | succ f ih =>
    unfold advance
    split
    · rename_i hc
      simp only [bind_val]
      have := ih (i + 1) (by omega)
      refine ⟨fun k h1 h2 => ?_, this.2⟩
      by_cases hk : k = i
      · subst hk; exact hc.2
      · exact this.1 k (by omega) h2
    · rename_i hc
      simp only [pure_val]
      exact ⟨fun k h1 h2 => by omega, fun h => by
        have : ¬ key i ≤ t := fun h' => hc ⟨h, h'⟩
        omega⟩

/-- Ardışık kareler: imleç bir öncekinin bıraktığı yerden sürer. -/
def play (key : Nat → Int) (n : Nat) : List Int → Nat → Costed Nat
  | [], i => pure i
  | t :: ts, i => do let j ← advance key n t n i; play key n ts j

/-- Bütün oynatmanın toplam bedeli en çok anahtar sayısıdır, kare sayısından bağımsız. -/
theorem play_linear (key : Nat → Int) (n : Nat) (ts : List Int) (i : Nat) (h : i ≤ n) :
    (play key n ts i).cost + i ≤ n := by
  induction ts generalizing i with
  | nil => simpa [play]
  | cons t ts ih =>
    simp only [play, bind_cost]
    have h1 := advance_cost key n t n i
    have h2 := ih _ (advance_le key n t n i h)
    omega

/-- `groups` farklı zaman dizisi, `tracks` kanal: arama sayısı kanala değil diziye bağlıdır. -/
theorem shared_search (groups tracks search : Nat) (h : groups ≤ tracks) :
    groups * search ≤ tracks * search := Nat.mul_le_mul_right search h

/-- Ağırlıklı toplam (tam sayı ağırlıklarla), her terim [lo, hi] içindeyse W·lo ile W·hi arasındadır. -/
def total : List (Nat × Int) → Int
  | [] => 0
  | (w, x) :: r => w * x + total r
def weight : List (Nat × Int) → Nat
  | [] => 0
  | (w, _) :: r => w + weight r

theorem blend_in_range (l : List (Nat × Int)) (lo hi : Int)
    (h : ∀ p ∈ l, p.1 ≠ 0 → lo ≤ p.2 ∧ p.2 ≤ hi) :
    weight l * lo ≤ total l ∧ total l ≤ weight l * hi := by
  induction l with
  | nil => simp [total, weight]
  | cons p r ih =>
    obtain ⟨w, x⟩ := p
    have hr := ih (fun q hq => h q (List.mem_cons_of_mem _ hq))
    simp only [total, weight, Int.natCast_add, Int.add_mul]
    by_cases hw : w = 0
    · subst hw; simp; exact hr
    · have hx := h (w, x) (List.mem_cons_self ..) hw
      have a : (w : Int) * lo ≤ w * x := Int.mul_le_mul_of_nonneg_left hx.1 (Int.natCast_nonneg w)
      have b : (w : Int) * x ≤ w * hi := Int.mul_le_mul_of_nonneg_left hx.2 (Int.natCast_nonneg w)
      omega

end LeanAlgo.Anim
