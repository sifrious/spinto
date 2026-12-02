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
