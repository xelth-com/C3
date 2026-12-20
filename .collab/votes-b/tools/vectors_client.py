#!/usr/bin/env python3
"""Test vectors for the C3 client of the arena votes, variant B.

Written from the frozen text `.collab/arena/votes-b.md`, the rulings R1..R37 in `.collab/votes-b/state.md` and
the page `docs/votes-client.md`, by an author who does not read the client's code. Writes
`crates/c3-votes-client/vectors/` (ledger2.json, keyfile.json, rows.json, README.md). It imports the helpers of
`vectors.py` and changes neither that script nor anything under `crates/c3-votes/`.

    python -X utf8 .collab/votes-b/tools/vectors_client.py

Where the text and the rulings do not fix an expected value the vector is left out (see QUESTIONS at the end of the generator).
"""
import itertools
import json
import re
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import vectors as V  # noqa: E402  (its main() runs only as a script)
from vectors import (ROOT, trim, F, B, sha, KEY_A, KEY_B, case_digest, P_case, P_over, c3_body, body_len,  # noqa: E402
                     entry, ev_create, ev_judge, ev_reject, ev_link, judged, finding, t, main_records, TASK, CASE_M,
                     COORD, JUDGE, CID1, CID2, CID3, CID3B, REV, pkey, dump, write)

OUT = ROOT / 'crates' / 'c3-votes-client' / 'vectors'
TEXT = ROOT / '.collab' / 'arena' / 'votes-b.md'
STATE = ROOT / '.collab' / 'votes-b' / 'state.md'

# ================================================================================ sources
# Every vector names its sources by these ids; each id is a sentence or row that must occur (white space folded) in
# the frozen text ("text") or in the rulings ("state").
SOURCES = {
    '§1 allowed': ('text', '**allowed** (a property of one run of `c3`, read once when the run starts)'),
    '§1 usable': ('text', '**usable** (a key, for a run): it is the active key and names the intake this run is configured for'),
    '§1 hex': ('text', 'Hex is lowercase everywhere, on the wire too.'),
    '§1 mark': ('text', '**mark**: a member `"arena"` of a ledger entry'),
    '§1 case': ('text', '**case**: the eligible replies of one task'),
    '§1 evidence': ('text', '"uses" follows every link that any event of those findings ever named, also one that was cut later'),
    '§1 stage-1 result': ('text', 'status, judged severity and link are replayed from the events; where a finding\'s stored members say otherwise, the history wins'),
    '§1 sent outcome': ('text', '**sent outcome** of a case under a key'),
    '§1 snapshot': ('text', '**snapshot** of a case: a pure function of (records, key, rules number)'),
    'E1': ('text', '(E1) A key-state read is one step'),
    'E2': ('text', '(E2) Replies of a case are taken in the order of (`n`, `consult_id`)'),
    'E7': ('text', '(E7) A later `c3 arena` or `--sent` shows only what the files hold'),
    'E8': ('text', '(E8) `player_key` of the reply\'s model, the `model` of section 8, before any player is left out'),
    'E9': ('text', '(E9) every player has a name: the token the build\'s own tables give'),
    'E10': ('text', '(E10) When both `<name>` and `<name>.ok` are there, the `.ok` stands'),
    'G1': ('text', '**G1 - consent.**'),
    'G5': ('text', '**G5 - what is made, and what holds once it is accepted.**'),
    'G6': ('text', '**G6 - deletion.**'),
    'NP2': ('text', '2. **A lost key**'),
    'NP10': ('text', '10. **That a queued message is sent, or by when**'),
    '§4 notice': ('text', '| `notice-shown` (exists today) | level 2: the notice named the votes |'),
    '§4 message row': ('text', '| `arena-msg/<voter>/<name>` | one queued case message with its due time; only the due time is ever rewritten (after a refusal or a `429`) |'),
    '§4 ok row': ('text', 'the second rename finds no file and is skipped'),
    '§4 key write': ('text', 'C3 writes a key file as: the seed as 64 lowercase hex digits, a line feed, the intake\'s address, a line feed.'),
    '§4 key read': ('text', 'It reads a file as a key when the first line - a byte-order mark and white space at both ends removed - is 64 hex digits in either case, and the second line, trimmed the same way, is not empty'),
    '§4 message bytes': ('text', 'C3 writes a message file as: the due time in seconds since 1970 as a decimal integer, a line feed, the request body exactly as section 7 writes it, a line feed.'),
    '§4 no message': ('text', 'or whose name (with `.ok` or without) is not the name of the payload it holds, or whose `key` is not that voter\'s, is no message'),
    '§4 make': ('text', '`make` - if neither key file is there, create `arena.key` with a new key that names the run\'s intake; it answers with the active key there is afterwards, if any'),
    '§4 retire': ('text', '`retire(k)` - if `arena.key` holds k and there is no `arena.key.retiring`, rename it to `arena.key.retiring`'),
    '§4 drop': ('text', '`drop(k)` - if `arena.key.retiring` holds k, remove `arena-msg/<k>` and then that file.'),
    '§4 no change': ('text', 'An operation whose condition does not hold changes nothing.'),
    '§4 no lock': ('text', 'One that cannot get the lock, or fails at its first file change, changes nothing and says so'),
    '§4 state': ('text', 'The state is read from the files: `arena.key.retiring` there - retiring, whatever else is there; else `arena.key` there - active; else none.'),
    '§4 other voters': ('text', 'A folder `arena-msg/<v>` of any voter other than the active key\'s is removed by whichever sender sees it'),
    '§4 prune': ('text', 'When C2 writes a snapshot of the case form it may remove, in the same folder, `.ok` files - acknowledged ones only - of case-form snapshots of the same case whose tokens are a strict subset of the new one\'s'),
    '§4 prune not': ('text', 'A queued file is never removed that way, and an `over` file takes no part in it.'),
    'C0': ('text', '| C0 | the sender of an allowed run starts (note h) |'),
    'C1': ('text', '| C1 | an allowed run starts a consultation |'),
    'C1e': ('text', '| C1e | that consultation ends (state as it is THEN) |'),
    'C2': ('text', '| C2 | an allowed run read a task (note f) |'),
    'C3': ('text', '| C3 | (from C0) one due message of the active key |'),
    'C4': ('text', '| C4 | `c3 arena --forget`, and the FIRST step of `c3 forget-me`'),
    'C5': ('text', '| C5 | send `forget`, signed with the key read from `arena.key.retiring`, to that key\'s intake |'),
    'C7': ('text', '| C7 | the hub answers `410` to a request that key j signed'),
    'note a': ('text', '(a) C4 has no precondition that can fail before `retire`'),
    'note b': ('text', '(b) C4 goes round until the files show no key'),
    'note d': ('text', '(d) Case messages are sent only from the folder of the active key and only while that key is usable.'),
    'note e': ('text', '(e) A file that does not hold a key is "Not promised" 2'),
    'note h': ('text', '(h) A sender starts once at the end of every allowed run of `c3 consult`, of `c3 findings` that wrote a decision, and of `c3 arena`'),
    '§7 forms': ('text', 'The six payloads, byte for byte'),
    '§7 answers': ('text', 'What C3 does with an answer - every request, every answer:'),
    '§7 exit': ('text', '"Nonzero" in the `forget` column is the exit code of the command C4. A sender (row C0) never changes the exit code of its run'),
    '§8 strings': ('text', 'A member that is missing or null is the empty string, and "has" means present and not null.'),
    '§8 white space': ('text', '(E11) White space is what Unicode calls White_Space'),
    '§8 BOM': ('text', 'A byte-order mark is not white space; only the first line of a key file drops one.'),
    '§8 digest': ('text', 'case digest = hex of `SHA-256("c3-arena-case-v1\\n" || F(task) F(purpose) F(brief_sha256) F(tree_sha256)'),
    '§8 reply': ('text', '- a reply: `F("reply") F(consult_id) F(n) F(reviewer.provider) F(model)'),
    '§8 finding': ('text', '- a finding: `F("finding") F(id) F(severity)`'),
    '§8 event': ('text', '- an event: `F("event") F(finding id) F(when) F(status) F(by) B(has by_model)'),
    'R4': ('state', '**R4 - how an integer is spelled.**'),
    'R5': ('state', '**R5 - E9\'s "that model".**'),
    'R6': ('state', '**R6 - small ones.**'),
    'R11': ('state', '**R11 - below the files (O1).**'),
    'R12': ('state', '**R12 - a key file that holds no key, or cannot be read now (O2).** A failed step for every row; C4 ends nonzero and names the file'),
    'R13': ('state', '**R13 - the sender (O3, O4).**'),
    'R13 stop': ('state', 'it stops at the first no-answer, `503` or `429`; a try-lock, so two senders do not send one folder at once.'),
    'R14': ('state', '**R14 - the due time (O5).** Uniform in [now, now + 24 h) from the OS source; a due time more than two days ahead of now (a clock that was set back) counts as due.'),
    'R15': ('state', '**R15 - children, reviewer worktrees, the plugin\'s spelling (O6).**'),
    'R16': ('state', '**R16 - no switch for the votes alone (O7).**'),
    'R18': ('state', '**R18 - the notice (O9).** Level 2'),
    'R20': ('state', '**R20 - an unexpected JSON type in the canonical text (O11).** A string: trimmed; a non-negative integer: its decimal; anything else (a negative, a fraction, a boolean, null, an array, an object): empty.'),
    'R21': ('state', '**R21 - what a replay is (O12).**'),
    'R22': ('state', '**R22 - a player\'s name (O13).** `player_key(token)`; two players of one case whose names coincide make the outcome empty.'),
    'R23': ('state', '**R23 - GitHub (C6) is out of the first client (O14).**'),
}


SOURCES.update({
    'R12 exact': ('state', '**R12, made exact.**'),
    'R15 exact': ('state', '**R15, made exact.** No fourth condition is added to section 1\'s `allowed`'),
    'R20 exact': ('state', '**R20, made exact.** An integer is a JSON number spelled with digits only whose value is at most 2^64-1: its decimal.'),
    'R20 parents': ('state', 'A parent that should be an object and is not: its members are absent, each empty. A slot that should be a list and is not: the empty list.'),
    'R25': ('state', '**R25 - two readings, one rule.**'),
    'R26': ('state', '**R26 - due.** A message is due when its due time is at most now.'),
    'R27': ('state', '**R27 - the sender\'s removals follow C0.**'),
    'R28': ('state', '**R28 - after a `410`.**'),
    'R29': ('state', '**R29 - C4\'s end.**'),
    'R30': ('state', '**R30 - C2 without a snapshot** changes no file.'),
    'R31': ('state', '**R31 - reading a key file.**'),
    'R32': ('state', '**R32 - the notice level.**'),
    'R33': ('state', '**R33 - what a message file is.**'),
    'R34': ('state', '**R34 - one key, one digest (replaces R25 for the case key).**'),
    'R35': ('state', '**R35 - a mark on the second line.**'),
    'R36': ('state', '**R36 - records stage 1 cannot read.** When stage 1 cannot read a task\'s `findings.json` the task has no cases'),
    'R36 order': ('state', 'Replies tied on `n` and `consult_id`, both as stage 1 reads them, stand in the file\'s order.'),
    'R37': ('state', '**R37 - comparing intakes.** Both sides alike: white space at both ends first, then slashes at the end.'),
    'R44': ('state', '**R44 - nothing unread is taken for absent or for whole.** A decision on a message file reads one of four slots from its content in the'),
    'R44 pair': ('state', 'an `.ok` that cannot be read vetoes, while it cannot be read, sending the queued copy and every removal or rewrite of either'),
    'R44 no message': ('state', 'an `.ok` that is no message has no authority'),
    'R44 c2': ('state', 'C2 may replace a queued file that is no message unless a message or an unreadable `.ok` stands beside it.'),
    'R44 prune': ('state', '`prune` never removes an `.ok` while a'),
    # stage 1's own coercions (R25, R34, R36), as committed at b66f5354cee0 (git show) - not the working copy
    'stage 1 n': ('arena@b66f5354cee0', 'n: v.get("n").and_then(Value::as_i64).unwrap_or(0),'),
    'stage 1 strings': ('arena@b66f5354cee0', 'Some(Value::String(s)) => s.trim().to_string(), Some(Value::Number(n)) => n.to_string(), _ => String::new(),'),
    'stage 1 case key': ('arena@b66f5354cee0', 'pub fn case_key(&self) -> (String, String, String, String, String) {'),
    'stage 1 digest': ('arena@b66f5354cee0', 'for f in [task, &key.0, &key.1, &key.2, &key.3, &key.4] {'),
    'stage 1 display name': ('c3-arena@b66f5354cee0', '(player_key(model), model_key_name(model))'),
    'stage 1 loader': ('c3-arena@b66f5354cee0', '"left out: {} does not read as findings ({})",'),
    'stage 1 finding ids': ('arena@b66f5354cee0', '.filter_map(Value::as_str) .map(|s| s.trim().to_string()) .filter(|s| !s.is_empty())'),
    'stage 1 model': ('arena@b66f5354cee0', 'pub fn reply_model(v: &Value) -> String {'),
    'stage 1 eligible': ('arena@b66f5354cee0', 'pub fn eligible(&self) -> bool {'),
    'stage 1 find': ('arena@b66f5354cee0', '.find(|f| f.id == id) .or_else(|| findings.iter().find(|f| f.id.eq_ignore_ascii_case(id)))'),
    'stage 1 links': ('findings@b66f5354cee0', 'pub fn canonical_of<\'a>(findings: &\'a [Finding], id: &str) -> Option<&\'a Finding> { let find = |id: &str| { let id = id.trim();'),
})
HEAD_DOCS = {'arena@b66f5354cee0': 'crates/c3-core/src/arena.rs', 'findings@b66f5354cee0': 'crates/c3-core/src/findings.rs',
             'c3-arena@b66f5354cee0': 'crates/c3/src/arena.rs'}


def fold(x):
    return ' '.join(x.split())


def check_sources(files):
    docs = {'text': fold(TEXT.read_text(encoding='utf-8')), 'state': fold(STATE.read_text(encoding='utf-8'))}
    for doc, path in HEAD_DOCS.items():
        docs[doc] = fold(subprocess.run(['git', '-C', str(ROOT), 'show', 'b66f5354cee0:' + path], check=True,
                                        capture_output=True).stdout.decode('utf-8'))
    for sid, (doc, anchor) in SOURCES.items():
        assert fold(anchor) in docs[doc], ('source anchor not found', sid)
    n = 0
    for name, obj in files.items():
        for v in obj['vectors']:
            src = v.get('source')
            assert isinstance(src, list) and src, (name, v['name'], 'no source')
            for sid in src:
                assert sid in SOURCES, (name, v['name'], 'unknown source', sid)
            n += 1
    return n


# ============================================================ R20: section 8's reading of a value

class Raw(str):
    """A JSON number whose spelling matters (R20 made exact): written into the files as spelled (`3.0`, `1e2`, `-0`)."""
    def __new__(cls, spelling):
        r = str.__new__(cls, '\u0001raw:' + spelling)
        r.spelling = spelling
        return r


MAX = 2 ** 64 - 1


def undump_raw(text):
    return re.sub(r'"\\u0001raw:([^"]*)"', r'\1', text)


def s20(v):
    """R20 made exact: a string trimmed (E11 white space); a number spelled with digits only whose value is at most
    2^64-1 its decimal; anything else (3.0, 1e2, -0, a larger one, a negative, a fraction, a boolean, null, an array,
    an object) empty."""
    if v is None or isinstance(v, (bool, Raw)):
        return ''
    if isinstance(v, int):
        return str(v) if 0 <= v <= MAX else ''
    if isinstance(v, str):
        return trim(v)
    return ''


def obj(v):
    """R20 made exact: a parent that is not an object has its members absent."""
    return v if isinstance(v, dict) else {}


