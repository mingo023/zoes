# Sandboxes on Instabox

A sandbox is a cloud machine made for one session and deleted with it. Prototype: `.ui-review/prototypes/sandboxes.html`.
This version: Instabox only. Boat, as it is in Settings › Machines today, goes. Provider plugins and a prebuilt machine
per project come later.

## Decisions

1. **A sandbox is a linked host with `sandbox: {provider, id}`**, in place of `boat`. The wake, sleep, install and
   reinstall paths in `internal/hosts/boat.go` stay and act on it. Existing Boat hosts are dropped by the migration; the
   machines themselves stay in the user's Boat account.
2. **API key only.** pocketd keeps it in `pocketd.db`; no frame or log holds it. Connecting checks that it can list,
   and says which scope is missing when a later call is refused.
3. **SSH by certificate.** Each connect posts the host's public key to `/connections` and saves the certificate beside
   the key, with the gateway's CA in the host's known_hosts. The user name is the sandbox id, so `Target` holds no
   secret. The gateway refuses socket forwards, which `unixPairCommand` already handles.
4. **Zoes pauses, Instabox is the backstop.** The link's own traffic keeps a sandbox awake, so this Mac's pocketd calls
   `suspend` after 10 minutes with no session working. With this Mac off there is no link, and Instabox pauses the
   sandbox at its own idle time (30 minutes, fixed on Free), which by its docs a working agent holds off. A start that
   failed is paused the same way. The link never opens ssh to a paused sandbox, since that would wake it, and what Zoes
   reads on its own never wakes one either.
5. **Deleted when its session closes, or after 12 idle hours if nothing would be lost.** Uncommitted or unpushed work
   keeps it paused, and the session says so. That is looked for in every repository in the sandbox's home, and leaves
   out the commits that were copied there from this Mac. What is unpushed is read while the sandbox is up; if nobody knows, pocketd
   wakes it once to look.
6. **pocketd owns the start.** `sandbox.start` saves a job (create, install, clone, set up, launch) that survives a
   restart and can be retried, as `session.move` does. The desktop only draws it.
7. **Sign in once per provider.** Claude: `claude setup-token` run here on the user's click, its token kept by pocketd
   and given to each sandbox. GitHub: gh's browser sign-in into a folder of its own. This Mac's own logins are never
   copied. Codex signs in on each sandbox with `host.agent_login`, since its login breaks when shared.
8. **Sizes come from `allowedSpecs`**, prices from Instabox's vCPU and GiB rates; a Free account shows neither a choice
   nor a price, and its one-sandbox limit has its own message.

## Steps

1. pocketd: `Host.Boat` → `Host.Sandbox`; Instabox client and fake; Boat's client, OAuth, `boatenv`, `idlestop` removed.
2. Protocol: `sandbox.v1` in place of `boat.v1`, with `host.wake`, `host.sleep` and `host.agent_login` under it; Go
   goldens, TypeScript, Swift.
3. pocketd: idle pause and delete; sign-ins; `sandbox.start`.
4. Desktop: Settings › Sandboxes; the This Mac | Sandbox switch; the tray and the sandbox menu.
5. Checks on all four, screens before and after, then a run against a real Instabox account.
