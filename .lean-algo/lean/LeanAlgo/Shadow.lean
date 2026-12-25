/-
  Gölge çizimleri. V görünüm (yönlü ışık 1, nokta ışığı 6), n düğüm, G gölge grubu.
  Bütün görünümler tek görünür-dizin tamponunu paylaşır: v. görünümün dilimi [v*M, v*M + M),
  M = gölge düşüren düğüm sayısı (Layout.base'in toplamı).
  Sayılan işlem: GPU'da bir küre-kesik piramit sınaması. Yalnız kirli görünümler işlenir.
-/
import LeanAlgo.Layout
namespace LeanAlgo.Shadow
open LeanAlgo

/-- Kare başına ayıklama: her görünüm için kirliyse n sınama, değilse 0. -/
def cull (n : Nat) : List Bool → Costed Unit
  | [] => pure ()
  | d :: ds => do
      if d then tick n else pure ()
      cull n ds

/-- Kesin maliyet: kirli görünüm sayısı × n. -/
theorem cull_cost (n : Nat) (ds : List Bool) : (cull n ds).cost = ds.count true * n := by
  induction ds with
  | nil => simp [cull]
  | cons d ds ih => cases d <;> simp [cull, ih, tick, Nat.succ_mul, Nat.add_comm]

/-- Durağan sahnede hiç sınama yapılmaz. -/
theorem static_cost (n V : Nat) : (cull n (List.replicate V false)).cost = 0 := by
  simp [cull_cost, List.count_replicate]

/-- Görünüm v, grup g, örnek j için yazma yeri. -/
def place (c : Nat → Nat) (M v g j : Nat) : Nat := v * M + (Layout.base c g + j)

/-- Her yazma V*M uzunluğundaki tamponun içindedir. -/
theorem in_bounds (c : Nat → Nat) {G V v g j : Nat} (hv : v < V) (hg : g < G) (hj : j < c g) :
    place c (Layout.base c G) v g j < V * Layout.base c G := by
  have h := Layout.in_bounds c hg hj
  have hm : (v + 1) * Layout.base c G ≤ V * Layout.base c G := Nat.mul_le_mul_right _ hv
  rw [Nat.succ_mul] at hm
  unfold place
  omega

/-- Küçük numaralı görünümün yazdığı yer, büyük numaralınınkinden öncedir: dilimler ayrıktır. -/
theorem views_disjoint (c : Nat → Nat) {G v w g h i j : Nat} (hvw : v < w) (hg : g < G)
    (hi : i < c g) : place c (Layout.base c G) v g i < place c (Layout.base c G) w h j := by
  have h1 : place c (Layout.base c G) v g i < (v + 1) * Layout.base c G :=
    in_bounds c (Nat.lt_succ_self v) hg hi
  have hm : (v + 1) * Layout.base c G ≤ w * Layout.base c G := Nat.mul_le_mul_right _ hvw
  unfold place at *
  omega

end LeanAlgo.Shadow
