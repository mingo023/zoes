# Pull requests

One page lists the pull requests of every GitHub account `gh` is signed in to, on this Mac and on each host. The open one shows beside the list, to read, review, merge or hand to an agent.

## Sub-features

- `prs-list` switches views, searches, filters and leaves accounts out; the list and counts follow.
- `prs-read` shows the open PR's Overview, Conversation and Files.
- `prs-act` approves, requests changes, comments, replies, resolves, re-runs a check and merges. A PR that leaves the list makes way for the next.
- `prs-agent` sends the fixes or a question to the PR's session, or opens New session with it written.

## How to get to it (user POV)

- Click the pull request icon in the left rail (`click 23 194`; its id has a space, which `click` can't take).
- Press Cmd+K, type `pull requests`, press Enter.

## Driving it with drive.sh

Preconditions:

- Scenario `sessions` with `FIXTURE_GH_PRS=1`: 12 PRs over the accounts `sam_s` and `sam_work`, from `.ui-review/fixture/gh-prs.ts`. What the app changes on them lasts for the run. `FIXTURE_GH_NO_DIFF=1` has `gh` refuse every diff.
- `S=.claude/skills/verify-zoes/scripts; OUT=.ui-review/shots/verify/pull-requests-$(date +%Y%m%d-%H%M%S)`.

- **Read, filter, merge.** Run `$S/drive.sh sessions $OUT .ui-review/scenarios/pull-requests.txt`. `impl-pull-requests.png` shows Needs you 7 with #128 open and "Send 4 fixes to agent". `-conversation` shows two threads and two failed checks, `-files` two diffs and an image without one, `-filtered` 3 results in acme/app-android. `-merged` shows Needs you 6 without #77, #9 open and "Merged PR #77 into main".
- **Hand to an agent.** After the page opens, `click #pr-fix-all`. The row and the dock say Codex works on it, and `pocketd-frames.jsonl` has an `agent.prompt` for agent `fix` naming both checks and both threads.
- **Review.** `key j`, then `click #pr-request-changes`, type a message and `key cmd-enter`. #131 leaves Needs you and a toast says "Requested changes".
- **Proof.** Cite the shots before and after the action, plus the frame for a prompt.

## Gotchas

- A capture reset doesn't reset this page: run each journey in its own `drive.sh`.
- Menus open with `hand-click` (`#triage-filter`, `#triage-accounts`, `#triage-views`), not `click`.
- Letter keys (`j`, `k`, `a`, `/`) work only while no field is focused.
- The first list takes about 3 s; `wait 3500` after opening the page.
