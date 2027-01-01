# Moving the data out of Supabase

One-time tooling for #439 and #440. Delete it in #441. It needs Node 24.

Everything in `data/` is personal data, and the export has password hashes. Git ignores the
folder. Delete it when the move is finished.

1. Stop using the app. Anything added after the export is lost.
2. Run [`export.sql`](export.sql) in the Supabase SQL editor and save the value it returns as
   `db/migration/data/export.json`. It covers both environments and changes nothing.
3. Convert it. This stops if the data breaks a rule of the new schema or the totals differ.

   ```sh
   node db/migration/convert.mjs development
   ```

4. From `backend/`, load the empty database, then compare the result of the check with the table
   that step 3 printed.

   ```sh
   npx wrangler@4.170.0 d1 migrations apply DB --remote
   npx wrangler@4.170.0 d1 execute DB --remote --file ../db/migration/data/development/d1.sql
   npx wrangler@4.170.0 d1 execute DB --remote --command "$(cat ../db/migration/check.sql)"
   ```

5. Import the accounts into Firebase with the same IDs and passwords.

   ```sh
   npx firebase-tools auth:import db/migration/data/development/firebase-users.json \
     --hash-algo=BCRYPT --project household-account-book-dev
   ```

   If a password does not work afterwards, set a new one with a password reset email. The ID stays.

For production, use `production`, add `--env production` to the Wrangler commands, and use the
Firebase project `household-account-book-6d235`.
