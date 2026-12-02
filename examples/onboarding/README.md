# Onboarding example

A Laravel for Rust application with one real durable workflow, `customers.onboard`, for running Spinto against. It onboards a customer: validates them, creates their account, waits up to seven days for an operator to approve them, provisions their workspace (failing on purpose as often as you ask), builds a welcome pack, sleeps through a cooling-off period, and sends a welcome email. Every step's external work is counted in a `side_effects` table, so you can see when a step ran more than once.

## Setting up

You need Rust, Node, and Postgres. From the repository root:

```shell
npm ci && npm run build                 # Spinto's frontend
cd examples/onboarding
cp .env.example .env                    # then set DATABASE_URL and APP_URL
cargo run -- key:generate               # sets APP_KEY, which sessions need
cargo run -- migrate
cargo run -- db:seed                    # prints the operator's password
```

The seeder creates the operator `ops@spinto.test`. Set `SPINTO_DEMO_PASSWORD` before seeding to choose the password; leave it empty and the seeder makes one up and prints it. Running the seeder again resets it.

Start the web server and a queue worker in two terminals:

```shell
cargo run -- serve
cargo run -- queue:work
```

## Logging in

Open `/spinto`. Spinto sends you to `/login`, and back to Spinto after you log in as `ops@spinto.test`. Only operators may open Spinto: users with a verified `@spinto.test` address. A signed-in user who isn't one gets a `403`. The rule is `SpintoAccess` in `src/http/spinto_access.rs`.

`SPINTO_DEMO_OPEN=true` opens Spinto to everyone, without logging in, for taking screenshots. It works only while `APP_ENV` is `local`, logs a warning when it does, and does nothing in any other environment. It stays because screenshot runs need a dashboard without a login step; it is the example's switch, not Spinto's, and Spinto itself has no way to turn its gate off.

## Approving customers

`/approvals` is the example's own page, not Spinto's. It lists the customers whose runs wait for approval. Approve or reject each one; the form posts with a CSRF token, only operators may submit it, and the decision resumes the customer's run with the operator's email as `by`. Spinto itself has no buttons that change anything.

## Starting runs

```shell
cargo run -- demo:start                           # waits for approval, then provisioning fails twice
cargo run -- demo:start --failures 0 --pack-seconds 1 --cooling-off 1
cargo run -- demo:start --fail-hard               # provisioning fails for good once approved
cargo run -- demo:start --purge                   # its data is wiped when it ends
cargo run -- demo:approve 3                       # approve customer 3
cargo run -- demo:approve 3 --reject
cargo run -- demo:reinstate 3                     # then: cargo run -- workflow:retry <run-id>
cargo run -- demo:effects <run-id>                # every execution of every step's side effect
```

`demo:scenario` starts one run in each state Spinto shows and waits for each to get there, with a worker running: completed, waiting for approval, sleeping (for six hours), waiting to retry (for an hour), failed for good, rejected, cancelled, and purged.

```shell
cargo run -- demo:scenario
```

## Fake secrets

Runs carry fake secrets so Spinto's redaction can be checked against real rows: a `billing_token` like `tok_live_demo_1_secret` in the input, and an `api_key` like `sk_test_demo_000001_do_not_show` in the `create account` step's output. Neither is a real credential. `tests/security_redaction.rs` goes further, with nested keys, a JWT, `Bearer` headers, a URL with a password, and hidden context.

## Verifying recovery

`scripts/verify/worker-interruption.sh` and `scripts/verify/recovery-suite.sh`, at the repository root, kill and stop this application's workers around real runs and record the rows at every stage. See [`docs/verification/recovery.md`](../../docs/verification/recovery.md).

## Tests

```shell
cargo test
```

Each test gets its own isolated database, the sync queue, and the in-memory workflow store, except the redaction tests, which use the database store that Spinto reads.
