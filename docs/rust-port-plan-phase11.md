# Phase 11 — executable acceptance oracles (issue #47)

Stage S0 design note. Status: **decided** (section 7 resolved by delegation to Opus, 2026-12-29;
the owner called these routine engineering calls). Line numbers are as of commit
`03d8fd2`.

## 1. Problem

Acceptance `must` assertions are lowered into verification obligations
(`rust/src/verify.rs:218-220, 243, 283-285, 313-315`) but never
evaluated, so the verifier has a measured blind spot (todo.gym: all
five standard mutants survive, `pass nil`).

Verified against the code:

- `verify_property_against_reference` (`verify.rs:599-641`) reads only
  the `execute` field. The `assertion` field is never read; status is
  `passed` iff the trace has no violations.
- `scenario_trace_steps` (`verify.rs:644-661`) keeps only `when`
  actions; `given` and `then` contribute nothing.
- `verify_obligation` (`verify.rs:830-856`) sends concurrency, fault,
  coverage, model and constraint obligations to the `_ =>` branch,
  which returns `skipped` with an `info` diagnostic. `skipped` is
  neither `failed` nor `indeterminate`, so promotion ignores it.
- No assertion head (`fails_with`, `contains_equivalent`, ...) is
  validated anywhere in `check.rs`, `profile.rs` or `elaborate.rs`.
- The surface docs never define "equivalent" (the only hit,
  `surface-language.md:294`, is unrelated).

## 2. Decisions

| # | Question | Decision |
|---|---|---|
| D1 | Read and helper operations (`query_tasks`, `invite_distinct`, `repeat`, `reply_to`, `valid_tweet`) have no reference behavior. | Observations that depend on them are `Unknown(NoReferenceBehavior)` → `indeterminate`. Never `Holds`, never fabricated `Fails`. Read semantics in the transition calculus is a **separate follow-up issue**. |
| D2 | Can authorization failures be derived in the baseline? | Only when the guard is decidable. `forbidden` (`examples/todo.gym:78`) is `fails forbidden when not may_edit_list(...)`; `may_edit_list` is an uninterpreted call, which `eval_predicate3` (`transition.rs:295-396`) evaluates to `Unknown`, so the failure clause does not match and the step *succeeds* with a symbolic basis (`todo-verify.sexpr`, `viewer_cannot_mutate`). Therefore `fails_with E` is: **Holds** iff the matched failure clause names `E` with a non-symbolic basis; **Fails** iff the outcome is decisive and differs (`(precondition-failed)` never matches `fails_with E`; observed is reported); **Unknown(UninterpretedPredicate)** whenever the outcome rests on a symbolic basis. Most of the 24 `fails_with` oracles in the corpus will be Unknown. |
| D3 | Meaning of `equivalent` / `contains_equivalent`. | `equivalent(observed, expected)` holds iff `expected` is a ground, non-empty record and every field it has appears in `observed` with an equal value under `Sexpr::print`. Fields only in `observed` (id, version, created_at, ...) are ignored; no field-name list. `contains_equivalent(s, i)`: `s` a ground list and some element `equivalent` to `i`; a `Page(T)` wrapper, symbol, empty or non-ground `expected` is Unknown. `contains` keeps exact print equality; substring matching applies to `contains` only, never `contains_equivalent`. Every corpus use compares `result` to a generator-bound name, so all are Unknown in phase 11 (D7); the definition is pinned by hand-built ground values. |
| D4 | Unknown assertion heads. | A head outside the known set is rejected at check time with a new coded diagnostic, **E212** (E207/E208 are unused but left unreserved here). Known-but-non-executable heads become `Unknown(...)` → `indeterminate`. S1 must prove every head in `examples/*.gym` is in the known set. |
| D5 | `must` as a first-class IR node? | No. Source linking is at obligation level: the obligation id plus the acceptance node's semantic ID and clause index. `todo-ir`, `todo-plan`, `todo-prompts`, `todo-results` stay byte-identical; S5 asserts it. |
| D7 | Name/Expr operands. | Stay Unknown. Binding generator names would make `contains_equivalent(result, task)` hold because the reference trace echoes the input symbol. `Operand::Result` is also Unknown when the result contains any symbol bound by generate, actor or given; only ground literals count as data. |
| D8 | `no-matching-transition`. | On a declared interface operation with no behavior (e.g. `query_tasks`, `todo.gym:52`) it is Unknown(NoReferenceBehavior), so the obligation is `indeterminate` (today it is a fabricated `failed`). An operation declared nowhere (`invite_distinct`) stays `failed`, a real spec error. |
| D6 | Does #47 close fully? | **No.** Under D1 the "`contains_equivalent` assertions used in the corpus are executable" criterion is met only where a behavior exists. The PR says `Part of #47` with a written list of what remains, unless the human picks the read-semantics stage (section 7, Q1). |

