---
name: deploy
description: How a bot deploys a request to staging with the project's GitHub Actions, checks that production is gated for the GitHub identity the bots act as, sets up deploy-staging and deploy-production when they are missing, and proposes hosting for a project without any. Use for any deploy, CI/CD or hosting work.
---

# Deploy

Deploys run only through the project's GitHub Actions, never from your machine. Two workflows:

- `deploy-staging` (`.github/workflows/deploy-staging.yml`): deploys any branch to staging. Runs on `workflow_dispatch`, uses the GitHub Environment `staging`.
- `deploy-production` (`.github/workflows/deploy-production.yml`): deploys only `main` to production. Runs on `push` to `main`, and its deploy job always has `environment: production`, whose protection rules gate it (see Production).

The project's own workflows and environments come first: when the repo already deploys (any workflow name, an environment called `prod`, a deploy on a pushed tag), use those and leave their names alone. Write the two workflows above only for a project that has none.

## Which GitHub identity you act as

Read it first: `echo $ANYWHERE_BOTS_GITHUB_IDENTITY`.

- `app`: git and gh sign in as the bots' GitHub App. GitHub tells your actions from the owner's.
- `owner`: git and gh sign in as the owner. GitHub cannot tell your actions from the owner's: a run you start, a pull request you open and anything you approve all look like the owner's own. The guard holds you to pushing branches, pull requests, issues, comments and labels.

## Deploy a branch to staging

1. Check that `deploy-staging` exists on the default branch (`gh workflow list`). If not, set it up first (below).
2. Run it on the branch whoever handed you the job names: `gh workflow run deploy-staging.yml --ref <branch>`. With the `app` identity, on a repo where the App has no Actions permission, this is refused: if staging deploys on a push to a branch, push the branch instead; otherwise ask the owner to start the run.
3. Watch it: `gh run list --workflow deploy-staging.yml --branch <branch> --limit 1`, then `gh run watch <run id> --exit-status`.
4. Open the staging URL and check that the request's main screen loads and shows the new work. A green run with a broken site is a failed deploy.
5. On failure, read the log (`gh run view <run id> --log-failed`), fix what is in the workflow or deploy config, and say plainly when the cause is in the app's code (that goes back to whoever handed you the job) or a missing secret (that goes to the owner).

## Production

You never deploy production. No `gh workflow run` of a production workflow, no manual deploy commands against production hosting, and you never approve a production deployment or a pull request. **You never push a tag and never create or edit a release**: many projects deploy production on a pushed `v*` tag, so tagging is the owner's act, like merging. `git tag` locally is fine; the owner pushes it. Production runs when the owner merges the pull request to `main` and tags or approves; ask the owner to do that. The guard denies all of this.

Before the first request that deploys or changes CI/CD (never for a request that does neither), check that production is gated, by the rule for your identity, and say which gate holds.

### With the `app` identity

Production is gated one of two ways:

**(a) a protected Environment**: the repo's production environment (`production`, or the name it already uses, e.g. `prod`) with the owner as required reviewer and `main` as its only deployment branch:

1. `gh api repos/{owner}/{repo}/environments/production --jq '{reviewers: [.protection_rules[] | select(.type == "required_reviewers") | .reviewers[].reviewer.login], branches: .deployment_branch_policy}'`
2. `gh api repos/{owner}/{repo}/environments/production/deployment-branch-policies --jq '[.branch_policies[].name]'`

It is right when the environment exists, the owner is a required reviewer, `custom_branch_policies` is true and the only branch policy is `main`.

**(b) an owner gate job**: a private repo on GitHub Free has no rulesets and no required reviewers, so the gate lives in the workflow instead. Read the production workflow files (`gh api repos/{owner}/{repo}/contents/.github/workflows`, or the checkout) and check all of: a first job that fails unless `github.triggering_actor` is the owner's login; that it fails unless the deployed commit is on `main` with every change since the last production deploy merged by the owner; that every deploy job `needs` it; and that the bots' App has no Actions, Workflows or Variables permission (so no bot can dispatch the workflow or edit it).

Otherwise stop and tell the owner exactly what to do. For (a): GitHub repo, Settings, Environments, `production` (New environment if missing), Required reviewers: tick it and add themselves, Deployment branches and tags: Selected branches and tags, add `main` only, Save. For (b): you cannot write `.github/workflows/` on such a repo, so put the gate job in a pull request description or a patch file and ask the owner to apply and commit it. Nothing deploys to production until one of the two holds.

### With the `owner` identity

Gate (b) proves nothing here: `github.triggering_actor` is the owner's login whether the owner or a bot started the run. A required reviewer who is the owner proves nothing either. The only gate that holds is a production environment whose required reviewer is a login other than the one the bots act as (a teammate, or the owner's second account), with self-review prevented and admin bypass off:

