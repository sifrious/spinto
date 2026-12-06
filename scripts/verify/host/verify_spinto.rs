//! What `scripts/verify/fresh-host.sh` adds to a new application: who may open Spinto, a workflow with
//! a retried step and a sleep, a batch with a job that fails, and a command that starts both.

use laravel::console::{Console, command};
use laravel::http::Request;
use laravel::queue::{self, Queueable, job};
use laravel::time::ToSpan;
use laravel::workflow::{Run, workflow};

/// Everyone. The host is thrown away, listens on 127.0.0.1 and holds nothing but these records.
pub struct SpintoAccess;

impl spinto::Authorize for SpintoAccess {
    async fn authorize(&self, _request: &Request) -> laravel::Result<bool> {
        Ok(true)
    }
}

#[derive(Queueable)]
pub struct Ship {
    pub order: i64,
}

#[workflow(name = "orders.ship")]
impl Ship {
    async fn handle(self, run: &Run) -> laravel::Result<i64> {
        run.step("reserve stock", async { Ok(self.order) }).await?;
        run.step("print label", self.print()).tries(2).backoff([1.seconds()]).await?;
        run.sleep(1.seconds()).named("wait for the courier").await?;
        run.step("hand over", async { Ok(self.order) }).await
    }
}

impl Ship {
    /// The printer jams once.
    async fn print(&self) -> laravel::Result<()> {
        static JAMMED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
        if JAMMED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Ok(());
        }
        Err(laravel::Error::msg("the printer jammed"))
    }
}

#[derive(Queueable)]
pub struct Notify {
    pub customer: i64,
}

#[job(name = "orders.notify")]
impl Notify {
    async fn handle(self) -> laravel::Result<()> {
        if self.customer == 2 {
            return Err(laravel::Error::msg("customer 2 has no address"));
        }
        Ok(())
    }
}

/// Start the workflow and the batch, and print their IDs.
#[command("verify:start")]
pub async fn start(console: &mut Console) -> laravel::Result<()> {
    let run = Ship { order: 1 }.start().await?;
    let batch = queue::batch((1..=3).map(|customer| Notify { customer }).collect::<Vec<_>>())
        .name("Notify customers")
        .allow_failures()
        .await?;
    console.line(format!("run={run} batch={batch}"));

    Ok(())
}
