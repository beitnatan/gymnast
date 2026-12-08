//! Executable acceptance-assertion algebra (phase 11, issue #47).
//!
//! S1 STUB: the public types are the real ones from
//! `docs/rust-port-plan-phase11.md` section 3, but `parse_assertion` and
//! `evaluate` are deliberately trivially wrong (everything is
//! `Unsupported` / `Unknown`). Replaced by the real implementation in S2.

use crate::sexpr::Sexpr;
use crate::transition::{Trace, TraceStep};

#[derive(Debug, Clone, PartialEq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    /// The step's `result` value.
    Result,
    Sym(String),
    Int(i64),
    Str(String),
    /// Any other expression, kept verbatim (calls such as `(seconds 60)`).
    Expr(Sexpr),
}

#[derive(Debug, Clone, PartialEq)]
pub enum UnsupportedReason {
    /// Placeholder: head outside the known set (design D4 rejects these
    /// at check time in S4; the parser reports them here meanwhile).
    UnknownForm,
    NeedsConcurrency,
    NeedsFaultInjection,
    NeedsTemporal,
    NeedsQuantifier,
    NoReferenceBehavior,
    UninterpretedPredicate,
}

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
pub enum OracleVerdict {
    Holds,
    Fails { expected: Sexpr, observed: Sexpr },
    Unknown(UnsupportedReason),
}

/// What an oracle is evaluated against: the executed trace steps.
#[derive(Debug, Clone, PartialEq)]
pub struct Observation {
    pub steps: Vec<TraceStep>,
}

impl Observation {
    pub fn empty() -> Observation {
        Observation { steps: vec![] }
    }

    pub fn from_trace(trace: &Trace) -> Observation {
        Observation {
            steps: trace.steps.clone(),
        }
    }

    pub fn from_step(step: TraceStep) -> Observation {
        Observation { steps: vec![step] }
    }
}

/// Total over any `Sexpr`. S1 stub: everything is `UnknownForm`.
pub fn parse_assertion(_form: &Sexpr) -> Assertion {
    Assertion::Unsupported(UnsupportedReason::UnknownForm)
}

/// Total tri-state evaluation. S1 stub: always `Unknown`.
pub fn evaluate(_assertion: &Assertion, _obs: &Observation) -> OracleVerdict {
    OracleVerdict::Unknown(UnsupportedReason::UnknownForm)
}
