//! S1 oracle tests for phase 11 (issue #47), `docs/rust-port-plan-phase11.md`
//! sections 2-4. They land RED against the `assertion.rs` stub and are
//! frozen: S2 implementers may not edit them.
//!
//! Open design item Q3: the equality semantics of `equivalent` /
//! `contains_equivalent` are NOT pinned here (parse + determinism only).
//! `parse_assertion` is context-free, so metric comparisons such as
//! `(<= x 256)` parse to `Compare` (the obligation kind is not visible
//! to the parser); `evaluate` must not turn an unbound metric into
//! `Holds`.

use gymnast_rs::assertion::{
    evaluate, parse_assertion, Assertion, CmpOp, Observation, Operand, OracleVerdict,
    UnsupportedReason,
};
use gymnast_rs::ir::{Ir, IrNode};
use gymnast_rs::sexpr::{self, Sexpr};
use gymnast_rs::transition::execute_trace;
use gymnast_rs::verify::lower_all_obligations;

fn p(text: &str) -> Assertion {
    parse_assertion(&sexpr::parse(text).unwrap_or_else(|e| panic!("bad test sexpr {text}: {e}")))
}

fn sym(s: &str) -> Operand {
    Operand::Sym(s.to_string())
}

fn unsupported(r: UnsupportedReason) -> Assertion {
    Assertion::Unsupported(r)
}

// ---------------------------------------------------------------- (a)

#[test]
fn parse_is_total_over_garbage() {
    let garbage = vec![
        Sexpr::List(vec![]),
        Sexpr::Int(7),
        Sexpr::Str("x".into()),
        Sexpr::sym("nonsense"),
        Sexpr::List(vec![Sexpr::Int(1), Sexpr::Int(2)]),
        Sexpr::List(vec![Sexpr::sym("fails_with")]),
        Sexpr::List(vec![Sexpr::sym("fails_with"), Sexpr::Int(1), Sexpr::Int(2)]),
        Sexpr::List(vec![Sexpr::sym("contains")]),
        Sexpr::List(vec![Sexpr::sym("not")]),
        Sexpr::List(vec![Sexpr::sym("not"), Sexpr::Int(1), Sexpr::Int(2)]),
        Sexpr::List(vec![Sexpr::sym("and")]),
        Sexpr::List(vec![Sexpr::sym("<="), Sexpr::sym("a")]),
        Sexpr::List(vec![Sexpr::List(vec![Sexpr::List(vec![])])]),
        Sexpr::List(vec![Sexpr::sym("forall"), Sexpr::Int(1)]),
    ];
    for g in &garbage {
        let a = parse_assertion(g);
        // Total and deterministic; evaluation is total too.
        assert_eq!(a, parse_assertion(g));
        let _ = evaluate(&a, &Observation::empty());
    }
}

// ---------------------------------------------------------------- (b)

#[test]
fn parses_core_forms() {
    assert_eq!(p("succeeds"), Assertion::Succeeds);
    assert_eq!(
        p("(fails_with forbidden)"),
        Assertion::FailsWith("forbidden".into())
    );
    assert_eq!(
        p("(fails_with sharing_limit)"),
        Assertion::FailsWith("sharing_limit".into())
    );
    assert_eq!(
        p("(contains result tweet)"),
        Assertion::Contains {
            subject: Operand::Result,
            item: sym("tweet")
        }
    );
    assert_eq!(
        p("(contains_equivalent result task)"),
        Assertion::ContainsEquivalent {
            subject: Operand::Result,
            item: sym("task")
        }
    );
    assert_eq!(
        p("(equivalent result tweet)"),
        Assertion::Equivalent {
            left: Operand::Result,
            right: sym("tweet")
        }
    );
    assert_eq!(
        p("(not (contains result tweet))"),
        Assertion::Not(Box::new(Assertion::Contains {
            subject: Operand::Result,
            item: sym("tweet")
        }))
    );
}

