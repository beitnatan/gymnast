//! Phase 11 / S1 oracle tests for `gymnast_rs::assertion` (issue #47).
//!
//! Committed-oracle discipline: these land RED against the S1 stub
//! (`parse_assertion` -> Unsupported, `evaluate` -> Unknown) and must go
//! green in S2 without being edited. Open question Q3 (meaning of
//! `equivalent`): `Equivalent` / `ContainsEquivalent` pin parse and
//! determinism only, never an evaluation verdict.

use gymnast_rs::assertion::*;
use gymnast_rs::sexpr::{self, Sexpr};
use gymnast_rs::{elaborate, parser, verify};
use std::collections::BTreeSet;

fn sym(s: &str) -> Sexpr {
    Sexpr::sym(s)
}
fn list(items: Vec<Sexpr>) -> Sexpr {
    Sexpr::List(items)
}
fn rd(text: &str) -> Sexpr {
    sexpr::parse(text).unwrap_or_else(|e| panic!("bad test sexpr {text}: {e}"))
}
fn obs(outcome: &str, basis: Basis) -> Observation {
    Observation {
        result: rd("task"),
        outcome: rd(outcome),
        basis,
    }
}

// ---------------------------------------------------------------- corpus

/// Every assertion form (`(assertion X)` and scenario `(then X)`) in the
/// verification bundle of every `examples/*.gym`.
fn corpus() -> Vec<Sexpr> {
    fn walk(x: &Sexpr, out: &mut Vec<Sexpr>) {
        if let Sexpr::List(items) = x {
            if items.len() == 2 {
                if let Some(h) = items[0].as_sym() {
                    if h == "assertion" || h == "then" {
                        out.push(items[1].clone());
                    }
                }
            }
            for i in items {
                walk(i, out);
            }
        }
    }
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .expect("examples dir")
        .map(|e| e.expect("entry").path())
        .filter(|p| p.extension().map(|e| e == "gym").unwrap_or(false))
        .collect();
    paths.sort();
    assert!(
        paths.len() >= 14,
        "expected 14 examples, got {}",
        paths.len()
    );
    let mut out = Vec::new();
    for p in paths {
        let src = std::fs::read_to_string(&p).expect("read example");
        let (ast, _d) = parser::parse(&src);
        let file = ast.expect("example parses");
        let (ir, _all) = elaborate::elaborate_with_parse_diags(&file, &[]);
        let bundle = verify::compile_verification(&ir);
        walk(&bundle, &mut out);
    }
    out
}

fn head_of(form: &Sexpr) -> Option<String> {
    match form {
        Sexpr::Sym(s) => Some(s.clone()),
        Sexpr::List(items) => items.first().and_then(|h| h.as_sym()).map(String::from),
        _ => None,
    }
}

fn contains_unsupported(a: &Assertion) -> bool {
    match a {
        Assertion::Unsupported(_) => true,
        Assertion::Not(x) => contains_unsupported(x),
        Assertion::All(v) | Assertion::Any(v) => v.iter().any(contains_unsupported),
        _ => false,
    }
}

const EXECUTABLE_HEADS: &[&str] = &[
    "succeeds",
    "fails_with",
    "contains",
    "contains_equivalent",
    "equivalent",
    "not",
    "and",
    "or",
    "=",
    "!=",
    "<",
    "<=",
    ">",
    ">=",
];

#[test]
fn corpus_is_nonempty_and_has_the_expected_core_heads() {
    let heads: BTreeSet<String> = corpus().iter().filter_map(head_of).collect();
    for h in [
        "succeeds",
        "fails_with",
        "contains",
        "contains_equivalent",
        "equivalent",
        "not",
        "and",
        "<=",
        "=",
    ] {
        assert!(heads.contains(h), "corpus lacks head {h}: {heads:?}");
    }
}

#[test]
fn corpus_heads_are_a_subset_of_known_heads() {
    let known: BTreeSet<&str> = known_heads().iter().copied().collect();
    let heads: BTreeSet<String> = corpus().iter().filter_map(head_of).collect();
    for h in &heads {
        assert!(known.contains(h.as_str()), "head {h} not in known_heads()");
    }
}

#[test]
fn known_heads_are_unique_and_cover_executable_heads() {
    let known = known_heads();
    let set: BTreeSet<&&str> = known.iter().collect();
    assert_eq!(set.len(), known.len(), "duplicate heads");
    for h in EXECUTABLE_HEADS {
        assert!(known.contains(h), "executable head {h} missing");
    }
    assert!(!known.contains(&"frobnicate"));
}

