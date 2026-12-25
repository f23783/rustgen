/- Tahmin: ikili orman (ebeveyn = (i-1)/2, 1024 kök), her 10. düğüm kirli. Rust bench'i aynı girdiyi üretir. -/
import LeanAlgo.World
open LeanAlgo.World

/-- `affected`'ın dizi üzerinde tek geçişlik eşdeğeri (büyük n için). -/
def count (n : Nat) : Nat := Id.run do
  let mut a := Array.replicate n false
  let mut c := 0
  for i in [0:n] do
    let d := i % 10 == 0 || (i ≥ 1024 && a[(i - 1) / 2]!)
    if d then
      a := a.set! i true
      c := c + 1
  return c

def T : Tree where
  par i := if i < 1024 then none else some ((i - 1) / 2)
  topo := by intro i p h; split at h <;> simp at h; omega

#guard [0, 1, 1500, 3000, 5000].all fun n =>
  count n == ((List.range n).filter (affected T (fun i => i % 10 == 0))).length

def main : IO Unit := do
  let rows := [1000, 10000, 100000, 1000000].map fun n => s!"\"{n}\": {count n}"
  IO.println ("{" ++ ", ".intercalate rows ++ "}")
