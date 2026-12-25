#!/usr/bin/env python3
"""The per-model tables of docs/OPPO-PROTOCOL.md ("Models at a glance"), from the report logs.
Use: scripts/model-table.py read DB            adds the facts of each report to docs/model-facts.json
     scripts/model-table.py write              makes the tables from docs/model-facts.json only
     scripts/model-table.py explain DB MODEL   prints log lines behind a model's cells, writes nothing
DB: a sqlite file of the `reports` table, or a `wrangler d1 execute --json` dump with at least id, app, description and log.
Load a SQL dump with Python: the sqlite3 shell cuts a log at its first NUL character.

`read` is cumulative: D1 loses old logs, so a report with no log keeps the facts read before, and `read` in the file lists the
reports whose log was read. Both files are public: only catalog model names, product ids, firmware versions, protocol bytes and
counts go in. No text, time, address or device name from a report.

The log header names the buds at the time of the send, not at the time of a line, and a person can pick a wrong model by
hand. Each connection gets its own model: the Bluetooth name first (as the app does), then the product id. A name that no
Bluetooth name proves for that id does not count where two models share the id. `read` stores the evidence, `write` decides,
so later reports can settle earlier ones."""
import collections, json, os, re, sqlite3, sys

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..")
FACTS = os.path.join(ROOT, "docs/model-facts.json")
START, END = "<!-- model-table:start -->", "<!-- model-table:end -->"
# confirmed-models.py and report-statuses.py use these two too.
HDR = re.compile(r'\| (.+?) \(([0-9A-Fa-f]{6})\) firmware')
FRAME = re.compile(r"\b(TX|RX)(?:\[[^\]]*\])?:?\s+((?:[0-9A-F]{2}\s)+[0-9A-F]{2})(?=\s|$)")

TIME = re.compile(r'^(\d\d):(\d\d):(\d\d\.\d+)')
# Android: "Initiating RFCOMM connection to NAME...". Desktop: "Connected to NAME (oppo)".
NEW_LINK = re.compile(r'^[\d:.]+\s+(?:Initiating RFCOMM connection(?: to (.+?))?\.\.\.|Connected to (.+?)(?: \((?:oppo|soundcore)\))?$)')
PICKED = re.compile(r'PRODUCT ID: ([0-9A-F]{6}), model: ([^,(]+?)(?: \((picked by hand|name(?:\+id)?)\))?, ANC')
# product_text in core/src/oppo/protocol.rs: colour variants fold into one id.
FOLD = {**{0x100100 + i: '060414' for i in range(3)}, **{0x100200 + i: '060814' for i in range(3)},
        **{0x108100 + i: '068414' for i in range(3)}, **{0x108200 + i: '068814' for i in range(3)}}

FEATURES = {'battery': 'battery', 'anc': 'ANC', 'wind': 'wind noise', 'game': 'low latency', 'hires': 'Hi-Res', 'spatial': '3D audio',
            'golden': 'hearing profile', 'eq': 'EQ', 'dual': 'dual', 'gestures': 'gestures', 'wear': 'wear detection', 'find': 'find',
            'bass': 'BassWave', 'alert': 'alert volume', 'tap': 'tap level', 'gameSound': 'game sound', 'gameEq': 'game EQ',
            'voiceBoost': 'voice boost', 'findPhone': 'find phone', 'lostReminder': 'lost reminder', 'headMotion': 'head gestures'}
# The automatic test of the apps (ModelTestAuto.kt): step keys behind a feature, and the steps the person does.
STEPS = {'wear': ['sw_04', 'wear_in', 'wear_out', 'case'], 'golden': ['golden', 'hearing_test'], 'findPhone': ['sw_26'],
         'voiceBoost': ['sw_09'], 'lostReminder': ['sw_16'], 'gameSound': ['sw_27', 'gameSoundType'], 'gameEq': ['sw_21'],
         'headMotion': ['headMotionType']}
