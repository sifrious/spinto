use laravel::db::Transaction;

/// Each queue worker process Spinto runs in checks in here. `last_seen_at` is the only column
/// Spinto updates.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("spinto_worker_sightings", |table| {
            table.string("host");
            table.big_integer("pid");
            table.timestamp("started_at");
            table.string("connection");
            table.text("queues");
            table.timestamp("last_seen_at").index();

            table.primary(["host", "pid", "started_at"]);
        })
        .await
}
