#!/usr/bin/env python3
"""The test vectors of the arena votes, variant B (`.collab/arena/votes-b.md`, frozen 2026-12-19).

Written from the TEXT, not from any implementation of it. Bytes (keys, HMAC values, signatures,
canonical texts, bodies, digests) are computed here. Every semantic result - accepted or which
check refuses, confirmed or not, a delay, a merged state, a hub answer and state, a stage-1 result,
a sent outcome - is written by hand as a literal below. The section "self-checks" at the end
re-derives those results a second way in Python and only ASSERTS that the literals agree; nothing it
computes is written out.

    python -X utf8 .collab/votes-b/tools/vectors.py

rewrites (deterministic: no clock, no randomness, no network):
    .collab/arena/votes-b-vectors.json     the vectors section 8 names (bytes unchanged)
    crates/c3-votes/vectors/base.json      the same bytes
    crates/c3-votes/vectors/requests.json
    crates/c3-votes/vectors/answers.json
    crates/c3-votes/vectors/merge.json
    crates/c3-votes/vectors/hub.json
    crates/c3-votes/vectors/ledger.json
    crates/c3-votes/vectors/README.md
"""

import calendar
import copy
import hashlib
import hmac
import itertools
import json
import re
import struct
from pathlib import Path

from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey

ROOT = Path(__file__).resolve().parents[3]
OUT = ROOT / 'crates' / 'c3-votes' / 'vectors'
BASE_PATH = ROOT / '.collab' / 'arena' / 'votes-b-vectors.json'

PREFIX = b'c3-arena-v2\n'
ED_L = 2 ** 252 + 27742317777372353535851937790883648493
ACCEPTED_RULES = [1, 2]

# (E11) White space is Unicode White_Space - what Rust's str::trim removes. NOT Python's
# str.strip(), which also removes U+001C..U+001F.
WHITE_SPACE = frozenset(map(chr, [0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x20, 0x85, 0xA0, 0x1680,
                                  *range(0x2000, 0x200B), 0x2028, 0x2029, 0x202F, 0x205F, 0x3000]))


def trim(x):
    i, j = 0, len(x)
    while i < j and x[i] in WHITE_SPACE:
        i += 1
    while j > i and x[j - 1] in WHITE_SPACE:
        j -= 1
    return x[i:j]


def F(x):
    b = x.encode('utf-8')
    return struct.pack('>Q', len(b)) + b


def B(c):
    return F('1' if c else '0')


def s(v):
    """A member as section 8 takes it: missing or null -> empty; a string trimmed; a number in decimal."""
    if v is None:
        return ''
    if isinstance(v, bool):
        raise ValueError('no boolean member is read as a string')
    if isinstance(v, int):
        return str(v)
    return trim(v)


def sha(b):
    if isinstance(b, str):
        b = b.encode('utf-8')
    return hashlib.sha256(b).hexdigest()


class Key:
    def __init__(self, seed):
        self.seed = seed
        self.sk = Ed25519PrivateKey.from_private_bytes(seed)
        self.pub = self.sk.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw)
        self.voter = hashlib.sha256(b'c3-arena-voter-v1\n' + self.pub).hexdigest()[:32]
        self.mac = hashlib.sha256(b'c3-arena-mac-v1\n' + seed).digest()

    def H(self, msg):
        return hmac.new(self.mac, msg, hashlib.sha256).hexdigest()

    def mark(self, consult_id):
        return self.H(b'mark\n' + s(consult_id).encode('utf-8'))[:32]

    def case_id(self, digest):
        return self.H(b'case\n' + digest.encode('ascii'))[:32]

    def token(self, digest, text):
        return self.H(b'token\n' + digest.encode('ascii') + b'\n' + text)[:16]

    def sign(self, P):
        if isinstance(P, str):
            P = P.encode('utf-8')
        return self.sk.sign(PREFIX + P).hex()

    def about(self):
        return {'seed': self.seed.hex(), 'public_key': self.pub.hex(), 'voter': self.voter, 'mac': self.mac.hex()}


KEY_A = Key(bytes(range(0, 32)))     # the test seed 000102...1f of section 8
KEY_B = Key(bytes(range(32, 64)))    # a second test key
KEY_C = Key(bytes(range(64, 96)))    # a third one (hub.json)


def case_digest(task, purpose, brief, tree, base_commit, diff):
    h = hashlib.sha256()
    h.update(b'c3-arena-case-v1\n')
    for f in (task, purpose, brief, tree, base_commit, diff):
        h.update(F(f))
    return h.hexdigest()


# ===================================================================================== base.json
# The generator of `.collab/arena/votes-b-vectors.json` (vectors7.py), kept so that the file is
# rewritten byte for byte. Its only change: `s()` trims (E11) White_Space instead of str.strip().

def make_base():
    A = KEY_A
    seed, pub, voter, mac = A.seed, A.pub, A.voter, A.mac
    mark = A.mark

    task = 'demo-task'
    case = dict(purpose='diff-review', brief_sha256='b' * 64, tree_sha256='c' * 64, base_commit='d' * 40)
    digest = case_digest(task, case['purpose'], case['brief_sha256'], case['tree_sha256'], case['base_commit'], '')
    case_id = A.case_id(digest)

    def token(text):
        return A.token(digest, text)

    cid1 = '11111111-2222-4333-8444-555555555555'
    cid2 = '66666666-7777-4888-9999-aaaaaaaaaaaa'
    cid3 = 'bbbbbbbb-cccc-4ddd-8eee-ffffffffffff'
    coord = {'provider': 'anthropic', 'model': 'claude-fable-5-2', 'engine': None, 'host': 'claude-code',
             'host_by': 'markers', 'source': 'explicit', 'in_roster': False, 'unresolved': None}
    common = dict(purpose=case['purpose'], brief_sha256=case['brief_sha256'], tree_sha256=case['tree_sha256'],
                  base_commit=case['base_commit'], structured=True, brief_changed_during_review=False,
                  tree_changed_during_review=False, telemetry='on')
    entries = [
        ('an ordinary entry, marked by this key',
         dict(consult_id=cid1, n=1, reviewer={'provider': 'openai', 'model': 'gpt-6.3-astra'}, verdict='HOLD',
              finding_ids=['F02-1', 'F02-2', 'F02-3'], coordinator=coord, finished_at='2026-12-19T10:00:00+01:00',
              arena=mark(cid1), **common)),
        ('engine_run.model_resolved wins over reviewer.model; no coordinator, no findings, no mark',
         dict(consult_id=cid2, n=2, reviewer={'provider': 'zai', 'model': 'GLM-5.4'},
              engine_run={'model_resolved': 'glm-5.4-20261201'}, verdict='ACCEPT',
              finished_at='2026-12-19T10:02:00+01:00', **common)),
        ("only the entry's own model; the mark of another key, so not marked for this one",
         dict(consult_id=cid3, n=3, reviewer={'provider': 'meta'}, model=' muse-spark-1.3-contributor ',
              verdict='ACCEPT', finding_ids=[], coordinator=coord, finished_at='2026-12-19T10:04:00+01:00',
              arena='0123456789abcdef0123456789abcdef', **common)),
    ]

    out_entries = []
    tokens = []
    for what, e in entries:
        model, marked, text = reply_text(A, e)
        t = token(text)
        tokens.append(t)
        out_entries.append({'what': what, 'entry': e, 'model': model, 'marked': marked, 'text_hex': text.hex(), 'token': t})

    findings = [
        {'id': 'F02-1', 'severity': 'major', 'status': 'proposed', 'claim': 'an example', 'history': [
            {'when': '2026-12-19T10:00:00+01:00', 'status': 'proposed', 'by': 'codex-consult', 'note': '',
             'evidence': '', 'by_model': ''},
            {'when': '2026-12-19T10:05:00+01:00', 'status': 'proposed', 'by': 'coordinator', 'note': 'checked',
             'evidence': 'ran the test', 'by_model': 'claude-fable-5-2', 'severity': 'major'},
            {'when': '2026-12-19T10:05:00+01:00', 'status': 'proposed', 'by': 'coordinator', 'note': 'checked again',
             'evidence': 'ran the test', 'by_model': 'claude-fable-5-2', 'severity': 'major'},
        ]},
        {'id': 'F02-2', 'severity': 'minor', 'status': 'proposed', 'claim': 'the same thing', 'same_as': 'F02-1',
         'history': [
             {'when': '2026-12-19T10:06:00+01:00', 'status': 'proposed', 'by': 'coordinator', 'note': '',
              'evidence': '   ', 'by_model': 'claude-fable-5-2', 'same_as': 'F02-1'},
         ]},
        {'id': 'F02-3', 'severity': 'minor', 'status': 'proposed', 'claim': 'claimed minor, judged major',
         'judged': {'severity': 'major', 'evidence': 'ran the test', 'when': '2026-12-19T10:07:00+01:00',
                    'by_model': 'claude-fable-5-2'},
         'history': [
             {'when': '2026-12-19T10:01:00+01:00', 'status': 'proposed', 'by': 'codex-consult', 'note': '',
              'evidence': '', 'by_model': ''},
             {'when': '2026-12-19T10:07:00+01:00', 'status': 'proposed', 'by': 'coordinator', 'note': 'worse than claimed',
              'evidence': 'ran the test', 'by_model': 'claude-fable-5-2', 'severity': 'major'},
         ]},
    ]
    out_findings = []
    for f in findings:
        text = finding_text(f)
        t = token(text)
        tokens.append(t)
        evs = []
        for k, etext in event_texts(f):
            et = token(etext)
            tokens.append(et)
            evs.append({'k': k, 'text_hex': etext.hex(), 'token': et})
        out_findings.append({'record': f, 'text_hex': text.hex(), 'token': t, 'events': evs})
    assert len(set(tokens)) == len(tokens)

    def request(P):
        assert '\\' not in P and all(32 <= ord(ch) < 127 for ch in P)
        sig = A.sign(P)
        body = c3_body(A, P)
        assert json.loads(body) == {'key': pub.hex(), 'payload': P, 'sig': sig}
        return {'payload': P, 'name': sha(P), 'signed_bytes_hex': (PREFIX + P.encode()).hex(), 'sig': sig,
                'request_body': body, 'request_body_bytes': len(body.encode())}

    seen_txt = ','.join('"' + t + '"' for t in sorted(tokens))
    head = '{"v":2,"kind":"case","case":"' + case_id + '","rules":1,'
    P_empty = head + '"seen":[' + seen_txt + '],"units":0,"players":[]}'
    P_players = (head + '"seen":[' + seen_txt + '],"units":2,"players":['
                 + '{"m":"glm-5-4","proven":[],"lost":[2],"lower":[]},'
                 + '{"m":"gpt-6-3-astra","proven":[1],"lost":[],"lower":[]}]}')
    P_over = head + '"over":true}'
    P_forget = '{"v":2,"kind":"forget"}'
    P_link = '{"v":2,"kind":"link","nonce":"00112233445566778899aabbccddeeff"}'

    r_empty = request(P_empty)
    r_empty['why'] = 'the case of the three entries above is not whole under this key (two replies without its mark): the sent outcome is the empty one'
    r_empty['answer_confirmed'] = '{"ok":true,"ack":"' + r_empty['name'] + '","state":"empty"}'
    r_empty['answers_not_confirmed'] = [
        '{"ok":false,"ack":"' + r_empty['name'] + '","state":"empty"}',
        '{"ok":true,"ack":"' + r_empty['name'] + '"}',
        '{"ok":true,"ack":"' + r_empty['name'] + '","state":"maybe"}',
    ]
    r_players = request(P_players)
    r_players['why'] = 'a form example only: the outcome is invented, it does not follow from the entries above'
    r_over = request(P_over)
    r_forget = request(P_forget)
    r_forget['answer_confirmed'] = '{"ok":true,"ack":"' + r_forget['name'] + '","deleted":0}'
    r_forget['answers_not_confirmed'] = [
        '{"ok":false,"ack":"' + r_forget['name'] + '","deleted":0}',
        '{"ok":true,"ack":"' + r_forget['name'] + '"}',
        '{"ok":true,"ack":"' + r_empty['name'] + '","deleted":0}',
        '{"ok":true,"ack":"' + r_forget['name'] + '","deleted":-1}',
    ]
    r_link = request(P_link)
    r_link['answer_confirmed'] = ('{"ok":true,"ack":"' + r_link['name']
                                  + '","code":"ABCD-2345","url":"https://xelth.com/C3/ARENA/confirm","expires_in":600}')
    r_link['answers_not_confirmed'] = [
        '{"ok":true,"ack":"' + r_link['name'] + '","code":"ABCD-2I45","url":"https://xelth.com/C3/ARENA/confirm","expires_in":600}',
        '{"ok":true,"ack":"' + r_link['name'] + '","code":"ABCD-2345","url":"https://xelth.com/C3/ARENA/confirm","expires_in":0}',
        '{"ok":true,"ack":"' + r_link['name'] + '","code":"ABCD-2345","expires_in":600}',
    ]

    return {
        'note': 'a test key, used nowhere else; every value follows from votes-b.md, sections 1, 7 and 8',
        'seed': seed.hex(), 'public_key': pub.hex(), 'voter': voter, 'mac': mac.hex(),
        'mark': {'consult_id': cid1, 'value': mark(cid1)},
        'task': task,
        'case': dict(case, diff_sha256='', digest=digest, id=case_id),
        'entries': out_entries,
        'findings': out_findings,
        'messages': {'case_empty': r_empty, 'case_with_players': r_players, 'case_over': r_over,
                     'forget': r_forget, 'link': r_link},
    }


# ================================================================== section 8: canonical texts

def reply_model(e):
    rev = e.get('reviewer') or {}
    return s((e.get('engine_run') or {}).get('model_resolved')) or s(rev.get('model')) or s(e.get('model'))


def reply_text(key, e):
    rev = e.get('reviewer') or {}
    model = reply_model(e)
    c = e.get('coordinator') or {}
    ids = '\n'.join(x for x in (s(i) for i in e.get('finding_ids') or []) if x)
    # ruling R6: compared after section 8's trimming, byte for byte, no case folding
    marked = s(e.get('arena')) == key.mark(e['consult_id'])
    text = (F('reply') + F(s(e.get('consult_id'))) + F(s(e.get('n'))) + F(s(rev.get('provider'))) + F(model)
            + F(s(c.get('provider'))) + F(s(c.get('model'))) + F(s(c.get('engine'))) + F(s(c.get('host')))
            + F(s(c.get('source'))) + F(ids) + B(marked))
    return model, marked, text


def finding_text(f):
    return F('finding') + F(s(f['id'])) + F(s(f.get('severity')))


def event_prefix(fid, e):
    return (F('event') + F(s(fid)) + F(s(e.get('when'))) + F(s(e.get('status'))) + F(s(e.get('by')))
            + B(e.get('by_model') is not None) + F(s(e.get('by_model')))
            + B(e.get('severity') is not None) + F(s(e.get('severity')))
            + B(e.get('same_as') is not None) + F(s(e.get('same_as')))
            + B(bool(s(e.get('evidence')))))


def event_texts(f):
    seen = {}
    out = []
    for e in f['history']:
        pre = event_prefix(f['id'], e)
        k = seen.get(pre, 0)
        seen[pre] = k + 1
        out.append((k, pre + F(str(k))))
    return out


# ==================================================================== section 7: the bytes

def jstr(P):
    """The inside of a JSON string that decodes to P (quotes, backslashes, controls escaped)."""
    return json.dumps(P, ensure_ascii=False)[1:-1]


def envelope(key_hex, payload_inner, sig_hex):
    return '{"key":"' + key_hex + '","payload":"' + payload_inner + '","sig":"' + sig_hex + '"}'


def c3_body(key, P):
    """The body exactly as C3 writes it (section 7)."""
    assert P.replace('"', '\\"') == jstr(P)
    return envelope(key.pub.hex(), P.replace('"', '\\"'), key.sign(P))


def signed_body(key, P):
    """A body whose payload decodes to P (any P) and whose signature over P verifies."""
    return envelope(key.pub.hex(), jstr(P), key.sign(P))


def nums(xs):
    return ','.join(str(x) for x in xs)


def PL(players):
    return ','.join('{"m":"%s","proven":[%s],"lost":[%s],"lower":[%s]}' % (m, nums(p), nums(l), nums(w))
                    for m, p, l, w in players)


def P_case(C, N, toks, units, players):
    return ('{"v":2,"kind":"case","case":"' + C + '","rules":' + str(N) + ',"seen":['
            + ','.join('"' + t + '"' for t in toks) + '],"units":' + str(units) + ',"players":[' + PL(players) + ']}')


def P_over(C, N):
    return '{"v":2,"kind":"case","case":"' + C + '","rules":' + str(N) + ',"over":true}'


P_FORGET = '{"v":2,"kind":"forget"}'
P_UNLINK = '{"v":2,"kind":"unlink"}'


def P_link(nonce):
    return '{"v":2,"kind":"link","nonce":"' + nonce + '"}'


def P_status(nonce):
    return '{"v":2,"kind":"link_status","nonce":"' + nonce + '"}'


def body_len(P):
    return 224 + len(P.encode('utf-8')) + P.count('"')


def put_body(d, b):
    if isinstance(b, str):
        b = b.encode('utf-8')
    if all(x < 0x80 for x in b):
        d['body'] = b.decode('ascii')
    else:
        d['body_hex'] = b.hex()
    return d


def body_bytes(v):
    if 'body_hex' in v:
        return bytes.fromhex(v['body_hex'])
    if v.get('body') is None:
        return None
    return v['body'].encode('utf-8')


# ================================================================================ requests.json

