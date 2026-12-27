# Sentences of the frozen text -> the tests that pin them

The text is `.collab/arena/votes-b.md` (FROZEN 2026-12-19). This table covers every sentence of sections 6, 7
and 8 - and (E3), (E4), (E11) - that fixes behaviour of this crate, plus the section 1 words the wire uses.
Test names are `file::test`; `unit` = `src/<module>.rs`, the others are under `tests/`. A sentence that this
layer does not implement says where it lives; a sentence of this layer without a test says why.
Where the text left a choice to this layer the coordinator ruled (R1-R10, `.collab/votes-b/state.md`); the code cites the
ruling at the place, and the table at the end maps each ruling to its tests and vectors. Nothing is left open.

## Section 1 (the wire's words)

| Sentence | Code | Tests |
|---|---|---|
| "Voter id = the first 32 hex digits of `SHA-256("c3-arena-voter-v1\n" \|\| the 32 bytes of the public key)`" | `request::voter_id` | unit `request::name_and_signed_bytes_and_voter`; `vectors::base` (`voter`) |
| "Hex is lowercase everywhere, on the wire too." | `hex`, every decoder | unit `hex::round_trip_and_case`, `payload::named_refusals` (BadHex); `answer::what_is_not_confirmed` (uppercase `ack`); `request::checks_in_order` (uppercase key: 401) |
| "A message is a signed request (section 7). Its name is the SHA-256 (hex) of its payload." | `request::message_name` | unit `request::name_and_signed_bytes_and_voter`; `vectors::base` (`name`) |
| mark, token, case id, `mac`, snapshot, sent outcome's derivation | client only (HMAC, stage 1) | not in this layer; the runner uses only payload bytes, name, signature |

## Section 6 - the hub

