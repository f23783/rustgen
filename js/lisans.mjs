// wasm'a giren Rust kütüphanelerinin lisansları → pkg/THIRD-PARTY.txt. build.sh çağırır; npm paketine girer.
import fs from 'node:fs'; import path from 'node:path'; import { execFileSync } from 'node:child_process';
const target = 'wasm32-unknown-unknown', cargo = (...a) => execFileSync('cargo', a, { cwd: path.join(import.meta.dirname, '..'), encoding: 'utf8', maxBuffer: 1 << 28 });
const used = new Set(cargo('tree', '--locked', '-p', 'rustgen-web', '--target', target, '-e', 'normal', '--prefix', 'none').split('\n').map(l => l.split(' ').slice(0, 2).join(' ').replace(' v', ' '))), texts = new Map(), missing = [];
for (const p of JSON.parse(cargo('metadata', '--locked', '--format-version', '1', '--filter-platform', target)).packages) {
  if (p.source === null || !used.has(`${p.name} ${p.version}`)) continue; const dir = path.dirname(p.manifest_path), files = fs.readdirSync(dir).filter(f => /^(licen[cs]e|copying|notice|unlicense)/i.test(f) && fs.statSync(path.join(dir, f)).isFile());
  const choice = / OR |\//.test(p.license) && !/ AND /.test(p.license) ? files.filter(f => /mit/i.test(f)) : files, name = `${p.name} ${p.version} (${p.license})${p.authors.length ? ' — ' + p.authors.join(', ') : ''}`;   // seçmeliyse MIT yeter
  if (files.length === 0) { missing.push(`${name}\n  ${p.repository}`); continue; }
  for (const f of choice.length > 0 ? choice : files) { const text = fs.readFileSync(path.join(dir, f), 'utf8').replace(/\r/g, '').trim(); if (!texts.has(text)) texts.set(text, []); texts.get(text).push(name); }
}
const line = '-'.repeat(80), out = [`rustgen_web_bg.wasm includes the Rust standard library (MIT OR Apache-2.0, https://github.com/rust-lang/rust) and the crates below.`, ...[...texts].map(([text, names]) => `${line}\n${names.join('\n')}\n${line}\n${text}`), ...(missing.length ? [`${line}\nNo license file in the published crate:\n${missing.join('\n')}`] : [])].join('\n\n') + '\n';
fs.writeFileSync(path.join(import.meta.dirname, 'pkg/THIRD-PARTY.txt'), out); console.log(`pkg/THIRD-PARTY.txt: ${texts.size} metin, ${missing.length} dosyasız`);
