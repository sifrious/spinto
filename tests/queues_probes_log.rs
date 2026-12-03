//! What a queue driver's own error puts in the application's log (STATE C27). It has a file to itself,
//! because it listens to the whole process.

use std::sync::{Arc, Mutex};

use laravel::Application;
use laravel::config::queue::ConnectionConfig;
use laravel::foundation::ServiceProvider;
use laravel::queue::{Driver, QueueSizes, Reservation, ReservedJob};
use spinto::queues::Queues;
use tracing_subscriber::layer::{Context, SubscriberExt};

const SECRET: &str = concat!("canary", "-pass-", "0123456789");

struct Broken;

impl ServiceProvider for Broken {
    fn register(&self, app: &mut laravel::container::Registrar) {
        app.queue()
            .extend("broken", |_, _| async { Ok(BrokenDriver) });
    }
}

struct BrokenDriver;

impl Driver for BrokenDriver {
    type Job = NoJob;

    async fn push(&self, _: &str, _: String, _: std::time::Duration) -> laravel::Result<()> {
        Ok(())
    }

    async fn reserve(&self, _: &[String]) -> laravel::Result<Option<NoJob>> {
        Ok(None)
    }

    async fn clear(&self, _: &str) -> laravel::Result<u64> {
        Ok(0)
    }

    async fn sizes(&self, _: &str) -> laravel::Result<Option<QueueSizes>> {
        Err(laravel::Error::msg(format!(
            "no route to redis://worker:{SECRET}@queue.internal:6379"
        )))
    }
}

struct NoJob;

impl ReservedJob for NoJob {
    fn queue(&self) -> &str {
        "default"
    }

    fn payload(&self) -> &str {
        "{}"
    }

    fn attempts(&self) -> u32 {
        1
    }

    async fn renew(&self) -> laravel::Result<Reservation> {
        Ok(Reservation::Held)
    }

    async fn delete(&self) -> laravel::Result<Reservation> {
        Ok(Reservation::Held)
    }

    async fn release(&self, _: std::time::Duration) -> laravel::Result<Reservation> {
        Ok(Reservation::Held)
    }
}

/// Keeps the text of each event Spinto writes.
#[derive(Clone, Default)]
struct Log(Arc<Mutex<Vec<String>>>);

struct Text(String);

impl tracing::field::Visit for Text {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0.push_str(&format!(" {}={value:?}", field.name()));
    }
}

impl<S: tracing::Subscriber> tracing_subscriber::Layer<S> for Log {
    fn on_event(&self, event: &tracing::Event<'_>, _: Context<'_, S>) {
        if event.metadata().target().starts_with("spinto") {
            let mut text = Text(event.metadata().level().to_string());
            event.record(&mut text);
            self.0.lock().unwrap().push(text.0);
        }
    }
}

#[laravel::test]
async fn the_log_has_a_drivers_error_once_without_its_password() {
    let log = Log::default();
    tracing::subscriber::set_global_default(tracing_subscriber::registry().with(log.clone()))
        .expect("nothing else listens in this process");
    let app = Application::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_envs([("QUEUE_CONNECTION", "sync")])
        .with_config(|config, _| {
            config.queue.connections.clear();
            config.queue.default = "jobs".into();
            config
                .queue
                .add_connection("jobs", ConnectionConfig::custom("broken"));
        })
        .with_providers(|providers| {
            providers.add(Broken);
            providers.add(spinto::Spinto::new());
        })
        .create();

    app.scope(async || {
        for _ in 0..5 {
            Queues::new().depths().await;
        }
    })
    .await;

    let lines = log.0.lock().unwrap().clone();
    let lines: Vec<&String> = lines
        .iter()
        .filter(|line| line.contains("couldn't count the jobs"))
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
    assert!(lines[0].starts_with("WARN"), "{}", lines[0]);
    assert!(lines[0].contains("queue.internal"), "{}", lines[0]);
    assert!(!lines[0].contains(SECRET), "{}", lines[0]);
}