| Sentence | Code | Tests |
|---|---|---|
| "Voter: `unknown`, `live`, `retired` (`retired` is kept for good and holds only the voter id; a voter is live at most once)." | `hub::Voter` | `hub_rows::h1_retired_is_410`, `h3_confirmed_is_409_retired_is_410`, `h2_forget_in_every_state`, `h4_link_status_in_every_state`, `h5_unlink_in_every_state` (no row writes `Live` for a retired voter) |
| "A live voter's account: `none`, `pending(nonce, code, until)`, `confirmed(account hash, nonce)`." | `hub::Account` | the H3-H6 tests |
| "A live voter's case: absent - which the merge reads as `(U = {}, V = 0, C = nothing)` - or `(U, V, C)` ... or `over`." | `merge::merge` (`None`), `merge::CaseState` | unit `merge::merge_is_the_set_function_of_g3`, `merge::answer_states` |
| "Every row reads the voter's state and writes in one step that no other row of the same voter interleaves with." | `hub::hub_step` is one pure step | no test: the one-at-a-time step is the hub's storage, not this layer |
| "Before any row: the envelope, the signature, the payload and the rules number are checked (section 7)." | `request::check_request`, then `hub::hub_step` | unit `request::checks_in_order`; `hub_rows::e3_clean_up_runs_before_a_refusal_after_the_signature` |
| H1 unknown: "becomes live (cap of new voters: `429`), then as live" | `hub::h1_case` | `hub_rows::h1_unknown_becomes_live_then_merges`, `h1_unknown_over_the_new_voter_cap_is_429` |
| H1 live: "merge, below; `200` with `state`" | `hub::h1_case` | `hub_rows::h1_live_merges_and_keeps_the_month`, `h1_sequence_equals_the_merge`, `h1_over_answers_over` |
| H1 retired: "`410`" | `hub::h1_case` | `hub_rows::h1_retired_is_410` |
| H2: unknown "becomes retired - no cap refuses a `forget`; `200`, `deleted: 0`"; live "deletes its cases, account and pending code; becomes retired; `200`, `deleted: n`"; retired "`200`, `deleted: 0`" | `hub::h2_forget` | `hub_rows::h2_forget_in_every_state` |
| H3 unknown: "becomes live (cap of new voters: `429`) with `pending(x, a new code)`" | `hub::h3_link` | `hub_rows::h3_unknown_becomes_live_with_a_pending_code` |
| H3 live: "`none`: `pending(x, a new code)`" | `hub::h3_link` | `hub_rows::h3_live_none_gets_a_code` |
| H3 live: "`pending` with x and in time: the same code again, with the time it has left" | `hub::h3_link` | `hub_rows::h3_same_nonce_in_time_gives_the_same_code_with_the_time_left` |
| H3 live: "`pending` otherwise: `pending(x, a new code)`, the old code is dead" | `hub::h3_link` | `hub_rows::h3_another_nonce_replaces_the_code`, `a_replaced_code_does_not_confirm`, `h3_run_out_attempt_is_cleaned_then_a_new_code` |
| H3 live: "`confirmed`: `409`"; retired: "`410`" | `hub::h3_link` | `hub_rows::h3_confirmed_is_409_retired_is_410` |
| H4: unknown "`200`, `gone`"; live "`pending` with x and in time: `pending`. `confirmed` with x: `confirmed`. Anything else: `gone`"; retired "`410`" | `hub::h4_link_status` | `hub_rows::h4_link_status_in_every_state` |
| H5: unknown "`200`"; live "the account becomes `none` (a pending code is dead)"; retired "`410`" | `hub::h5_unlink` | `hub_rows::h5_unlink_in_every_state` |
| H6: unknown "no such code"; live "the one live voter whose pending code this is, in time: `confirmed(hash of the account, its nonce)`. Otherwise no such code"; retired "no such code; nothing is attached" | `hub::h6_confirm` | `hub_rows::h6_confirms_the_holder_in_time_only` |
| (E4) "A hub that has no account secret answers every `link` with `404` before any row and changes nothing." | `hub::hub_step` | `hub_rows::e4_no_account_secret_answers_every_link_404` (R2: (E3)'s removal still runs) |
| "A code is 40 random bits (its form: section 7)." | `code::Code::from_bits` | unit `code::forty_bits_give_distinct_codes`, `code::alphabet_is_the_texts` |
| "The hub issues no value that it still holds as the pending code of any voter; a value is free again once no stored attempt holds it." | `hub::CodeCandidate`, `HubResult::DrawAgain` (`hub::free` fails closed: a value the index says this voter holds is free only when this step's (E3) removal took exactly it) | `hub_rows::h3_codes_held_by_another_voter_are_not_issued`, `h3_another_nonce_replaces_the_code` (own live value refused), `h3_run_out_attempt_is_cleaned_then_a_new_code` (own run-out value issued again after clean-up), `h3_free_fails_closed_on_an_inconsistent_index`; unit `hub::free_fails_closed` |
| "H6 gets nothing but the typed value and the signed-in account: it confirms whichever live voter holds that value as its pending code, in time, at that moment - "dead" (replaced, unlinked, run out, forgotten) means: no longer that voter's pending code." | `hub::h6_confirm` | `hub_rows::h6_confirms_the_holder_in_time_only`, `a_replaced_code_does_not_confirm` |
| "H6 is not signed by the key; it runs in the same one-at-a-time step of the voter it confirms." | `hub::h6_confirm` takes the holder's record | no test: the step's isolation is the hub's |
| Merge step 1: "the case is `over`, or the message says `over`, or `U ∪ S` has more than 1024 tokens: the case is `over` (it keeps no tokens and never counts; only a `forget` removes it)" | `merge::merge` | unit `merge::union_at_the_limit_and_one_past`, `merge::answer_states`, `merge::merge_is_the_set_function_of_g3`; `limits::tokens_1024_and_1025` |
| Merge step 2: "`U' = U ∪ S`, `V' = max(V, N)`, `C' = (C if U' = U and V' = V, else nothing) ⊔ (one(o) if S = U' and N = V', else nothing)`", and the join table | `merge::merge`, `merge::Merged::join` | unit `merge::join_table`, `merge::answer_states`, `merge::merge_is_the_set_function_of_g3` (every order and repeat of every set of up to three messages against G3's set function) |
| Step 3: "The case counts when `C' = one(o)` and `o` has players. `state` in the answer: `counts`, `empty`, `incomplete`, `disputed`, `over`." | `merge::CaseState::answer` | unit `merge::answer_states`; `answer::built_answers_are_confirmed` |
| "A NEW case over the voter's cap of cases is refused (`403`) and nothing is stored; a message for a stored case is never refused by that cap." | `hub::h1_case` | `hub_rows::h1_new_case_over_the_cap_is_403_and_stores_nothing`, `h1_live_merges_and_keeps_the_month` (stored case at a full cap) |
| "The cap counts every stored case of the voter, whatever its state." | `VoterRead::stored_cases` is the count | no test of its own: the count is the hub's input |
| "the hub may answer any request `429` by a rate limit per address; it keeps nothing for that." | `answer::Answer::too_many` | unit `answer::built_answers_are_confirmed` (a `429` carries `Retry-After`); the decision is the hub's and stays out |
| "`disputed` is a safety net. ..." | descriptive | `merge::answer_states` reaches `disputed` |
| G3, G4 (section 2): the merged state is a function of the SET of accepted messages | `merge::merge` | unit `merge::merge_is_the_set_function_of_g3` |
| G2 (section 2): an attempt is removed when replaced, confirmed, unlinked or forgotten, in that step | `Step::released`, `H6Step::released` | `hub_rows::h3_another_nonce_replaces_the_code`, `h5_unlink_in_every_state`, `h2_forget_in_every_state`, `h6_confirms_the_holder_in_time_only` |
| G2: per case "the month it first stored the case" | `hub::Month`, `StoredCase::month` | unit `hub::months`; `hub_rows::h1_unknown_becomes_live_then_merges`, `h1_live_merges_and_keeps_the_month` (R6: UTC) |

## (E3)

| Sentence | Code | Tests |
|---|---|---|
| "run out - past `until` by the hub's clock - it is dead at once: no row reads it" | `hub::in_time` | unit `hub::in_time_boundary`; `hub_rows::h4_link_status_in_every_state`, `h6_confirms_the_holder_in_time_only` - R3 (revised): at `until` `link_status` is `pending` and H6 confirms; past `until` (`until + 1`): `gone` / no such code |
| "the hub removes it when it next handles a request of that voter whose signature verified - before the row and before any cap, also when the request is then refused" | `hub::hub_step` (first step), `Step::expired` | `hub_rows::e3_clean_up_runs_before_a_refusal_after_the_signature` (payload 400, rules 400, `forget`, the case cap 403), `h3_run_out_attempt_is_cleaned_then_a_new_code`, `e4_no_account_secret_answers_every_link_404` |
| "- or in its sweep, which runs at least once a day" | `hub::remove_run_out` (the sweep calls it) | unit `hub::in_time_boundary`; when the sweep runs is the hub's |
| "Not promised" 8: a message refused for good "changes nothing at the hub but the removal of an attempt that had run out (E3)" | `hub::hub_step` | `hub_rows::e3_clean_up_runs_before_a_refusal_after_the_signature` |

## Section 7 - the wire

| Sentence | Code | Tests |
|---|---|---|
| "`POST <intake>/v2/arena`, `Content-Type: application/json`, one request per message." | HTTP: not in this layer | - |
| "C3 writes the body as exactly these bytes - ASCII, no white space, members in this order: `{"key":"<K>","payload":"<E>","sig":"<S>"}`" | `request::encode_body` | unit `request::writes_the_body_template`; `vectors::base` (`request_body`, `request_body_bytes`) |
| "`P`, the payload, is one of the six byte strings below." | `payload::Payload` | unit `payload::the_six_templates_byte_for_byte`, `payload::decode_is_the_inverse_of_encode` |
| "`<K>` = the Ed25519 public key, 64 hex. `<S>` = the signature over the bytes `c3-arena-v2\n` followed by `P`, 128 hex." | `request::signed_bytes`, `SIGN_PREFIX` | unit `request::name_and_signed_bytes_and_voter`; `vectors::base` (`signed_bytes_hex`, `sig`) |
| "The **name** of the message = hex of `SHA-256(P)` - of `P` alone, without the prefix." | `request::message_name` | unit `request::name_and_signed_bytes_and_voter`; `vectors::base` |
| "`<E>` = `P` with every `"` written as `\"`." | `request::encode_body`, `payload::body_len` | unit `request::writes_the_body_template`, `payload::body_len_counts_the_frame_and_the_escapes` |
| "`P` holds no backslash, no control character and no byte outside ASCII, so nothing else is ever escaped." | the decoder accepts template bytes only | `mutations::payload_round_trip_and_every_byte_change` |
| "Hex is lowercase. An integer is written in decimal: `0`, or a digit `1`-`9` followed by digits; no sign, no leading zero, no exponent." | `payload::Cur::int`, `answer::wire_int` | unit `payload::named_refusals`, `answer::wire_integers` |
| Form 1: "`<C>` 32 hex; `<N>` an integer, 1 or more." | `payload::decode_case` | unit `payload::named_refusals` (RulesZero, BadHex, BadInteger, IntegerTooLarge - R9) |
| Form 1: "`<T>`: 1 to 1024 tokens, each `"<16 hex>"`, joined by `,`, ascending by their bytes, no duplicates." | `payload::decode_case` | unit `payload::named_refusals` (NoTokens, TokensNotAscending, DuplicateToken); `limits::tokens_1024_and_1025` |
| Form 1: "`<PL>` is empty, and then `<U>` is `0`; or it is 2 to 32 players joined by `,`, ascending by `<m>`, each `{"m":...}`, each `<m>` once and matching `^[a-z0-9][a-z0-9-]{1,63}$`, and then `<U>` is 1 to 200." | `payload::Outcome::check_structure`, `decode_player` | unit `payload::named_refusals` (UnitsWithoutPlayers, PlayersWithoutUnits, OnePlayer, PlayersNotAscending, DuplicatePlayer, BadModel), `payload::outcome_constructor_sorts_and_checks`; `limits::units_200_and_201`, `limits::players_32_and_33` |
| Form 1: "`<L>` = unit numbers from 1 to `<U>` joined by `,`, ascending, no duplicates; it may be empty." | `payload::Cur::list`, `check_list` | unit `payload::named_refusals` (UnitOutOfRange, UnitsNotAscending, DuplicateUnit) |
| Form 1: "A unit is proven (only in `proven` lists) or refuted (only in `lost` and `lower` lists), never both; every unit is in the `proven` or the `lost` list of at least one player; `lost` and `lower` of one player share nothing." | `payload::Outcome::check_structure` | unit `payload::named_refusals` (ProvenAndRefuted, UnitNotCovered, LostAndLower; a unit proven by two players and one refuted by one and lower by another are accepted) |
| Form 2: "sent in place of form 1 when form 1 would need more than 1024 tokens, more than 200 units or more than 32 players, or when the body written as above would be longer than 32768 bytes." | `payload::CaseMessage::snapshot` | `limits::tokens_1024_and_1025`, `units_200_and_201`, `players_32_and_33`, `body_32768_and_32769` |
| "These four limits belong to `"v":2`: a build with other limits speaks another version." | `limits::Limits::V2` | unit `limits::production_values_are_the_texts` |
| Forms 3-6 byte for byte | `payload::Payload::encode`/`decode` | unit `payload::the_six_templates_byte_for_byte`; `vectors::base` (`forget`, `link`) |
| "Two sent outcomes are the same when `<U>` and `<PL>` are the same bytes." | `payload::Outcome` (`==`), `Outcome::wire_bytes` | unit `payload::outcome_equality_is_byte_equality` |
| "The body is at most 32768 bytes (`413`)." | `request::check_request` (before parsing) | unit `request::checks_in_order`; `limits::body_32768_and_32769` |
| "It is a JSON object with exactly the three string members `key`, `payload`, `sig` - in any JSON spelling; the hub takes `P` as the decoded value of `payload` (`400`)." | `request::envelope`, `json` | unit `request::checks_in_order` (white space, order, escapes), `request::envelope_refusals`, `json::reads_members_in_any_spelling`, `json::refuses_what_is_not_json`; `mutations::body_every_byte_change_without_the_signature` |
| "`key` is 64 and `sig` 128 lowercase hex, and the signature verifies strictly over `c3-arena-v2\n` followed by `P`, weak keys refused (`401`)." | `request::check_request`; verification injected | unit `request::checks_in_order`; `mutations::signed_body_every_byte_change_is_refused`; strictness and weak keys are the injected verifier's (tests use `verify_strict` + `is_weak`), not tested as crate behaviour |
| "`P` is byte for byte one of the six forms with every rule above kept, and the rules number is one the hub accepts (`400`)." | `request::check_request` step 4 | unit `request::rules_not_accepted_is_400_after_the_signature`; `limits::*` (400 past each limit) |
| "Then the row of section 6. The hub names what it answers as hex of `SHA-256(P)`." | `hub::hub_step`, `Answer::*` (`ack`) | `hub_rows::*` (every `200` read back by `confirmed` with the request's name) |
| "A `200` has a JSON object as its body. C3 reads from it `ok`, which must be `true`; `ack`, which must be the name of what it sent; and by the kind of request: ..." | `answer::confirmed` | unit `answer::built_answers_are_confirmed`, `answer::what_is_not_confirmed`; `vectors::base` (`answer_confirmed`, `answers_not_confirmed`) |
| "`link`: `code` (the form below), `url` (a string), `expires_in` (an integer from 1 to 600: seconds left)" | `answer::confirmed` | unit `answer::what_is_not_confirmed` (0 and 601 refused, 1 and 600 accepted) |
| "Other members are ignored" | `answer::confirmed` | unit `answer::what_is_not_confirmed` |
| (E11) "an object in which a member name occurs twice, after decoding, is not confirmed, and the hub refuses an envelope that has one (`400`)." | `answer::confirmed`, `request::envelope` | unit `answer::what_is_not_confirmed` (equal, escaped, ignored member twice), `request::checks_in_order` (escaped `key` twice), `request::envelope_refusals` - R7 |
| "An answer is **confirmed** when its status is `200` and all of that holds for the kind of the request; a `200` that fails any of it is "anything else" below." | `answer::confirmed`, `answer::classify` | unit `answer::classes`, `answer::built_answers_are_confirmed` (status 201 not confirmed) |
| "Every `429` of the hub carries `Retry-After: <seconds>`, an integer." | `Answer::too_many` | unit `answer::built_answers_are_confirmed`; `hub_rows::h1_unknown_over_the_new_voter_cap_is_429` |
| "C3 takes a delay from it when it is an integer from 0 to 86400; in every other case (no such header, a date, anything else) the delay is 3600 seconds." | `answer::retry_after_delay` | unit `answer::retry_after`, `answer::classes` - R4 |
| The table "What C3 does with an answer" - its rows | `answer::AnswerClass`, `answer::classify` | unit `answer::classes` |
| The table - its actions (rename, `drop`, exit codes, due times), "Nonzero in the `forget` column ...", (E7) | client only | not in this layer |
| "The hub answers `400` to what is malformed or has a rules number it does not accept, `401` to a signature that does not verify, `403` to a new case over the cap, `413` to a body that is too long, `404` only to `link` when it has no account secret, `409` only to `link` for a confirmed voter, `410` as the rows say." | `request::check_request`, `hub::hub_step` | unit `request::checks_in_order`; `hub_rows::h1_new_case_over_the_cap_is_403_and_stores_nothing`, `e4_no_account_secret_answers_every_link_404`, `h3_confirmed_is_409_retired_is_410`, the 410 cells |
| "The code. Eight characters of `A`-`Z` without `I` and `O` and of `2`-`9` (40 bits), written as two groups of four with a hyphen" | `code::Code` | unit `code::alphabet_is_the_texts`, `code::written_and_typed`; `answer::what_is_not_confirmed` (`I`, `0`, lowercase, no hyphen refused); `vectors::base` (`ABCD-2I45` not confirmed) |
| "the hub compares what was typed without regard to case and the hyphen." | `code::Code::from_typed` | unit `code::written_and_typed`; `hub_rows::h6_confirms_the_holder_in_time_only` - R8 |
| "It is in time for 600 seconds." | `hub::in_time`, `Limits::code_lifetime` | unit `hub::in_time_boundary`; `hub_rows::h3_unknown_becomes_live_with_a_pending_code` (600), `h3_same_nonce_in_time_gives_the_same_code_with_the_time_left` (600, 250, 2, 1 at `until` - R3 revised), `h3_repeated_link_around_until` (`until - 1`, `until`, `until + 1`: 2, 1, a new code with 600) |
| "`url` is the hub's page where a signed-in GitHub account types the code; that page and its requests are the hub's own and not part of this wire" | `HubContext::url` | `hub_rows::h3_unknown_becomes_live_with_a_pending_code`; the page itself is out |

## Section 8 - what of it reaches this layer

| Sentence | Code | Tests |
|---|---|---|
| (E11) "White space is what Unicode calls White_Space - ... what Rust's `str::trim` removes - and "blank" means empty after that." | not JSON white space: the JSON readers take RFC 8259's four bytes only | unit `json::refuses_what_is_not_json` (U+0085, U+00A0), `answer::what_is_not_confirmed`, `request::envelope_refusals` (`nel`). The canonical text's trimming is the client's |
| (E11) "A byte-order mark is not white space; only the first line of a key file drops one." | the JSON readers refuse a leading U+FEFF | unit `json::refuses_what_is_not_json`, `request::envelope_refusals` (`bom`), `answer::what_is_not_confirmed` |
| `F(x)`, `B(c)`, the case digest, the canonical text of a reply, a finding and an event | client only | not in this layer; `vectors::base` checks that a snapshot's `seen` is exactly the tokens the vectors list |
| "The vectors hold, for one test seed: the public key, the voter id, ... five messages as the bytes that are POSTed ... with answers that are confirmed and ... answers that are not. Both sides are tested against them." | - | `vectors::base` |

The whole corpus (`vectors/`, written from the text by a script that is not the crate) runs in `tests/vectors.rs`:
`base` (base.json), `requests` (the four checks in order, the limit vectors and the encoder's choice of form),
`answers` (the row of section 7's table, confirmed, values, delay), `merges` (every vector; every sequence in every
order), `hub_sequences` (H1-H6, E3, E4, the sweep, with the whole hub state compared after every step),
`ledger_snapshots` (payload bytes, name, signature, body only), `names_are_unique_across_the_corpus`.

## Rulings below the text (`.collab/votes-b/state.md`, R1-R10)

Implemented as ruled; the code cites the ruling at each place (no `// OPEN:` is left in the crate):

| Ruling | Code | Tests and vectors |
|---|---|---|
| R1 - a lone surrogate escape gives no decoded value: `400` at the envelope; an answer with one is not confirmed; the same in a member name | `json` (`BadEscape`) | unit `json::refuses_what_is_not_json`, `request::envelope_refusals` ("lone surrogate (R1)"), `answer::what_is_not_confirmed`; vectors `req-env-r1-*`, `req-payload-r1-surrogate-pair`, `ans-case-r1-*` |
| R2 - rate-limit `429` first (outside the rows, changes nothing, not even (E3)'s removal); then 413, 400, 401; from the verified signature on, a run-out attempt is removed whatever follows (payload `400`, E4's `404`, `403`, `409`); E4's "changes nothing" = nothing but that removal | `hub::remove_run_out` (public, idempotent), applied first in `hub::hub_step`; the rate limit is the hub's (`Answer::too_many`), no row runs | `hub_rows::e3_clean_up_runs_before_a_refusal_after_the_signature`, `hub_rows::e4_no_account_secret_answers_every_link_404`; vectors `hub-e3-*`, `hub-e4-no-account-secret`, `hub-r2-*` (the runner maps `inject.rate_limited` to a `429` with no step and no change) |
| R3 (revised; the first R3 is withdrawn) - whole seconds; `until` is the last second in time, the issue second + 599; in time while `now <= until`; time left `until - now + 1` (600 at the issue, 1 at `until`), so every in-time `link` answer is one C3 confirms; at `until` `link_status` says `pending` and H6 confirms; at `until + 1` run out | `hub::in_time`, `hub::time_left`, `hub::until_of`, `hub::h3_link`; `Answer::link` is a plain writer the rows only give 1..600 | unit `hub::in_time_boundary`; `hub_rows::h3_same_nonce_in_time_gives_the_same_code_with_the_time_left`, `h3_repeated_link_around_until`, `h4_link_status_in_every_state`, `h6_confirms_the_holder_in_time_only`; vectors `hub-expiry-boundary`, `hub-h6-at-until`, `hub-r3-*`; an answer with `expires_in: 0` stays an `ans-*` vector C3 does not confirm |
| R4 - answer integers spelled as in a payload, at most 2^64-1; `Retry-After`: spaces/tabs trimmed, digits only (leading zeros allowed), 0..86400, else 3600 | `answer::wire_int`, `answer::retry_after_delay` | unit `answer::wire_integers`, `answer::retry_after`, `answer::what_is_not_confirmed`; vectors `ans-*-r4-*` |
| R5 - E9's "that model" is section 8's `model` (a client matter: not this layer) | - | - |
| R6 - the month is the hub clock's UTC month (the rows compute it from `HubContext::now`); a new code is new: no candidate is issued while any stored attempt holds it, the one being replaced included -> `HubResult::DrawAgain` (the hub draws the next candidate); a cap of 0 is outside the contract | `hub::Month::of`, `hub::h3_link` (`free`), `hub::h1_case` | unit `hub::months`; `hub_rows::h3_another_nonce_replaces_the_code`, `h3_codes_held_by_another_voter_are_not_issued`, `h3_run_out_attempt_is_cleaned_then_a_new_code`; vectors `hub-r6-*` and every step with `inject.codes` (the runner feeds the next candidate on each `DrawAgain`) |
| R7 - (E11) in an answer only the answer object's own member names count (ignored ones included); inside an ignored member nothing is looked at | `answer::confirmed` (`json::object_members` reads the top level, skips nested values) | unit `answer::what_is_not_confirmed` (a name twice at the top, also an ignored one: not confirmed; a name twice inside an ignored member: confirmed); vectors `ans-*-dup-*` |
| R8 - a typed code: case and hyphens, wherever they stand, are disregarded; white space is not | `code::Code::from_typed` | unit `code::written_and_typed`; `hub_rows::h6_confirms_the_holder_in_time_only`; vector `hub-github-rows` (`abcd2345`) |
| R9 - a rules number above 2^64-1 is refused as malformed (`400`); a refusal's body is `{"ok":false,"error":"<a fixed word>"}` | `PayloadError::IntegerTooLarge`; `answer::ErrorWord` (the fixed set), `Answer::status`, `Answer::refusal` | unit `payload::named_refusals` (`18446744073709551616`), `answer::refusal_bodies_are_fixed_words` |
| R10 - the rows are functions of the clock value they are given; the hub hands them a clock that does not go back while it runs (the hub's part); for an older sample a row answers what the function gives: a `link`'s time left is `min(until - now + 1, lifetime)`, the stored `until` is not moved; a run-out attempt removed by (E3) or the sweep is gone (nothing to revive); H6 removes nothing, so after "no such code" an older in-time sample confirms | `HubContext::now` (doc), `hub::time_left` (bounded by the lifetime, the one place), `hub::h3_link` | unit `hub::in_time_boundary` (older samples: 600); `hub_rows::h3_repeated_link_around_until` (RC1: repeats at `NOW - 1000` and `NOW - 1` answer the same code with 600, confirmed, no write); vectors `hub-r10-*` |
