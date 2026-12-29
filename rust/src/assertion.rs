//! Executable acceptance-assertion algebra (phase 11, issue #47).
//!
//! Stage S2: `parse_assertion` and `evaluate` are total, panic-free and
//! deterministic; evaluation is tri-state and never turns `Unknown`
//! into `Holds`.

use crate::sexpr::Sexpr;
use crate::transition::TraceStep;

#[derive(Debug, Clone, PartialEq)]
pub enum Assertion {
    Succeeds,
    FailsWith(String),
    Contains {
        subject: Operand,
        item: Operand,
    },
    ContainsEquivalent {
        subject: Operand,
        item: Operand,
    },
    Equivalent {
        left: Operand,
        right: Operand,
    },
    Not(Box<Assertion>),
    All(Vec<Assertion>),
    Any(Vec<Assertion>),
    Compare {
        op: CmpOp,
        lhs: Operand,
        rhs: Operand,
    },
    Unsupported(UnsupportedReason),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    /// The step's `result` value (the surface word `result`).
    Result,
    /// A bare name (e.g. `task`, `lost_updates`).
    Name(String),
    Int(i64),
    Str(String),
    /// Any other expression, kept verbatim.
    Expr(Sexpr),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedReason {
    NeedsConcurrency,
    NeedsFaultInjection,
    NeedsTemporal,
    NeedsQuantifier,
    NoReferenceBehavior,
    UninterpretedPredicate,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OracleVerdict {
    Holds,
    Fails { expected: Sexpr, observed: Sexpr },
    Unknown(UnsupportedReason),
}

/// Whether the observed step rested on a permissive (unchecked) default.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    Symbolic,
    Checked,
}

/// What an assertion is evaluated against; mirrors the relevant fields
/// of `transition::TraceStep`.
#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub result: Sexpr,
    /// `(succeeded)` | `(failed <error>)` | `(precondition-failed)` |
    /// `(no-matching-transition <op>)` | `(ambiguous-operation <op>)`
    pub outcome: Sexpr,
    pub basis: Basis,
}

impl Observation {
    pub fn from_step(step: &TraceStep) -> Observation {
        Observation {
            result: step.result.clone().unwrap_or_else(|| Sexpr::List(vec![])),
            outcome: step.outcome.clone(),
            basis: if step.symbolic {
                Basis::Symbolic
            } else {
                Basis::Checked
            },
        }
    }
}

/// Every assertion head the surface accepts (head symbols, or bare
/// symbols for nullary forms).
pub fn known_heads() -> &'static [&'static str] {
    &[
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
        "forall",
        "exists",
        "eventually_consistent",
        "eventually_delivered",
        "read_your_acknowledged_write",
    ]
}

fn nullary_or_list(form: &Sexpr) -> Option<(&str, &[Sexpr])> {
    match form {
        Sexpr::Sym(s) => Some((s.as_str(), &[])),
        Sexpr::List(items) => {
            let h = items.first()?.as_sym()?;
            Some((h, &items[1..]))
        }
        _ => None,
    }
}

fn parse_operand(x: &Sexpr) -> Operand {
    match x {
        Sexpr::Sym(s) if s == "result" => Operand::Result,
        Sexpr::Sym(s) => Operand::Name(s.clone()),
        Sexpr::Int(i) => Operand::Int(*i),
        Sexpr::Str(s) => Operand::Str(s.clone()),
        other => Operand::Expr(other.clone()),
    }
}

