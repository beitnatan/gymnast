# Phase 11 — executable acceptance oracles (issue #47)

Stage S0 design note. Status: **proposed**; the open items in section 7
need a human decision before S3 starts. Line numbers are as of commit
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
| D2 | Can authorization failures be derived in the baseline? | **Only when the guard is decisive.** `forbidden` in `examples/todo.gym:78` is `fails forbidden when not may_edit_list (pre, user, request.list)`. `may_edit_list` is an uninterpreted call, which `eval_predicate3` evaluates to `Unknown` (`transition.rs:303, 396`), so the failure clause does not match and the step succeeds with a symbolic basis (todo-verify.sexpr, `viewer_cannot_mutate`: `outcome (succeeded) (basis symbolic)`). `fails_with E` is therefore: `Holds` iff the matched failure clause names `E` with a non-symbolic basis; `Fails` iff the step outcome is decisive and differs (`(precondition-failed)` never matches `fails_with E`; the observed value is reported); `Unknown(UninterpretedPredicate)` whenever the outcome rests on a symbolic basis. Most of the corpus's 24 `fails_with` oracles will be `Unknown` for this reason. |
| D3 | Meaning of `equivalent` / `contains_equivalent`. | **Open.** Provisional: canonical-print equality of the two values (`Sexpr::print`). Insensitivity to generated id/version fields is NOT assumed; it is an open item for the gate (section 7). |
| D4 | Unknown assertion heads. | A head outside the known set is rejected at check time with a new coded diagnostic, **E212** (E207/E208 are unused but left unreserved here). Known-but-non-executable heads become `Unknown(...)` → `indeterminate`. S1 must prove every head in `examples/*.gym` is in the known set. |
| D5 | `must` as a first-class IR node? | No. Source linking is at obligation level: the obligation id plus the acceptance node's semantic ID and clause index. `todo-ir`, `todo-plan`, `todo-prompts`, `todo-results` stay byte-identical; S5 asserts it. |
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
- constraint (workload) obligations: their `must` (for example
  `lost_updates = 0 and invariant_violations = 0`, in all 14 files) is
  in the same loophole (`skipped`, ignored by promotion) but is not an
  acceptance assertion. Decision: out of scope for #47; they stay
  `skipped` and are listed as a follow-up. Open item Q6 if the human
  wants them `indeterminate` too.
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

Expected adequacy effect under D1 and D2: kills require the baseline
to be not-`failed`, and most todo oracles are `Unknown`
(`UninterpretedPredicate` or `NoReferenceBehavior`), so `pass nil` is
the likely outcome and zero kills is plausible. The gain from #47 on
todo is visibility and a correct `hold` (unevaluated `must` becomes
`indeterminate`, not `skipped`), not mutant kills. S5 measures the
result; it is not assumed.

## 6. Stages

Run in order, one at a time. Each stage is sized for one Sonnet-low
agent. Oracle tests land red first and implementers may not edit them.
The integrator verifies build, fmt and tests before cherry-picking.

| Stage | Content |
|---|---|
| S1 | Stub `assertion.rs` (real types, total functions returning `Unknown`) so red means "fails at runtime", never "does not compile". Oracle tests (red): `assertion_oracle_test.rs` — parse totality, every corpus form parses, `Unknown` propagation through `All`/`Any`/`Not`, determinism, corpus heads ⊆ known set, `Succeeds`/`FailsWith` on hand-built IRs with decisive guards. `Equivalent`/`ContainsEquivalent`: parse and determinism only while Q3 is open. |
| S2 | Implement `assertion.rs`; export from `lib.rs`. No `verify.rs` change. |
| S3 | Oracle tests (red): property `fails_with` / `succeeds` on hand-built IRs; scenario `then` evaluated; must-bearing concurrency/fault → `indeterminate`; unknown head → E212; `(oracles ...)` order. |
| S4 | Wire `verify.rs` and `check.rs`; existing goldens go red here, as expected. |
| S5 | Update golden-owning tests; regenerate `todo-verify`, `todo-bundle`, `todo-adequacy`; assert the four other goldens are byte-identical; record the measured adequacy result. |
| S6 | Promotion tests with synthetic bundles: a required unsupported `must` yields `hold`; all oracles `Holds` plus other checks yields `promote`; a must-bearing `skipped` obligation fails closed. Corpus test: every acceptance `must` in all 14 examples has a result with an oracle record. |
| S7 | Opus gate: adversarial review and mutation-testing of the oracles; findings in `rust/tests/gate11_regression_test.rs`. Update CLAUDE.md (remove the must-evaluation "not built" bullet, test count) and `ir-contract-deltas.md` if fields changed. |

## 7. Open items for a human

- **Q6** — constraint-obligation `must` (see section 4): leave
  `skipped`, or make `indeterminate`.
- **Q1** — accept D1 (Part of #47, read semantics as follow-up), or add
  a stage that gives `query_tasks`-style reads reference semantics.
- **Q3** — pin the meaning of `equivalent`. A wrong choice produces
  false `Fails` on real observations.
- **Q4** — confirm that every current concurrency and fault `must`
  becoming permanently `indeterminate` (so no example can `promote`
  until runtime evidence exists) is the intended outcome. The issue says
  promotion must go to `hold`.
- Granularity of the source link: obligation id plus clause index (D5)
  versus a real span.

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
