import { DurableObject } from "cloudflare:workers";

interface Env {
	HOST_RELAY: DurableObjectNamespace<HostRelay>;
	SPIKE_TOKEN: string;
}

const Kind = { Open: 0, Data: 1, Close: 2 } as const;
type Kind = (typeof Kind)[keyof typeof Kind];

const HOST_TAG = "host";
const GOING_AWAY = 1001;
const TRY_AGAIN_LATER = 1013;

type Attachment = { kind: "host"; line: string } | { kind: "dial"; stream: number; line: string };

function frame(stream: number, kind: Kind, payload?: ArrayBuffer): ArrayBuffer {
	const body = payload ? new Uint8Array(payload) : new Uint8Array(0);
	const out = new Uint8Array(5 + body.length);
	new DataView(out.buffer).setUint32(0, stream);
	out[4] = kind;
	out.set(body, 5);
	return out.buffer;
}

function streamTag(stream: number): string {
	return `s:${stream}`;
}

function lineTag(line: string): string {
	return `l:${line}`;
}

function attachment(ws: WebSocket): Attachment | null {
	return ws.deserializeAttachment() as Attachment | null;
}

function ignoringErrors(f: () => void): void {
	try {
		f();
	} catch {}
}

function authorized(request: Request, token: string): boolean {
	if (!token) return false;
	const got = new TextEncoder().encode(request.headers.get("Authorization") ?? "");
	const want = new TextEncoder().encode(`Bearer ${token}`);
	return got.length === want.length && crypto.subtle.timingSafeEqual(got, want);
}

export default {
	async fetch(request, env): Promise<Response> {
		if (!authorized(request, env.SPIKE_TOKEN)) {
			return new Response("unauthorized", { status: 401 });
		}
		const route = /^\/(host|dial)\/([^/]+)$/.exec(new URL(request.url).pathname);
		if (!route) {
			return new Response("not found", { status: 404 });
		}
		if (request.headers.get("Upgrade") !== "websocket") {
			return new Response("expected a WebSocket upgrade", { status: 426 });
		}
		const stub = env.HOST_RELAY.get(env.HOST_RELAY.idFromName(decodeURIComponent(route[2]!)));
		return stub.fetch(request);
	},
} satisfies ExportedHandler<Env>;

export class HostRelay extends DurableObject<Env> {
	constructor(ctx: DurableObjectState, env: Env) {
		super(ctx, env);
		ctx.setWebSocketAutoResponse(new WebSocketRequestResponsePair("ping", "pong"));
	}

	async fetch(request: Request): Promise<Response> {
		const isHost = new URL(request.url).pathname.startsWith("/host/");
		return isHost ? this.acceptHost() : this.acceptDial();
	}

	private liveHost(): WebSocket | undefined {
		return this.ctx.getWebSockets(HOST_TAG).find((w) => w.readyState === WebSocket.OPEN);
	}

	private upgraded(client: WebSocket): Response {
		return new Response(null, { status: 101, webSocket: client, headers: { "X-Object-Id": this.ctx.id.toString() } });
	}

	private acceptHost(): Response {
		for (const old of this.ctx.getWebSockets(HOST_TAG)) {
			const a = attachment(old);
			if (a) this.closeDevices(a.line);
			ignoringErrors(() => old.close(GOING_AWAY, "replaced"));
		}
		const line = crypto.randomUUID();
		const [client, server] = Object.values(new WebSocketPair()) as [WebSocket, WebSocket];
		this.ctx.acceptWebSocket(server, [HOST_TAG, lineTag(line)]);
		server.serializeAttachment({ kind: "host", line } satisfies Attachment);
		return this.upgraded(client);
	}

	private acceptDial(): Response {
		const host = this.liveHost();
		const hostAttachment = host && attachment(host);
		if (!host || !hostAttachment) {
			return new Response("host offline", { status: 503 });
		}
		let stream: number;
		do {
			stream = crypto.getRandomValues(new Uint32Array(1))[0]!;
		} while (this.ctx.getWebSockets(streamTag(stream)).length > 0);
		const line = hostAttachment.line;
		const [client, server] = Object.values(new WebSocketPair()) as [WebSocket, WebSocket];
		this.ctx.acceptWebSocket(server, ["dial", streamTag(stream), lineTag(line)]);
		server.serializeAttachment({ kind: "dial", stream, line } satisfies Attachment);
		host.send(frame(stream, Kind.Open));
		return this.upgraded(client);
	}

	private closeDevices(line: string): void {
		for (const w of this.ctx.getWebSockets(lineTag(line))) {
			if (attachment(w)?.kind === "dial") ignoringErrors(() => w.close(TRY_AGAIN_LATER, "host offline"));
		}
	}

	private device(stream: number): WebSocket | undefined {
		return this.ctx.getWebSockets(streamTag(stream)).find((w) => w.readyState === WebSocket.OPEN);
	}

	async webSocketMessage(ws: WebSocket, message: string | ArrayBuffer): Promise<void> {
		const a = attachment(ws);
		if (!a) return;
		const bytes = typeof message === "string" ? (new TextEncoder().encode(message).buffer as ArrayBuffer) : message;
		if (a.kind === "dial") {
			const host = this.liveHost();
			if (!host || attachment(host)?.line !== a.line) {
				ignoringErrors(() => ws.close(TRY_AGAIN_LATER, "host offline"));
				return;
			}
			ignoringErrors(() => host.send(frame(a.stream, Kind.Data, bytes)));
			return;
		}
		if (typeof message === "string" || bytes.byteLength < 5) return;
		const view = new DataView(bytes);
		const stream = view.getUint32(0);
		const kind = view.getUint8(4);
		const target = this.device(stream);
		if (kind === Kind.Data) {
			if (target) ignoringErrors(() => target.send(bytes.slice(5)));
			else ignoringErrors(() => ws.send(frame(stream, Kind.Close)));
		} else if (kind === Kind.Close) {
			if (target) ignoringErrors(() => target.close(1000, "closed by host"));
		}
	}

	async webSocketClose(ws: WebSocket): Promise<void> {
		this.gone(ws);
	}

	async webSocketError(ws: WebSocket): Promise<void> {
		this.gone(ws);
	}

	private gone(ws: WebSocket): void {
		const a = attachment(ws);
		ignoringErrors(() => ws.close(1000, "bye"));
		if (!a) return;
		if (a.kind === "host") {
			this.closeDevices(a.line);
			return;
		}
		const host = this.liveHost();
		if (host && attachment(host)?.line === a.line) {
			ignoringErrors(() => host.send(frame(a.stream, Kind.Close)));
		}
	}
}
