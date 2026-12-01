# Zoes Cloud spike

Step 2 of `2026-11-25-zoes-cloud.md`. Steps 3 and 4 wait on one question: what a host's Durable Object costs when its link runs through the relay. This spike builds the relay as throwaway code, runs a link through it on Cloudflare for an hour, and reads the cost from Cloudflare's own analytics. Step 2 asked for a day. An hour is enough because Cloudflare bills each event, so a steady link's month is its hour times 720.

The code is `packages/cloudspike`. Nothing in pocketd, the desktop or iOS uses it.

## What it built

- **Worker** (`worker/`). `zoes-relay-spike`, with one SQLite-backed Durable Object for each `hostId` (`idFromName`). The host holds one line on `/host/:hostId`. A device opens one WebSocket for each stream on `/dial/:hostId`. A shared `SPIKE_TOKEN` stands in for step 3's access tokens. The object uses only the hibernation API, and `setWebSocketAutoResponse` answers the host's `ping`. On the host line each message carries a 4-byte stream id, a 1-byte kind (open, data, close) and the payload.
- **`spike` command**: `host` (pocketd's side), `dial` (a local port for a device), `load` (a synthetic link with no pocketd) and `cost` (reads Cloudflare's GraphQL analytics and prices each object).
- **`scripts/prove.sh`**: a scratch pocketd answers `hello` through the relay. It checks the token, a dial with no host, and a host that restarts. It runs against a local `wrangler dev`, or against the deployed Worker when `RELAY_URL` and `SPIKE_TOKEN` are set. It passes both ways.

## Numbers

Measured on 2026-12-01, 13:54 to 14:54 UTC, on Workers Paid. `spike load` ran one link at the rate measured on 2026-11-25: 16.6 KB/s from host to device and 4.6 KB/s back, in 10 messages each second each way. Five more hosts held only their line, with a ping every 30 seconds. `spike cost` read the hour afterwards:

| Object | Billed awake time | GB-s billed | Messages into the object | Request units | USD for 30 days |
|---|---|---|---|---|---|
| Host with a busy link | 17 s | 2.2 | 71,985 | 3,603 | 0.41, or 0.24 after the account's allowance |
| Host with no device | 0 s | 0.0 | 1 to 4 | 1 to 4 | 0.00 |

Over a month, the busy host comes to 1,584 GB-s (0.02 USD) and 2.6 million request units (0.39 USD). The link moved 59.6 MB down and 16.5 MB up. It lost 24 of its 71,881 messages, all in flight when the host line reset once.

## Findings

1. **Awake time costs almost nothing.** The plan assumed that an idle link keeps the object awake all month, at 4.05 USD. With the hibernation API, Cloudflare bills only the time the object spends on an event: 17 seconds in the hour, at 20 messages each second. A host with no device bills no time at all. Its pings never reach the object.
2. **Messages are the cost.** Each message into the object counts as a hibernation event, and 20 of them bill as one request. The busy link sent 72,000 an hour, which is 95% of its price. Bytes cost nothing. So the plan's `2026-11-25-host-link-traffic.md`, not yet written, should cut the number of messages (batch polls and replies) more than their size. At 50 messages each second each way the busy host would cost about 2 USD a month.
3. **The relay is cheap for the price.** A host with a link open all day costs 0.41 USD a month. Workers Paid's 1 million included requests cover about 40% of one such host. A paying account with three machines busy all day costs 1.23 USD, or 1.02 USD after the allowance.
4. **A dial creates the object.** `idFromName` and `stub.fetch` create the object for a `hostId` that never connected, so it lives near the device, not the host. Decision 17 needs a gate before the stub: step 4 routes a dial only to a host the `api` lists as connected.
5. **Lines reset.** In the hour, connections reset 5 times, on 3 of the 6 lines (`connection reset by peer`). Each line came back in 1 to 2 seconds with the backoff from decision 28. A reset host line closes its device streams with 1013, so the device must redial on 1013.
6. **Cloudflare's analytics lag and mislabel.** Durable Object rows were still missing 4 minutes in. The whole hour was there 15 minutes after it ended. `inboundWebsocketMsgCount` read 0 while `outboundWebsocketMsgCount` matched the messages into the object. `durableObjectsInvocationsAdaptiveGroups` with `type: hibernation` counted 71,985, close to the 71,881 messages the load sent into the object. `spike cost` uses that count.
7. **The upgrade needs HTTP/1.1.** `curl` over HTTP/2 to `workers.dev` drops the `Upgrade` header and gets 426. Go's `coder/websocket` uses HTTP/1.1. Check each app's WebSocket client before step 4.

## Not measured

- The real desktop's message rate. The load used 10 messages each second each way, which is a guess. The price grows in step with it, so measure it before setting the price.
- The phone's traffic, and how many hours a day a paying user spends on the relay.
- What a deploy of the relay does to open lines.
- Not built: the stamp of the device's id and kind (decision 18), the byte count for each account (decision 23), real tokens, and pings on device streams.

## Changes to the plan

- "What the relay costs": replace the estimate of 4.05 USD for each host with the numbers above. Price the relay by messages.
- Decision 17: a dial reaches the object only for a host the `api` lists as connected.
- `2026-11-25-host-link-traffic.md`, when written: count messages, not only bytes.