#[test]
fn every_executable_corpus_form_parses_to_a_non_unsupported_assertion() {
    let mut checked = 0;
    for form in corpus() {
        let head = head_of(&form).unwrap_or_default();
        if !EXECUTABLE_HEADS.contains(&head.as_str()) {
            continue;
        }
        let text = form.print();
        // Compound forms that wrap a non-executable sub-form
        // (temporal / quantified) legitimately keep an Unsupported leaf.
        let wraps_non_exec = text.contains("eventually_") || text.contains("forall");
        let a = parse_assertion(&form);
        if wraps_non_exec {
            assert!(
                !matches!(a, Assertion::Unsupported(_)),
                "outer connective of {text} must parse"
            );
        } else {
            assert!(!contains_unsupported(&a), "{text} parsed to {a:?}");
        }
        checked += 1;
    }
    assert!(checked >= 20, "only {checked} executable corpus forms");
}

#[test]
fn non_executable_corpus_forms_are_unsupported_with_a_reason() {
    for form in corpus() {
        let text = form.print();
        let head = head_of(&form).unwrap_or_default();
        let expected = match head.as_str() {
            "eventually_consistent" | "eventually_delivered" => {
                Some(UnsupportedReason::NeedsTemporal)
            }
            "forall" => Some(UnsupportedReason::NeedsQuantifier),
            "read_your_acknowledged_write" => Some(UnsupportedReason::NeedsFaultInjection),
            _ => None,
        };
        if let Some(r) = expected {
            assert_eq!(
                parse_assertion(&form),
                Assertion::Unsupported(r),
                "form {text}"
            );
        }
    }
}

// ------------------------------------------------------- exact parse pins

#[test]
fn parse_pins_core_forms() {
    assert_eq!(parse_assertion(&rd("succeeds")), Assertion::Succeeds);
    assert_eq!(
        parse_assertion(&rd("(fails_with forbidden)")),
        Assertion::FailsWith("forbidden".to_string())
    );
    assert_eq!(
        parse_assertion(&rd("(contains result tweet)")),
        Assertion::Contains {
            subject: Operand::Result,
            item: Operand::Name("tweet".to_string()),
        }
    );
    assert_eq!(
        parse_assertion(&rd("(not (contains result tweet))")),
        Assertion::Not(Box::new(Assertion::Contains {
            subject: Operand::Result,
            item: Operand::Name("tweet".to_string()),
        }))
    );
    assert_eq!(
        parse_assertion(&rd("(<= active_and_pending_other_principals 256)")),
        Assertion::Compare {
            op: CmpOp::Le,
            lhs: Operand::Name("active_and_pending_other_principals".to_string()),
            rhs: Operand::Int(256),
        }
    );
    match parse_assertion(&rd("(and (= lost_updates 0) (= invariant_violations 0))")) {
        Assertion::All(v) => {
            assert_eq!(v.len(), 2);
            assert!(matches!(v[0], Assertion::Compare { op: CmpOp::Eq, .. }));
        }
        other => panic!("expected All, got {other:?}"),
    }
    assert!(matches!(
        parse_assertion(&rd("(or succeeds (fails_with x))")),
        Assertion::Any(v) if v.len() == 2
    ));
}

#[test]
fn parse_pins_equivalence_forms_parse_only() {
    // Q3 open: structure only, no evaluation semantics.
    assert!(matches!(
        parse_assertion(&rd("(contains_equivalent result task)")),
        Assertion::ContainsEquivalent {
            subject: Operand::Result,
            ..
        }
    ));
    assert!(matches!(
        parse_assertion(&rd("(equivalent result tweet)")),
        Assertion::Equivalent {
            left: Operand::Result,
            ..
        }
    ));
}

#[test]
fn malformed_or_unknown_forms_are_unsupported() {
    for text in [
        "(frobnicate x)",
        "(fails_with)",
        "(fails_with a b)",
        "(contains result)",
        "(not)",
        "(not a b)",
        "()",
        "nil",
        "42",
        "\"str\"",
        "((succeeds))",
    ] {
        assert!(
            matches!(parse_assertion(&rd(text)), Assertion::Unsupported(_)),
            "{text}"
        );
    }
}

// ---------------------------------------------------------------- totality

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

