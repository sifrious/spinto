//! Expected behaviors the host application declares ride on [`EvidenceCheck`](super::EvidenceCheck),
//! beside Spinto's own checks against the store and the runtime. A host's check has an ID that
//! starts with [`EXPECTATION_PREFIX`]; Spinto's own never do. Its `detail` names the expected
//! value, the observed value and the records it compared. The TypeScript mirror is
//! `resources/js/contracts/checks.ts`.

/// The ID prefix of a check the host declared, as in `expectation:Welcome pack builds within 10 s`.
pub const EXPECTATION_PREFIX: &str = "expectation:";
