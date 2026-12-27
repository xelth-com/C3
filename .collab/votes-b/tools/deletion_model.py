"""The page .collab/votes-b/deletion.md as a model: its table (section 3), its steps under the locks (section 5) and an
exhaustive search of its properties A-I (section 6), with the planted spoils. Written from the page, not from the code.

    python -X utf8 deletion_model.py            the search, then every spoil (about a minute)
    python -X utf8 deletion_model.py --vectors  writes the table's vectors (crates/c3/tests/deletion_table.json)

R: None | 'unread' | (phase, X, r, duty)   X: 'X' | 'Y' | ''   r: a reference | None
S: None | 'unread' | 'blank' | 'X' | 'Y'
P: None | 'unread' | 'damaged' | a reference
A reference is (instance, number). `since` is left out: the search shows the properties without it.
"""
import itertools
import json
import sys
from collections import deque, namedtuple
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
from pathlib import Path

View = namedtuple('View', 'R S P')
Req = namedtuple('Req', 'cmd typed local')
Plan = namedtuple('Plan', 'kind X r duty why')   # r: of a remote plan the references, in order


def plan_of(kind, X=None, r=None, duty=None, why=None):
    return Plan(kind, X, r, duty, why)


# ------------------------------------------------------------------ sections 2 and 3: the table
def references(v, q):
    """(the references in the order they are tried | 'untold', the instance)."""
    rec = v.R if isinstance(v.R, tuple) else None
    inst = rec[1] if rec else (v.S if v.S in ('X', 'Y') else '')
    own = rec[2] if rec and rec[0] == 'pending' else None
    reads_P = q.cmd == 'forget-me' or (rec is not None and rec[0] == 'pending')
    if reads_P and v.P == 'unread' and q.typed is None:
        return 'untold', inst
    out = [own, q.typed, v.P if reads_P and isinstance(v.P, tuple) else None]
    if 'typed-first' in SPOIL:
        out = [q.typed, out[2], own]
    out = tuple(dict.fromkeys(r for r in out if r is not None and (inst or r == q.typed)))
    if not out and reads_P and v.P == 'damaged' and not q.local:
        return 'untold', inst
    return out, inst


@lru_cache(None)
def plan(v, q):   # the cache is cleared for every spoil
    if v.R == 'unread':
        return plan_of('refused', why='R')
    if v.S == 'unread':
        return plan_of('refused', why='S')
    rec = v.R if isinstance(v.R, tuple) else None
    if rec and v.S in ('X', 'Y') and v.S != rec[1]:
        return plan_of('refused', why='two')
    if rec and (rec[0] == 'confirmed' or (rec[0] == 'cleaning' and rec[2] is not None)):
        return plan_of('finish', rec[1])
    refs, inst = references(v, q)
    if refs == 'untold':
        return plan_of('refused', why='P')
    cleaning = rec is not None and rec[0] == 'cleaning'
    if refs:
        if not inst:
            return plan_of('refused', why='none')
        local = q.local or q.cmd == 'forget-me'
        # why 'way-out': --local and no typed reference (section 5)
        return plan_of('remote', inst, refs, cleaning or (rec is not None and rec[3]) or local, 'way-out' if q.local and q.typed is None else None)
    if cleaning:
        return plan_of('finish', rec[1])
    if q.local:
        return plan_of('local', inst, duty=rec is not None)
    return plan_of('nothing')


# ------------------------------------------------------------------ the world and section 5
# Q: the instances whose queued data lies there; intake: (instances with events, references it holds)
# owe: the instance whose local files an approval gave up with its remote deletion (kept by the search, not by C3)
World = namedtuple('World', 'R S P Q ev refs made owe')
SPOIL = set()


def crash_points(w0, steps):
    """Every state a crash can leave, then the end."""
    out = [w0]
    for w in steps:
        out.append(w)
    return out


class Check(Exception):
    pass


def need(ok, what, *ctx):
    if not ok:
        raise Check(what + ' ' + ' '.join(map(str, ctx)))


def v_ref(R):
    return R[2] if isinstance(R, tuple) else None


def refs_of(P):
    return P if isinstance(P, tuple) else None


def drop_record(w):
    X = w.owe
    need(X is None or (X not in w.Q and w.S != X and (refs_of(w.P) is None or refs_of(w.P)[0] != X)), 'E: an approved duty was lost', w)
    return w._replace(R=None, owe=None)


