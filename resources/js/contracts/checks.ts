/*
 * The TypeScript mirror of src/contracts/checks.rs. Change both together.
 */

/**
 * The ID prefix of an evidence check the host application declared, as in
 * `expectation:Welcome pack builds within 10 s`. Spinto's own checks never start with it. Such a
 * check's `detail` names the expected value, the observed value and the records it compared.
 */
export const EXPECTATION_PREFIX = 'expectation:';
