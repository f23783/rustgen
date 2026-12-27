import { memory, reserve, values_address } from './native.js';

/** wasm'daki ortak ara belleğin iki görünümü; her çağrı aynı belleği kullanır, içerik bir sonraki `stage`'e kadar geçerlidir. */
export let words = new Uint32Array(0), floats = new Float32Array(0);
/** En az `count` sözcük ayırır. Bellek büyürse eski görünümler kopar, bu yüzden her aktarımdan önce çağrılır. */
export function stage(count) {
  const at = reserve(count);
  if (words.buffer !== memory.buffer || words.byteOffset !== at || words.length < count) { words = new Uint32Array(memory.buffer, at, count); floats = new Float32Array(memory.buffer, at, count); }
}

const address = values_address(); let seen = new Float32Array(0);
/** Karıştırıcının okuduğu tek düğümün değerleri; ara belleğe dokunmaz. */
export function values() { return seen.buffer === memory.buffer ? seen : seen = new Float32Array(memory.buffer, address, 12); }
