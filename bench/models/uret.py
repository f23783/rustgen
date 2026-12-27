"""Deneme modellerini üretir (dış dosya indirmeden): ozellik.glb, golge.glb, metal.glb, ton.glb, karakter.glb, yuz.glb, cevre.hdr, muze-<K>.glb ve karma-<K>.glb. Kullanım: python3 -I uret.py [K | karma-K ...]"""
import io, json, struct, sys, math
from pathlib import Path
import numpy as np
from PIL import Image

class Glb:
    def __init__(s):
        s.bin = bytearray(); s.j = dict(asset=dict(version='2.0', generator='rustgen uret.py'), scene=0, scenes=[dict(nodes=[])], nodes=[], meshes=[], materials=[], accessors=[], bufferViews=[], images=[], textures=[], samplers=[dict(magFilter=9729, minFilter=9987)], extensionsUsed=[])
    def view(s, b, target=None):
        while len(s.bin) % 4: s.bin.append(0)
        v = dict(buffer=0, byteOffset=len(s.bin), byteLength=len(b)); s.bin += b
        if target: v['target'] = target
        s.j['bufferViews'].append(v); return len(s.j['bufferViews']) - 1
    def acc(s, a, kind, target=34962):
        a = np.ascontiguousarray(a); ct = {'f': 5126, 'I': 5125, 'L': 5125, 'H': 5123, 'B': 5121}[a.dtype.char]
        d = dict(bufferView=s.view(a.tobytes(), target), componentType=ct, count=len(a), type=kind)
        if kind == 'VEC3' and target == 34962: d.update(min=a.min(0).tolist(), max=a.max(0).tolist())
        s.j['accessors'].append(d); return len(s.j['accessors']) - 1
    def tex(s, arr, sampler=0, fmt='PNG'):
        b = io.BytesIO(); Image.fromarray(arr).save(b, fmt, **({'quality': 95, 'subsampling': 0} if fmt == 'JPEG' else {}))
        s.j['images'].append(dict(bufferView=s.view(b.getvalue()), mimeType='image/' + fmt.lower())); s.j['textures'].append(dict(source=len(s.j['images']) - 1, sampler=sampler)); return len(s.j['textures']) - 1
    def mat(s, **k): s.j['materials'].append(k); return len(s.j['materials']) - 1
    def mesh(s, g, m, **extra):
        a = dict(POSITION=s.acc(g['p'], 'VEC3'), **{k: s.acc(v, t) for k, v, t in [('NORMAL', g.get('n'), 'VEC3'), ('TEXCOORD_0', g.get('uv'), 'VEC2'), ('TEXCOORD_1', g.get('uv1'), 'VEC2'), ('TANGENT', g.get('t'), 'VEC4'), ('COLOR_0', g.get('c'), 'VEC4'), ('JOINTS_0', g.get('j'), 'VEC4'), ('WEIGHTS_0', g.get('w'), 'VEC4')] if v is not None})
        p = dict(attributes=a, material=m, **extra)
        if g.get('i') is not None: p['indices'] = s.acc(g['i'].astype('I').reshape(-1), 'SCALAR', 34963)
        s.j['meshes'].append(dict(primitives=[p])); return len(s.j['meshes']) - 1
    def node(s, root=True, **k):
        s.j['nodes'].append(k); i = len(s.j['nodes']) - 1; k.setdefault('name', f'n{i}')
        if root: s.j['scenes'][0]['nodes'].append(i)
        return i
    def save(s, path):
        s.j['buffers'] = [dict(byteLength=len(s.bin))]; j = {k: v for k, v in s.j.items() if v != []}
        js = json.dumps(j, separators=(',', ':')).encode(); js += b' ' * (-len(js) % 4); b = bytes(s.bin) + b'\0' * (-len(s.bin) % 4)
        Path(path).write_bytes(struct.pack('<III', 0x46546C67, 2, 28 + len(js) + len(b)) + struct.pack('<II', len(js), 0x4E4F534A) + js + struct.pack('<II', len(b), 0x004E4942) + b)
        print(path, f'{Path(path).stat().st_size / 1e6:.1f} MB', len(s.j['meshes']), 'mesh', len(s.j['nodes']), 'düğüm')

def surface(f, u, v, wrap=True):
    """f(U,V)→xyz yüzeyi: normal, uv ve teğet sonlu farkla."""
    U, V = np.meshgrid(np.linspace(0, 1, u + 1), np.linspace(0, 1, v + 1)); e = 1e-4
    P = f(U, V); du = f(U + e, V) - f(U - e, V); dv = f(U, V + e) - f(U, V - e)
    n = np.cross(dv, du); l = np.linalg.norm(n, axis=-1, keepdims=True); n = np.where(l > 1e-12, n / np.maximum(l, 1e-12), P / np.maximum(np.linalg.norm(P, axis=-1, keepdims=True), 1e-9))
    t = du - n * (du * n).sum(-1, keepdims=True); tl = np.linalg.norm(t, axis=-1, keepdims=True); t = np.where(tl > 1e-12, t / np.maximum(tl, 1e-12), [1., 0, 0]); w = np.sign((np.cross(n, t) * dv).sum(-1)); w[w == 0] = 1
    a = np.arange((u + 1) * (v + 1)).reshape(v + 1, u + 1); q = [a[:-1, :-1], a[1:, :-1], a[:-1, 1:], a[1:, 1:]]
    return dict(p=P.reshape(-1, 3).astype('f'), n=n.reshape(-1, 3).astype('f'), uv=np.stack([U, V], -1).reshape(-1, 2).astype('f'), t=np.concatenate([t, w[..., None]], -1).reshape(-1, 4).astype('f'),
                i=np.stack([q[0], q[1], q[2], q[2], q[1], q[3]], -1).reshape(-1, 3))
