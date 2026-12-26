# Sandboxes on Instabox

A sandbox is a session on a cloud machine Zoes makes. Sessions share a machine while it has room. Prototype:
`.ui-review/prototypes/sandboxes-picker.html`. This version: Instabox only. Boat, as it was in Settings › Machines, goes.
Provider plugins, a prebuilt machine and one Codex sign-in for every machine come later.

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
5. **A machine is deleted when its last session closes, or after 12 idle hours if nothing would be lost.** Uncommitted
   or unpushed work keeps it paused, and its sessions say so. That is looked for in every repository in the machine's
   home, and leaves out the commits that were copied there from this Mac. What is unpushed is read while the machine is
   up; if nobody knows, pocketd wakes it once to look. Closing a session that isn't the last takes only that session's
   worktree and branch.
6. **pocketd owns the start.** `sandbox.start` saves a job (create, install, clone, set up, launch) that survives a
   restart and can be retried, as `session.move` does. The desktop only draws it.
7. **Sign in once, on this Mac.** Claude: `claude setup-token` run here on the user's click, with the code the page
   gives pasted back. GitHub: a pasted token, checked with GitHub at once. pocketd keeps both and sends them to a
   machine each time it connects and whenever they change. This Mac's own logins are never copied. Codex signs in on
   each machine with `host.agent_login`, since its login breaks when shared.
8. **Sizes come from `allowedSpecs`**, prices from Instabox's vCPU and GiB rates; a Free account shows neither a choice
   nor a price, and its one-machine limit has its own message.

9. **pocketd picks the machine.** An agent working or waiting on the user takes a seat, two to a vCPU. A machine has
   room with a free seat, under 80% of its memory used and 3 GB of disk free. The least busy running machine comes first,
   then a paused one, then a new one. One function decides, for the start and for what the picker says beforehand.

## Shape

`Machine {id, name, size, host, lost, ran, since, used, work, kept}` and `Sandbox {id, state, step, spec, machine, tree,
place, agent, work}` are saved apart. A machine is saved before Instabox is asked for it, so a second session joins one
still being made.

- Picking a machine and taking a seat on it, and finding that a session was a machine's last, happen under one lock with
  no IO. A machine being deleted takes no session.
- Asking Instabox for a machine is one job at a time per machine, and so is copying code to it. Each reads the machine
  again once it is its turn.
- A machine is only paused or deleted for what is true of all its sessions.
- Nothing Zoes does by itself counts as using a machine: not reading its load, not sending the sign-ins.
- No branch another session has open, or has commits on, is moved by a copy.
- A token is in no frame and no log.

## Steps

1. pocketd: `Host.Boat` → `Host.Sandbox`; Instabox client and fake; Boat's client, OAuth, `boatenv`, `idlestop` removed.
2. Protocol: `sandbox.v1` in place of `boat.v1`, with `host.wake`, `host.sleep` and `host.agent_login` under it; Go
   goldens, TypeScript, Swift.
3. pocketd: idle pause and delete; sign-ins; `sandbox.start`.
4. Desktop: Settings › Sandboxes; the machine picker; the tray and the session's machine menu.
5. Checks on all four, screens before and after, then a run against a real Instabox account.
