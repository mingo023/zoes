# Bots: to consider after the production release

Things Tony chose not to build now. Each is a known gap, kept here so it is weighed again later; none is planned.

## A cap on hand-off chains (deferred 2026-12-06)

Bots follow Orca: any bot hands work to any bot, with no cap on how many times a job is passed along. Orca records
a request's depth but refuses nothing; on Tony's machine one tiniproxy chain reached depth 8 (PM, Tech Lead, QA,
questions back up, and on). The risk is a loop (Tech Lead and QA handing a job back and forth), each hop waking a bot
and spending tokens until someone notices.

If loops show up: refuse a hand-off past a depth (Phase 1 had 5, which would have stopped Tony's real chains, so pick
it from real data), refuse a hand-off back to a bot already in the job's chain, and raise "Needs you" on a refusal.
The depth is already carried on each request.

## Isolating bot runs (deferred 2026-12-06)

Bots run as the owner with the guard hook as a speed bump, as Orca's Claude bots do. See
`2026-12-06-bot-isolation-options.md` for the gaps, the options and when to revisit.

## A Playwright connector for the template's QA bot

Bot runs use `--strict-mcp-config`, so they no longer see the owner's own MCP servers (such as Playwright). The QA
bot that needs a browser gets it back through a connector.
