// Run the Exact browser test against an isolated, in-memory HTTP fixture.
type Payment = {
	id: number;
	item: string;
	amount: number;
	memo: string | null;
	owner_id: string;
};
type Subscription = {
	id: number;
	service_name: string;
	monthly_amount: number;
	billing_cycle: string;
	next_billing_date: string;
	user_id: string;
};
let payments: Payment[] = [
	{ id: 1, item: "コーヒー", amount: 300, memo: null, owner_id: "demo" },
];
let subscriptions: Subscription[] = [];
let nextPayment = 2;
let nextSubscription = 1;
let activeId = 11;
const initial = { id: 11, year: 2026, month: 12, active: true, balance: 300 };
const cors = {
	"Access-Control-Allow-Origin": "*",
	"Access-Control-Allow-Headers": "content-type, authorization, apikey",
	"Access-Control-Allow-Methods": "GET, POST, PATCH, DELETE, OPTIONS",
};
const json = (value: unknown, status = 200) =>
	Response.json(value, { status, headers: cors });
const noContent = () => new Response(null, { status: 204, headers: cors });
const current = () =>
	activeId === 11
		? initial
		: { id: 12, year: 2027, month: 1, active: true, balance: 0 };

const server = Bun.serve({
	hostname: "127.0.0.1",
	port: 0,
	async fetch(request) {
		const url = new URL(request.url);
		const { pathname } = url;
		const method = request.method;
		if (method === "OPTIONS") return noContent();
		if (pathname === "/auth/v1/token" && method === "POST") {
			const body = (await request.json()) as {
				email: string;
				password: string;
			};
			return body.email === "demo@example.test" &&
				body.password === "exact-demo"
				? json({
						access_token: "test-bearer",
						refresh_token: "test-refresh",
						expires_in: 3600,
					})
				: json({}, 400);
		}
		if (request.headers.get("Authorization") !== "Bearer test-bearer")
			return json({}, 401);
		if (pathname === "/v1/me") return json({ user_id: "demo", name: "デモ" });
		if (pathname === "/v1/household") return json({ couple_id: 7 });
		const path = pathname.slice("/v1/household/7".length);
		if (path === "/invoices")
			return json(
				activeId === 11
					? [current()]
					: [{ ...initial, active: false }, current()],
			);
		if (path === "/invoices/active") return json(current());
		if (path === "/invoices/11/payments") return json(payments);
		if (path === "/invoices/12/payments") return json([]);
		if (path === "/invoices/11/close" && method === "POST") {
			activeId = 12;
			return json(current());
		}
		if (path === "/notifications") return noContent();
		if (path === "/payments" && method === "POST") {
			const input = (await request.json()) as Omit<Payment, "id" | "owner_id">;
			payments.push({ ...input, id: nextPayment++, owner_id: "demo" });
			return json({}, 201);
		}
		const payment = /^\/payments\/(\d+)$/.exec(path);
		if (payment) {
			const id = Number(payment[1]);
			if (method === "PATCH") {
				const input = (await request.json()) as Omit<
					Payment,
					"id" | "owner_id"
				>;
				payments = payments.map((row) =>
					row.id === id ? { ...row, ...input } : row,
				);
				return noContent();
			}
			if (method === "DELETE") {
				payments = payments.filter((row) => row.id !== id);
				return noContent();
			}
		}
		if (path === "/subscriptions" && method === "GET") {
			return json({
				subscriptions,
				myAmount: subscriptions.reduce(
					(sum, row) =>
						sum +
						(row.billing_cycle === "yearly"
							? Math.round(row.monthly_amount / 12)
							: row.monthly_amount),
					0,
				),
				partnerAmount: 0,
			});
		}
		if (path === "/subscriptions" && method === "POST") {
			const input = (await request.json()) as Omit<
				Subscription,
				"id" | "user_id"
			>;
			subscriptions.push({ ...input, id: nextSubscription++, user_id: "demo" });
			return json({}, 201);
		}
		const subscription = /^\/subscriptions\/(\d+)$/.exec(path);
		if (subscription) {
			const id = Number(subscription[1]);
			if (method === "PATCH") {
				const input = (await request.json()) as Omit<
					Subscription,
					"id" | "user_id"
				>;
				subscriptions = subscriptions.map((row) =>
					row.id === id ? { ...row, ...input } : row,
				);
				return noContent();
			}
			if (method === "DELETE") {
				subscriptions = subscriptions.filter((row) => row.id !== id);
				return noContent();
			}
		}

		return json({}, 404);
	},
});

const origin = server.url.origin;
try {
	const child = Bun.spawn([process.execPath, "exact.mjs", "test", "web"], {
		env: {
			...process.env,
			HONOKA_API_URL: origin,
			HONOKA_SUPABASE_URL: origin,
			HONOKA_SUPABASE_KEY: "fixture-key",
		},
		stdin: "inherit",
		stdout: "inherit",
		stderr: "inherit",
	});
	process.exitCode = await child.exited;
} finally {
	server.stop(true);
}
