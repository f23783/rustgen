const said = new Set();
/** Aynı uyarı bir kez yazılır. */
export function warn(message) { if (!said.has(message)) { said.add(message); console.warn('rustgen: ' + message); } }

/** three.js'te olup burada etkisi olmayan özellikler: okunur, yazılır, varsayılandan farklı yazılınca bir kez uyarır. */
export function unsupported(Class, defaults) {
  for (const [name, value] of Object.entries(defaults)) Object.defineProperty(Class.prototype, name, {
    configurable: true, get() { const u = this._unsupported; return u !== undefined && name in u ? u[name] : value; },
    set(v) { if (v !== value) warn(`${this.type}.${name} is not supported and has no effect`); (this._unsupported ??= {})[name] = v; },
  });
}
