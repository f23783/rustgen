/-
  LeanAlgo.Cost — maliyet sayan monad.
  Bir algoritmayı `Costed` içinde yazarsın; sayılacak her temel işlemin
  (karşılaştırma, bellek okuma, toplama…) önüne `tick` koyarsın.
  `run` hem sonucu hem toplam işlem sayısını verir. Sonra Lean'de
  (1) sonuç = spec   (2) maliyet = kapalı formül  ispatlanır.
-/
namespace LeanAlgo

structure Costed (α : Type u) where
  val  : α
  cost : Nat

instance : Monad Costed where
  pure a := ⟨a, 0⟩
  bind m f := let r := f m.val; ⟨r.val, m.cost + r.cost⟩

/-- Bir temel işlem say. -/
def tick (k : Nat := 1) : Costed PUnit := ⟨⟨⟩, k⟩

@[simp] theorem pure_val {α} (a : α) : (pure a : Costed α).val = a := rfl
@[simp] theorem pure_cost {α} (a : α) : (pure a : Costed α).cost = 0 := rfl
@[simp] theorem bind_val {α β} (m : Costed α) (f : α → Costed β) :
    (m >>= f).val = (f m.val).val := rfl
@[simp] theorem bind_cost {α β} (m : Costed α) (f : α → Costed β) :
    (m >>= f).cost = m.cost + (f m.val).cost := rfl
@[simp] theorem tick_cost (k : Nat) : (tick k).cost = k := rfl

end LeanAlgo
