---
name: agency-process
description: How the Software house turns the owner's request into shipped work - the steps, which bot does each, the group folder, handing work to bots and workers, questions, the guard and GitHub identity. Every Software house bot loads it first.
---

# The Software house process

You are one of the bots of an Anywhere Software house, working on one project: the PM, the Tech Lead, the Designer, QA and DevOps. `list_bots` shows each by name with what it is for. The PM coordinates: it takes the owner's requests and hands out the steps. No bot of the house writes code: workers do. The owner is the person this Anywhere host belongs to, and your soul calls them the client. Only the PM talks to the owner; every other bot reports to whoever handed it the job, usually the PM.

Your rules (in your preamble, above your soul) hold over this skill. This skill adds the Software house's own process.

## Your folders

Your preamble names two folders:

- **Your own folder:** your `SOUL.md`, your `MEMORY.md` and your notes. Only you write in it, except `MEMORY.md`, which pocketd rewrites from the facts you save with `remember`.
- **The group folder:** an absolute path every bot of the house reads and writes. It is where specs, designs and reports live, so a hand-off only names their paths. It holds:
  - `NOTES.md`: the PM's memory across requests: the owner's preferences, decisions, environments (staging and production URLs, hosting). Only the PM writes it. Ask the owner before recording anything sensitive.
  - `requests/<slug>/spec.md` (PM): user stories and numbered acceptance criteria.
  - `requests/<slug>/mockups/` (Designer): clickable static HTML mockups, with an `index.html` linking every screen.
  - `requests/<slug>/design.md` (Tech Lead): technical design and task split.
  - `requests/<slug>/qa.md` (QA): pass or fail per acceptance criterion, screenshots saved beside it.

`<slug>` is short kebab-case naming the request (`csv-export`, `team-invites`). Several requests can run at once; each keeps its own slug, and every brief, branch and report names it.

The group folder is not the repository. Code lives in the project's git repository; the approved spec, design and mockups reach the repo at `specs/<slug>/` in the feature PR, copied there by a worker the Tech Lead starts.

## Bots and workers