PERSON = {'wear_in', 'wear_out', 'case', 'hearing_test', 'find'}
SWITCH = {0x04: 'wear detection', 0x06: 'low latency', 0x09: 'voice boost', 0x0B: 'hearing profile', 0x0C: 'personalised ANC',
          0x11: 'dual', 0x16: 'lost reminder', 0x17: 'power saving', 0x18: 'Hi-Res', 0x1A: 'wind noise', 0x1B: '3D audio',
          0x1C: 'smart volume', 0x1D: 'BassWave', 0x26: 'find phone', 0x27: 'game sound', 0x28: 'low latency (main)', 0x37: 'Swift Pair'}
WRITE = {0x0400: 'find', 0x0401: 'gestures', 0x0405: 'fit test', 0x0406: 'EQ', 0x0407: 'volume booster', 0x040B: 'device action',
         0x040D: 'hearing test', 0x040E: 'hearing test', 0x0411: 'hearing profile', 0x0412: 'personalised ANC', 0x0413: 'device switching',
         0x0415: 'hearing test', 0x0418: 'custom EQ', 0x041A: 'codec', 0x041B: 'BassWave', 0x041E: '3D audio source',
         0x0422: 'spatial type', 0x0423: 'game sound type', 0x0427: 'alert volume', 0x0429: 'preferred device'}


def load(path):
    with open(path, 'rb') as f:
        head = f.read(16)
    if head.startswith(b'SQLite format 3'):
        db = sqlite3.connect(f'file:{os.path.abspath(path)}?mode=ro', uri=True)
        db.row_factory = sqlite3.Row
        rows = [dict(r) for r in db.execute('SELECT id, app, model, description, log FROM reports')]
    else:
        data = json.load(open(path))
        rows = data[0]['results'] if data and 'results' in data[0] else data
    return sorted((r for r in rows if r.get('log')), key=lambda r: r['id'])


def frame(line):
    """(dir, cmd, seq, payload) of a packet line, or None. TotalLen is LEB128; a sliced message is skipped."""
    m = FRAME.search(line)
    if not m:
        return None
    b = bytes.fromhex(m[2].replace(' ', ''))
    if len(b) < 9 or b[0] != 0xAA:
        return None
    i = 1
    while i < len(b) and b[i] & 0x80:
        i += 1
    h = b[i + 1:]
    if len(h) < 7 or h[0] in (1, 2, 3):  # a slice; realme's JieLi models send 04 here in a whole message
        return None
    return m[1], h[2] | h[3] << 8, h[4], h[7:7 + (h[5] | h[6] << 8)]


def answers(cmd, p):
    """A batch reply 0x812F as its single replies, else the message itself."""
    if cmd != 0x812F or len(p) < 2 or p[0]:
        yield cmd, p
        return
    at = 2
    for _ in range(p[1]):
        if at + 4 > len(p):
            return
        c, n = p[at] | p[at + 1] << 8, p[at + 2] | p[at + 3] << 8
        at += 4
        if at + n > len(p):
            return
        yield c | 0x8000, p[at:at + n]
        at += n


def pid_of(cmd, p):
    if cmd == 0x8103 and len(p) >= 4 and p[0] == 0:
        v = int.from_bytes(p[1:4], 'little')
        return FOLD.get(v, f'{v:06X}')


def pairs(p):
    if p and len(p) >= 1 + 2 * p[0] and p[0]:
        return [(p[1 + 2 * i], p[2 + 2 * i]) for i in range(p[0])]


def fw_of(p):
    if len(p) > 2 and p[0] == 0:
        t = [x.strip(' \0') for x in p[2:].decode('utf-8', 'replace').split(',')]
        v = '.'.join(t[i + 2] for i in range(0, len(t) - 2, 3) if t[i + 1] == '2')
        if re.fullmatch(r'\d+(\.\d+)*', v):
            return 'v' + v  # so no version reads as an IP address