def cleanup(w, X, own, u):
    """Yields (world, exit or None): the states after each write or removal."""
    S = 'unread' if u == 'S' else w.S
    if 'no-step-1' not in SPOIL and (S == 'unread' or (S in ('X', 'Y') and S != X)):
        yield w, 1
        return
    listed = u != 'Q' or 'unlisted-is-empty' in SPOIL
    if not listed:
        yield w, 1
        return
    if own:
        w = w._replace(R=('cleaning', X, w.R[2] if isinstance(w.R, tuple) else None, True))
        yield w, None
    if u != 'Q':
        for o in w.Q:
            need(o == X or not X, 'B: queued data of another instance removed', o, X)
        w = w._replace(Q=frozenset())
        yield w, None
    if w.P is not None:
        r = refs_of(w.P)
        need(r is None or r[0] == X, 'B: a reference of another instance removed', r, X)
        w = w._replace(P=None)
        yield w, None
    if 'salt-after' in SPOIL and w.S in ('X', 'Y') and w.S != X:
        yield w, 0
        return
    if w.S is not None:
        need(w.S in ('blank', X), 'B: the salt of another instance removed', w.S, X)
        w = w._replace(S=None)
        yield w, None
    if own:
        w = drop_record(w)
    yield w, 0


def locked(w, view, q, u, answer):
    """Section 5 for an approved (view, request); yields (world, exit or None). u: the slot that cannot be read in this
    hold; answer: 'yes' (the intake answers
    by what it holds) | 'no' (it does nothing and says no more than that) | 'lost' (done, its answer lost)."""
    now = View('unread' if u == 'R' else w.R, 'unread' if u == 'S' else w.S, 'unread' if u == 'P' else w.P)
    same = now == view
    if 'no-P-in-view' in SPOIL:
        same = now[:2] == view[:2]
    p = plan(view, q)
    if p.kind == 'nothing' and q.cmd == 'forget-me':
        yield w, 0
        return
    if not same or p.kind in ('refused', 'nothing'):
        yield w, 1
        return
    if p.kind == 'finish':
        yield from cleanup(w, p.X, True, u)
        return
    if p.kind == 'local':
        if q.cmd == 'forget-me':
            need(refs_of(w.P) is None or not p.X, 'D: local files go while a reference is there', w)
        if p.duty:
            yield from cleanup(w, p.X, False, u)
        else:
            w = w._replace(R=('cleaning', p.X, None, True))
            yield w, None
            yield from cleanup(w, p.X, True, u)
        return
    duty = p.duty and 'duty-not-kept' not in SPOIL
    for i, r in enumerate(p.r):
        before = w
        w = w._replace(R=('pending', p.X, r, duty), owe=p.X if p.duty else w.owe)
        if 'delete-first' not in SPOIL:
            yield w, None
        holds = r in w.refs and r[0] == p.X
        gone = w._replace(ev=w.ev - {p.X}, refs=frozenset(x for x in w.refs if x[0] != p.X)) if holds else w
        if 'delete-first' in SPOIL:
            yield before._replace(ev=gone.ev, refs=gone.refs), None
            yield gone, None
        if answer == 'no' and 'refused-is-yes' in SPOIL:
            break
        if answer == 'no' and 'way-out-any' not in SPOIL:
            yield w, 3
            return
        if answer != 'no' and holds:
            w = gone
            yield w, None
            if answer == 'lost':
                yield w, 3
                return
            break
        if answer == 'lost':   # the 404 did not arrive
            yield w, 3
            return
        if 'one-404-is-all' in SPOIL:
            i = len(p.r) - 1
        if i < len(p.r) - 1:
            continue
        # every reference has its 404
        if p.why == 'way-out' and 'no-way-out' not in SPOIL:
            w = w._replace(R=('cleaning', p.X, None, True))
            yield w, None
            for x, code in cleanup(w, p.X, True, u):
                yield x, (3 if code == 0 else code)
            return
        yield w, 3
        return
    if not p.duty:
        yield drop_record(w), 0
        return
    w = w._replace(R=('confirmed', p.X, p.r, True))
    yield w, None
    # a slot may become unreadable during the request
    yield from cleanup(w, p.X, True, u)


# ------------------------------------------------------------------ the search
REQS = [Req(c, t, l) for c in ('forget-me', 'forget') for t in (None, ('X', 1), ('X', 2), ('Y', 1)) for l in (False, True)]
UNREAD = (None, 'R', 'S', 'P', 'Q')


def owed(w0, seq):
    """E: from the first state that is owed, the record stays until Q, P and S of X are gone."""
    X = None
    for w, _ in seq:
        if X is None and isinstance(w.R, tuple) and (w.R[0] in ('confirmed', 'cleaning')):
            X = w.R[1]
        if X and w.R is None:
            need(X not in w.Q and w.S != X and (refs_of(w.P) is None or refs_of(w.P)[0] != X), 'E: a duty was lost', w)
            X = None