def lst(v):
    """R20 made exact: a slot that should be a list and is not is the empty list."""
    return v if isinstance(v, list) else []


# ---- stage 1's reading (R25), with the coercions of crates/c3-core at b66f5354cee0 (ReplyRecord::from_value, reply_model,
# find, canonical_of). These strings group the replies, order them and are digested as the case key (R34).
def s1(v):
    """A string trimmed; a number as serde_json prints it (an integer that fits u64 or i64: its decimal; any other number is
    an f64 and prints as its shortest form: 3.0, 100.0 for 1e2, -0.0 for -0, 1.8446744073709552e+19 for 2^64); else empty."""
    if v is None or isinstance(v, bool):
        return ''
    if isinstance(v, Raw):
        return repr(float(v.spelling))
    if isinstance(v, str):
        return trim(v)
    if isinstance(v, int):
        return str(v) if -2 ** 63 <= v <= MAX else repr(float(v))
    if isinstance(v, float):
        return repr(v)
    return ''


def key1(e):
    """stage 1's case key: purpose, brief, tree, base commit, diff."""
    return (s1(e.get('purpose')), s1(e.get('brief_sha256')), s1(e.get('tree_sha256')), s1(e.get('base_commit')),
            s1(obj(e.get('diff')).get('sha256')))


def eligible1(e):
    return (e.get('structured') is True and s1(e.get('verdict')) and e.get('brief_changed_during_review') is not True
            and e.get('tree_changed_during_review') is not True and s1(e.get('brief_sha256')) and s1(e.get('tree_sha256'))
            and model1(e))


def name1(model):
    """How stage 1 shows a player (`model_key_name`): the last `/` segment, lowercase, a trailing `[1m]` and then one
    reasoning level dropped (of a Claude id also `-max`; `mistral-medium` and `devstral-medium` keep theirs)."""
    m = trim(model).rsplit('/', 1)[-1].lower()
    m = m[:-4] if m.endswith('[1m]') else m
    if m in ('mistral-medium', 'devstral-medium'):
        return m
    for suf in ('-low', '-medium', '-high', '-xhigh') + (('-max',) if re.match(r'claude-(opus|sonnet|haiku|fable)-', m) else ()):
        if m.endswith(suf):
            return m[:-len(suf)]
    return m


def reads1(findings):
    """Whether stage 1 reads the findings file, as far as these vectors go (R36): every event is an object."""
    return all(isinstance(f, dict) and isinstance(f.get('history', []), list)
               and all(isinstance(e, dict) for e in f.get('history', [])) for f in findings)


def n1(v):
    """`as_i64().unwrap_or(0)`: an integer that fits i64, else 0 (serde_json reads `-0`, `3.0`, `1e2` as floats)."""
    if isinstance(v, int) and not isinstance(v, (bool, Raw)) and -2 ** 63 <= v < 2 ** 63:
        return v
    return 0


def model1(e):
    sx = lambda x: trim(x) if isinstance(x, str) and not isinstance(x, Raw) else ''
    return sx(obj(e.get('engine_run')).get('model_resolved')) or sx(obj(e.get('reviewer')).get('model')) or sx(e.get('model'))


def ids1(e):
    return [trim(x) for x in lst(e.get('finding_ids')) if isinstance(x, str) and not isinstance(x, Raw) and trim(x)]


def find1(findings, fid):
    """stage 1's `find`: the stored id equal, else equal ignoring ASCII case; the stored id is not trimmed."""
    return next((f for f in findings if f['id'] == fid), None) or \
        next((f for f in findings if f['id'].lower() == fid.lower()), None)


def mark20(key, cid):
    return key.H(b'mark\n' + s20(cid).encode('utf-8'))[:32]


def model20(e):
    return s20(obj(e.get('engine_run')).get('model_resolved')) or s20(obj(e.get('reviewer')).get('model')) or s20(e.get('model'))


def reply_text20(key, e):
    rev, c = obj(e.get('reviewer')), obj(e.get('coordinator'))
    ids = '\n'.join(x for x in (s20(i) for i in lst(e.get('finding_ids'))) if x)
    marked = s20(e.get('arena')) == mark20(key, e.get('consult_id'))
    text = (F('reply') + F(s20(e.get('consult_id'))) + F(s20(e.get('n'))) + F(s20(rev.get('provider'))) + F(model20(e))
            + F(s20(c.get('provider'))) + F(s20(c.get('model'))) + F(s20(c.get('engine'))) + F(s20(c.get('host')))
            + F(s20(c.get('source'))) + F(ids) + B(marked))
    return marked, text


def finding_text20(f):
    return F('finding') + F(s20(f.get('id'))) + F(s20(f.get('severity')))


def event_texts20(f):
    seen, out = {}, []
    for e in f['history']:
        pre = (F('event') + F(s20(f.get('id'))) + F(s20(e.get('when'))) + F(s20(e.get('status'))) + F(s20(e.get('by')))
               + B(e.get('by_model') is not None) + F(s20(e.get('by_model')))
               + B(e.get('severity') is not None) + F(s20(e.get('severity')))
               + B(e.get('same_as') is not None) + F(s20(e.get('same_as')))
               + B(bool(s20(e.get('evidence')))))
        k = seen.get(pre, 0)
        seen[pre] = k + 1
        out.append((k, pre + F(str(k))))
    return out


def digest1(e):
    """R34: `content_digest` of the key by which stage 1 grouped the case."""
    return case_digest(TASK, *key1(e))


# ======================================================= the build's closed tables (E9), as data

ENGINES = V.ENGINES
CLASS_BY_ENGINE = V.CLASS_BY_ENGINE
LISTS = dict(V.LISTS)
LISTS.update({   # the build's closed lists of the classes these vectors use (crates/c3/src/telemetry/classes.rs)
    'zai': ['glm-5.4', 'glm-5.3', 'glm-5.3-flash', 'glm-5.3-flashx', 'glm-5.2', 'glm-5.1', 'glm-5', 'glm-5-turbo',
            'glm-4.7', 'glm-4.6', 'glm-4.5', 'glm-4.5-air'],
    'xai': ['grok-4.7', 'grok-4.7-build-fast', 'grok-4.6', 'grok-4.5'],
    'moonshot': ['k3', 'k3-256k', 'kimi-for-coding', 'kimi-for-coding-highspeed', 'kimi-k2.5', 'kimi-k3', 'k3.1-pro',
                 'kimi-code/k3', 'kimi-code/k3-256k', 'kimi-code/k3.1-pro', 'kimi-code/k3.1-pro-highspeed',
                 'kimi-code/kimi-for-coding', 'kimi-code/kimi-for-coding-highspeed'],
    'google': ['gemini-3.8-flash-high', 'gemini-3.8-flash-medium', 'gemini-3.8-flash-low', 'gemini-3.1-pro-high',
               'gemini-3.1-pro-low'] + ['gemini-4-%s-%s' % (m, l) for m in ('neon', 'carbon', 'hydrogen', 'argon')
                                       for l in ('low', 'medium', 'high', 'xhigh')],
})
ALIASES = V.ALIASES
NAME = re.compile(r'[a-z0-9][a-z0-9-]{1,63}')


def name_token20(e, model, table=None):
    """E9 with R5: the token the build's closed tables give for the entry with that model; no published list."""
    if table is not None:
        return table[model]
    rev = obj(e.get('reviewer'))
    eng = s20(rev.get('engine')) or 'codex'
    if eng not in ENGINES:
        return 'other'
    cls = CLASS_BY_ENGINE.get(eng) or ('openai' if obj(rev.get('provider_config')).get('builtin') == 'openai' else None)
    if cls is None:
        return 'other'
    m = model.lower()
    return next((x for x in LISTS.get(cls, []) if x.lower() == m), 'other')


# ======================================================================== ledger2.json

def replay21(f):
    """R21: status, --severity (none takes it back), a rejection drops the judged severity, same_as set and cut."""
    status, sev, same = 'proposed', None, None
    for e in f['history']:
        keeps = e.get('severity') is not None or e.get('same_as') is not None
        if not keeps:
            status = s20(e.get('status'))
            if status == 'rejected':
                sev = None
        if e.get('severity') is not None:
            sev = None if s20(e['severity']) == 'none' else s20(e['severity'])
        if e.get('same_as') is not None:
            same = None if s20(e['same_as']) == 'none' else s20(e['same_as'])
    since = 0
    for i, e in enumerate(f['history']):
        keeps = e.get('severity') is not None or e.get('same_as') is not None
        if s20(e.get('status')) != 'rejected' and not keeps:
            since = i + 1
    refuted = status == 'rejected' and any(
        s20(e.get('status')) == 'rejected' and e.get('severity') is None and e.get('same_as') is None
        and s20(e.get('evidence')) and e.get('by_model') is not None for e in f['history'][since:])
    return status, sev, same, refuted


def is_str(x):
    return isinstance(x, str) and not isinstance(x, Raw)


def derive(entries, findings, key=KEY_A, table=None):
    """Re-derives every member of a fixture from the records (the second way, as vectors.py's check_ledger).
    R25: eligibility, grouping, order, which finding an id names and the links as STAGE 1 reads the records; R34: the
    case digest from stage 1's key; the texts of replies, findings and events by R20 from the raw values. The order is
    (n, consult_id) as stage 1 reads both, then the file's (R36; Python's sort is stable)."""
    assert reads1(findings)
    fmap = {f['id']: f for f in findings}
    elig = [e for e in entries if eligible1(e)]
    assert len({key1(e) for e in elig}) == 1, 'one case'
    elig.sort(key=lambda e: (n1(e.get('n')), s1(e.get('consult_id'))))
    digest = digest1(elig[0])
    used, todo = [], [x for e in elig for x in ids1(e)]
    while todo:
        f = find1(findings, todo.pop(0))
        if f is None or f['id'] in used:
            continue
        used.append(f['id'])
        todo += [trim(e['same_as']) for e in f['history'] if is_str(e.get('same_as')) and trim(e['same_as']) not in ('', 'none')]
    used.sort()
    marks = [s20(e.get('arena')) == mark20(key, e.get('consult_id')) for e in elig]
    keys = sorted({pkey(model20(e)) for e in elig})
    flags = {'mine': any(marks), 'whole': all(marks), 'contested': len(keys) >= 2,
             'decided': any(s20(ev.get('by')) == 'coordinator' for i in used for ev in fmap[i]['history'])}
    # evidence and tokens
    out_r, out_f, toks = [], [], []
    for e in elig:
        marked, text = reply_text20(key, e)
        tok = key.token(digest, text)
        toks.append(tok)
        out_r.append({'consult_id': s20(e.get('consult_id')), 'model': model20(e), 'marked': marked,
                      'text_hex': text.hex(), 'token': tok})
    for i in used:
        f = fmap[i]
        text = finding_text20(f)
        tok = key.token(digest, text)
        toks.append(tok)
        evs = []
        for k, et in event_texts20(f):
            tt = key.token(digest, et)
            toks.append(tt)
            evs.append({'k': k, 'text_hex': et.hex(), 'token': tt})
        out_f.append({'id': i, 'text_hex': text.hex(), 'token': tok, 'events': evs})
    assert len(set(toks)) == len(toks)
    exp = {'digest': digest, 'case': key.case_id(digest), 'replies': [s20(e.get('consult_id')) for e in elig],
           'findings_used': used}
    exp.update(flags)
    exp['player_keys'] = keys
    snap = flags['mine'] and flags['contested'] and flags['decided']
    exp['stage1'] = None
    exp['names'] = None
    exp['evidence'] = {'replies': out_r, 'findings': out_f}
    exp['seen'] = sorted(toks)
    exp['outcome'] = None
    exp['snapshot'] = None
    if not snap:
        return exp
    R = {i: replay21(f) for i, f in fmap.items()}

    def canon(i):
        hops = 0
        while R[i][2] and find1(findings, R[i][2]) is not None:
            i = find1(findings, R[i][2])['id']
            hops += 1
            assert hops < 50
        return i
    out_keys = {pkey(x) for x in [COORD['model'], JUDGE]}
    seen, players, left = set(), [], []
    for e in elig:
        mdl = model1(e)
        assert mdl == model20(e), 'contested fixtures: one model in both readings'
        k = pkey(mdl)
        if k in seen:
            continue
        seen.add(k)
        if k in out_keys:
            left.append(name1(mdl))
            continue
        assert name1(mdl).replace('.', '-').replace('_', '-') == k
        p = {'name': name1(mdl), 'key': k, 'n': n1(e.get('n')), 'consult_id': s20(e.get('consult_id')),
             'proven': set(), 'refuted': set(), 'named_lower': set()}
        for i in ids1(e):
            f = find1(findings, i)
            if f is None:
                continue
            c = canon(f['id'])
            st_, sev, _, ref = R[c]
            if sev in ('major', 'blocker') and st_ != 'rejected':
                p['proven'].add(c)
            elif ref:
                (p['refuted'] if s20(f.get('severity')) in ('major', 'blocker') else p['named_lower']).add(c)
        p['named_lower'] -= p['refuted']
        players.append(p)
    players.sort(key=lambda p: (p['name'], p['n']))
    vote, units = None, []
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
        else:
            units = []
    exp['stage1'] = {'players': [dict(p, proven=sorted(p['proven']), refuted=sorted(p['refuted']),
                                      named_lower=sorted(p['named_lower'])) for p in players],
                     'left_out': left, 'units': units, 'vote': vote}
    names = {s20(e.get('consult_id')): name_token20(e, model20(e), table) for e in elig}
    exp['names'] = names
    pname_of = {p['key']: pkey(names[p['consult_id']]) for p in players}
    named = all(names[p['consult_id']] not in ('other', 'unknown') and names[p['consult_id']] not in ALIASES
                and NAME.fullmatch(pname_of[p['key']]) for p in players)
    distinct = len(set(pname_of.values())) == len(pname_of)          # R22
    if flags['whole'] and vote and named and distinct:
        vp = sorted(vote['players'], key=lambda q: pname_of[q['key']].encode())
        outcome = {'units': vote['units'], 'players': ','.join(
            '{"m":"%s","proven":[%s],"lost":[%s],"lower":[%s]}' % (pname_of[q['key']], V.nums(q['proven']),
                                                                    V.nums(q['lost']), V.nums(q['lower'])) for q in vp)}
    else:
        outcome = {'units': 0, 'players': ''}
    exp['outcome'] = outcome
    C = exp['case']
    if outcome['players']:
        P = ('{"v":2,"kind":"case","case":"' + C + '","rules":1,"seen":[' + ','.join('"' + x + '"' for x in exp['seen'])
             + '],"units":' + str(outcome['units']) + ',"players":[' + outcome['players'] + ']}')
    else:
        P = P_case(C, 1, exp['seen'], 0, [])
    assert body_len(P) <= 32768 and len(exp['seen']) <= 1024
    exp['snapshot'] = {'payload': P, 'name': sha(P), 'sig': key.sign(P), 'body': c3_body(key, P)}
    return exp


HAND = ('replies', 'findings_used', 'mine', 'whole', 'contested', 'decided', 'player_keys', 'names', 'outcome')


def fixture(FX, group, name, source, why, entries, findings, hand, table=None, published=None):
    """hand: the members written by hand from the text (HAND); the rest is derived, and the derivation must agree."""
    exp = derive(entries, findings, table=table)
    for k in HAND:
        assert k in hand, (name, 'hand-written member missing', k)
        assert exp[k] == hand[k], (name, k, exp[k], hand[k])
    v = {'name': name, 'group': group, 'source': source, 'why': why, 'task': TASK,
         'sessions_json': {'task_id': TASK, 'cwd': '', 'codex': {'tool': 'c3', 'consults': entries}},
         'findings_json': {'task_id': TASK, 'findings': findings}}
    if table is not None:
        v['name_table'] = table
    if published is not None:
        v['published'] = published
    v['expect'] = exp
    FX.append(v)