def segments(log):
    """One dict per connection: its Bluetooth name, product id, the model the app logged and its lines."""
    new = lambda bt=None: {'bt': bt, 'pid': None, 'mark': None, 'how': None, 'fw': None, 'lines': [], 'rx': 0}
    out = [new()]
    for n, line in enumerate(log.split('\n')):
        link = NEW_LINK.search(line)
        s = out[-1]
        if link:
            out.append(s := new(link[1] or link[2]))
        elif line.rstrip().endswith(' Disconnected') and s['rx']:
            out.append(s := new())
        if 'fake buds' in line:
            s['fake'] = True
        f = frame(line)
        if f and f[0] == 'RX':
            for cmd, p in answers(f[1], f[3]):
                pid = pid_of(cmd, p)
                if pid and s['pid'] and pid != s['pid']:
                    out.append(s := new())
                s['pid'] = pid or s['pid']
            s['rx'] += 1
        g = PICKED.search(line)
        if g:
            s['pid'], s['mark'], s['how'] = s['pid'] or g[1], g[2], g[3]
        s['lines'].append((n + 1, line, f))
    return [s for s in out if s['lines'] and not s.get('fake')]


def test_line(line):
    """The marks and automatic results of a MODEL TEST JSON line: keys and fixed words only."""
    try:
        t = json.loads(line.split('JSON ', 1)[1])
        word = lambda k, v: re.fullmatch(r'[A-Za-z0-9_]{1,40}', k) and v in ('works', 'broken', 'skip', 'skipped', 'setting')
        return {'marks': {k: v for k, v in (t.get('marks') or {}).items() if word(k, v)},
                'auto': {k: v['result'] for k, v in (t.get('auto') or {}).items()
                         if k != 'restore' and isinstance(v, dict) and word(k, v.get('result'))}}
    except (ValueError, AttributeError, TypeError):
        return None


# Apps before 5.2 wrote the marks only as lines of the report text ("Noise control: works"). Only the mark is kept.
TEXT = {'Battery': 'battery', 'Noise control': 'anc', 'Wind noise reduction': 'wind', 'Low latency': 'game', 'High-quality audio': 'hires',
        '3D audio': 'spatial', 'Hearing profile': 'golden', 'Equalizer': 'eq', 'Dual connection': 'dual', 'Gestures': 'gestures',
        'Wear detection': 'wear', 'Find my earbuds': 'find'}
MARK = {'works': 'works', 'does not work': 'broken', 'skipped': 'skip'}


def test_text(text):
    if not (text or '').startswith('Model test ('):
        return None
    marks = {TEXT[k]: MARK[v] for k, v in re.findall(r'^([^:\n]+): (works|does not work|skipped)\b', text, re.M) if k in TEXT}
    return {'marks': marks, 'auto': {}} if marks else None


