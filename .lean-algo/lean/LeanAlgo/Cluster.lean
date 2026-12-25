/-
  Kümeli çizim. Küçük geometriler en çok 128 üçgenlik, 256 köşelik kümelere bölünür.
  Compute, bütün kümelerin indekslerini sabit yerlerine yazar: indeks = öğe * 256 + küme içi köşe.
  Sayılan işlem: bir indeks yazımı.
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

/-- Her kümenin indeks yeri sabittir: önceki kümelerin üçgenleri × 3. Elenen küme boş üçgen yazar. -/
def slot (t : Nat → Nat) (i : Nat) : Nat := Layout.base (fun k => 3 * t k) i

/-- Sıra GPU zamanlamasından bağımsızdır: küçük numaralı kümenin bütün yazdıkları öncedir. -/
theorem slot_order (t : Nat → Nat) {i j x : Nat} (h : i < j) (hx : x < 3 * t i) :
    slot t i + x < slot t j :=
  Nat.lt_of_lt_of_le (Nat.add_lt_add_left hx _) (Layout.disjoint (fun k => 3 * t k) h)

/-- Görünürlükten bağımsız kesin maliyet: üçgen başına 3 indeks yazımı. -/
def fill (t : Nat → Nat) : Nat → Costed Unit
  | 0 => pure ()
  | n + 1 => do fill t n; tick (3 * t n)

theorem fill_cost (t : Nat → Nat) (n : Nat) : (fill t n).cost = slot t n := by
  induction n with
  | zero => rfl
  | succ n ih => simp [fill, slot, Layout.base] at *; omega

/-- Çizim komutu sayısı: eskiden grup sayısı G, şimdi sınıf sayısı C. Her sınıfta en az bir grup varsa artmaz. -/
theorem draws_le (groups : List Nat) (h : ∀ g ∈ groups, 1 ≤ g) : groups.length ≤ groups.sum := by
  induction groups with
  | nil => simp
  | cons g gs ih =>
    have := h g (by simp); have := ih fun x hx => h x (by simp [hx]); simp; omega

end LeanAlgo.Cluster