def fixture_cases(FX, group, name, source, why, entries, findings, hands):
    """A task of several cases: `expect` is {"cases": [...]}, each in the shape of one `expect`; hands by hand, by replies."""
    groups = {}
    for e in entries:
        if eligible1(e):
            groups.setdefault(key1(e), []).append(e)
    cases = [derive(g, findings) for g in groups.values()]
    assert len(cases) == len(hands) and len({c['case'] for c in cases}) == len(cases), name
    for hand in hands:
        exp = next(c for c in cases if c['replies'] == hand['replies'])
        for k in HAND:
            assert exp[k] == hand[k], (name, k, exp[k], hand[k])
    FX.append({'name': name, 'group': group, 'source': source, 'why': why, 'task': TASK,
               'sessions_json': {'task_id': TASK, 'cwd': '', 'codex': {'tool': 'c3', 'consults': entries}},
               'findings_json': {'task_id': TASK, 'findings': findings},
               'expect': {'cases': sorted(cases, key=lambda c: c['case'])}})


def fixture_not_read(FX, group, name, source, why, entries, findings):
    """A task whose findings.json stage 1 cannot read (R36): `expect` is the string "TaskNotRead"."""
    assert not reads1(findings), name
    FX.append({'name': name, 'group': group, 'source': source, 'why': why, 'task': TASK,
               'sessions_json': {'task_id': TASK, 'cwd': '', 'codex': {'tool': 'c3', 'consults': entries}},
               'findings_json': {'task_id': TASK, 'findings': findings}, 'expect': 'TaskNotRead'})


YES4 = {'mine': True, 'whole': True, 'contested': True, 'decided': True}
ALL3 = [CID1, CID2, CID3]
USED5 = ['F01-1', 'F01-2', 'F02-1', 'F02-2', 'F03-1']
KEYS3 = ['glm-5-4', 'grok-4-7', 'mistral-large-4']
NAMES3 = {CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'mistral-large-4'}
GLM = '{"m":"glm-5-4","proven":[1],"lost":[2],"lower":[]}'
GROK = '{"m":"grok-4-7","proven":[1,3],"lost":[],"lower":[]}'
MIS = '{"m":"mistral-large-4","proven":[],"lost":[],"lower":[2]}'
OUT_MAIN = {'units': 3, 'players': GLM + ',' + GROK + ',' + MIS}
EMPTY = {'units': 0, 'players': ''}


def one_reply():
    """A case of one reply (mine, whole, decided, not contested): the order of its replies cannot depend on n."""
    en = [entry(CID1, 1, dict(REV['glm']), ['F01-1'], 'HOLD', t(0))]
    fi = [finding('F01-1', 'major', 'proposed', 'the cache is never invalidated',
                  [ev_create(t(0)), ev_judge(t(10), 'major', 'ran the failing test')],
                  judged_=judged('major', 'ran the failing test', t(10)))]
    return en, fi


def hand1(cid=CID1, mine=True, keys=('glm-5-4',), used=('F01-1',)):
    return {'replies': [cid], 'findings_used': list(used), 'mine': mine, 'whole': mine, 'contested': False,
            'decided': True, 'player_keys': list(keys), 'names': None, 'outcome': None}


def hand3(outcome, names=None, keys=KEYS3, used=USED5, replies=ALL3, flags=YES4):
    h = {'replies': list(replies), 'findings_used': list(used), 'player_keys': list(keys),
         'names': dict(names or NAMES3), 'outcome': outcome}
    h.update(flags)
    return h


# the unexpected types of R20: the value, what section 8 reads from it (R20), what stage 1 reads from it (R34)
TYPES = [
    ('integer-max', MAX, str(MAX), '18446744073709551615'),
    ('integer-2-64', MAX + 1, '', '1.8446744073709552e+19'),
    ('float-3.0', Raw('3.0'), '', '3.0'),
    ('exponent-1e2', Raw('1e2'), '', '100.0'),
    ('minus-zero', Raw('-0'), '', '-0.0'),
    ('negative', -7, '', '-7'),
    ('fraction', 7.5, '', '7.5'),
    ('true', True, '', ''),
    ('false', False, '', ''),
    ('null', None, '', ''),
    ('array', [7], '', ''),
    ('object', {'v': 7}, '', ''),
]
PAD = '\u3000\t%s \u00a0'      # white space of E11 at both ends