def ball(r=1., bump=0., seed=0, u=32, v=20):
    g = np.random.default_rng(seed); k = g.integers(1, 6, (4, 2)); ph = g.uniform(0, 6.28, 4); am = g.uniform(.3, 1, 4) * bump / 2
    def f(U, V):
        a, b = U * 2 * np.pi, V * np.pi; R = r * (1 + sum(m * np.sin(x * a + p) * np.sin(b) ** 2 * np.cos(y * b) for m, (x, y), p in zip(am, k, ph)))
        return np.stack([-np.cos(a) * np.sin(b) * R, np.cos(b) * R, np.sin(a) * np.sin(b) * R], -1)
    return surface(f, u, v)
def quad(s=1.): return surface(lambda U, V: np.stack([(U - .5) * 2 * s, (.5 - V) * 2 * s, 0 * U], -1), 4, 4)

def noise(n, seed, cells=8):
    g = np.random.default_rng(seed); out = np.zeros((n, n))
    for o in range(4):
        c = cells << o; a = g.random((c, c)); im = Image.fromarray((np.pad(a, ((1, 2), (1, 2)), 'wrap') * 255).astype('uint8')).resize((n * (c + 3) // c, n * (c + 3) // c), Image.BICUBIC); s = n // c; out += np.asarray(im)[s:s + n, s:s + n] / 255 / 2 ** o
    return (out - out.min()) / np.ptp(out)
def tiles(n, seed, a, b, k=8):
    y, x = np.mgrid[0:n, 0:n] * k // n; h = noise(n, seed)[..., None]; c = np.where(((x + y) % 2)[..., None] == 0, a, b) * (.7 + .3 * h); return np.clip(c, 0, 255).astype('uint8')
def normalmap(h, s=4.):
    dx = (np.roll(h, -1, 1) - np.roll(h, 1, 1)) * s; dy = (np.roll(h, -1, 0) - np.roll(h, 1, 0)) * s; n = np.stack([-dx, -dy, np.ones_like(h) * .1 * s / 4], -1); n /= np.linalg.norm(n, axis=-1, keepdims=True); return ((n * .5 + .5) * 255).round().astype('uint8')
def orm(n, seed): h = noise(n, seed); return np.stack([.3 + .7 * h, .15 + .8 * noise(n, seed + 1), (noise(n, seed + 2) > .5) * 1.], -1).__mul__(255).astype('uint8')

def ozellik(path):
    g = Glb(); g.j['samplers'] += [dict(magFilter=9728, minFilter=9728, wrapS=33071, wrapT=33071), dict(magFilter=9729, minFilter=9987, wrapS=33648, wrapT=33648), dict(magFilter=9729, minFilter=9729)]
    base = g.tex(tiles(512, 1, [230, 90, 60], [240, 220, 180])); jpg = g.tex(tiles(256, 5, [60, 120, 170], [230, 230, 235]), fmt='JPEG'); rm = g.tex(orm(512, 2)); nm = g.tex(normalmap(noise(512, 3), 6)); em = g.tex((tiles(256, 4, [255, 160, 30], [0, 0, 0], 6)))
    px = np.array([[[255, 0, 0], [0, 255, 0]], [[0, 0, 255], [255, 255, 0]]], 'uint8'); near = g.tex(px, 1); mir = g.tex(px.repeat(32, 0).repeat(32, 1), 2)
    yy, xx = np.mgrid[0:256, 0:256] / 256; holes = np.dstack([tiles(256, 7, [90, 180, 120], [40, 90, 60]), ((np.sin(xx * 40) * np.sin(yy * 40) * .5 + .5) * 255).astype('uint8')]); hole = g.tex(holes); nomip = g.tex(tiles(512, 8, [255, 255, 255], [20, 20, 20], 64), 3)
    P = lambda **k: dict(pbrMetallicRoughness=dict(dict(metallicFactor=0., roughnessFactor=.6), **k)); T = lambda i, **k: dict(index=i, **k); notan = lambda d: {k: v for k, v in d.items() if k != 't'}
    b = ball(.85); q = quad(.8); rng = np.random.default_rng(0); col = dict(notan(b), c=np.concatenate([(b['n'] * .5 + .5), np.ones((len(b['p']), 1))], 1).astype('f')); uv1 = dict(notan(q), uv1=(q['uv'] * 3).astype('f'))
    X = 'KHR_texture_transform'; g.j['extensionsUsed'] += [X, 'KHR_materials_unlit', 'KHR_materials_emissive_strength', 'KHR_lights_punctual']
    items = [
        (b, P(baseColorTexture=T(base))), (b, P(baseColorTexture=T(jpg), roughnessFactor=.25)), (b, P(metallicFactor=1., roughnessFactor=1., metallicRoughnessTexture=T(rm), baseColorFactor=[.9, .7, .4, 1])),
        (b, dict(P(baseColorFactor=[.6, .6, .65, 1], roughnessFactor=.4), normalTexture=T(nm))), (notan(b), dict(P(baseColorFactor=[.6, .6, .65, 1], roughnessFactor=.4), normalTexture=T(nm, scale=.7))), (b, dict(P(baseColorTexture=T(base)), occlusionTexture=T(rm, strength=.9))),
        (b, dict(P(baseColorFactor=[.05, .05, .05, 1]), emissiveTexture=T(em), emissiveFactor=[1, 1, 1], extensions=dict(KHR_materials_emissive_strength=dict(emissiveStrength=1.5)))), (q, P(baseColorTexture=T(near))), (dict(q, uv=(q['uv'] * 4 - 1).astype('f')), P(baseColorTexture=T(mir))),
        (uv1, P(baseColorTexture=T(base, texCoord=1))), (q, P(baseColorTexture=T(jpg, extensions={X: dict(offset=[.2, .1], rotation=.6, scale=[2, 1.5])}))), (q, dict(P(baseColorTexture=T(hole)), alphaMode='MASK', alphaCutoff=.45, doubleSided=True)),
        (q, dict(P(baseColorTexture=T(hole), baseColorFactor=[1, 1, 1, .7]), alphaMode='BLEND')), (b, dict(P(baseColorFactor=[.2, .5, .9, .45], roughnessFactor=.1), alphaMode='BLEND', doubleSided=True)), (q, dict(P(baseColorTexture=T(base)), extensions=dict(KHR_materials_unlit={}))),
        (col, P(roughnessFactor=.8)), ({k: b[k] for k in ('p', 'i')}, P(baseColorFactor=[.8, .5, .3, 1])), (dict(q, uv=(q['uv'] * 6).astype('f')), P(baseColorTexture=T(nomip))),
        (b, dict(P(baseColorTexture=T(base), metallicRoughnessTexture=T(rm), metallicFactor=1., roughnessFactor=1.), normalTexture=T(nm), occlusionTexture=T(rm), emissiveTexture=T(em), emissiveFactor=[.3, .3, .3])), (q, dict(P(baseColorFactor=[.9, .3, .5, 1]), doubleSided=True)),
    ]
    for n, (geo, m) in enumerate(items):
        x, y = (n % 5 - 2) * 2.1, (1.5 - n // 5) * 2.1; extra = {}
        if n == 19: extra = dict(rotation=[0, math.sin(1.35), 0, math.cos(1.35)])
        elif n % 3 == 1: extra = dict(rotation=[.1961, .1961, 0, .9608], scale=[1, .8, 1.1])
        g.node(mesh=g.mesh(geo, g.mat(**m)), translation=[x, y, 0], **extra)
    # iç içe düğümler ve iki üst üste saydam yüzey
    s = g.mesh(ball(.3), g.mat(**P(baseColorTexture=T(jpg)))); c2 = g.node(False, mesh=s, translation=[.7, 0, 0], scale=[.6, .6, .6]); c1 = g.node(False, mesh=s, translation=[.8, 0, 0], rotation=[0, 0, .3827, .9239], children=[c2]); g.node(mesh=s, translation=[-5.6, 3.2, .8], children=[c1])
    for z, c in [(1.6, [1, .2, .2, .5]), (1.2, [.2, .4, 1, .5])]: g.node(mesh=g.mesh(quad(.5), g.mat(**dict(P(baseColorFactor=c), alphaMode='BLEND'))), translation=[4.6 + z * .3, -3.0, z])
    g.j['extensions'] = dict(KHR_lights_punctual=dict(lights=[dict(type='point', color=[1, .8, .6], intensity=30.)])); g.node(translation=[0, 0, 3.5], extensions=dict(KHR_lights_punctual=dict(light=0)))
    g.save(path)

def box(x, y, z):
    f = [surface(lambda U, V, a=a, s=s: np.roll(np.stack([(U - .5) * s, .5 - V, 0 * U + .5 * s], -1), a, -1), 2, 2) for a in range(3) for s in (1, -1)]
    k = len(f[0]['p']); g = {q: np.concatenate([h[q] for h in f]) for q in ('p', 'n', 'uv', 't')}; g['p'] = (g['p'] * [x, y, z]).astype('f'); g['i'] = np.concatenate([h['i'] + n * k for n, h in enumerate(f)]); return g

def golge(path):
    """Zemin, duvar, sütunlar; delikli, saydam, tek ve çift yüzlü düzlemler; normal haritalı ve iç içe düğümler."""
    g = Glb(); P = lambda **k: dict(pbrMetallicRoughness=dict(dict(metallicFactor=0., roughnessFactor=.7), **k)); T = lambda i, **k: dict(index=i, **k); C = lambda *c: P(baseColorFactor=[*c, 1])
    base = g.tex(tiles(512, 1, [190, 180, 165], [120, 125, 135])); nm = g.tex(normalmap(noise(512, 3), 6)); yy, xx = np.mgrid[0:256, 0:256] / 256
    hole = g.tex(np.dstack([tiles(256, 7, [90, 180, 120], [40, 90, 60]), ((np.sin(xx * 25.13) * np.sin(yy * 25.13) * .5 + .5) * 255).astype('uint8')])); up = [-.7071068, 0, 0, .7071068]; h = lambda a: [0, math.sin(a / 2), 0, math.cos(a / 2)]
    g.node(mesh=g.mesh(quad(8.), g.mat(**P(baseColorTexture=T(base)))), rotation=up); g.node(mesh=g.mesh(quad(8.), g.mat(**C(.55, .5, .6))), translation=[0, 4, -6])
    col = g.mesh(box(.6, 3, .6), g.mat(**C(.85, .45, .3))); red = g.mat(**C(.8, .3, .25)); [g.node(mesh=col, translation=[x, 1.5, z], rotation=h(x)) for x in (-4.5, -1.5, 4.5) for z in (-3.5, 2.5)]
    g.node(mesh=g.mesh(ball(.9), g.mat(**dict(C(.6, .65, .8), normalTexture=T(nm)))), translation=[0, 1.2, 0]); g.node(mesh=g.mesh(ball(.7, .5, 3), g.mat(**C(.3, .6, .4))), translation=[3, 2.6, 0], scale=[1, .7, 1.3])
    g.node(mesh=g.mesh(quad(1.), g.mat(**dict(P(baseColorTexture=T(hole)), alphaMode='MASK', alphaCutoff=.45, doubleSided=True))), translation=[-3, 1.6, .5], rotation=h(.5))
    g.node(mesh=g.mesh(quad(.8), g.mat(**dict(P(baseColorFactor=[.3, .5, 1, .4]), alphaMode='BLEND', doubleSided=True))), translation=[1.7, 1.2, 2.6], rotation=h(-.4)); g.node(mesh=g.mesh(quad(.7), g.mat(**C(.9, .8, .3))), translation=[-1.2, 3.4, 1.2], rotation=[-.5, 0, 0, .8660254]); g.node(mesh=g.mesh(quad(.7), g.mat(**dict(C(.9, .4, .7), doubleSided=True))), translation=[2.8, 1., -2.5], rotation=h(1.1))
    b = g.mesh(box(.5, .5, .5), red); c2 = g.node(False, mesh=b, translation=[0, 1., 0], scale=[.7, .7, .7]); c1 = g.node(False, mesh=b, translation=[.2, .9, 0], rotation=h(.6), children=[c2]); g.node(mesh=b, translation=[-2.6, .25, 3.8], children=[c1])
    g.save(path)

def muze(path, K, fmt='JPEG'):
    g = Glb(); r = np.random.default_rng(42); mats = []
    for m in range(8):
        c = r.integers(60, 250, (2, 3)); mats.append(g.mat(pbrMetallicRoughness=dict(baseColorTexture=dict(index=g.tex(tiles(512, m, c[0], c[1]), fmt=fmt)), metallicRoughnessTexture=dict(index=g.tex(orm(512, 20 + m))), metallicFactor=.6, roughnessFactor=1.), normalTexture=dict(index=g.tex(normalmap(noise(512, 40 + m), 3)))))
    side = K ** (1 / 3) * 3.
    for k in range(K): g.node(mesh=g.mesh(ball(r.uniform(.6, 1.1), .5, k, *[(12, 8), (16, 12), (24, 16)][k % 3]), mats[k % 8]), translation=((r.random(3) - .5) * side).tolist())
    g.save(path)

def karakter(path):
    """İskelet denemesi: 42 kemikli insansı, iki parça (dokulu gövde, metal eklem küreleri). Klipler: 'yuru' (doğrusal, 30 kare/sn), 'salla' (kübik, yalnız kollar ve baş), 'dur' (basamaklı)."""
    B = [('kalca', -1, (0, 1., 0)), ('bel', 0, (0, .15, 0)), ('gogus', 1, (0, .18, 0)), ('omuz', 2, (0, .17, 0)), ('boyun', 3, (0, .1, 0)), ('bas', 4, (0, .12, 0))]
    for s, x in (('L', 1), ('R', -1)):
        k = len(B); B += [(s + 'kopru', 3, (.09 * x, .02, 0)), (s + 'kol', k, (.12 * x, 0, 0)), (s + 'onkol', k + 1, (.27 * x, 0, 0)), (s + 'el', k + 2, (.25 * x, 0, 0))]
        for f in range(5): B += [(f'{s}p{f}a', k + 3, (.08 * x, 0, .035 * (f - 2))), (f'{s}p{f}b', len(B), (.045 * x, 0, 0))]
        k = len(B); B += [(s + 'uyluk', 0, (.1 * x, -.05, 0)), (s + 'baldir', k, (0, -.43, 0)), (s + 'ayak', k + 1, (0, -.42, .0)), (s + 'parmak', k + 2, (0, -.06, .14))]
    n = len(B); rest = np.zeros((n, 3)); [rest.__setitem__(i, np.array(t) + (rest[p] if p >= 0 else 0)) for i, (_, p, t) in enumerate(B)]; kids = [[c for c in range(n) if B[c][1] == i] for i in range(n)]
    R = lambda name: .17 if name in ('kalca', 'bel', 'gogus') else .15 if name == 'omuz' else .06 if name == 'boyun' else .13 if name == 'bas' else .018 if name[1] == 'p' and name[2:3].isdigit() else .085 if 'uyluk' in name else .055
    parts = []; balls = []
    for i, (name, p, _) in enumerate(B):
        ends = [rest[c] for c in kids[i][:1]] or [rest[i] + (np.array([0, .16, 0]) if name == 'bas' else (rest[i] - rest[p]) * .6)]; a, b = rest[i], ends[0]; ax = b - a; L = np.linalg.norm(ax); ax = ax / L; e1 = np.cross(ax, [0, 0, 1.] if abs(ax[2]) < .9 else [1., 0, 0]); e1 /= np.linalg.norm(e1); e2 = np.cross(ax, e1); r = R(name)
        def f(U, V): t = V * np.pi; c = -np.cos(t) * (.5 + r / L * .55) + .5; q = r * np.sin(t); w = U * 2 * np.pi; return a + ax * (c * L)[..., None] + e1 * (q * np.cos(w))[..., None] + e2 * (q * np.sin(w))[..., None]
        s = surface(f, 12, 9); t = (s['p'] - a) @ ax / L; child = kids[i][0] if kids[i] else i; up = np.clip((.35 - t) / .7, 0, .5); dn = np.clip((t - .65) / .7, 0, .5); par = p if p >= 0 else i
        s['j'] = np.stack([np.full_like(t, i), np.full_like(t, par), np.full_like(t, child), 0 * t], -1).astype('H'); s['w'] = np.stack([1 - up - dn, up, dn, 0 * t], -1).astype('f'); parts.append(s)
        k = {q: v for q, v in ball(r * .55, u=10, v=7).items()}; k['p'] = (k['p'] + a + np.array([0, 0, r * .75])).astype('f'); m = len(k['p']); k['j'] = np.tile([i, 0, 0, 0], (m, 1)).astype('H'); k['w'] = np.tile([1., 0, 0, 0], (m, 1)).astype('f'); balls.append(k)
    def join(ps): o = np.cumsum([0] + [len(q['p']) for q in ps]); return {**{k: np.concatenate([q[k] for q in ps]) for k in ('p', 'n', 'uv', 't', 'j', 'w')}, 'i': np.concatenate([q['i'] + d for q, d in zip(ps, o)])}
    g = Glb(); body = g.mat(pbrMetallicRoughness=dict(baseColorTexture=dict(index=g.tex(tiles(256, 1, [230, 120, 60], [240, 215, 170]))), metallicFactor=0., roughnessFactor=.6), normalTexture=dict(index=g.tex(normalmap(noise(256, 3), 3)))); steel = g.mat(pbrMetallicRoughness=dict(baseColorFactor=[.35, .5, .75, 1], metallicFactor=.8, roughnessFactor=.35))
    mesh = g.mesh(join(parts), body); second = g.mesh({k: v for k, v in join(balls).items() if k != 't'}, steel); g.j['meshes'][mesh]['primitives'] += g.j['meshes'].pop(second)['primitives']; g.j['meshes'][mesh]['name'] = 'govde'
    base = len(g.j['nodes']); [g.node(False, name=name, translation=[float(x) for x in t], **(dict(children=[base + c for c in kids[i]]) if kids[i] else {})) for i, (name, _, t) in enumerate(B)]
    ibm = np.tile(np.eye(4), (n, 1, 1)); ibm[:, 3, :3] = -rest; g.j['skins'] = [dict(joints=[base + i for i in range(n)], inverseBindMatrices=g.acc(ibm.astype('f').reshape(n, 16), 'MAT4', None))]
    g.node(name='karakter', children=[base, g.node(False, name='govde', mesh=mesh, skin=0)]); at = {b[0]: i for i, b in enumerate(B)}
    def quat(axis, a): a = np.asarray(a) / 2; return np.concatenate([np.sin(a)[:, None] * np.asarray(axis, float), np.cos(a)[:, None]], 1).astype('f')
    def clip(name, times, tracks, mode='LINEAR'):
        ti = g.acc(times.astype('f'), 'SCALAR', None); sm, ch = [], []
        for bone, path, v in tracks: ch.append(dict(sampler=len(sm), target=dict(node=base + at[bone], path=path))); sm.append(dict(input=ti, output=g.acc(v.astype('f'), 'VEC4' if path == 'rotation' else 'VEC3', None), interpolation=mode))
        g.j.setdefault('animations', []).append(dict(name=name, samplers=sm, channels=ch))
    t = np.arange(37) / 30; w = t / 1.2 * 2 * np.pi; S = np.sin; tr = [('kalca', 'translation', np.stack([.02 * S(w), 1 + .025 * np.cos(2 * w), 0 * w], -1)), ('kalca', 'rotation', quat([0, 1, 0], .12 * S(w))), ('bel', 'rotation', quat([0, 1, 0], -.1 * S(w))), ('gogus', 'rotation', quat([0, 1, 0], -.12 * S(w))), ('omuz', 'rotation', quat([1, 0, 0], .05 * S(2 * w))), ('boyun', 'rotation', quat([0, 1, 0], .08 * S(w))), ('bas', 'rotation', quat([1, 0, 0], .06 * S(2 * w + 1)))]
    for s, x, ph in (('L', 1, 0), ('R', -1, np.pi)):
        q = w + ph; down = quat([0, 0, 1], np.full_like(w, -1.25 * x)); sw = quat([1, 0, 0], .6 * S(q)); a, b = sw.T, down.T; tr += [(s + 'kol', 'rotation', np.stack([a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1], a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0], a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3], a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2]], -1)), (s + 'onkol', 'rotation', quat([0, 1, 0], x * (-.5 - .3 * S(q)))), (s + 'kopru', 'rotation', quat([0, 1, 0], .08 * S(q))), (s + 'el', 'rotation', quat([0, 0, 1], .2 * S(q + 1))),
            (s + 'uyluk', 'rotation', quat([1, 0, 0], -.55 * S(q))), (s + 'baldir', 'rotation', quat([1, 0, 0], .45 + .45 * S(q - 1.2))), (s + 'ayak', 'rotation', quat([1, 0, 0], .25 * S(q + .6))), (s + 'parmak', 'rotation', quat([1, 0, 0], -.2 + .2 * S(q)))]
        tr += [(f'{s}p{f}{e}', 'rotation', quat([0, 0, 1], x * (-.4 - .25 * S(w + f * .3)))) for f in range(5) for e in 'ab']
    clip('yuru', t, tr)
    k = np.array([0., .4, .7, 1.3, 1.6]); spline = lambda v: np.stack([np.gradient(v, k, axis=0), v, np.gradient(v, k, axis=0)], 1).reshape(-1, v.shape[1]); clip('salla', k, [('Rkol', 'rotation', spline(quat([0, 0, 1], [1.2, -.9, -1.2, -.8, 1.2]))), ('Ronkol', 'rotation', spline(quat([0, 0, 1], [0, -.9, -.2, -.9, 0]))), ('bas', 'rotation', spline(quat([0, 1, 0], [0, .5, .2, -.5, 0]))), ('bas', 'scale', spline(np.array([[1, 1, 1], [1.1, .9, 1.1], [.95, 1.1, .95], [1, 1, 1], [1, 1, 1.]])))], 'CUBICSPLINE')
    clip('dur', np.array([0., .5, 1.]), [('gogus', 'rotation', quat([1, 0, 0], [.3, -.2, .3])), ('Luyluk', 'rotation', quat([1, 0, 0], [-1., .2, -1.]))], 'STEP')
    g.save(path)

