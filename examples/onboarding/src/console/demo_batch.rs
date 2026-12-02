//! `demo:batch`: a real batch of contact imports in which one part fails for good, so Spinto's
//! queue pages have real `job_batches`, `job_batch_jobs` and `failed_jobs` rows to read.

use laravel::console::{Console, command};
use laravel::context;
use laravel::queue::{self, Queueable, job};
use laravel::task;
use laravel::time::ToSpan;

/// A hidden context value the batch is dispatched with. The runtime keeps it in clear text in
/// each job's payload; Spinto must never show it or its name.
pub const HIDDEN_CONTEXT_KEY: &str = "import_signing_secret";
pub const HIDDEN_CONTEXT_VALUE: &str = "hidden-import-value-5c1e";

/// Imports one part of a contact list. A part with a row that isn't an email address fails for
/// good: retrying it can't help.
#[derive(Queueable)]
pub struct ImportContacts {
    pub import: String,
    pub part: u32,
    pub rows: Vec<String>,
    /// How long the part takes, so a worker is busy with it long enough to look.
    pub seconds: i64,
}

#[job(name = "demo.import-contacts")]
impl ImportContacts {
    async fn handle(self) -> laravel::Result<()> {
        task::sleep(self.seconds.seconds()).await;

        if let Some((index, row)) = self.rows.iter().enumerate().find(|(_, row)| !row.contains('@')) {
            return Err(laravel::Error::msg(format!(
                "row {} of part {} of {} isn't an email address: `{row}`",
                index + 1,
                self.part,
                self.import
            )));
        }

        Ok(())
    }
}

/// Dispatch a batch of contact imports in which one part fails for good.
#[command("demo:batch")]
pub async fn batch(
    /// How many parts the import has.
    #[arg(long, default_value_t = 4)]
    parts: u32,
    /// The part whose rows include one that isn't an email address.
    #[arg(long, default_value_t = 2)]
    failing_part: u32,
    /// How many seconds each part takes.
    #[arg(long, default_value_t = 3)]
    seconds: i64,
    console: &mut Console,
) -> laravel::Result<()> {
    let import = format!("contacts-{}", laravel::now().timestamp().as_second());
    let jobs: Vec<ImportContacts> = (1..=parts)
        .map(|part| ImportContacts {
            import: import.clone(),
            part,
            rows: (1..=3)
                .map(|row| {
                    if part == failing_part && row == 2 {
                        format!("contact {row} of part {part}")
                    } else {
                        format!("contact-{part}-{row}@example.com")
                    }
                })
                .collect(),
            seconds,
        })
        .collect();

    context::add("import", import.as_str());
    context::add_hidden(HIDDEN_CONTEXT_KEY, HIDDEN_CONTEXT_VALUE);
    let batch = queue::batch(jobs).name("Import contacts").allow_failures().await;
    context::forget("import");
    context::forget_hidden(HIDDEN_CONTEXT_KEY);

    console.success(format!(
        "Dispatched batch {} with {parts} parts of {import}; part {failing_part} fails.",
        batch?
    ));

    Ok(())
}