/// Total: never panics. Malformed or unknown forms are `Unsupported`.
pub fn parse_assertion(form: &Sexpr) -> Assertion {
    use Assertion as A;
    let bad = A::Unsupported(UnsupportedReason::NoReferenceBehavior);
    let Some((head, args)) = nullary_or_list(form) else {
        return bad;
    };
    let is_list = matches!(form, Sexpr::List(_));
    let two = |f: &dyn Fn(Operand, Operand) -> Assertion| {
        if is_list && args.len() == 2 {
            f(parse_operand(&args[0]), parse_operand(&args[1]))
        } else {
            A::Unsupported(UnsupportedReason::NoReferenceBehavior)
        }
    };
    let cmp = |op: CmpOp| two(&|l, r| A::Compare { op, lhs: l, rhs: r });
    match head {
        "succeeds" if args.is_empty() => A::Succeeds,
        "fails_with" if is_list && args.len() == 1 => match args[0].as_sym() {
            Some(e) => A::FailsWith(e.to_string()),
            None => bad,
        },
        "contains" => two(&|s, i| A::Contains {
            subject: s,
            item: i,
        }),
        "contains_equivalent" => two(&|s, i| A::ContainsEquivalent {
            subject: s,
            item: i,
        }),
        "equivalent" => two(&|l, r| A::Equivalent { left: l, right: r }),
        "not" if is_list && args.len() == 1 => A::Not(Box::new(parse_assertion(&args[0]))),
        "and" if is_list => A::All(args.iter().map(parse_assertion).collect()),
        "or" if is_list => A::Any(args.iter().map(parse_assertion).collect()),
        "=" => cmp(CmpOp::Eq),
        "!=" => cmp(CmpOp::Ne),
        "<" => cmp(CmpOp::Lt),
        "<=" => cmp(CmpOp::Le),
        ">" => cmp(CmpOp::Gt),
        ">=" => cmp(CmpOp::Ge),
        "forall" | "exists" => A::Unsupported(UnsupportedReason::NeedsQuantifier),
        "eventually_consistent" | "eventually_delivered" => {
            A::Unsupported(UnsupportedReason::NeedsTemporal)
        }
        "read_your_acknowledged_write" => A::Unsupported(UnsupportedReason::NeedsFaultInjection),
        _ => bad,
    }
}

fn operand_sexpr(o: &Operand) -> Sexpr {
    match o {
        Operand::Result => Sexpr::sym("result"),
        Operand::Name(n) => Sexpr::sym(n),
        Operand::Int(i) => Sexpr::Int(*i),
        Operand::Str(s) => Sexpr::Str(s.clone()),
        Operand::Expr(e) => e.clone(),
    }
}

fn form(head: &str, args: Vec<Sexpr>) -> Sexpr {
    let mut items = vec![Sexpr::sym(head)];
    items.extend(args);
    Sexpr::List(items)
}

fn to_sexpr(a: &Assertion) -> Sexpr {
    match a {
        Assertion::Succeeds => Sexpr::sym("succeeds"),
        Assertion::FailsWith(e) => form("fails_with", vec![Sexpr::sym(e)]),
        Assertion::Contains { subject, item } => form(
            "contains",
            vec![operand_sexpr(subject), operand_sexpr(item)],
        ),
        Assertion::ContainsEquivalent { subject, item } => form(
            "contains_equivalent",
            vec![operand_sexpr(subject), operand_sexpr(item)],
        ),
        Assertion::Equivalent { left, right } => form(
            "equivalent",
            vec![operand_sexpr(left), operand_sexpr(right)],
        ),
        Assertion::Not(x) => form("not", vec![to_sexpr(x)]),
        Assertion::All(v) => form("and", v.iter().map(to_sexpr).collect()),
        Assertion::Any(v) => form("or", v.iter().map(to_sexpr).collect()),
        Assertion::Compare { op, lhs, rhs } => {
            let h = match op {
                CmpOp::Eq => "=",
                CmpOp::Ne => "!=",
                CmpOp::Lt => "<",
                CmpOp::Le => "<=",
                CmpOp::Gt => ">",
                CmpOp::Ge => ">=",
            };
            form(h, vec![operand_sexpr(lhs), operand_sexpr(rhs)])
        }
        Assertion::Unsupported(_) => Sexpr::sym("unsupported"),
    }
}

fn outcome_kind(o: &Sexpr) -> (&str, Option<&Sexpr>) {
    match o {
        Sexpr::List(items) => match items.first().and_then(|h| h.as_sym()) {
            Some(h) => (h, items.get(1)),
            None => ("", None),
        },
        Sexpr::Sym(s) => (s.as_str(), None),
        _ => ("", None),
    }
}

fn unknown(r: UnsupportedReason) -> OracleVerdict {
    OracleVerdict::Unknown(r)
}

fn fails(expected: Sexpr, observed: Sexpr) -> OracleVerdict {
    OracleVerdict::Fails { expected, observed }
}

