/-
  Radiance `.hdr` yeni RLE tarama satırı (crates/rustgen-core/src/hdr.rs).
  Satır dört düzlemdir (R, G, B, E); çözücü three.js HDRLoader gibi 4·genişlik baytı tek dizi sayar.
  Paket: `c > 128` ise sonraki bayt `c - 128` kez; `1 ≤ c ≤ 128` ise `c` bayt olduğu gibi; 0 bozuk.
  Sayılan işlem: okunan her bayt ve yazılan her bayt.
-/
import LeanAlgo.Cost
namespace LeanAlgo.Rgbe
open LeanAlgo

/-- `need`: satırda yazılacak bayt. Sonuç: (yazılanlar, okunmamış girdi); bozuk ya da kısaysa `none`. -/
def decode (need : Nat) (inp : List Nat) : Costed (Option (List Nat × List Nat)) :=
  if need = 0 then pure (some ([], inp)) else
  match inp with
  | [] => pure none
  | c :: rest => do
    tick
    if _h0 : c = 0 then pure none
    else if _hr : 128 < c then
      if _hn : need < c - 128 then pure none else
      match rest with
      | [] => pure none
      | v :: rest => do
        tick (1 + (c - 128))
        let r ← decode (need - (c - 128)) rest
        pure (r.map fun p => (List.replicate (c - 128) v ++ p.1, p.2))
    else
      if _hn : need < c then pure none
      else if rest.length < c then pure none else do
        tick (c + c)
        let r ← decode (need - c) (rest.drop c)
        pure (r.map fun p => (rest.take c ++ p.1, p.2))
termination_by need
decreasing_by all_goals omega

def Bytes (l : List Nat) : Prop := ∀ b ∈ l, b < 256

/-- Başarılı çözme tam `need` bayt yazar; okunan + yazılan sayısı kesin; ve girdi baytsa (< 256)
    2·yazılan ≤ 127·okunan (bellek ayırmadan önceki "dosya bu boyutu taşıyamaz" sınaması). -/
theorem decode_some (need : Nat) (inp : List Nat) :
    ∀ out rest, (decode need inp).val = some (out, rest) →
      out.length = need ∧ rest.length ≤ inp.length ∧
      (decode need inp).cost + rest.length = inp.length + need ∧
      (Bytes inp → Bytes rest ∧ 2 * need + 127 * rest.length ≤ 127 * inp.length) := by
  induction need using Nat.strongRecOn generalizing inp with
  | ind need ih =>
    intro out rest h
    rw [decode.eq_def] at h ⊢
    by_cases hz : need = 0
    · simp [hz] at h ⊢; obtain ⟨rfl, rfl⟩ := h; simp
    · match inp with
      | [] => simp [hz] at h
      | c :: tl =>
        by_cases h0 : c = 0
        · simp [hz, h0] at h
        by_cases hr : 128 < c
        · by_cases hn : need < c - 128
          · simp [hz, h0, hr, hn] at h
          match tl with
          | [] => simp [hz, h0, hr, hn] at h
          | v :: tl =>
            simp only [hz, h0, hr, hn, dite_true, dite_false, ite_false, bind_val, pure_val,
              Option.map_eq_some_iff] at h
            obtain ⟨⟨o, r⟩, hd, he⟩ := h
            obtain ⟨rfl, rfl⟩ := Prod.mk.inj he
            obtain ⟨i1, i2, i3, i4⟩ := ih (need - (c - 128)) (by omega) tl o r hd
            simp only [hz, h0, hr, hn, dite_true, dite_false, ite_false, bind_cost, pure_cost,
              tick_cost, List.length_append, List.length_replicate, List.length_cons]
            refine ⟨by omega, by omega, by omega, fun hb => ?_⟩
            have hc := hb c (by simp)
            have := i4 fun b hm => hb b (by simp [hm])
            exact ⟨this.1, by omega⟩
        · by_cases hn : need < c
          · simp [hz, h0, hr, hn] at h
          by_cases hl : tl.length < c
          · simp [hz, h0, hr, hn, hl] at h
          simp only [hz, h0, hr, hn, hl, dite_false, ite_false, bind_val, pure_val,
            Option.map_eq_some_iff] at h
          obtain ⟨⟨o, r⟩, hd, he⟩ := h
          obtain ⟨rfl, rfl⟩ := Prod.mk.inj he
          obtain ⟨i1, i2, i3, i4⟩ := ih (need - c) (by omega) (tl.drop c) o r hd
          simp only [hz, h0, hr, hn, hl, dite_false, ite_false, bind_cost, pure_cost,
            tick_cost, List.length_append, List.length_take, List.length_cons,
            List.length_drop] at i1 i2 i3 i4 ⊢
          refine ⟨by omega, by omega, by omega, fun hb => ?_⟩
          have := i4 fun b hm => hb b (List.mem_cons_of_mem _ (List.mem_of_mem_drop hm))
          exact ⟨this.1, by omega⟩

