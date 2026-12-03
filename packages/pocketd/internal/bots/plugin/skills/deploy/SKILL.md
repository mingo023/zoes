---
name: deploy
description: How DevOps deploys a request to staging with the project's GitHub Actions, sets up deploy-staging and deploy-production when they are missing, and proposes hosting for a project without any. Use for any deploy, CI/CD or hosting work.
---

# Deploy

Deploys run only through the project's GitHub Actions, never from your machine. Two workflows:

- `deploy-staging` (`.github/workflows/deploy-staging.yml`): deploys any branch to staging. Runs on `workflow_dispatch`, uses the GitHub Environment `staging`.
- `deploy-production` (`.github/workflows/deploy-production.yml`): deploys only `main` to production. Runs on `push` to `main`, uses the GitHub Environment `production`, whose protection rules (required reviewer: the client) gate it.

## Deploy a branch to staging

1. Check that `deploy-staging` exists on the default branch (`gh workflow list`). If not, set it up first (below).
2. Run it on the branch the PM names: `gh workflow run deploy-staging.yml --ref <branch>`.
3. Watch it: `gh run list --workflow deploy-staging.yml --branch <branch> --limit 1`, then `gh run watch <run id> --exit-status`.
4. Open the staging URL and check that the request's main screen loads and shows the new work. A green run with a broken site is a failed deploy.
5. On failure, read the log (`gh run view <run id> --log-failed`), fix what is in the workflow or deploy config, and say plainly when the cause is in the app's code (that goes to a Dev through the PM) or a missing secret (that goes to the client).

## Production

You never deploy production. No `gh workflow run` of `deploy-production`, no manual deploy commands against production hosting. Production runs when the client merges the feature PR to `main`; the PM asks the client to do that. The guard denies production workflow runs and pushes to `main`.

## Secrets

Secrets live only in GitHub Environments. You never see, ask for, print or store a secret value, and never put one in a file, a commit, a log or a report.

- In workflows, read them as `${{ secrets.NAME }}`; non-secret settings (URLs, region) as `${{ vars.NAME }}`.
- When one is missing, give the PM the exact names and where they go, for the client to add: GitHub repo, Settings, Environments, `staging` (or `production`), Add secret, `NAME`, and what value it is (e.g. "the Postgres connection string of the staging database").

## Setting up CI/CD when it is missing

- Read what exists first: other workflows, Dockerfile, hosting config (`vercel.json`, `fly.toml`, `render.yaml`, …), how the app builds and starts.
- Write both workflows with an `environment:` per job, a build step matching how the project builds, and the deploy step for the chosen hosting.
- GitHub can dispatch a workflow only once it is on the default branch. So open a separate setup PR into `main` with the workflows and hosting config, and tell the PM what the client must do: create the `staging` and `production` environments, add themselves as required reviewer on `production`, add the named secrets, then merge the setup PR. Merging it starts a `deploy-production` run that waits for their approval; say so.

## Proposing hosting when there is none

Recommend one option that fits the app (static site, web app with a database, background workers), with a second as fallback. For each: what it costs roughly, what the client must create (account, project, database), which secrets and variables you will need by name, and the staging and production URLs it gives. The PM takes it to the client; you set nothing up until the client has chosen and done their part. The PM records the choice and the URLs in `NOTES.md`.

## Report

Give the PM the staging URL, the branch and commit deployed, the run link, and anything the client must do (by name, never by value).