1. The login the bots act as: `gh api user --jq .login`.
2. `gh api repos/{owner}/{repo}/environments/production --jq '{bypass: .can_admins_bypass, rules: .protection_rules}'` (or the name the repo already uses, e.g. `prod`).
3. `gh api repos/{owner}/{repo}/environments/production/deployment-branch-policies --jq '[.branch_policies[].name]'`

It holds when the `required_reviewers` rule lists at least one login other than step 1's, that rule has `prevent_self_review: true`, `can_admins_bypass` is `false`, and the only branch policy is `main`.

When it does not hold, stop and tell the owner plainly: production is not gated against the bots, because they act as the owner on GitHub. Give the owner the steps: GitHub repo, Settings, Environments, `production`, Required reviewers: add the second login, tick Prevent self-review, untick Allow administrators to bypass configured protection rules, Deployment branches and tags: `main` only, Save. If the owner answers that they accept production without it, write that acceptance, with the date, in the group's `NOTES.md` under `## Production`, and say that production then rests only on the guard's hard blocks (no tag, no release, no push to `main`, no deploy, no approval). Ask again only if `NOTES.md` has no such line.

Also tell the owner, once per project: pull requests the bots open are authored by the owner, and GitHub never lets an author approve their own pull request. A repo that requires an approval to merge needs a second reviewer, or the owner merging with an admin bypass.

## Secrets

Secrets live only in GitHub Environments. You never see, ask for, print or store a secret value, and never put one in a file, a commit, a log or a report.

- In workflows, read them as `${{ secrets.NAME }}`; non-secret settings (URLs, region) as `${{ vars.NAME }}`.
- When one is missing, give the owner the exact names and where they go: GitHub repo, Settings, Environments, `staging` (or `production`), Add secret, `NAME`, and what value it is (e.g. "the Postgres connection string of the staging database").

## Checking that `main` is protected

Whoever handed you the job asks for this before a project's first build. `main` stands for the default branch (`gh repo view --json defaultBranchRef -q .defaultBranchRef.name`).

1. Read the rules that apply to it, from rulesets: `gh api repos/{owner}/{repo}/rules/branches/<main> --jq '.[] | .type + " " + ((.parameters.required_approving_review_count // "") | tostring)'`. `gh api repos/{owner}/{repo}/rulesets` lists the rulesets themselves.
2. Read classic branch protection: `gh api repos/{owner}/{repo}/branches/<main>/protection`. A 404 means none. A 403 means you cannot read it (with the `app` identity the App has no admin rights); say so rather than guess.
3. `main` is protected when, from either source, a pull request with at least one approval is required (`pull_request` with `required_approving_review_count` of 1 or more), force pushes are blocked (`non_fast_forward`) and deletion is blocked (`deletion`).
4. Report each of the three as on or missing. For what is missing, give the owner the steps: Settings, Rules, Rulesets, New branch ruleset targeting the default branch, with Require a pull request before merging (1 approval), Block force pushes and Restrict deletions. With the `app` identity: the bots' App never on the bypass list. With the `owner` identity: the bypass list is who can merge without a second reviewer, and if the owner's own login (or a role it holds, such as Repository admin) is on it, a bot acting as the owner bypasses the rules too; say so. Rulesets on a private repository need GitHub Pro or Team.

## Setting up CI/CD when it is missing

- Read what exists first: other workflows, Dockerfile, hosting config (`vercel.json`, `fly.toml`, `render.yaml`, …), how the app builds and starts.
- Write both workflows with an `environment:` per job, a build step matching how the project builds, and the deploy step for the chosen hosting.
- GitHub can dispatch a workflow only once it is on the default branch. So open a separate setup pull request into `main` with the workflows and hosting config, and tell the owner what to do: create the `staging` and `production` environments, gate `production` by the rule for your identity (above), allow deployments from `main` only, add the named secrets, then merge the setup pull request. Merging it starts a `deploy-production` run that waits for the required reviewer; say so.
- With the `app` identity, where the App has no Workflows permission, a push of `.github/workflows/` is refused. Then write the workflow into the pull request description or a patch file beside the request and ask the owner to commit it.

## Proposing hosting when there is none

Recommend one option that fits the app (static site, web app with a database, background workers), with a second as fallback. For each: what it costs roughly, what the owner must create (account, project, database), which secrets and variables you will need by name, and the staging and production URLs it gives. You set nothing up until the owner has chosen and done their part. Record the choice and the URLs in the group's `NOTES.md`.

## Report

Report to whoever handed you the job: the staging URL, the branch and commit deployed, the run link, the production gate that holds (or the owner's recorded acceptance), and anything the owner must do (by name, never by value).