def build_ledger2():
    FX = []
    R20S = ['R20', 'R20 exact', '§8 strings', '§8 reply']

    # --- R20 in n: a case of one reply, so the order cannot depend on how n is read
    for tag, val, want, _ in [('string', PAD % '3', '3', '3'), ('integer', 7, '7', '7')] + TYPES:
        if tag == 'false':
            continue
        en, fi = one_reply()
        en[0]['n'] = val
        assert s20(val) == want
        fixture(FX, 'r20', 'ledger2-r20-n-' + tag, R20S,
                'R20 in the reply\'s n (%s): section 8 reads it as "%s". A case of one reply - mine, whole, decided, not '
                'contested: no snapshot, the evidence and its tokens are the object' % (tag, want),
                en, fi, hand1())

    # --- R20 in consult_id: the third reply of the main fixture (its n is 3, so the order is fixed by n alone); its
    # mark is made over the consult_id as section 8 reads it, so the case stays whole and the outcome stays the main one
    for tag, val, want, _ in [('string', PAD % CID3, CID3, CID3), ('integer', 7, '7', '7')] + TYPES:
        if tag == 'true':
            continue
        en, fi = main_records()
        en[2]['consult_id'] = val
        en[2]['arena'] = mark20(KEY_A, val)
        names = {CID1: 'glm-5.4', CID2: 'grok-4.7', want: 'mistral-large-4'}
        fixture(FX, 'r20', 'ledger2-r20-consult-id-' + tag, R20S + ['§1 mark', '§1 sent outcome'],
                'R20 in the third reply\'s consult_id (%s): section 8 reads it as "%s"; the mark is HMAC(mac, "mark\\n" || '
                'that string) ("a consult_id as section 8 takes a string"), so the reply is marked, the case whole and '
                'the outcome that of ledger-main; the reply\'s text and token change' % (tag, want),
                en, fi, hand3(OUT_MAIN, names=names, replies=[CID1, CID2, want]))

    # --- R20 wherever else section 8 reads a value: one fixture per type, the case of one reply
    def members(val, strings):
        en, fi = one_reply()
        e, f = en[0], fi[0]
        g = (lambda field: strings[field]) if strings else (lambda field: val)
        e['reviewer']['provider'] = g('provider')
        e['engine_run'] = {'model_resolved': g('model_resolved')}
        e['coordinator'] = dict(COORD, provider=g('c.provider'), model=g('c.model'), engine=g('c.engine'),
                                host=g('c.host'), source=g('c.source'))
        e['finding_ids'] = ['F01-1', g('id')]
        e['purpose'] = g('purpose')
        e['base_commit'] = g('base_commit')
        e['diff'] = {'sha256': g('diff')}
        if strings:     # with another type there stage 1 does not read findings.json (R36)
            f['severity'] = g('severity')
            f['history'].append({'when': g('when'), 'status': g('status'), 'by': g('by'), 'note': 'r20',
                                 'evidence': g('evidence'), 'base_commit': '', 'tree_sha256': '', 'by_model': g('by_model'),
                                 'severity': g('e.severity'), 'same_as': g('same_as')})
        return en, fi

    STR = {'provider': PAD % 'zai', 'model_resolved': PAD % 'glm-5.4', 'c.provider': PAD % 'openai',
           'c.model': PAD % 'gpt-6.3-astra', 'c.engine': PAD % 'codex', 'c.host': PAD % 'codex',
           'c.source': PAD % 'explicit', 'id': PAD % 'F07-7', 'purpose': PAD % CASE_M['purpose'],
           'base_commit': PAD % CASE_M['base_commit'], 'diff': PAD % CASE_M['diff']['sha256'], 'severity': PAD % 'major',
           'when': PAD % t(20), 'status': PAD % 'proposed', 'by': PAD % 'coordinator', 'evidence': ' \u3000 ',
           'by_model': PAD % JUDGE, 'e.severity': PAD % 'minor', 'same_as': PAD % 'F07-7'}
    en, fi = members(None, STR)
    fixture(FX, 'r20', 'ledger2-r20-members-string', R20S + ['§8 white space', '§8 finding', '§8 event', '§8 digest'],
            'R20 and E11: every other value section 8 reads is a string with white space of E11 at both ends; each is read '
            'trimmed - the case digest equals that of ledger-main, the model is glm-5.4, an evidence of white space only '
            'is blank (B = 0), and finding_ids "F07-7" (no such finding) stands in the reply\'s ids',
            en, fi, hand1())
    for tag, val, want, want1 in [('integer', 7, '7', '7')] + TYPES:
        en, fi = members(val, None)
        assert s20(val) == want and s1(val) == want1, tag
        assert digest1(en[0]) == case_digest(TASK, want1, CASE_M['brief_sha256'], CASE_M['tree_sha256'], want1, want1)
        model = want or 'glm-5.4'
        fixture(FX, 'r20', 'ledger2-r20-members-' + tag, R20S + ['§8 digest', 'E8', 'R25', 'stage 1 model', 'R34', 'stage 1 strings', 'stage 1 digest'],
                'R20 made exact: every other value of the ledger entry that section 8 reads (reviewer.provider, '
                'engine_run.model_resolved, the five members of coordinator, a second finding id, purpose, base_commit, '
                'diff.sha256) is %s; in the reply\'s text each is read as "%s". In the case digest purpose, base_commit and '
                'diff.sha256 are stage 1\'s reading, "%s" (R34). The model is the first that is not empty ("%s"), the player key '
                'that model\'s (E8). Stage 1 (R25) reads the entry\'s own model (a string only) and keeps the reply '
                'eligible' % (tag, want, want1, model),
                en, fi, hand1(keys=(pkey(model),)))

    # --- R20 in arena: a mark that is not a string marks nothing
    for tag, val in [('integer', 12345), ('array', [mark20(KEY_A, CID1)])]:
        en, fi = one_reply()
        en[0]['arena'] = val
        fixture(FX, 'r20', 'ledger2-r20-arena-' + tag, ['R20', '§8 reply', '§1 mark', 'R6'],
                'R20 in the entry\'s "arena" (%s): read as "%s", which is not the mark, so the reply is not marked and the '
                'case is not mine (the array holds the right mark as its element)' % (tag, s20(val)),
                en, fi, hand1(mine=False))

    # --- R20 made exact: a parent that is not an object, a slot that is not a list
    en, fi = one_reply()
    en[0].update(reviewer='glm-5.4', coordinator=['openai'], engine_run=7, diff=CASE_M['diff']['sha256'], model='glm-5.4')
    fixture(FX, 'r20', 'ledger2-r20-parents-not-objects', ['R20 parents', '§8 reply', '§8 digest', 'R25', 'stage 1 model'],
            'R20 made exact: reviewer is a string, coordinator an array, engine_run a number, diff a string - their members '
            'are absent, each empty (reviewer.provider, the five coordinator members, diff.sha256); the model is the '
            'entry\'s own "model" (glm-5.4), which also keeps the reply eligible for stage 1',
            en, fi, hand1())
    en, fi = one_reply()
    en[0]['finding_ids'] = 'F01-1'
    fixture(FX, 'r20', 'ledger2-r20-slot-not-list', ['R20 parents', '§8 reply', 'R25', 'stage 1 finding ids'],
            'R20 made exact: finding_ids is a string, not a list - the empty list: the reply names no finding (stage 1 '
            'reads it so too), its ids text is empty, the evidence holds the reply alone and the case is not decided',
            en, fi, dict(hand1(used=()), decided=False))

    # --- R25: membership as stage 1 reads the records, the digested text by R20 from the raw value
    R25S = ['R25']
    for tag, val, src in [('string', '9', ['stage 1 n']), ('negative', -5, ['stage 1 n']), ('fraction', 2.5, ['stage 1 n']),
                          ('float-3.0', Raw('3.0'), ['stage 1 n'])]:
        en, fi = main_records()
        en.append(entry(CID3B, 3, dict(REV['mistral']), ['F03-2'], 'HOLD', t(5)))
        en[3]['n'] = val
        fi.append(finding('F03-2', 'major', 'proposed', 'the lock is taken twice',
                          [ev_create(t(5)), ev_judge(t(15), 'major', 'deadlock reproduced')],
                          judged_=judged('major', 'deadlock reproduced', t(15))))
        fixture(FX, 'r25', 'ledger2-r25-n-%s-order' % tag, R25S + src + ['E2', 'R20 exact', '§1 stage-1 result'],
                'R25: a second reply of mistral-large-4 (consult id 3939..., last in the file) has n %s. Stage 1 holds it '
                'as %d, so it is the FIRST reply of the case and of its player: its F03-2 (judged major) is mistral\'s '
                'proven unit and F03-1 does not count (the outcome of ledger-e2-tied-n). Its digested text has n "%s" '
                '(R20). Units 1=F01-1, 2=F01-2, 3=F02-2, 4=F03-2' % (json.dumps(val) if not isinstance(val, Raw) else val.spelling, n1(val), s20(val)),
                en, fi, hand3({'units': 4, 'players': GLM + ',' + GROK + ',{"m":"mistral-large-4","proven":[4],"lost":[],"lower":[]}'},
                              names={CID3B: 'mistral-large-4', CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'mistral-large-4'},
                              replies=[CID3B, CID1, CID2, CID3], used=USED5 + ['F03-2']))
    en, fi = main_records()
    for e in en:
        e.update(purpose=-1, brief_sha256=2.5, tree_sha256=Raw('3.0'))
    assert digest1(en[0]) == case_digest(TASK, '-1', '2.5', '3.0', CASE_M['base_commit'], CASE_M['diff']['sha256'])
    fixture(FX, 'r25', 'ledger2-r25-case-members-numbers',
            R25S + ['R34', 'stage 1 strings', 'stage 1 eligible', 'stage 1 case key', 'stage 1 digest', '§8 digest'],
            'R25, R34: purpose -1, brief_sha256 2.5 and tree_sha256 3.0 in all three replies. Stage 1 reads them as the '
            'texts "-1", "2.5", "3.0": the replies are eligible (brief and tree not empty) and one case, and the case '
            'digest is taken over those same texts; the outcome is ledger-main\'s',
            en, fi, hand3(OUT_MAIN))
    en, fi = main_records()
    en[1]['finding_ids'] = ['F02-1', 'f02-2']
    fixture(FX, 'r25', 'ledger2-r25-finding-id-case', R25S + ['stage 1 find', '§8 reply'],
            'R25: grok\'s reply names "f02-2"; stage 1 finds a finding by its id, else by its id without regard to ASCII '
            'case - F02-2 - so the outcome is ledger-main\'s; the reply\'s ids text holds "f02-2" as written',
            en, fi, hand3(OUT_MAIN))
    en, fi = main_records()
    fi[3]['id'] = ' F02-2 '
    fixture(FX, 'r25', 'ledger2-r25-finding-id-padded-stored', R25S + ['stage 1 find', '§1 evidence'],
            'R25: in findings.json the id of F02-2 is " F02-2 " (white space at both ends). Stage 1 does not trim a stored '
            'id, so grok\'s "F02-2" names nothing: that finding is not used and not in the evidence. Grok proves only '
            'F01-1 (through F02-1). Units 1=F01-1, 2=F01-2',
            en, fi, hand3({'units': 2, 'players': GLM + ',{"m":"grok-4-7","proven":[1],"lost":[],"lower":[]},' + MIS},
                          used=['F01-1', 'F01-2', 'F02-1', 'F03-1']))
    en, fi = main_records()
    en[0]['finding_ids'] = ['F01-1', 7, 'F01-2']
    fixture(FX, 'r25', 'ledger2-r25-finding-id-number', R25S + ['stage 1 finding ids', 'R20', '§8 reply'],
            'R25: glm\'s finding_ids holds the number 7. Stage 1 reads only strings there, so 7 names no finding; section '
            '8\'s ids text (R20) is "F01-1\\n7\\nF01-2". The outcome is ledger-main\'s',
            en, fi, hand3(OUT_MAIN))
    en, fi = main_records()
    en[0]['finding_ids'] = ['\u3000F01-1 ', 'F01-2']
    fixture(FX, 'r25', 'ledger2-r25-finding-id-padded-in-reply', R25S + ['stage 1 finding ids', 'R20', '§8 reply'],
            'R25: glm names " F01-1 " with white space at both ends; stage 1 and section 8 both trim it: the texts and the '
            'outcome are ledger-main\'s',
            en, fi, hand3(OUT_MAIN))
    en, fi = main_records()
    fi[2] = finding('F02-1', 'major', 'proposed', 'stale entries are served', [ev_create(t(2)), ev_link(t(12), 'f01-1')],
                    same_as='f01-1')
    fixture(FX, 'r25', 'ledger2-r25-link-case', R25S + ['stage 1 links', '§1 evidence', 'R21'],
            'R25: the link event of F02-1 names "f01-1"; stage 1 follows a link by the id, else without regard to ASCII '
            'case - to F01-1; the event\'s text holds "f01-1" as written. The outcome is ledger-main\'s',
            en, fi, hand3(OUT_MAIN))

    # --- R34: one key, one digest
    R34S = ['R34', 'stage 1 strings', 'stage 1 case key', 'stage 1 digest', '§8 digest']
    en, fi = main_records()
    for e, p in zip(en, ['-1', -1, '-1']):
        e['purpose'] = p
    assert {digest1(e) for e in en} == {case_digest(TASK, '-1', *[CASE_M[k] for k in ('brief_sha256', 'tree_sha256', 'base_commit')],
                                                    CASE_M['diff']['sha256'])}
    fixture(FX, 'r34', 'ledger2-r34-string-and-number-one-case', R34S,
            'R34: purpose is the string "-1" in glm\'s and mistral\'s replies and the number -1 in grok\'s. Stage 1 reads '
            '"-1" in all three: one case, one digest (over "-1"), one case id; the outcome is ledger-main\'s',
            en, fi, hand3(OUT_MAIN))
    en, fi = main_records()
    for e, p in zip(en, [-1, -1, '']):
        e['purpose'] = p
    assert digest1(en[0]) == digest1(en[1]) != digest1(en[2])
    fixture_cases(FX, 'r34', 'ledger2-r34-number-and-empty-two-cases', R34S + ['§1 evidence'],
                  'R34: purpose is the number -1 in glm\'s and grok\'s replies and the empty string in mistral\'s; all three '
                  'are eligible (purpose may be empty). Stage 1 reads "-1" and "": two cases, two digests, two case ids. '
                  'The first has units 1=F01-1, 2=F01-2, 3=F02-2; the second, mistral alone, is mine, whole and decided '
                  'but not contested (its evidence follows F03-1\'s link to F01-2): no snapshot',
                  en, fi, [hand3({'units': 3, 'players': GLM + ',' + GROK}, names={CID1: 'glm-5.4', CID2: 'grok-4.7'},
                                 keys=['glm-5-4', 'grok-4-7'], replies=[CID1, CID2], used=['F01-1', 'F01-2', 'F02-1', 'F02-2']),
                           hand1(cid=CID3, keys=('mistral-large-4',), used=('F01-2', 'F03-1'))])

    # --- R36: what stage 1 cannot read, and the order of ties
    en, fi = main_records()
    fi[2]['history'].append('linked by hand')
    fixture_not_read(FX, 'r36', 'ledger2-r36-event-not-object', ['R36', 'stage 1 loader'],
                     'R36: ledger-main, but the history of F02-1 ends with an event that is a string. Stage 1 cannot read '
                     'findings.json, so the task has no cases: no snapshot of it; C2 says so once', en, fi)

    def f03_2():
        return finding('F03-2', 'major', 'proposed', 'the lock is taken twice',
                       [ev_create(t(5)), ev_judge(t(15), 'major', 'deadlock reproduced')],
                       judged_=judged('major', 'deadlock reproduced', t(15)))
    en, fi = main_records()
    en = [entry(CID3, 3, dict(REV['mistral']), ['F03-2'], 'HOLD', t(5))] + en
    fi.append(f03_2())
    fixture(FX, 'r36', 'ledger2-r36-tied-file-order', ['R36 order', 'E2', '§1 stage-1 result'],
            'R36: two replies of mistral-large-4 with n 3 and the same consult_id; the one that names F03-2 is the first '
            'entry of the file, the one that names F03-1 the last. Tied, they stand in the file\'s order (after glm and '
            'grok, whose n is smaller): F03-2 (judged major) is mistral\'s proven unit and F03-1 does not count. Units '
            '1=F01-1, 2=F01-2, 3=F02-2, 4=F03-2',
            en, fi, hand3({'units': 4, 'players': GLM + ',' + GROK + ',{"m":"mistral-large-4","proven":[4],"lost":[],"lower":[]}'},
                          replies=[CID1, CID2, CID3, CID3], used=USED5 + ['F03-2']))
    en, fi = main_records()
    en = [entry(7.5, 3, dict(REV['mistral']), ['F03-2'], 'HOLD', t(5), arena=mark20(KEY_A, 7.5))] + en
    fi.append(f03_2())
    fixture(FX, 'r36', 'ledger2-r36-consult-id-number-order', ['R36 order', 'stage 1 strings', 'R20 exact', 'E2', '§1 mark'],
            'R36: two replies of mistral-large-4 with n 3; the first entry of the file has the number 7.5 as consult_id. '
            'The order takes consult_id as stage 1 reads it: "3c3c..." before "7.5" (section 8\'s text of 7.5 is empty '
            'and would come first; so would the file\'s order): F03-1 counts for mistral and F03-2 is no unit. The '
            'outcome is ledger-main\'s; the mark of the second reply is over the empty text (R20)',
            en, fi, hand3(OUT_MAIN, names=dict(NAMES3, **{'': 'mistral-large-4'}), replies=[CID1, CID2, CID3, ''],
                          used=USED5 + ['F03-2']))

    # --- R21: the history wins over the stored members; the one replay function
    R21S = ['R21', '§1 stage-1 result']
    en, fi = main_records()
    fi[1]['status'] = 'proposed'
    fixture(FX, 'r21', 'ledger2-r21-stored-status', R21S,
            '§1 "where a finding\'s stored members say otherwise, the history wins": F01-2 stores the status "proposed" '
            'while its history rejected it with evidence - it is refuted as in ledger-main (the stored status is in no '
            'canonical text: the tokens equal ledger-main\'s)',
            en, fi, hand3(OUT_MAIN))
    en, fi = main_records()
    del fi[0]['judged']
    fi[1]['judged'] = judged('major', 'stale', t(9))
    fixture(FX, 'r21', 'ledger2-r21-stored-judged', R21S,
            'the history wins over the stored judged severity: F01-1 stores none while its history judged it major '
            '(proven), F01-2 stores "major" while its history only rejected it (refuted) - the outcome of ledger-main',
            en, fi, hand3(OUT_MAIN))
    en, fi = main_records()
    del fi[2]['same_as']
    fi[3]['same_as'] = 'F01-2'
    fixture(FX, 'r21', 'ledger2-r21-stored-link', R21S + ['§1 evidence'],
            'the history wins over the stored link: F02-1 stores no same_as while its history links it to F01-1 (grok '
            'still names F01-1), F02-2 stores same_as F01-2 that no event wrote (F02-2 stays its own unit) - the outcome '
            'of ledger-main',
            en, fi, hand3(OUT_MAIN))
    en, fi = main_records()
    fi[3]['history'].append({'when': t(16), 'status': 'proposed', 'by': 'coordinator',
                             'note': 'severity judged: none - not reproduced on a clean tree', 'evidence': 'reran it twice',
                             'base_commit': '', 'tree_sha256': '', 'by_model': JUDGE, 'severity': 'none'})
    del fi[3]['judged']
    fixture(FX, 'r21', 'ledger2-r21-severity-none', R21S,
            'R21 "--severity (none takes a judgment back)": F02-2 was judged major and then taken back with '
            '`--severity none`; it is not proven and no unit. Units 1=F01-1, 2=F01-2; grok proves only F01-1',
            en, fi, hand3({'units': 2, 'players': GLM + ',{"m":"grok-4-7","proven":[1],"lost":[],"lower":[]},' + MIS}))
    en, fi = main_records()
    fi[0]['history'].append(ev_reject(t(15), 'the cache is invalidated by the hook', 'the hook test passes'))
    fi[0]['status'] = 'rejected'
    del fi[0]['judged']
    fixture(FX, 'r21', 'ledger2-r21-reject-drops-judged', R21S,
            'R21 "a rejection that drops the judged severity": F01-1 was judged major and then rejected with evidence; the '
            'judgment is gone and F01-1 is refuted. glm claimed it major (lost), grok named it through F02-1, claimed '
            'major (lost). Units 1=F01-1, 2=F01-2, 3=F02-2',
            en, fi, hand3({'units': 3, 'players': '{"m":"glm-5-4","proven":[],"lost":[1,2],"lower":[]},'
                                                  '{"m":"grok-4-7","proven":[3],"lost":[1],"lower":[]},' + MIS}))

    def link_cut(stored):
        en, fi = main_records()
        fi[2] = finding('F02-1', 'major', 'proposed', 'stale entries are served',
                        [ev_create(t(2)), ev_link(t(12), 'F04-1'),
                         {'when': t(16), 'status': 'proposed', 'by': 'coordinator',
                          'note': 'no longer the same problem as F04-1', 'evidence': '', 'base_commit': '',
                          'tree_sha256': '', 'by_model': JUDGE, 'same_as': 'none'}],
                        same_as=stored)
        fi.append(finding('F04-1', 'major', 'proposed', 'the index is rebuilt on every read',
                          [ev_create(t(6)), ev_judge(t(13), 'major', 'profiled the read path')],
                          judged_=judged('major', 'profiled the read path', t(13))))
        return en, fi
    out_cut = {'units': 3, 'players': GLM + ',{"m":"grok-4-7","proven":[3],"lost":[],"lower":[]},' + MIS}
    en, fi = link_cut(None)
    fixture(FX, 'r21', 'ledger2-r21-link-cut', R21S + ['§1 evidence'],
            'R21 "same_as set and cut" with §1 "uses follows every link that any event ... ever named, also one that was '
            'cut later": F02-1 was linked to F04-1 (judged major, named by no reply) and the link was cut. F04-1 and its '
            'events stay in the evidence; for stage 1 F02-1 is its own finding again, unjudged - grok proves only '
            'F02-2. Units 1=F01-1, 2=F01-2, 3=F02-2',
            en, fi, hand3(out_cut, used=USED5 + ['F04-1']))
    en, fi = link_cut('F04-1')
    fixture(FX, 'r21', 'ledger2-r21-link-cut-stored', R21S + ['§1 evidence'],
            'as ledger2-r21-link-cut, but F02-1 still stores same_as F04-1: the history (the cut) wins - the same tokens '
            'and outcome',
            en, fi, hand3(out_cut, used=USED5 + ['F04-1']))

    # --- R22: a player's name is player_key(token); names that coincide make the outcome empty
    R22S = ['R22', 'E9', 'R5', '§1 sent outcome']
    en, fi = main_records()
    en[2]['reviewer'] = {'provider': 'google', 'model': 'gemini-4-neon-high', 'engine': 'agy', 'provider_config': {'engine': 'agy'}}
    fixture(FX, 'r22', 'ledger2-r22-name-level', R22S + ['stage 1 display name'],
            'R22: the third reply ran gemini-4-neon-high on agy; the build\'s google list holds it, so the token is '
            '"gemini-4-neon-high" and the name player_key(token) = "gemini-4-neon" (one reasoning level dropped, as the '
            'player key). In the payload "gemini-4-neon" < "glm-5-4" < "grok-4-7". Stage 1 shows the player as '
            '"gemini-4-neon" too',
            en, fi, hand3({'units': 3, 'players': '{"m":"gemini-4-neon","proven":[],"lost":[],"lower":[2]},' + GLM + ',' + GROK},
                          names={CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'gemini-4-neon-high'},
                          keys=['gemini-4-neon', 'glm-5-4', 'grok-4-7']))
    en, fi = main_records()
    en[2]['reviewer'] = {'provider': 'moonshot', 'model': 'kimi-code/k3', 'engine': 'kimi', 'provider_config': {'engine': 'kimi'}}
    fixture(FX, 'r22', 'ledger2-r22-name-path', R22S,
            'R22: the third reply ran kimi-code/k3 on kimi; the moonshot list holds "kimi-code/k3", which is the token; '
            'the name is player_key(token) = "k3" (the part after the last "/"), which matches the pattern of section 7',
            en, fi, hand3({'units': 3, 'players': GLM + ',' + GROK + ',{"m":"k3","proven":[],"lost":[],"lower":[2]}'},
                          names={CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'kimi-code/k3'}, keys=['glm-5-4', 'grok-4-7', 'k3']))
    en, fi = main_records()
    table = {'glm-5.4': 'grok-4.7', 'grok-4.7': 'grok-4.7', 'mistral-large-4': 'mistral-large-4'}
    fixture(FX, 'r22', 'ledger2-r22-names-coincide', R22S,
            'R22 "two players of one case whose names coincide make the outcome empty", with a SUBSTITUTED name table '
            '(name_table; the build\'s own tables give no two players one name): glm-5.4 and grok-4.7 are two players '
            'that both get the token grok-4.7 - the sent outcome is the empty one',
            en, fi, hand3(EMPTY, names={CID1: 'grok-4.7', CID2: 'grok-4.7', CID3: 'mistral-large-4'}), table=table)
    en, fi = main_records()
    table = {'glm-5.4': 'glm-5.4', 'grok-4.7': 'GLM_5.4', 'mistral-large-4': 'mistral-large-4'}
    fixture(FX, 'r22', 'ledger2-r22-names-coincide-by-key', R22S,
            'R22 with a SUBSTITUTED name table: the tokens "glm-5.4" and "GLM_5.4" differ, their player keys do not '
            '("glm-5-4"): the names coincide and the sent outcome is the empty one',
            en, fi, hand3(EMPTY, names={CID1: 'glm-5.4', CID2: 'GLM_5.4', CID3: 'mistral-large-4'}), table=table)

    # --- E9: a model that only a published or downloaded list would know
    E9S = ['E9', 'R5']
    en, fi = main_records()
    en[2]['reviewer'] = {'provider': 'zai', 'model': 'glm-5.5', 'engine': 'zcode', 'provider_config': {'engine': 'zcode'}}
    fixture(FX, 'e9', 'ledger2-e9-published-only', E9S,
            'E9 "a published or downloaded list of models takes no part": glm-5.5 is not on the build\'s closed zai list; '
            'the member "published" is such a list naming it, which must change nothing - the token is "other" and the '
            'sent outcome the empty one',
            en, fi, hand3(EMPTY, names={CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'other'}, keys=['glm-5-4', 'glm-5-5', 'grok-4-7']),
            published=[['zai', 'glm-5.5']])
    en, fi = main_records()
    en[2]['reviewer'] = {'provider': 'google', 'model': 'gemini-5-foo-high', 'engine': 'agy', 'provider_config': {'engine': 'agy'}}
    fixture(FX, 'e9', 'ledger2-e9-published-base', E9S + ['stage 1 display name'],
            'E9: gemini-5-foo-high is not on the closed google list; a published list that names its base gemini-5-foo '
            '(the member "published") would make the build\'s table give it, and must change nothing - "other", the '
            'empty outcome. Stage 1 shows the player as "gemini-5-foo" (one reasoning level dropped)',
            en, fi, hand3(EMPTY, names={CID1: 'glm-5.4', CID2: 'grok-4.7', CID3: 'other'}, keys=['gemini-5-foo', 'glm-5-4', 'grok-4-7']),
            published=[['google', 'gemini-5-foo']])

    # --- E2: one more tie on n, decided by consult_id
    CID1A = '1a1a1a1a-0000-4000-8000-000000000000'
    CID1B = '1a1a1a1a-0000-4000-8000-000000000002'
    en, fi = main_records()
    en = [entry(CID1B, 1, dict(REV['glm']), ['F01-4'], 'HOLD', t(1))] + en + [entry(CID1A, 1, dict(REV['glm']), ['F01-3'], 'HOLD', t(1))]
    fi += [finding('F01-3', 'major', 'proposed', 'the retry loop never ends',
                   [ev_create(t(1)), ev_judge(t(17), 'major', 'the loop test hangs')],
                   judged_=judged('major', 'the loop test hangs', t(17))),
           finding('F01-4', 'blocker', 'proposed', 'the config is read twice', [ev_create(t(1))])]
    fixture(FX, 'e2', 'ledger2-e2-three-tied', ['E2', '§1 stage-1 result'],
            'E2: three replies of glm-5.4 with n 1; in the file the largest consult_id (...0002) comes first and the '
            'smallest (...0000) last. In the order of (n, consult_id) the first reply of that player is ...0000, whose '
            'F01-3 (judged major) is glm\'s proven unit; F01-2 is then claimed by no player\'s first reply and is no '
            'unit. Units 1=F01-1, 2=F01-3, 3=F02-2',
            en, fi, hand3({'units': 3, 'players': '{"m":"glm-5-4","proven":[2],"lost":[],"lower":[]},' + GROK
                           + ',{"m":"mistral-large-4","proven":[],"lost":[],"lower":[]}'},
                          names={CID1A: 'glm-5.4', CID1: 'glm-5.4', CID1B: 'glm-5.4', CID2: 'grok-4.7', CID3: 'mistral-large-4'},
                          replies=[CID1A, CID1, CID1B, CID2, CID3],
                          used=['F01-1', 'F01-2', 'F01-3', 'F01-4', 'F02-1', 'F02-2', 'F03-1']))

    shown = {x for v in FX if isinstance(v['expect'], dict) for c in v['expect'].get('cases', [v['expect']]) if c['stage1']
             for x in [p['name'] for p in c['stage1']['players']] + c['stage1']['left_out']}
    assert shown == {'gemini-4-neon', 'gemini-5-foo', 'glm-5.4', 'glm-5.5', 'grok-4.7', 'k3', 'mistral-large-4'}, shown
    return {'about': 'Ledger fixtures of the client: R20, R25, R34, R36, R21, R22, E9, E2, in the format of crates/c3-votes/vectors/ledger.json. See README.md.',
            'key': KEY_A.about(), 'rules': 1, 'vectors': FX}


