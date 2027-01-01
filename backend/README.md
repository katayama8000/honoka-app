# honoka-api

Household data is in Cloudflare D1, with one database for each environment. The API
confirms each session with Firebase Auth, and checks that the user belongs to the household before reading or changing anything in it.

The schema is in [`migrations/`](migrations/). On Workers the queries run on D1. The
local server and the tests run the same SQL on SQLite.

## Run locally

From `backend/`, export the web API key of the Firebase project that the Expo app
signs in to. The key must allow the Identity Toolkit API and have no application
restriction, because the API calls it from a server.

```sh
export FIREBASE_API_KEY=your-web-api-key
cargo run --locked
```

The default listener is `127.0.0.1:3000`. Set `HONOKA_BIND_ADDR` to change it.
The local server creates `honoka.sqlite3` in the current directory the first time. Set
`HONOKA_DATABASE_PATH` to keep it elsewhere. It starts empty, so add your user,
household and first invoice with `sqlite3`.

- `GET /health` checks that the API is listening.
- `GET /v1/me` returns the signed-in user's profile.
- `GET /v1/household` accepts `Authorization: Bearer <Firebase ID token>`
  and returns `{"couple_id": 123}`. It returns 401 for a missing or rejected session
  and 404 when the signed-in user has no matching household.
- `GET /v1/household/{couple_id}/partner` returns the other member's profile
  after verifying that the signed-in user belongs to the requested household.
  Both profile endpoints use the same bearer authentication as the household
  endpoint and return 404 if the requested profile is unavailable.
- `PUT /v1/me/push-token` accepts `{"expo_push_token":"ExpoPushToken[...]"}`
  and registers the token for the signed-in user.
- `POST /v1/household/{couple_id}/notifications` sends a payment or subscription
  notification to the caller's verified partner. The API builds the message and
  reads the recipient from the database. It returns 204 when Expo accepts the message
  or the partner has no usable push token.

- `GET /v1/household/{couple_id}/invoices` lists invoices with a balance from the
  caller's perspective. Append `/active` to read the active invoice.
- `GET /v1/household/{couple_id}/invoices/{invoice_id}/payments` lists live payments.
  The same invoice's `/balance` endpoint returns its signed balance.
- `POST /v1/household/{couple_id}/payments` adds a payment to the active invoice.
  Only the owner can patch or soft-delete a payment by ID.
- `POST /v1/household/{couple_id}/invoices/{invoice_id}/close` closes the specified
  active invoice and creates its successor in a single transaction. Retrying that
  invoice ID does not insert the successor or its recurring payments again.
- `GET /v1/household/{couple_id}/subscriptions` lists active subscriptions with
  monthly totals for the caller and partner. Household members can add a
  subscription, and only the owner can patch or soft-delete it.

`recurring_payment_owners` names the household member, 1 or 2, who pays the rent added
at month close. The other member pays for fuel. A household without a row gets no
recurring payments.

Set `EXPO_PUBLIC_HONOKA_API_URL` to the API origin reachable from the Expo app. Use
HTTPS for remote builds. Set `EXPO_PUBLIC_FIREBASE_API_KEY` to the same Firebase project
as the API. Development and preview use `household-account-book-dev`, and production uses
`household-account-book-6d235`.

A Firebase user ID must be the UUID in `users.user_id`. Import users with that ID, because
the API rejects accounts with an ID that Firebase generated.

If sign-in succeeds but `GET /v1/me` returns `profile_not_found`, compare the
user ID in Firebase Authentication with `users.user_id` in the database of that
environment. If they differ, import the Firebase user again with the ID
from the database.

For local Expo Web testing, start the API with `HONOKA_WEB_ORIGIN=http://localhost:8081`
and set `EXPO_PUBLIC_HONOKA_API_URL=http://127.0.0.1:3000` in `frontend/.env`.
Use the exact Expo Web origin, including the port shown by Expo. The API allows cross-origin requests to signed-in routes only from this origin.

Run the API tests with `cargo test --locked`. They use a local mock server and
require no Firebase credentials.

## Cloudflare Workers preview

The Worker serves the same routes as the local server. `wrangler.toml`
configures a separate `honoka-api-preview` Worker with its own database.

From `backend/`, install the WebAssembly target and the Rust Worker builder.

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked --version 0.9.0 worker-build
```

Create `backend/.dev.vars` with the following values. For Expo Web, set
`HONOKA_WEB_ORIGIN` to the exact origin of the Web app. Omit that line for a
native-only preview.

```dotenv
FIREBASE_API_KEY=your-web-api-key
HONOKA_WEB_ORIGIN=http://localhost:8081
```

Run `npx wrangler d1 migrations apply DB --local` and then `npx wrangler dev` from `backend/`, then check `http://localhost:8787/health`.
For the hosted preview, update `HONOKA_WEB_ORIGIN` to the hosted Expo Web origin
if applicable, then deploy from `backend/`.

```sh
npx wrangler login
npx wrangler d1 migrations apply DB --remote
npx wrangler deploy --secrets-file .dev.vars
```

Check `/health` at the resulting HTTPS URL, set that URL as
`EXPO_PUBLIC_HONOKA_API_URL` in Expo preview, and verify household loading with a
signed-in preview account. Deploy the Worker before publishing an Expo preview
build that calls the profile and partner endpoints.

### Deploy preview from GitHub Actions

The **Deploy Rust API preview** workflow runs after backend changes land on
`main`. You can also run it manually from the repository's Actions tab on
`main`. It runs the Rust tests, applies the database migrations, deploys
`honoka-api-preview`, and checks `/health`.

- Set the GitHub Actions variable `CLOUDFLARE_ACCOUNT_ID` to the account that owns
  the preview Worker.
- Set the GitHub Actions secret `CLOUDFLARE_API_TOKEN` to a Cloudflare token with
  Workers deployment and D1 edit permissions scoped to that account.
- Configure the preview Worker's `FIREBASE_API_KEY` secret and Web origin in Cloudflare.
  The workflow uses `--keep-vars` to preserve the settings on the deployed Worker.

Push notifications use Expo Push Service. If the Expo project enforces enhanced
push security, set `EXPO_PUSH_ACCESS_TOKEN` on the API server or as a Wrangler
secret. Configure `EXPO_PUBLIC_HONOKA_API_URL` for the matching API environment
before releasing an app build that uses these notification routes.

## Deploy production from GitHub Actions

Production has no database yet. Deploying it fails at the migrations, and leaves the
running Worker as it is, until `wrangler.toml` has an `[[env.production.d1_databases]]`.

**Deploy Rust API production** is dispatched manually from `main`. It runs the
Rust tests, applies the migrations of the production database, deploys `honoka-api`, and checks
`https://honoka-api.katayama8000.workers.dev/health` for an `ok` response.
Production deploys are serialized and preserve the Worker's existing bindings.

1. In GitHub repository settings, use the `production` environment with
   deployments restricted to the `main` branch.
2. In Cloudflare, create an account API token with **Editor** access scoped to
   the existing `honoka-api` Worker and D1 edit permission. Save it as the
   `CLOUDFLARE_PRODUCTION_API_TOKEN` secret in the GitHub `production` environment.
   The workflow uses the repository's `CLOUDFLARE_ACCOUNT_ID` Actions variable.
3. After verifying preview,
   open **Actions → Deploy Rust API production → Run workflow** and select
   `main`.

The workflow depends on the `FIREBASE_API_KEY` secret already configured on the production
Worker. Deploy the API before publishing an Expo app build that needs new routes.
