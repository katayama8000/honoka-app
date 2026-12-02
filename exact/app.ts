import type { Answer, Result, Sources } from "./app.contract.d.ts";

const apiURL =
	import.meta.env.HONOKA_API_URL ??
	"https://honoka-api-preview.tattu-0310.workers.dev";
const api = new URL(apiURL).origin;
const supabaseURL =
	import.meta.env.HONOKA_SUPABASE_URL ??
	"https://jqovxmsueffhddmyqcew.supabase.co";
const supabase = new URL(supabaseURL).origin;
const allowEarlyClose = new URL(api).hostname === "127.0.0.1";
const publicKey = import.meta.env.HONOKA_SUPABASE_KEY ?? "";
export const grants = `net.fetch ${apiURL}\nnet.fetch ${supabaseURL}`;

type Credentials = {
	access_token: string;
	refresh_token: string;
	expires_in: number;
};
type Profile = { user_id: string; name: string };
type Invoice = {
	id: number;
	year: number;
	month: number;
	active: boolean;
	balance: number;
};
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
	billing_cycle: "monthly" | "yearly";
	next_billing_date: string;
	user_id: string;
};
type SubscriptionList = {
	subscriptions: Subscription[];
	myAmount: number;
	partnerAmount: number;
};

let session: (Credentials & { expiresAt: number }) | undefined;
let sessionEpoch = 0;
let renewal: Promise<string> | undefined;
let currentHousehold: { id: number; userId: string } | undefined;

async function authenticate(grant: "password" | "refresh_token", body: object) {
	if (!publicKey)
		throw new Error("ビルド時に Supabase の公開キーを設定してください。");
	const response = await fetch(
		`${supabase}/auth/v1/token?grant_type=${grant}`,
		{
			method: "POST",
			headers: { apikey: publicKey, "Content-Type": "application/json" },
			body: JSON.stringify(body),
		},
	);
	if (!response.ok) {
		throw new Error(
			grant === "password"
				? "ログインできませんでした。入力内容をご確認ください。"
				: "再度ログインしてください。",
		);
	}
	const credentials = (await response.json()) as Credentials;
	if (
		!credentials.access_token ||
		!credentials.refresh_token ||
		!Number.isFinite(credentials.expires_in)
	) {
		throw new Error("セッションを取得できませんでした。");
	}
	return {
		...credentials,
		expiresAt: Date.now() + credentials.expires_in * 1_000,
	};
}

function clearSession() {
	sessionEpoch += 1;
	session = undefined;
	renewal = undefined;
	currentHousehold = undefined;
}

async function accessToken() {
	if (!session) throw new Error("ログインしてください。");
	if (Date.now() < session.expiresAt - 30_000) return session.access_token;
	if (!renewal) {
		const epoch = sessionEpoch;
		renewal = authenticate("refresh_token", {
			refresh_token: session.refresh_token,
		})
			.then((credentials) => {
				if (epoch !== sessionEpoch) throw new Error("ログインしてください。");
				session = credentials;
				return credentials.access_token;
			})
			.finally(() => {
				if (epoch === sessionEpoch) renewal = undefined;
			});
	}
	return renewal;
}

async function request(path: string, method = "GET", body?: object) {
	const headers: Record<string, string> = {
		Authorization: `Bearer ${await accessToken()}`,
	};
	if (body) headers["Content-Type"] = "application/json";
	const response = await fetch(`${api}${path}`, {
		method,
		headers,
		body: body && JSON.stringify(body),
	});
	if (!response.ok) {
		throw new Error(`通信に失敗しました（HTTP ${response.status}）。`);
	}
	return response;
}

async function read<T>(path: string): Promise<T> {
	return (await request(path)).json();
}

function householdPath(path: string) {
	if (!currentHousehold) throw new Error("家計情報を読み込んでください。");
	return `/v1/household/${currentHousehold.id}${path}`;
}

function paymentRows(payments: Payment[], userId: string) {
	return [...payments]
		.sort((a, b) => b.id - a.id)
		.map((payment) => ({
			id: String(payment.id),
			item: payment.item,
			amount: payment.amount,
			memo: payment.memo ?? "",
			owned: payment.owner_id === userId,
		}));
}

function period(invoice: Invoice) {
	return `${invoice.year}年${invoice.month}月`;
}

const empty: Result<"loadHousehold"> = {
	signedIn: false,
	name: "",
	issue: "",
	activeId: "",
	period: "",
	payments: [],
	invoices: [],
	subscriptions: [],
	myTotal: 0,
	partnerTotal: 0,
	canClose: false,
};

function message(error: unknown) {
	return error instanceof Error ? error.message : "通信に失敗しました。";
}

async function loadHousehold(): Promise<Result<"loadHousehold">> {
	if (!session) return empty;
	const epoch = sessionEpoch;
	try {
		const [profile, household] = await Promise.all([
			read<Profile>("/v1/me"),
			read<{ couple_id: number }>("/v1/household"),
		]);
		if (epoch !== sessionEpoch) return empty;
		currentHousehold = { id: household.couple_id, userId: profile.user_id };
		const [invoices, activeInvoice, subscriptions] = await Promise.all([
			read<Invoice[]>(householdPath("/invoices")),
			read<Invoice | null>(householdPath("/invoices/active")),
			read<SubscriptionList>(householdPath("/subscriptions")),
		]);
		const payments = activeInvoice
			? await read<Payment[]>(
					householdPath(`/invoices/${activeInvoice.id}/payments`),
				)
			: [];
		if (epoch !== sessionEpoch) return empty;
		return {
			signedIn: true,
			name: profile.name,
			issue: "",
			activeId: activeInvoice ? String(activeInvoice.id) : "",
			period: activeInvoice ? period(activeInvoice) : "",
			payments: paymentRows(payments, profile.user_id),
			invoices: [...invoices]
				.sort((a, b) => b.year - a.year || b.month - a.month)
				.map((invoice) => ({
					id: String(invoice.id),
					period: period(invoice),
					balance: invoice.balance,
					active: invoice.active,
				})),
			subscriptions: subscriptions.subscriptions.map((subscription) => ({
				id: String(subscription.id),
				name: subscription.service_name,
				amount: subscription.monthly_amount,
				cycle: subscription.billing_cycle,
				date: subscription.next_billing_date,
				owned: subscription.user_id === profile.user_id,
			})),
			myTotal: subscriptions.myAmount,
			partnerTotal: subscriptions.partnerAmount,
			canClose: allowEarlyClose || new Date().getDate() >= 20,
		};
	} catch (error) {
		return epoch === sessionEpoch
			? { ...empty, signedIn: true, issue: message(error) }
			: empty;
	}
}

