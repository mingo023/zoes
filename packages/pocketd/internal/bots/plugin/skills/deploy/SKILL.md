---
name: deploy
description: How DevOps deploys a request to staging with the project's GitHub Actions, sets up deploy-staging and deploy-production when they are missing, and proposes hosting for a project without any. Use for any deploy, CI/CD or hosting work.
---

# Deploy

Deploys run only through the project's GitHub Actions, never from your machine. Two workflows:

- `deploy-staging` (`.github/workflows/deploy-staging.yml`): deploys any branch to staging. Runs on `workflow_dispatch`, uses the GitHub Environment `staging`.
- `deploy-production` (`.github/workflows/deploy-production.yml`): deploys only `main` to production. Runs on `push` to `main`, and its deploy job always has `environment: production`, whose protection rules (required reviewer: the client) gate it.

## Deploy a branch to staging

1. Check that `deploy-staging` exists on the default branch (`gh workflow list`). If not, set it up first (below).
2. Run it on the branch the PM names: `gh workflow run deploy-staging.yml --ref <branch>`.
3. Watch it: `gh run list --workflow deploy-staging.yml --branch <branch> --limit 1`, then `gh run watch <run id> --exit-status`.
4. Open the staging URL and check that the request's main screen loads and shows the new work. A green run with a broken site is a failed deploy.
5. On failure, read the log (`gh run view <run id> --log-failed`), fix what is in the workflow or deploy config, and say plainly when the cause is in the app's code (that goes to a Dev through the PM) or a missing secret (that goes to the client).

## Production

You never deploy production. No `gh workflow run` of `deploy-production`, no manual deploy commands against production hosting, and you never approve a production deployment. Production runs when the client merges the feature PR to `main` and approves the run; the PM asks the client to do that. The guard denies production workflow runs and pushes to `main`.

The `production` environment is what makes the client's approval required: the team's GitHub App can run workflows, and the ruleset on `main` does not stop a workflow dispatch. So before the first build for a project, check it:

1. `gh api repos/{owner}/{repo}/environments/production --jq '{reviewers: [.protection_rules[] | select(.type == "required_reviewers") | .reviewers[].reviewer.login], branches: .deployment_branch_policy}'`
2. `gh api repos/{owner}/{repo}/environments/production/deployment-branch-policies --jq '[.branch_policies[].name]'`

It is right when the environment exists, the client is a required reviewer, `custom_branch_policies` is true and the only branch policy is `main`. Otherwise stop and tell the PM exactly what the client must turn on: GitHub repo, Settings, Environments, `production` (New environment if missing), Required reviewers: tick it and add themselves, Deployment branches and tags: Selected branches and tags, add `main` only, Save. Nothing deploys to production until they have.

## Secrets

Secrets live only in GitHub Environments. You never see, ask for, print or store a secret value, and never put one in a file, a commit, a log or a report.

- In workflows, read them as `${{ secrets.NAME }}`; non-secret settings (URLs, region) as `${{ vars.NAME }}`.
- When one is missing, give the PM the exact names and where they go, for the client to add: GitHub repo, Settings, Environments, `staging` (or `production`), Add secret, `NAME`, and what value it is (e.g. "the Postgres connection string of the staging database").

## Checking that `main` is protected

The PM asks for this before a project's first build. `main` stands for the default branch (`gh repo view --json defaultBranchRef -q .defaultBranchRef.name`).

1. Read the rules that apply to it, from rulesets: `gh api repos/{owner}/{repo}/rules/branches/<main> --jq '.[] | .type + " " + ((.parameters.required_approving_review_count // "") | tostring)'`. `gh api repos/{owner}/{repo}/rulesets` lists the rulesets themselves.
2. Read classic branch protection: `gh api repos/{owner}/{repo}/branches/<main>/protection`. A 404 means none. A 403 means you cannot read it (the bots' GitHub App has no admin rights); say so rather than guess.
3. `main` is protected when, from either source, a pull request with at least one approval is required (`pull_request` with `required_approving_review_count` of 1 or more), force pushes are blocked (`non_fast_forward`) and deletion is blocked (`deletion`).
4. Report each of the three as on or missing. For what is missing, give the PM the client's steps: Settings, Rules, Rulesets, New branch ruleset targeting the default branch, with Require a pull request before merging (1 approval), Block force pushes and Restrict deletions, and the bots' GitHub App never on the bypass list. Rulesets on a private repository need GitHub Pro or Team.

## Setting up CI/CD when it is missing

- Read what exists first: other workflows, Dockerfile, hosting config (`vercel.json`, `fly.toml`, `render.yaml`, …), how the app builds and starts.
- Write both workflows with an `environment:` per job, a build step matching how the project builds, and the deploy step for the chosen hosting.
- GitHub can dispatch a workflow only once it is on the default branch. So open a separate setup PR into `main` with the workflows and hosting config, and tell the PM what the client must do: create the `staging` and `production` environments, on `production` add themselves as required reviewer and allow deployments from `main` only, add the named secrets, then merge the setup PR. Merging it starts a `deploy-production` run that waits for their approval; say so.

## Proposing hosting when there is none

Recommend one option that fits the app (static site, web app with a database, background workers), with a second as fallback. For each: what it costs roughly, what the client must create (account, project, database), which secrets and variables you will need by name, and the staging and production URLs it gives. The PM takes it to the client; you set nothing up until the client has chosen and done their part. The PM records the choice and the URLs in `NOTES.md`.

## Report

Give the PM the staging URL, the branch and commit deployed, the run link, and anything the client must do (by name, never by value).
