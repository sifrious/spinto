use laravel::console::{Console, command};
use laravel::db::{self, col};

use super::rows::{OBSERVATIONS, SIGHTINGS};
use crate::SpintoConfig;

/// Delete Spinto's observations and worker check-ins older than `SPINTO_RETENTION_DAYS` (C7).
///
/// Spinto schedules this hourly, so it runs wherever the application runs its scheduler.
#[command("spinto:prune")]
pub async fn prune(console: &mut Console) -> laravel::Result<()> {
    let days = laravel::config()
        .get::<SpintoConfig>()
        .map_or(7, |settings| settings.retention_days);
    let before = super::derive::retained_since(laravel::now().timestamp(), days);

    let observations = db::table(OBSERVATIONS)
        .filter(col("at").lt(before))
        .delete()
        .await?;
    let sightings = db::table(SIGHTINGS)
        .filter(col("last_seen_at").lt(before))
        .delete()
        .await?;

    console.info(format!(
        "Deleted {observations} observations and {sightings} worker check-ins from before {before}."
    ));

    Ok(())
}