def cross_check_ledger1():
    """The re-implementation above gives ledger.json's own expectations (its R20-free fixtures)."""
    led = json.loads((ROOT / 'crates' / 'c3-votes' / 'vectors' / 'ledger.json').read_text(encoding='utf-8'))
    for fx in led['vectors']:
        got = derive(fx['sessions_json']['codex']['consults'], fx['findings_json']['findings'])
        for k in ('digest', 'case', 'replies', 'findings_used', 'mine', 'whole', 'contested', 'decided', 'player_keys',
                  'evidence', 'seen', 'outcome', 'snapshot', 'names'):
            assert got[k] == fx['expect'][k], (fx['name'], k)
        if fx['expect']['stage1'] is not None:
            assert got['stage1'] == fx['expect']['stage1'], fx['name']
    return len(led['vectors'])


# ======================================================================== keyfile.json

INTAKE = 'https://intake.example/c3'
INTAKE2 = 'http://127.0.0.1:8080/'


def build_keyfile():
    VX = []
    KR = ['§4 key read', 'R31']

    def wv(name, key, intake):
        data = (key.seed.hex() + '\n' + intake + '\n').encode('utf-8')
        VX.append({'name': name, 'group': 'write', 'source': ['§4 key write', '§1 hex'],
                   'input': {'seed': key.seed.hex(), 'intake': intake},
                   'expect': {'hex': data.hex(), 'text': data.decode('utf-8')}})

    def rv(name, data, expect, source, why):
        if isinstance(data, str):
            data = data.encode('utf-8')
        VX.append({'name': name, 'group': 'read', 'source': source, 'why': why,
                   'input': {'hex': data.hex(), 'text': data.decode('utf-8', 'replace')}, 'expect': expect})

    def key_of(k, intake):
        return {'Key': {'seed': k.seed.hex(), 'intake': intake}}

    wv('keyfile-write-a', KEY_A, INTAKE)
    wv('keyfile-write-b', KEY_B, INTAKE2)
    A, Bk = KEY_A.seed.hex(), KEY_B.seed.hex()
    rv('keyfile-read-as-written', A + '\n' + INTAKE + '\n', key_of(KEY_A, INTAKE), KR + ['§4 key write'],
       'what C3 writes reads as that key')
    rv('keyfile-read-bom', '\ufeff' + A + '\n' + INTAKE + '\n', key_of(KEY_A, INTAKE), KR + ['§8 BOM'],
       'a byte-order mark before line 1 is removed')
    rv('keyfile-read-white-space-line-1', ' \t' + A + ' \t\n' + INTAKE + '\n', key_of(KEY_A, INTAKE), KR,
       'white space at both ends of line 1 is removed')
    rv('keyfile-read-unicode-white-space', '\u3000' + A + '\u00a0\n\u2003' + INTAKE + '\u3000\n', key_of(KEY_A, INTAKE),
       KR + ['§8 white space'], 'white space is E11\'s (Unicode White_Space) on both lines')
    rv('keyfile-read-upper-hex', A.upper() + '\n' + INTAKE + '\n', key_of(KEY_A, INTAKE), KR,
       '"64 hex digits in either case": upper-case hex is the same seed')
    rv('keyfile-read-mixed-hex', Bk[:32].upper() + Bk[32:] + '\n' + INTAKE2 + '\n', key_of(KEY_B, INTAKE2), KR,
       'mixed case is the same seed')
    rv('keyfile-read-crlf', A + '\r\n' + INTAKE + '\r\n', key_of(KEY_A, INTAKE), KR + ['§8 white space'],
       'CRLF: lines end at the line feed; the carriage return is white space at the end of each line and is removed')
    rv('keyfile-read-bom-upper-crlf', '\ufeff' + A.upper() + '\r\n' + INTAKE + '\r\n', key_of(KEY_A, INTAKE),
       KR + ['§8 BOM', '§8 white space'], 'the three together')
    rv('keyfile-read-intake-trimmed', A + '\n  ' + INTAKE + '\t \n', key_of(KEY_A, INTAKE), KR,
       'line 2 trimmed the same way; "intake" is line 2 after that')
    rv('keyfile-read-no-final-line-feed', A + '\n' + INTAKE, key_of(KEY_A, INTAKE), KR,
       'the condition reads two lines; a missing final line feed leaves line 2 as it is')
    rv('keyfile-read-third-line', A + '\n' + INTAKE + '\nanything\n', key_of(KEY_A, INTAKE), KR,
       'the condition names lines 1 and 2 only; a third line does not keep the file from holding a key')
    rv('keyfile-read-63-digits', A[:63] + '\n' + INTAKE + '\n', 'NoKey', KR + ['NP2'], '63 hex digits')
    rv('keyfile-read-65-digits', A + '0\n' + INTAKE + '\n', 'NoKey', KR + ['NP2'], '65 hex digits')
    rv('keyfile-read-non-hex', 'g' + A[1:] + '\n' + INTAKE + '\n', 'NoKey', KR + ['NP2'], 'a non-hex digit')
    rv('keyfile-read-inner-space', A[:32] + ' ' + A[32:] + '\n' + INTAKE + '\n', 'NoKey', KR + ['NP2'],
       'white space inside line 1 is not removed: not 64 hex digits')
    rv('keyfile-read-0x', '0x' + A + '\n' + INTAKE + '\n', 'NoKey', KR + ['NP2'], 'a 0x prefix')
    rv('keyfile-read-line-2-missing', A + '\n', 'NoKey', KR + ['NP2'], 'only line 1')
    rv('keyfile-read-line-2-missing-no-lf', A, 'NoKey', KR + ['NP2'], 'only line 1, no line feed')
    rv('keyfile-read-line-2-empty', A + '\n\n', 'NoKey', KR + ['NP2'], 'line 2 empty')
    rv('keyfile-read-line-2-white-space', A + '\n \t\u3000\n' + INTAKE + '\n', 'NoKey', KR + ['NP2', '§8 white space'],
       'line 2 only white space (the intake on line 3 is not read)')
    rv('keyfile-read-empty', '', 'NoKey', KR + ['NP2'], 'an empty file')
    rv('keyfile-read-only-line-feed', '\n', 'NoKey', KR + ['NP2'], 'a lone line feed')
    rv('keyfile-read-white-space-before-bom', ' \ufeff' + A + '\n' + INTAKE + '\n', 'NoKey', KR + ['NP2'],
       'R31: the mark is removed only at the very start of the file; white space before it - no key')
    rv('keyfile-read-two-boms', '\ufeff\ufeff' + A + '\n' + INTAKE + '\n', 'NoKey', KR + ['NP2'],
       'R31: one mark is removed; a second one - no key')
    rv('keyfile-read-line-2-not-utf8', (A + '\n').encode() + b'\xff' + (INTAKE + '\n').encode(), 'NoKey', KR + ['NP2'],
       'R31: the file is UTF-8 text or it holds no key - a byte 0xff in line 2')
    rv('keyfile-read-line-3-not-utf8', (A + '\n' + INTAKE + '\n').encode() + b'\xc3\x28\n', 'NoKey', KR + ['NP2'],
       'R31: the file is UTF-8 text or it holds no key - an invalid sequence in a third line')
    rv('keyfile-read-intake-slash-then-space', A + '\n' + INTAKE + '/ \n', key_of(KEY_A, INTAKE + '/'), KR,
       'R31: white space at both ends of line 2 is removed first; the intake then stands as "' + INTAKE + '/" and '
       '`usable` judges it (rows-usable-key-file-slash-then-space)')
    rv('keyfile-read-bom-on-line-2', A + '\n\ufeff' + INTAKE + '\n', key_of(KEY_A, '\ufeff' + INTAKE), KR + ['R35', '§8 BOM'],
       'R35: only the first line of a key file drops a byte-order mark; one on line 2 is part of the intake, and the file '
       'holds a key')
    rv('keyfile-read-line-2-only-bom', A + '\n\ufeff\n', key_of(KEY_A, '\ufeff'), KR + ['R35', '§8 BOM'],
       'R35: line 2 is a lone byte-order mark: not white space, so line 2 is not empty and the file holds a key')
    return {'about': 'The key file bytes of section 4: what C3 writes, and what reads as a key. See README.md.',
            'vectors': VX}


# ============================================================================ rows.json

NOW = 1766145600            # 2025-12-19T12:00:00Z; any value would do
DAY = 86400
RUN = INTAKE