#[test]
fn parses_connectives() {
    assert_eq!(
        p("(and succeeds (fails_with x))"),
        Assertion::All(vec![Assertion::Succeeds, Assertion::FailsWith("x".into())])
    );
    assert_eq!(
        p("(or succeeds (fails_with x))"),
        Assertion::Any(vec![Assertion::Succeeds, Assertion::FailsWith("x".into())])
    );
}

#[test]
fn parses_comparisons() {
    assert_eq!(
        p("(<= active_and_pending_other_principals 256)"),
        Assertion::Compare {
            op: CmpOp::Le,
            lhs: sym("active_and_pending_other_principals"),
            rhs: Operand::Int(256)
        }
    );
    assert_eq!(
        p("(= lost_updates 0)"),
        Assertion::Compare {
            op: CmpOp::Eq,
            lhs: sym("lost_updates"),
            rhs: Operand::Int(0)
        }
    );
    assert_eq!(
        p("(< 1 2)"),
        Assertion::Compare {
            op: CmpOp::Lt,
            lhs: Operand::Int(1),
            rhs: Operand::Int(2)
        }
    );
    assert_eq!(
        p("(>= 2 1)"),
        Assertion::Compare {
            op: CmpOp::Ge,
            lhs: Operand::Int(2),
            rhs: Operand::Int(1)
        }
    );
    assert_eq!(
        p("(> 2 1)"),
        Assertion::Compare {
            op: CmpOp::Gt,
            lhs: Operand::Int(2),
            rhs: Operand::Int(1)
        }
    );
    // Calls keep call shape as an Expr operand.
    assert_eq!(
        p("(<= fanout_latency_p99 (seconds 60))"),
        Assertion::Compare {
            op: CmpOp::Le,
            lhs: sym("fanout_latency_p99"),
            rhs: Operand::Expr(sexpr::parse("(seconds 60)").unwrap())
        }
    );
    assert_eq!(
        p("(= tweet/like_count (count_unique_likers))"),
        Assertion::Compare {
            op: CmpOp::Eq,
            lhs: sym("tweet/like_count"),
            rhs: Operand::Expr(sexpr::parse("(count_unique_likers)").unwrap())
        }
    );
}

#[test]
fn parses_unsupported_forms_with_reasons() {
    assert_eq!(
        p("(eventually_consistent follower_count (seconds 120))"),
        unsupported(UnsupportedReason::NeedsTemporal)
    );
    assert_eq!(
        p("(eventually_delivered timeline_store (seconds 60))"),
        unsupported(UnsupportedReason::NeedsTemporal)
    );
    assert_eq!(
        p("read_your_acknowledged_write"),
        unsupported(UnsupportedReason::NeedsFaultInjection)
    );
    assert_eq!(
        p("(forall ((u User)) (<= (tweets_per_hour u) 300))"),
        unsupported(UnsupportedReason::NeedsQuantifier)
    );
    assert_eq!(
        p("(frobnicate x)"),
        unsupported(UnsupportedReason::UnknownForm)
    );
}

#[test]
fn unsupported_nests_inside_connectives() {
    assert_eq!(
        p("(and (and (eventually_consistent timeline_store (seconds 30)) (= lost_tweets 0)) (= phantom_tweets 0))"),
        Assertion::All(vec![
            Assertion::All(vec![
                unsupported(UnsupportedReason::NeedsTemporal),
                Assertion::Compare {
                    op: CmpOp::Eq,
                    lhs: sym("lost_tweets"),
                    rhs: Operand::Int(0)
                },
            ]),
            Assertion::Compare {
                op: CmpOp::Eq,
                lhs: sym("phantom_tweets"),
                rhs: Operand::Int(0)
            },
        ])
    );
}

// ---------------------------------------------------------------- (c)

fn t() -> Assertion {
    Assertion::Compare {
        op: CmpOp::Eq,
        lhs: Operand::Int(1),
        rhs: Operand::Int(1),
    }
}
fn f() -> Assertion {
    Assertion::Compare {
        op: CmpOp::Eq,
        lhs: Operand::Int(1),
        rhs: Operand::Int(2),
    }
}
fn u() -> Assertion {
    unsupported(UnsupportedReason::NeedsTemporal)
}