def build_requests(base):
    A, Bk = KEY_A, KEY_B
    C = base['case']['id']
    T3 = ['0123456789abcdef', '1111111111111111', 'fedcba9876543210']
    TWO = [('glm-5-4', [1], [2], []), ('grok-4-7', [1], [], [])]
    NONCE = '00112233445566778899aabbccddeeff'
    P1 = P_case(C, 1, T3, 2, TWO)
    P1e = P_case(C, 1, T3, 0, [])
    P2 = P_over(C, 1)
    PLK = P_link(NONCE)
    PST = P_status(NONCE)
    V = []

    def add(name, why, body, expect, **extra):
        d = {'name': name, 'why': why}
        put_body(d, body)
        d['expect'] = expect
        d.update(extra)
        V.append(d)

    def acc(key, P, kind, **fields):
        d = {'result': 'accepted', 'kind': kind, 'voter': key.voter, 'name': sha(P)}
        d.update(fields)
        return d

    def case_fields(C_, N, toks, units, players):
        return dict(form='case', case=C_, rules=N, tokens=len(toks), units=units, players=len(players))

    def ref(status, check):
        return {'result': 'refused', 'status': status, 'check': check}

    E400 = ref(400, 'envelope')
    S401 = ref(401, 'signature')
    P400 = ref(400, 'payload')
    W = '§7 "What the hub checks, in this order"'

    # ---- one accepted body per kind (C3's own bytes)
    add('req-accept-case-players', '§7 form 1 with players; ' + W + ': every check passes',
        c3_body(A, P1), acc(A, P1, 'case', **case_fields(C, 1, T3, 2, TWO)))
    add('req-accept-case-empty', '§7 form 1 with the empty outcome: "<PL> is empty, and then <U> is 0"',
        c3_body(A, P1e), acc(A, P1e, 'case', **case_fields(C, 1, T3, 0, [])))
    add('req-accept-case-over', '§7 form 2, the over form',
        c3_body(A, P2), acc(A, P2, 'case', form='over', case=C, rules=1))
    add('req-accept-forget', '§7 form 3', c3_body(A, P_FORGET), acc(A, P_FORGET, 'forget'))
    add('req-accept-link', '§7 form 4', c3_body(A, PLK), acc(A, PLK, 'link', nonce=NONCE))
    add('req-accept-link-status', '§7 form 5', c3_body(A, PST), acc(A, PST, 'link_status', nonce=NONCE))
    add('req-accept-unlink', '§7 form 6', c3_body(A, P_UNLINK), acc(A, P_UNLINK, 'unlink'))
    add('req-accept-forget-key-b', '§1 voter id = first 32 hex of SHA-256("c3-arena-voter-v1\\n" || public key): another key, another voter',
        c3_body(Bk, P_FORGET), acc(Bk, P_FORGET, 'forget'))
    P_r2 = P_case(C, 2, T3, 0, [])
    add('req-accept-rules-2', '§7: "the rules number is one the hub accepts" - 2 is accepted here (accepted_rules)',
        c3_body(A, P_r2), acc(A, P_r2, 'case', **case_fields(C, 2, T3, 0, [])))
    m64 = 'a' + '-' * 2 + 'b' * 61
    assert len(m64) == 64
    PL_m = [(m64, [], [], []), ('aa', [1], [], [])]     # "a--b..." < "aa" by bytes
    P_m64 = P_case(C, 1, T3, 1, PL_m)
    add('req-accept-m-2-and-64', '§7 form 1: <m> matches ^[a-z0-9][a-z0-9-]{1,63}$ - 64 and 2 characters, hyphens after the first; "ascending by <m>" in bytes ("-" < "a")',
        c3_body(A, P_m64), acc(A, P_m64, 'case', **case_fields(C, 1, T3, 1, PL_m)))

    # ---- the envelope "in any JSON spelling" (accepted)
    k, sg, e = A.pub.hex(), A.sign(P1), jstr(P1)
    ok1 = acc(A, P1, 'case', **case_fields(C, 1, T3, 2, TWO))
    add('req-accept-env-reordered', '§7: "exactly the three string members key, payload, sig - in any JSON spelling": member order is free',
        '{"sig":"' + sg + '","payload":"' + e + '","key":"' + k + '"}', ok1)
    add('req-accept-env-json-white-space', '§7 "in any JSON spelling": JSON white space (space, tab, CR, LF) between the tokens',
        '{ "key" : "' + k + '" ,\n\t"payload" : "' + e + '" ,\r\n "sig" : "' + sg + '" }', ok1)
    add('req-accept-env-outer-white-space', '§7 "in any JSON spelling": JSON white space before and after the object',
        ' \t\r\n' + c3_body(A, P1) + '\r\n', ok1)
    add('req-accept-env-escaped-member-name', '§7 "in any JSON spelling": a member name spelled with an escape (k\\u0065y) is "key" once decoded',
        '{"k\\u0065y":"' + k + '","p\\u0061yload":"' + e + '","sig":"' + sg + '"}', ok1)
    add('req-accept-env-escaped-quote', '§7: "the hub takes P as the decoded value of payload" - quotes escaped as \\u0022',
        envelope(k, P1.replace('"', '\\u0022'), sg), ok1)
    add('req-accept-env-escaped-key-digit', '§7: key is 64 lowercase hex as decoded; its first digit written as a \\u escape',
        envelope('\\u%04x' % ord(k[0]) + k[1:], e, sg), ok1)

    # ---- limits, at and one past
    GEN = [sha(b'c3-votes-vector-token-%d' % i)[:16] for i in range(1025)]
    assert len(set(GEN)) == 1025
    T1024 = sorted(GEN[:1024])
    T1025 = sorted(GEN)
    P_t1024 = P_case(C, 1, T1024, 0, [])
    P_t1025 = P_case(C, 1, T1025, 0, [])
    add('req-limit-tokens-1024', '§7 form 1: "<T>: 1 to 1024 tokens" - 1024 is accepted',
        c3_body(A, P_t1024), acc(A, P_t1024, 'case', **case_fields(C, 1, T1024, 0, [])), encoder='form 1')
    add('req-limit-tokens-1025', '§7 form 1: 1025 tokens break "1 to 1024"; form 2 "sent in place of form 1 when form 1 would need more than 1024 tokens"',
        c3_body(A, P_t1025), P400, encoder='form 2')
    U200 = [('model-a', list(range(1, 201)), [], []), ('model-b', [], [], [])]
    U201 = [('model-a', list(range(1, 202)), [], []), ('model-b', [], [], [])]
    P_u200 = P_case(C, 1, T3, 200, U200)
    P_u201 = P_case(C, 1, T3, 201, U201)
    add('req-limit-units-200', '§7 form 1: "<U> is 1 to 200" - 200 is accepted',
        c3_body(A, P_u200), acc(A, P_u200, 'case', **case_fields(C, 1, T3, 200, U200)), encoder='form 1')
    add('req-limit-units-201', '§7 form 1: 201 units break "1 to 200"; form 2 is sent in place of form 1 "when form 1 would need ... more than 200 units"',
        c3_body(A, P_u201), P400, encoder='form 2')
    PL32 = [('p%02d-model' % i, [1] if i == 0 else [], [], []) for i in range(32)]
    PL33 = [('p%02d-model' % i, [1] if i == 0 else [], [], []) for i in range(33)]
    P_p32 = P_case(C, 1, T3, 1, PL32)
    P_p33 = P_case(C, 1, T3, 1, PL33)
    add('req-limit-players-32', '§7 form 1: "2 to 32 players" - 32 is accepted',
        c3_body(A, P_p32), acc(A, P_p32, 'case', **case_fields(C, 1, T3, 1, PL32)), encoder='form 1')
    add('req-limit-players-33', '§7 form 1: 33 players break "2 to 32"; form 2 is sent "when form 1 would need ... more than 32 players"',
        c3_body(A, P_p33), P400, encoder='form 2')

    def fit(target):
        names = ['m%02d' % i for i in range(32)]
        lists = [[] for _ in range(32)]
        lists[0] = list(range(1, 201))
        pads = [0] * 32

        def players():
            return [(names[i] + 'x' * pads[i], lists[i], [], []) for i in range(32)]

        def size():
            return body_len(P_case(C, 1, T1024, 200, players()))

        for i in range(1, 32):
            for u in range(1, 201):
                lists[i].append(u)
                if size() > target:
                    lists[i].pop()
                    break
            else:
                continue
            break
        rest = target - size()
        assert rest >= 0
        for i in range(32):
            add_ = min(61, rest)
            pads[i] += add_
            rest -= add_
        assert rest == 0 and size() == target
        return P_case(C, 1, T1024, 200, players()), players()

    P_b32768, pl_b = fit(32768)
    P_b32769, pl_b1 = fit(32769)
    add('req-limit-body-32768', '§7: "The body is at most 32768 bytes" - a body of exactly 32768 bytes (C3\'s own bytes, 1024 tokens, 200 units, 32 players) is accepted',
        c3_body(A, P_b32768), acc(A, P_b32768, 'case', **case_fields(C, 1, T1024, 200, pl_b)), encoder='form 1')
    add('req-limit-body-32769', '§7: a body of 32769 bytes is refused first (413); form 2 is sent in place "when the body written as above would be longer than 32768 bytes"',
        c3_body(A, P_b32769), ref(413, 'size'), encoder='form 2')
    fb = c3_body(A, P_FORGET)
    add('req-limit-padded-32768', '§7: "in any JSON spelling" and "at most 32768 bytes": a forget padded with JSON white space to exactly 32768 bytes',
        fb[:-1] + ' ' * (32768 - len(fb)) + '}', acc(A, P_FORGET, 'forget'))
    add('req-limit-padded-32769', '§7: the same, padded to 32769 bytes: 413',
        fb[:-1] + ' ' * (32769 - len(fb)) + '}', ref(413, 'size'))
    add('req-order-size-before-parse', '§7 "in this order": 32769 bytes that are not JSON at all get 413, not 400',
        'x' * 32769, ref(413, 'size'))
    add('req-order-32768-not-json', '§7: 32768 bytes pass the size check; not JSON: 400 at the envelope',
        'x' * 32768, E400)

    # ---- the envelope (400)
    body = c3_body(A, P_FORGET)
    k, sg, e = A.pub.hex(), A.sign(P_FORGET), jstr(P_FORGET)
    env_neg = [
        ('req-env-key-twice', '§7 (E11): "the hub refuses an envelope that has one" - a member name twice (key, same value)',
         '{"key":"' + k + '","key":"' + k + '","payload":"' + e + '","sig":"' + sg + '"}'),
        ('req-env-key-twice-escaped', '§7 (E11): a member name twice "after decoding" - "key" and "k\\u0065y"',
         '{"key":"' + k + '","payload":"' + e + '","sig":"' + sg + '","k\\u0065y":"' + k + '"}'),
        ('req-env-payload-twice', '§7 (E11): payload twice, two different values',
         '{"key":"' + k + '","payload":"' + jstr(P_UNLINK) + '","payload":"' + e + '","sig":"' + sg + '"}'),
        ('req-env-sig-twice-escaped', '§7 (E11): "sig" and "s\\u0069g"',
         '{"key":"' + k + '","payload":"' + e + '","sig":"' + sg + '","s\\u0069g":"' + sg + '"}'),
        ('req-env-missing-sig', '§7: "exactly the three string members" - sig missing', '{"key":"' + k + '","payload":"' + e + '"}'),
        ('req-env-missing-key', '§7: key missing', '{"payload":"' + e + '","sig":"' + sg + '"}'),
        ('req-env-missing-payload', '§7: payload missing', '{"key":"' + k + '","sig":"' + sg + '"}'),
        ('req-env-extra-member', '§7: "exactly the three" - a fourth member',
         '{"key":"' + k + '","payload":"' + e + '","sig":"' + sg + '","v":2}'),
        ('req-env-extra-null-member', '§7: "exactly the three" - a fourth member that is null',
         '{"key":"' + k + '","payload":"' + e + '","sig":"' + sg + '","x":null}'),
        ('req-env-key-not-string', '§7: "string members" - key is a number', '{"key":1,"payload":"' + e + '","sig":"' + sg + '"}'),
        ('req-env-payload-object', '§7: "string members" - payload given as an object, not a string',
         '{"key":"' + k + '","payload":' + P_FORGET + ',"sig":"' + sg + '"}'),
        ('req-env-sig-null', '§7: "string members" - sig is null', '{"key":"' + k + '","payload":"' + e + '","sig":null}'),
        ('req-env-array', '§7: "It is a JSON object" - an array', '["' + k + '","' + e + '","' + sg + '"]'),
        ('req-env-empty-body', '§7: "It is a JSON object" - an empty body', ''),
        ('req-env-null', '§7: "It is a JSON object" - null', 'null'),
        ('req-env-string', '§7: "It is a JSON object" - a JSON string', '"' + e + '"'),
        ('req-env-bom-before', '§7 and §8 (E11): a byte-order mark is not white space and "only the first line of a key file drops one" - a BOM before the object',
         b'\xef\xbb\xbf' + body.encode()),
        ('req-env-bom-after', '§7 (E11): a byte-order mark after the object', body.encode() + b'\xef\xbb\xbf'),
        ('req-env-nel-before', '§7: U+0085 is no JSON white space - before the object', b'\xc2\x85' + body.encode()),
        ('req-env-nel-after', '§7: U+0085 after the object', body.encode() + b'\xc2\x85'),
        ('req-env-nbsp-after', '§7: U+00A0 after the object', body.encode() + b'\xc2\xa0'),
        ('req-env-trailing-byte', '§7: "It is a JSON object" - a byte after it', body + 'x'),
        ('req-env-second-object', '§7: a second object after the first', body + '{}'),
        ('req-env-invalid-utf8-after', '§7: not a JSON text - a byte 0xFF after the object', body.encode() + b'\xff'),
        ('req-env-invalid-utf8-in-payload', '§7: not a JSON text - invalid UTF-8 (C3 28) inside the payload string',
         ('{"key":"' + k + '","payload":"').encode() + b'\xc3\x28' + (e + '","sig":"' + sg + '"}').encode()),
        ('req-env-overlong-utf8-in-key', '§7: not a JSON text - an overlong encoding (C0 AF) inside the key string',
         ('{"key":"').encode() + b'\xc0\xaf' + (k + '","payload":"' + e + '","sig":"' + sg + '"}').encode()),
        ('req-env-raw-line-feed-in-string', '§7: not a JSON text - an unescaped line feed inside the payload string',
         '{"key":"' + k + '","payload":"' + e + '\n","sig":"' + sg + '"}'),
        ('req-env-bad-escape', '§7: not a JSON text - the escape \\x41 inside a string',
         '{"key":"' + k + '","payload":"\\x41' + e + '","sig":"' + sg + '"}'),
        ('req-env-truncated', '§7: not a JSON text - the body cut short', body[:-2]),
    ]
    for name, why, b in env_neg:
        add(name, why, b, E400)
    R1 = ('§7 "It is a JSON object with exactly the three string members ... the hub takes P as the decoded value of payload"; '
          'ruling R1, state.md: a lone surrogate escape gives no character, the body is not that object - 400 at the envelope')
    add('req-env-r1-lone-surrogate-payload', R1 + ' (in the payload string; not 401, not the payload check)',
        envelope(k, e + '\\ud800', sg), E400)
    add('req-env-r1-lone-low-surrogates-payload', R1 + ' (a pair in the wrong order, \\ude00\\ud83d, is two lone surrogates)',
        envelope(k, e + '\\ude00\\ud83d', sg), E400)
    add('req-env-r1-lone-surrogate-key', R1 + ' (in key; not 401)', envelope('\\ud800' + k[1:], e, sg), E400)
    add('req-env-r1-lone-surrogate-member-name', R1 + ' (in a member name: "s\\ud800ig")',
        '{"key":"' + k + '","payload":"' + e + '","s\\ud800ig":"' + sg + '"}', E400)
    add('req-payload-r1-surrogate-pair', 'ruling R1, state.md, by contrast: a surrogate PAIR (\\ud83d\\ude00) is one character (U+1F600); the envelope holds, the signature over P verifies, and §7 "no byte outside ASCII" refuses P at the payload check',
        envelope(k, e + '\\ud83d\\ude00', A.sign(P_FORGET + '\U0001F600')), P400)

    # ---- the signature (401)
    other_sig = A.sign(P_UNLINK)
    no_prefix = A.sk.sign(P_FORGET.encode()).hex()
    old_prefix = A.sk.sign(b'c3-arena-v1\n' + P_FORGET.encode()).hex()
    flipped = sg[:-1] + ('0' if sg[-1] != '0' else '1')
    raw = bytes.fromhex(sg)
    s_plus_l = int.from_bytes(raw[32:], 'little') + ED_L
    assert s_plus_l < 2 ** 256
    noncanon = (raw[:32] + s_plus_l.to_bytes(32, 'little')).hex()
    ident = '01' + '00' * 31
    sig_neg = [
        ('req-sig-key-upper', '§7: "key is 64 ... lowercase hex" (401) - the key in upper case', envelope(k.upper(), e, sg)),
        ('req-sig-key-one-upper', '§1/§7 "Hex is lowercase everywhere, on the wire too" - one upper-case digit in key',
         envelope(k[:10] + k[10].upper() + k[11:] if k[10].isalpha() else 'A' + k[1:], e, sg)),
        ('req-sig-key-62', '§7: key of 62 hex', envelope(k[:62], e, sg)),
        ('req-sig-key-66', '§7: key of 66 hex', envelope(k + '00', e, sg)),
        ('req-sig-key-not-hex', '§7: key with a g', envelope('g' + k[1:], e, sg)),
        ('req-sig-key-empty', '§7: key empty', envelope('', e, sg)),
        ('req-sig-sig-upper', '§7: "sig 128 lowercase hex" - the signature in upper case', envelope(k, e, sg.upper())),
        ('req-sig-sig-126', '§7: sig of 126 hex', envelope(k, e, sg[:126])),
        ('req-sig-sig-130', '§7: sig of 130 hex', envelope(k, e, sg + '00')),
        ('req-sig-sig-not-hex', '§7: sig with a z', envelope(k, e, 'z' + sg[1:])),
        ('req-sig-other-key', '§7: "the signature verifies" - a signature of key B under key A',
         envelope(k, e, KEY_B.sign(P_FORGET))),
        ('req-sig-other-payload', '§7: a signature over another payload (unlink) sent with forget', envelope(k, e, other_sig)),
        ('req-sig-no-prefix', '§7: the signature is "over the bytes c3-arena-v2\\n followed by P" - one over P alone', envelope(k, e, no_prefix)),
        ('req-sig-other-prefix', '§7: a signature over "c3-arena-v1\\n" followed by P', envelope(k, e, old_prefix)),
        ('req-sig-flipped-bit', '§7: the last digit of a good signature changed', envelope(k, e, flipped)),
        ('req-sig-weak-key', '§7: "weak keys refused" - the identity point as key, with R = identity and S = 0, which a cofactorless check without that rule accepts for any message',
         envelope(ident, e, ident + '00' * 32)),
        ('req-sig-non-canonical-s', '§7: "verifies strictly" - a good signature with S + L in place of S',
         envelope(k, e, noncanon)),
    ]
    for name, why, b in sig_neg:
        add(name, why, b, S401)
    bad_P = '{"v":2,"kind":"forget","x":1}'
    add('req-order-signature-before-payload', '§7 "in this order": a malformed payload with a signature that does not verify gets 401, not 400',
        envelope(k, jstr(bad_P), A.sign(P_FORGET)), S401)
    P_r9 = P_case(C, 9, T3, 0, [])
    add('req-order-signature-before-rules', '§7 "in this order": a rules number the hub does not accept, with a signature that does not verify: 401',
        envelope(k, jstr(P_r9), A.sign(P1e)), S401)

    # ---- the payload (400): every one signed properly, so only the payload check refuses it
    def bad(name, why, P):
        add(name, why, signed_body(A, P), P400)

    bad('req-payload-trailing-line-feed', '§7: "P is byte for byte one of the six forms" - a line feed after it', P_FORGET + '\n')
    bad('req-payload-leading-space', '§7 byte for byte: a space before it', ' ' + P_FORGET)
    bad('req-payload-inner-space', '§7 byte for byte: "v": 2 - white space where the template has none', '{"v": 2,"kind":"forget"}')
    bad('req-payload-reordered', '§7 byte for byte: members in another order', '{"kind":"forget","v":2}')
    bad('req-payload-extra-member', '§7 byte for byte: an extra member', bad_P)
    bad('req-payload-v-twice', '§7 byte for byte: "v" twice', '{"v":2,"v":2,"kind":"forget"}')
    bad('req-payload-kind-twice', '§7 byte for byte: "kind" twice', '{"v":2,"kind":"forget","kind":"forget"}')
    bad('req-payload-v-3', '§7: an unknown "v" (3)', '{"v":3,"kind":"forget"}')
    bad('req-payload-v-1', '§7: an unknown "v" (1)', '{"v":1,"kind":"forget"}')
    bad('req-payload-v-string', '§7: "v" as a string', '{"v":"2","kind":"forget"}')
    bad('req-payload-v-leading-zero', '§7: "no leading zero" - "v":02', '{"v":02,"kind":"forget"}')
    bad('req-payload-v-plus', '§7: "no sign" - "v":+2', '{"v":+2,"kind":"forget"}')
    bad('req-payload-v-fraction', '§7: "v":2.0', '{"v":2.0,"kind":"forget"}')
    bad('req-payload-v-exponent', '§7: "no exponent" - "v":2e0', '{"v":2e0,"kind":"forget"}')
    bad('req-payload-kind-unknown', '§7: an unknown kind', '{"v":2,"kind":"vote"}')
    bad('req-payload-kind-capital', '§7 byte for byte: "Forget"', '{"v":2,"kind":"Forget"}')
    bad('req-payload-kind-missing', '§7: kind missing', '{"v":2}')
    bad('req-payload-empty', '§7: an empty payload', '')
    bad('req-payload-null', '§7: the payload null', 'null')
    bad('req-payload-bom', '§7: "no byte outside ASCII" - a byte-order mark before P (raw in the body)', '\ufeff' + P_FORGET)
    add('req-payload-bom-escaped', '§7: the same P with the BOM written \\ufeff in the envelope: P is the decoded value',
        envelope(k, '\\ufeff' + e, A.sign('\ufeff' + P_FORGET)), P400)
    bad('req-payload-nel', '§7: "no byte outside ASCII" - U+0085 after P (raw in the body)', P_FORGET + '\u0085')
    add('req-payload-nel-escaped', '§7: the same P with U+0085 written \\u0085 in the envelope',
        envelope(k, e + '\\u0085', A.sign(P_FORGET + '\u0085')), P400)
    bad('req-payload-backslash', '§7: "P holds no backslash" - an escape inside P (k\\u0069nd)', '{"v":2,"k\\u0069nd":"forget"}')
    bad('req-payload-tab', '§7: "no control character" - a tab inside P', '{"v":2,\t"kind":"forget"}')
    bad('req-forget-with-nonce', '§7 form 3 has no nonce', '{"v":2,"kind":"forget","nonce":"' + NONCE + '"}')
    # the same byte-level faults on every other template ("P is byte for byte one of the six forms")
    for form, P in [('case', P1), ('case-empty', P1e), ('over', P2), ('link', PLK), ('link-status', PST), ('unlink', P_UNLINK)]:
        tw = '§7 form ' + form + ', byte for byte: '
        bad('req-tpl-%s-trailing-byte' % form, tw + 'a line feed after it', P + '\n')
        bad('req-tpl-%s-bom' % form, tw + '"no byte outside ASCII" - a byte-order mark before it', '\ufeff' + P)
        bad('req-tpl-%s-nel' % form, tw + '"no byte outside ASCII" - U+0085 after it', P + '\u0085')
        bad('req-tpl-%s-space' % form, tw + 'a space after the first comma', P.replace(',', ', ', 1))
        bad('req-tpl-%s-v-twice' % form, tw + 'the member "v" twice', P.replace('{"v":2,', '{"v":2,"v":2,', 1))
        bad('req-tpl-%s-extra-member' % form, tw + 'an extra member at the end', P[:-1] + ',"x":1}')

    # form 1
    def p1(name, why, P):
        bad(name, '§7 form 1: ' + why, P)

    p1('req-case-c-upper', '<C> 32 hex, "Hex is lowercase" - upper case', P_case(C.upper(), 1, T3, 0, []))
    p1('req-case-c-31', '<C> of 31 hex', P_case(C[:31], 1, T3, 0, []))
    p1('req-case-c-33', '<C> of 33 hex', P_case(C + '0', 1, T3, 0, []))
    p1('req-case-c-not-hex', '<C> with a g', P_case('g' + C[1:], 1, T3, 0, []))
    p1('req-case-rules-0', '"<N> an integer, 1 or more" - 0', P_case(C, 0, T3, 0, []))
    p1('req-case-rules-leading-zero', '"no leading zero" - rules 01', P_case(C, '01', T3, 0, []))
    p1('req-case-rules-20-digits-leading-zero', '"An integer is written in decimal: 0, or a digit 1-9 followed by digits; no sign, no leading zero" - rules 00000000000000000001: 20 digits, a leading zero, the value 1 is an accepted rules number and fits 64 bits, and the spelling alone refuses it; state.md ("two cheap readings of the crate"): "a 20-digit rules number with a leading zero is 400"',
       P_case(C, '0' * 19 + '1', T3, 0, []))
    p1('req-case-rules-minus', '"no sign" - rules -1', P_case(C, '-1', T3, 0, []))
    p1('req-case-rules-plus', '"no sign" - rules +1', P_case(C, '+1', T3, 0, []))
    p1('req-case-rules-exponent', '"no exponent" - rules 1e0', P_case(C, '1e0', T3, 0, []))
    p1('req-case-rules-fraction', 'rules 1.0', P_case(C, '1.0', T3, 0, []))
    p1('req-case-rules-string', 'rules as a string', P_case(C, '"1"', T3, 0, []))
    p1('req-case-rules-not-accepted', '"the rules number is one the hub accepts (400)" - 3 is not (accepted_rules)', P_case(C, 3, T3, 0, []))
    p1('req-case-seen-empty', '"<T>: 1 to 1024 tokens" - none', P_case(C, 1, [], 0, []))
    p1('req-case-token-15', 'a token of 15 hex', P_case(C, 1, [T3[0][:15]] + T3[1:], 0, []))
    p1('req-case-token-17', 'a token of 17 hex', P_case(C, 1, T3[:2] + [T3[2] + '0'], 0, []))
    p1('req-case-token-upper', 'a token in upper case', P_case(C, 1, T3[:2] + [T3[2].upper()], 0, []))
    p1('req-case-tokens-not-ascending', '"ascending by their bytes" - two swapped', P_case(C, 1, [T3[1], T3[0], T3[2]], 0, []))
    p1('req-case-token-duplicate', '"no duplicates" - a token twice', P_case(C, 1, [T3[0], T3[1], T3[1], T3[2]], 0, []))
    bad('req-case-seen-space', '§7 byte for byte: a space after a comma in seen',
        P_case(C, 1, T3, 0, []).replace('","', '", "', 1))
    p1('req-case-seen-number', 'a token that is a number', P_case(C, 1, T3, 0, []).replace('"' + T3[1] + '"', '1111111111111111'))
    p1('req-case-units-0-with-players', '"2 to 32 players ... and then <U> is 1 to 200" - units 0 with players', P_case(C, 1, T3, 0, TWO))
    p1('req-case-units-without-players', '"<PL> is empty, and then <U> is 0" - units 2 without players', P_case(C, 1, T3, 2, []))
    p1('req-case-units-leading-zero', '"no leading zero" - units 02', P_case(C, 1, T3, '02', TWO))
    p1('req-case-one-player', '"2 to 32 players" - one', P_case(C, 1, T3, 1, [('glm-5-4', [1], [], [])]))
    p1('req-case-players-not-ascending', '"ascending by <m>"', P_case(C, 1, T3, 2, [TWO[1], TWO[0]]))
    p1('req-case-m-twice', '"each <m> once"', P_case(C, 1, T3, 2, [('glm-5-4', [1], [2], []), ('glm-5-4', [1], [], [])]))
    for nm, m in [('upper', 'Glm-5-4'), ('leading-hyphen', '-glm-5-4'), ('one-char', 'g'), ('65-chars', 'a' + 'b' * 64),
                  ('dot', 'glm-5.4'), ('underscore', 'glm_5_4'), ('empty', '')]:
        p1('req-case-m-' + nm, '<m> matching ^[a-z0-9][a-z0-9-]{1,63}$ - ' + repr(m),
           P_case(C, 1, T3, 2, sorted([(m, [1], [2], []), ('zz-model', [1], [], [])], key=lambda p: p[0].encode())))
    p1('req-case-unit-0', '"unit numbers from 1 to <U>" - 0', P_case(C, 1, T3, 2, [('glm-5-4', [0, 1], [2], []), TWO[1]]))
    p1('req-case-unit-above', '"from 1 to <U>" - 3 with units 2', P_case(C, 1, T3, 2, [('glm-5-4', [1], [2, 3], []), TWO[1]]))
    p1('req-case-units-not-ascending', '<L> "ascending"', P_case(C, 1, T3, 2, [('glm-5-4', [2, 1], [], []), ('grok-4-7', [], [], [])]))
    p1('req-case-unit-duplicate', '<L> "no duplicates"', P_case(C, 1, T3, 2, [('glm-5-4', [1, 1], [2], []), TWO[1]]))
    p1('req-case-unit-leading-zero', '<L> "no leading zero" - 01', P_case(C, 1, T3, 2, [('glm-5-4', ['01'], [2], []), TWO[1]]))
    bad('req-case-list-space', '§7 byte for byte: a space in a list',
        P_case(C, 1, T3, 2, [('glm-5-4', [1, 2], [], []), TWO[1]]).replace('[1,2]', '[1, 2]'))
    p1('req-case-unit-proven-and-lost', '"A unit is proven ... or refuted ..., never both" - proven by one, lost by the other',
       P_case(C, 1, T3, 2, [('glm-5-4', [1], [2], []), ('grok-4-7', [2], [], [])]))
    p1('req-case-unit-proven-and-lower', '"never both" - proven by one, lower of the other',
       P_case(C, 1, T3, 2, [('glm-5-4', [1, 2], [], []), ('grok-4-7', [], [], [2])]))
    p1('req-case-unit-only-lower', '"every unit is in the proven or the lost list of at least one player" - unit 2 only in a lower list',
       P_case(C, 1, T3, 2, [('glm-5-4', [1], [], [2]), ('grok-4-7', [1], [], [])]))
    p1('req-case-unit-in-no-list', '"every unit is in the proven or the lost list of at least one player" - unit 2 in no list',
       P_case(C, 1, T3, 2, [('glm-5-4', [1], [], []), ('grok-4-7', [1], [], [])]))
    p1('req-case-lost-and-lower-share', '"lost and lower of one player share nothing"',
       P_case(C, 1, T3, 2, [('glm-5-4', [1], [2], [2]), ('grok-4-7', [1], [], [])]))
    good_pl = PL(TWO)
    for nm, swap in [('player-members-reordered', good_pl.replace('"proven":[1],"lost":[2]', '"lost":[2],"proven":[1]')),
                     ('player-extra-member', good_pl.replace(',"lower":[]}', ',"lower":[],"n":1}', 1)),
                     ('player-lower-missing', good_pl.replace(',"lower":[]}', '}', 1))]:
        p1('req-case-' + nm, 'each player is {"m":...,"proven":[...],"lost":[...],"lower":[...]} byte for byte - ' + nm.replace('-', ' '),
           P1.replace(good_pl, swap))
    p1('req-case-with-over', 'form 1 with "over":true added', P1[:-1] + ',"over":true}')
    p1('req-case-members-reordered', 'members in another order (players before units)',
       P1.replace(',"units":2,"players":[' + good_pl + ']', ',"players":[' + good_pl + '],"units":2'))
    p1('req-case-players-missing', 'players missing', P1e.replace(',"players":[]', ''))
    # form 2
    bad('req-over-false', '§7 form 2 is "over":true - false', P2.replace('true', 'false'))
    bad('req-over-one', '§7 form 2: "over":1', P2.replace('true', '1'))
    bad('req-over-string', '§7 form 2: "over":"true"', P2.replace('true', '"true"'))
    bad('req-over-with-seen', '§7 form 2 carries no tokens', P2[:-1].replace('"over":true', '"seen":["' + T3[0] + '"],"over":true') + '}')
    bad('req-over-rules-0', '§7 form 2: "<N> an integer, 1 or more"', P_over(C, 0))
    bad('req-over-extra', '§7 form 2: an extra member', P2[:-1] + ',"units":0}')
    # forms 4, 5, 6
    for kind, mk in [('link', P_link), ('link-status', P_status)]:
        bad('req-%s-nonce-31' % kind, '§7: nonce of "32 hex" - 31', mk(NONCE[:31]))
        bad('req-%s-nonce-33' % kind, '§7: nonce of "32 hex" - 33', mk(NONCE + '0'))
        bad('req-%s-nonce-upper' % kind, '§7: "Hex is lowercase" - nonce in upper case', mk(NONCE.upper()))
        bad('req-%s-nonce-not-hex' % kind, '§7: nonce with a g', mk('g' + NONCE[1:]))
        bad('req-%s-nonce-missing' % kind, '§7: nonce missing', mk(NONCE).replace(',"nonce":"' + NONCE + '"', ''))
        bad('req-%s-extra' % kind, '§7: an extra member', mk(NONCE)[:-1] + ',"x":1}')
    bad('req-link-nonce-number', '§7: nonce as a number', '{"v":2,"kind":"link","nonce":1}')
    bad('req-link-reordered', '§7 byte for byte: nonce before kind', '{"v":2,"nonce":"' + NONCE + '","kind":"link"}')
    bad('req-unlink-with-nonce', '§7 form 6 has no nonce', '{"v":2,"kind":"unlink","nonce":"' + NONCE + '"}')
    bad('req-unlink-v-3', '§7: an unknown "v"', '{"v":3,"kind":"unlink"}')

    return {
        'about': 'POST bodies and what the hub\'s checks of section 7 answer before any stored state is read. See README.md.',
        'accepted_rules': ACCEPTED_RULES,
        'keys': {'A': KEY_A.about(), 'B': KEY_B.about()},
        'checks': [{'check': 'size', 'status': 413}, {'check': 'envelope', 'status': 400},
                   {'check': 'signature', 'status': 401}, {'check': 'payload', 'status': 400}],
        'vectors': V,
    }, {'P1': P1, 'P1e': P1e, 'P2': P2, 'PLK': PLK, 'PST': PST, 'NONCE': NONCE}