def build_rows():
    VX = []

    def row(fn, name, source, inp, expect, why=''):
        v = {'name': 'rows-' + fn.replace('_', '-') + '-' + name, 'fn': fn, 'source': source, 'input': inp, 'expect': expect}
        if why:
            v['why'] = why
        VX.append(v)

    # key_view
    KV = ['§4 state', 'E1']
    for name, lock, a, r, exp, src in [
        ('none', True, None, None, 'None', KV),
        ('active', True, 'k1', None, {'Active': 'k1'}, KV),
        ('retiring', True, None, 'k1', {'Retiring': 'k1'}, KV),
        ('both', True, 'k2', 'k1', {'Retiring': 'k1'}, KV),
        ('both-same-key', True, 'k1', 'k1', {'Retiring': 'k1'}, KV),
        ('no-lock', False, 'k1', None, 'Failed', KV),
        ('no-lock-none', False, None, None, 'Failed', KV),
        ('no-lock-no-key', False, 'no-key', None, 'Failed', KV + ['R12']),
        ('active-no-key', True, 'no-key', None, {'NoKey': 'arena.key'}, KV + ['R12', 'NP2']),
        ('active-unreadable', True, 'unreadable', None, {'NoKey': 'arena.key'}, KV + ['R12']),
        ('retiring-no-key', True, None, 'no-key', {'NoKey': 'arena.key.retiring'}, KV + ['R12', 'NP2']),
        ('retiring-unreadable', True, None, 'unreadable', {'NoKey': 'arena.key.retiring'}, KV + ['R12']),
        ('retiring-no-key-beside-active', True, 'k1', 'no-key', {'NoKey': 'arena.key.retiring'}, KV + ['R12']),
        ('retiring-beside-active-no-key', True, 'no-key', 'k1', {'Retiring': 'k1'}, KV + ['R12 exact']),
    ]:
        row('key_view', name, src, {'lock': lock, 'arena.key': a, 'arena.key.retiring': r}, exp)

    # usable
    US = ['§1 usable']
    for name, view, ki, ri, exp in [
        ('equal', {'Active': 'k1'}, INTAKE, INTAKE, 'Usable'),
        ('slash-on-key', {'Active': 'k1'}, INTAKE + '/', INTAKE, 'Usable'),
        ('slashes-on-run', {'Active': 'k1'}, INTAKE, INTAKE + '///', 'Usable'),
        ('white-space', {'Active': 'k1'}, ' ' + INTAKE + '\t', INTAKE, 'Usable'),
        ('upper-case', {'Active': 'k1'}, INTAKE, INTAKE.upper().replace('HTTPS://', 'https://'), 'NotUsable'),
        ('host-case', {'Active': 'k1'}, 'https://INTAKE.example/c3', INTAKE, 'NotUsable'),
        ('scheme', {'Active': 'k1'}, 'http://intake.example/c3', INTAKE, 'NotUsable'),
        ('other-intake', {'Active': 'k1'}, 'https://other.example/c3', INTAKE, 'NotUsable'),
        ('retiring', {'Retiring': 'k1'}, INTAKE, INTAKE, 'NotUsable'),
        ('none', 'None', None, INTAKE, 'NotUsable'),
        ('failed', 'Failed', None, INTAKE, 'NotUsable'),
        ('no-key', {'NoKey': 'arena.key'}, None, INTAKE, 'NotUsable'),
        ('key-file-slash-then-space', {'Active': 'k1'}, INTAKE + '/', INTAKE, 'Usable'),
        ('key-bom', {'Active': 'k1'}, '\ufeff' + INTAKE, INTAKE, 'NotUsable'),
        ('run-slash-then-space', {'Active': 'k1'}, INTAKE, INTAKE + '/ ', 'Usable'),
        ('run-space-before-slash', {'Active': 'k1'}, INTAKE, INTAKE + ' /', 'NotUsable'),
        ('key-space-before-slash', {'Active': 'k1'}, INTAKE + ' /', INTAKE, 'NotUsable'),
    ]:
        row('usable', name, US + (['E1'] if view == 'Failed' else []) + (['R12'] if isinstance(view, dict) and 'NoKey' in view else [])
            + {'key-file-slash-then-space': ['R31', 'R37'], 'key-bom': ['R35', '§8 BOM'], 'run-slash-then-space': ['R37'],
               'run-space-before-slash': ['R37'], 'key-space-before-slash': ['R37']}.get(name, []),
            {'view': view, 'key_intake': ki, 'run_intake': ri}, exp)

    # allowed
    AL = ['§1 allowed']
    base = {'build_on': True, 'telemetry_on': True, 'notice_level': 2, 'context': 'run'}
    for name, over, exp, src in [
        ('all', {}, 'Allowed', AL + ['§4 notice', 'R18']),
        ('build-off', {'build_on': False}, 'NotAllowed', AL),
        ('telemetry-off', {'telemetry_on': False}, 'NotAllowed', AL + ['R16']),
        ('notice-missing', {'notice_level': None}, 'NotAllowed', AL + ['§4 notice']),
        ('notice-level-1', {'notice_level': 1}, 'NotAllowed', AL + ['§4 notice', 'R18']),
        ('notice-level-3', {'notice_level': 3}, 'Allowed', AL + ['§4 notice', 'R32']),
        ('notice-level-0', {'notice_level': 0}, 'NotAllowed', AL + ['§4 notice', 'R32']),
        ('notice-other', {'notice_level': 'other'}, 'NotAllowed', AL + ['§4 notice', 'R32']),
        ('notice-unreadable', {'notice_level': 'unreadable'}, 'NotAllowed', AL + ['§4 notice', 'R32']),
        ('child', {'context': 'child'}, 'NotAllowed', AL + ['R15', 'R15 exact']),
        ('reviewer-worktree', {'context': 'reviewer-worktree'}, 'NotAllowed', AL + ['R15', 'R15 exact']),
        ('plugin', {'context': 'plugin'}, 'NotAllowed', AL + ['R15', 'R15 exact']),
    ]:
        row('allowed', name, src, dict(base, **over), exp)

    # make, c1
    MK = ['§4 make', '§4 no lock']
    for name, lock, a, r, exp, src in [
        ('none', True, None, None, 'Create', MK),
        ('active', True, 'k1', None, {'Answer': 'k1'}, MK),
        ('retiring', True, None, 'k1', 'NoAnswer', MK + ['§4 state']),
        ('both', True, 'k2', 'k1', 'NoAnswer', MK + ['§4 state', 'C1']),
        ('no-lock', False, None, None, 'Failed', MK),
        ('active-no-key', True, 'no-key', None, 'Failed', MK + ['R12']),
        ('retiring-unreadable', True, None, 'unreadable', 'Failed', MK + ['R12']),
        ('retiring-beside-active-no-key', True, 'no-key', 'k1', 'NoAnswer', MK + ['§4 state', 'R12 exact']),
    ]:
        row('make', name, src, {'lock': lock, 'arena.key': a, 'arena.key.retiring': r}, exp)
    for name, mk, us, exp in [
        ('create', 'Create', None, {'Remember': 'new'}),
        ('answer-usable', {'Answer': 'k1'}, 'Usable', {'Remember': 'k1'}),
        ('answer-not-usable', {'Answer': 'k1'}, 'NotUsable', 'Nothing'),
        ('no-answer', 'NoAnswer', None, 'Nothing'),
        ('failed', 'Failed', None, 'Nothing'),
    ]:
        row('c1', name, ['C1', '§4 make'] + (['§4 no lock'] if mk == 'Failed' else []), {'make': mk, 'usable': us}, exp,
            'a key that make created names the run\'s intake, so it is usable' if mk == 'Create' else '')

    # retire, drop
    RT = ['§4 retire', '§4 no change', '§4 no lock']
    for name, lock, a, r, exp, extra in [
        ('holds-k', True, 'k1', None, 'Rename', []),
        ('other-key', True, 'k2', None, 'NoChange', []),
        ('none', True, None, None, 'NoChange', []),
        ('retiring-there-same', True, 'k1', 'k1', 'NoChange', []),
        ('retiring-there-other', True, 'k1', 'k2', 'NoChange', []),
        ('already-retiring', True, None, 'k1', 'NoChange', []),
        ('no-lock', False, 'k1', None, 'Failed', []),
        ('active-no-key', True, 'no-key', None, 'Failed', ['R12']),
        ('retiring-no-key', True, 'k1', 'no-key', 'Failed', ['R12']),
        ('retiring-beside-active-no-key', True, 'no-key', 'k1', 'NoChange', ['R12 exact']),
    ]:
        row('retire', name, RT + extra, {'k': 'k1', 'lock': lock, 'arena.key': a, 'arena.key.retiring': r}, exp)
    DR = ['§4 drop', '§4 no change', '§4 no lock']
    for name, lock, a, r, exp, extra in [
        ('holds-k', True, None, 'k1', 'RemoveFolderThenFile', []),
        ('holds-k-beside-active', True, 'k2', 'k1', 'RemoveFolderThenFile', []),
        ('other-key', True, None, 'k2', 'NoChange', []),
        ('active-only', True, 'k1', None, 'NoChange', []),
        ('none', True, None, None, 'NoChange', []),
        ('no-lock', False, None, 'k1', 'Failed', []),
        ('retiring-no-key', True, None, 'no-key', 'Failed', ['R12']),
        ('holds-k-beside-active-no-key', True, 'no-key', 'k1', 'RemoveFolderThenFile', ['R12 exact']),
    ]:
        row('drop', name, DR + extra, {'k': 'k1', 'lock': lock, 'arena.key': a, 'arena.key.retiring': r}, exp)

    # c1e
    for name, rem, view, exp, extra in [
        ('same-active', 'k1', {'Active': 'k1'}, {'Mark': 'k1'}, []),
        ('other-active', 'k1', {'Active': 'k2'}, 'NoMark', []),
        ('nothing-remembered', None, {'Active': 'k1'}, 'NoMark', []),
        ('retiring', 'k1', {'Retiring': 'k1'}, 'NoMark', ['G6']),
        ('none', 'k1', 'None', 'NoMark', []),
        ('failed', 'k1', 'Failed', 'NoMark', ['E1']),
        ('no-key', 'k1', {'NoKey': 'arena.key'}, 'NoMark', ['R12']),
    ]:
        row('c1e', name, ['C1e'] + extra, {'remembered': rem, 'view': view}, exp)

    # c0 - the sender's plan
    def plan(folders=(), files=(), send=(), c5=None):
        return {'remove_folders': sorted(folders), 'remove_files': sorted(files), 'send': sorted(send), 'c5': c5}
    NOTHING = plan()
    L_MIX = [
        {'folder': 'k1', 'files': [
            {'file': 'm1', 'message': True, 'due': NOW - 10},
            {'file': 'm2', 'message': True, 'due': NOW + 100},
            {'file': 'm3', 'message': True, 'due': NOW - 10},
            {'file': 'm3.ok', 'message': True},
            {'file': 'm4.ok', 'message': True},
            {'file': 'm5', 'message': False},
            {'file': 'm6.ok', 'message': False},
            {'file': 'm7', 'message': True, 'due': 0},
        ]},
        {'folder': 'k2', 'files': [{'file': 'm8', 'message': True, 'due': NOW - 10}]},
        {'folder': 'v9', 'files': []},
    ]
    C0 = ['C0']
    base = {'allowed': True, 'try_lock': True, 'view': {'Active': 'k1'}, 'usable': 'Usable', 'now': NOW, 'listing': L_MIX}
    for name, over, exp, src, why in [
        ('active-usable', {}, plan(['k2', 'v9'], ['k1/m5', 'k1/m6.ok', 'k1/m3'], ['k1/m1', 'k1/m7']),
         C0 + ['§4 other voters', '§4 no message', 'E10', 'C3'],
         'other voters\' folders go; in its own folder the files that are no message go, and a queued m3 beside m3.ok '
         'goes unsent (E10); m1 and m7 are due, m2 is not'),
        ('not-allowed', {'allowed': False}, NOTHING, C0 + ['note h', 'NP10', 'G1'], 'only the sender of an allowed run'),
        ('try-lock-held', {'try_lock': False}, NOTHING, ['R13', 'R13 stop'], 'another sender holds the folder'),
        ('failed-read', {'view': 'Failed', 'usable': 'NotUsable'}, NOTHING, ['E1'], '"a sender does nothing"'),
        ('no-key', {'view': {'NoKey': 'arena.key'}, 'usable': 'NotUsable'}, NOTHING, ['R12', 'note e'], 'a failed step'),
        ('none', {'view': 'None', 'usable': 'NotUsable'}, plan(['k1', 'k2', 'v9']), C0,
         '"removes every folder under arena-msg/"'),
        ('none-empty', {'view': 'None', 'usable': 'NotUsable', 'listing': []}, NOTHING, C0, 'no folder: nothing to do'),
        ('active-not-usable', {'usable': 'NotUsable', 'listing': L_MIX},
         NOTHING, C0 + ['note d', 'NP10', 'R27'],
         '"k not usable: nothing" - nothing is sent and nothing removed, not even another voter\'s folder (R27)'),
        ('retiring', {'view': {'Retiring': 'k1'}, 'usable': 'NotUsable', 'listing': L_MIX},
         plan([], [], [], 'k1'), C0 + ['C5', 'note d', 'R27'],
         '"C5 - whatever the folders hold; no case message is sent"; a sender with a retiring key removes nothing (R27)'),
        ('due-now', {'listing': [{'folder': 'k1', 'files': [{'file': 'm1', 'message': True, 'due': NOW},
                                                         {'file': 'm2', 'message': True, 'due': NOW + 1}]}]},
         plan([], [], ['k1/m1']), C0 + ['R26'], 'due at most now: m1 (due now) is sent, m2 (one second later) is not'),
        ('due-cap-over', {'listing': [{'folder': 'k1', 'files': [{'file': 'm1', 'message': True, 'due': NOW + 2 * DAY + 1}]}]},
         plan([], [], ['k1/m1']), C0 + ['R14'], 'more than two days ahead of now counts as due'),
        ('due-cap-at', {'listing': [{'folder': 'k1', 'files': [{'file': 'm1', 'message': True, 'due': NOW + 2 * DAY}]}]},
         NOTHING, C0 + ['R14'], 'exactly two days ahead is not more than two days: not due'),
        ('ok-only-not-sent', {'listing': [{'folder': 'k1', 'files': [{'file': 'm1.ok', 'message': True}]}]},
         NOTHING, C0 + ['C3', '§4 ok row'], 'an acknowledged file is never sent'),
        ('ok-unreadable-withholds', {'listing': [{'folder': 'k1', 'files': [
            {'file': 'm1', 'message': True, 'due': NOW - 10}, {'file': 'm1.ok', 'unreadable': True},
            {'file': 'm2', 'message': False}, {'file': 'm2.ok', 'unreadable': True},
            {'file': 'm3', 'unreadable': True}]}]},
         NOTHING, C0 + ['R44', 'R44 pair', 'E10', '§4 no message'],
         'an .ok that cannot be read withholds the file of its name - a due message, and one that is none - from sending '
         'and from removal; a file that cannot be read is neither sent nor removed'),
        ('ok-no-message-no-authority', {'listing': [{'folder': 'k1', 'files': [
            {'file': 'm1', 'message': True, 'due': NOW - 10}, {'file': 'm1.ok', 'message': False}]}]},
         plan([], ['k1/m1.ok'], ['k1/m1']), C0 + ['R44', 'R44 no message', '§4 no message'],
         'an .ok that is no message goes as no message; its queued copy is handled as if alone: due, sent'),
    ]:
        row('c0', name, src, dict(base, **over), exp, why)

    # stops (R13)
    for name, st, conf, exp in [
        ('no-answer', None, False, 'Stop'), ('503', 503, False, 'Stop'), ('429', 429, False, 'Stop'),
        ('200-confirmed', 200, True, 'GoOn'), ('200-not-confirmed', 200, False, 'GoOn'),
        ('400', 400, False, 'GoOn'), ('401', 401, False, 'GoOn'), ('403', 403, False, 'GoOn'), ('404', 404, False, 'GoOn'),
        ('409', 409, False, 'GoOn'), ('413', 413, False, 'GoOn'), ('500', 500, False, 'GoOn'), ('502', 502, False, 'GoOn'),
        ('410', 410, False, 'Stop'),
    ]:
        row('stops', name, ['R13 stop'] + (['R28', 'C7'] if st == 410 else []), {'status': st, 'confirmed': conf}, exp,
            'R28: after a 410 the sender does C7 and sends no further case message in that run' if st == 410 else '')

    # message_file (section 4's message bytes)
    led = json.loads((ROOT / 'crates' / 'c3-votes' / 'vectors' / 'ledger.json').read_text(encoding='utf-8'))
    snap = led['vectors'][0]['expect']['snapshot']
    body, nm = snap['body'], snap['name']
    Pov = P_over(led['vectors'][0]['expect']['case'], 1)
    body_ov, nm_ov = c3_body(KEY_A, Pov), sha(Pov)
    MF = ['§4 message bytes', '§4 no message']
    VA, VB = KEY_A.voter, KEY_B.voter
    for name, folder, fname, data, exp, extra in [
        ('queued', VA, nm, '%d\n%s\n' % (NOW, body), {'Message': {'name': nm, 'ok': False, 'due': NOW}}, []),
        ('ok', VA, nm + '.ok', '%d\n%s\n' % (NOW, body), {'Message': {'name': nm, 'ok': True, 'due': NOW}}, []),
        ('over', VA, nm_ov, '0\n%s\n' % body_ov, {'Message': {'name': nm_ov, 'ok': False, 'due': 0}}, ['§7 forms']),
        ('other-name', VA, nm_ov, '%d\n%s\n' % (NOW, body), 'NoMessage', []),
        ('upper-case-name', VA, nm.upper(), '%d\n%s\n' % (NOW, body), 'NoMessage', ['§1 hex']),
        ('ok-twice', VA, nm + '.ok.ok', '%d\n%s\n' % (NOW, body), 'NoMessage', []),
        ('other-voter', VB, nm, '%d\n%s\n' % (NOW, body), 'NoMessage', []),
        ('no-final-line-feed', VA, nm, '%d\n%s' % (NOW, body), 'NoMessage', []),
        ('two-final-line-feeds', VA, nm, '%d\n%s\n\n' % (NOW, body), 'NoMessage', []),
        ('crlf', VA, nm, '%d\r\n%s\r\n' % (NOW, body), 'NoMessage', []),
        ('due-not-a-number', VA, nm, 'soon\n%s\n' % body, 'NoMessage', []),
        ('due-empty', VA, nm, '\n%s\n' % body, 'NoMessage', []),
        ('body-white-space', VA, nm, '%d\n%s\n' % (NOW, body.replace('{"key"', '{ "key"', 1)), 'NoMessage', ['§7 forms']),
        ('empty', VA, nm, '', 'NoMessage', []),
        ('due-plus-sign', VA, nm, '+%d\n%s\n' % (NOW, body), 'NoMessage', ['R33', 'R4']),
        ('due-leading-zero', VA, nm, '0%d\n%s\n' % (NOW, body), 'NoMessage', ['R33', 'R4']),
        ('due-negative', VA, nm, '-5\n%s\n' % body, 'NoMessage', ['R33', 'R4']),
        ('due-past-u64', VA, nm, '%d\n%s\n' % (2 ** 64, body), 'NoMessage', ['R33', 'R4']),
        ('due-u64-max', VA, nm, '%d\n%s\n' % (2 ** 64 - 1, body), {'Message': {'name': nm, 'ok': False, 'due': 2 ** 64 - 1}}, ['R33', 'R4']),
        ('bad-signature', VA, nm, '%d\n%s\n' % (NOW, body[:-3] + ('1' if body[-3] == '0' else '0') + body[-2:]),
         {'Message': {'name': nm, 'ok': False, 'due': NOW}}, ['R33']),
        ('forget-payload', VA, sha(V.P_FORGET), '%d\n%s\n' % (NOW, c3_body(KEY_A, V.P_FORGET)), 'NoMessage', ['R33', '§7 forms']),
    ]:
        row('message_file', name, MF + extra, {'folder': folder, 'file': fname, 'text': data}, exp)

    # c2_write
    C2 = ['C2', 'G5']
    A, U, N, M = 'absent', 'unreadable', 'no-message', 'message'
    R44C = ['R44', 'R44 c2']
    for name, view, us, case, q, ok, exp, src in [
        ('write', {'Active': 'k1'}, 'Usable', 'snapshot', A, A, 'Write', C2),
        ('queued-there', {'Active': 'k1'}, 'Usable', 'snapshot', M, A, 'Skip', C2),
        ('ok-there', {'Active': 'k1'}, 'Usable', 'snapshot', A, M, 'Skip', C2),
        ('both-there', {'Active': 'k1'}, 'Usable', 'snapshot', M, M, 'RemoveQueued', C2 + ['E10']),
        ('no-snapshot', {'Active': 'k1'}, 'Usable', 'no-snapshot', A, A, 'Nothing', C2 + ['G1']),
        ('no-snapshot-both-there', {'Active': 'k1'}, 'Usable', 'no-snapshot', M, M, 'Nothing', C2 + ['R30', 'E10']),
        ('not-usable', {'Active': 'k1'}, 'NotUsable', 'snapshot', A, A, 'Nothing', C2),
        ('none', 'None', 'NotUsable', 'snapshot', A, A, 'Nothing', C2),
        ('retiring', {'Retiring': 'k1'}, 'NotUsable', 'snapshot', A, A, 'Nothing', C2),
        ('failed-read', 'Failed', 'NotUsable', 'snapshot', A, A, 'Failed', C2 + ['E1']),
        ('no-key', {'NoKey': 'arena.key'}, 'NotUsable', 'snapshot', A, A, 'Failed', C2 + ['R12']),
        # R44: a queued file that is no message is replaced unless a message or an unreadable `.ok` stands beside it;
        # an `.ok` that is no message has no authority
        ('queued-no-message', {'Active': 'k1'}, 'Usable', 'snapshot', N, A, 'Write', C2 + R44C),
        ('ok-no-message', {'Active': 'k1'}, 'Usable', 'snapshot', A, N, 'Write', C2 + R44C + ['R44 no message']),
        ('both-no-message', {'Active': 'k1'}, 'Usable', 'snapshot', N, N, 'Write', C2 + R44C + ['R44 no message']),
        ('queued-no-message-ok-there', {'Active': 'k1'}, 'Usable', 'snapshot', N, M, 'Skip', C2 + R44C),
        ('queued-no-message-ok-unreadable', {'Active': 'k1'}, 'Usable', 'snapshot', N, U, 'Skip', C2 + R44C + ['R44 pair']),
        ('ok-unreadable', {'Active': 'k1'}, 'Usable', 'snapshot', A, U, 'Skip', C2 + R44C + ['R44 pair']),
        ('queued-ok-unreadable', {'Active': 'k1'}, 'Usable', 'snapshot', M, U, 'Skip', C2 + R44C + ['R44 pair']),
        ('queued-unreadable', {'Active': 'k1'}, 'Usable', 'snapshot', U, A, 'Skip', C2 + ['R44']),
        ('queued-ok-no-message', {'Active': 'k1'}, 'Usable', 'snapshot', M, N, 'Skip', C2 + ['R44', 'R44 no message']),
    ]:
        row('c2_write', name, src, {'view': view, 'usable': us, 'case': case, 'queued': q, 'ok': ok}, exp)

    # prune
    PR = ['§4 prune', '§4 prune not']
    new = {'form': 'case', 'case': 'c1', 'seen': ['t1', 't2', 't3']}

    def f_(file, form, case, seen=None):
        d = {'file': file, 'form': form, 'case': case}
        if seen is not None:
            d['seen'] = seen
        return d
    folder = [f_('a.ok', 'case', 'c1', ['t1', 't2']), f_('b.ok', 'case', 'c1', ['t1', 't2', 't3']),
              f_('c.ok', 'case', 'c1', ['t1', 't2', 't3', 't4']), f_('d.ok', 'case', 'c1', ['t1', 't4']),
              f_('e.ok', 'case', 'c2', ['t1']), f_('f', 'case', 'c1', ['t1']), f_('g.ok', 'over', 'c1'),
              f_('h.ok', 'case', 'c1', ['t3'])]
    row('prune', 'mixed', PR, {'new': new, 'folder': folder}, {'MayRemove': ['a.ok', 'h.ok']},
        'a.ok and h.ok: acknowledged, same case, strict subset. b.ok equal, c.ok superset, d.ok not a subset, e.ok another '
        'case, f queued, g.ok an over file')
    for name, fl, exp in [('strict-subset', [folder[0]], ['a.ok']), ('equal', [folder[1]], []),
                          ('superset', [folder[2]], []), ('overlap', [folder[3]], []), ('other-case', [folder[4]], []),
                          ('queued', [folder[5]], []), ('over-file', [folder[6]], [])]:
        row('prune', name, PR, {'new': new, 'folder': fl}, {'MayRemove': exp})
    row('prune', 'new-over', PR, {'new': {'form': 'over', 'case': 'c1'}, 'folder': [folder[0], folder[7]]}, {'MayRemove': []},
        'only a snapshot of the case form prunes')
    # R44, E10 before K6: never while a file named <name> is listed, in any state; an `.ok` that holds no message is none
    PRP = PR + ['R44', 'R44 prune', 'E10']
    for name, companion in [('companion-queued', f_('a', 'case', 'c1', ['t1', 't2'])),
                            ('companion-no-message', {'file': 'a', 'form': 'no-message'}),
                            ('companion-unreadable', {'file': 'a', 'form': 'unreadable'})]:
        row('prune', name, PRP, {'new': new, 'folder': [folder[0], companion, folder[7]]}, {'MayRemove': ['h.ok']},
            'a.ok stays while a file named a is listed; h.ok goes')
    row('prune', 'ok-no-message', PR + ['R44'], {'new': new, 'folder': [{'file': 'a.ok', 'form': 'no-message'}]},
        {'MayRemove': []}, 'an .ok that is no message is not a snapshot of the case')
    row('prune', 'ok-unreadable', PR + ['R44'], {'new': new, 'folder': [{'file': 'a.ok', 'form': 'unreadable'}]},
        {'MayRemove': []}, 'an .ok that cannot be read is nothing prune may decide on')

    # on_answer: every vector of answers.json in the case column and in the forget column
    ans = json.loads((ROOT / 'crates' / 'c3-votes' / 'vectors' / 'answers.json').read_text(encoding='utf-8'))
    OA = ['§7 answers']

    def case_col(cls, delay, file, signer='k1'):
        key = {'C7': signer} if cls == '410' else None
        # R44: the queued file is acted on only while it is a message; an `.ok` that cannot be read vetoes,
        # one that is no message has no authority
        if file in ('gone', 'ok', 'ok-unreadable', 'queued-no-message', 'queued-unreadable'):
            return {'file': 'Keep', 'key': key, 'exit': None}
        if file == 'both':
            return {'file': 'RemoveQueued', 'key': key, 'exit': None}
        f = {'confirmed': 'RenameOk', '410': 'Keep', 'refused-for-good': {'DueAt': NOW + DAY}, '409': 'Keep',
             '404': 'Keep', '429': {'DueAt': NOW + (delay or 0)}, 'anything-else': 'Keep'}[cls]
        return {'file': f, 'key': key, 'exit': None}

    def forget_col(cls, by, signer='k1'):
        if cls == 'confirmed':
            return {'file': None, 'key': {'Drop': signer}, 'exit': None}
        return {'file': None, 'key': None, 'exit': 'Nonzero' if by == 'c4' else None}

    for v in ans['vectors']:
        kind, cls, delay = v['request']['kind'], v['expect']['row'], v['expect'].get('delay')
        for col in ('case', 'forget'):
            if cls == 'confirmed' and kind != col:
                continue          # a confirmed answer to another kind of request has no meaning in this column
            inp = {'kind': col, 'answer': v['name'], 'class': cls, 'now': NOW, 'signed_by': 'k1'}
            if delay is not None:
                inp['delay'] = delay
            src = OA + (['R4'] if cls == '429' else []) + (['C7'] if cls == '410' and col == 'case' else [])
            if col == 'case':
                inp['file'] = 'queued'
                row('on_answer', 'case-' + v['name'], src + ['C3', '§4 message row'], inp, case_col(cls, delay, 'queued'))
            else:
                inp['by'] = 'c4'
                row('on_answer', 'forget-' + v['name'], src + ['C5', '§7 exit'], inp, forget_col(cls, 'c4'))
    # one answer of each class: the forget column of a sender, and the files of E10
    reps = {}
    for v in ans['vectors']:
        if v['request']['kind'] in ('case', 'forget'):
            reps.setdefault((v['request']['kind'], v['expect']['row']), v)
    classes = ['confirmed', '410', 'refused-for-good', '409', '404', '429', 'anything-else']
    for cls in classes:
        v = reps.get(('forget', cls)) or reps.get(('case', cls))
        if cls == 'confirmed':
            v = reps[('forget', 'confirmed')]
        inp = {'kind': 'forget', 'answer': v['name'], 'class': cls, 'now': NOW, 'signed_by': 'k1', 'by': 'sender'}
        if v['expect'].get('delay') is not None:
            inp['delay'] = v['expect']['delay']
        row('on_answer', 'forget-by-sender-' + cls, OA + ['C5', '§7 exit', 'C0'], inp, forget_col(cls, 'sender'))
        vc = reps[('case', cls)]
        for file in ('gone', 'ok', 'both', 'ok-unreadable', 'ok-no-message', 'queued-no-message', 'queued-unreadable'):
            inp = {'kind': 'case', 'answer': vc['name'], 'class': cls, 'now': NOW, 'signed_by': 'k1', 'file': file}
            if vc['expect'].get('delay') is not None:
                inp['delay'] = vc['expect']['delay']
            r44 = {'ok-unreadable': ['R44', 'R44 pair'], 'ok-no-message': ['R44', 'R44 no message'],
                   'queued-no-message': ['R44'], 'queued-unreadable': ['R44']}.get(file, [])
            row('on_answer', 'case-file-%s-%s' % (file, cls), OA + ['E10', 'C3'] + (['C7'] if cls == '410' else []) + r44,
                inp, case_col(cls, vc['expect'].get('delay'), file))

    # c7
    for name, view, exp, extra in [
        ('none', 'None', 'Nothing', []), ('active-same', {'Active': 'k1'}, {'RetireThenC5': 'k1'}, []),
        ('active-other', {'Active': 'k2'}, 'Nothing', []), ('retiring-same', {'Retiring': 'k1'}, {'C5': 'k1'}, []),
        ('retiring-other', {'Retiring': 'k2'}, 'Nothing', []), ('failed-read', 'Failed', 'Failed', ['E1']),
        ('no-key', {'NoKey': 'arena.key'}, 'Failed', ['R12']),
    ]:
        row('c7', name, ['C7'] + extra, {'j': 'k1', 'view': view}, exp)

    # c4
    for rnd in (1, 8):
        for name, view, exp, extra in [
            ('none', 'None', 'EndZero', []), ('active', {'Active': 'k1'}, {'Retire': 'k1'}, ['note a']),
            ('retiring', {'Retiring': 'k1'}, {'C5': 'k1'}, []), ('failed-read', 'Failed', {'Nonzero': 'read'}, ['E1', 'note b']),
            ('no-key-active', {'NoKey': 'arena.key'}, {'Nonzero': 'arena.key'}, ['R12', 'note b']),
            ('no-key-retiring', {'NoKey': 'arena.key.retiring'}, {'Nonzero': 'arena.key.retiring'}, ['R12', 'note b']),
        ]:
            row('c4', 'round-%d-%s' % (rnd, name), ['C4', 'note b', 'R29'] + extra, {'round': rnd, 'allowed': True, 'view': view}, exp)
    for name, view, exp, extra in [
        ('none', 'None', 'EndZero', []), ('active', {'Active': 'k1'}, {'Nonzero': 'rounds'}, []),
        ('retiring', {'Retiring': 'k1'}, {'Nonzero': 'rounds'}, []), ('failed-read', 'Failed', {'Nonzero': 'read'}, ['E1']),
        ('no-key-active', {'NoKey': 'arena.key'}, {'Nonzero': 'arena.key'}, ['R12', 'R12 exact']),
        ('no-key-retiring', {'NoKey': 'arena.key.retiring'}, {'Nonzero': 'arena.key.retiring'}, ['R12', 'R12 exact']),
    ]:
        row('c4', 'round-9-%s' % name, ['C4', 'note b', 'R29'] + extra, {'round': 9, 'allowed': True, 'view': view}, exp,
            'R29: after the eighth round\'s action one more read decides: no key file - zero; anything else - nonzero')
    for name, view, exp in [('none', 'None', 'EndZero'), ('active', {'Active': 'k1'}, {'Retire': 'k1'}),
                            ('retiring', {'Retiring': 'k1'}, {'C5': 'k1'})]:
        row('c4', 'not-allowed-' + name, ['C4', 'G1'], {'round': 1, 'allowed': False, 'view': view}, exp,
            'C4 runs "in any run", whatever the switches say')
    for name, step, res, exp, extra in [
        ('retire-renamed', 'retire', 'Rename', 'ReadAgain', []),
        ('retire-no-change', 'retire', 'NoChange', 'ReadAgain', []),
        ('retire-failed', 'retire', 'Failed', {'Nonzero': 'step'}, ['note a']),
        ('forget-confirmed', 'forget', 'Confirmed', {'Drop': 'k1'}, ['C5']),
        ('forget-not-confirmed', 'forget', 'NotConfirmed', {'Nonzero': 'step'}, ['C5', '§7 exit']),
        ('drop-removed', 'drop', 'RemoveFolderThenFile', 'ReadAgain', []),
        ('drop-no-change', 'drop', 'NoChange', 'ReadAgain', []),
        ('drop-failed', 'drop', 'Failed', {'Nonzero': 'step'}, []),
    ]:
        row('c4_after', name, ['C4', 'note b'] + extra, {'step': step, 'result': res, 'k': 'k1'}, exp)

    return {'about': 'The client\'s rows as data: inputs and the named result of each pure function of the page\'s '
                     'shape (docs/votes-client.md). See README.md.',
            'keys': {'k1': 'a key file that holds a key (its voter is v(k1))', 'k2': 'another key',
                     'v9': 'the voter of no key file on this machine'},
            'now': NOW, 'vectors': VX}