#[derive(Debug, PartialEq)]
enum V {
    H,
    F,
    U,
}

fn v(a: &Assertion) -> V {
    match evaluate(a, &Observation::empty()) {
        OracleVerdict::Holds => V::H,
        OracleVerdict::Fails { .. } => V::F,
        OracleVerdict::Unknown(_) => V::U,
    }
}

#[test]
fn literal_comparisons_are_decisive() {
    assert_eq!(v(&t()), V::H);
    assert_eq!(v(&f()), V::F);
    assert_eq!(v(&u()), V::U);
    assert_eq!(
        evaluate(&u(), &Observation::empty()),
        OracleVerdict::Unknown(UnsupportedReason::NeedsTemporal)
    );
    let lt = |a, b| Assertion::Compare {
        op: CmpOp::Lt,
        lhs: Operand::Int(a),
        rhs: Operand::Int(b),
    };
    assert_eq!(v(&lt(1, 2)), V::H);
    assert_eq!(v(&lt(2, 1)), V::F);
}

#[test]
fn all_truth_table() {
    let all = Assertion::All;
    assert_eq!(v(&all(vec![t(), t()])), V::H);
    assert_eq!(v(&all(vec![t(), f()])), V::F);
    assert_eq!(v(&all(vec![f(), t()])), V::F);
    assert_eq!(v(&all(vec![t(), u()])), V::U);
    assert_eq!(v(&all(vec![u(), t()])), V::U);
    assert_eq!(v(&all(vec![u(), f()])), V::F);
    assert_eq!(v(&all(vec![f(), u()])), V::F);
    assert_eq!(v(&all(vec![u(), u()])), V::U);
}

#[test]
fn any_truth_table() {
    let any = Assertion::Any;
    assert_eq!(v(&any(vec![f(), f()])), V::F);
    assert_eq!(v(&any(vec![t(), f()])), V::H);
    assert_eq!(v(&any(vec![f(), t()])), V::H);
    assert_eq!(v(&any(vec![t(), u()])), V::H);
    assert_eq!(v(&any(vec![u(), t()])), V::H);
    assert_eq!(v(&any(vec![f(), u()])), V::U);
    assert_eq!(v(&any(vec![u(), f()])), V::U);
    assert_eq!(v(&any(vec![u(), u()])), V::U);
}

#[test]
fn not_truth_table() {
    let not = |a| Assertion::Not(Box::new(a));
    assert_eq!(v(&not(t())), V::F);
    assert_eq!(v(&not(f())), V::H);
    assert_eq!(v(&not(u())), V::U);
    assert_eq!(v(&not(not(u()))), V::U);
    assert_eq!(v(&not(not(t()))), V::H);
}

#[test]
fn unknown_never_becomes_holds() {
    let not = |a| Assertion::Not(Box::new(a));
    for a in [
        u(),
        not(u()),
        Assertion::All(vec![u(), u()]),
        Assertion::Any(vec![u(), u()]),
        Assertion::All(vec![t(), u()]),
        Assertion::Any(vec![f(), u()]),
        unsupported(UnsupportedReason::NeedsConcurrency),
        unsupported(UnsupportedReason::NeedsFaultInjection),
        unsupported(UnsupportedReason::NeedsQuantifier),
        unsupported(UnsupportedReason::NoReferenceBehavior),
        unsupported(UnsupportedReason::UninterpretedPredicate),
        unsupported(UnsupportedReason::UnknownForm),
    ] {
        assert!(
            matches!(
                evaluate(&a, &Observation::empty()),
                OracleVerdict::Unknown(_)
            ),
            "{a:?} must be Unknown"
        );
    }
    // An unbound metric symbol is not evidence either way.
    let metric = Assertion::Compare {
        op: CmpOp::Eq,
        lhs: sym("lost_updates"),
        rhs: Operand::Int(0),
    };
    assert!(matches!(
        evaluate(&metric, &Observation::empty()),
        OracleVerdict::Unknown(_)
    ));
}

// ---------------------------------------------------------------- (d)

