#!/usr/bin/env python3
"""Evidence levels per model from a D1 dump. Usage: confirmed-models.py DUMP.json [models.json]
A: Test report with RX frames and an owner mark `works`, or an automatic test (`auto` in the MODEL TEST JSON line) of
an app that asked the owner to move the buds, with 3 or more steps `works`. From 7.0.0 the test runs without the owner
and marks a feature `setting`: the buds confirmed the setting, nobody checked the effect. That is no A. B: a report with a connect line and >=10 RX replies. C: no evidence.
Marks come from the MODEL TEST JSON line, else from the description lines."""
import json, os, re, runpy, sys
from collections import defaultdict

dump = json.load(open(sys.argv[1]))
mj = sys.argv[2] if len(sys.argv) > 2 else 'app/src/main/assets/models.json'
wl = json.load(open(mj))['whiteList']
by_id = {m['id'].upper(): m for m in wl}
by_name = defaultdict(list)
for m in wl:
    by_name[m['name'].lower()].append(m['id'].upper())
confirmed = {m['id'].upper() for m in wl if m.get('confirmed')}

HDR = runpy.run_path(os.path.join(os.path.dirname(__file__), "model-table.py"))["HDR"]
ev = defaultdict(lambda: {'A': [], 'B': []})  # id -> level -> [(report id, works, broken)]
mismatch, unmapped, excluded = [], [], []
for r in dump:
    log = r.get('log') or ''
    cats = r.get('categories') or ''
    is_test = 'Test' in cats
    h = HDR.search(log)
    if h:
        hname, pid = h.group(1).split('|')[-1].strip(), h.group(2).upper()
        wn = by_id[pid]['name'] if pid in by_id else '?'
        if r.get('model') and not (r['model'].strip().lower() == hname.lower() == wn.lower()):
            mismatch.append((r['id'], 'model field=' + r['model'], 'header=' + hname, 'id ' + pid + '=' + wn))
    else:
        pid = None
    if h and pid in by_id and by_id[pid]['name'].lower() != hname.lower():
        excluded.append((r['id'], hname, pid, by_id[pid]['name']))  # name picked by hand, or id shared: not credited
        continue
    if pid not in by_id:
        ids = by_name.get((hname if h else r.get('model') or '').strip().lower(), [])
        if len(ids) == 1:
            pid = ids[0]
        else:
            if log:
                unmapped.append((r['id'], r.get('model'), pid))
            continue
    rx = len(re.findall(r'\bRX:? AA ', log))
    conn = bool(re.search(r'Connected (?:to|via) ', log))
    works = broken = auto = 0
    if is_test:
        j = next((l for l in reversed(log.split('\n')) if 'MODEL TEST JSON ' in l), None)
        marks = None
        if j:
            try:
                t = json.loads(j.split('JSON ', 1)[1])
                marks = list(t.get('marks', {}).values())
                steps = {k: v for k, v in (t.get('auto') or {}).items() if k != 'restore' and isinstance(v, dict)}
                auto = 0 if 'setting' in marks else sum(1 for v in steps.values() if v.get('result') == 'works')
            except ValueError:
                pass
        if marks is None:
            marks = re.findall(r'^[^:\n]+: (works|broken|skipped)\s*$', r.get('description') or '', re.M)
        works, broken = marks.count('works'), marks.count('broken')
    if is_test and rx and (works or auto >= 3):
        ev[pid]['A'].append((r['id'], max(works, auto), broken))
    elif conn and rx >= 10:
        ev[pid]['B'].append((r['id'], works, broken))

def level(i):
    return 'A' if ev[i]['A'] else 'B' if ev[i]['B'] else 'C'

def fmt(i):
    e = ev[i]
    return ' '.join(f"{k}:" + ','.join(f"#{x[0]}(w{x[1]}/b{x[2]})" for x in e[k]) for k in 'AB' if e[k])

print('== per model id ==')
for m in sorted(wl, key=lambda m: m['name'].lower()):
    i = m['id'].upper()
    print(f"{level(i)} {i} {m['name']}{' [confirmed]' if i in confirmed else ''} {fmt(i)}")
print('\n== distinct model names per level ==')
for L in 'ABC':
    print(L, len({m['name'].lower() for m in wl if level(m['id'].upper()) == L}))
print('ids', len(wl), 'names', len({m['name'].lower() for m in wl}), 'confirmed ids', len(confirmed),
      'confirmed names', len({by_id[i]['name'].lower() for i in confirmed}))
print('\n== confirmed without level A ==')
for i in sorted(confirmed):
    if level(i) != 'A':
        print(level(i), i, by_id[i]['name'], fmt(i))
print('\n== level A not confirmed ==')
for m in wl:
    i = m['id'].upper()
    if level(i) == 'A' and i not in confirmed:
        print(i, m['name'], fmt(i))
print('\n== duplicate names (one name, several ids) ==')
for n, ids in by_name.items():
    if len(ids) > 1:
        print(n, [(i, level(i), i in confirmed) for i in ids])
print('\n== report model field differs from log header ==')
for x in mismatch:
    print(*x)
print('\n== reports with a log but no mappable model ==')
for x in unmapped:
    print(*x)
print('\n== excluded: header name differs from the name of its product id (not credited to either) ==')
for x in excluded:
    print(*x)
