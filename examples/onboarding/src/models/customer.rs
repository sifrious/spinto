use laravel::auth::policy;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
pub struct Customer {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub plan: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

use crate::models::User;

/// Who may decide whether a customer is onboarded: the demo's operators.
pub struct CustomerPolicy;

#[policy]
impl CustomerPolicy {
    pub fn review(user: &User) -> bool {
        user.is_operator()
    }

    pub fn decide(user: &User, _customer: &Customer) -> bool {
        user.is_operator()
    }
}

#[factory(Customer)]
pub struct CustomerFactory;

impl CustomerFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<Customer> {
        create!(Customer {
            name: fake.name(),
            email: fake.unique().email(),
            plan: "team",
        })
    }
}