#[test]
fn parse_and_evaluate_are_deterministic() {
    let forms = [
        "succeeds",
        "(fails_with forbidden)",
        "(contains_equivalent result task)",
        "(equivalent result tweet)",
        "(not (contains result tweet))",
        "(and (= 1 1) (or succeeds (fails_with x)))",
        "read_your_acknowledged_write",
        "(frobnicate)",
    ];
    for text in forms {
        let a1 = p(text);
        let a2 = p(text);
        assert_eq!(a1, a2, "{text}");
        let obs = Observation::empty();
        assert_eq!(evaluate(&a1, &obs), evaluate(&a2, &obs), "{text}");
        assert_eq!(evaluate(&a1, &obs), evaluate(&a1, &obs), "{text}");
    }
}

// ---------------------------------------------------------------- (e)

fn l(items: Vec<Sexpr>) -> Sexpr {
    Sexpr::list(items)
}

fn behavior(name: &str, clauses: Vec<Sexpr>) -> IrNode {
    IrNode::new(
        format!("m/behavior/{name}"),
        "behavior",
        name.to_string(),
        vec![
            (
                ":on".to_string(),
                l(vec![
                    Sexpr::sym(&format!("svc/{name}")),
                    Sexpr::sym("user"),
                    Sexpr::sym("request"),
                ]),
            ),
            (":writes".to_string(), l(vec![Sexpr::sym("log")])),
        ],
        clauses,
    )
}

fn state(name: &str, initial: Sexpr) -> IrNode {
    IrNode::new(
        format!("m/state/{name}"),
        "state",
        name.to_string(),
        vec![(":initial".to_string(), initial)],
        vec![],
    )
}

fn ir_with(states: Vec<IrNode>, behaviors: Vec<IrNode>) -> Ir {
    Ir::new(
        "gymnast.ir/0.1".to_string(),
        "m".to_string(),
        vec![],
        states,
        behaviors,
        vec![],
        vec![],
        vec![],
    )
}

/// `(fails <err> :when <guard>)` clause.
fn fails(err: &str, guard: Sexpr) -> Sexpr {
    l(vec![
        Sexpr::sym("fails"),
        Sexpr::sym(err),
        Sexpr::sym(":when"),
        guard,
    ])
}

fn eq_count(n: i64) -> Sexpr {
    l(vec![Sexpr::sym("="), Sexpr::sym("count"), Sexpr::Int(n)])
}

/// Executes `(op actor 1)` once on an IR whose state is `count = 5`
/// and whose single behavior carries `clauses`.
fn observe(clauses: Vec<Sexpr>) -> Observation {
    let ir = ir_with(
        vec![
            state("count", Sexpr::Int(5)),
            state("log", Sexpr::sym("empty")),
        ],
        vec![behavior("op", clauses)],
    );
    let step = l(vec![Sexpr::sym("op"), Sexpr::sym("actor"), Sexpr::Int(1)]);
    Observation::from_trace(&execute_trace(&ir, &[step]))
}

fn outcome_of(obs: &Observation) -> String {
    obs.steps[0].outcome.print()
}

fn fails_with_matching(err: &str) -> Observation {
    // guard (= count 5) is decisive and TRUE -> the failure clause matches.
    let obs = observe(vec![fails(err, eq_count(5))]);
    assert_eq!(outcome_of(&obs), format!("(failed {err})"), "premise");
    assert!(!obs.steps[0].symbolic, "premise: decisive guard");
    obs
}

fn succeeded_decisive() -> Observation {
    // guard (= count 6) is decisive and FALSE -> no clause matches.
    let obs = observe(vec![fails("conflict", eq_count(6))]);
    assert_eq!(outcome_of(&obs), "(succeeded)", "premise");
    assert!(!obs.steps[0].symbolic, "premise: decisive guard");
    obs
}

fn precondition_failed_decisive() -> Observation {
    let obs = observe(vec![l(vec![Sexpr::sym("requires"), eq_count(99)])]);
    assert_eq!(outcome_of(&obs), "(precondition-failed)", "premise");
    assert!(!obs.steps[0].symbolic, "premise: decisive precondition");
    obs
}

