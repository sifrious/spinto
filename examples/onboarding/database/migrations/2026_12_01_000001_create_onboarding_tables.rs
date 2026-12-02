use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("customers", |table| {
            table.id();
            table.string("name");
            table.string("email");
            table.string("plan");
            table.timestamps();
        })
        .await?;

    // One row per execution of an external side effect, so a demo can count how often each step's work
    // actually ran, including the runs a worker crash repeats.
    tx.schema()
        .create("side_effects", |table| {
            table.id();
            table.string("run_id").length(36).index();
            table.string("step");
            table.integer("attempt");
            table.timestamp("created_at");
        })
        .await
}