def yuz(path, T=52):
    """Morph denemesi: 6 bin köşeli baş, yüz tanıma kütüphanelerindeki gibi 52 hedef; çoğu yalnız küçük bir bölgeyi oynatır (seyrek erişimci). Klipler: 'konus' (doğrusal, 30 kare/sn, aynı anda ~12 hedef), 'mimik' (kübik), 'dur' (basamaklı)."""
    g = Glb(); rg = np.random.default_rng(5); U, V = 96, 64
    def head(u, v): a, b = u * 2 * np.pi, v * np.pi; r = .5 * (1 + .12 * np.cos(b) + .1 * np.exp(-((b - 1.65) ** 2 * 30 + (np.angle(np.exp(1j * (a - np.pi / 2)))) ** 2 * 25))); return np.stack([-np.cos(a) * np.sin(b) * r * .82, np.cos(b) * r * 1.1 + .8, np.sin(a) * np.sin(b) * r], -1)
    base = surface(head, U, V); n = len(base['p']); zero = dict(componentType=5126, count=n, type='VEC3', min=[0, 0, 0], max=[0, 0, 0])
    def sparse(d):
        k = np.flatnonzero((d != 0).any(1)); return g.j['accessors'].append(dict(componentType=5126, count=len(d), type='VEC3', min=d.min(0).tolist(), max=d.max(0).tolist(), sparse=dict(count=len(k), indices=dict(bufferView=g.view(k.astype('H').tobytes()), componentType=5123), values=dict(bufferView=g.view(d[k].astype('f').tobytes()))))) or len(g.j['accessors']) - 1
    targets, touched = [], 0
    for k in range(T):
        wide = k < 10; ca, cb = np.pi / 2 + rg.uniform(-1, 1), rg.uniform(.9, 2.5); s = rg.uniform(1.2, 1.7) if wide else rg.uniform(.3, .8); push = rg.uniform(-.1, .1, 3) * (1 if wide else .7)
        def f(u, v, ca=ca, cb=cb, s=s, push=push): a, b = u * 2 * np.pi, v * np.pi; q = 1 - (np.angle(np.exp(1j * (a - ca))) ** 2 * np.sin(b) ** 2 + (b - cb) ** 2) / s ** 2; return head(u, v) + np.where(q > 0, q, 0)[..., None] ** 2 * push
        m = surface(f, U, V); d = m['p'] - base['p']; touched += (d != 0).any(1).sum(); targets.append(dict(POSITION=sparse(d), NORMAL=sparse(m['n'] - base['n'])))
    skin = g.mat(pbrMetallicRoughness=dict(baseColorTexture=dict(index=g.tex(tiles(256, 3, [225, 170, 140], [205, 140, 110], 24))), metallicFactor=0., roughnessFactor=.55)); eye = g.mat(pbrMetallicRoughness=dict(baseColorFactor=[.9, .95, 1, 1], metallicFactor=.1, roughnessFactor=.15)); mesh = g.mesh({k: v for k, v in base.items() if k != 't'}, skin, targets=targets)
    eyes = [ball(.07, u=16, v=12) for _ in 'LR']; [e.update(p=(e['p'] + np.array([.16 * x, .9, .39])).astype('f')) for e, x in zip(eyes, (1, -1))]; both = {k: np.concatenate([e[k] for e in eyes]) for k in ('p', 'n')}; both['i'] = np.concatenate([eyes[0]['i'], eyes[1]['i'] + len(eyes[0]['p'])]); m = len(both['p'])
    g.j['accessors'].append(dict(zero, count=m)); none = len(g.j['accessors']) - 1; blink = np.zeros((m, 3), 'f'); blink[:, 1] = (.9 - both['p'][:, 1]) * .8; blink[abs(blink) < 1e-9] = 0
    second = g.mesh(both, eye, targets=[dict(POSITION=sparse(blink) if k == 7 else none) for k in range(T)]); g.j['meshes'][mesh]['primitives'] += g.j['meshes'].pop(second)['primitives']; g.j['meshes'][mesh].update(name='yuz', weights=[0.] * T, extras=dict(targetNames=[f'hedef{k}' for k in range(T)])); g.node(name='bas', mesh=mesh)
    def clip(name, times, w, mode): g.j.setdefault('animations', []).append(dict(name=name, samplers=[dict(input=g.acc(times.astype('f'), 'SCALAR', None), output=g.acc(w.astype('f').reshape(-1), 'SCALAR', None), interpolation=mode)], channels=[dict(sampler=0, target=dict(node=0, path='weights'))]))
    t = np.arange(61) / 30; w = np.zeros((61, T))
    for k in range(T): c = rg.uniform(0, 2); w[:, k] = np.clip(1 - (np.abs((t - c + 1) % 2 - 1) / .24) ** 2, 0, 1) * rg.uniform(.5, 1.)
    clip('konus', t, w, 'LINEAR'); k = np.array([0., .5, 1., 1.6]); v = np.zeros((4, T)); v[1:3] = rg.uniform(-.3, .8, (2, T)) * (rg.random(T) < .3); clip('mimik', k, np.stack([np.gradient(v, k, axis=0), v, np.gradient(v, k, axis=0)], 1), 'CUBICSPLINE'); clip('dur', np.array([0., .7, 1.4]), rg.uniform(0, .7, (3, T)) * (rg.random((3, T)) < .2), 'STEP')
    g.save(path); print(f'  {n} köşe, köşe başına {touched / n:.1f} / {T} hedef, aynı anda ortalama {(w > 0).sum(1).mean():.1f} etkin')