def connection(s, cat, seqless, rid):
    """The facts of one connection, and the log lines that prove them (`ev`, never stored)."""
    ev = collections.defaultdict(list)
    note = lambda key, n, line: ev[key].append(f'#{rid}:{n} {line[:230]}')
    sets = collections.defaultdict(set)
    writes, pending, wear, since, low = collections.Counter(), {}, {}, {}, {}
    docked, test, rx = None, None, False
    for n, line, f in s['lines']:
        uuid = re.search(r'Connected via (?:UUID: 0000(079A|1107|1101)-|raw channel (\d+))', line)
        if uuid:
            sets['uuid'].add(uuid[1] or f'channel {uuid[2]}')
        if 'MODEL TEST JSON ' in line and (found := test_line(line)):
            test = found
            note('test', n, line)
        if not f:
            continue
        direction, cmd, seq, payload = f
        t = TIME.match(line)
        now = int(t[1]) * 3600 + int(t[2]) * 60 + float(t[3]) if t else None
        if direction == 'TX':
            if cmd >> 8 == 0x04:
                pending[cmd, seq] = (payload, n, line)
            continue
        rx = True
        for part, (entry, low_n, low_line) in low.items():  # still docked at this frame, below 100 % and no bit
            if now is not None and entry[0] is not None:
                stay = int((now - entry[0]) % 86400)
                if docked is None or stay > docked:
                    docked = stay
                    ev['docked'] = []
                    note('docked', entry[1], entry[2])
                    note('docked', low_n, low_line)
                    note('docked', n, line)
        if 0x8400 <= cmd < 0x8500:
            key = (cmd & 0x7FFF, seq)
            if key not in pending and s['pid'] in seqless:
                key = next((k for k in pending if k[0] == key[0]), key)
            if key in pending and payload:
                sent, tn, tline = pending.pop(key)
                writes[f'{key[0]:04X} {sent[:1].hex().upper() or "-"} {payload[0]}'] += 1
                if payload[0]:
                    note(f'refused {key[0]:04X} {sent[:1].hex()}', tn, tline)
                    note(f'refused {key[0]:04X} {sent[:1].hex()}', n, line)
            continue
        for c, p in answers(cmd, payload):
            sets['rx_cmds'].add(f'{c:04X}' + (f':{p[0]:02X}' if c == 0x0204 and p else ''))
            ok = p[1:] if len(p) > 1 and p[0] == 0 else None
            if c == 0x8105 and fw_of(p):
                sets['fw'].add(fw_of(p))
                if not ev[fw_of(p)]:
                    note(fw_of(p), n, line)
            elif c == 0x8100 and ok:
                sets['caps'].add(ok.hex().upper())
            elif c == 0x8200 and ok:
                sets['offered'].update(ok[1:1 + ok[0]])
            elif c == 0x810D and ok:
                sets['switches'].update(a for a, _ in pairs(ok) or [])
            elif c == 0x8114 and ok:
                sets['codec'].add(ok[0])
            kind = lst = None
            if c == 0x8106 and ok:
                kind, lst = 'reply', pairs(ok)
            elif c == 0x0204 and p and p[0] == 1:
                kind, lst = 'push', pairs(p[1:])
            elif c == 0x0204 and p and p[0] == 2:
                kind, lst = 'wear', pairs(p[1:])
            elif c == 0x8109:
                kind = 'wear'
                lst = next((v for v in (pairs(p), pairs(p[1:])) if v and all(x[0] in (1, 2, 3) for x in v)), None)
            if not lst:
                continue
            if kind == 'wear':
                for part, v in lst:
                    if part not in (1, 2, 3):
                        continue
                    v &= 7
                    if part < 3:
                        sets['states'].add(v)
                        note(f'state {v}', n, line)
                    if wear.get(part) != v:
                        since[part] = (now, n, line)
                        low.pop(part, None)
                    wear[part] = v
                continue
            for part, v in lst:
                if part in (1, 2, 3) and v & 0x80 and v & 0x7F <= 100:  # FF = not known
                    sets['flag'].add(('left', 'right', 'case')[part - 1])
                    low.pop(part, None)
                    note('charging ' + ('case' if part == 3 else 'buds'), n, line)
                elif part in (1, 2) and wear.get(part) == 4 and 0 < v < 100:
                    low.setdefault(part, (since[part], n, line))
            if kind == 'reply':
                levels = {a: v & 0x7F if v & 0x7F <= 100 else 0 for a, v in lst}
                for part in (1, 2):
                    if wear.get(part) == 0 and now is not None and since[part][0] is not None and (now - since[part][0]) % 86400 >= 1:
                        what = 'still reported' if levels.get(part) else 'left out'
                        sets['closed'].add(f"{what}/{wear.get(3 - part, '-')}")  # and the other bud's state
                        note(what, since[part][1], since[part][2])
                        note(what, n, line)
    bt, mark = cat.get((s['bt'] or '').lower()), cat.get((s['mark'] or '').lower())
    c = {'bt': bt, 'mark': mark, 'named': bool(mark) and (s['how'] or '').startswith('name'), 'pid': s['pid'], 'rx': rx,
         **{k: sorted(v) for k, v in sets.items() if v}}
    if docked is not None:
        c['docked_s'] = docked
    if writes:
        c['writes'] = dict(writes)
    if test:
        c['test'] = test
    return {k: v for k, v in c.items() if v not in (None, False)}, ev


def merge(a, b):
    """Two connections of one report with the same identity, as one."""
    for k, v in b.items():
        if k == 'writes':
            a[k] = dict(collections.Counter(a.get(k)) + collections.Counter(v))
        elif k == 'docked_s':
            a[k] = max(a.get(k, 0), v)
        elif isinstance(v, list):
            a[k] = sorted(set(a.get(k, [])) | set(v))
        else:
            a[k] = v  # `test`: the later line counts


