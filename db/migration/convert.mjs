// Turns the result of export.sql into D1 inserts and a Firebase import. See README.md.
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { DatabaseSync } from "node:sqlite";

const environment = process.argv[2];
if (!["development", "production"].includes(environment)) {
  throw new Error("Usage: node convert.mjs development|production");
}
const here = import.meta.dirname;
const exported = JSON.parse(readFileSync(join(here, "data/export.json"), "utf8"));
const source = exported[environment];

// Parents come first, so that references are checked as rows are added.
const columns = {
  users: ["id", "created_at", "user_id", "name", "expo_push_token"],
  couples: ["id", "created_at", "user1_id", "user2_id"],
  monthly_invoices: ["id", "created_at", "updated_at", "couple_id", "year", "month", "active", "is_paid"],
  payments: [
    "id",
    "created_at",
    "updated_at",
    "deleted_at",
    "monthly_invoice_id",
    "owner_id",
    "item",
    "amount",
    "memo",
  ],
  couple_subscriptions: [
    "id",
    "created_at",
    "couple_id",
    "user_id",
    "service_name",
    "monthly_amount",
    "billing_cycle",
    "next_billing_date",
    "is_active",
  ],
  recurring_payment_owners: ["couple_id", "rent_payer_member"],
};

const literal = (value, name) => {
  // Development timestamps have a UTC offset and production ones do not. The app expects none.
  if (name.endsWith("_at") && typeof value === "string") value = value.replace(/\+00:00$/, "");
  if (value === null) return "NULL";
  if (typeof value === "boolean") return value ? "1" : "0";
  if (Number.isSafeInteger(value)) return String(value);
  if (typeof value !== "string") throw new Error(`Unexpected value in ${name}: ${value}`);
  return `'${value.replaceAll("'", "''")}'`;
};

const inserts = Object.entries(columns).flatMap(([table, names]) =>
  source[table].map((row) => {
    const values = names.map((name) => {
      if (row[name] === undefined) throw new Error(`${table}.${name} is missing from the export`);
      return literal(row[name], `${table}.${name}`);
    });
    return `INSERT INTO ${table} (${names.join(", ")}) VALUES (${values.join(", ")});`;
  }),
);

// Load everything into the real schema first. Its constraints reject broken references, a second
// active invoice and values of the wrong type.
const database = new DatabaseSync(":memory:");
database.exec(readFileSync(join(here, "../../backend/migrations/0001_initial.sql"), "utf8"));
database.exec(inserts.join("\n"));

const strangers = database
  .prepare(
    `SELECT 'payment' AS kind, p.id FROM payments p
     JOIN monthly_invoices i ON i.id = p.monthly_invoice_id JOIN couples c ON c.id = i.couple_id
     WHERE p.owner_id NOT IN (c.user1_id, c.user2_id)
     UNION ALL
     SELECT 'subscription', s.id FROM couple_subscriptions s JOIN couples c ON c.id = s.couple_id
     WHERE s.user_id NOT IN (c.user1_id, c.user2_id)`,
  )
  .all();
if (strangers.length > 0) {
  throw new Error(`Owned by someone outside the household: ${JSON.stringify(strangers)}`);
}

// Compare with totals taken from the export without SQL.
const check = readFileSync(join(here, "check.sql"), "utf8");
const found = database.prepare(check).all();
const live = source.payments.filter((payment) => payment.deleted_at === null);
const sum = (rows, name) => rows.reduce((total, row) => total + row[name], 0);
const expected = [
  ["users", source.users.length, null],
  ["couples", source.couples.length, null],
  ["recurring_payment_owners", source.recurring_payment_owners.length, null],
  ["payments, deleted", source.payments.length - live.length, null],
  ["couple_subscriptions", source.couple_subscriptions.length, sum(source.couple_subscriptions, "monthly_amount")],
  ...source.monthly_invoices.map((invoice) => {
    const { user1_id } = source.couples.find((couple) => couple.id === invoice.couple_id);
    const payments = live.filter((payment) => payment.monthly_invoice_id === invoice.id);
    const own = payments.filter((payment) => payment.owner_id === user1_id);
    return [`invoice ${invoice.id}`, payments.length, 2 * sum(own, "amount") - sum(payments, "amount")];
  }),
];
const lines = (rows) => rows.map((row) => row.join(" | ")).sort();
const foundLines = lines(found.map((row) => [row.name, row.count, row.total]));
if (foundLines.join("\n") !== lines(expected).join("\n")) {
  throw new Error("The converted data does not match the export");
}

const accounts = source.users.map(({ user_id }) => {
  const account = exported.accounts.find(({ id }) => id === user_id);
  if (!account?.email || !account.password_hash?.startsWith("$2")) {
    throw new Error(`User ${user_id} has no email account with a bcrypt password`);
  }
  return {
    localId: user_id,
    email: account.email,
    emailVerified: account.verified,
    passwordHash: Buffer.from(account.password_hash).toString("base64"),
  };
});

const output = join(here, "data", environment);
mkdirSync(output, { recursive: true });
const write = (name, text) => writeFileSync(join(output, name), text, { mode: 0o600 });
write("d1.sql", `${inserts.join("\n")}\n`);
write("firebase-users.json", JSON.stringify({ users: accounts }, null, 2));
console.log(`Converted ${inserts.length} rows and ${accounts.length} accounts. Expected from check.sql:`);
console.table(found.map((row) => ({ ...row })));