def karma(path, K):
    """Küme + örnekli yol aynı karede: ~%70 benzersiz küçük geometri (10 malzeme sınıfı, saydam en çok 10), ~%25 üç paylaşılan mesh, 4 büyük, ~%5 iç içe."""
    g = Glb(); r = np.random.default_rng(42); P = lambda **k: dict(pbrMetallicRoughness=dict(dict(metallicFactor=0., roughnessFactor=.6), **k)); T = lambda i, **k: dict(index=i, **k)
    base = g.tex(tiles(256, 1, [230, 90, 60], [240, 220, 180]), fmt='JPEG'); rm = g.tex(orm(256, 2)); nm = g.tex(normalmap(noise(256, 3), 4)); yy, xx = np.mgrid[0:256, 0:256] / 256
    hole = g.tex(np.dstack([tiles(256, 7, [90, 180, 120], [40, 90, 60]), ((np.sin(xx * 50.27) * np.sin(yy * 25.13) * .5 + .5) * 255).astype('uint8')]))
    mats = [g.mat(**m) for m in [
        P(baseColorFactor=[.8, .5, .3, 1]), P(baseColorTexture=T(base)), dict(P(metallicFactor=1., roughnessFactor=1., metallicRoughnessTexture=T(rm)), normalTexture=T(nm)),
        dict(P(baseColorFactor=[.6, .6, .65, 1], roughnessFactor=.4), normalTexture=T(nm)), P(roughnessFactor=.8), P(baseColorTexture=T(base, texCoord=1)),
        dict(P(baseColorTexture=T(hole)), alphaMode='MASK', alphaCutoff=.45, doubleSided=True), dict(P(baseColorFactor=[.9, .3, .5, 1]), doubleSided=True),
        dict(P(baseColorFactor=[.05, .05, .05, 1]), emissiveFactor=[1., .6, .15]), dict(P(baseColorFactor=[.2, .5, .9, .45], roughnessFactor=.1), alphaMode='BLEND')]]
    def small(k, c):
        b = ball(r.uniform(.6, 1.1), .5, k, *[(10, 6), (12, 8), (16, 10), (20, 12), (24, 16), (28, 16)][r.integers(6)])
        geo = {q: b[q] for q in ('p', 'n', 'uv', 'i')}
        if c == 2: geo['t'] = b['t']
        if c == 4: geo['c'] = np.concatenate([b['n'] * .5 + .5, np.ones((len(b['p']), 1))], 1).astype('f')
        if c == 5: geo['uv1'] = (b['uv'] * [6, 3]).astype('f')
        return g.mesh(geo, mats[c])
    side = K ** (1 / 3) * 3.; at = lambda: ((r.random(3) - .5) * side).tolist()
    ninst, nchain = K // 4, K // 60; nuniq = K - 4 - ninst - 3 * nchain
    for k in range(nuniq):
        c = k % 10
        if c == 9 and k >= 100: c = k // 10 % 9  # saydam yalnız ilk 100'de: en çok 10 düğüm
        g.node(mesh=small(k, c), translation=at())
    shared = [g.mesh(ball(.8, .5, K + n, *uv), mats[m]) for n, (uv, m) in enumerate([((16, 12), 1), ((24, 16), 2), ((20, 14), 1)])]
    for k in range(ninst):
        a = r.uniform(0, math.pi); g.node(mesh=shared[k % 3], translation=at(), rotation=[0, math.sin(a), 0, math.cos(a)])
    for k in range(4): g.node(mesh=g.mesh(ball(2., .5, K + 10 + k, 64, 48), mats[[1, 2, 3, 0][k]]), translation=at())
    for k in range(nchain):
        kid = None
        for d, scale in [(2, [.7, .7, .7]), (1, [1.3, .6, .9]), (0, [1., 1.5, .7])]:
            n = nuniq + 3 * k + d; extra = {} if kid is None else dict(children=[kid])
            kid = g.node(d == 0, mesh=small(n, n % 9), translation=at() if d == 0 else [1.6, .4, 0], rotation=[0, 0, .3827, .9239], scale=scale, **extra)
    g.save(path)

