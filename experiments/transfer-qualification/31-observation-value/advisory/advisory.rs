//! Review-only scorer for one optional read-only observation. No executor,
//! allocator, I/O, clock access, training, retry, or model registration.
#![no_std]
#![forbid(unsafe_code)]

pub const FEATURE_SCHEMA: &str = "voi-predecision-eight-v1";
pub const MODEL_SCHEMA: &str = "voi-linear-delta-13x2-v1";
pub const UTILITY_SCHEMA: &str = "verified-fraction-minus-counted-work-lambda1-v1";
pub const WIDTH: usize = 13;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Profile<'a> {
    pub adapter: &'a str,
    /// Names/version of denominators, feature semantics and unit costs.
    pub accounting: &'a str,
    /// The continuation whose matched branches defined the labels.
    pub continuation: &'a str,
    pub candidate: &'a str,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Artifact<'a> {
    pub feature_schema: &'a str,
    pub model_schema: &'a str,
    pub utility_schema: &'a str,
    pub profile: Profile<'a>,
    pub completion: [f64; WIDTH],
    pub work: [f64; WIDTH],
    /// Nonnegative, adapter-specific frozen upper residual and decision margin.
    pub residual: f64,
    pub margin: Option<f64>,
}

/// Created once, after the caller has resolved its own trusted frozen reference.
/// Not suitable for authenticating untrusted data against itself.
pub struct Frozen<'a>(&'a Artifact<'a>);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refusal {
    MissingModel,
    InvalidModel,
    ModelMismatch,
    DisabledByCalibration,
    InvalidSchema,
    InvalidPolicy,
    Stop,
    Unknown,
    Complete,
    ObservationNotPermitted,
    InapplicableContinuation,
    InsufficientBudget,
    IncompatibleProfile,
    ScopeMismatch,
    InvalidTime,
    StaleEvidence,
    MissingFeatures,
    InvalidFeatures,
    InvalidEstimate,
}

fn id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:".contains(&b))
}
fn valid_profile(p: Profile<'_>) -> bool {
    id(p.adapter) && id(p.accounting) && id(p.continuation) && id(p.candidate)
}

/// Loader accepts only the expected complete ordered value tuple, not a
/// self-asserted version label. Pin comparison and all validation are cold path.
pub fn load<'a>(
    candidate: Option<&'a Artifact<'a>>,
    trusted: &Artifact<'_>,
) -> Result<Frozen<'a>, Refusal> {
    let a = candidate.ok_or(Refusal::MissingModel)?;
    if a.feature_schema != FEATURE_SCHEMA
        || a.model_schema != MODEL_SCHEMA
        || a.utility_schema != UTILITY_SCHEMA
    {
        return Err(Refusal::InvalidSchema);
    }
    if !valid_profile(a.profile)
        || !a.completion.iter().chain(&a.work).all(|x| x.is_finite())
        || !a.residual.is_finite()
        || a.residual < 0.0
        || a.margin
            .is_some_and(|m| !m.is_finite() || m < 0.0 || !(a.residual + m).is_finite())
    {
        return Err(Refusal::InvalidModel);
    }
    // Check numerical value AND bit patterns, including signed zero.
    if a != trusted
        || a.completion
            .iter()
            .chain(&a.work)
            .chain([&a.residual])
            .chain(a.margin.as_ref())
            .zip(
                trusted
                    .completion
                    .iter()
                    .chain(&trusted.work)
                    .chain([&trusted.residual])
                    .chain(trusted.margin.as_ref()),
            )
            .any(|(x, y)| x.to_bits() != y.to_bits())
    {
        return Err(Refusal::ModelMismatch);
    }
    Ok(Frozen(a))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Decision<'a> {
    pub run: &'a str,
    pub session: &'a str,
    pub generation: u64,
    pub goal: &'a str,
    pub clock: &'a str,
    pub last_attempt: u64,
    /// Exact same-clock ticks, not floating-point or rounded timestamps.
    pub cutoff: u64,
}
impl Decision<'_> {
    fn valid(self) -> bool {
        self.generation != 0 && id(self.run) && id(self.session) && id(self.goal) && id(self.clock)
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Eligible,
    Unknown,
    Stopped,
    Complete,
}