def self_check_rows(rows):
    """A second reading of the few rows that are pure arithmetic over the inputs."""
    for v in rows['vectors']:
        i, e = v['input'], v['expect']
        if v['fn'] == 'usable':
            def norm(x):
                x = trim(x)
                while x.endswith('/'):
                    x = x[:-1]
                return x
            ok = isinstance(i['view'], dict) and 'Active' in i['view'] and norm(i['key_intake']) == norm(i['run_intake'])
            assert e == ('Usable' if ok else 'NotUsable'), v['name']
        if v['fn'] == 'c0' and v['name'].startswith('rows-c0-due-cap'):
            due = i['listing'][0]['files'][0]['due']
            assert (e['send'] != []) == (due - i['now'] > 2 * DAY), v['name']
        if v['fn'] == 'message_file' and e != 'NoMessage':
            due, rest = i['text'].split('\n', 1)
            assert rest.endswith('\n') and int(due) == e['Message']['due']
    names = [v['name'] for v in rows['vectors']]
    assert len(names) == len(set(names))


def self_check_keyfile(kf):
    HEX64 = re.compile(r'[0-9a-fA-F]{64}')
    for v in kf['vectors']:
        if v['group'] != 'read':
            continue
        try:
            data = bytes.fromhex(v['input']['hex']).decode('utf-8')
        except UnicodeDecodeError:
            assert v['expect'] == 'NoKey', v['name']
            continue
        if data.startswith('\ufeff'):
            data = data[1:]
        lines = data.split('\n')
        l1 = trim(lines[0])
        l2 = trim(lines[1]) if len(lines) > 1 else ''
        got = {'Key': {'seed': l1.lower(), 'intake': l2}} if HEX64.fullmatch(l1) and l2 else 'NoKey'
        assert got == v['expect'], v['name']


