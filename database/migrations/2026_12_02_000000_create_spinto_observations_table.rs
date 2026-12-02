use laravel::db::AnyTransaction;

/// What Spinto's observer saw happen: job attempts, workflow advances, step tries and run endings.
/// Rows are only inserted, never updated, and `spinto:prune` deletes them after
/// `SPINTO_RETENTION_DAYS`.
pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("spinto_observations", |table| {
            table.string("kind").length(16);
            table.string("subject");
            table.string("part");
            table.big_integer("attempt");
            table.timestamp("at");
            table.string("job").nullable();
            table.big_integer("job_attempt").nullable();
            table.string("name");
            table.string("outcome").length(32).nullable();
            table.big_integer("duration_ms").nullable();
            table.text("error_line").nullable();
            table.string("queue").nullable();
            table.string("trace_id").length(32).nullable();

            table.primary(["kind", "subject", "part", "attempt", "at"]);
            table.index(["subject", "at"]);
            table.index(["job"]);
            table.index(["at"]);
        })
        .await
}