## 3. Assertion algebra

New `rust/src/assertion.rs`, std-only, `#![forbid(unsafe_code)]`.

```rust
pub enum Assertion {
    Succeeds,
    FailsWith(String),
    Contains { subject: Operand, item: Operand },
    ContainsEquivalent { subject: Operand, item: Operand },
    Equivalent { left: Operand, right: Operand },
    Not(Box<Assertion>),
    All(Vec<Assertion>),
    Any(Vec<Assertion>),
    Compare { op: CmpOp, lhs: Operand, rhs: Operand },
    Unsupported(UnsupportedReason),
}
pub enum UnsupportedReason {
    NeedsConcurrency, NeedsFaultInjection, NeedsTemporal,
    NeedsQuantifier, NoReferenceBehavior, UninterpretedPredicate,
}
pub enum OracleVerdict { Holds, Fails { expected: Sexpr, observed: Sexpr }, Unknown(UnsupportedReason) }
```

`parse_assertion` is total (never panics). `evaluate` is tri-state and
composes like `eval_predicate3` (`transition.rs:295-396`): `Fails`
dominates `All`, `Holds` dominates `Any`, otherwise `Unknown`.
`Unknown` is never converted to `Holds`. The observation vocabulary is
the existing `TraceStep` (`transition.rs:566-585`): `result` and
`outcome`.

## 4. Status rules

- property / scenario: `failed` if a trace violation or any oracle
  `Fails`; else `indeterminate` if any oracle `Unknown` or the trace is
  symbolic-undecided; else `passed`.
- concurrency / fault obligations that carry a `must`: `skipped` →
  `indeterminate` (reason code in a new diagnostic, next free `I60x`).
  Coverage and model obligations with no `must` stay `skipped`.
  Constraint (workload) obligations that carry a `must` also become
  `indeterminate` (Q6 resolved): leaving them `skipped` launders the
  `must`. Coverage and model obligations with no `must` stay `skipped`.
- A symbolic trace is no longer `passed` (`viewer_cannot_mutate`): it is
  `indeterminate`; S3 pins this.
- Step binding: a property's `must` is judged on the final step; an
  earlier symbolic or no-behavior step makes it Unknown, a decisive
  earlier failure makes it Fails citing that step index. A scenario
  `then` binds to the `when` just before it; a `then` with no preceding
  `when`, or after `when wait(...)`, is Unknown, never skipped.
- Check time (E212): reject unknown heads, wrong arity, empty `and`/`or`,
  and identical operands in `equivalent`; warn on a `must` name bound
  nowhere (twitter `celebrity_timeline`, `tweet`). Do not report these
  as `Unsupported(NoReferenceBehavior)`.
- Each result gains an `(oracles ...)` field after `diagnostics`, in
  declared order: id, source link, canonical assertion, verdict,
  expected, observed, reason.
- Counterexamples for `Fails` carry `expected` and `observed`
  (append-only).