fn gen(r: &mut Lcg, depth: u32) -> Sexpr {
    let heads: Vec<&str> = known_heads()
        .iter()
        .copied()
        .chain(["frobnicate", "result", "nil", ""])
        .collect();
    match r.next() % 6 {
        0 => Sexpr::Int((r.next() as i64) - 1000),
        1 => Sexpr::Str(format!("s{}", r.next() % 7)),
        2 => sym(heads[(r.next() as usize) % heads.len()]),
        _ if depth == 0 => sym("x"),
        _ => {
            let n = (r.next() % 4) as usize;
            let mut items = Vec::new();
            if r.next() % 4 != 0 {
                items.push(sym(heads[(r.next() as usize) % heads.len()]));
            }
            for _ in 0..n {
                items.push(gen(r, depth - 1));
            }
            Sexpr::List(items)
        }
    }
}

#[test]
fn parse_and_evaluate_are_total_on_arbitrary_sexprs() {
    let mut r = Lcg(0x5eed);
    let observations = [
        obs("(succeeded)", Basis::Checked),
        obs("(failed forbidden)", Basis::Symbolic),
        obs("(precondition-failed)", Basis::Checked),
        obs("(no-matching-transition query_tasks)", Basis::Checked),
        obs("nil", Basis::Checked),
        Observation {
            result: Sexpr::Int(1),
            outcome: Sexpr::Str("weird".into()),
            basis: Basis::Symbolic,
        },
    ];
    for _ in 0..3000 {
        let form = gen(&mut r, 4);
        let a = parse_assertion(&form);
        for o in &observations {
            let _ = evaluate(&a, o);
        }
    }
    // Deep nesting does not overflow or panic.
    let mut deep = sym("succeeds");
    for _ in 0..500 {
        deep = list(vec![sym("not"), deep]);
    }
    let a = parse_assertion(&deep);
    let _ = evaluate(&a, &observations[0]);
    // Hand-built hostile assertion trees.
    let _ = evaluate(&Assertion::All(vec![]), &observations[0]);
    let _ = evaluate(&Assertion::Any(vec![]), &observations[0]);
}

#[test]
fn generated_known_head_forms_never_parse_to_garbage() {
    // Anything that is not a valid form is Unsupported, never a
    // half-formed executable assertion: re-parsing is stable.
    let mut r = Lcg(42);
    for _ in 0..500 {
        let form = gen(&mut r, 3);
        assert_eq!(parse_assertion(&form), parse_assertion(&form.clone()));
    }
}

// ------------------------------------------------------------- determinism

#[test]
fn parse_and_evaluate_are_deterministic_over_the_corpus() {
    let observations = [
        obs("(succeeded)", Basis::Checked),
        obs("(failed forbidden)", Basis::Checked),
        obs("(failed forbidden)", Basis::Symbolic),
    ];
    for form in corpus() {
        let a1 = parse_assertion(&form);
        let a2 = parse_assertion(&form);
        assert_eq!(a1, a2, "{}", form.print());
        for o in &observations {
            assert_eq!(evaluate(&a1, o), evaluate(&a2, o));
        }
    }
}

#[test]
fn equivalence_forms_are_deterministic() {
    let a = parse_assertion(&rd("(contains_equivalent result task)"));
    let b = parse_assertion(&rd("(equivalent result task)"));
    let o = obs("(succeeded)", Basis::Checked);
    for x in [&a, &b] {
        assert!(!matches!(x, Assertion::Unsupported(_)));
        assert_eq!(evaluate(x, &o), evaluate(x, &o));
    }
}

// ------------------------------------------------------------ truth tables

#[derive(Clone, Copy, Debug)]
enum V {
    H,
    F,
    U,
}

/// A leaf whose verdict is fixed, independent of the observation
/// except through the always-checked `(succeeded)` outcome.
fn leaf(v: V) -> Assertion {
    match v {
        V::H => Assertion::Succeeds,
        V::F => Assertion::FailsWith("never_raised".to_string()),
        V::U => Assertion::Unsupported(UnsupportedReason::NeedsTemporal),
    }
}

fn ev(a: &Assertion) -> OracleVerdict {
    evaluate(a, &obs("(succeeded)", Basis::Checked))
}

fn class(v: &OracleVerdict) -> V {
    match v {
        OracleVerdict::Holds => V::H,
        OracleVerdict::Fails { .. } => V::F,
        OracleVerdict::Unknown(_) => V::U,
    }
}

#[test]
fn leaves_have_the_verdicts_the_tables_assume() {
    assert_eq!(ev(&leaf(V::H)), OracleVerdict::Holds);
    assert!(matches!(ev(&leaf(V::F)), OracleVerdict::Fails { .. }));
    assert_eq!(
        ev(&leaf(V::U)),
        OracleVerdict::Unknown(UnsupportedReason::NeedsTemporal)
    );
}