# ================================================================================= answers.json

def build_answers(msgs):
    P1, PLK, PST = msgs['P1'], msgs['PLK'], msgs['PST']
    NC, NF, NL, NS, NU = sha(P1), sha(P_FORGET), sha(PLK), sha(PST), sha(P_UNLINK)
    V = []

    def add(name, why, kind, name_of, status, body, expect, headers=None):
        d = {'name': name, 'why': why, 'request': {'kind': kind, 'name': name_of}, 'status': status}
        if headers is not None:
            d['headers'] = headers
        if body is None:
            d['body'] = None
        else:
            put_body(d, body)
        d['expect'] = expect
        V.append(d)

    def yes(**values):
        return {'confirmed': True, 'row': 'confirmed', 'values': values}

    def no(row='anything-else', delay=None):
        d = {'confirmed': False, 'row': row}
        if delay is not None:
            d['delay'] = delay
        return d

    A7 = '§7 "The answers"'
    for st in ['counts', 'empty', 'incomplete', 'disputed', 'over']:
        add('ans-case-' + st, A7 + ': a case message - state ' + st, 'case', NC, 200,
            '{"ok":true,"ack":"' + NC + '","state":"' + st + '"}', yes(state=st))
    ok = '{"ok":true,"ack":"' + NC + '","state":"counts"}'
    add('ans-case-extra-members', A7 + ': "Other members are ignored"', 'case', NC, 200,
        '{"ok":true,"ack":"' + NC + '","state":"counts","note":"x","n":[1,{"a":null}],"deleted":-1}', yes(state='counts'))
    add('ans-case-reordered', A7 + ': a JSON object; member order is free', 'case', NC, 200,
        '{"state":"counts","ack":"' + NC + '","ok":true}', yes(state='counts'))
    add('ans-case-json-white-space', A7 + ' (E11): JSON white space between and around the tokens', 'case', NC, 200,
        ' \r\n{ "ok" : true ,\t"ack" : "' + NC + '" ,\n"state":"counts" }\r\n ', yes(state='counts'))
    add('ans-case-escaped-name', A7 + ': a member name with an escape (\\u006fk) is "ok" after decoding', 'case', NC, 200,
        '{"\\u006fk":true,"ack":"' + NC + '","state":"counts"}', yes(state='counts'))
    add('ans-case-escaped-ack', A7 + ': ack with its first digit escaped decodes to the name', 'case', NC, 200,
        '{"ok":true,"ack":"\\u%04x' % ord(NC[0]) + NC[1:] + '","state":"counts"}', yes(state='counts'))
    for nm, b in [('ok-false', ok.replace('true', 'false')), ('ok-string', ok.replace('true', '"true"')),
                  ('ok-one', ok.replace('true', '1')), ('ok-null', ok.replace('true', 'null')),
                  ('ok-missing', '{"ack":"' + NC + '","state":"counts"}')]:
        add('ans-case-' + nm, A7 + ': "ok, which must be true" - ' + nm.replace('-', ' '), 'case', NC, 200, b, no())
    for nm, b in [('ack-missing', '{"ok":true,"state":"counts"}'),
                  ('ack-other-name', ok.replace(NC, NF)),
                  ('ack-upper', ok.replace(NC, NC.upper())),
                  ('ack-padded', ok.replace(NC, ' ' + NC))]:
        add('ans-case-' + nm, A7 + ': "ack, which must be the name of what it sent" - ' + nm.replace('-', ' '), 'case', NC, 200, b, no())
    for nm, b in [('state-missing', '{"ok":true,"ack":"' + NC + '"}'),
                  ('state-unknown', ok.replace('counts', 'maybe')),
                  ('state-capital', ok.replace('counts', 'Counts')),
                  ('state-padded', ok.replace('"counts"', '" counts"')),
                  ('state-of-link-status', ok.replace('counts', 'pending')),
                  ('state-number', ok.replace('"counts"', '1'))]:
        add('ans-case-' + nm, A7 + ': "state, one of counts, empty, incomplete, disputed, over" - ' + nm.replace('-', ' '), 'case', NC, 200, b, no())
    E11 = A7 + ' (E11): "an object in which a member name occurs twice, after decoding, is not confirmed"'
    for nm, b in [('dup-state', ok[:-1] + ',"state":"counts"}'),
                  ('dup-ok', ok[:-1] + ',"ok":true}'),
                  ('dup-state-escaped', ok[:-1] + ',"st\\u0061te":"counts"}'),
                  ('dup-ack-escaped', '{"ok":true,"\\u0061ck":"' + NC + '","ack":"' + NC + '","state":"counts"}'),
                  ('dup-ignored-member', ok[:-1] + ',"x":1,"x":1}')]:
        add('ans-case-' + nm, E11 + ' - ' + nm.replace('-', ' '), 'case', NC, 200, b, no())
    okb = ok.encode()
    for nm, b in [('nel-before', b'\xc2\x85' + okb), ('nel-after', okb + b'\xc2\x85'),
                  ('bom-before', b'\xef\xbb\xbf' + okb), ('bom-after', okb + b'\xef\xbb\xbf'),
                  ('nbsp-after', okb + b'\xc2\xa0'), ('vertical-tab-after', okb + b'\x0b')]:
        add('ans-case-' + nm, A7 + ' (E11): "a JSON object as its body"; only JSON white space may surround it - U+0085, U+FEFF (no white space, §8), U+00A0 and U+000B are not JSON white space: ' + nm.replace('-', ' '),
            'case', NC, 200, b, no())
    for nm, b in [('array', '[' + ok + ']'), ('null', 'null'), ('empty', ''), ('string', '"ok"'),
                  ('truncated', ok[:-1]), ('trailing-byte', ok + 'x'), ('two-objects', ok + ok)]:
        add('ans-case-not-object-' + nm, A7 + ': "A 200 has a JSON object as its body" - ' + nm.replace('-', ' '), 'case', NC, 200, b, no())
    add('ans-case-invalid-utf8', A7 + ': not a JSON text - byte 0xFF inside an ignored member\'s string', 'case', NC, 200,
        okb[:-1] + b',"x":"\xff"}', no())
    AR1 = A7 + ': "A 200 has a JSON object as its body"; ruling R1, state.md: a lone surrogate escape gives no character - not confirmed'
    add('ans-case-r1-lone-surrogate-value', AR1 + ' (in the value of an ignored member)', 'case', NC, 200,
        ok[:-1] + ',"note":"\\ud800"}', no())
    add('ans-case-r1-lone-surrogate-member-name', AR1 + ' (as an ignored member\'s name)', 'case', NC, 200,
        ok[:-1] + ',"\\udc00":1}', no())
    add('ans-case-r1-lone-surrogate-state', AR1 + ' (inside state)', 'case', NC, 200,
        '{"ok":true,"ack":"' + NC + '","state":"counts\\ud800"}', no())
    add('ans-case-r1-surrogate-pair', 'ruling R1, state.md, by contrast: a surrogate pair is one character; an ignored member holding it changes nothing', 'case', NC, 200,
        ok[:-1] + ',"note":"\\ud83d\\ude00"}', yes(state='counts'))
    add('ans-case-status-201', A7 + ': "confirmed when its status is 200" - 201 with a confirmed body is "anything else"', 'case', NC, 201, ok, no())
    for st, row in [(400, 'refused-for-good'), (401, 'refused-for-good'), (403, 'refused-for-good'), (413, 'refused-for-good'),
                    (404, '404'), (409, '409'), (410, '410'), (500, 'anything-else'), (503, 'anything-else')]:
        add('ans-case-status-%d' % st, '§7 the table "What C3 does with an answer": %d' % st, 'case', NC, st, '{"ok":false}', no(row))
    add('ans-case-no-answer', '§7 the table: "no answer" is "anything else"', 'case', NC, None, None, no())
    RA = '§7: "C3 takes a delay from it when it is an integer from 0 to 86400; in every other case (no such header, a date, anything else) the delay is 3600 seconds"'
    for nm, hv, d in [('120', '120', 120), ('0', '0', 0), ('86400', '86400', 86400), ('86401', '86401', 3600),
                      ('absent', None, 3600), ('http-date', 'Wed, 21 Oct 2026 07:28:00 GMT', 3600), ('negative', '-5', 3600),
                      ('fraction', '1.5', 3600), ('empty', '', 3600), ('letters', 'soon', 3600)]:
        add('ans-case-429-retry-after-' + nm, RA + ' - Retry-After ' + repr(hv), 'case', NC, 429,
            '{"ok":false}', no('429', d), headers={} if hv is None else {'Retry-After': hv})
    RA4 = RA + '; ruling R4, state.md: "after spaces and tabs at both ends are removed, digits only (leading zeros allowed), value 0 to 86400; anything else - a sign, a fraction, a date, more than one value - gives 3600"'
    for nm, hv, d in [('r4-leading-zero', '0120', 120), ('r4-spaces', ' 120 ', 120), ('r4-tabs', '\t120\t', 120),
                      ('r4-spaces-and-tabs', ' \t120 \t', 120), ('r4-leading-zero-max', '086400', 86400),
                      ('r4-zeros', '000', 0), ('r4-plus', '+120', 3600), ('r4-two-values', '120, 30', 3600),
                      ('r4-inner-space', '1 20', 3600), ('r4-blank', ' \t ', 3600), ('r4-past-u64', '18446744073709551616', 3600)]:
        add('ans-case-429-retry-after-' + nm, RA4 + ' - Retry-After ' + repr(hv), 'case', NC, 429,
            '{"ok":false}', no('429', d), headers={'Retry-After': hv})
    add('ans-forget-429', RA + ' - a forget', 'forget', NF, 429, '', no('429', 30), headers={'Retry-After': '30'})
    add('ans-link-429-absent', RA + ' - a link, no header', 'link', NL, 429, '', no('429', 3600), headers={})

    okf = '{"ok":true,"ack":"' + NF + '","deleted":0}'
    add('ans-forget-0', A7 + ': forget - "deleted, an integer of 0 or more"', 'forget', NF, 200, okf, yes(deleted=0))
    add('ans-forget-7', A7 + ': forget - deleted 7', 'forget', NF, 200, okf.replace(':0}', ':7}'), yes(deleted=7))
    for nm, b in [('negative', okf.replace(':0}', ':-1}')), ('string', okf.replace(':0}', ':"0"}')),
                  ('fraction', okf.replace(':0}', ':1.5}')), ('null', okf.replace(':0}', ':null}')),
                  ('true', okf.replace(':0}', ':true}')), ('missing', '{"ok":true,"ack":"' + NF + '"}'),
                  ('state-instead', '{"ok":true,"ack":"' + NF + '","state":"counts"}')]:
        add('ans-forget-deleted-' + nm, A7 + ': forget - "deleted, an integer of 0 or more" - ' + nm.replace('-', ' '), 'forget', NF, 200, b, no())
    R4I = A7 + ': forget - "deleted, an integer of 0 or more"; ruling R4, state.md: "a JSON number written as in a payload: decimal digits, no sign, no fraction, no exponent, no leading zero, value at most 2^64-1"'
    for nm, num in [('1.0', '1.0'), ('1e0', '1e0'), ('minus-zero', '-0'), ('leading-zero', '01'), ('plus', '+1'),
                    ('2-64', '18446744073709551616'), ('20-nines', '99999999999999999999'), ('0.0', '0.0'), ('0e0', '0e0')]:
        add('ans-forget-r4-deleted-' + nm, R4I + ' - deleted spelled ' + num + ': not confirmed', 'forget', NF, 200,
            okf.replace(':0}', ':' + num + '}'), no())
    add('ans-forget-r4-deleted-max', R4I + ' - deleted 18446744073709551615 (2^64-1): confirmed', 'forget', NF, 200,
        okf.replace(':0}', ':18446744073709551615}'), yes(deleted=18446744073709551615))
    add('ans-forget-ack-of-case', A7 + ': forget - ack names another message', 'forget', NF, 200, okf.replace(NF, NC), no())
    add('ans-forget-status-410', '§7 the table: a 410 to a forget (its column: as "anything else"; "H2 never answers it")', 'forget', NF, 410, '', no('410'))

    URL = 'https://hub.example/confirm'
    okl = '{"ok":true,"ack":"' + NL + '","code":"ABCD-2345","url":"' + URL + '","expires_in":600}'
    R3A = ('; ruling R3 (revised), state.md: the hub never sends expires_in 0 (until is the last second in time, the time left is'
           ' until - now + 1: 600 at the issue, 1 at until); the vector pins what C3 does with the value it gets')
    add('ans-link-600', A7 + ': link - code, url (a string), expires_in 1 to 600' + R3A, 'link', NL, 200, okl,
        yes(code='ABCD-2345', url=URL, expires_in=600))
    add('ans-link-1', A7 + ': link - expires_in 1; a code of every allowed kind of character' + R3A, 'link', NL, 200,
        okl.replace('ABCD-2345', 'HJKN-PZ98').replace(':600}', ':1}'), yes(code='HJKN-PZ98', url=URL, expires_in=1))
    CODE = '§7 "The code": "Eight characters of A-Z without I and O and of 2-9, written as two groups of four with a hyphen"'
    for nm, b in [('expires-0', okl.replace(':600}', ':0}')), ('expires-601', okl.replace(':600}', ':601}')),
                  ('expires-string', okl.replace(':600}', ':"600"}')), ('expires-missing', okl.replace(',"expires_in":600', '')),
                  ('expires-negative', okl.replace(':600}', ':-1}'))]:
        add('ans-link-' + nm, A7 + ': link - "expires_in (an integer from 1 to 600)" - ' + nm.replace('-', ' ')
            + (R3A if nm in ('expires-0', 'expires-601') else ''), 'link', NL, 200, b, no())
    for nm, num in [('600.0', '600.0'), ('6e2', '6e2'), ('leading-zero', '0600'), ('plus', '+600'), ('1.0', '1.0')]:
        add('ans-link-r4-expires-' + nm, A7 + ': link - expires_in; ruling R4, state.md: an integer is spelled as in a payload - ' + num + ': not confirmed',
            'link', NL, 200, okl.replace(':600}', ':' + num + '}'), no())
    for nm, c in [('lower-case', 'abcd-2345'), ('no-hyphen', 'ABCD2345'), ('nine', 'ABCD-23456'), ('seven', 'ABCD-234'),
                  ('zero', 'ABCD-2340'), ('one', 'ABCD-2341'), ('letter-i', 'ABCI-2345'), ('letter-o', 'ABCO-2345'),
                  ('hyphen-moved', 'ABC-D2345'), ('space', 'ABCD 2345')]:
        add('ans-link-code-' + nm, CODE + ' - ' + repr(c), 'link', NL, 200, okl.replace('ABCD-2345', c), no())
    for nm, b in [('code-missing', okl.replace('"code":"ABCD-2345",', '')), ('code-number', okl.replace('"ABCD-2345"', '12345678')),
                  ('url-missing', okl.replace(',"url":"' + URL + '"', '')), ('url-number', okl.replace('"' + URL + '"', '1'))]:
        add('ans-link-' + nm, A7 + ': link - ' + nm.replace('-', ' '), 'link', NL, 200, b, no())
    add('ans-link-status-409', '§7 the table: 409 to a link ("already confirmed")', 'link', NL, 409, '', no('409'))
    add('ans-link-status-404', '§7 the table: 404 to a link (no GitHub confirmation offered, E4)', 'link', NL, 404, '', no('404'))

    for st in ['pending', 'confirmed', 'gone']:
        add('ans-link-status-' + st, A7 + ': link_status - "state, one of pending, confirmed, gone"', 'link_status', NS, 200,
            '{"ok":true,"ack":"' + NS + '","state":"' + st + '"}', yes(state=st))
    add('ans-link-status-state-counts', A7 + ': link_status - a state of a case message', 'link_status', NS, 200,
        '{"ok":true,"ack":"' + NS + '","state":"counts"}', no())
    add('ans-link-status-state-missing', A7 + ': link_status - no state', 'link_status', NS, 200, '{"ok":true,"ack":"' + NS + '"}', no())
    add('ans-link-status-ack-of-link', A7 + ': link_status - ack of the link (another payload)', 'link_status', NS, 200,
        '{"ok":true,"ack":"' + NL + '","state":"pending"}', no())

    add('ans-unlink', A7 + ': unlink - "nothing more"', 'unlink', NU, 200, '{"ok":true,"ack":"' + NU + '"}', yes())
    add('ans-unlink-extra', A7 + ': unlink - other members are ignored', 'unlink', NU, 200,
        '{"ok":true,"ack":"' + NU + '","state":"gone"}', yes())
    add('ans-unlink-ok-false', A7 + ': unlink - ok false', 'unlink', NU, 200, '{"ok":false,"ack":"' + NU + '"}', no())
    add('ans-unlink-dup-ack', E11 + ' - unlink, ack twice', 'unlink', NU, 200, '{"ok":true,"ack":"' + NU + '","ack":"' + NU + '"}', no())
    return {'about': 'Hub answers as C3 sees them and what section 7 makes of them. See README.md.', 'vectors': V}