def cevre(path, w=1024):
    """Radiance RGBE ortam haritası (doğrusal ışık). Yön ↔ piksel three.js'inki: u = atan2(z,x)/2π+.5, v = asin(y)/π+.5; ilk satır +Y."""
    h = w // 2; lon, lat = np.meshgrid(((np.arange(w) + .5) / w - .5) * 2 * np.pi, (.5 - (np.arange(h) + .5) / h) * np.pi); y = np.sin(lat)
    d = np.stack([np.cos(lat) * np.cos(lon), y, np.cos(lat) * np.sin(lon)], -1)
    sky = np.array([.45, .65, 1.]) + (np.array([.06, .13, .42]) - [.45, .65, 1.]) * np.sqrt(np.clip(y, 0, 1))[..., None]
    c = np.where(y[..., None] > 0, sky, [.17, .13, .10]) + np.exp(-(y / .07) ** 2)[..., None] * [.9, .6, .35]
    def rect(lon0, lat0, dlon, lat1): return (np.abs(np.angle(np.exp(1j * (lon - np.radians(lon0))))) <= np.radians(dlon)) & (np.abs(lat - np.radians(lat0)) <= np.radians(lat1))
    for lon0, lat0, dlon, dlat in [(135, 32, 22, 14), (-45, 28, 14, 20)]: c[rect(lon0, lat0, dlon, dlat)] = 8.  # ışık kutuları
    for lon0, col in [(0, [3, 0, 0]), (180, [0, 3, 3]), (90, [0, 3, 0]), (-90, [1.8, 0, 3])]: c[rect(lon0, 0, 4, 4)] = col  # +X, -X, +Z, -Z
    a, e = np.radians([35, 45]); c[d @ [np.cos(e) * np.cos(a), np.sin(e), np.cos(e) * np.sin(a)] >= np.cos(np.radians(1.5))] = [400, 380, 340]  # güneş
    m = c.max(-1); ex = np.frexp(m)[1]; px = np.dstack([c * np.ldexp(1., 8 - ex)[..., None], ex + 128]); px[m < 1e-32] = 0; px = px.astype('uint8')
    out = bytearray(f'#?RADIANCE\nFORMAT=32-bit_rle_rgbe\n\n-Y {h} +X {w}\n'.encode())
    def lit(a):
        for i in range(0, len(a), 128): q = a[i:i + 128]; out.append(len(q)); out.extend(q.tobytes())
    for row in px:
        out.extend((2, 2, w >> 8, w & 255))
        for ch in row.T:
            edge = np.r_[0, np.flatnonzero(np.diff(ch)) + 1, w]; done = 0
            for a, b in zip(edge[:-1], edge[1:]):
                if b - a < 4: continue
                lit(ch[done:a]); done = b
                for i in range(a, b, 127): out.extend((128 + min(127, b - i), ch[a]))
            lit(ch[done:])
    Path(path).write_bytes(out); print(path, f'{len(out) / 1e6:.1f} MB', f'{w}x{h}')

