# honoka-api

The Rust API uses the existing Supabase project. The household endpoint confirms
the session with Supabase Auth and queries the Data API with the same user's token.
Supabase applies its row-level security policies, and the API only returns a household
associated with that user.

## Run locally

From `backend/`, export the Supabase project URL and the publishable or legacy
anon key used by the Expo app.

```sh
export SUPABASE_URL=https://your-project.supabase.co
export SUPABASE_PUBLISHABLE_KEY=your-publishable-key
cargo run --locked
```

The default listener is `127.0.0.1:3000`. Set `HONOKA_BIND_ADDR` to change it.
`HONOKA_ENV` defaults to `development`. Development and preview use
`dev_couples`, and production uses `couples`.

- `GET /health` checks that the API is listening.
- `GET /v1/me` returns the signed-in user's profile.
- `GET /v1/household` accepts `Authorization: Bearer <Supabase access token>`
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
  reads the recipient from Supabase. It returns 204 when Expo accepts the message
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

Apply [the invoice transaction migration](../db/sql/household_invoice_transactions.sql)
to the Supabase project before deploying these routes. It adds authenticated RPCs to
both the preview and production table sets. Deploy and check the API before
publishing an Expo build that uses the routes.

Reapply the migration on existing databases to move recurring payment ownership
into `honoka_recurring_payment_owners`. It preserves the existing household's
assignments in both environments. The rent payer is stored as member 1 or 2 of
the household, and the other member pays for fuel.

Set `EXPO_PUBLIC_HONOKA_API_URL` to the API origin reachable from the Expo app. Use
HTTPS for remote builds. Match the API's `HONOKA_ENV` to Expo's
`EXPO_PUBLIC_APP_ENV` so the app and API use the same tables. Expo still uses
Supabase Auth for sign-in and session refresh.

If sign-in succeeds but `GET /v1/me` returns `profile_not_found`, compare the
account UUID from Supabase Authentication with `users.user_id` in production or
`dev_users.user_id` in development and preview. Confirm that exactly one matching
profile is visible to that session. If an account was recreated, verify that both
UUIDs belong to the same person before repairing the profile, household membership
and payment or subscription ownership together.

For local Expo Web testing, start the API with `HONOKA_WEB_ORIGIN=http://localhost:8081`
and set `EXPO_PUBLIC_HONOKA_API_URL=http://127.0.0.1:3000` in `frontend/.env`.
Use the exact Expo Web origin, including the port shown by Expo. The API allows cross-origin requests to signed-in routes only from this origin.

Run the API tests with `cargo test --locked`. They use a local mock server and
require no Supabase credentials.

## Cloudflare Workers preview

The Worker serves the same routes as the local server. `wrangler.toml`
configures a separate `honoka-api-preview` Worker that uses the preview tables.

From `backend/`, install the WebAssembly target and the Rust Worker builder.

```sh
rustup target add wasm32-unknown-unknown
cargo install --locked --version 0.9.0 worker-build
```

Create `backend/.dev.vars` with the following values. For Expo Web, set
`HONOKA_WEB_ORIGIN` to the exact origin of the Web app. Omit that line for a
native-only preview.

```dotenv
SUPABASE_URL=https://your-project.supabase.co
SUPABASE_PUBLISHABLE_KEY=your-publishable-key
HONOKA_WEB_ORIGIN=http://localhost:8081
```

Run `npx wrangler dev` from `backend/`, then check `http://localhost:8787/health`.
For the hosted preview, update `HONOKA_WEB_ORIGIN` to the hosted Expo Web origin
if applicable, then deploy from `backend/`.

```sh
npx wrangler login
npx wrangler deploy --secrets-file .dev.vars
```

Check `/health` at the resulting HTTPS URL, set that URL as
`EXPO_PUBLIC_HONOKA_API_URL` in Expo preview, and verify household loading with a
signed-in preview account. Deploy the Worker before publishing an Expo preview
build that calls the profile and partner endpoints.

### Deploy preview from GitHub Actions

The **Deploy Rust API preview** workflow runs after backend changes land on
`main`. You can also run it manually from the repository's Actions tab on
`main`. It runs the Rust tests, deploys `honoka-api-preview`, and checks `/health`.

- Set the GitHub Actions variable `CLOUDFLARE_ACCOUNT_ID` to the account that owns
  the preview Worker.
- Set the GitHub Actions secret `CLOUDFLARE_API_TOKEN` to a Cloudflare token with
  Workers deployment permission scoped to that account.
- Configure the preview Worker's Supabase settings and Web origin in Cloudflare.
  The workflow uses `--keep-vars` to preserve the settings on the deployed Worker.

Push notifications use Expo Push Service. If the Expo project enforces enhanced
push security, set `EXPO_PUSH_ACCESS_TOKEN` on the API server or as a Wrangler
secret. Configure `EXPO_PUBLIC_HONOKA_API_URL` for the matching API environment
before releasing an app build that uses these notification routes.

## Deploy production from GitHub Actions

**Deploy Rust API production** is dispatched manually from `main`. It runs the
Rust tests, deploys `honoka-api` with `HONOKA_ENV=production`, and checks
`https://honoka-api.katayama8000.workers.dev/health` for an `ok` response.
Production deploys are serialized and preserve the Worker's existing bindings.

1. In GitHub repository settings, use the `production` environment with
   deployments restricted to the `main` branch.
2. In Cloudflare, create an account API token with **Editor** access scoped to
   the existing `honoka-api` Worker. Save it as the
   `CLOUDFLARE_PRODUCTION_API_TOKEN` secret in the GitHub `production` environment.
   The workflow uses the repository's `CLOUDFLARE_ACCOUNT_ID` Actions variable.
3. After applying any required Supabase migrations and verifying preview,
   open **Actions → Deploy Rust API production → Run workflow** and select
   `main`.

The workflow depends on the Supabase bindings already configured on the production
Worker. Deploy the API before publishing an Expo app build that needs new routes.