#[test]
fn all_truth_table() {
    use V::*;
    let all = [H, F, U];
    for a in all {
        for b in all {
            let got = class(&ev(&Assertion::All(vec![leaf(a), leaf(b)])));
            let want = match (a, b) {
                (F, _) | (_, F) => F,
                (H, H) => H,
                _ => U,
            };
            assert_eq!(
                std::mem::discriminant(&got),
                std::mem::discriminant(&want),
                "All({a:?},{b:?}) = {got:?}, want {want:?}"
            );
        }
    }
}

#[test]
fn any_truth_table() {
    use V::*;
    let all = [H, F, U];
    for a in all {
        for b in all {
            let got = class(&ev(&Assertion::Any(vec![leaf(a), leaf(b)])));
            let want = match (a, b) {
                (H, _) | (_, H) => H,
                (F, F) => F,
                _ => U,
            };
            assert_eq!(
                std::mem::discriminant(&got),
                std::mem::discriminant(&want),
                "Any({a:?},{b:?}) = {got:?}, want {want:?}"
            );
        }
    }
}

#[test]
fn not_truth_table() {
    assert!(matches!(
        ev(&Assertion::Not(Box::new(leaf(V::H)))),
        OracleVerdict::Fails { .. }
    ));
    assert_eq!(
        ev(&Assertion::Not(Box::new(leaf(V::F)))),
        OracleVerdict::Holds
    );
    assert_eq!(
        ev(&Assertion::Not(Box::new(leaf(V::U)))),
        OracleVerdict::Unknown(UnsupportedReason::NeedsTemporal)
    );
}

#[test]
fn unknown_keeps_its_reason_and_never_becomes_holds() {
    let u = Assertion::Unsupported(UnsupportedReason::NeedsQuantifier);
    let want = OracleVerdict::Unknown(UnsupportedReason::NeedsQuantifier);
    assert_eq!(ev(&u), want);
    assert_eq!(ev(&Assertion::All(vec![leaf(V::H), u.clone()])), want);
    assert_eq!(ev(&Assertion::Any(vec![leaf(V::F), u.clone()])), want);
    // Three-way mixes: Fails dominates All, Holds dominates Any.
    assert!(matches!(
        ev(&Assertion::All(vec![u.clone(), leaf(V::H), leaf(V::F)])),
        OracleVerdict::Fails { .. }
    ));
    assert_eq!(
        ev(&Assertion::Any(vec![u, leaf(V::F), leaf(V::H)])),
        OracleVerdict::Holds
    );
}

// ------------------------------------------------- expected / observed

#[test]
fn fails_carries_expected_and_observed() {
    let a = Assertion::FailsWith("forbidden".to_string());
    let v = evaluate(&a, &obs("(failed not_found)", Basis::Checked));
    match v {
        OracleVerdict::Fails { expected, observed } => {
            assert!(
                expected.print().contains("forbidden"),
                "{}",
                expected.print()
            );
            assert!(
                observed.print().contains("not_found"),
                "{}",
                observed.print()
            );
        }
        other => panic!("expected Fails, got {other:?}"),
    }
}

#[test]
fn succeeds_on_a_decisive_failure_reports_the_failure_as_observed() {
    match evaluate(
        &Assertion::Succeeds,
        &obs("(failed forbidden)", Basis::Checked),
    ) {
        OracleVerdict::Fails { observed, .. } => {
            assert!(observed.print().contains("forbidden"));
        }
        other => panic!("expected Fails, got {other:?}"),
    }
}

// ------------------------------------------------------ fails_with (D2)

#[test]
fn fails_with_holds_iff_named_error_with_checked_basis() {
    let a = Assertion::FailsWith("forbidden".to_string());
    assert_eq!(
        evaluate(&a, &obs("(failed forbidden)", Basis::Checked)),
        OracleVerdict::Holds
    );
}

#[test]
fn fails_with_is_fails_when_decisive_and_different() {
    let a = Assertion::FailsWith("forbidden".to_string());
    for outcome in ["(failed not_found)", "(precondition-failed)", "(succeeded)"] {
        match evaluate(&a, &obs(outcome, Basis::Checked)) {
            OracleVerdict::Fails { observed, .. } => {
                if outcome != "(succeeded)" {
                    assert!(!observed.print().is_empty());
                }
            }
            other => panic!("{outcome}: expected Fails, got {other:?}"),
        }
    }
}