# =================================================================================== merge.json

def tk(i):
    return '%016x' % i


ta, tb, tc, td, te = tk(1), tk(2), tk(3), tk(4), tk(5)
O1 = {'units': 1, 'players': '{"m":"model-a","proven":[1],"lost":[],"lower":[]},{"m":"model-b","proven":[],"lost":[],"lower":[]}'}
O2 = {'units': 1, 'players': '{"m":"model-a","proven":[],"lost":[],"lower":[]},{"m":"model-b","proven":[1],"lost":[],"lower":[]}'}
E0 = {'units': 0, 'players': ''}
NOTHING, DISPUTED = 'nothing', 'disputed'


def one(o):
    return {'one': o}


def cs(U, Vn, Cv):
    return {'U': list(U), 'V': Vn, 'C': Cv}


OVER = {'over': True}


def msg(S, N, o):
    return {'S': list(S), 'N': N, 'o': o}


def over_msg(N):
    return {'over': True, 'N': N}


def build_merge():
    V = []
    M6 = '§6 the merge'

    def add(name, why, before, message, after, state, limit=1024):
        V.append({'name': name, 'why': why, 'limit': limit, 'before': before, 'message': message,
                  'after': after, 'state': state, 'counts': state == 'counts'})

    add('merge-new-case-counts', M6 + ' 2 into an absent case (U={}, V=0, C=nothing): S=U\' and N=V\' give one(o); 3: it counts, o has players',
        None, msg([ta, tb], 1, O1), cs([ta, tb], 1, one(O1)), 'counts')
    add('merge-new-case-empty', M6 + ' 3: one(o) with the empty outcome does not count - state empty (G4 "empty")',
        None, msg([ta, tb], 1, E0), cs([ta, tb], 1, one(E0)), 'empty')
    add('merge-new-case-over', M6 + ' 1: "the message says over: the case is over"',
        None, over_msg(1), OVER, 'over')
    add('merge-join-neither-exact', M6 + ' 2: U\'=U∪S grows, the old C is dropped and S is not U\': nothing (G4 "incomplete")',
        cs([ta, tb], 1, one(O1)), msg([tb, tc], 1, O1), cs([ta, tb, tc], 1, NOTHING), 'incomplete')
    add('merge-superset-takes-over', M6 + ' 2: S = U\' with N = V\': one(o) of the larger set; the old outcome is dropped since U\' != U',
        cs([ta, tb], 1, one(O1)), msg([ta, tb, tc], 1, O2), cs([ta, tb, tc], 1, one(O2)), 'counts')
    add('merge-subset-never-counts', 'G4: "A message whose token set is a strict subset of U ... never counts again" - onto nothing',
        cs([ta, tb, tc], 1, NOTHING), msg([ta, tb], 1, O1), cs([ta, tb, tc], 1, NOTHING), 'incomplete')
    add('merge-subset-after-exact', 'G4: a strict subset after the exact message changes nothing',
        cs([ta, tb, tc], 1, one(O2)), msg([ta, tb], 1, O1), cs([ta, tb, tc], 1, one(O2)), 'counts')
    add('merge-lower-rules-never-counts', 'G4: "or whose rules number is below V, never counts again" - same tokens, lower number',
        cs([ta, tb], 2, one(O1)), msg([ta, tb], 1, O2), cs([ta, tb], 2, one(O1)), 'counts')
    add('merge-lower-rules-onto-nothing', 'G4: a lower rules number does not fill an incomplete case',
        cs([ta, tb], 2, NOTHING), msg([ta, tb], 1, O1), cs([ta, tb], 2, NOTHING), 'incomplete')
    add('merge-higher-rules-takes-over', M6 + ' 2: V\' = max(V, N) rises, the old C is dropped; S = U\' and N = V\': one(o)',
        cs([ta, tb], 1, one(O1)), msg([ta, tb], 2, O2), cs([ta, tb], 2, one(O2)), 'counts')
    add('merge-higher-rules-fewer-tokens', M6 + ' 2: a higher number with a strict subset: V rises, nothing is exact at U, V',
        cs([ta, tb, tc], 1, one(O1)), msg([ta, tb], 2, O1), cs([ta, tb, tc], 2, NOTHING), 'incomplete')
    add('merge-more-tokens-lower-rules', M6 + ' 2: more tokens at a lower number: U grows, V stays, nothing is exact',
        cs([ta, tb], 2, one(O1)), msg([ta, tb, tc], 1, O1), cs([ta, tb, tc], 2, NOTHING), 'incomplete')
    add('merge-equal-same-outcome', M6 + ' 2: equal tokens and number, the same outcome: one(o) ⊔ one(o) = one(o)',
        cs([ta, tb], 1, one(O1)), msg([ta, tb], 1, O1), cs([ta, tb], 1, one(O1)), 'counts')
    add('merge-equal-other-outcome', M6 + ' 2: one(o) ⊔ one(p) = disputed for o != p ("Two sent outcomes are the same when <U> and <PL> are the same bytes")',
        cs([ta, tb], 1, one(O1)), msg([ta, tb], 1, O2), cs([ta, tb], 1, DISPUTED), 'disputed')
    add('merge-equal-empty-against-players', M6 + ' 2: the empty outcome and one with players at U, V: disputed',
        cs([ta, tb], 1, one(O1)), msg([ta, tb], 1, E0), cs([ta, tb], 1, DISPUTED), 'disputed')
    add('merge-disputed-stays', M6 + ' 2: disputed ⊔ x = disputed',
        cs([ta, tb], 1, DISPUTED), msg([ta, tb], 1, O1), cs([ta, tb], 1, DISPUTED), 'disputed')
    add('merge-disputed-cleared-by-tokens', M6 + ' 2: a larger U drops the old C (disputed too); the new exact message alone decides',
        cs([ta, tb], 1, DISPUTED), msg([ta, tb, tc], 1, O1), cs([ta, tb, tc], 1, one(O1)), 'counts')
    add('merge-disputed-cleared-by-rules', M6 + ' 2: a higher V drops the old C; one(empty) - state empty',
        cs([ta, tb], 1, DISPUTED), msg([ta, tb], 2, E0), cs([ta, tb], 2, one(E0)), 'empty')
    add('merge-over-by-message', M6 + ' 1: the message says over',
        cs([ta, tb], 1, one(O1)), over_msg(1), OVER, 'over')
    add('merge-over-by-message-lower-rules', '"Not promised" 11: "once an accepted message said over - under any rules number - the case never counts"',
        cs([ta, tb], 2, one(O1)), over_msg(1), OVER, 'over')
    add('merge-over-stays-over', M6 + ' 1: "the case is over ... (it keeps no tokens and never counts; only a forget removes it)"',
        OVER, msg([ta, tb], 1, O1), OVER, 'over')
    add('merge-over-stays-over-higher-rules', M6 + ' 1: over stays over under a higher rules number',
        OVER, msg([ta], 5, O1), OVER, 'over')
    add('merge-over-over', M6 + ' 1: over and an over message', OVER, over_msg(1), OVER, 'over')
    add('merge-size-at-limit-small', M6 + ' 1: "U ∪ S has more than <limit> tokens" - with the limit 4, a union of exactly 4 is not over',
        cs([ta, tb, tc], 1, one(O1)), msg([ta, tb, tc, td], 1, O1), cs([ta, tb, tc, td], 1, one(O1)), 'counts', limit=4)
    add('merge-size-past-limit-small', M6 + ' 1: with the limit 4, a union of 5 is over',
        cs([ta, tb, tc], 1, one(O1)), msg([tc, td, te], 1, O1), OVER, 'over', limit=4)
    add('merge-size-new-case-past-limit-small', M6 + ' 1: with the limit 4, a new case whose message alone has 5 tokens is over',
        None, msg([ta, tb, tc, td, te], 1, O1), OVER, 'over', limit=4)
    big = [tk(i) for i in range(1, 1001)]
    add('merge-size-1024', M6 + ' 1 at the production limit 1024: a union of exactly 1024 tokens is not over',
        cs(big, 1, one(O1)), msg([tk(i) for i in range(1000, 1025)], 1, O1), cs([tk(i) for i in range(1, 1025)], 1, NOTHING), 'incomplete')
    add('merge-size-1025', M6 + ' 1 at the production limit 1024: a union of 1025 tokens is over',
        cs(big, 1, one(O1)), msg([tk(i) for i in range(1000, 1026)], 1, O1), OVER, 'over')

    SEQ = []

    def seq(name, why, messages, after, state, limit=1024):
        SEQ.append({'name': name, 'why': why, 'limit': limit, 'messages': messages, 'after': after,
                    'state': state, 'counts': state == 'counts'})

    G3 = 'G3: "the merged state the hub holds is a function of the SET of case messages it accepted ... order, repeats and timing change nothing"'
    seq('merge-set-superset-wins', G3 + ' - the one message with exactly U at V decides',
        [msg([ta, tb], 1, O1), msg([ta, tb, tc], 1, O2), msg([ta], 1, O1)], cs([ta, tb, tc], 1, one(O2)), 'counts')
    seq('merge-set-old-dispute-forgotten', G3 + ' - two outcomes at a smaller set do not matter once one message has exactly U at V',
        [msg([ta, tb], 1, O1), msg([ta, tb], 1, O2), msg([ta, tb, tc], 1, O1)], cs([ta, tb, tc], 1, one(O1)), 'counts')
    seq('merge-set-disputed-at-v', G3 + ' - two outcomes with exactly U at V: disputed',
        [msg([ta, tb], 1, O1), msg([ta, tb], 2, O2), msg([ta, tb], 2, O1)], cs([ta, tb], 2, DISPUTED), 'disputed')
    seq('merge-set-over-anywhere', G3 + ' - "the case counts if and only if no accepted message said over"',
        [msg([ta, tb], 1, O1), over_msg(1), msg([ta, tb, tc], 2, O1)], OVER, 'over')
    seq('merge-set-size-anywhere', G3 + ' with §6 1 and the limit 4: the union of all is 5, so some step is over whatever the order',
        [msg([ta, tb], 1, O1), msg([tc, td], 1, O1), msg([te], 1, O1)], OVER, 'over', limit=4)
    seq('merge-set-repeats', G3 + ' - repeats change nothing; the empty outcome at U, V: empty',
        [msg([ta, tb, tc], 1, E0), msg([ta, tb, tc], 1, E0), msg([ta, tb], 1, O1)], cs([ta, tb, tc], 1, one(E0)), 'empty')
    seq('merge-set-incomplete', G3 + ' - "incomplete (no message has exactly U at V)"',
        [msg([ta, tb], 1, O1), msg([tb, tc], 1, O1)], cs([ta, tb, tc], 1, NOTHING), 'incomplete')
    return {'about': 'The merge of section 6, step by step and as a set function (G3). See README.md.',
            'outcomes': {'O1': O1, 'O2': O2, 'empty': E0}, 'vectors': V, 'sequences': SEQ}


# ===================================================================================== hub.json

T0 = calendar.timegm((2026, 12, 15, 12, 0, 0))   # 2026-12-15T12:00:00Z, mid-month
T1 = calendar.timegm((2027, 1, 15, 12, 0, 0))    # 2027-01-15T12:00:00Z, mid-month
VA, VB, VC = KEY_A.voter, KEY_B.voter, KEY_C.voter
C1, C2, C3 = 'c1' * 16, 'c2' * 16, 'c3' * 16
X1, X2, X3, Y1 = '11' * 16, '22' * 16, '33' * 16, '44' * 16
K1, K2, K3 = 'ABCD-2345', 'EFGH-6789', 'JKLM-NPQR'
ACCT1, ACCT2 = 'github-account-1', 'github-account-2'


def live(account='none', cases=None):
    return {'state': 'live', 'account': account, 'cases': cases or {}}


def retired():
    return {'state': 'retired'}


def pend(x, code, until):
    return {'pending': {'nonce': x, 'code': code, 'until': until}}


def conf(acct, x):
    return {'confirmed': {'account': acct, 'nonce': x}}


def stored(U, Vn, Cv, month):
    return {'U': list(U), 'V': Vn, 'C': Cv, 'month': month}


def stored_over(month):
    return {'over': True, 'month': month}


def H(**kw):
    """hstate with voter ids as given in the dict (keys VA/VB/VC by name)."""
    names = {'A': VA, 'B': VB, 'C': VC}
    return {'voters': {names[k]: v for k, v in kw.items()}}


def pc(C, toks, N, o):
    return P_case(C, N, toks, o['units'], []) if not o['players'] else (
        '{"v":2,"kind":"case","case":"' + C + '","rules":' + str(N) + ',"seen":['
        + ','.join('"' + t + '"' for t in toks) + '],"units":' + str(o['units']) + ',"players":[' + o['players'] + ']}')