#[derive(Clone, Copy, Debug)]
pub struct ReadOffer {
    /// Explicit owner permission for this one kind of read, never a write.
    pub permitted: bool,
    pub remaining_reads: u32,
    pub remaining_units: u64,
    /// Positive adapter-certified *upper bound* on this proposed read, not
    /// normalized predicted mean cost. No bound -> no advice.
    pub max_units: Option<u64>,
}

#[derive(Clone, Copy, Debug)]
pub struct Gate<'a> {
    pub decision: Decision<'a>,
    pub expected: Profile<'a>,
    pub status: Status,
    pub max_age_ticks: u64,
    /// Is the exact continuation used to label this estimate applicable here?
    /// A read alone does not realize a paired refresh+repair benefit. This
    /// fact is not authority for this scorer (or anyone) to run that repair.
    pub continuation_applicable: bool,
    pub offer: ReadOffer,
}
#[derive(Clone, Copy, Debug)]
pub struct Evidence<'a> {
    pub decision: Decision<'a>,
    pub feature_schema: &'a str,
    pub profile: Profile<'a>,
    pub captured: u64,
    pub available: u64,
    /// All eight must be known, normalized from *predecision* observations.
    /// No default-zero fill. A learned uncertainty feature is not a missing value.
    pub features: Option<[f64; 8]>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Estimate {
    pub delta_completion: f64,
    pub delta_work: f64,
    pub net: f64,
    pub threshold: f64,
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Advisory {
    /// Display only. The caller does not acquire a capability or spend a budget.
    WouldObserveOnce(Estimate),
    NoExtraRead(Estimate),
    Abstain(Refusal),
}

// Binary64 product, followed by ordered Neumaier compensated summation.
// This matches the CPython 3.12 study reducer for finite fixture values;
// do not replace by Iterator::sum or fused multiply-add at the decision boundary.
fn dot(w: &[f64; WIDTH], b: &[f64; WIDTH]) -> Result<f64, Refusal> {
    let (mut sum, mut correction) = (0.0_f64, 0.0_f64);
    for i in 0..WIDTH {
        let v = w[i] * b[i];
        let t = sum + v;
        correction += if sum.abs() >= v.abs() {
            (sum - t) + v
        } else {
            (v - t) + sum
        };
        sum = t;
    }
    let out = if correction == 0. {
        sum
    } else {
        sum + correction
    };
    if out.is_finite() && correction.is_finite() {
        Ok(out)
    } else {
        Err(Refusal::InvalidEstimate)
    }
}

fn predict(a: &Artifact<'_>, x: [f64; 8]) -> Result<Estimate, Refusal> {
    if !x.iter().all(|v| v.is_finite() && (0.0..=1.0).contains(v)) {
        return Err(Refusal::InvalidFeatures);
    }
    let basis = [
        1.,
        x[0],
        x[1],
        x[2],
        x[3],
        x[4],
        x[5],
        x[6],
        x[7],
        x[1] * x[2],
        x[2] * x[6],
        x[3] * x[7],
        x[6] * x[7],
    ];
    let c = dot(&a.completion, &basis)?;
    let w = dot(&a.work, &basis)?;
    // Never use clamping to launder NaN/Inf into a legitimate prediction.
    if !c.is_finite() || !w.is_finite() {
        return Err(Refusal::InvalidEstimate);
    }
    let c = c.clamp(-1., 1.);
    let net = c - w;
    if !net.is_finite() {
        return Err(Refusal::InvalidEstimate);
    }
    Ok(Estimate {
        delta_completion: c,
        delta_work: w,
        net,
        threshold: a.residual + a.margin.ok_or(Refusal::DisabledByCalibration)?,
    })
}

/// The owner supplies a previously checked window + decision-time scope,
/// current stop/consent/budget, exact clocks, and locally qualified adapter
/// profile. Even the positive return is not permission to read or retry.
pub fn advise(model: Option<&Frozen<'_>>, g: Gate<'_>, e: Evidence<'_>) -> Advisory {
    use Advisory::*;
    use Refusal::*;
    match g.status {
        Status::Stopped => return Abstain(Stop),
        Status::Unknown => return Abstain(Unknown),
        Status::Complete => return Abstain(Complete),
        Status::Eligible => {}
    }
    if !g.offer.permitted {
        return Abstain(ObservationNotPermitted);
    }
    if !g.continuation_applicable {
        return Abstain(InapplicableContinuation);
    }
    if g.max_age_ticks == 0 {
        return Abstain(InvalidPolicy);
    }
    if !g.decision.valid() || e.decision != g.decision {
        return Abstain(ScopeMismatch);
    }
    if e.captured > e.available || e.available > g.decision.cutoff {
        return Abstain(InvalidTime);
    }
    if g.decision.cutoff - e.captured > g.max_age_ticks {
        return Abstain(StaleEvidence);
    }
    if g.offer.remaining_reads == 0
        || !matches!(g.offer.max_units,Some(n) if n>0 && n<=g.offer.remaining_units)
    {
        return Abstain(InsufficientBudget);
    }
    let Some(Frozen(a)) = model else {
        return Abstain(MissingModel);
    };
    if e.feature_schema != FEATURE_SCHEMA {
        return Abstain(InvalidSchema);
    }
    if g.expected != a.profile || e.profile != g.expected {
        return Abstain(IncompatibleProfile);
    }
    let Some(x) = e.features else {
        return Abstain(MissingFeatures);
    };
    match predict(a, x) {
        Ok(v) if v.net > v.threshold => WouldObserveOnce(v),
        Ok(v) => NoExtraRead(v),
        Err(r) => Abstain(r),
    }
}

impl Default for Advisory {
    fn default() -> Self {
        Self::Abstain(Refusal::MissingModel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const P: Profile<'static> = Profile {
        adapter: "owned-files",
        accounting: "manifest-slots-v1",
        continuation: "owned-inventory-preview",
        candidate: "frozen-evaluation",
    };
    fn a() -> Artifact<'static> {
        let mut c = [0.; 13];
        c[0] = 0.5;
        let mut w = [0.; 13];
        w[0] = 0.125;
        Artifact {
            feature_schema: FEATURE_SCHEMA,
            model_schema: MODEL_SCHEMA,
            utility_schema: UTILITY_SCHEMA,
            profile: P,
            completion: c,
            work: w,
            residual: 0.125,
            margin: Some(0.125),
        }
    }
    const D: Decision<'static> = Decision {
        run: "r",
        session: "s",
        generation: 1,
        goal: "g",
        clock: "qpc",
        last_attempt: 0,
        cutoff: 100,
    };
    fn g() -> Gate<'static> {
        Gate {
            decision: D,
            expected: P,
            status: Status::Eligible,
            max_age_ticks: 10,
            continuation_applicable: true,
            offer: ReadOffer {
                permitted: true,
                remaining_reads: 1,
                remaining_units: 4,
                max_units: Some(4),
            },
        }
    }
    fn e() -> Evidence<'static> {
        Evidence {
            decision: D,
            feature_schema: FEATURE_SCHEMA,
            profile: P,
            captured: 90,
            available: 100,
            features: Some([0.5; 8]),
        }
    }
    fn run(a: &Artifact, g: Gate, e: Evidence) -> Advisory {
        advise(Some(&load(Some(a), a).unwrap()), g, e)
    }
    use Advisory::*;
    use Refusal::*;
    #[test]
    fn default_and_missing_model_fail_closed() {
        assert_eq!(Advisory::default(), Abstain(MissingModel));
        assert_eq!(advise(None, g(), e()), Abstain(MissingModel));
        assert!(matches!(load(None, &a()), Err(MissingModel)));
    }
    #[test]
    fn crosses_zero_if_naively_reduced() {
        let mut a = a();
        a.completion = [0.; 13];
        a.work = [0.; 13];
        a.completion[..3].copy_from_slice(&[1e16, 1., -1e16]);
        assert_eq!(a.completion[..3].iter().sum::<f64>(), 0.);
        let e = Evidence {
            features: Some([1.; 8]),
            ..e()
        };
        let r = run(&a, g(), e);
        assert!(matches!(
            r,
            WouldObserveOnce(Estimate {
                delta_completion: 1.,
                ..
            })
        ));
        a.margin = None;
        assert_eq!(run(&a, g(), e), Abstain(DisabledByCalibration));
    }
    #[test]
    fn supports_all_weights_and_correct_order() {
        let x = [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8];
        let basis = [
            1.0,
            0.1,
            0.2,
            0.3,
            0.4,
            0.5,
            0.6,
            0.7,
            0.8,
            0.2 * 0.3,
            0.3 * 0.7,
            0.4 * 0.8,
            0.7 * 0.8,
        ];
        for i in 0..WIDTH {
            let mut a = a();
            a.completion = [0.; 13];
            a.work = [0.; 13];
            a.completion[i] = 1.;
            a.work[i] = -1.;
            let s = predict(&a, x).unwrap();
            assert_eq!(s.delta_completion, basis[i]);
            assert_eq!(s.delta_work, -basis[i]);
        }
    }
    #[test]
    fn ties_are_not_advice_boundary_is_strict() {
        let mut a = a();
        assert!(matches!(run(&a, g(), e()), WouldObserveOnce(_)));
        a.work[0] = 0.25;
        assert!(matches!(run(&a, g(), e()), NoExtraRead(_)));
        a.completion[0] = f64::from_bits(0.5f64.to_bits() + 1);
        assert!(matches!(run(&a, g(), e()), WouldObserveOnce(_)));
        a.completion[0] = f64::from_bits(0.5f64.to_bits() - 1);
        assert!(matches!(run(&a, g(), e()), NoExtraRead(_)));
    }
    #[test]
    fn stop_and_denial_override_any_prediction() {
        let mut g = g();
        g.status = Status::Stopped;
        g.offer.permitted = false;
        assert_eq!(advise(None, g, e()), Abstain(Stop));
        g.status = Status::Unknown;
        assert_eq!(run(&a(), g, e()), Abstain(Unknown));
        g.status = Status::Complete;
        assert_eq!(run(&a(), g, e()), Abstain(Complete));
        g.status = Status::Eligible;
        assert_eq!(run(&a(), g, e()), Abstain(ObservationNotPermitted));
    }
    #[test]
    fn a_read_alone_cannot_borrow_the_value_of_a_repair() {
        let limited = Gate {
            continuation_applicable: false,
            ..g()
        };
        assert_eq!(run(&a(), limited, e()), Abstain(InapplicableContinuation));
        let p = Profile {
            continuation: "reread-only",
            ..P
        };
        assert_eq!(
            run(
                &a(),
                Gate { expected: p, ..g() },
                Evidence { profile: p, ..e() }
            ),
            Abstain(IncompatibleProfile)
        );
    }
    #[test]
    fn exact_clock_cutoff_and_age_inclusive() {
        assert!(matches!(run(&a(), g(), e()), WouldObserveOnce(_)));
        let mut v = e();
        v.captured -= 1;
        assert_eq!(run(&a(), g(), v), Abstain(StaleEvidence));
        v = e();
        v.available += 1;
        assert_eq!(run(&a(), g(), v), Abstain(InvalidTime));
        v = e();
        v.available = v.captured - 1;
        assert_eq!(run(&a(), g(), v), Abstain(InvalidTime));
        let mut gate = g();
        gate.max_age_ticks = 0;
        assert_eq!(run(&a(), gate, e()), Abstain(InvalidPolicy));
    }
    #[test]
    fn bound_to_exact_owner_decision_and_clock() {
        for d in [
            Decision { generation: 2, ..D },
            Decision { cutoff: 99, ..D },
            Decision {
                clock: "other",
                ..D
            },
            Decision { run: "other", ..D },
            Decision {
                session: "other",
                ..D
            },
            Decision { goal: "other", ..D },
            Decision {
                last_attempt: 1,
                ..D
            },
        ] {
            let v = Evidence { decision: d, ..e() };
            assert_eq!(run(&a(), g(), v), Abstain(ScopeMismatch));
        }
        let d = Decision { generation: 0, ..D };
        let v = Evidence { decision: d, ..e() };
        let g = Gate { decision: d, ..g() };
        assert_eq!(run(&a(), g, v), Abstain(ScopeMismatch));
    }
    #[test]
    fn budget_treated_as_hard_upper_bound_not_model_mean() {
        let mut g = g();
        for n in [None, Some(0), Some(5), Some(u64::MAX)] {
            g.offer.max_units = n;
            assert_eq!(run(&a(), g, e()), Abstain(InsufficientBudget));
        }
        g.offer.max_units = Some(4);
        g.offer.remaining_reads = 0;
        assert_eq!(run(&a(), g, e()), Abstain(InsufficientBudget));
    }
    #[test]
    fn artifact_and_owner_metadata_mismatches() {
        let mut a = a();
        let trusted = a.clone();
        a.work[1] = -0.;
        assert!(matches!(load(Some(&a), &trusted), Err(ModelMismatch)));
        a = trusted.clone();
        a.work[5] += f64::EPSILON;
        assert!(matches!(load(Some(&a), &trusted), Err(ModelMismatch)));
        a = trusted.clone();
        a.margin = Some(0.25);
        assert!(matches!(load(Some(&a), &trusted), Err(ModelMismatch)));
        a = trusted.clone();
        a.feature_schema = "wrong";
        assert!(matches!(load(Some(&a), &a), Err(InvalidSchema)));
        a = trusted.clone();
        a.utility_schema = "gross-benefit";
        assert!(matches!(load(Some(&a), &a), Err(InvalidSchema)));
        let e = Evidence {
            feature_schema: "wrong",
            ..e()
        };
        assert_eq!(run(&trusted, g(), e), Abstain(InvalidSchema));
        let e = Evidence {
            feature_schema: FEATURE_SCHEMA,
            ..e
        };
        let p = Profile {
            accounting: "different-units",
            ..P
        };
        let bad = Evidence { profile: p, ..e };
        assert_eq!(run(&trusted, g(), bad), Abstain(IncompatibleProfile));
        let other = Profile {
            adapter: "unqualified-observer",
            ..P
        };
        let gate = Gate {
            expected: other,
            ..g()
        };
        assert_eq!(
            run(
                &trusted,
                gate,
                Evidence {
                    profile: other,
                    ..e
                }
            ),
            Abstain(IncompatibleProfile)
        );
    }
    #[test]
    fn no_imputation_or_nonfinite_input() {
        let mut e = e();
        e.features = None;
        assert_eq!(run(&a(), g(), e), Abstain(MissingFeatures));
        for idx in 0..8 {
            for val in [
                -1e-14,
                f64::from_bits(1f64.to_bits() + 1),
                f64::NAN,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ] {
                let mut x = [0.; 8];
                x[idx] = val;
                e.features = Some(x);
                assert_eq!(run(&a(), g(), e), Abstain(InvalidFeatures));
            }
        }
    }
    #[test]
    fn nonfinite_or_overflow_is_not_clamped_into_advice() {
        let mut a = a();
        let t = a.clone();
        for n in [f64::INFINITY, f64::NAN, f64::NEG_INFINITY] {
            for j in 0..WIDTH {
                a = t.clone();
                a.completion[j] = n;
                assert!(matches!(load(Some(&a), &a), Err(InvalidModel)));
                a = t.clone();
                a.work[j] = n;
                assert!(matches!(load(Some(&a), &a), Err(InvalidModel)));
            }
        }
        for r in [-0.00001, f64::INFINITY, f64::NAN] {
            a = t.clone();
            a.residual = r;
            assert!(matches!(load(Some(&a), &a), Err(InvalidModel)));
        }
        a = t.clone();
        a.margin = Some(f64::MAX);
        a.residual = f64::MAX;
        assert!(matches!(load(Some(&a), &a), Err(InvalidModel)));
        a = t.clone();
        a.completion.fill(f64::MAX);
        assert_eq!(run(&a, g(), e()), Abstain(InvalidEstimate));
        a = t.clone();
        a.work.fill(f64::MAX);
        assert_eq!(run(&a, g(), e()), Abstain(InvalidEstimate));
        a = t;
        a.completion[0] = 17.;
        a.work[0] = -1.75;
        let n = predict(&a, [0.; 8]).unwrap();
        assert_eq!(n.delta_completion, 1.);
        assert_eq!(n.delta_work, -1.75);
        assert_eq!(n.net, 2.75);
    }
}