def metal(path):
    """PBR/ortam ışığı denemesi: pürüz × malzeme küre ızgarası, örtme haritalı arka düzlem, saydam ve unlit küre, düz ayna. Işık yok."""
    g = Glb(); P = lambda **k: dict(pbrMetallicRoughness=k); b = ball(.8, 0, 0, 48, 32); plain = {k: b[k] for k in ('p', 'n', 'i')}; q = quad(1.)
    nm = g.tex(normalmap(noise(256, 3), 6)); ao = g.tex(tiles(256, 11, [255, 255, 255], [60, 60, 60])); g.j['extensionsUsed'] += ['KHR_materials_unlit']
    rows = [([.9, .9, .9], 1., {}), ([1., .766, .336], 1., {}), ([.1, .25, .8], 0., {}), ([.9, .9, .9], 1., dict(normalTexture=dict(index=nm)))]
    for y, (c, met, ek) in enumerate(rows):
        for x, rough in enumerate([0., .1, .25, .4, .6, .8, 1.]):
            g.node(mesh=g.mesh(b if ek else plain, g.mat(**P(baseColorFactor=[*c, 1], metallicFactor=met, roughnessFactor=rough), **ek)), translation=[(x - 3) * 2., (1.5 - y) * 2., 0])
    g.node(mesh=g.mesh(q, g.mat(**P(baseColorFactor=[.7, .7, .7, 1], metallicFactor=0., roughnessFactor=.8), occlusionTexture=dict(index=ao))), translation=[0, 0, -1.5], scale=[7.2, 4.2, 1])
    g.node(mesh=g.mesh(plain, g.mat(**P(baseColorFactor=[.7, .85, 1, .25], metallicFactor=0., roughnessFactor=.05), alphaMode='BLEND')), translation=[-8.7, 1.2, 0])
    g.node(mesh=g.mesh(plain, g.mat(**P(baseColorFactor=[.9, .4, .1, 1]), extensions=dict(KHR_materials_unlit={}))), translation=[-8.7, -1.2, 0])
    g.node(mesh=g.mesh(quad(1.5), g.mat(**P(baseColorFactor=[.95, .95, .95, 1], metallicFactor=1., roughnessFactor=0.), doubleSided=True)), translation=[8.8, 0, 0], rotation=[0, -.258819, 0, .9659258])
    g.save(path)

