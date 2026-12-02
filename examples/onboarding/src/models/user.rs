use laravel::auth::{Authenticatable, RememberToken};
use laravel::hash::PasswordHash;
use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;

#[model]
#[derive(Authenticatable)]
pub struct User {
    pub id: i64,
    pub name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// The domain whose users run the demo's operations: approving customers and opening Spinto.
pub const OPERATOR_DOMAIN: &str = "@spinto.test";

impl User {
    /// Whether the user operates the demo: a verified address at the operators' domain.
    pub fn is_operator(&self) -> bool {
        self.email_verified_at.is_some() && self.email.ends_with(OPERATOR_DOMAIN)
    }
}

#[factory(User)]
pub struct UserFactory;

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            name: fake.name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn operator(self) -> Self {
        self.state(|user, fake| user.email(format!("{}{OPERATOR_DOMAIN}", fake.unique().user_name())))
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}