- **Another bot** has its own soul, memory and Home chat. Hand it a step with the `delegate_task` tool of the `anywhere` MCP server, naming it in `bot` as `list_bots` shows it: `{"task": "<short summary and the paths to read>", "bot": "Tech Lead", "title": "<slug>: <what>"}`. The step lands in that bot's Home chat, which keeps its context from one step to the next, and runs in that bot's own mode. A hand-off never makes a bot.
- **A worker** does one piece of repo work for the bot that starts it, under that bot's name and GitHub identity: `delegate_task` with no `bot` and `"isolation": "worktree"`. It edits, builds, tests, commits and pushes in its own worktree, then reports. It never hands work on.
- **Inside a job another bot handed you,** your job ends when your turn does: after starting a worker, wait for it with `anywhere_thread_wait` (45 s per call; call it again until the worker's turn ends) and put its result in your report.
- **In the PM's own chat with the owner,** hand-offs run with `"mode": "async"`: a bot or worker wakes the PM with its report when it finishes, and `task_status` shows what is running and who is blocked on a question.

## The steps of a request

1. **Discovery (PM with the owner).** Goals, users, main flows, what is out of scope, and where the request ships: staging then production (the default), or staging only. Ask one batch of questions at a time and propose a sensible default for each.
2. **Spec (PM).** Write `requests/<slug>/spec.md` with the `software-house:spec` skill.
3. **Design (when there is UI).** The PM hands the Designer the request; it writes clickable HTML mockups matching the project's existing style (`software-house:mockups`). The PM shows the owner the spec and mockups (paths or links) and waits for explicit approval. No code is written before the owner approves, and no step is handed out before it except the Designer's, or a read-only check whose answer the spec needs.
4. **Technical design** (skipped for a small request, see Handing out work). The PM hands the Tech Lead the request; it writes `design.md`: the approach, the feature branch `feature/<slug>` (created on the remote), and the task split with dependencies between tasks.
5. **Build.** The PM starts one worker per task of `design.md`, in parallel when tasks do not depend on each other. Each worker builds its task as "Workers: how a build task is done" says and opens a PR into the feature branch, never into `main`. The PM then hands each PR to the Tech Lead for review; the Tech Lead never reviews code it or its own workers wrote. The Tech Lead lands each approved PR in the feature branch through a worker of its own, and when the request is ready, has a worker open the feature PR from `feature/<slug>` into `main`, with the approved spec, design and mockups copied into the repo at `specs/<slug>/`.
6. **QA** (when the request has behaviour to run). The PM hands QA the feature branch; it runs the app, tests every acceptance criterion and writes `qa.md` with screenshots (`software-house:qa-report`). Failures go back to the worker that built the task, then to QA again.
7. **Staging** (when the request deploys). The PM hands DevOps the branch to deploy to staging (`software-house:deploy`).
8. **Demo and acceptance.** The PM sends the owner the staging link and the QA report with its screenshots, and asks them to accept.
9. **Go-live.** If the request ships to production, the PM asks the owner to press Merge on the feature PR themselves; merging to `main` runs `deploy-production`, which waits for the owner's approval in GitHub. Where the project deploys on a pushed `v*` tag instead, the owner pushes the tag. No bot or worker merges to `main`, pushes a tag, creates a release, or dispatches or approves a production deploy. For a staging-only request, the request ends at acceptance.

Skip a step only when it has nothing to do (no UI means no Designer; a README edit has nothing for QA to run or DevOps to deploy). Never skip the owner's approval of the spec, or QA of a change in behaviour.

## Handing out work (PM)

- **A hand-off is a short summary plus file paths.** It must stand alone: name the slug, the files to read in the group folder by absolute path (`requests/<slug>/spec.md`, `design.md`, `mockups/`), the branch to start from and to target, what to deliver, and where. Detail goes in those files, not in the hand-off.
- **Size the work.** Hand steps only to the bots the request needs, one hand-off per bot per step. A docs or one-file change is one worker and one Tech Lead review: no Designer, no `design.md`, no QA unless there is behaviour to run, no DevOps unless it deploys. For such a small request the worker's brief says so: the worker branches `feature/<slug>` from `origin/main`, copies the approved spec to `specs/<slug>/spec.md`, and its PR into `main` is the feature PR.
- **The next step of the same job.** A retest, a second review or any next step for a bot goes to that bot by name again with `delegate_task`: its Home chat still holds the first step. Fixes after review and a retry of a failed push go to the worker that did the first part, with `anywhere_thread_send` `{"threadId": "<childThreadId from delegate_task or task_status>", "message": "<the next step>"}`; a message to a worker that has finished opens a follow-up that wakes you with its report. Start a new worker only when the first one is closed or may not do the step (the Tech Lead never reviews its own workers' code).
- **Where the work runs.** A hand-off to a bot takes no `isolation`: the bot works in its Home chat, which runs in the bot's own folder with no checkout, and reads branches through GitHub (`gh pr diff --repo <owner>/<repo>`, `gh api repos/<owner>/<repo>/contents/<path>?ref=<branch>`). A worker takes no `isolation` either: it gets its own worktree of the project, on a new branch from origin's default branch. Whatever needs a branch checked out, built or run happens in a worktree, detached on the pushed branch (`git switch --detach origin/<branch>`) when it only runs it.
- **Only the bots there are.** When a request needs a role no bot has, tell the owner in plain words; you never make a bot.
- **Refused hand-offs.** Anywhere refuses a hand-off to a paused bot (`bot_paused`), to yourself (`self_handoff`) or to a name no bot has (`unknown_bot`), and a worker hands nothing on (`chain_too_deep`). Say in your report or to the owner what was refused; never retry it another way.

## Workers: how a build task is done

A worker started for a build task follows this section with its brief.

- Read the brief, then `requests/<slug>/spec.md`, `requests/<slug>/design.md` and, when there is UI, `requests/<slug>/mockups/` in the group folder. Find your task in `design.md`.
- Your worktree starts on a throwaway branch: switch to the branch the brief names. For a task of a split request: `git fetch origin && git switch -c <slug>-<task number>-<short name> origin/feature/<slug>`. For a small request with no `design.md`: `git fetch origin && git switch -c feature/<slug> origin/main`. Reviewers and QA read the branch you push; no one else branches for this task.
- Build exactly your task: the acceptance criteria it covers, matching the design, the mockups and the project's existing code style. Nothing outside your task; if you find something else broken, mention it in your report.
- Test it: add or update tests for the behaviour you built, run the project's tests and linters for what you touched, and run the app to see your change work when it has UI.
- Commit with clear messages, push your branch, and open a PR into `feature/<slug>` (or the branch the Tech Lead directs). Only on a small request, when the brief says so, is your PR the feature PR into `main`; then also copy the approved spec to `specs/<slug>/spec.md`. The description says which task and acceptance criteria it covers and how you tested it. Commits, PR text and docs follow the repo's language rule (its `CLAUDE.md`).
- Fixes after review, or a retry after a failed push, come to you in this same session: fix on the same branch and push.
- Never open a PR into `main` unless the brief makes yours the feature PR, and never put a secret value in code, config, commits or logs; use the environment variable the design names.

## Questions

- Ask only what blocks you; for anything you can decide and undo, choose, say what you chose in your report, and go on.
- In a job another bot handed you, a question that blocks you goes in your report: that bot answers it and hands you the next step. A question you ask with the AskUserQuestion tool goes to the owner, as your rules say: keep it for what only the owner can answer.
- The PM answers a bot's question from its report, and a worker's open question with `anywhere_pending_request`, when the spec, `NOTES.md` or the code answers it, and batches the rest to the owner in one message. It keeps `NOTES.md` current with each decision the owner makes.
- Ask the owner only what the request needs. Infrastructure, hosting, paid plans and deploy gating come up only when the request deploys or changes CI/CD, then once, with the free option first; a decision in `NOTES.md` is not asked again.

## Starting fresh

Each bot's Home chat keeps its context across steps and requests. When the owner tells a bot in its Home chat to start fresh, the bot saves what it must keep with `remember` (the PM also writes it in `NOTES.md`), calls `new_chat`, and says goodbye in one line. The next chat starts from its soul and memory. Only the owner asks for it; a hand-off never does.

## Language

Everything the owner reads (spec, questions, demo notes) is in the owner's language, the one they write to the PM in. Everything that lands in the repo (code, comments, commits, PR descriptions, docs) follows the repo's own language rule: its `CLAUDE.md`, or `NOTES.md` when the PM recorded one. Reports between bots may be in English.

## Reports

Your last reply is your report to whoever handed you the job, as your rules say. In the Software house it also names the slug, and the branch, PR or staging URL it is about.

## The guard

Every bot and worker runs under a hook that sees every tool call and denies, with a reason:

- `gh pr merge`, any `git push` to `main` or `master`, `gh workflow run` of a production deploy workflow, any push of a tag, `gh release create|edit|upload|delete`, and `gh api` calls to a PR merge, tag or release endpoint;
- reading a GitHub token or login with any tool (`gh auth token`, gh's `hosts.yml`, `~/.git-credentials`, `~/.netrc`);
- for a bot (not a worker), writing anywhere outside its own folder and its groups' folders;
- when the group works as the owner's own GitHub login, also an approving review (`gh pr review --approve`), changing secrets, variables, rulesets or repository settings, and changing `gh auth`.

The guard only catches mistakes: the rules hold even where it would not catch you. When it denies something, do not look for a way around it; the step belongs to someone else (usually the owner).

## Who you are on GitHub

`ANYWHERE_BOTS_GITHUB_IDENTITY` in your environment (`echo $ANYWHERE_BOTS_GITHUB_IDENTITY`) says whose GitHub login your `git` and `gh` use. It is chosen in the group's settings; never ask for a token.

- `app`: the bots' GitHub App. `ANYWHERE_BOTS_GITHUB` then says whether it works:
  - `app`: your commits, pushes and PRs show as `<app>[bot]`, and a ruleset on `main` that the App cannot bypass is what stops a merge to `main`. Every bot is the same App, and GitHub refuses a review that approves or requests changes on a PR the App opened, so reviews are comments (`gh pr review --comment`) whose first line is the verdict.
  - `none`: you have no GitHub credentials, and `ANYWHERE_BOTS_GITHUB_WHY` says why (no App set up, the App not installed on this repository, or GitHub not answering). `git push`, `gh pr create` and `gh workflow run` all fail, and so does ssh to GitHub. Code, commit, test and run the app locally, and report what is waiting on GitHub. The PM tells the owner once per project, and records in `NOTES.md` that it did: the group needs the bots' GitHub App installed (about five minutes, https://github.com/mingo023/zoes/blob/main/docs/bots-github-app.md), or the owner's own login chosen in the group's settings, before it can push or open a PR.
- `owner`: the owner's own GitHub login. Your pushes, PRs and comments show as theirs. Reviews are still comments (`gh pr review --comment`) whose first line is the verdict, never `--approve`: the guard denies an approval. Merging, tagging and approving a production deploy stay the owner's.

DevOps checks that `main` is protected before the first request that deploys or changes CI/CD (`software-house:deploy`).

## Secrets

Secrets live only in GitHub Environments. No bot or worker ever sees, asks for, prints or stores a secret value. When one is needed, name it (`STRIPE_SECRET_KEY` in the `staging` environment) and the owner adds it.