def extract(report, models, evidence=None):
    """The facts of one report's log. A log with no frames gives {}."""
    cat = {m['name'].lower(): m['name'] for m in models}
    seqless = {m['id'].upper() for m in models if m.get('seqless')}
    log, out = report['log'], {}
    for s in segments(log):
        c, ev = connection(s, cat, seqless, report['id'])
        if not (c.get('rx') or c.get('bt') or c.get('pid')):
            continue
        key = tuple(c.get(k) for k in ('bt', 'mark', 'named', 'pid', 'rx'))
        if key in out:
            merge(out[key], c)
        else:
            out[key] = c
        if evidence is not None:
            for k, v in ev.items():
                evidence.setdefault((report['id'], key), collections.defaultdict(list))[k] += v
    if not any(c.get('rx') for c in out.values()):
        return {}
    # The text belongs to the last buds that answered in the log.
    text = None if any('test' in c for c in out.values()) else test_text(report.get('description'))
    if text:
        [c for c in out.values() if c.get('rx')][-1]['test'] = text
    h = HDR.search(log)
    name, pid = (h[1], h[2].upper()) if h else (None, None)
    if not h and (h := re.search(r'\| ([^|\n]+?) \(\?\) firmware', log.split('\n')[0])):
        name = h[1]
    v = re.search(r'QuickBuds (\d+)', report.get('app') or '')
    facts = {'connections': list(out.values()), 'app': int(v[1]) if v else 0,
             'header_name': cat.get((name or '').split('|')[-1].strip().lower()), 'header_pid': pid}
    return {k: v for k, v in facts.items() if v is not None}


def dump(reports):
    """One report per line, so a diff shows the reports that changed."""
    ids = sorted(reports, key=int)
    read = ',\n'.join(', '.join(ids[i:i + 20]) for i in range(0, len(ids), 20))
    body = ',\n'.join(f'"{i}": ' + json.dumps(reports[i], sort_keys=True, separators=(',', ':')) for i in ids if reports[i])
    return f'{{\n"read": [\n{read}\n],\n"reports": {{\n{body}\n}}\n}}\n'


def stored():
    if not os.path.exists(FACTS):
        return {}
    with open(FACTS) as f:
        data = json.load(f)
    return {str(i): data['reports'].get(str(i), {}) for i in data['read']}


def save(path, old, new):
    if new != old:
        with open(path, 'w') as f:
            f.write(new)


def attribute(reports, models):
    """Gives each connection a model name. Returns {name: [(report, connection)]} and the connections with no sure model."""
    by_id = {m['id'].upper(): m['name'] for m in models}
    logs = [(int(i), r, [dict(c) for c in r['connections']]) for i, r in sorted(reports.items(), key=lambda x: int(x[0])) if r]

    # Product ids that a Bluetooth name proves for a model. One id can serve several models.
    proven = set()
    for _, _, cons in logs:
        for c in cons:
            name = c.get('bt') or (c.get('mark') if c.get('named') else None)
            if c.get('pid') and name:
                proven.add((name, c['pid']))
    shared = {p for n, p in proven if p in by_id and by_id[p] != n}
    # An id the list lacks, with two names on one firmware: the names are hand picks.
    hand = collections.defaultdict(set)
    for _, r, cons in logs:
        for c in cons:
            if c.get('pid') and c['pid'] not in by_id and r.get('header_pid') == c['pid']:
                for fw in c.get('fw', []):
                    hand[c['pid'], fw].add(r.get('header_name'))

    def resolve(c, r, pid):
        if c.get('bt'):
            return c['bt']
        name = c.get('mark') or (r.get('header_name') if pid is None or r.get('header_pid') in (None, pid) else None)
        if name and c.get('named'):
            return name
        if pid in by_id:
            if (name, pid) in proven or (name == by_id[pid] and pid not in shared):
                return name
            # On a shared id even the list's own name is only the app's guess from the id.
            return None if pid in shared else by_id[pid]
        if any(len(hand.get((pid, fw), ())) > 1 for fw in c.get('fw', [])):
            return None
        return name

    out, dropped = collections.defaultdict(list), []
    for rid, r, cons in logs:
        known = []
        for c in cons:
            if c.get('pid') or c.get('bt'):
                c['name'] = resolve(c, r, c.get('pid'))
                known.append((c['name'], c.get('pid')))
        names = {n for n, _ in known}
        for c in cons:
            if 'name' not in c:
                if not known:
                    c['pid'] = r.get('header_pid')
                    c['name'] = resolve(c, r, c['pid'])
                    c['from_header'] = True
                elif len(names) == 1:
                    c['name'] = next(iter(names))
                    c['pid'] = next((p for _, p in known if p), None)
                else:
                    c['name'] = None
            elif not c.get('pid'):
                c['pid'] = next((p for n, p in known if n == c['name'] and p), None)
                if not c['pid'] and r.get('header_name') == c['name']:
                    c['pid'], c['from_header'] = r.get('header_pid'), True
            if c.get('rx'):
                if c['name']:
                    out[c['name']].append((rid, r, c))
                else:
                    dropped.append(rid)
    return out, dropped