def build_hub():
    SEQ = []

    def seq(name, why, steps, params=None, initial=None):
        p = {'accepted_rules': ACCEPTED_RULES, 'case_cap': 100, 'account_secret': True}
        p.update(params or {})
        SEQ.append({'name': name, 'why': why, 'params': p, 'initial': initial or {'voters': {}}, 'steps': steps})

    def rq(at, voter, P, expect, after, **inject):
        d = {'at': at, 'request': {'voter': voter, 'payload': P}}
        if inject:
            d['inject'] = inject
        d['expect'] = expect
        d['after'] = after
        return d

    def ok(P, **m):
        b = {'ok': True, 'ack': sha(P)}
        b.update(m)
        return {'status': 200, 'body': b}

    def st(code):
        return {'status': code}

    def confirm(at, typed, acct, expect, after):
        return {'at': at, 'confirm': {'typed': typed, 'account': acct}, 'expect': expect, 'after': after}

    def sweep(at, after):
        return {'at': at, 'sweep': True, 'after': after}

    YES = lambda v: {'confirm': 'confirmed', 'voter': v}
    NO = {'confirm': 'no such code'}
    M12, M01 = '2026-12', '2027-01'

    p_ab_o1 = pc(C1, [ta, tb], 1, O1)
    p_abc_e = pc(C1, [ta, tb, tc], 1, E0)
    p_abc_o2_r2 = pc(C1, [ta, tb, tc], 2, O2)
    seq('hub-h1-merge-and-month', 'H1 unknown -> live, then the merge of §6; G2: the hub keeps "the month it first stored the case"', [
        rq(T0, VA, p_ab_o1, ok(p_ab_o1, state='counts'), H(A=live(cases={C1: stored([ta, tb], 1, one(O1), M12)}))),
        rq(T0 + 60, VA, p_ab_o1, ok(p_ab_o1, state='counts'), H(A=live(cases={C1: stored([ta, tb], 1, one(O1), M12)}))),
        rq(T0 + 120, VA, p_abc_e, ok(p_abc_e, state='empty'), H(A=live(cases={C1: stored([ta, tb, tc], 1, one(E0), M12)}))),
        rq(T0 + 180, VA, p_ab_o1, ok(p_ab_o1, state='empty'), H(A=live(cases={C1: stored([ta, tb, tc], 1, one(E0), M12)}))),
        rq(T1, VA, P_over(C2, 1), ok(P_over(C2, 1), state='over'),
           H(A=live(cases={C1: stored([ta, tb, tc], 1, one(E0), M12), C2: stored_over(M01)}))),
        rq(T1 + 60, VA, p_abc_o2_r2, ok(p_abc_o2_r2, state='counts'),
           H(A=live(cases={C1: stored([ta, tb, tc], 2, one(O2), M12), C2: stored_over(M01)}))),
    ])
    seq('hub-h1-unknown-over', 'H1 unknown with the over form: live, the case is over', [
        rq(T0, VA, P_over(C1, 1), ok(P_over(C1, 1), state='over'), H(A=live(cases={C1: stored_over(M12)}))),
    ])
    seq('hub-new-voter-cap', 'H1/H3 "cap of new voters: 429"; H2 "no cap refuses a forget"; then H1 retired: 410', [
        rq(T0, VB, p_ab_o1, st(429), H(), new_voters_full=True),
        rq(T0 + 1, VB, P_link(Y1), st(429), H(), new_voters_full=True, code=K1),
        rq(T0 + 2, VB, P_FORGET, ok(P_FORGET, deleted=0), H(B=retired()), new_voters_full=True),
        rq(T0 + 3, VB, p_ab_o1, st(410), H(B=retired())),
        rq(T0 + 4, VB, P_FORGET, ok(P_FORGET, deleted=0), H(B=retired())),
    ])
    p_c3 = pc(C3, [ta], 1, O1)
    p_c2_ab = pc(C2, [ta, tb], 1, O1)
    p_c1_abc = pc(C1, [ta, tb, tc], 1, O2)
    seq('hub-case-cap', '§6: "A NEW case over the voter\'s cap of cases is refused (403) and nothing is stored; a message for a stored case is never refused by that cap. The cap counts every stored case of the voter, whatever its state."', [
        rq(T0, VA, p_ab_o1, ok(p_ab_o1, state='counts'), H(A=live(cases={C1: stored([ta, tb], 1, one(O1), M12)}))),
        rq(T0 + 10, VA, P_over(C2, 1), ok(P_over(C2, 1), state='over'),
           H(A=live(cases={C1: stored([ta, tb], 1, one(O1), M12), C2: stored_over(M12)}))),
        rq(T0 + 20, VA, p_c3, st(403), H(A=live(cases={C1: stored([ta, tb], 1, one(O1), M12), C2: stored_over(M12)}))),
        rq(T0 + 30, VA, p_c2_ab, ok(p_c2_ab, state='over'),
           H(A=live(cases={C1: stored([ta, tb], 1, one(O1), M12), C2: stored_over(M12)}))),
        rq(T0 + 40, VA, p_c1_abc, ok(p_c1_abc, state='counts'),
           H(A=live(cases={C1: stored([ta, tb, tc], 1, one(O2), M12), C2: stored_over(M12)}))),
        rq(T0 + 50, VA, P_FORGET, ok(P_FORGET, deleted=2), H(A=retired())),
        rq(T0 + 60, VA, p_c3, st(410), H(A=retired())),
    ], params={'case_cap': 2})
    seq('hub-h2-and-after', 'H2 live: "deletes its cases, account and pending code; becomes retired; 200, deleted: n"; G6: every other request after it: 410, a forget again: 200, deleted 0; H6 for a retired voter: "no such code"', [
        rq(T0, VA, p_ab_o1, ok(p_ab_o1, state='counts'), H(A=live(cases={C1: stored([ta, tb], 1, one(O1), M12)}))),
        rq(T0 + 10, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600),
           H(A=live(pend(X1, K1, T0 + 609), {C1: stored([ta, tb], 1, one(O1), M12)})), code=K1),
        confirm(T0 + 20, K1, ACCT1, YES(VA), H(A=live(conf(ACCT1, X1), {C1: stored([ta, tb], 1, one(O1), M12)}))),
        rq(T0 + 30, VA, P_FORGET, ok(P_FORGET, deleted=1), H(A=retired())),
        rq(T0 + 40, VA, p_ab_o1, st(410), H(A=retired())),
        rq(T0 + 41, VA, P_link(X2), st(410), H(A=retired()), code=K2),
        rq(T0 + 42, VA, P_status(X1), st(410), H(A=retired())),
        rq(T0 + 43, VA, P_UNLINK, st(410), H(A=retired())),
        rq(T0 + 44, VA, P_FORGET, ok(P_FORGET, deleted=0), H(A=retired())),
        confirm(T0 + 45, K1, ACCT2, NO, H(A=retired())),
    ])
    seq('hub-h2-unknown', 'H2 unknown: "becomes retired; 200, deleted: 0"; then H3 retired: 410', [
        rq(T0, VC, P_FORGET, ok(P_FORGET, deleted=0), H(C=retired())),
        rq(T0 + 1, VC, P_link(X1), st(410), H(C=retired()), code=K1),
    ])
    seq('hub-h2-pending-attempt', 'H2 live with a pending attempt: the attempt goes with it, the code is "no such code" after', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), H(A=live(pend(X1, K1, T0 + 599))), code=K1),
        rq(T0 + 10, VA, P_FORGET, ok(P_FORGET, deleted=0), H(A=retired())),
        confirm(T0 + 20, K1, ACCT1, NO, H(A=retired())),
    ])
    # ruling R3 (revised), state.md ("two cheap readings of the crate"): an attempt issued at t has until = t + 599
    # (the last second in time), in time is now <= until, a repeated link answers expires_in = until - now + 1
    R3R = 'ruling R3 (revised), state.md: until is the last second in time, the issue second + 599; in time is now <= until; the time left (expires_in) is until - now + 1'
    A0 = H(A=live(pend(X1, K1, T0 + 599)))
    seq('hub-github-rows', 'H3, H4, H5, H6 for one voter: link, the same code again with the time left (' + R3R + ': 500 at T0 + 100), status, a typed code "without regard to case and the hyphen", 409, unlink', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 100, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=500), A0, code=K2),
        rq(T0 + 200, VA, P_status(X1), ok(P_status(X1), state='pending'), A0),
        rq(T0 + 210, VA, P_status(X2), ok(P_status(X2), state='gone'), A0),
        confirm(T0 + 300, 'abcd2345', ACCT1, YES(VA), H(A=live(conf(ACCT1, X1)))),
        rq(T0 + 310, VA, P_status(X1), ok(P_status(X1), state='confirmed'), H(A=live(conf(ACCT1, X1)))),
        rq(T0 + 320, VA, P_status(X2), ok(P_status(X2), state='gone'), H(A=live(conf(ACCT1, X1)))),
        rq(T0 + 330, VA, P_link(X3), st(409), H(A=live(conf(ACCT1, X1))), code=K2),
        confirm(T0 + 340, K1, ACCT2, NO, H(A=live(conf(ACCT1, X1)))),
        rq(T0 + 350, VA, P_UNLINK, ok(P_UNLINK), H(A=live())),
        rq(T0 + 360, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live())),
        rq(T0 + 370, VA, P_UNLINK, ok(P_UNLINK), H(A=live())),
    ])
    seq('hub-github-unknown', 'H4 unknown: "200, gone"; H5 unknown: "200" - neither makes the voter live; H6 for a code nobody holds: "no such code"', [
        rq(T0, VB, P_status(Y1), ok(P_status(Y1), state='gone'), H()),
        rq(T0 + 1, VB, P_UNLINK, ok(P_UNLINK), H()),
        confirm(T0 + 2, K1, ACCT1, NO, H()),
    ])
    seq('hub-h3-other-nonce', 'H3 "pending otherwise: pending(x, a new code), the old code is dead" - another nonce in time', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 10, VA, P_link(X2), ok(P_link(X2), code=K2, expires_in=600), H(A=live(pend(X2, K2, T0 + 609))), code=K2),
        confirm(T0 + 20, K1, ACCT1, NO, H(A=live(pend(X2, K2, T0 + 609)))),
        rq(T0 + 30, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live(pend(X2, K2, T0 + 609)))),
        confirm(T0 + 40, K2, ACCT1, YES(VA), H(A=live(conf(ACCT1, X2)))),
    ])
    seq('hub-expiry-boundary', '(E3) "run out - past until by the hub\'s clock"; ' + R3R + ': at until (T0 + 599) the attempt is in time (H4 pending, the sweep keeps it); at until + 1 H6 does not confirm and the attempt stays stored until the voter\'s next verified request, which removes it before the row (H4: gone)', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 599, VA, P_status(X1), ok(P_status(X1), state='pending'), A0),
        sweep(T0 + 599, A0),
        confirm(T0 + 600, K1, ACCT1, NO, A0),
        rq(T0 + 600, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live())),
    ])
    seq('hub-h6-at-until', 'H6: "in time" at the second until itself (run out is "past until"); ' + R3R + ': the code issued at T0 confirms at T0 + 599', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        confirm(T0 + 599, K1, ACCT1, YES(VA), H(A=live(conf(ACCT1, X1)))),
    ])
    p_c2_new = pc(C2, [ta], 1, O1)
    st_a = {C1: stored([ta, tb], 1, one(O1), M12)}
    seq('hub-e3-403-code-again', '(E3) a run-out attempt is removed at the voter\'s next verified request "before the row and before any cap, also when the request is then refused" (403 here); its code is free again ("a value is free again once no stored attempt holds it") and, issued to another voter, confirms that voter (H6, "Not promised" 12)', [
        rq(T0, VA, p_ab_o1, ok(p_ab_o1, state='counts'), H(A=live(cases=st_a))),
        rq(T0 + 10, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), H(A=live(pend(X1, K1, T0 + 609), st_a)), code=K1),
        rq(T0 + 700, VA, p_c2_new, st(403), H(A=live(cases=st_a))),
        rq(T0 + 800, VB, P_link(Y1), ok(P_link(Y1), code=K1, expires_in=600),
           H(A=live(cases=st_a), B=live(pend(Y1, K1, T0 + 1399))), code=K1),
        confirm(T0 + 810, 'ABCD-2345', ACCT2, YES(VB), H(A=live(cases=st_a), B=live(conf(ACCT2, Y1)))),
    ], params={'case_cap': 1})
    p_r9 = pc(C1, [ta, tb], 9, O1)
    seq('hub-e3-400-rules', '(E3) and "Not promised" 8: a message with a rules number the hub does not accept "changes nothing at the hub but the removal of an attempt that had run out"', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 600, VA, p_r9, st(400), H(A=live())),
    ])
    seq('hub-e3-400-malformed', '(E3): the removal happens for a request "whose signature verified ... also when the request is then refused" - here by the payload check (400)', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 600, VA, '{"v":2,"kind":"forget","x":1}', st(400), H(A=live())),
    ])
    seq('hub-e3-then-link-same-nonce', '(E3) removed before the row: a link with the same nonce after the run-out (until + 1, ' + R3R + ') finds none and gets a new code (H3 none)', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 600, VA, P_link(X1), ok(P_link(X1), code=K2, expires_in=600), H(A=live(pend(X1, K2, T0 + 1199))), code=K2),
        confirm(T0 + 610, K1, ACCT1, NO, H(A=live(pend(X1, K2, T0 + 1199)))),
    ])
    st_b = {C1: stored([ta, tb], 1, one(O1), M12)}
    seq('hub-e3-other-voter-and-sweep', '(E3): only a request of THAT voter removes its attempt; the sweep removes it too ("or in its sweep"); then the code is free again', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 700, VB, p_ab_o1, ok(p_ab_o1, state='counts'), H(A=live(pend(X1, K1, T0 + 599)), B=live(cases=st_b))),
        confirm(T0 + 701, K1, ACCT1, NO, H(A=live(pend(X1, K1, T0 + 599)), B=live(cases=st_b))),
        sweep(T0 + 86400, H(A=live(), B=live(cases=st_b))),
        rq(T0 + 86410, VB, P_link(Y1), ok(P_link(Y1), code=K1, expires_in=600),
           H(A=live(), B=live(pend(Y1, K1, T0 + 87009), st_b)), code=K1),
    ])
    seq('hub-e4-no-account-secret', '(E4) "A hub that has no account secret answers every link with 404 before any row and changes nothing"', [
        rq(T0, VA, P_link(X1), st(404), H(), code=K1),
        rq(T0 + 10, VA, p_ab_o1, ok(p_ab_o1, state='counts'), H(A=live(cases=st_a))),
        rq(T0 + 20, VA, P_link(X1), st(404), H(A=live(cases=st_a)), code=K1),
        rq(T0 + 30, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live(cases=st_a))),
        rq(T0 + 40, VA, P_UNLINK, ok(P_UNLINK), H(A=live(cases=st_a))),
    ], params={'account_secret': False})
    seq('hub-h1-unknown-refused-payload', '§6 "Before any row: ... the payload and the rules number are checked": an unknown voter whose message has a rules number the hub does not accept stays unknown', [
        rq(T0, VB, p_r9, st(400), H()),
    ])

    # ---- the rulings below the text (`.collab/votes-b/state.md`, "rulings below the text")
    R2 = 'ruling R2, state.md: '
    seq('hub-r2-rate-limit', '§6 "the hub may answer any request 429 by a rate limit per address; it keeps nothing for that"; '
        + R2 + '"A rate-limit 429 is decided first, before the body is read: it changes nothing" - a run-out attempt of the sender stays stored (and stays dead: H6 does not confirm it); the sender\'s next request that is read removes it (E3)', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 600, VA, p_ab_o1, st(429), A0, rate_limited=True),
        confirm(T0 + 601, K1, ACCT1, NO, A0),
        rq(T0 + 602, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live())),
    ])
    seq('hub-r2-400-frees-code', '(E3) "a request of that voter whose signature verified ... also when the request is then refused"; '
        + R2 + 'a payload refused with 400 after the signature verified removes the run-out attempt; its value is free ("a value is free again once no stored attempt holds it") and confirms the voter it is issued to next', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 600, VA, '{"v":2,"kind":"forget","x":1}', st(400), H(A=live())),
        rq(T0 + 601, VB, P_link(Y1), ok(P_link(Y1), code=K1, expires_in=600), H(A=live(), B=live(pend(Y1, K1, T0 + 1200))), codes=[K1]),
        confirm(T0 + 602, K1, ACCT2, YES(VB), H(A=live(), B=live(conf(ACCT2, Y1)))),
    ])
    init_e4 = H(A=live(pend(X1, K1, T0 + 599), st_a))
    seq('hub-r2-e4-removes-run-out', '(E4) "changes nothing" with (E3); ' + R2
        + 'E4\'s "changes nothing" is read as exclusion 8 reads it, "nothing but that removal": a link to a hub without the account secret from a voter whose attempt has run out gets 404 and the attempt is removed; the voter\'s cases stay', [
        rq(T0 + 600, VA, P_link(X2), st(404), H(A=live(cases=st_a)), code=K2),
    ], params={'account_secret': False}, initial=init_e4)
    seq('hub-r2-e4-keeps-in-time', '(E4) "answers every link with 404 before any row and changes nothing"; ' + R2
        + 'an attempt still in time is not touched (' + R3R + ': in time up to T0 + 599)', [
        rq(T0 + 100, VA, P_link(X2), st(404), init_e4, code=K2),
        rq(T0 + 599, VA, P_link(X1), st(404), init_e4, code=K2),
    ], params={'account_secret': False}, initial=init_e4)
    seq('hub-e4-unknown-voter-new-voters-full', '(E4) "A hub that has no account secret answers every link with 404 before any row and changes nothing" - the cap of new voters (H3 unknown: 429) is a row, so an unknown voter gets 404, not 429, and stays unknown; state.md ("two cheap readings of the crate"): "link of an unknown voter to a hub without the account secret while new voters are full is 404, not 429 (E4 comes before any row)"', [
        rq(T0, VC, P_link(X3), st(404), H(), new_voters_full=True, code=K1),
    ], params={'account_secret': False})

    R3 = R3R + ' ("run out" is "past until", E3; the hub never answers expires_in 0)'
    seq('hub-r3-at-until', R3 + ' - with until = T0 + 599: at until - 1 a repeated link with the same nonce gets the same code with expires_in 2, at until with expires_in 1; at until link_status says pending and H6 confirms', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 598, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=2), A0, code=K2),
        rq(T0 + 599, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=1), A0, code=K2),
        rq(T0 + 599, VA, P_status(X1), ok(P_status(X1), state='pending'), A0),
        confirm(T0 + 599, K1, ACCT1, YES(VA), H(A=live(conf(ACCT1, X1)))),
    ])
    seq('hub-r3-until-minus-one-to-plus-one', R3 + '; state.md: "a repeated link at until - 1, until, until + 1 answers 2, 1, then a new code with 600" - one sequence over the three seconds; at until + 1 H6 says no such code (the attempt stays stored, H6 is no request of the voter), link_status says gone (E3 removal), and a link with the same nonce gets a new code with 600 (H3 none)', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 598, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=2), A0, code=K2),
        rq(T0 + 599, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=1), A0, code=K2),
        rq(T0 + 599, VA, P_status(X1), ok(P_status(X1), state='pending'), A0),
        confirm(T0 + 600, K1, ACCT1, NO, A0),
        rq(T0 + 600, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live())),
        rq(T0 + 600, VA, P_link(X1), ok(P_link(X1), code=K2, expires_in=600), H(A=live(pend(X1, K2, T0 + 1199))), code=K2),
    ])
    seq('hub-r3-past-until-link', R3 + ' - at until + 1 (T0 + 600) the attempt has run out: a repeated link with the same nonce finds none (E3 removal before the row) and gets a NEW code with expires_in 600 and until T0 + 1199', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 600, VA, P_link(X1), ok(P_link(X1), code=K2, expires_in=600), H(A=live(pend(X1, K2, T0 + 1199))), code=K2),
    ])
    seq('hub-r3-past-until-status', R3 + ' - at until + 1 (T0 + 600) link_status says gone', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 600, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live())),
    ])
    seq('hub-r3-past-until-confirm', R3 + ' - at until + 1 (T0 + 600) H6 does not confirm ("no such code"); the attempt stays stored (H6 is no request of the voter)', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        confirm(T0 + 600, K1, ACCT1, NO, A0),
    ])

    R10 = ('ruling R10, state.md ("the acceptor\'s decision pass on the crate"): the rows are functions of the clock value they are given'
           ' and of nothing else about time; the time left a link answers is min(until - now + 1, 600) and the stored until is not moved;'
           ' what a row answers for an older sample is what the function gives')
    seq('hub-r10-link-before-issue', '§7 "expires_in (an integer from 1 to 600: seconds left)"; ' + R10 + ' - the attempt is issued at T0 (until T0 + 599); a repeated link with the same nonce at T0 - 1 (the clock went back by one second) gets the same code with expires_in 600, not 601, and at T0 - 1000 with 600 again; until stays T0 + 599', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 - 1, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K2),
        rq(T0 - 1000, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K2),
    ])
    seq('hub-r10-older-sample-after-request', '(E3) "the hub removes it when it next handles a request of that voter whose signature verified"; ' + R10 + ' - a link_status at until + 1 (T0 + 600) removed the run-out attempt (gone); an older sample, until (T0 + 599), in time by its value, finds nothing to revive: link_status says gone, H6 with the old code says no such code', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        rq(T0 + 600, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live())),
        rq(T0 + 599, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live())),
        confirm(T0 + 599, K1, ACCT1, NO, H(A=live())),
    ])
    seq('hub-r10-older-sample-after-sweep', '(E3) "or in its sweep"; ' + R10 + ' - the sweep at until + 1 (T0 + 600) removed the run-out attempt; an older sample, until (T0 + 599), finds nothing to revive: link_status says gone, H6 with the old code says no such code', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        sweep(T0 + 600, H(A=live())),
        rq(T0 + 599, VA, P_status(X1), ok(P_status(X1), state='gone'), H(A=live())),
        confirm(T0 + 599, K1, ACCT1, NO, H(A=live())),
    ])
    seq('hub-r10-h6-older-sample-confirms', 'H6 is no request of the voter and removes nothing; ' + R10 + ' - H6 at until + 1 (T0 + 600) says no such code and the attempt stays stored; H6 with an older sample, until (T0 + 599), confirms (the function of the clock it is given); link_status then says confirmed', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K1),
        confirm(T0 + 600, K1, ACCT1, NO, A0),
        confirm(T0 + 599, K1, ACCT1, YES(VA), H(A=live(conf(ACCT1, X1)))),
        rq(T0 + 600, VA, P_status(X1), ok(P_status(X1), state='confirmed'), H(A=live(conf(ACCT1, X1)))),
    ])
    seq('hub-r10-restart-lower-clock', R10 + ' - a restart is the same stored state with a clock that starts lower: the initial state holds an attempt issued at T0 (until T0 + 599) and the first step\'s clock is T0 - 10, below the issue second; link_status says pending and a repeated link with the same nonce gets the same code with expires_in 600 (min(610, 600)); until is not moved', [
        rq(T0 - 10, VA, P_status(X1), ok(P_status(X1), state='pending'), A0),
        rq(T0 - 10, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, code=K2),
    ], initial=A0)

    R6 = 'ruling R6, state.md: '
    TL = calendar.timegm((2026, 12, 31, 23, 59, 59))     # the last second of December 2026, UTC
    c1_dec = stored([ta, tb], 1, one(O1), M12)
    seq('hub-r6-month-utc-boundary', 'G2 "the month it first stored the case"; ' + R6 + '"the month of a stored case is the hub clock\'s month in UTC" - 2026-12-31T23:59:59Z is December, one second later is January; a later merge keeps the first month', [
        rq(TL, VA, p_ab_o1, ok(p_ab_o1, state='counts'), H(A=live(cases={C1: c1_dec}))),
        rq(TL + 1, VA, P_over(C2, 1), ok(P_over(C2, 1), state='over'), H(A=live(cases={C1: c1_dec, C2: stored_over(M01)}))),
        rq(TL + 1, VA, p_abc_e, ok(p_abc_e, state='empty'),
           H(A=live(cases={C1: stored([ta, tb, tc], 1, one(E0), M12), C2: stored_over(M01)}))),
    ])
    DRAW = ('§6 "The hub issues no value that it still holds as the pending code of any voter; a value is free again once no stored attempt holds it"; '
            + R6 + '"a candidate value is not issued while any stored attempt holds it, the one being replaced included - the hub draws again" (inject.codes: the candidates in the order drawn)')
    seq('hub-r6-redraw-own-code', DRAW + ' - the first candidate is the code of the attempt being replaced (another nonce, in time)', [
        rq(T0, VA, P_link(X1), ok(P_link(X1), code=K1, expires_in=600), A0, codes=[K1]),
        rq(T0 + 10, VA, P_link(X2), ok(P_link(X2), code=K2, expires_in=600), H(A=live(pend(X2, K2, T0 + 609))), codes=[K1, K2]),
        confirm(T0 + 20, K1, ACCT1, NO, H(A=live(pend(X2, K2, T0 + 609)))),
    ])
    seq('hub-r6-redraw-other-voter', DRAW + ' - step 2: the first candidate is another voter\'s pending code, the second is issued; step 3 (A replaces its attempt by another nonce): the first candidate is B\'s code, the second A\'s own code being replaced, the third is issued', [
        rq(T0, VB, P_link(Y1), ok(P_link(Y1), code=K1, expires_in=600), H(B=live(pend(Y1, K1, T0 + 599))), codes=[K1]),
        rq(T0 + 5, VA, P_link(X1), ok(P_link(X1), code=K2, expires_in=600),
           H(A=live(pend(X1, K2, T0 + 604)), B=live(pend(Y1, K1, T0 + 599))), codes=[K1, K2]),
        rq(T0 + 10, VA, P_link(X2), ok(P_link(X2), code=K3, expires_in=600),
           H(A=live(pend(X2, K3, T0 + 609)), B=live(pend(Y1, K1, T0 + 599))), codes=[K1, K2, K3]),
    ])
    seq('hub-r6-redraw-run-out-stored', DRAW + ' - an attempt that has run out but is still stored holds its value; once its voter\'s next request removed it (E3) the value is issued', [
        rq(T0, VB, P_link(Y1), ok(P_link(Y1), code=K1, expires_in=600), H(B=live(pend(Y1, K1, T0 + 599))), codes=[K1]),
        rq(T0 + 700, VA, P_link(X1), ok(P_link(X1), code=K2, expires_in=600),
           H(A=live(pend(X1, K2, T0 + 1299)), B=live(pend(Y1, K1, T0 + 599))), codes=[K1, K2]),
        rq(T0 + 710, VB, P_status(Y1), ok(P_status(Y1), state='gone'), H(A=live(pend(X1, K2, T0 + 1299)), B=live())),
        rq(T0 + 720, VC, P_link(X3), ok(P_link(X3), code=K1, expires_in=600),
           H(A=live(pend(X1, K2, T0 + 1299)), B=live(), C=live(pend(X3, K1, T0 + 1319))), codes=[K1]),
    ])
    return {'about': 'Sequences through the hub\'s rows H1-H6 of section 6. See README.md.',
            'clock': {'T0': T0, 'T0_utc': '2026-12-15T12:00:00Z', 'T1': T1, 'T1_utc': '2027-01-15T12:00:00Z',
                      'TL': calendar.timegm((2026, 12, 31, 23, 59, 59)), 'TL_utc': '2026-12-31T23:59:59Z'},
            'voters': {'A': VA, 'B': VB, 'C': VC},
            'outcomes': {'O1': O1, 'O2': O2, 'empty': E0},
            'vectors': SEQ}