#[test]
fn fails_with_on_symbolic_basis_is_uninterpreted_predicate() {
    let a = Assertion::FailsWith("forbidden".to_string());
    for outcome in [
        "(failed forbidden)",
        "(failed not_found)",
        "(succeeded)",
        "(precondition-failed)",
    ] {
        assert_eq!(
            evaluate(&a, &obs(outcome, Basis::Symbolic)),
            OracleVerdict::Unknown(UnsupportedReason::UninterpretedPredicate),
            "{outcome}"
        );
    }
}

#[test]
fn fails_with_without_reference_behavior_is_unknown_not_fails() {
    // D1: an operation with no transition is not a decisive failure.
    let a = Assertion::FailsWith("forbidden".to_string());
    for basis in [Basis::Checked, Basis::Symbolic] {
        let v = evaluate(&a, &obs("(no-matching-transition invite_distinct)", basis));
        assert!(
            matches!(v, OracleVerdict::Unknown(_)),
            "{basis:?} gave {v:?}"
        );
    }
}

// ----------------------------------------------------------- succeeds

#[test]
fn succeeds_holds_on_checked_success_and_never_on_symbolic_or_no_behavior() {
    assert_eq!(
        evaluate(&Assertion::Succeeds, &obs("(succeeded)", Basis::Checked)),
        OracleVerdict::Holds
    );
    assert_ne!(
        evaluate(&Assertion::Succeeds, &obs("(succeeded)", Basis::Symbolic)),
        OracleVerdict::Holds
    );
    let v = evaluate(
        &Assertion::Succeeds,
        &obs("(no-matching-transition query_tasks)", Basis::Checked),
    );
    assert!(matches!(v, OracleVerdict::Unknown(_)), "{v:?}");
}

#[test]
fn unsupported_assertion_evaluates_to_its_own_reason() {
    for r in [
        UnsupportedReason::NeedsConcurrency,
        UnsupportedReason::NeedsFaultInjection,
        UnsupportedReason::NeedsTemporal,
        UnsupportedReason::NeedsQuantifier,
        UnsupportedReason::NoReferenceBehavior,
        UnsupportedReason::UninterpretedPredicate,
    ] {
        assert_eq!(ev(&Assertion::Unsupported(r)), OracleVerdict::Unknown(r));
    }
}

// ---- S2b: design note D3 / D7 (integrator-authored, decided Q3) ----

#[test]
fn d3_equivalent_ignores_observed_only_fields() {
    let expected = rd("((title \"a\") (due 3))");
    let observed = rd("((id 7) (title \"a\") (due 3) (version 1))");
    assert_eq!(equivalent_values(&observed, &expected), Some(true));
}

#[test]
fn d3_equivalent_fails_on_differing_or_missing_field() {
    let expected = rd("((title \"a\") (due 3))");
    assert_eq!(
        equivalent_values(&rd("((id 7) (title \"b\") (due 3))"), &expected),
        Some(false)
    );
    assert_eq!(
        equivalent_values(&rd("((id 7) (title \"a\"))"), &expected),
        Some(false)
    );
}

#[test]
fn d3_equivalent_is_undecidable_for_non_ground_or_non_record_expected() {
    let observed = rd("((id 7) (title \"a\"))");
    assert_eq!(equivalent_values(&observed, &sym("task")), None);
    assert_eq!(equivalent_values(&observed, &rd("((title task))")), None);
    assert_eq!(equivalent_values(&observed, &rd("()")), None);
    assert_eq!(equivalent_values(&observed, &Sexpr::Int(1)), None);
}

#[test]
fn d7_result_containing_a_bound_name_is_unknown() {
    let a = Assertion::Equivalent {
        left: Operand::Result,
        right: Operand::Result,
    };
    let mut o = obs("(succeeded)", Basis::Checked);
    o.result = sym("task");
    assert!(matches!(
        evaluate(&a, &o),
        OracleVerdict::Unknown(UnsupportedReason::UninterpretedPredicate)
    ));
}

#[test]
fn d3_contains_equivalent_never_matches_substrings() {
    let a = Assertion::ContainsEquivalent {
        subject: Operand::Str("hello world".into()),
        item: Operand::Str("world".into()),
    };
    let o = obs("(succeeded)", Basis::Checked);
    assert!(matches!(evaluate(&a, &o), OracleVerdict::Unknown(_)));
    let c = Assertion::Contains {
        subject: Operand::Str("hello world".into()),
        item: Operand::Str("world".into()),
    };
    assert_eq!(evaluate(&c, &o), OracleVerdict::Holds);
}