def view_of(w, u=None):
    return View('unread' if u == 'R' else w.R, 'unread' if u == 'S' else w.S, 'unread' if u == 'P' else w.P)


def others(w):
    """The producer, the complaint, the flush."""
    if w.R is None:
        if w.S in ('X', 'Y'):
            yield w._replace(Q=w.Q | {w.S})
            n = 1 + max([r[1] for r in w.refs if r[0] == w.S] + [refs_of(w.P)[1] if refs_of(w.P) else 0])
            if n <= 2:
                yield w._replace(P=(w.S, n), refs=w.refs | {(w.S, n)})
                # the store of the reference cut by a crash: an earlier line still serves
                yield w._replace(P=w.P if refs_of(w.P) else 'damaged', refs=w.refs | {(w.S, n)})
                yield w._replace(refs=w.refs | {(w.S, n)})   # or not made at all: the file could not be written
        elif w.made < 2:
            s = 'XY'[w.made]
            yield w._replace(S=s, Q=w.Q | {s}, made=w.made + 1)
        if 'late-complaint' in SPOIL and w.S == 'Y':   # its payload was shown while the salt named X
            yield w._replace(P=('X', 1), refs=w.refs | {('X', 1)})
        if w.Q:
            yield w._replace(Q=frozenset(), ev=w.ev | w.Q)
        return
    if w.R[0] in ('confirmed', 'cleaning'):
        for u in UNREAD:
            if u != 'R':
                yield from (x for x, _ in cleanup(w, w.R[1], True, u))


def run(w, view, q, u, a):
    seq = list(locked(w, view, q, u, a))
    p = plan(view, q)
    end, code = seq[-1]
    changed = (end.R, end.S, end.P, end.Q) != (w.R, w.S, w.P, w.Q)
    need(code is not None, 'no exit', p)
    if p.kind == 'nothing':
        need(not changed, 'A: nothing planned and changed', p)
        return seq
    if p.kind == 'refused' or seq[0][1] == 1:
        need(not changed and code != 0, 'A: refused and changed', p)
        return seq
    if p.kind == 'remote':
        live = [r for r in p.r if r in w.refs and r[0] == p.X]
        confirmed = bool(live) and a == 'yes'
        way_out = not live and a == 'yes' and p.why == 'way-out'
        knew = {r for r in (v_ref(w.R), refs_of(w.P)) if r in w.refs and r[0] == p.X}
        for x, _ in seq:
            need(not knew or not (knew & x.refs) or v_ref(x.R) in x.refs or refs_of(x.P) in x.refs, 'I: the last reference the intake holds was dropped', x, q)
        need(confirmed or way_out or (end.S, end.P, end.Q) == (w.S, w.P, w.Q), 'D: local files went without a confirmation', p, a)
        need(code != 0 or confirmed, 'G: exit 0 without a confirmation', p, a)
    owed(w, seq)
    for (b, _), (x, _) in zip([(w, None)] + seq, seq):
        need((x.ev, x.refs) == (b.ev, b.refs) or isinstance(x.R, tuple), 'E: a DELETE went out without its record', x)
    if w.R is not None and w.R != 'unread' and w.R[0] == 'pending' and w.R[3] and end.R is None:
        need(w.R[1] not in end.Q and end.S != w.R[1], 'E: the duty of the record was lost', w, q)
    if code == 0:
        need(end.R is None or p.kind == 'local', 'G: exit 0 with a record', end)
        if p.kind == 'finish' or (p.kind == 'remote' and p.duty) or p.kind == 'local':
            need(p.X not in end.Q and end.S != p.X, 'G: exit 0 and files left', end)
    return seq