# ================================================================================== ledger.json

TASK = 'arena-fixture'
COORD = {'provider': 'openai', 'model': 'gpt-6.3-astra', 'engine': 'codex', 'host': 'codex', 'host_by': 'markers',
         'source': 'explicit', 'in_roster': True, 'unresolved': None}
JUDGE = 'gpt-6.3-astra'
CASE_M = {'purpose': 'diff-review', 'brief_sha256': 'a1' * 32, 'tree_sha256': 'b2' * 32, 'base_commit': 'c3' * 20,
          'diff': {'sha256': 'd4' * 32}}
CID1 = '1a1a1a1a-0000-4000-8000-000000000001'
CID2 = '2b2b2b2b-0000-4000-8000-000000000002'
CID3 = '3c3c3c3c-0000-4000-8000-000000000003'
CID3B = '39393939-0000-4000-8000-000000000009'
REV = {
    'glm': {'provider': 'zai', 'model': 'glm-5.4', 'engine': 'zcode', 'provider_config': {'engine': 'zcode'}},
    'grok': {'provider': 'xai', 'model': 'grok-4.7', 'engine': 'grok', 'provider_config': {'engine': 'grok'}},
    'mistral': {'provider': 'mistral', 'model': 'mistral-large-4', 'engine': 'vibe', 'provider_config': {'engine': 'vibe'}},
}


def entry(cid, n, reviewer, ids, verdict, finished, arena=True, **over):
    e = {'n': n, 'when': finished, 'purpose': CASE_M['purpose'], 'consult_id': cid, 'reviewer': reviewer,
         'coordinator': COORD, 'brief_sha256': CASE_M['brief_sha256'], 'tree_sha256': CASE_M['tree_sha256'],
         'base_commit': CASE_M['base_commit'], 'diff': dict(CASE_M['diff']), 'structured': True, 'verdict': verdict,
         'finding_ids': ids, 'brief_changed_during_review': False, 'tree_changed_during_review': False,
         'telemetry': 'on', 'finished_at': finished}
    e.update(over)
    if arena is True:
        e['arena'] = KEY_A.mark(cid)
    elif isinstance(arena, str):
        e['arena'] = arena
    return e


def ev_create(when):
    return {'when': when, 'status': 'proposed', 'by': 'codex-consult', 'note': '', 'evidence': '',
            'base_commit': '', 'tree_sha256': '', 'by_model': ''}


def ev_judge(when, sev, evidence, status='proposed'):
    return {'when': when, 'status': status, 'by': 'coordinator', 'note': 'severity judged: ' + sev, 'evidence': evidence,
            'base_commit': '', 'tree_sha256': '', 'by_model': JUDGE, 'severity': sev}


def ev_reject(when, note, evidence):
    return {'when': when, 'status': 'rejected', 'by': 'coordinator', 'note': note, 'evidence': evidence,
            'base_commit': '', 'tree_sha256': '', 'by_model': JUDGE}


def ev_link(when, to, status='proposed'):
    return {'when': when, 'status': status, 'by': 'coordinator', 'note': 'same problem as ' + to, 'evidence': '',
            'base_commit': '', 'tree_sha256': '', 'by_model': JUDGE, 'same_as': to}


def judged(sev, evidence, when):
    return {'severity': sev, 'evidence': evidence, 'when': when, 'by_model': JUDGE, 'base_commit': '', 'tree_sha256': ''}


def finding(fid, sev, status, claim, history, same_as=None, judged_=None):
    f = {'id': fid, 'status': status, 'severity': sev, 'claim': claim, 'history': history}
    if same_as is not None:
        f['same_as'] = same_as
    if judged_ is not None:
        f['judged'] = judged_
    return f


def t(m):
    return '2026-12-19T10:%02d:00+01:00' % m


def main_records():
    entries = [
        entry(CID1, 1, REV['glm'], ['F01-1', 'F01-2'], 'HOLD', t(0)),
        entry(CID2, 2, REV['grok'], ['F02-1', 'F02-2'], 'HOLD', t(2)),
        entry(CID3, 3, REV['mistral'], ['F03-1'], 'ACCEPT', t(4)),
    ]
    findings = [
        finding('F01-1', 'major', 'proposed', 'the cache is never invalidated',
                [ev_create(t(0)), ev_judge(t(10), 'major', 'ran the failing test')],
                judged_=judged('major', 'ran the failing test', t(10))),
        finding('F01-2', 'blocker', 'rejected', 'the migration deletes the table',
                [ev_create(t(0)), ev_reject(t(11), 'the path does not exist', 'ls showed no such file')]),
        finding('F02-1', 'major', 'proposed', 'stale entries are served', [ev_create(t(2)), ev_link(t(12), 'F01-1')],
                same_as='F01-1'),
        finding('F02-2', 'minor', 'proposed', 'two writers race on the index',
                [ev_create(t(2)), ev_judge(t(13), 'major', 'reproduced the race')],
                judged_=judged('major', 'reproduced the race', t(13))),
        finding('F03-1', 'note', 'proposed', 'the migration looks risky', [ev_create(t(4)), ev_link(t(14), 'F01-2')],
                same_as='F01-2'),
    ]
    return entries, findings


PL_MAIN = ('{"m":"glm-5-4","proven":[1],"lost":[2],"lower":[]},{"m":"grok-4-7","proven":[1,3],"lost":[],"lower":[]},'
           '{"m":"mistral-large-4","proven":[],"lost":[],"lower":[2]}')


def p_main(name3='mistral-large-4', key3='mistral-large-4', cid3=CID3):
    """The stage-1 result of the main fixture (hand-worked, see the 'why' of ledger-main)."""
    return {
        'players': [
            {'name': 'glm-5.4', 'key': 'glm-5-4', 'n': 1, 'consult_id': CID1, 'proven': ['F01-1'], 'refuted': ['F01-2'], 'named_lower': []},
            {'name': 'grok-4.7', 'key': 'grok-4-7', 'n': 2, 'consult_id': CID2, 'proven': ['F01-1', 'F02-2'], 'refuted': [], 'named_lower': []},
            {'name': name3, 'key': key3, 'n': 3, 'consult_id': cid3, 'proven': [], 'refuted': [], 'named_lower': ['F01-2']},
        ],
        'left_out': [],
        'units': ['F01-1', 'F01-2', 'F02-2'],
        'vote': {'units': 3, 'players': [
            {'key': 'glm-5-4', 'proven': [1], 'lost': [2], 'lower': []},
            {'key': 'grok-4-7', 'proven': [1, 3], 'lost': [], 'lower': []},
            {'key': key3, 'proven': [], 'lost': [], 'lower': [2]},
        ]},
    }


def evidence_bytes(key, digest, replies, findings_used):
    out_r = []
    toks = []
    for e in replies:
        model, marked, text = reply_text(key, e)
        tok = key.token(digest, text)
        toks.append(tok)
        out_r.append({'consult_id': e['consult_id'], 'model': model, 'marked': marked, 'text_hex': text.hex(), 'token': tok})
    out_f = []
    for f in findings_used:
        text = finding_text(f)
        tok = key.token(digest, text)
        toks.append(tok)
        evs = []
        for k, et in event_texts(f):
            tt = key.token(digest, et)
            toks.append(tt)
            evs.append({'k': k, 'text_hex': et.hex(), 'token': tt})
        out_f.append({'id': f['id'], 'text_hex': text.hex(), 'token': tok, 'events': evs})
    assert len(set(toks)) == len(toks)
    return {'replies': out_r, 'findings': out_f}, sorted(toks)


def build_ledger():
    A = KEY_A
    digest = case_digest(TASK, CASE_M['purpose'], CASE_M['brief_sha256'], CASE_M['tree_sha256'], CASE_M['base_commit'],
                         CASE_M['diff']['sha256'])
    C = A.case_id(digest)
    FX = []

    def fixture(name, why, entries, findings, replies_order, used_ids, flags, keys, stage1, names, outcome):
        """replies_order: consult ids of the case's replies in (n, consult_id) order; used_ids: the findings of
        the evidence; flags: mine/whole/contested/decided; outcome: None when no snapshot is made."""
        by_cid = {e['consult_id']: e for e in entries}
        fmap = {f['id']: f for f in findings}
        evid, toks = evidence_bytes(A, digest, [by_cid[c] for c in replies_order], [fmap[i] for i in used_ids])
        exp = {'digest': digest, 'case': C, 'replies': replies_order, 'findings_used': used_ids}
        exp.update(flags)
        exp['player_keys'] = keys
        exp['stage1'] = stage1
        exp['names'] = names
        exp['evidence'] = evid
        exp['seen'] = toks
        if outcome is None:
            exp['outcome'] = None
            exp['snapshot'] = None
        else:
            exp['outcome'] = outcome
            P = P_case(C, 1, toks, outcome['units'], []) if not outcome['players'] else (
                '{"v":2,"kind":"case","case":"' + C + '","rules":1,"seen":[' + ','.join('"' + x + '"' for x in toks)
                + '],"units":' + str(outcome['units']) + ',"players":[' + outcome['players'] + ']}')
            assert body_len(P) <= 32768 and len(toks) <= 1024
            exp['snapshot'] = {'payload': P, 'name': sha(P), 'sig': A.sign(P), 'body': c3_body(A, P)}
        FX.append({'name': name, 'why': why, 'task': TASK,
                   'sessions_json': {'task_id': TASK, 'cwd': '', 'codex': {'tool': 'c3', 'consults': entries}},
                   'findings_json': {'task_id': TASK, 'findings': findings},
                   'expect': exp})

    ALL3 = [CID1, CID2, CID3]
    USED5 = ['F01-1', 'F01-2', 'F02-1', 'F02-2', 'F03-1']
    YES4 = {'mine': True, 'whole': True, 'contested': True, 'decided': True}
    KEYS3 = ['glm-5-4', 'grok-4-7', 'mistral-large-4']
    NAMES3 = {CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'mistral-large-4'}
    OUT_MAIN = {'units': 3, 'players': PL_MAIN}

    en, fi = main_records()
    fixture('ledger-main',
            '§1 a case that is mine, whole, contested and decided; the sent outcome is case_vote with every player named by its key (E9 names from the build\'s tables: zcode->zai glm-5.4, grok->xai grok-4.7, vibe->mistral mistral-large-4). '
            'Stage 1 by hand: F02-1 links to F01-1, F03-1 to F01-2; F01-1 judged major (proven), F02-2 claimed minor judged major (proven), F01-2 rejected with evidence and by_model (refuted). '
            'glm named F01-1 (proven) and F01-2 as blocker (refuted claim); grok named F01-1 through F02-1 and F02-2 (both proven); mistral named F01-2 through F03-1 as a note (named lower). '
            'Units in canonical-id order: 1=F01-1, 2=F01-2, 3=F02-2. Nobody is left out: the coordinator and the judge are gpt-6.3-astra (another lab). §8: 3 replies, 5 findings, 10 events = 18 tokens.',
            en, fi, ALL3, USED5, YES4, KEYS3, p_main(), NAMES3, OUT_MAIN)

    en, fi = main_records()
    del en[2]['arena']
    fixture('ledger-not-whole',
            '§1 "whole when all do": the third reply carries no mark, so the case is mine but not whole - the sent outcome is the empty one (0, []); its reply token changes (B(marked) = 0)',
            en, fi, ALL3, USED5, {'mine': True, 'whole': False, 'contested': True, 'decided': True}, KEYS3, p_main(), NAMES3,
            {'units': 0, 'players': ''})

    en, fi = main_records()
    en[2]['tree_changed_during_review'] = True
    fixture('ledger-ineligible-reply',
            '§1 "case: the eligible replies of one task": the third reply\'s tree changed during the review, so it is no reply of the case; F03-1 is used by no reply of the case (14 tokens). The two replies left are whole; glm and grok keep their lists, units 1=F01-1, 2=F01-2, 3=F02-2',
            en, fi, [CID1, CID2], ['F01-1', 'F01-2', 'F02-1', 'F02-2'], YES4, ['glm-5-4', 'grok-4-7'],
            {'players': p_main()['players'][:2], 'left_out': [], 'units': ['F01-1', 'F01-2', 'F02-2'],
             'vote': {'units': 3, 'players': p_main()['vote']['players'][:2]}},
            {CID1: 'glm-5.4', CID2: 'grok-4.7'},
            {'units': 3, 'players': '{"m":"glm-5-4","proven":[1],"lost":[2],"lower":[]},{"m":"grok-4-7","proven":[1,3],"lost":[],"lower":[]}'})

    en, fi = main_records()
    en[2]['reviewer'] = {'provider': 'anthropic', 'model': 'sonnet', 'engine': 'claude', 'provider_config': {'engine': 'claude'}}
    fixture('ledger-e9-alias',
            '§1 (E9): the third reply ran "sonnet" on the claude engine and nothing resolved it (no engine_run); the build\'s table gives the token "sonnet", an alias (claude::is_alias, ruling R6, state.md) - with ruling R5, state.md: an alias resolved nowhere has no name, so the sent outcome is the empty one. Stage 1 itself still has a vote (sonnet named F01-2 lower); it is not sent',
            en, fi, ALL3, USED5, YES4, ['glm-5-4', 'grok-4-7', 'sonnet'], p_main('sonnet', 'sonnet'),
            {CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'sonnet'}, {'units': 0, 'players': ''})

    en, fi = main_records()
    en[2]['reviewer'] = {'provider': 'anthropic', 'model': 'sonnet', 'engine': 'claude', 'provider_config': {'engine': 'claude'}}
    en[2]['engine_run'] = {'model_resolved': 'claude-sonnet-5-5'}
    pm = p_main()
    son = {'name': 'claude-sonnet-5-5', 'key': 'claude-sonnet-5-5', 'n': 3, 'consult_id': CID3, 'proven': [], 'refuted': [], 'named_lower': ['F01-2']}
    fixture('ledger-r5-resolved-alias',
            '§1 (E9) "the token the build\'s own tables give for the reply\'s ledger entry with that model"; ruling R5, state.md: "that model" is §8\'s model, the resolved one first, put in the place of reviewer.model - the reply ran the alias "sonnet", which engine_run.model_resolved resolved to claude-sonnet-5-5 (on the anthropic list, no alias): its name is claude-sonnet-5-5, its key claude-sonnet-5-5, and the outcome has players. '
            'Players in name order: claude-sonnet-5-5 (F01-2 through F03-1, a note: lower), glm-5.4, grok-4.7; units 1=F01-1, 2=F01-2, 3=F02-2; in the payload "claude-sonnet-5-5" < "glm-5-4" < "grok-4-7"',
            en, fi, ALL3, USED5, YES4, ['claude-sonnet-5-5', 'glm-5-4', 'grok-4-7'],
            {'players': [son, pm['players'][0], pm['players'][1]], 'left_out': [], 'units': ['F01-1', 'F01-2', 'F02-2'],
             'vote': {'units': 3, 'players': [{'key': 'claude-sonnet-5-5', 'proven': [], 'lost': [], 'lower': [2]},
                                              pm['vote']['players'][0], pm['vote']['players'][1]]}},
            {CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'claude-sonnet-5-5'},
            {'units': 3, 'players': '{"m":"claude-sonnet-5-5","proven":[],"lost":[],"lower":[2]},'
                                    '{"m":"glm-5-4","proven":[1],"lost":[2],"lower":[]},{"m":"grok-4-7","proven":[1,3],"lost":[],"lower":[]}'})

    en, fi = main_records()
    en[2]['arena'] = ' ' + KEY_A.mark(CID3) + '\t'
    fixture('ledger-r6-mark-padded',
            '§8 "marked - the entry\'s arena equals the mark of the key" and "A string is the value ... with white space at both ends removed"; ruling R6, state.md: "compared with the mark after section 8\'s trimming" - a mark with a space before and a tab after is the mark: whole, the same tokens and payload as ledger-main',
            en, fi, ALL3, USED5, YES4, KEYS3, p_main(), NAMES3, OUT_MAIN)

    en, fi = main_records()
    assert KEY_A.mark(CID3) != KEY_A.mark(CID3).upper()
    en[2]['arena'] = KEY_A.mark(CID3).upper()
    fixture('ledger-r6-mark-upper',
            '§1 "Hex is lowercase everywhere"; ruling R6, state.md: "byte for byte, no case folding" - the third reply\'s mark in upper case is not the mark: the case is mine but not whole, the sent outcome is the empty one (its reply token as in ledger-not-whole)',
            en, fi, ALL3, USED5, {'mine': True, 'whole': False, 'contested': True, 'decided': True}, KEYS3, p_main(), NAMES3,
            {'units': 0, 'players': ''})

    en, fi = main_records()
    en[2]['reviewer'] = dict(REV['mistral'], model='mistral-large-5')
    fixture('ledger-e9-other-model',
            '§1 (E9): "mistral-large-5" is not on the build\'s closed list of the mistral class ("a published or downloaded list of models takes no part"): the token is "other", so the sent outcome is the empty one',
            en, fi, ALL3, USED5, YES4, ['glm-5-4', 'grok-4-7', 'mistral-large-5'], p_main('mistral-large-5', 'mistral-large-5'),
            {CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'other'}, {'units': 0, 'players': ''})

    en, fi = main_records()
    en[2]['reviewer'] = dict(REV['mistral'], engine='example-cli', provider_config={'engine': 'example-cli'})
    fixture('ledger-e9-other-engine',
            '§1 (E9): an engine the build\'s tables do not know gives no vendor class, so reviewer_class names the model "other" and the sent outcome is the empty one. The engine is in no canonical text: the tokens equal those of ledger-main while the outcome differs (two such copies would be "disputed", §6)',
            en, fi, ALL3, USED5, YES4, KEYS3, p_main(),
            {CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'other'}, {'units': 0, 'players': ''})

    en, fi = main_records()
    en.append(entry(CID3B, 3, REV['mistral'], ['F03-2'], 'HOLD', t(5)))
    fi.append(finding('F03-2', 'major', 'proposed', 'the lock is taken twice',
                      [ev_create(t(5)), ev_judge(t(15), 'major', 'deadlock reproduced')],
                      judged_=judged('major', 'deadlock reproduced', t(15))))
    fixture('ledger-e2-tied-n',
            '§1 (E2): "Replies of a case are taken in the order of (n, consult_id)": two replies of mistral-large-4 with n 3 (copies joined); the one written later in the file has the smaller consult_id (3939... < 3c3c...) and is the first reply of that player, so its F03-2 (claimed major, judged major) counts and F03-1 does not. Units 1=F01-1, 2=F01-2, 3=F02-2, 4=F03-2. Both replies and both findings are evidence (22 tokens)',
            en, fi, [CID1, CID2, CID3B, CID3], ['F01-1', 'F01-2', 'F02-1', 'F02-2', 'F03-1', 'F03-2'], YES4, KEYS3,
            {'players': [
                p_main()['players'][0], p_main()['players'][1],
                {'name': 'mistral-large-4', 'key': 'mistral-large-4', 'n': 3, 'consult_id': CID3B, 'proven': ['F03-2'], 'refuted': [], 'named_lower': []}],
             'left_out': [], 'units': ['F01-1', 'F01-2', 'F02-2', 'F03-2'],
             'vote': {'units': 4, 'players': [
                 {'key': 'glm-5-4', 'proven': [1], 'lost': [2], 'lower': []},
                 {'key': 'grok-4-7', 'proven': [1, 3], 'lost': [], 'lower': []},
                 {'key': 'mistral-large-4', 'proven': [4], 'lost': [], 'lower': []}]}},
            {CID1: 'glm-5.4', CID2: 'grok-4.7', CID3B: 'mistral-large-4', CID3: 'mistral-large-4'},
            {'units': 4, 'players': '{"m":"glm-5-4","proven":[1],"lost":[2],"lower":[]},{"m":"grok-4-7","proven":[1,3],"lost":[],"lower":[]},'
                                    '{"m":"mistral-large-4","proven":[4],"lost":[],"lower":[]}'})

    en, fi = main_records()
    en[1]['reviewer'] = dict(REV['glm'], model='GLM-5.4')
    en[2]['reviewer'] = dict(REV['glm'], model='glm-5-4')
    fixture('ledger-e8-one-key',
            '§1 (E8) "contested when its eligible replies have at least two different player keys": glm-5.4, GLM-5.4 and glm-5-4 are one player key (glm-5-4: case folded, "." read as "-"), so the case is not contested and no snapshot is made (G1, C2)',
            en, fi, ALL3, USED5, {'mine': True, 'whole': True, 'contested': False, 'decided': True}, ['glm-5-4'],
            None, None, None)

    en, fi = main_records()
    en[1]['reviewer'] = {'provider': 'openai', 'model': JUDGE, 'engine': 'codex', 'provider_config': {'builtin': 'openai'}}
    en[2]['reviewer'] = {'provider': 'openai', 'model': JUDGE, 'engine': 'codex', 'provider_config': {'builtin': 'openai'}}
    fixture('ledger-e8-left-out',
            '§1 (E8) contested counts player keys "before any player is left out": the second and third replies ran gpt-6.3-astra, the coordinator\'s and judge\'s model, which stage 1 leaves out; two keys remain (glm-5-4, gpt-6-3-astra), so the case is contested and a snapshot is made - stage 1 has one player, no case and no vote, so the sent outcome is the empty one',
            en, fi, ALL3, USED5, YES4, ['glm-5-4', 'gpt-6-3-astra'],
            {'players': [p_main()['players'][0]], 'left_out': ['gpt-6.3-astra'], 'units': [], 'vote': None},
            {CID1: 'glm-5.4', CID2: 'gpt-6.3-astra', CID3: 'gpt-6.3-astra'}, {'units': 0, 'players': ''})

    en, fi = main_records()
    for e in en:
        e['arena'] = KEY_B.mark(e['consult_id'])
    fixture('ledger-not-mine',
            '§1 "mine when at least one of its replies carries the current key\'s mark": every reply carries the mark of key B, so under key A the case is not mine and no snapshot is made (G1)',
            en, fi, ALL3, USED5, {'mine': False, 'whole': False, 'contested': True, 'decided': True}, KEYS3,
            None, None, None)

    en, _ = main_records()
    fi = [finding('F01-1', 'major', 'proposed', 'the cache is never invalidated', [ev_create(t(0))]),
          finding('F01-2', 'blocker', 'proposed', 'the migration deletes the table', [ev_create(t(0))]),
          finding('F02-1', 'major', 'proposed', 'stale entries are served', [ev_create(t(2))]),
          finding('F02-2', 'minor', 'proposed', 'two writers race on the index', [ev_create(t(2))]),
          finding('F03-1', 'note', 'proposed', 'the migration looks risky', [ev_create(t(4))])]
    fixture('ledger-not-decided',
            '§1 "decided when its evidence holds at least one event the coordinator wrote": before any judgment, rejection or link only the creation events (by codex-consult) exist, so no snapshot is made (G1)',
            en, fi, ALL3, USED5, {'mine': True, 'whole': True, 'contested': True, 'decided': False}, KEYS3,
            None, None, None)

    return {'about': 'Ledger fixtures for the predicates of section 1, the stage-1 result and the snapshot of section 7. See README.md.',
            'key': KEY_A.about(), 'rules': 1, 'vectors': FX}