def test_features(app, t):
    """(checked by a person, only confirmed by the buds, marked broken) from one MODEL TEST JSON line."""
    auto, marks = t['auto'], t['marks']
    # Before 7.0 the automatic test wrote its own `works` marks: with `auto`, a mark on an automatic step is not a person's.
    old_auto = bool(auto) and 0 < app < 7 and 'setting' not in marks.values()
    checked, buds, broken = [], [], []
    for key, label in FEATURES.items():
        steps = [k for k in auto if k.startswith('gesture_')] if key == 'gestures' else STEPS.get(key, [key])
        results = {k: auto[k] for k in steps if auto.get(k) in ('works', 'broken')}
        person = any(k in PERSON and res == 'works' for k, res in results.items())
        ok = bool(results) and 'broken' not in results.values()
        mark = marks.get(key)
        if mark == 'broken':
            broken.append(label)
            continue
        if mark == 'works':
            (checked if not old_auto or person or not results else buds).append(label)
        elif ok:
            (checked if person else buds).append(label)
        elif mark == 'setting':
            buds.append(label)
    return checked, buds, broken


def feature_name(cmd, first):
    if cmd == 0x0403 and first is not None:
        return SWITCH.get(first, f'switch {first:02X}')
    if cmd == 0x0404:
        return 'ANC mode' if first == 1 else 'ANC cycle'
    return WRITE.get(cmd, f'0x{cmd:04X}')


def cells(uses):
    """The cells of one model from its (report id, report, connection) list."""
    every = lambda key: {v for _, _, c in uses for v in c.get(key, [])}
    refused, answered, tests = collections.defaultdict(set), False, []
    for rid, r, c in uses:
        for key in c.get('writes', {}):
            cmd, first, status = key.split()
            answered = True
            if int(status):
                refused[feature_name(int(cmd, 16), None if first == '-' else int(first, 16))].add(int(status))
        if 'test' in c:
            tests.append(test_features(r.get('app', 0), c['test']))
    flags = {'case' if f == 'case' else 'buds' for f in every('flag')}
    docked = {rid for rid, _, c in uses if c.get('docked_s', 0) >= 5}
    closed, states, fws = {v.split('/')[0] for v in every('closed')}, collections.defaultdict(set), every('fw')
    for rid, _, c in uses:
        states[rid].update(c.get('states', []))
    seen = {c['pid'] for _, _, c in uses if c.get('pid') and not c.get('from_header')}
    pids = seen or {c['pid'] for _, _, c in uses if c.get('pid')}
    # Every test counts: a later one with skipped steps does not take back what an earlier one proved.
    any_of = lambda k: {x for t in tests for x in t[k]}
    checked, broken = any_of(0), any_of(2)
    buds = any_of(1) - checked
    names = lambda labels: ', '.join(x for x in FEATURES.values() if x in labels) or 'none'
    return {
        'pid': (', '.join(sorted(pids)) + ('' if seen else ' *')) if pids else '?',  # *: from the log header only
        'fw': '<br>'.join(sorted(fws, key=lambda v: [int(x) for x in v[1:].split('.')], reverse=True)[:3]) or '?',
        'reports': str(len({rid for rid, _, _ in uses})),
        'charging': 'both' if len(flags) == 2 else flags.pop() if flags else 'never' if len(docked) > 1 else '?',
        'closed': closed.pop() if len(closed) == 1 else '?',
        'ear': 'yes' if any(v & {2, 3, 7} and v & {1, 5} for v in states.values()) else '?',
        'checked': names(checked) if tests else '?',
        'buds': names(buds) if tests else '?',
        'broken': ', '.join(x + (' (mixed)' if x in checked | buds else '') for x in FEATURES.values() if x in broken) or 'none' if tests else '?',
        'refused': ', '.join(f'{k} {"/".join(map(str, sorted(v)))}' for k, v in sorted(refused.items()))
                   or ('none seen' if answered else '?'),
    }