# ============================================================================ README.md

README = r'''# Test vectors - the C3 client of the arena votes, variant B

Written from the frozen text `.collab/arena/votes-b.md`, the rulings R1..R37 (`.collab/votes-b/state.md`) and the page
`docs/votes-client.md` by `.collab/votes-b/tools/vectors_client.py`, whose author does not read the client's code. Do
not edit these files by hand: change the generator and run, from the repository root,

    python -X utf8 .collab/votes-b/tools/vectors_client.py

(Python 3 and `cryptography`; it imports the helpers of `vectors.py` and changes neither that script's output nor
anything under `crates/c3-votes/`; a second run changes no byte). The crate's own vectors stay in
`crates/c3-votes/vectors/`; `rows.json` names vectors of its `answers.json` by name.

Common to the three files: every vector has a unique `name` and a `source` - a list of ids, each a sentence, table row,
erratum or ruling; the table at the end of this page gives each id with the words it stands for (the generator checks
that every id is in the table and that its words occur in the text or the rulings). `why`, where present, is prose. A
named result is written as serde writes an externally tagged enum: a variant without data is a string (`"None"`), a
variant with one value an object of one member (`{"Active": "k1"}`). JSON `null` is "none" / "no value".

## ledger2.json

The format of `crates/c3-votes/vectors/ledger.json` (its README says what each member means), with the same key A
(`key`: seed 000102..1f) and `rules: 1`. What differs:

- each vector has `group` (`r20`, `r25`, `r34`, `r36`, `r21`, `r22`, `e9`, `e2`) and `source`;
- `expect` has three forms: the object of `ledger.json` (the task has one case); `{"cases": [...]}` - the task has
  several, each in that same shape; compare them as a set by `case` (`ledger2-r34-number-and-empty-two-cases`);
  the string `"TaskNotRead"` - stage 1 cannot read the task's `findings.json`, so the task has no cases and no snapshot
  is made of it in that run, which C2 says once (R36; `ledger2-r36-event-not-object`);
- numbers in `sessions_json` are written as spelled: `3.0`, `1e2`, `-0` and `18446744073709551616` stand in the file
  so. R20 made exact: a number spelled with digits only whose value is at most 2^64-1 is an integer (its decimal);
  every other number is empty - with serde_json, exactly the numbers for which `is_u64()` holds;
- R25: which replies are eligible, the grouping, the order (`n` as stage 1 holds it - an integer that fits i64, else 0 -
  then `consult_id` as stage 1 reads it, then the file's order, R36), which finding a finding id names and the links are
  STAGE 1's reading of the records; the texts of replies, findings and events are section 8's texts of the RAW values
  (R20). R34: the case digest is over the key by which stage 1 grouped the case - purpose, brief_sha256, tree_sha256,
  base_commit, diff.sha256, each a string trimmed, a number as serde_json prints it (`-7`, `7.5`, `3.0`; `1e2` is
  `100.0`, `-0` is `-0.0`, 2^64 is `1.8446744073709552e+19`: serde_json 1.0.151 with zmij 1.0.23, as `Cargo.lock` pins
  them), anything else empty. Vectors whose expectation rests on stage 1's own
  coercion name one of the `stage 1 ...` sources (crates/c3-core at commit b66f5354cee0, the branch's HEAD when they were written; see the table);
- `expect.replies` and `expect.evidence.replies[].consult_id` hold the consult id AS SECTION 8 READS IT (R20);
  `expect.names` is keyed by that string;
- `name_table` (only `ledger2-r22-names-coincide*`): a SUBSTITUTED name function - the model as section 8 gives it ->
  the token. A test passes it in place of the build's tables; one that cannot, skips these vectors. (The build's own
  tables give no two players of one case one name, so R22's empty outcome is reachable only this way.)
- `published` (only `e9`): a list of `[class, model]` that a catalog might have published. E9: it takes no part. A test
  of the build's name function feeds it where a published list would go and must get `expect.names` unchanged.

How the members were made: `replies`, `findings_used`, `mine`, `whole`, `contested`, `decided`, `player_keys`, `names`
and `outcome` are written by hand from the text (each vector's `why` works them out); `digest`, `case`, `evidence`,
`seen`, `stage1` and `snapshot` are computed, and the generator re-derives everything a second way and asserts that
both agree (the same second way reproduces every vector of `ledger.json`). `stage1` follows the shape of `ledger.json`;
`stage1.players[].n` is the entry's `n` as stage 1 holds it (R25); `stage1.players[].name` is the name stage 1 SHOWS
(`model_key_name`: the last path part, one reasoning level dropped), which is never sent - the payload's names are in
`outcome`.

Groups:
- `r20` - an unexpected JSON type (R20 made exact). `n`: a case of one reply; `consult_id`: the third reply of
  ledger-main (its `n` is 3), its mark made over the consult id as section 8 reads it; `members-<type>`: every other
  value of the LEDGER ENTRY that section 8 reads (reviewer.provider, engine_run.model_resolved, the five coordinator
  members, a finding id in `finding_ids`, purpose, base_commit, diff.sha256) of one type - and in `members-string`
  also the finding's severity and the members of a third event (with another type there stage 1 does not read
  findings.json, R36); `arena-*`: a mark that is not a string; `parents-not-objects`, `slot-not-list`: R20's parent and list rules.
  Types: a string with E11 white space at both ends, an integer, 2^64-1, 2^64, `3.0`, `1e2`, `-0`, a negative, a
  fraction, `true`, `false`, `null`, an array, an object.
- `r25` - where stage 1's reading and section 8's differ: a non-integer `n` in the order (a string, a negative, a
  fraction, `3.0`), numbers in purpose / brief / tree, finding ids in another case, padded or not a string, a link
  in another case.
- `r34` - the case key of mixed types: `"-1"` and `-1` are one case with one id; `-1` and an empty string are two.
- `r36` - a `findings.json` stage 1 cannot read; replies tied on `n` and `consult_id`; the order by a `consult_id` that
  is a number.
- `r21` - the history wins over the stored `status`, `judged`, `same_as`; `--severity none`; a rejection that drops the
  judged severity; a link set and cut (the evidence still follows it).
- `r22` - the name is `player_key(token)`: a reasoning level and a path part dropped; two players with one name.
- `e9` - a model only a published list knows: `other`, the empty outcome.
- `e2` - three replies of one player with one `n`, the file order against the (`n`, `consult_id`) order.

## keyfile.json

`vectors[]`, two groups:
- `write`: `input.seed` (64 hex) and `input.intake` -> `expect.hex` / `expect.text`, the bytes C3 writes (section 4).
- `read`: `input.hex` (the file's bytes; `input.text` is the same bytes as UTF-8, for reading only) -> `expect`:
  `{"Key": {"seed": <64 lowercase hex>, "intake": <line 2 with white space at both ends removed>}}` or `"NoKey"`.
  R31: a file that is not UTF-8 text holds no key; ONE byte-order mark (U+FEFF) is removed, only at the very start of
  the file; lines end at a line feed (U+000A); then white space at both ends of each of the two lines is removed (E11's
  white space - Unicode White_Space, what Rust's `str::trim` removes); the intake is line 2 as it then stands, which
  `usable` judges. A mark on line 2 is part of the intake (R35). `"NoKey"` is a file that does not hold a key (NP2; R12 makes that a failed step for every row).

## rows.json

`keys`: the labels `k1`, `k2` (keys whose files are meant) and `v9` (a voter of no key file); `now`: the clock value of
every vector that needs one. Each vector has `fn` (the function), `input` and `expect`. The inputs, by function:

| fn | input | expect |
|---|---|---|
| `key_view` | `lock` (bool: the lock `arena.key.lock` was got), `arena.key`, `arena.key.retiring`: each `null` (no file), a key label (the file holds that key), `"no-key"` (it holds no key), `"unreadable"` (it cannot be read now) | `"None"`, `{"Active": k}`, `{"Retiring": k}`, `{"NoKey": <file name>}` (R12: a failed step that names the file), `"Failed"` (E1) |
| `usable` | `view` (a `key_view` result), `key_intake` (the key's intake; `null` without a key), `run_intake` | `"Usable"`, `"NotUsable"` (R37: of both addresses white space at both ends is removed first, then slashes at the end) |
| `allowed` | `build_on`, `telemetry_on` (the run's telemetry switch, R16), `notice_level` (`null` - no record, an integer - the level the marker says, `"other"` - another content, `"unreadable"`; R32: 2 or more is on record), `context` (`run`, `child`, `reviewer-worktree`, `plugin`) | `"Allowed"`, `"NotAllowed"` |
| `make` | `lock`, `arena.key`, `arena.key.retiring` as for `key_view` | `"Create"` (create `arena.key`), `{"Answer": k}`, `"NoAnswer"`, `"Failed"` |
| `c1` | `make` (a `make` result), `usable` (of the answered key; `null` where none) | `{"Remember": k}` (`"new"`: the created key), `"Nothing"` |
| `retire` | `k`, `lock`, `arena.key`, `arena.key.retiring` | `"Rename"`, `"NoChange"`, `"Failed"` |
| `drop` | `k`, `lock`, `arena.key`, `arena.key.retiring` | `"RemoveFolderThenFile"`, `"NoChange"`, `"Failed"` |
| `c1e` | `remembered` (a key label or `null`), `view` (the end-read) | `{"Mark": k}`, `"NoMark"` |
| `c0` | `allowed`, `try_lock` (the sender's try-lock was got), `view`, `usable`, `now`, `listing`: folders under `arena-msg/` - `folder` (a voter: the voter of a key label, or `v9`) and its `files`: `file` (a name label; `.ok` as in the folder), `message` (whether `message_file` reads it as a message), `due` (queued files), `unreadable` (`true`: it is listed and cannot be read now; then `message` is absent) | a plan: `remove_folders` (folder labels), `remove_files` (`<folder>/<file>`), `send` (`<folder>/<file>`, the C3 requests), `c5` (the key label C5 is tried for, or `null`). All lists are sets, sorted. The plan with every list empty and `c5` null is "nothing". Due: a due time at most `now` (R26), or more than two days after it (R14) |
| `stops` | `status` (`null`: no answer) and `confirmed` of one answer within a sender | `"Stop"`, `"GoOn"` (R13; R28 for `410`: no further case message in that run) |
| `message_file` | `folder` (the voter id of the folder), `file` (the file name), `text` (the file's bytes, UTF-8) | `{"Message": {"name", "ok", "due"}}`, `"NoMessage"` (R33: the due time in R4's spelling, a case-form or over-form payload; the signature is not checked) |
| `c2_write` | `view`, `usable`, `case` (`snapshot`: mine, contested and decided, so C2 makes a snapshot; `no-snapshot`), `queued` / `ok` (what `<name>` / `<name>.ok` holds, read from its content, R44: `absent`, `unreadable`, `no-message`, `message`) | `"Write"`, `"Skip"`, `"RemoveQueued"`, `"Nothing"`, `"Failed"` |
| `prune` | `new` (`form` `case` or `over`, `case` label, `seen` token labels) and `folder` (every listed file: `file`, `form` - `case`, `over`, or `no-message` / `unreadable` (it holds no message, or cannot be read now; no `case`) -, `case`, `seen`; no `.ok` = queued) | `{"MayRemove": [file]}`: the files C2 MAY remove (a set) |
| `on_answer` | `kind` (`case` - row C3, `forget` - row C5), `answer` (a vector of `crates/c3-votes/vectors/answers.json`) and `class` (its `expect.row`) with `delay` (its `expect.delay`, for `429`), `now`, `signed_by`, and `file` (case: `queued` - only `<name>`, `gone` - neither, `ok` - only `<name>.ok`, `both`; R44: `ok-unreadable` - `<name>` beside an `.ok` that cannot be read, `ok-no-message` - beside an `.ok` that is no message, `queued-no-message` / `queued-unreadable` - `<name>` is no message / cannot be read, no `.ok`; a file named is a message unless so said) or `by` (forget: `c4` or `sender`) | `{"file", "key", "exit"}`: `file` - `"RenameOk"`, `{"DueAt": t}`, `"Keep"` (no message file changes), `"RemoveQueued"`, or `null` (forget: no message file); `key` - `{"C7": j}`, `{"Drop": k}` or `null`; `exit` - `"Nonzero"` (the command C4's exit code) or `null` (unchanged) |
| `c7` | `j` (the key that signed the request answered `410`), `view` | `{"RetireThenC5": k}`, `{"C5": k}`, `"Nothing"`, `"Failed"` |
| `c4` | `round` (1..8: a round's read; 9: the one read after the eighth round's action, R29), `allowed`, `view` | `"EndZero"`, `{"Retire": k}`, `{"C5": k}`, `{"Nonzero": "read"}` (a failed read, E1), `{"Nonzero": <file name>}` (R12), `{"Nonzero": "rounds"}` (round 9 finds a key, R29) |
| `c4_after` | `step` (`retire`, `forget`, `drop`), `result` (that step's result; `forget`: `Confirmed` or `NotConfirmed`), `k` | `"ReadAgain"`, `{"Drop": k}` (then `drop`), `{"Nonzero": "step"}` |

`on_answer` covers every vector of `answers.json` in the `case` and the `forget` columns of section 7's table, except a
confirmed answer to another kind of request (it means nothing in that column) - GitHub's column has no code (R23).
A test reader may classify the named answer with `c3_votes::classify` and check it against `class` first.

## Sources

| id | where | the words |
|---|---|---|
@@SOURCES@@
'''


def readme():
    rows = []
    for sid, (doc, anchor) in SOURCES.items():
        where = {'text': 'votes-b.md', 'state': 'state.md'}.get(doc) or '%s at %s' % (HEAD_DOCS[doc], doc.split('@')[1])
        rows.append('| `%s` | %s | %s |' % (sid, where, anchor.replace('|', '\\|')))
    return README.replace('@@SOURCES@@', '\n'.join(rows))


# The questions the text and the rulings leave open (no vector is written for them).
QUESTIONS = []     # every earlier one is ruled: R25..R37


def main():
    n1 = cross_check_ledger1()
    led2 = build_ledger2()
    kf = build_keyfile()
    rows = build_rows()
    self_check_keyfile(kf)
    self_check_rows(rows)
    files = {'ledger2.json': led2, 'keyfile.json': kf, 'rows.json': rows}
    n = check_sources(files)
    names = [v['name'] for f in files.values() for v in f['vectors']]
    assert len(names) == len(set(names))
    for fname, o in files.items():
        text = undump_raw(dump(o))
        assert '\\u0001' not in text
        json.loads(text)
        write(OUT / fname, (text + '\n').encode('utf-8'))
    led_text = (OUT / 'ledger2.json').read_text(encoding='utf-8')
    for spelled in ('"n": 3.0', '"n": 1e2', '"n": -0,', '"n": 18446744073709551616'):
        assert spelled in led_text, spelled
    write(OUT / 'README.md', readme().encode('utf-8'))

    def count(o, key):
        c = {}
        for v in o['vectors']:
            c[v[key]] = c.get(v[key], 0) + 1
        return c
    print('cross-check: ledger.json %d fixtures reproduced' % n1)
    print('ledger2 %d %s' % (len(led2['vectors']), count(led2, 'group')))
    print('keyfile %d %s' % (len(kf['vectors']), count(kf, 'group')))
    print('rows %d %s' % (len(rows['vectors']), count(rows, 'fn')))
    print('%d vectors, every source found; %d questions left out' % (n, len(QUESTIONS)))


if __name__ == '__main__':
    main()