# ================================================================================ self-checks
# Everything below re-derives the hand-written results a second way. It only asserts.

class RawInt(int):
    """An integer of an answer with the spelling it was written in (ruling R4)."""


def raw_int(sx):
    r = RawInt(int(sx))
    r.text = sx
    return r


def no_lone_surrogate(x):
    """Ruling R1: a lone surrogate escape gives no character - Python keeps it as a surrogate code point."""
    if isinstance(x, str):
        if any('\ud800' <= c <= '\udfff' for c in x):
            raise ValueError('lone surrogate')
    elif isinstance(x, dict):
        for k_, v_ in x.items():
            no_lone_surrogate(k_)
            no_lone_surrogate(v_)
    elif isinstance(x, list):
        for v_ in x:
            no_lone_surrogate(v_)


def strict_json(text, raw_ints=False):
    def pairs(ps):
        keys = [k for k, _ in ps]
        if len(keys) != len(set(keys)):
            raise ValueError('duplicate member')
        return dict(ps)

    def no_const(x):
        raise ValueError('constant ' + x)
    extra = {'parse_int': raw_int, 'parse_float': lambda sx: ('not an integer', sx)} if raw_ints else {}
    obj = json.loads(text, object_pairs_hook=pairs, parse_constant=no_const, **extra)
    no_lone_surrogate(obj)
    return obj


INT = r'(?:0|[1-9][0-9]*)'
HEX = re.compile(r'[0-9a-f]+')


def parse_payload(P, accepted):
    if any(not (0x20 <= ord(ch) < 0x7f) for ch in P) or '\\' in P:
        return None
    if P in (P_FORGET, P_UNLINK):
        return {'kind': 'forget' if P == P_FORGET else 'unlink'}
    m = re.fullmatch(r'\{"v":2,"kind":"(link|link_status)","nonce":"([0-9a-f]{32})"\}', P)
    if m:
        return {'kind': m.group(1), 'nonce': m.group(2)}
    m = re.fullmatch(r'\{"v":2,"kind":"case","case":"([0-9a-f]{32})","rules":(' + INT + r'),"over":true\}', P)
    if m:
        n = int(m.group(2))
        if n < 1 or n not in accepted:
            return None
        return {'kind': 'case', 'form': 'over', 'case': m.group(1), 'rules': n}
    m = re.fullmatch(r'\{"v":2,"kind":"case","case":"([0-9a-f]{32})","rules":(' + INT + r'),"seen":\[(.*?)\],"units":(' + INT
                     + r'),"players":\[(.*)\]\}', P)
    if not m:
        return None
    n, units = int(m.group(2)), int(m.group(4))
    if n < 1 or n not in accepted:
        return None
    toks = m.group(3).split(',') if m.group(3) else []
    if not (1 <= len(toks) <= 1024) or not all(re.fullmatch(r'"[0-9a-f]{16}"', x) for x in toks):
        return None
    toks = [x[1:-1] for x in toks]
    if any(toks[i] >= toks[i + 1] for i in range(len(toks) - 1)):
        return None
    rest = m.group(5)
    players = []
    pat = re.compile(r'\{"m":"([^"]*)","proven":\[([0-9,]*)\],"lost":\[([0-9,]*)\],"lower":\[([0-9,]*)\]\}')
    while rest:
        pm = pat.match(rest)
        if not pm:
            return None
        lists = []
        for g in pm.group(2, 3, 4):
            if g == '':
                lists.append([])
                continue
            parts = g.split(',')
            if not all(re.fullmatch(INT, x) for x in parts):
                return None
            lists.append([int(x) for x in parts])
        players.append((pm.group(1), *lists))
        rest = rest[pm.end():]
        if rest:
            if not rest.startswith(','):
                return None
            rest = rest[1:]
            if not rest:
                return None
    if not players:
        if units != 0:
            return None
    else:
        if not (2 <= len(players) <= 32) or not (1 <= units <= 200):
            return None
        ms = [p[0] for p in players]
        if any(not re.fullmatch(r'[a-z0-9][a-z0-9-]{1,63}', x) for x in ms):
            return None
        if any(ms[i].encode() >= ms[i + 1].encode() for i in range(len(ms) - 1)):
            return None
        proven, refuted, pl_or_lost = set(), set(), set()
        for _, pv, lo, lw in players:
            for lst in (pv, lo, lw):
                if any(not (1 <= x <= units) for x in lst) or any(lst[i] >= lst[i + 1] for i in range(len(lst) - 1)):
                    return None
            if set(lo) & set(lw):
                return None
            proven |= set(pv)
            refuted |= set(lo) | set(lw)
            pl_or_lost |= set(pv) | set(lo)
        if proven & refuted or pl_or_lost != set(range(1, units + 1)):
            return None
    return {'kind': 'case', 'form': 'case', 'case': m.group(1), 'rules': n, 'tokens': toks, 'units': units, 'players': players}


def check_request(b, accepted):
    if len(b) > 32768:
        return {'result': 'refused', 'status': 413, 'check': 'size'}
    try:
        obj = strict_json(b.decode('utf-8'))
    except (UnicodeDecodeError, ValueError):
        return {'result': 'refused', 'status': 400, 'check': 'envelope'}
    if not isinstance(obj, dict) or set(obj) != {'key', 'payload', 'sig'} or not all(isinstance(v, str) for v in obj.values()):
        return {'result': 'refused', 'status': 400, 'check': 'envelope'}
    k, P, sg = obj['key'], obj['payload'], obj['sig']
    bad = {'result': 'refused', 'status': 401, 'check': 'signature'}
    if not re.fullmatch(r'[0-9a-f]{64}', k) or not re.fullmatch(r'[0-9a-f]{128}', sg):
        return bad
    if k == '01' + '00' * 31:          # the one weak key these vectors use
        return bad
    raw = bytes.fromhex(sg)
    if int.from_bytes(raw[32:], 'little') >= ED_L:
        return bad
    try:
        Ed25519PublicKey.from_public_bytes(bytes.fromhex(k)).verify(raw, PREFIX + P.encode('utf-8'))
    except InvalidSignature:
        return bad
    p = parse_payload(P, accepted)
    if p is None:
        return {'result': 'refused', 'status': 400, 'check': 'payload'}
    voter = hashlib.sha256(b'c3-arena-voter-v1\n' + bytes.fromhex(k)).hexdigest()[:32]
    d = {'result': 'accepted', 'kind': p['kind'], 'voter': voter, 'name': sha(P)}
    if p['kind'] == 'case':
        d['form'] = p['form']
        d['case'] = p['case']
        d['rules'] = p['rules']
        if p['form'] == 'case':
            d.update(tokens=len(p['tokens']), units=p['units'], players=len(p['players']))
    if 'nonce' in p:
        d['nonce'] = p['nonce']
    return d


def check_answer(v):
    kind, name, status = v['request']['kind'], v['request']['name'], v['status']
    rows = {400: 'refused-for-good', 401: 'refused-for-good', 403: 'refused-for-good', 413: 'refused-for-good',
            404: '404', 409: '409', 410: '410', 429: '429'}
    if status != 200:
        d = {'confirmed': False, 'row': rows.get(status, 'anything-else')}
        if status == 429:
            hv = (v.get('headers') or {}).get('Retry-After')
            hv = None if hv is None else hv.strip(' \t')
            d['delay'] = int(hv) if hv is not None and re.fullmatch(r'[0-9]+', hv) and int(hv) <= 86400 else 3600
        return d
    no = {'confirmed': False, 'row': 'anything-else'}
    try:
        obj = strict_json(body_bytes(v).decode('utf-8'), raw_ints=True)
    except (UnicodeDecodeError, ValueError):
        return no
    if not isinstance(obj, dict) or obj.get('ok') is not True or obj.get('ack') != name:
        return no
    isint = lambda x: isinstance(x, RawInt) and re.fullmatch(INT, x.text) is not None and int(x) <= 2 ** 64 - 1
    if kind == 'case':
        if obj.get('state') not in ('counts', 'empty', 'incomplete', 'disputed', 'over'):
            return no
        vals = {'state': obj['state']}
    elif kind == 'forget':
        if not isint(obj.get('deleted')) or obj['deleted'] < 0:
            return no
        vals = {'deleted': obj['deleted']}
    elif kind == 'link':
        c, u, x = obj.get('code'), obj.get('url'), obj.get('expires_in')
        if not (isinstance(c, str) and re.fullmatch(r'[A-HJ-NP-Z2-9]{4}-[A-HJ-NP-Z2-9]{4}', c)) or not isinstance(u, str) \
                or not isint(x) or not 1 <= x <= 600:
            return no
        vals = {'code': c, 'url': u, 'expires_in': x}
    elif kind == 'link_status':
        if obj.get('state') not in ('pending', 'confirmed', 'gone'):
            return no
        vals = {'state': obj['state']}
    else:
        vals = {}
    return {'confirmed': True, 'row': 'confirmed', 'values': vals}


def join(a, b):
    if a == NOTHING:
        return b
    if b == NOTHING:
        return a
    if a == DISPUTED or b == DISPUTED:
        return DISPUTED
    return a if a == b else DISPUTED


def merge_step(before, m, limit):
    if (before is not None and before.get('over')) or m.get('over'):
        return OVER
    U = set(before['U']) if before else set()
    Vn = before['V'] if before else 0
    Cv = before['C'] if before else NOTHING
    S, N = set(m['S']), m['N']
    if len(U | S) > limit:
        return OVER
    U2, V2 = U | S, max(Vn, N)
    left = Cv if (U2 == U and V2 == Vn) else NOTHING
    right = one(m['o']) if (S == U2 and N == V2) else NOTHING
    return cs(sorted(U2), V2, join(left, right))


def state_word(x):
    if x.get('over'):
        return 'over'
    c = x['C']
    if c == NOTHING:
        return 'incomplete'
    if c == DISPUTED:
        return 'disputed'
    return 'counts' if c['one']['players'] else 'empty'


def g3(messages, limit):
    if any(m.get('over') for m in messages):
        return OVER
    U = set().union(*(set(m['S']) for m in messages))
    if len(U) > limit:
        return OVER
    Vn = max(m['N'] for m in messages)
    Cv = NOTHING
    for m in messages:
        if set(m['S']) == U and m['N'] == Vn:
            Cv = join(Cv, one(m['o']))
    return cs(sorted(U), Vn, Cv)


def month_of(at):
    y, mo = __import__('time').gmtime(at)[:2]
    return '%04d-%02d' % (y, mo)


def sim_hub(params, state, step):
    S_ = copy.deepcopy(state)
    V = S_['voters']
    at = step['at']

    def pending(v):
        return v['state'] == 'live' and isinstance(v['account'], dict) and 'pending' in v['account']

    if step.get('sweep'):
        for v in V.values():
            if pending(v) and at > v['account']['pending']['until']:
                v['account'] = 'none'
        return None, S_
    if 'confirm' in step:
        norm = lambda c: c.replace('-', '').upper()
        typed = norm(step['confirm']['typed'])
        for vid, v in V.items():
            if pending(v) and norm(v['account']['pending']['code']) == typed and at <= v['account']['pending']['until']:
                v['account'] = conf(step['confirm']['account'], v['account']['pending']['nonce'])
                return {'confirm': 'confirmed', 'voter': vid}, S_
        return {'confirm': 'no such code'}, S_
    vid, P = step['request']['voter'], step['request']['payload']
    inj = step.get('inject', {})
    if inj.get('rate_limited'):
        return {'status': 429}, copy.deepcopy(state)                  # ruling R2: before the body is read
    v = V.get(vid)
    if v and pending(v) and at > v['account']['pending']['until']:
        v['account'] = 'none'                                         # (E3)
    p = parse_payload(P, params['accepted_rules'])
    if p is None:
        return {'status': 400}, S_
    kind = p['kind']
    okb = lambda **m: {'status': 200, 'body': dict({'ok': True, 'ack': sha(P)}, **m)}
    if kind == 'link' and not params['account_secret']:
        return {'status': 404}, S_                                    # (E4): nothing but the E3 removal (R2)
    stv = v['state'] if v else 'unknown'
    if stv == 'retired':
        return (okb(deleted=0) if kind == 'forget' else {'status': 410}), S_
    if kind == 'forget':
        n = len(v['cases']) if v else 0
        V[vid] = retired()
        return okb(deleted=n), S_
    if kind == 'link_status':
        if not v:
            return okb(state='gone'), S_
        a = v['account']
        if pending(v) and a['pending']['nonce'] == p['nonce'] and at <= a['pending']['until']:
            return okb(state='pending'), S_
        if isinstance(a, dict) and 'confirmed' in a and a['confirmed']['nonce'] == p['nonce']:
            return okb(state='confirmed'), S_
        return okb(state='gone'), S_
    if kind == 'unlink':
        if v:
            v['account'] = 'none'
        return okb(), S_
    if not v:
        if inj.get('new_voters_full'):
            return {'status': 429}, S_
        v = V[vid] = live()
    if kind == 'link':
        a = v['account']
        if isinstance(a, dict) and 'confirmed' in a:
            return {'status': 409}, S_
        if pending(v) and a['pending']['nonce'] == p['nonce'] and at <= a['pending']['until']:
            # R3 (revised): the time left is until - now + 1; R10: never above the lifetime, until is not moved
            return okb(code=a['pending']['code'], expires_in=min(a['pending']['until'] - at + 1, 600)), S_
        held = {w['account']['pending']['code'] for w in V.values() if pending(w)}
        code = next(c for c in (inj.get('codes') or [inj['code']]) if c not in held)   # R6: draw again
        if 'code' in inj:
            assert inj['code'] not in held, 'the injected code is still held'
        v['account'] = pend(p['nonce'], code, at + 599)                # R3 (revised): the last second in time
        return okb(code=code, expires_in=600), S_
    # a case message
    cid = p['case']
    if cid not in v['cases'] and len(v['cases']) >= params['case_cap']:
        return {'status': 403}, S_
    before = v['cases'].get(cid)
    month = before['month'] if before else month_of(at)
    m = over_msg(p['rules']) if p['form'] == 'over' else msg(p['tokens'], p['rules'],
                                                            {'units': p['units'], 'players': ','.join(
                                                                '{"m":"%s","proven":[%s],"lost":[%s],"lower":[%s]}' % (q[0], nums(q[1]), nums(q[2]), nums(q[3]))
                                                                for q in p['players'])})
    b = None if before is None else {k_: v_ for k_, v_ in before.items() if k_ != 'month'}
    after = merge_step(b, m, 1024)
    v['cases'][cid] = dict(after, month=month)
    return okb(state=state_word(after)), S_


ENGINES = ['codex', 'agy', 'muse', 'claude', 'grok', 'kimi', 'vibe', 'mcode', 'zcode', 'mimo', 'http']
CLASS_BY_ENGINE = {'zcode': 'zai', 'mimo': 'xiaomi', 'kimi': 'moonshot', 'mcode': 'minimax', 'agy': 'google',
                   'muse': 'meta', 'claude': 'anthropic', 'grok': 'xai', 'vibe': 'mistral'}
LISTS = {'zai': ['glm-5.4'], 'xai': ['grok-4.7'], 'mistral': ['mistral-large-4'], 'openai': ['gpt-6.3-astra'],
         'anthropic': ['opus', 'sonnet', 'haiku', 'fable', 'claude-sonnet-5-5']}
ALIASES = {'opus', 'sonnet', 'haiku', 'fable'}


def name_token(e, model):
    rev = e.get('reviewer') or {}
    eng = trim(rev.get('engine') or '') or 'codex'
    if eng not in ENGINES:
        return 'other'
    cls = CLASS_BY_ENGINE.get(eng) or ('openai' if (rev.get('provider_config') or {}).get('builtin') == 'openai' else None)
    if cls is None:
        return 'other'
    m = model.lower()
    return next((x for x in LISTS.get(cls, []) if x == m), 'other')


def pkey(model):
    m = trim(model).lower()
    last = m.rsplit('/', 1)[-1]
    for suf in ('-low', '-medium', '-high', '-xhigh'):
        if last.endswith(suf) and last not in ('mistral-medium', 'devstral-medium'):
            last = last[:-len(suf)]
            break
    return last.replace('.', '-').replace('_', '-')


def pname(model):
    return trim(model).lower().rsplit('/', 1)[-1]


def replay(f):
    status, sev, same = 'proposed', None, None
    for e in f['history']:
        keeps = e.get('severity') is not None or e.get('same_as') is not None
        if not keeps:
            status = e['status']
            if status == 'rejected':
                sev = None
        if e.get('severity') is not None:
            sev = None if e['severity'] == 'none' else e['severity']
        if e.get('same_as') is not None:
            same = None if e['same_as'] == 'none' else e['same_as']
    since = 0
    for i, e in enumerate(f['history']):
        keeps = e.get('severity') is not None or e.get('same_as') is not None
        if e['status'] != 'rejected' and not keeps:
            since = i + 1
    refuted = status == 'rejected' and any(
        e['status'] == 'rejected' and e.get('severity') is None and e.get('same_as') is None and trim(e.get('evidence', ''))
        and e.get('by_model') is not None for e in f['history'][since:])
    return status, sev, same, refuted