/-- Bozuk girdide de iş sınırlı: okunan ≤ girdi, yazılan ≤ satır. -/
theorem decode_cost_le (need : Nat) (inp : List Nat) :
    (decode need inp).cost ≤ inp.length + need := by
  induction need using Nat.strongRecOn generalizing inp with
  | ind need ih =>
    rw [decode.eq_def]
    by_cases hz : need = 0
    · simp [hz]
    match inp with
    | [] => simp [hz]
    | c :: tl =>
      by_cases h0 : c = 0
      · simp [hz, h0]; omega
      by_cases hr : 128 < c
      · by_cases hn : need < c - 128
        · simp [hz, h0, hr, hn]; omega
        match tl with
        | [] => simp [hz, h0, hr, hn]
        | v :: tl =>
          have := ih (need - (c - 128)) (by omega) tl
          simp only [hz, h0, hr, hn, dite_true, dite_false, ite_false, bind_cost, pure_cost,
            tick_cost, List.length_cons]
          omega
      · by_cases hn : need < c
        · simp [hz, h0, hr, hn]; omega
        by_cases hl : tl.length < c
        · simp [hz, h0, hr, hn, hl]; omega
        have := ih (need - c) (by omega) (tl.drop c)
        simp only [hz, h0, hr, hn, hl, dite_false, ite_false, bind_cost, pure_cost,
          tick_cost, List.length_cons, List.length_drop] at this ⊢
        omega

/-! ### Kodlayıcı -/

inductive Packet where
  | run (n v : Nat)
  | lit (bs : List Nat)

namespace Packet
def Valid : Packet → Prop
  | run n _ => 1 ≤ n ∧ n ≤ 127
  | lit bs => 1 ≤ bs.length ∧ bs.length ≤ 128
def expand : Packet → List Nat
  | run n v => List.replicate n v
  | lit bs => bs
def emit : Packet → List Nat
  | run n v => [128 + n, v]
  | lit bs => bs.length :: bs
end Packet

