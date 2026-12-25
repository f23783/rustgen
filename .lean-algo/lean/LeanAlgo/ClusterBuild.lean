/-
  Geometriyi kümelere açgözlü bölme (crates/rustgen-render/src/cluster.rs).
  Üçgenler sırayla okunur; `fits c t` ise açık kümeye eklenir, değilse yeni küme açılır.
  Sayılan işlem: üçgen başına bir sığma sınaması (kodda en çok üç tablo bakışı).
  Düğümlerin ve sınıfların yerleri Layout.base'in önek toplamıdır; ayrıklık orada ispatlı.
-/
import LeanAlgo.Cost
namespace LeanAlgo.ClusterBuild
open LeanAlgo
variable {α : Type}

/-- `cur` açık küme. Son küme kapanışta yazılır. -/
def split (fits : List α → α → Bool) : List α → List α → Costed (List (List α))
  | cur, [] => pure [cur]
  | cur, t :: ts => do
      tick 1
      if fits cur t then split fits (cur ++ [t]) ts
      else do
        let rest ← split fits [t] ts
        pure (cur :: rest)

/-- Kümeler sırayla açılınca özgün üçgen listesi çıkar: kayıp, tekrar ve sıra değişimi yok. -/
theorem split_flatten (fits : List α → α → Bool) (ts : List α) :
    ∀ cur, (split fits cur ts).val.flatten = cur ++ ts := by
  induction ts with
  | nil => intro cur; simp [split]
  | cons t ts ih => intro cur; by_cases h : fits cur t <;> simp [split, h, ih]

/-- Kesin maliyet: üçgen başına bir sınama. -/
theorem split_cost (fits : List α → α → Bool) (ts : List α) :
    ∀ cur, (split fits cur ts).cost = ts.length := by
  induction ts with
  | nil => intro cur; simp [split]
  | cons t ts ih => intro cur; by_cases h : fits cur t <;> simp [split, h, ih, tick, Nat.add_comm]

/-- Tek üçgen sınırı sağlıyor ve sığma sınaması sınırı koruyorsa her küme sınırı sağlar
    (P: ≤128 üçgen ve ≤256 köşe). -/
theorem split_all (fits : List α → α → Bool) (P : List α → Prop) (one : ∀ t, P [t])
    (keep : ∀ c t, P c → fits c t = true → P (c ++ [t])) (ts : List α) :
    ∀ cur, P cur → ∀ c ∈ (split fits cur ts).val, P c := by
  induction ts with
  | nil => intro cur hc; simpa [split] using hc
  | cons t ts ih =>
    intro cur hc; by_cases h : fits cur t
    · simpa [split, h] using ih _ (keep cur t hc h)
    · simp only [split, h]; simpa using ⟨hc, ih _ (one t)⟩

end LeanAlgo.ClusterBuild
