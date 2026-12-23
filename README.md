# Honoka App

Honoka is a household finance app for shared payments, monthly invoice
settlement, and subscriptions. It was originally named HouseHold Account Book
and was built for Honoka and our cats, Moufu and Ikura.

[Open the production web app](https://household-account-book.expo.app/).

## Architecture

- [`frontend/`](frontend/) is the Expo React Native app for Android, iOS, and
  web. It uses Supabase Auth to sign in and passes the session token to the API.
- [`backend/`](backend/) is the Rust API, built with Axum and deployed to
  Cloudflare Workers. It handles household data, uses the caller's Supabase
  session for database access, and sends notifications through Expo Push Service.
- [`db/sql/`](db/sql/) contains SQL for the Supabase database, including the
  transaction that closes an invoice and creates its successor.

## Local development

Set up and start the API using the [backend README](backend/README.md#run-locally).
The API listens on `http://127.0.0.1:3000` by default.

From the repository root:

```sh
cd frontend
cp .env.dist .env
pnpm install --frozen-lockfile
```

In `frontend/.env`, fill in `EXPO_PUBLIC_SUPABASE_KEY` with the project's
publishable or legacy anon key. Set `EXPO_PUBLIC_HONOKA_API_URL` to the API URL
reachable from the app. Start Expo with `pnpm dev`. For a physical device,
use the development machine’s network address and set `HONOKA_BIND_ADDR` on
the API to listen on that interface. For web, run `pnpm web` and set
`HONOKA_WEB_ORIGIN` on the API to the origin Expo serves.

Development and preview use the development tables. Production uses the
production tables. Keep Expo's `EXPO_PUBLIC_APP_ENV` and the API's `HONOKA_ENV`
set to the corresponding environment.

## Checks and releases

From `frontend/`, run `pnpm type-check` and `pnpm run doctor`. Use
`pnpm format` for Oxfmt and `pnpm lint` for Oxlint. Their read-only checks
are `pnpm format:check` and `pnpm lint:check`. Run `cargo test --locked`
from `backend/` for the API.

- [Deploy Rust API preview](.github/workflows/deploy-backend-preview.yml) runs
  on relevant pushes to `main` and supports manual runs.
- [Deploy Rust API production](.github/workflows/deploy-backend-production.yml)
  runs manually from `main`. See the [backend deploy instructions](backend/README.md)
  for setup and migration order.
- [Deploy Web Production](.github/workflows/deploy-web-production.yml) runs
  manually from GitHub Actions on `main`. It exports the Expo web app and
  publishes it to [Expo Hosting](https://household-account-book.expo.app/).
- [EAS Build](.github/workflows/eas-build.yml) builds the Expo app. Select the
  `preview` or `production` profile and your platform. For an Android preview
  from the CLI, run `eas build --profile preview --platform android` from
  `frontend/`.

## Supabase keepalive

[Supabase keepalive](.github/workflows/supabase-keepalive.yml) checks the
calendar daily at 02:17 UTC (11:17 JST). Every six days from 2026-12-23 it
sends a read-only HEAD request to the Supabase Data API using the existing
production `EXPO_PUBLIC_SUPABASE_KEY`. No row data is returned. To check
connectivity immediately, run the workflow manually on `main`.

[Supabase](https://supabase.com/docs/guides/platform/free-project-pausing)
assesses database activity over seven days. A single request every six days
may be insufficient. [GitHub](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows#schedule)
also disables scheduled workflows after 60 days without repository activity
in public repositories.