function yen(value: string, nullable = false) {
	const amount = Number(value.trim());
	if (
		!value.trim() ||
		!/^-?\d+$/.test(value.trim()) ||
		!Number.isSafeInteger(amount) ||
		(!nullable && amount === 0)
	) {
		throw new Error("金額を整数で入力してください。");
	}
	return amount;
}

async function notify(body: object) {
	try {
		await request(householdPath("/notifications"), "POST", body);
	} catch {
		// Notification delivery cannot undo a completed household action.
	}
}

async function mutate(
	callback: () => Promise<void>,
	success: string,
	clear = "",
) {
	try {
		await callback();
		return { message: success, clear };
	} catch (error) {
		return { message: message(error), clear: "" };
	}
}

function comparePrices([priceA, quantityA, priceB, quantityB]: [
	string,
	string,
	string,
	string,
]) {
	const inputs = [priceA, quantityA, priceB, quantityB];
	const [a, sizeA, b, sizeB] = inputs.map(Number);
	if (
		inputs.some((input) => !input.trim()) ||
		![a, sizeA, b, sizeB].every(Number.isFinite) ||
		a < 0 ||
		b < 0 ||
		sizeA <= 0 ||
		sizeB <= 0
	) {
		return { valid: false, unitA: "", unitB: "", summary: "" };
	}
	const unitA = a / sizeA;
	const unitB = b / sizeB;
	const summary =
		unitA < unitB
			? "商品Aの方がお得です。"
			: unitB < unitA
				? "商品Bの方がお得です。"
				: "両方とも同じ価格です。";
	return {
		valid: true,
		unitA: unitA.toFixed(2),
		unitB: unitB.toFixed(2),
		summary,
	};
}

const sources: Sources = {
	compare: comparePrices,
	loadHousehold,
	loadHistory: async ([id]) => {
		if (!id || !currentHousehold) return [];
		return paymentRows(
			await read<Payment[]>(householdPath(`/invoices/${id}/payments`)),
			currentHousehold.userId,
		);
	},
	signIn: ([email, password]) =>
		mutate(async () => {
			clearSession();
			session = await authenticate("password", {
				email: email.trim(),
				password,
			});
		}, ""),
	signOut: () => {
		clearSession();
		return { message: "", clear: "" };
	},
	reload: () => ({ message: "", clear: "" }),
	savePayment: ([id, item, amount, memo, split]) =>
		mutate(
			async () => {
				if (!item.trim()) throw new Error("品名を入力してください。");
				const fullAmount = yen(amount);
				const payload = {
					item: item.trim(),
					amount: split && !id ? Math.round(fullAmount / 2) : fullAmount,
					memo: memo.trim() || null,
				};
				await request(
					householdPath(id ? `/payments/${id}` : "/payments"),
					id ? "PATCH" : "POST",
					payload,
				);
				await notify({
					kind: "payment",
					item: payload.item,
					amount: payload.amount,
					edited: Boolean(id),
				});
			},
			"支払いを保存しました。",
			"payment",
		),
	deletePayment: ([id]) =>
		mutate(
			async () => {
				await request(householdPath(`/payments/${id}`), "DELETE");
			},
			"支払いを削除しました。",
			"payment",
		),
	closeMonth: ([id]) =>
		mutate(async () => {
			if (!allowEarlyClose && new Date().getDate() < 20)
				throw new Error("精算は20日から可能です。");
			await request(householdPath(`/invoices/${id}/close`), "POST");
		}, "今月の精算が完了しました。"),
	saveSubscription: ([id, name, amount, cycle, date]) =>
		mutate(
			async () => {
				if (!name.trim() || !/^\d{4}-\d{2}-\d{2}$/.test(date))
					throw new Error("サービス名と次回請求日を確認してください。");
				const body = {
					service_name: name.trim(),
					monthly_amount: yen(amount, true),
					billing_cycle: cycle,
					next_billing_date: date,
				};
				await request(
					householdPath(id ? `/subscriptions/${id}` : "/subscriptions"),
					id ? "PATCH" : "POST",
					body,
				);
				await notify({
					kind: "subscription",
					service_name: body.service_name,
					action: id ? "updated" : "added",
				});
			},
			"サブスクリプションを保存しました。",
			"subscription",
		),
	deleteSubscription: ([id, name]) =>
		mutate(
			async () => {
				await request(householdPath(`/subscriptions/${id}`), "DELETE");
				await notify({
					kind: "subscription",
					service_name: name,
					action: "deleted",
				});
			},
			"サブスクリプションを削除しました。",
			"subscription",
		),
};
export const answer: Answer = (source, args, store, storage, native) =>
	sources[source](args, store, storage, native);