def ton(path):
    """Ton eğrisi denemesi: ışıksız kareler. Sütun: 2^-10 … 2^15 parlaklık; satır: gri, doygun ve ara renkler. Ekranı düz renk doldurur, kenar yumuşatma yok."""
    g = Glb(); g.j['extensionsUsed'] += ['KHR_materials_emissive_strength']; q = {k: v for k, v in quad(.24).items() if k != 't'}
    rows = [(1, 1, 1), (1, 0, 0), (0, 1, 0), (0, 0, 1), (1, .5, .1), (.1, .4, 1), (.9, .1, .8), (.3, .8, .25), (1, .95, .9), (.02, .02, 1)]
    for y, c in enumerate(rows):
        for x in range(26):
            m = g.mat(pbrMetallicRoughness=dict(baseColorFactor=[0, 0, 0, 1], metallicFactor=1., roughnessFactor=1.), emissiveFactor=list(map(float, c)), extensions=dict(KHR_materials_emissive_strength=dict(emissiveStrength=2. ** (x - 10))))
            g.node(mesh=g.mesh(q, m), translation=[(x - 12.5) * .55, (4.5 - y) * .8, 0])
    g.save(path)

if __name__ == '__main__':
  here = Path(__file__).parent; ozellik(here / 'ozellik.glb'); golge(here / 'golge.glb'); cevre(here / 'cevre.hdr'); metal(here / 'metal.glb'); ton(here / 'ton.glb'); karakter(here / 'karakter.glb'); yuz(here / 'yuz.glb')
  for a in sys.argv[1:] or ['2000', 'karma-600']:
    if a.startswith('karma-'): karma(here / f'{a}.glb', int(a[6:]))
    else: muze(here / f'muze-{int(a)}.glb', int(a))