fn symbolic_outcome() -> Observation {
    // may_edit_list is uninterpreted: the guard is Unknown, the clause
    // does not match, and the step succeeds with a symbolic basis.
    let guard = l(vec![
        Sexpr::sym("not"),
        l(vec![
            Sexpr::sym("may_edit_list"),
            Sexpr::sym("pre"),
            Sexpr::sym("user"),
            Sexpr::sym("request"),
        ]),
    ]);
    let obs = observe(vec![fails("forbidden", guard)]);
    assert_eq!(outcome_of(&obs), "(succeeded)", "premise");
    assert!(obs.steps[0].symbolic, "premise: uninterpreted guard");
    obs
}

#[test]
fn fails_with_holds_on_decisive_matching_failure() {
    let obs = fails_with_matching("sharing_limit");
    assert_eq!(
        evaluate(&Assertion::FailsWith("sharing_limit".into()), &obs),
        OracleVerdict::Holds
    );
}

#[test]
fn fails_with_fails_on_different_error_with_expected_and_observed() {
    let obs = fails_with_matching("conflict");
    match evaluate(&Assertion::FailsWith("forbidden".into()), &obs) {
        OracleVerdict::Fails { expected, observed } => {
            assert!(expected.print().contains("forbidden"), "{expected:?}");
            assert!(observed.print().contains("conflict"), "{observed:?}");
        }
        other => panic!("expected Fails, got {other:?}"),
    }
}

#[test]
fn fails_with_fails_when_step_succeeded_decisively() {
    let obs = succeeded_decisive();
    match evaluate(&Assertion::FailsWith("forbidden".into()), &obs) {
        OracleVerdict::Fails { expected, observed } => {
            assert!(expected.print().contains("forbidden"), "{expected:?}");
            assert!(observed.print().contains("succeeded"), "{observed:?}");
        }
        other => panic!("expected Fails, got {other:?}"),
    }
}

#[test]
fn precondition_failed_never_matches_fails_with() {
    let obs = precondition_failed_decisive();
    for err in ["precondition-failed", "precondition_failed", "forbidden"] {
        match evaluate(&Assertion::FailsWith(err.into()), &obs) {
            OracleVerdict::Fails { observed, .. } => {
                assert!(
                    observed.print().contains("precondition-failed"),
                    "{observed:?}"
                );
            }
            other => panic!("FailsWith({err}) must Fail, got {other:?}"),
        }
    }
    assert!(matches!(
        evaluate(&Assertion::Succeeds, &obs),
        OracleVerdict::Fails { .. }
    ));
}

#[test]
fn succeeds_holds_on_decisive_success() {
    assert_eq!(
        evaluate(&Assertion::Succeeds, &succeeded_decisive()),
        OracleVerdict::Holds
    );
}

#[test]
fn succeeds_fails_on_decisive_failure() {
    let obs = fails_with_matching("conflict");
    match evaluate(&Assertion::Succeeds, &obs) {
        OracleVerdict::Fails { observed, .. } => {
            assert!(observed.print().contains("conflict"), "{observed:?}");
        }
        other => panic!("expected Fails, got {other:?}"),
    }
}

#[test]
fn symbolic_basis_is_unknown_uninterpreted_predicate() {
    let obs = symbolic_outcome();
    assert_eq!(
        evaluate(&Assertion::FailsWith("forbidden".into()), &obs),
        OracleVerdict::Unknown(UnsupportedReason::UninterpretedPredicate)
    );
    assert_eq!(
        evaluate(&Assertion::Succeeds, &obs),
        OracleVerdict::Unknown(UnsupportedReason::UninterpretedPredicate)
    );
    // Propagates through connectives; never Holds.
    let not_fails = Assertion::Not(Box::new(Assertion::FailsWith("forbidden".into())));
    assert!(matches!(
        evaluate(&not_fails, &obs),
        OracleVerdict::Unknown(_)
    ));
}

