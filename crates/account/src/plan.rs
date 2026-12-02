//! Whether the workspace's plan includes Craneye CAD.

use crate::api::WhoAmI;

/// Always `true` today: every workspace is on the unlimited pilot plan. This is the one hook for
/// the limits engine. Its future source is a feature key in backend `packages/shared/src/plans.ts`
/// (`FEATURE_LIMIT_KEYS`), resolved by `apps/api/src/lib/entitlements.ts::effectiveLimits` and
/// exposed on `GET /v1/auth/whoami` to every role (today `tenant.plan` is shown to owners only).
pub fn cad_allowed(_who: &WhoAmI) -> bool {
    true
}
