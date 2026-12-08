//! Executable acceptance-assertion algebra (phase 11, issue #47).
//!
//! STAGE S1 STUB: the types, `known_heads` and the total function
//! signatures are real; `parse_assertion` returns `Unsupported` for every
//! input and `evaluate` returns `Unknown(NoReferenceBehavior)` for every
//! assertion. Stage S2 implements them. Both functions are total and
//! panic-free.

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

/// Total: never panics. STUB: everything is `Unsupported`.
pub fn parse_assertion(_form: &Sexpr) -> Assertion {
    Assertion::Unsupported(UnsupportedReason::NoReferenceBehavior)
}

/// Total: never panics. STUB: always `Unknown(NoReferenceBehavior)`.
pub fn evaluate(_assertion: &Assertion, _observation: &Observation) -> OracleVerdict {
    OracleVerdict::Unknown(UnsupportedReason::NoReferenceBehavior)
}