#[test]
fn no_matching_transition_is_no_reference_behavior() {
    let ir = ir_with(
        vec![state("count", Sexpr::Int(5))],
        vec![behavior("op", vec![])],
    );
    let step = l(vec![
        Sexpr::sym("query_tasks"),
        Sexpr::sym("actor"),
        Sexpr::Int(1),
    ]);
    let obs = Observation::from_trace(&execute_trace(&ir, &[step]));
    assert!(
        outcome_of(&obs).contains("no-matching-transition"),
        "premise"
    );
    assert_eq!(
        evaluate(&Assertion::Succeeds, &obs),
        OracleVerdict::Unknown(UnsupportedReason::NoReferenceBehavior)
    );
    assert_eq!(
        evaluate(&Assertion::FailsWith("forbidden".into()), &obs),
        OracleVerdict::Unknown(UnsupportedReason::NoReferenceBehavior)
    );
}

#[test]
fn parsed_then_evaluated_end_to_end() {
    let obs = fails_with_matching("sharing_limit");
    assert_eq!(
        evaluate(&p("(fails_with sharing_limit)"), &obs),
        OracleVerdict::Holds
    );
    assert!(matches!(
        evaluate(&p("(fails_with forbidden)"), &obs),
        OracleVerdict::Fails { .. }
    ));
    assert_eq!(
        evaluate(&p("succeeds"), &succeeded_decisive()),
        OracleVerdict::Holds
    );
}

#[test]
fn equivalent_forms_evaluate_deterministically() {
    // Q3 open: only determinism and totality are pinned, not the verdict.
    let obs = succeeded_decisive();
    for text in [
        "(equivalent result tweet)",
        "(contains_equivalent result task)",
    ] {
        let a = p(text);
        assert_eq!(evaluate(&a, &obs), evaluate(&a, &obs));
    }
}

// ---------------------------------------------------------------- (f)

fn field<'a>(form: &'a Sexpr, key: &str) -> Option<&'a Sexpr> {
    form.as_list()?.iter().skip(1).find_map(|e| {
        let pair = e.as_list()?;
        (pair.len() >= 2 && pair[0].as_sym() == Some(key)).then(|| &pair[1])
    })
}

fn is_unknown_form(a: &Assertion) -> bool {
    match a {
        Assertion::Unsupported(UnsupportedReason::UnknownForm) => true,
        Assertion::Not(x) => is_unknown_form(x),
        Assertion::All(xs) | Assertion::Any(xs) => xs.iter().any(is_unknown_form),
        _ => false,
    }
}

#[test]
fn corpus_assertion_heads_are_all_known() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("examples dir")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("gym"))
        .collect();
    files.sort();
    assert!(files.len() >= 14, "expected the 14 example specs");

    let mut total = 0usize;
    let mut offenders: Vec<String> = Vec::new();
    for path in &files {
        let src = std::fs::read_to_string(path).unwrap();
        let (ast, diags) = gymnast_rs::parser::parse(&src);
        let file = ast.unwrap_or_else(|| panic!("{} did not parse: {diags:?}", path.display()));
        let (ir, _) = gymnast_rs::elaborate::elaborate_with_parse_diags(&file, &diags);
        let mut forms: Vec<Sexpr> = Vec::new();
        for ob in lower_all_obligations(&ir) {
            let kind = field(&ob, "kind").and_then(|k| k.as_sym()).unwrap_or("");
            match kind {
                "property" | "concurrency" | "fault" => {
                    if let Some(a) = field(&ob, "assertion") {
                        forms.push(a.clone());
                    }
                }
                "scenario" => {
                    if let Some(steps) = field(&ob, "steps").and_then(|s| s.as_list()) {
                        for step in steps {
                            if let Some(items) = step.as_list() {
                                if items.first().and_then(|h| h.as_sym()) == Some("then") {
                                    if let Some(a) = items.get(1) {
                                        forms.push(a.clone());
                                    }
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        for form in forms {
            total += 1;
            if is_unknown_form(&parse_assertion(&form)) {
                offenders.push(format!("{}: {}", path.display(), form.print()));
            }
        }
    }
    assert!(total >= 60, "corpus walk found only {total} assertions");
    assert!(
        offenders.is_empty(),
        "assertion forms parsed as unknown:\n{}",
        offenders.join("\n")
    );
}