## 5. Goldens (derived from `rust/tests/fixtures/` and `ci.yml`)

Move, deliberately: `todo-verify.sexpr`, `todo-bundle.sexpr` (the
compile tree's `evidence-bundle.sexpr` is diffed against it,
`ci.yml:85`), `todo-adequacy.sexpr`. Must not move: `todo-ir`,
`todo-plan`, `todo-prompts`, `todo-results`. Every regeneration is
named in its commit message (CLAUDE.md rule).

Expected adequacy effect: likely `pass nil` with zero kills on todo
(most oracles are Unknown under D1/D2). The gain is visibility and a
correct `hold`, not mutant kills. Kills require a non-`failed` baseline
and an oracle that can `Fail` against a mutant; whether any of the five
do is measured in S5, not assumed.

## 6. Stages

Run in order, one at a time. Each stage is sized for one Sonnet-low
agent. Oracle tests land red first and implementers may not edit them.
The integrator verifies build, fmt and tests before cherry-picking.

| Stage | Content |
|---|---|
| S1 | A **stub** `rust/src/assertion.rs` (the real types above; total functions that return `Unknown`) exported from `lib.rs`, plus red oracle tests `assertion_oracle_test.rs` that compile and fail at runtime: parse totality, every corpus form parses, truth tables with `Unknown`, expected/observed, determinism, corpus heads ⊆ known set. While Q3 is open, `Equivalent`/`ContainsEquivalent` oracles pin parse and determinism only. |
| S2 | Implement `assertion.rs` over the S1 stub. No `verify.rs` change. |
| S2b | Amend `assertion.rs` and its S1 tests per D3/D7 (the S1 tests are the oracle: the integrator, not an implementer, edits them, with in-file notes). |
| S3 | Oracle tests (red): property `fails_with` / `succeeds` on hand-built IRs; scenario `then` evaluated; must-bearing concurrency/fault → `indeterminate`; unknown head → E212; `(oracles ...)` order. |
| S4 | Wire `verify.rs` and `check.rs`; existing goldens go red here, as expected. |
| S5 | Update golden-owning tests; regenerate `todo-verify`, `todo-bundle`, `todo-adequacy`; assert the four other goldens are byte-identical; record the measured adequacy result. |
| S6 | Promotion tests with synthetic bundles: a required unsupported `must` yields `hold`; all oracles `Holds` plus other checks yields `promote`; a must-bearing `skipped` obligation fails closed. Corpus test: every acceptance `must` in all 14 examples has a result with an oracle record. |
| S7 | Opus gate: adversarial review and mutation-testing of the oracles; findings in `rust/tests/gate11_regression_test.rs`. Update CLAUDE.md (remove the must-evaluation "not built" bullet, test count) and `ir-contract-deltas.md` if fields changed. |

## 7. Resolved items (delegated to Opus)

- **Q1** — accepted: `Part of #47`; reads stay Unknown (D1, D7, D8).
- **Q3** — D3 above.
- **Q4** — confirmed. #47 says a required unsupported assertion forces
  `hold`; today `skipped` slips past `no-indeterminate-verification`
  (`assembly.rs:641-648`). The I60x diagnostic names "needs runtime
  evidence".
- **Q6** — objection accepted: constraint `must` becomes `indeterminate`
  (section 4). Not a follow-up.
- Source-link granularity: obligation id plus clause index (D5).

## 8. Risks

- Golden churn is wide; one reviewable commit per stage.
- Changing `skipped` to `indeterminate` alters existing tests (`gate7`,
  `verify_semantics_test`) and coverage summary counts; the oracle
  author owns those edits.
- Adequacy counts `indeterminate` moves as degradation, not kills
  (`adequacy.rs`); keep that interaction explicit.
- Scope creep into #37 (plan template) and the dropped #30 policy
  wiring: keep the promotion change to the minimal fail-closed check
  in S6.