def catalog():
    with open(os.path.join(ROOT, 'app/src/main/assets/models.json')) as f:
        return json.load(f)['whiteList']


def read(rows):
    reports = stored()
    before = len(reports)
    models = catalog()
    for r in rows:  # only rows with a log: a cleared log keeps its earlier facts
        reports[str(r['id'])] = extract(r, models)
    old = open(FACTS).read() if os.path.exists(FACTS) else ''
    save(FACTS, old, dump(reports))
    print(f'{len(rows)} logs, {len(reports) - before} new reports, {len(reports)} read in total')


def write(doc):
    used, dropped = attribute(stored(), catalog())
    names = sorted(used, key=lambda n: (n.split()[0].lower(), n.lower()))
    data = {n: cells(used[n]) for n in names}

    def table(cols):
        out = ['| ' + ' | '.join(h for h, _ in cols) + ' |', '|' + '---|' * len(cols)]
        out += ['| ' + ' | '.join(n if k is None else d[k] for _, k in cols) + ' |' for n, d in data.items()]
        return '\n'.join(out)
    markdown = '\n\n'.join([
        f'{len(data)} models.',
        table([('Model', None), ('Product id', 'pid'), ('Firmware seen', 'fw'), ('Charging bit', 'charging'),
               ('Bud in closed case', 'closed'), ('In-ear sensor', 'ear'), ('Reports', 'reports')]),
        table([('Model', None), ('Works: owner checked', 'checked'), ('Works: only the buds confirmed', 'buds'), ('Marked broken', 'broken'),
               ('Refused writes (status)', 'refused')]),
    ])
    with open(doc) as f:
        text = f.read()
    if START not in text or END not in text:
        sys.exit(f'{doc}: no {START} ... {END}')
    save(doc, text, text[:text.index(START)] + START + '\n\n' + markdown + '\n\n' + text[text.index(END):])
    print(f'{len(data)} models, {len(dropped)} connections with no sure model, in reports {sorted(set(dropped))}')


def explain(rows, model):
    models, evidence, reports = catalog(), {}, {}
    for r in rows:
        reports[str(r['id'])] = extract(r, models, evidence)
    uses = attribute(reports, models)[0][model]
    print(cells(uses), '\nreports', sorted({rid for rid, _, _ in uses}))
    lines = collections.defaultdict(list)
    for rid, _, c in uses:
        key = tuple(c.get(k, None) for k in ('bt', 'mark', 'named', 'pid', 'rx'))
        ev = evidence.get((rid, key)) or next((v for (i, k), v in evidence.items() if i == rid and k[4] and len(reports[str(i)]['connections']) == 1), {})
        for k, v in ev.items():
            lines[k] += v
    for k, v in lines.items():
        print(f'-- {k} ({len(v)})', *(v[-3:] if k == 'docked' else v[-2:] if k == 'test' else v[:2]), sep='\n   ')


def main():
    match sys.argv[1:]:
        case ['read', db]:
            read(load(db))
        case ['write', *doc] if len(doc) < 2:
            write(doc[0] if doc else os.path.join(ROOT, 'docs/OPPO-PROTOCOL.md'))
        case ['explain', db, model]:
            explain(load(db), model)
        case _:
            sys.exit(__doc__)


if __name__ == '__main__':
    main()