def search():
    """Every state the actors reach. A command held between its two parts needs no state of its own: under the locks it acts on
    (the world, the approved view, the request) alone, so one whose view still stands is the command that reads and acts at
    once, and one whose view does not is tried here with each single slot of the view replaced - a superset of what a held
    command can carry."""
    start = World(None, None, None, frozenset(), frozenset(), frozenset(), 0, None)
    # and what these actors never make: a record of X beside the salt of Y (a hand, a copied folder) - row 3, step 1
    two = [World((ph, 'X', r, True), 'Y', ('Y', 1), frozenset('Y'), frozenset('XY'), frozenset({('X', 1), ('Y', 1)}), 2, 'X')
           for ph in ('pending', 'confirmed', 'cleaning') for r in (None, ('X', 1))]
    seen = {start, *two}
    todo = deque(seen)
    runs = 0
    views = set()
    while todo:
        w = todo.popleft()
        new = list(others(w))
        v0 = view_of(w)
        views.add(v0)
        need(not refs_of(w.P) or w.S == w.P[0] or isinstance(w.R, tuple), 'F: a stored reference of another instance', w)
        for q in REQS:
            for u in UNREAD:
                for v in {v0, view_of(w, u)}:
                    for a in ('yes', 'no', 'lost') if plan(v, q).kind == 'remote' else ('yes',):
                        runs += 1
                        new += [x for x, _ in run(w, v, q, u, a)]
            for v in [v0._replace(P=x) for x in (None, ('X', 1), ('X', 2), ('Y', 1))] + [v0._replace(S=x) for x in (None, 'X', 'Y')] + [v0._replace(R=None)]:
                if v != v0 and plan(v, q).kind not in ('refused', 'nothing'):
                    runs += 1
                    new += [x for x, _ in run(w, v, q, None, 'yes')]
        # H: one command ends it
        if w.R is not None and not (w.S in ('X', 'Y') and w.S != w.R[1]):
            tries = [Req('forget-me', None, False), Req('forget-me', None, True)]
            ends = [list(locked(w, v0, q, None, 'yes'))[-1][0].R is None for q in tries]
            need(any(ends), 'H: a dead end', w)
        for x in new:
            if x not in seen:
                seen.add(x)
                todo.append(x)
    return len(seen), runs, len(views)


def vectors(path):
    r1, r2 = ('X', 1), ('X', 2)
    Rs = [None, 'unread'] + [(ph, X, r, d) for ph in ('pending', 'confirmed', 'cleaning') for X in ('X', '') for r in (None, r1) for d in (False, True)]
    Ss = [None, 'unread', 'blank', 'X', 'Y']
    Ps = [None, 'unread', 'damaged', r2]
    rows = []

    def ref(r):
        return r if r is None or isinstance(r, str) else f'T-{r[0]}{r[1]}'
    grid = [(v, t) for v in itertools.product(Rs, Ss, Ps) for t in (None, ('X', 3))]
    grid += [((R, 'X', P), t) for R in Rs for P in (r1, r2) for t in (r1, r2)]   # one reference known twice
    for (R, S, P), t in grid:
        for c, l in itertools.product(('forget-me', 'forget'), (False, True)):
            p = plan(View(R, S, P), Req(c, t, l))
            rec = R if not isinstance(R, tuple) else [R[0], R[1], ref(R[2]), R[3]]
            rows.append([rec, S, ref(P), c, ref(t), l, [p.kind, p.X, [ref(x) for x in p.r] if p.r else None, p.duty, p.why]])
    head = 'The table of .collab/votes-b/deletion.md, sections 2 and 3, made by .collab/votes-b/tools/deletion_model.py (not by the code): [record [phase, instance, reference, duty], salt, references, command, typed, --local, [plan, instance, references, duty, why]]'
    body = ',\n'.join(json.dumps(r, ensure_ascii=False, separators=(',', ':')) for r in rows)
    path.write_bytes(('{"about": ' + json.dumps(head) + ',\n"rows": [\n' + body + '\n]}\n').encode())
    return len(rows)


def one(spoil):
    """The search as the page says it, or with one planted fault."""
    SPOIL.clear()
    plan.cache_clear()
    if spoil:
        SPOIL.update({spoil, 'no-step-1'} if spoil == 'salt-after' else {spoil})
    try:
        states, runs, views = search()
    except Check as e:
        return (spoil is not None, f'spoil {spoil}: found - {str(e)[:150]}' if spoil else f'NOT HELD - {e}')
    return (spoil is None, f'spoil {spoil}: NOT FOUND' if spoil else f'search: {states} states with {views} views, {runs} commands, A-I hold')


SPOILS = ['salt-after', 'no-P-in-view', 'duty-not-kept', 'unlisted-is-empty', 'delete-first', 'no-step-1', 'no-way-out', 'way-out-any', 'refused-is-yes', 'late-complaint', 'typed-first', 'one-404-is-all']

if __name__ == '__main__':
    if '--vectors' in sys.argv:
        out = Path(__file__).resolve().parents[3] / 'crates/c3/tests/deletion_table.json'
        print(vectors(out), 'rows ->', out.name)
        sys.exit(0)
    with ProcessPoolExecutor(4) as pool:
        out = list(pool.map(one, [None] + SPOILS))
    print('\n'.join(line for _, line in out))
    sys.exit(0 if all(ok for ok, _ in out) else 1)
