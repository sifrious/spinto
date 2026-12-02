use laravel::db::{self, values};
use laravel::queue::Queueable;
use laravel::task;
use laravel::time::ToSpan;
use laravel::workflow::{self, Run, Token, workflow};
use serde::{Deserialize, Serialize};

use crate::models::Customer;

/// Onboards a customer: validates them, creates their account, waits for a person to approve them,
/// provisions their workspace (failing on purpose a set number of times), and welcomes them.
#[derive(Queueable)]
pub struct OnboardCustomer {
    pub customer_id: i64,
    /// How many provisioning attempts fail before one succeeds.
    pub provisioning_failures: u32,
    /// How long the welcome pack takes to build, long enough to stop a worker in the middle of it.
    pub welcome_pack_seconds: u64,
    /// A fake billing token, so the dashboard's redaction can be checked against a real run's input.
    pub billing_token: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Approval {
    Approved { by: String },
    Rejected { by: String, reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Onboarded { account_id: String },
    Rejected { reason: String },
    Expired,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub account_id: String,
    pub api_key: String,
}

pub fn approval(customer_id: i64) -> Token<Approval> {
    Token::new(format!("customers.{customer_id}.approval"))
}

#[workflow(name = "customers.onboard")]
impl OnboardCustomer {
    async fn handle(self, run: &Run) -> laravel::Result<Outcome> {
        run.step("validate customer", self.validate()).await?;

        let account = run.step("create account", self.create_account()).await?;

        task::try_join!(
            run.step("create billing profile", self.effect("create billing profile")),
            run.step("reserve subdomain", self.effect("reserve subdomain")),
        )?;

        run.set_attribute("phase", "awaiting-approval");

        let decision = run.wait_for(approval(self.customer_id)).timeout(7.days()).await?;

        match decision {
            None => return Ok(Outcome::Expired),
            Some(Approval::Rejected { reason, .. }) => {
                run.step("notify rejection", self.effect("notify rejection")).await?;

                return Ok(Outcome::Rejected { reason });
            }
            Some(Approval::Approved { .. }) => {}
        }

        run.set_attribute("phase", "provisioning");

        run.step("provision workspace", self.provision())
            .tries(self.provisioning_failures + 1)
            .backoff([5.seconds(), 10.seconds()])
            .await?;

        run.step("build welcome pack", self.build_welcome_pack()).await?;

        run.sleep(10.seconds()).named("cooling-off period").await?;

        run.step("send welcome email", self.effect("send welcome email"))
            .await?;

        run.set_attribute("phase", "onboarded");

        Ok(Outcome::Onboarded {
            account_id: account.account_id,
        })
    }
}

impl OnboardCustomer {
    async fn validate(&self) -> laravel::Result<String> {
        let customer = Customer::find_or_fail(self.customer_id).await?;

        record_effect("validate customer").await?;

        Ok(customer.email)
    }

    async fn create_account(&self) -> laravel::Result<Account> {
        record_effect("create account").await?;

        Ok(Account {
            account_id: format!("acct_{:06}", self.customer_id),
            api_key: format!("sk_test_demo_{:06}_do_not_show", self.customer_id),
        })
    }

    async fn effect(&self, step: &str) -> laravel::Result<()> {
        record_effect(step).await
    }

    async fn provision(&self) -> laravel::Result<String> {
        let attempt = workflow::current_step().attempt();

        record_effect("provision workspace").await?;

        if attempt <= self.provisioning_failures {
            return Err(laravel::Error::msg(format!(
                "the provisioning API answered 503 (controlled failure {attempt} of {})",
                self.provisioning_failures
            )));
        }

        Ok(format!("ws-{:06}", self.customer_id))
    }

    async fn build_welcome_pack(&self) -> laravel::Result<u64> {
        record_effect("build welcome pack").await?;

        tokio::time::sleep(std::time::Duration::from_secs(self.welcome_pack_seconds)).await;

        Ok(self.welcome_pack_seconds)
    }
}

/// Count one execution of a step's external work, with the run and attempt that did it.
async fn record_effect(step: &str) -> laravel::Result<()> {
    let current = workflow::current_step();
    let run_id = current.key().split(':').next().unwrap_or_default().to_owned();

    db::table("side_effects")
        .insert(values! {
            run_id: run_id,
            step: step,
            attempt: i64::from(current.attempt()),
            created_at: laravel::now(),
        })
        .await?;

    Ok(())
}
