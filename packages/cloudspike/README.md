Throwaway spike: pocketd's link through a Cloudflare Durable Object relay, and what it costs. Nothing else uses it.

- Setup: `pnpm install` at the repo root; `go build -o /tmp/spike ./cmd/spike` here.
- Prove (local `wrangler dev`, scratch pocketd, prints PASS/FAIL): `scripts/prove.sh`.
- Deploy: in `worker/`, `pnpm exec wrangler deploy`, then `pnpm exec wrangler secret put SPIKE_TOKEN`.
- Host with pocketd: `spike host -relay wss://zoes-relay-spike.<sub>.workers.dev -host h1 -token $T -target 127.0.0.1:<ownerPort>`; device: `spike dial … -listen 127.0.0.1:<port>`.
- Load, one synthetic desktop link, no pocketd: `spike load -relay … -host h1 -token $T -dur 1h -idle 20`. It prints start and end times.
- Cost: `spike cost -account <id> -since <start> -until <end>` with `CLOUDFLARE_API_TOKEN` set (Analytics Read). Rows are per Durable Object, by hostId.
- Findings and numbers: `docs/plans/2026-11-25-zoes-cloud-spike.md`.