/-- Satırı geçerli paketlere bölen HER kodlayıcının çıktısı satıra geri çözülür. -/
theorem decode_emit (ps : List Packet) (hv : ∀ p ∈ ps, p.Valid) (tail : List Nat) :
    (decode (ps.flatMap Packet.expand).length (ps.flatMap Packet.emit ++ tail)).val
      = some (ps.flatMap Packet.expand, tail) := by
  induction ps with
  | nil => rw [decode.eq_def]; simp
  | cons p ps ih =>
    have ih := ih fun q hq => hv q (List.mem_cons_of_mem _ hq)
    have hp := hv p List.mem_cons_self
    cases p with
    | run n v =>
      obtain ⟨h1, h2⟩ := hp
      rw [decode.eq_def]
      simp only [List.flatMap_cons, Packet.expand, Packet.emit, List.length_append,
        List.length_replicate, List.cons_append, List.nil_append]
      have a : ¬ (n + (ps.flatMap Packet.expand).length = 0) := by omega
      have b : ¬ (128 + n = 0) := by omega
      have c : 128 < 128 + n := by omega
      have d : 128 + n - 128 = n := by omega
      have e : ¬ (n + (ps.flatMap Packet.expand).length < n) := by omega
      have f : n + (ps.flatMap Packet.expand).length - n = (ps.flatMap Packet.expand).length := by
        omega
      simp only [a, b, c, d, e, f, dite_true, dite_false, ite_false, bind_val, pure_val, ih,
        Option.map_some]
    | lit bs =>
      obtain ⟨h1, h2⟩ := hp
      rw [decode.eq_def]
      simp only [List.flatMap_cons, Packet.expand, Packet.emit, List.length_append,
        List.cons_append, List.append_assoc]
      have a : ¬ (bs.length + (ps.flatMap Packet.expand).length = 0) := by omega
      have b : ¬ (bs.length = 0) := by omega
      have c : ¬ (128 < bs.length) := by omega
      have e : ¬ (bs.length + (ps.flatMap Packet.expand).length < bs.length) := by omega
      have g : ¬ (bs.length + ((ps.flatMap Packet.emit).length + tail.length) < bs.length) := by
        omega
      have f : bs.length + (ps.flatMap Packet.expand).length - bs.length
          = (ps.flatMap Packet.expand).length := by omega
      simp only [a, b, c, e, f, g, dite_false, ite_false, bind_val, pure_val, ih,
        List.drop_left, List.take_left, Option.map_some]

/-- Baştaki `v` tekrarı, en çok `k`. -/
def runLen (v : Nat) : Nat → List Nat → Nat
  | k + 1, x :: xs => if x = v then runLen v k xs + 1 else 0
  | _, _ => 0

theorem runLen_le (v : Nat) : ∀ k l, runLen v k l ≤ k ∧ runLen v k l ≤ l.length
  | 0, _ => by simp [runLen]
  | _ + 1, [] => by simp [runLen]
  | k + 1, x :: xs => by
      have := runLen_le v k xs
      by_cases h : x = v <;> simp [runLen, h] <;> omega

theorem take_runLen (v : Nat) : ∀ k l, l.take (runLen v k l) = List.replicate (runLen v k l) v
  | 0, _ => by simp [runLen]
  | _ + 1, [] => by simp [runLen]
  | k + 1, x :: xs => by
      by_cases h : x = v <;> simp [runLen, h, List.replicate_succ, take_runLen v k xs]

/-- Açgözlü kodlayıcı: 3 ve daha uzun tekrar koşu, gerisi olduğu gibi. -/
def packets : List Nat → List Packet
  | [] => []
  | v :: xs =>
    let n := runLen v 126 xs
    (if 2 ≤ n then .run (n + 1) v else .lit (v :: xs.take n)) :: packets (xs.drop n)
termination_by l => l.length
decreasing_by simp; omega

theorem packets_spec (l : List Nat) :
    (packets l).flatMap Packet.expand = l ∧ ∀ p ∈ packets l, p.Valid := by
  induction h : l.length using Nat.strongRecOn generalizing l with
  | ind k ih =>
    match l with
    | [] => simp [packets]
    | v :: xs =>
      have hb := runLen_le v 126 xs
      have ht := take_runLen v 126 xs
      obtain ⟨h1, h2⟩ := ih (xs.drop (runLen v 126 xs)).length (by simp at h ⊢; omega) _ rfl
      rw [packets]
      constructor
      · rw [List.flatMap_cons, h1]
        split <;> simp [Packet.expand, List.replicate_succ, ← ht]
      · intro p hp
        rcases List.mem_cons.mp hp with rfl | hp
        · split
          · simp only [Packet.Valid]; omega
          · simp only [Packet.Valid, List.length_cons, List.length_take]; omega
        · exact h2 p hp

def encode (line : List Nat) : List Nat := (packets line).flatMap Packet.emit

