/-
  Kümeli çizim. Küçük geometriler en çok 128 üçgenlik, 256 köşelik kümelere bölünür.
  Compute, görünür kümelerin indekslerini tek tampona yazar: indeks = öğe * 256 + küme içi köşe.
  Sayılan işlem: bir küme sınaması (görünüm başına öğe sayısı) ve bir indeks yazımı.
-/
import LeanAlgo.Layout
namespace LeanAlgo.Cluster
open LeanAlgo

def encode (item v : Nat) : Nat := item * 256 + v

/-- Köşe shader'ı öğeyi ve köşeyi kayıpsız geri çözer. -/
theorem decode {item v : Nat} (h : v < 256) : encode item v / 256 = item ∧ encode item v % 256 = v := by
  unfold encode; omega

/-- 2^24 öğeye kadar indeks 32 bite sığar. -/
theorem fits {item v : Nat} (h : v < 256) (hi : item < 2 ^ 24) : encode item v < 2 ^ 32 := by
  unfold encode; omega

/-- Bir görünümde yazılan indeks sayısı: görünür kümelerin üçgenleri × 3. -/
def emit : List (Bool × Nat) → Costed Nat
  | [] => pure 0
  | (seen, t) :: cs => do
      let n ← emit cs
      if seen then
        tick (3 * t)
        pure (n + 3 * t)
      else pure n

def spec (cs : List (Bool × Nat)) : Nat := (cs.map fun c => if c.1 then 3 * c.2 else 0).sum

theorem emit_correct (cs : List (Bool × Nat)) : (emit cs).val = spec cs := by
  induction cs with
  | nil => rfl
  | cons c cs ih => obtain ⟨b, t⟩ := c; cases b <;> simp_all [emit, spec, Nat.add_comm]

theorem emit_cost (cs : List (Bool × Nat)) : (emit cs).cost = spec cs := by
  induction cs with
  | nil => rfl
  | cons c cs ih => obtain ⟨b, t⟩ := c; cases b <;> simp_all [emit, spec, Nat.add_comm]

/-- Yazılan indeks sayısı, bütün kümelerin toplamını (tampon boyunu) aşmaz. -/
theorem emit_le (cs : List (Bool × Nat)) : (emit cs).val ≤ 3 * (cs.map Prod.snd).sum := by
  rw [emit_correct]
  induction cs with
  | nil => simp [spec]
  | cons c cs ih => obtain ⟨b, t⟩ := c; cases b <;> simp_all [spec] <;> omega

/-- Çizim komutu sayısı: eskiden grup sayısı G, şimdi sınıf sayısı C. Her sınıfta en az bir grup varsa artmaz. -/
theorem draws_le (groups : List Nat) (h : ∀ g ∈ groups, 1 ≤ g) : groups.length ≤ groups.sum := by
  induction groups with
  | nil => simp
  | cons g gs ih =>
    have := h g (by simp); have := ih fun x hx => h x (by simp [hx]); simp; omega

end LeanAlgo.Cluster