/// Value of an operand against an observation, or the reason it has none.
fn operand_value(o: &Operand, obs: &Observation) -> Result<Sexpr, UnsupportedReason> {
    match o {
        Operand::Int(i) => Ok(Sexpr::Int(*i)),
        Operand::Str(s) => Ok(Sexpr::Str(s.clone())),
        Operand::Result => {
            if outcome_kind(&obs.outcome).0 != "succeeded" {
                return Err(UnsupportedReason::NoReferenceBehavior);
            }
            if obs.basis == Basis::Symbolic {
                return Err(UnsupportedReason::UninterpretedPredicate);
            }
            if !is_ground(&obs.result) {
                return Err(UnsupportedReason::UninterpretedPredicate);
            }
            Ok(obs.result.clone())
        }
        // Names and free expressions are not bound by an Observation.
        Operand::Name(_) | Operand::Expr(_) => Err(UnsupportedReason::NoReferenceBehavior),
    }
}

fn pair_values(
    a: &Operand,
    b: &Operand,
    obs: &Observation,
) -> Result<(Sexpr, Sexpr), OracleVerdict> {
    let x = operand_value(a, obs).map_err(unknown)?;
    let y = operand_value(b, obs).map_err(unknown)?;
    Ok((x, y))
}

/// A record is a non-empty list of `(field value)` pairs.
fn record_fields(x: &Sexpr) -> Option<Vec<(&str, &Sexpr)>> {
    let Sexpr::List(items) = x else { return None };
    if items.is_empty() {
        return None;
    }
    items
        .iter()
        .map(|i| match i {
            Sexpr::List(p) if p.len() == 2 => match &p[0] {
                Sexpr::Sym(k) => Some((k.as_str(), &p[1])),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Ground data: literals, `nil`/`t`, and lists of ground data. Any other
/// symbol is a name bound by a generator, actor or `given` (design note
/// D7) and is not data. Record field names are not values.
pub fn is_ground(x: &Sexpr) -> bool {
    match x {
        Sexpr::Int(_) | Sexpr::Str(_) => true,
        Sexpr::Sym(s) => s == "nil" || s == "t",
        Sexpr::List(xs) => match record_fields(x) {
            Some(fs) => fs.iter().all(|(_, v)| is_ground(v)),
            None => xs.iter().all(is_ground),
        },
    }
}

/// Design note D3 (Q3, decided): `observed` is equivalent to `expected`
/// iff `expected` is a ground, non-empty record and every field it has
/// appears in `observed` with an equal value under `Sexpr::print`.
/// Fields present only in `observed` (id, version, timestamps) are
/// ignored; there is no field-name list. `None` means undecidable
/// (non-record, empty or non-ground `expected`, non-record `observed`).
pub fn equivalent_values(observed: &Sexpr, expected: &Sexpr) -> Option<bool> {
    if !is_ground(expected) || !is_ground(observed) {
        return None;
    }
    let want = record_fields(expected)?;
    let have = record_fields(observed)?;
    Some(want.iter().all(|(k, v)| {
        have.iter()
            .any(|(hk, hv)| hk == k && hv.print() == v.print())
    }))
}

fn eval_outcome(assertion: &Assertion, obs: &Observation) -> OracleVerdict {
    let (kind, detail) = outcome_kind(&obs.outcome);
    // D1: no reference behavior is not a decisive failure.
    if !matches!(kind, "succeeded" | "failed" | "precondition-failed") {
        return unknown(UnsupportedReason::NoReferenceBehavior);
    }
    // D2: a symbolic basis rests on an uninterpreted guard.
    if obs.basis == Basis::Symbolic {
        return unknown(UnsupportedReason::UninterpretedPredicate);
    }
    let observed = obs.outcome.clone();
    match assertion {
        Assertion::FailsWith(e) => {
            if kind == "failed" && detail.and_then(|d| d.as_sym()) == Some(e.as_str()) {
                OracleVerdict::Holds
            } else {
                fails(form("failed", vec![Sexpr::sym(e)]), observed)
            }
        }
        _ => {
            if kind == "succeeded" {
                OracleVerdict::Holds
            } else {
                fails(Sexpr::List(vec![Sexpr::sym("succeeded")]), observed)
            }
        }
    }
}

/// Total: never panics. Tri-state; `Unknown` is never converted to `Holds`.
pub fn evaluate(assertion: &Assertion, obs: &Observation) -> OracleVerdict {
    use OracleVerdict as V;
    match assertion {
        Assertion::Unsupported(r) => unknown(*r),
        Assertion::Succeeds | Assertion::FailsWith(_) => eval_outcome(assertion, obs),
        Assertion::Equivalent { left, right } => match pair_values(left, right, obs) {
            Err(v) => v,
            Ok((a, b)) => match equivalent_values(&a, &b) {
                Some(true) => V::Holds,
                Some(false) => fails(b, a),
                None => unknown(UnsupportedReason::NoReferenceBehavior),
            },
        },
        Assertion::ContainsEquivalent { subject, item } => match pair_values(subject, item, obs) {
            Err(v) => v,
            Ok((s, i)) => match &s {
                Sexpr::List(xs) if is_ground(&s) && record_fields(&i).is_some() => {
                    let mut decided = true;
                    for x in xs {
                        match equivalent_values(x, &i) {
                            Some(true) => return V::Holds,
                            Some(false) => {}
                            None => decided = false,
                        }
                    }
                    if decided {
                        fails(i, s)
                    } else {
                        unknown(UnsupportedReason::NoReferenceBehavior)
                    }
                }
                _ => unknown(UnsupportedReason::NoReferenceBehavior),
            },
        },
        Assertion::Contains { subject, item } => match pair_values(subject, item, obs) {
            Err(v) => v,
            Ok((s, i)) => match &s {
                Sexpr::List(xs) => {
                    if xs.iter().any(|x| x.print() == i.print()) {
                        V::Holds
                    } else {
                        fails(i, s)
                    }
                }
                Sexpr::Str(h) => match &i {
                    Sexpr::Str(n) if h.contains(n.as_str()) => V::Holds,
                    Sexpr::Str(_) => fails(i, s),
                    _ => unknown(UnsupportedReason::NoReferenceBehavior),
                },
                _ => unknown(UnsupportedReason::NoReferenceBehavior),
            },
        },
        Assertion::Compare { op, lhs, rhs } => match pair_values(lhs, rhs, obs) {
            Err(v) => v,
            Ok((Sexpr::Int(a), Sexpr::Int(b))) => {
                let ok = match op {
                    CmpOp::Eq => a == b,
                    CmpOp::Ne => a != b,
                    CmpOp::Lt => a < b,
                    CmpOp::Le => a <= b,
                    CmpOp::Gt => a > b,
                    CmpOp::Ge => a >= b,
                };
                if ok {
                    V::Holds
                } else {
                    fails(
                        to_sexpr(assertion),
                        Sexpr::List(vec![Sexpr::Int(a), Sexpr::Int(b)]),
                    )
                }
            }
            Ok(_) => unknown(UnsupportedReason::NoReferenceBehavior),
        },
        Assertion::Not(inner) => match evaluate(inner, obs) {
            V::Holds => fails(to_sexpr(assertion), to_sexpr(inner)),
            V::Fails { .. } => V::Holds,
            u => u,
        },
        Assertion::All(items) => {
            let mut unk = None;
            for it in items {
                match evaluate(it, obs) {
                    f @ V::Fails { .. } => return f,
                    V::Unknown(r) => {
                        unk.get_or_insert(r);
                    }
                    V::Holds => {}
                }
            }
            match unk {
                Some(r) => V::Unknown(r),
                None => V::Holds,
            }
        }
        Assertion::Any(items) => {
            let mut unk = None;
            let mut first_fail = None;
            for it in items {
                match evaluate(it, obs) {
                    V::Holds => return V::Holds,
                    V::Unknown(r) => {
                        unk.get_or_insert(r);
                    }
                    f @ V::Fails { .. } => {
                        first_fail.get_or_insert(f);
                    }
                }
            }
            match (unk, first_fail) {
                (Some(r), _) => V::Unknown(r),
                (None, Some(f)) => f,
                (None, None) => fails(to_sexpr(assertion), Sexpr::List(vec![])),
            }
        }
    }
}