/-- çöz(kodla(satır)) = satır; satırdan sonraki baytlara dokunulmaz. -/
theorem decode_encode (line tail : List Nat) :
    (decode line.length (encode line ++ tail)).val = some (line, tail) := by
  have h := decode_emit (packets line) (packets_spec line).2 tail
  rwa [(packets_spec line).1] at h

/-! ### Bütün görüntü: satır başına 4 bayt başlık, sonra paketler. -/

def image (need : Nat) (ok : List Nat → Bool) :
    Nat → List Nat → Costed (Option (List (List Nat)))
  | 0, _ => pure (some [])
  | h + 1, inp => do
    if inp.length < 4 then pure none else do
      tick 4
      if ok (inp.take 4) then do
        match ← decode need (inp.drop 4) with
        | none => pure none
        | some (line, rest) => do
          let r ← image need ok h rest
          pure (r.map (line :: ·))
      else pure none

/-- Toplam iş: girdi + çıktı baytı. Her adım ya okur ya yazar; sonsuz döngü yok. -/
theorem image_cost_le (need : Nat) (ok) :
    ∀ h inp, (image need ok h inp).cost ≤ inp.length + h * need
  | 0, _ => by simp [image]
  | h + 1, inp => by
    rw [image, Nat.add_mul, Nat.one_mul]
    by_cases hl : inp.length < 4
    · simp [hl]
    by_cases hk : ok (inp.take 4)
    · have hc := decode_cost_le need (inp.drop 4)
      simp only [hl, hk, ite_true, ite_false, bind_cost, tick_cost, List.length_drop] at hc ⊢
      cases hd : (decode need (inp.drop 4)).val with
      | none => simp only [pure_cost]; omega
      | some p =>
        obtain ⟨line, rest⟩ := p
        have hs := decode_some need (inp.drop 4) line rest hd
        have hi := image_cost_le need ok h rest
        simp only [List.length_drop, bind_cost, pure_cost] at hs ⊢
        omega
    · simp [hl, hk]; omega

/-- Görüntü çözüldüyse: `h` satır, her biri tam `need` bayt, ve girdi en az
    `h·(4 + 2·need/127)` bayttır. Kısa girdiyi bellek ayırmadan reddetmek geçerli dosyayı elemez. -/
theorem image_some (need : Nat) (ok) :
    ∀ h inp ls, (image need ok h inp).val = some ls →
      ls.length = h ∧ (∀ l ∈ ls, l.length = need) ∧
        (Bytes inp → h * (4 * 127 + 2 * need) ≤ 127 * inp.length)
  | 0, _, ls => by intro h; simp [image] at h; subst h; simp
  | h + 1, inp, ls => by
    intro hv
    rw [image] at hv
    by_cases hl : inp.length < 4
    · simp [hl] at hv
    by_cases hk : ok (inp.take 4)
    · simp only [hl, hk, ite_true, ite_false, bind_val] at hv
      cases hd : (decode need (inp.drop 4)).val with
      | none => simp [hd] at hv
      | some p =>
        obtain ⟨line, rest⟩ := p
        simp only [hd, bind_val, pure_val, Option.map_eq_some_iff] at hv
        obtain ⟨tl, ht, rfl⟩ := hv
        have hs := decode_some need (inp.drop 4) line rest hd
        obtain ⟨i1, i2, i3⟩ := image_some need ok h rest tl ht
        simp only [List.length_drop] at hs
        refine ⟨by simp [i1], ?_, ?_⟩
        · intro l hm
          rcases List.mem_cons.mp hm with rfl | hm
          · exact hs.1
          · exact i2 l hm
        · intro hb
          have h4 := hs.2.2.2 fun b hm => hb b (List.mem_of_mem_drop hm)
          have := i3 h4.1
          rw [Nat.add_mul, Nat.one_mul]; omega
    · simp [hl, hk] at hv

end LeanAlgo.Rgbe
