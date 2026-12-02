# Honoka on Expo Exact

This preview port covers Supabase password sign-in, payments, invoice history
and month close, subscriptions and their totals, and price comparison. It calls Honoka's Rust
API for household data. The client keeps the current sign-in session in memory.

## Run locally

Use Bun 1.4.2 and the Expo Exact checkout pinned at
`ac8f88b3219aaba32875c74de433a56a123cba4e`. Set `EXACT` to the checkout's
absolute path and run its `bun scripts/exact.mjs setup --platform web` once.

From this directory, run the browser test against a disposable local HTTP
fixture. It uses fake credentials and in-memory data.

```sh
bun test-fixture.ts
```

For a real preview session, create `.env.local` with the Supabase publishable
key as `HONOKA_SUPABASE_KEY`. Set `HONOKA_API_URL` to the Rust API origin
reachable from the selected host. For browser development, run the backend
with `HONOKA_WEB_ORIGIN` set to the Exact web origin. The hosted API URL defaults
to the preview Worker, and the Supabase URL defaults to the Honoka project.

```sh
bun exact.mjs web
```

Native push enrollment, background reminders, speech input, secure persistent
sessions, and native distribution still need porting or device verification.

## Android preview on EAS

The `exact-preview` profile builds an internal APK against Honoka's preview API
and Supabase publishable key. It uses its own package ID so it can be installed
alongside the Expo version. From this directory, with the Honoka EAS account
already linked and signed in:

```sh
bun install --frozen-lockfile
bunx eas build --platform android --profile exact-preview --non-interactive
```

The APK's user-facing version is set in this directory's `package.json`.