def check_ledger(fx):
    key = KEY_A
    entries = fx['sessions_json']['codex']['consults']
    findings = fx['findings_json']['findings']
    exp = fx['expect']
    fmap = {f['id']: f for f in findings}
    elig = [e for e in entries if e['structured'] and trim(e['verdict']) and not e['brief_changed_during_review']
            and not e['tree_changed_during_review'] and reply_model(e)]
    elig.sort(key=lambda e: (e['n'], trim(e['consult_id'])))
    assert [e['consult_id'] for e in elig] == exp['replies'], fx['name']
    used, todo = [], [i for e in elig for i in e['finding_ids']]
    while todo:
        i = todo.pop(0)
        if i in used or i not in fmap:
            continue
        used.append(i)
        todo += [e['same_as'] for e in fmap[i]['history'] if e.get('same_as') not in (None, 'none')]
    assert sorted(used) == exp['findings_used'], fx['name']
    mine = any(s(e.get('arena')) == key.mark(e['consult_id']) for e in elig)
    whole = all(s(e.get('arena')) == key.mark(e['consult_id']) for e in elig)
    keys = sorted({pkey(reply_model(e)) for e in elig})
    decided = any(ev['by'] == 'coordinator' for i in used for ev in fmap[i]['history'])
    assert {'mine': mine, 'whole': whole, 'contested': len(keys) >= 2, 'decided': decided} == \
        {k: exp[k] for k in ('mine', 'whole', 'contested', 'decided')}, fx['name']
    assert keys == sorted(exp['player_keys']), fx['name']
    if not (mine and len(keys) >= 2 and decided):
        assert exp['snapshot'] is None and exp['stage1'] is None, fx['name']
        return
    R = {i: replay(f) for i, f in fmap.items()}

    def canon(i):
        while R[i][2] and R[i][2] in fmap:
            i = R[i][2]
        return i
    out_keys = {pkey(x) for x in [COORD['model'], JUDGE]}
    seen, players, left = set(), [], []
    for e in elig:
        mdl = reply_model(e)
        k = pkey(mdl)
        if k in seen:
            continue
        seen.add(k)
        if k in out_keys:
            left.append(pname(mdl))
            continue
        p = {'name': pname(mdl), 'key': k, 'n': e['n'], 'consult_id': e['consult_id'], 'proven': set(), 'refuted': set(), 'named_lower': set()}
        for i in e['finding_ids']:
            c = canon(i)
            st_, sev, _, ref = R[c]
            if sev in ('major', 'blocker') and st_ != 'rejected':
                p['proven'].add(c)
            elif ref:
                (p['refuted'] if fmap[i]['severity'] in ('major', 'blocker') else p['named_lower']).add(c)
        p['named_lower'] -= p['refuted']
        players.append(p)
    players.sort(key=lambda p: (p['name'], p['n']))
    s1 = exp['stage1']
    assert [dict(p, proven=sorted(p['proven']), refuted=sorted(p['refuted']), named_lower=sorted(p['named_lower'])) for p in players] \
        == s1['players'], fx['name']
    assert left == s1['left_out'], fx['name']
    vote = None
    if len(players) >= 2:
        units = sorted({u for p in players for u in p['proven'] | p['refuted']})
        num = {u: i + 1 for i, u in enumerate(units)}
        duel = any(len(a['proven'] ^ b['proven']) or [x for x in b['refuted'] if x not in a['refuted'] | a['named_lower']]
                   or [x for x in a['refuted'] if x not in b['refuted'] | b['named_lower']] or a['proven'] & b['proven']
                   for a, b in itertools.combinations(players, 2))
        if duel:
            vote = {'units': len(units), 'players': [
                {'key': p['key'], 'proven': sorted(num[u] for u in p['proven']), 'lost': sorted(num[u] for u in p['refuted']),
                 'lower': sorted(num[u] for u in p['named_lower'] if u in num)} for p in players]}
            assert units == s1['units'], fx['name']
    assert vote == s1['vote'], fx['name']
    names = {e['consult_id']: name_token(e, reply_model(e)) for e in elig}
    assert names == exp['names'], fx['name']
    named = all(names[p['consult_id']] not in ('other', 'unknown') and names[p['consult_id']] not in ALIASES
                and re.fullmatch(r'[a-z0-9][a-z0-9-]{1,63}', pkey(names[p['consult_id']])) for p in players)
    if whole and vote and named:
        vp = sorted(vote['players'], key=lambda q: q['key'].encode())
        want = {'units': vote['units'], 'players': ','.join(
            '{"m":"%s","proven":[%s],"lost":[%s],"lower":[%s]}' % (q['key'], nums(q['proven']), nums(q['lost']), nums(q['lower'])) for q in vp)}
    else:
        want = {'units': 0, 'players': ''}
    assert exp['outcome'] == want, fx['name']


def self_check(req, ans, mer, hub, led):
    for v in req['vectors']:
        got = check_request(body_bytes(v), req['accepted_rules'])
        assert got == v['expect'], (v['name'], got, v['expect'])
    for v in ans['vectors']:
        got = check_answer(v)
        assert got == v['expect'], (v['name'], got, v['expect'])
    for v in mer['vectors']:
        got = merge_step(v['before'], v['message'], v['limit'])
        assert got == v['after'] and state_word(got) == v['state'], (v['name'], got)
    for sq in mer['sequences']:
        for perm in itertools.permutations(sq['messages']):
            x = None
            for m in perm:
                x = merge_step(x, m, sq['limit'])
            assert x == sq['after'] and state_word(x) == sq['state'], (sq['name'], perm, x)
        assert g3(sq['messages'], sq['limit']) == sq['after'], sq['name']
    for sq in hub['vectors']:
        state = sq['initial']
        for i, stp in enumerate(sq['steps']):
            ans_, state2 = sim_hub(sq['params'], state, stp)
            assert ans_ == stp.get('expect'), (sq['name'], i, ans_, stp.get('expect'))
            body = (stp.get('expect') or {}).get('body') or {}
            assert 'expires_in' not in body or 1 <= body['expires_in'] <= 600, (sq['name'], i)   # R3 (revised): never 0
            assert state2 == stp['after'], (sq['name'], i, state2, stp['after'])
            state = stp['after']
    for fx in led['vectors']:
        check_ledger(fx)
        snap = fx['expect']['snapshot']
        if snap:
            got = check_request(snap['body'].encode(), [1])
            assert got['result'] == 'accepted' and got['name'] == snap['name'], fx['name']
    names = [v['name'] for f in (req, ans, mer, hub, led) for v in f['vectors']] + [v['name'] for v in mer['sequences']]
    dup = {n for n in names if names.count(n) > 1}
    assert not dup, dup
    return len(names)


# =================================================================================== README.md

README = r'''# Test vectors - arena votes, variant B

Written from the frozen text `.collab/arena/votes-b.md` (sections 1, 6, 7, 8 and the marks E1..E11) by
`.collab/votes-b/tools/vectors.py`, which is not the crate and was written without reading it. Do not edit
these files by hand: change the generator and run

    python -X utf8 .collab/votes-b/tools/vectors.py

from the repository root (Python 3 and the `cryptography` package; no clock, no network; a second run
changes no byte). Bytes - keys, HMAC values, signatures, canonical texts, bodies, digests - are computed by
the script; every semantic result (accepted or refused and by which check, confirmed or not, a delay, a
merged state, a hub answer and state, a stage-1 result, an outcome) is a literal written by hand from the
text, and the script only asserts that a second derivation of its own agrees.

Where the text left a result open, the coordinator ruled on it ("rulings below the text", R1-R6, in
`.collab/votes-b/state.md`); a vector that rests on a ruling cites it in its `why` ("ruling R<n>, state.md")
beside the sentence of the text. R3 was later revised (section "two cheap readings of the crate" of
state.md); the vectors follow R3 (revised) and cite it as "ruling R3 (revised), state.md".

Common to every file: a JSON object with `about` and `vectors` (an array). Every vector has a `name`
(unique across all files of this directory) and a `why` (the section and sentence of the text it pins;
`§7`, `(E11)` and so on refer to `votes-b.md`). Hex is lowercase. Where a vector carries bytes:
`body` is the text when every byte is ASCII (encode it as UTF-8 to get the bytes), else `body_hex`
holds the bytes; exactly one of the two is present (`body: null` only in `answers.json`, see there).

Test keys (Ed25519, used nowhere else):

| name | seed | role |
|---|---|---|
| A | `000102...1f` | the key of `base.json`, `ledger.json` and most requests |
| B | `202122...3f` | a second voter |
| C | `404142...5f` | a third voter (`hub.json` only) |

Each key's `public_key`, `voter` (first 32 hex of `SHA-256("c3-arena-voter-v1\n" || public key)`) and
`mac` (`SHA-256("c3-arena-mac-v1\n" || seed)`) are written beside it where it is used.

## base.json

Byte for byte the file `.collab/arena/votes-b-vectors.json` that section 8 names ("examples in
votes-b-vectors.json beside this page"); its shape is its own and older than the rest:

- `seed`, `public_key`, `voter`, `mac` - key A.
- `mark` - `{consult_id, value}`: `value` = 32 hex of `HMAC(mac, "mark\n" || consult_id)`.
- `task`, `case` - the case members, `digest` (the case digest of §8) and `id` (32 hex of
  `HMAC(mac, "case\n" || digest)`).
- `entries[]` - `{what, entry, model, marked, text_hex, token}`: a ledger entry as `sessions.json` holds
  it, the model §8 reads from it, whether its `arena` equals key A's mark, its canonical text and token.
- `findings[]` - `{record, text_hex, token, events[]}`: a finding as `findings.json` holds it, its
  canonical text and token; `events[] = {k, text_hex, token}` in history order.
- `messages.{case_empty, case_with_players, case_over, forget, link}` - `{payload, name, signed_bytes_hex,
  sig, request_body, request_body_bytes}` and, for three of them, `answer_confirmed` (one body) and
  `answers_not_confirmed` (bodies), each a `200` answer to that message. `case_with_players` is a form
  example only: its outcome does not follow from the entries.

## requests.json

POST bodies and what the hub's checks of §7 ("What the hub checks, in this order") answer before any
stored state is read.

- `accepted_rules` - the rules numbers the hub accepts in these vectors: `[1, 2]`.
- `keys.A`, `keys.B` - see above.
- `checks` - the order: `size` (413), `envelope` (400), `signature` (401), `payload` (400; the rules
  number is part of it).
- `vectors[]`:
  - `name`, `why`, `body` or `body_hex` - the whole request body.
  - `expect` - either
    `{"result": "accepted", "kind", "voter", "name", ...}`: every check passes; `kind` is one of `case`,
    `forget`, `link`, `link_status`, `unlink`; `voter` the voter id of the body's key; `name` the hex
    SHA-256 of the decoded payload P. A `case` adds `form` (`case` for form 1, `over` for form 2),
    `case`, `rules`, and for form 1 `tokens` (how many), `units`, `players` (how many); `link` and
    `link_status` add `nonce`.
    Or `{"result": "refused", "status", "check"}`: the first check of the list that refuses it.
  - `encoder` (only on the limit vectors `req-limit-*` of a case) - what C3's own encoder sends for the
    same case content: `form 1` (this payload) or `form 2` (the `over` form in its place, §7 form 2).

Every payload vector (`check: payload`) is signed correctly, so only the payload check can refuse it;
every signature vector would pass the payload check. Two vectors pin the order of the checks
(`req-order-*`).

## answers.json

Hub answers as the client sees them, and what §7 ("The answers" and the table "What C3 does with an
answer") makes of them.

- `vectors[]`:
  - `request` - `{kind, name}`: the kind of the request answered and the name of its payload (what `ack`
    must equal).
  - `status` - the HTTP status, or `null` for no answer at all.
  - `headers` - present only on `429` vectors: `{}` (no `Retry-After`) or `{"Retry-After": "<value>"}`.
  - `body` / `body_hex` - the answer body; `body: null` only with `status: null`.
  - `expect`:
    - `confirmed` - true or false.
    - `row` - the row of the table in §7 the answer falls in: `confirmed`, `410`, `refused-for-good`
      (400, 401, 403, 413), `409`, `404`, `429`, `anything-else` (another status, no answer, a `200` that
      is not confirmed). What C3 then does depends on the column (the kind of request) as the table
      says; a `410` to a `forget` is "as anything else" in that column.
    - `values` (when confirmed) - the members C3 reads by kind: `state` (case message, link_status),
      `deleted` (forget), `code`, `url`, `expires_in` (link), nothing (unlink).
    - `delay` (only with `row: "429"`) - seconds C3 takes from `Retry-After` (ruling R4): spaces and tabs
      at both ends removed, then digits only (leading zeros allowed) with a value from 0 to 86400; anything
      else - absent, empty, a sign, a fraction, a date, more than one value - gives 3600.
- An integer member of an answer (`deleted`, `expires_in`) is confirmed only when it is spelled as in a
  payload - decimal digits, no sign, no fraction, no exponent, no leading zero - with a value of at most
  2^64-1 (ruling R4). A lone surrogate escape anywhere in an answer (a value or a member name) makes it
  not confirmed (ruling R1).

## merge.json

The merge of §6 as a function of (stored case, accepted case message, token limit).

- `outcomes` - the outcomes used: `O1`, `O2` (with players) and `empty`.
- A **stored case** is `null` (absent: U = {}, V = 0, C = nothing), `{"over": true}`, or
  `{"U": [tokens, ascending], "V": n, "C": c}` with `c` one of `"nothing"`, `"disputed"`,
  `{"one": outcome}`.
- An **outcome** is `{"units": U, "players": "<PL>"}` - `<PL>` exactly as the payload's bytes between
  `"players":[` and `]` (empty for the empty outcome). Two outcomes are the same when both members are
  equal (§7 "Two sent outcomes are the same when <U> and <PL> are the same bytes").
- A **message** is `{"S": [tokens], "N": rules number, "o": outcome}` or `{"over": true, "N": n}`.
- `vectors[]` - `{name, why, limit, before, message, after, state, counts}`: `limit` is the token limit
  of rule 1 (1024 in production; some vectors state 4); `after` the stored case after the merge;
  `state` the word of the answer (`counts`, `empty`, `incomplete`, `disputed`, `over`); `counts`
  whether the case counts (rule 3).
- `sequences[]` - `{name, why, limit, messages, after, state, counts}`: merging the messages one by one
  into an absent case, in EVERY order (G3), gives `after`, `state` and `counts`.

## hub.json

Short sequences through the rows H1-H6 of §6, the marks E3, E4 and the rulings R2, R3 (revised), R6,
R10. The order before the rows (ruling R2): a per-address rate limit (`429`, before the body is read,
changes nothing), then `413`, `400` (envelope), `401`; from there the request is "of that voter whose
signature verified".
A request step is one that passed the size, envelope and signature checks (unless it says
`rate_limited`): the hub function gets the voter id and the payload P and does the rest, in this order -
the (E3) removal of a run-out attempt of that voter, the payload and rules check (`400`), E4 (`404`), the
row (with its caps: `429` for a new voter, `403` for a new case). The removal stands whatever follows
(ruling R2). So "verified, payload refused" is a request step whose P is refused by the payload check.

- `clock` - `T0` (2026-12-15T12:00:00Z), `T1` (2027-01-15T12:00:00Z) and `TL` (2026-12-31T23:59:59Z) in
  seconds since 1970. The clock is whole seconds (R3 (revised)). R10 (state.md, "the acceptor's decision
  pass on the crate"): the rows are functions of the clock value a step gives them (`at`) and of nothing
  else about time. A step's `at` may be lower than an earlier step's - an older sample, or a restart (the
  same stored state with a clock that starts lower); the row answers what its function gives for that
  value. The time left a `link` answers is `min(until - at + 1, 600)`; the stored `until` is not moved.
  After a verified request or the sweep removed a run-out attempt, nothing is left for an older sample to
  revive; H6 removes nothing, so after "no such code" an older sample that is in time confirms. (The hub
  itself hands its rows a clock that does not go back while it runs; that is not part of these vectors.)
- `voters` - the voter ids of keys A, B, C.
- `vectors[]` - one sequence each:
  - `params` - `accepted_rules`, `case_cap` (the cap of stored cases per voter), `account_secret`
    (whether the hub has its account secret, E4).
  - `initial` - the hub state before the first step (empty, except in the two `hub-r2-e4-*` vectors and
    `hub-r10-restart-lower-clock`, which start with a stored attempt).
  - `steps[]` - each one of:
    - a request: `{"at", "request": {"voter", "payload"}, "inject"?, "expect", "after"}`. `inject` holds
      what the text leaves to the hub and the vector fixes:
      - `code` - the value the hub issues if this step issues a new code (it is free then);
      - `codes` - the candidate values in the order the hub draws them; it issues the first that no
        stored attempt holds, the attempt being replaced and attempts that have run out but are still
        stored included (ruling R6). (`code` is `codes` with one value.)
      - `new_voters_full` - true when the cap of new voters refuses a new voter in this step (default
        false); the cap is a row, so a `link` to a hub without the account secret is `404` first (E4);
      - `rate_limited` - true when the per-address rate limit refuses this request before its body is
        read (ruling R2): the answer is `429` and nothing changes, not even the E3 removal.
      `expect` is `{"status": n}` and, for a `200`, `"body"`: the members the answer must hold (`ok`,
      `ack`, and `state` / `deleted` / `code` and `expires_in` by kind; a link's `url` is the hub's and not
      pinned; other members are free).
    - a confirmation from the browser (H6): `{"at", "confirm": {"typed", "account"}, "expect", "after"}`;
      `expect` is `{"confirm": "confirmed", "voter": id}` or `{"confirm": "no such code"}`.
    - the hub's sweep: `{"at", "sweep": true, "after"}` - removes every attempt that has run out.
  - `after` - the whole hub state after the step.
- **Hub state**: `{"voters": {id: voter}}`; an unknown voter is absent. A voter is `{"state": "retired"}`
  or `{"state": "live", "account": a, "cases": {case id: stored case}}` where `a` is `"none"`,
  `{"pending": {"nonce", "code", "until"}}` (`until` = the last second in time: the second the code
  was issued + 599, R3 (revised)) or
  `{"confirmed": {"account", "nonce"}}` (`account` is the signed-in account as given to H6; the hub
  stores its hash - compare through the same hash). A stored case is a stored case of `merge.json` with
  `"month": "YYYY-MM"` - the UTC month of the step that first stored it (G2, ruling R6; not part of the
  merged state).
- The expiry rule is R3 (revised) (state.md, "two cheap readings of the crate"; the earlier R3 is
  withdrawn): a code issued at `t` is in time for the 600 seconds `t` to `until = t + 599`; in time is
  `at <= until`, run out is `at > until` (E3 "past until"). A repeated `link` with the same nonce is
  answered with the same code and `expires_in = min(until - at + 1, 600)` (the bound is R10) - 600 at the
  issue and at any clock below it, 2 at `until - 1`, 1 at `until`; the hub never answers `expires_in: 0`.
  At `until` `link_status` says `pending` and H6 confirms; at `until + 1` H6 says no such code,
  `link_status` says `gone`, and a `link` gets a new code with 600.

## ledger.json

Literal records of one task, the predicates of §1, the stage-1 result, the canonical texts of §8 and the
snapshot of §7, all under key A and rules number 1.

- `key` - key A; `rules` - 1.
- `vectors[]`:
  - `task` - the task folder's name (the directory entry's spelling).
  - `sessions_json`, `findings_json` - the two files as JSON (the replies are
    `sessions_json.codex.consults`).
  - `expect`:
    - `digest`, `case` - the case digest (§8) and the case id `C`.
    - `replies` - the consult ids of the case's replies (the eligible ones) in the order (`n`,
      `consult_id`) of (E2).
    - `findings_used` - the ids of the findings of the evidence, sorted.
    - `mine`, `whole`, `contested`, `decided` - the predicates of §1 under key A.
    - `player_keys` - the distinct `player_key`s of the case's replies, before any player is left out (E8).
    - `stage1` - `null` when no snapshot is made; else `players[]` (`name`, `key`, `n`, `consult_id` of
      the reply that counts, `proven`, `refuted`, `named_lower` as canonical finding ids, in the case's
      order of players), `left_out` (names), `units` (canonical ids; unit k is the k-th), `vote` (`null`
      when `case_vote` gives none; else `units` and `players[]` with `key`, `proven`, `lost`, `lower`).
    - `names` - per reply of the case, the token the build's tables give (E9) for the entry with §8's
      `model` (the resolved one first) in the place of `reviewer.model` (ruling R5); `null` when no
      snapshot is made. A name is no name when it is `other`, `unknown` or an alias (`claude::is_alias`,
      ruling R6).
    - `marked`, `mine` and `whole` compare an entry's `arena` with the mark after §8's trimming, byte for
      byte, without case folding (ruling R6).
    - `evidence` - `replies[]` (`consult_id`, `model`, `marked`, `text_hex`, `token`) and `findings[]`
      (`id`, `text_hex`, `token`, `events[]` with `k`, `text_hex`, `token`).
    - `seen` - every token of the evidence, ascending.
    - `outcome` - the sent outcome `{"units", "players"}` (as in `merge.json`), or `null` when no
      snapshot is made (not mine, not contested or not decided).
    - `snapshot` - `null`, or the message: `payload` (P), `name`, `sig` (key A), `body` (the request
      body as C3 writes it).

## Left out on purpose

Everything the first corpus left open is now pinned by a ruling (R1-R6). What stays without a vector:

- The E3 removal before a `409` (ruling R2 names it): a `409` answers a `link` of a confirmed voter, and a
  live voter's account is ONE of `none`, `pending(...)`, `confirmed(...)` (§6) - a confirmed voter holds no
  attempt, so there is nothing to remove. No state reaches it.
- A cap of cases of 0: "not a configuration the contract speaks of" (ruling R6).
'''


# ===================================================================================== main

def dump(obj):
    return json.dumps(obj, indent=1, ensure_ascii=False)


def write(path, data):
    path.parent.mkdir(parents=True, exist_ok=True)
    if not path.exists() or path.read_bytes() != data:
        path.write_bytes(data)


def main():
    base = make_base()
    base_bytes = dump(base).encode('utf-8')
    req, msgs = build_requests(base)
    ans = build_answers(msgs)
    mer = build_merge()
    hub = build_hub()
    led = build_ledger()
    n = self_check(req, ans, mer, hub, led)
    write(BASE_PATH, base_bytes)
    write(OUT / 'base.json', base_bytes)
    for fname, obj in [('requests.json', req), ('answers.json', ans), ('merge.json', mer), ('hub.json', hub), ('ledger.json', led)]:
        write(OUT / fname, (dump(obj) + '\n').encode('utf-8'))
    write(OUT / 'README.md', README.encode('utf-8'))
    print('vectors: requests %d, answers %d, merge %d + %d sequences, hub %d sequences (%d steps), ledger %d; %d names, all unique'
          % (len(req['vectors']), len(ans['vectors']), len(mer['vectors']), len(mer['sequences']), len(hub['vectors']),
             sum(len(s_['steps']) for s_ in hub['vectors']), len(led['vectors']), n))


if __name__ == '__main__':
    main()
