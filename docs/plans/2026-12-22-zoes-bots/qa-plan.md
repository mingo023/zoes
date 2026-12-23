# Zoes Bots: QA plan

QA lead, 2026-12-22. Against PRD **draft 4** with every QA rewrite folded in (38 requirements, 162 bulleted criteria with the later amendments), base `7c19cf84` (= `origin/main`, fetched today). Verbs and codes are from `contract.md` (`bottask.*`, `requestId`, `stale`, `Own`, cap `bot.tasks.v2`), which appeared while this was written.

## How it is run

```sh
export TMPDIR=$SCRATCH/qa; mkdir -p "$TMPDIR"; unset POCKETD_SOCK
E=$TMPDIR/evidence            # all logs and captures
R=<worktree root>
# go, cargo, bun are mise shims with no version set
m() { mise x go@1.27.4 rust@1.100.1 bun@1.4.5 -- "$@"; }
```

| Code | Harness | Command |
|---|---|---|
| **U** | Go package tests | `m scripts/go-test-shard.sh unit` → `$E/go.log` |
| **P** | Real pocketd, fake agents | in `packages/pocketd`: `m go test -overlay $TMPDIR/overlay.json -count=1 -timeout 20m ./e2e` → `$E/e2e.log`. Overlay proven on the Board tests (15) and `-run 'Host\|Terminal\|Shell\|Linked'`; the full suite has not been run |
| **G** | Protocol goldens | `m go test ./internal/proto`; `tsc -b && node --test` in `packages/protocol` → `$E/protocol.log` |
| **R** | Rust tests | in `packages/desktop`: `m cargo test --workspace` → `$E/rust.log` |
| **D** | Real app, fixture pocketd | `verify-zoes` `drive.sh`, inside a headless compositor → `$E/<journey>/` |
| **F** | Real app, real pocketd, fake agents, scratch home | `f.sh` below → `$E/night/` |

- **P needs the overlay here.** The harness hard-codes `/tmp`, whose user quota is full (`pocketd.db: disk I/O error (778)`). The overlay swaps `e2e/harness_unix_test.go` for a copy with `tempRoot = "$TMPDIR/h"`; the repo isn't touched.
  `sed 's|^const tempRoot = "/tmp"|const tempRoot = "'"$TMPDIR/h"'"|' e2e/harness_unix_test.go > $TMPDIR/harness_unix_test.go`, then `overlay.json` = `{"Replace":{"<abs>/e2e/harness_unix_test.go":"<TMPDIR>/harness_unix_test.go"}}`.
- **D and F screenshots.** Capture writes no PNG on Linux. Run inside `cage` and shoot with `grim` while the app is served (`--serve` + `ctl`). Output is 1280×720, not 1440×900.
  `env -u DBUS_SESSION_BUS_ADDRESS -u HYPRLAND_INSTANCE_SIGNATURE XDG_RUNTIME_DIR=$TMPDIR/xdg WLR_BACKENDS=headless WLR_LIBINPUT_NO_DEVICES=1 timeout 300 cage -- <script>`
  Dropping the session bus keeps fixture notifications off the owner's desktop. `$TMPDIR/xdg` is mode 700.
- **F** (proven today, up to the empty Bots page): `env -i` with `PATH=$F/bin/fake:/usr/bin:/bin`, `HOME`, `POCKET_HOME`, `POCKETD_SOCK`, `CLAUDE_CONFIG_DIR` under `$F`, `SHELL=/bin/sh`, so no real agent is reachable. `config.json` sets a free port and `restore.resumeAgents:false`; `desktop.json` sets `{"bots":{"enabled":true,"welcomed":true}}`; first line `click #sign-in-skip`. `cage` doesn't exit by itself, hence `timeout`.

`f.sh`, run inside `cage` as `f.sh <root> <run dir with bin/ and a repo under home/code> <lines file>`:

```sh
#!/bin/sh
R=$1 F=$2 app=${APP:-$R/packages/desktop/target/release/pocket-desktop}
mkdir -p $F/pocket $F/out
printf '{"token":"qa","port":%d,"listen":"loopback","restore":{"resumeAgents":false}}' $((45000 + $$ % 4000)) > $F/pocket/config.json
chmod 600 $F/pocket/config.json
printf '{"bots":{"enabled":true,"welcomed":true}}' > $F/pocket/desktop.json
clean() {
  env -i PATH="$F/bin/fake:/usr/bin:/bin" HOME=$F/home POCKET_HOME=$F/pocket POCKETD_SOCK=$F/pocket/pocketd.sock \
    CLAUDE_CONFIG_DIR=$F/home/claude SHELL=/bin/sh POCKETD_RESTORE_SHELL=/bin/sh USER=dev TMPDIR=$F \
    XDG_RUNTIME_DIR="$XDG_RUNTIME_DIR" WAYLAND_DISPLAY="$WAYLAND_DISPLAY" "$@"
}
clean $F/bin/pocketd serve > $F/out/pocketd.log 2>&1 &
p=$!
until [ -S $F/pocket/pocketd.sock ]; do sleep 0.1; done
clean "$app" --capture $F/out --serve $F/ctl.sock > $F/out/desktop.log 2>&1 &
a=$!
until [ -S $F/ctl.sock ]; do sleep 0.2; done
while read -r line; do
  case $line in
    grim\ *) grim $F/out/${line#grim }.png ;;
    *) clean "$app" --ctl $F/ctl.sock "$line" ;;
  esac
done < $3
clean "$app" --ctl $F/ctl.sock quit
wait $a; kill $p; wait $p
```

`$F/bin` holds `pocketd`, `fake/claude` (`./e2e/fakeclaude`) and `fake/codex` (`./e2e/fakecodex`), built with `go build`. For the night test the app is quit and pocketd left running between two app runs, so step 2 splits the script's `kill`.

**Base builds, saved while the tree was still `7c19cf84`** (`$TMPDIR/base/`): `pocket-desktop` (capture), `pocketd`, `fake/`, test name lists, Board captures.

**Evidence** per row: a test row leaves the named test's PASS line in the log above; a journey row leaves `*.png`, `impl-*.layout.json` and (D) `pocketd-frames.jsonl` or (F) a dump of the task list and `git log`. Every PNG cited is opened and read.

Test names are what QA looks for. A differently named test counts if it asserts the row. **A row with neither a test nor a journey in the final build is reported unverified, never passed.** `.0` rows are requirements stated in a section's prose.

## Journeys (D unless marked)

| Id | Fixture state and steps |
|---|---|
| J-list | Two bots, tasks in all six states; filter by bot, project, state; search |
| J-page | One To review task with every section; second task with empty sections |
| J-approve | Approve with a failed and an unchecked criterion; refused (stale) approve; merge |
| J-send | Line note, comment, send back; refused; failing-checks button |
| J-ask | Two open questions, a permission, an expired question |
| J-life | Stop, Close (with unmerged commits), Reopen, Delete |
| J-new | New task sheet: empty, closed and reopened, sent, failed |
| J-chat | Task cards in the bot's chat; sidebar highlight |
| J-bot | New bot, each starter, settings, memory, suggestions |
| J-keys | ↑ ↓ Enter J K A S C `/`, Tab and Escape order (`design.md`); each typed into each text field |
| J-scale | `FIXTURE_TASKS=1000`, one task with 1,000 entries; `bench` |
| J-states | Every cell of R37's table |
| J-offline | Linked machine offline |
| J-optin | Bots off, then on |

`contract.md` §7 gives `fixture.ts`, with every verb and R37 state, to the wire slice. Element ids follow `design.md` "State hooks for QA".

**After the redesign** the status table at the top of `design.md` governs. J-list, J-page, J-new, J-chat, J-bot and their entry steps are provisional while their screens are Draft (Tasks / Bots switch replaces the Tasks row). J-send, J-ask, J-approve's sheet and J-life's recovery are on Final rows.

## UI and motion (charter priority)

The designer judges the look; QA supplies the captures and checks what can be proven. Source: `design.md` "Motion" and its state list.

- **Captures for the designer (D):** every screen and R37 state, light and dark, base-style PNGs by `cage` + `grim` → `$E/ui/`.
- **Design system:** read the diff for colour, size and duration literals in new view code where `theme`, `ui` or a precedent named in `design.md` exists.
- **Motion, by code read:** each `design.md` row uses its named curve and milliseconds, lives in its own view (never `Desktop`), and skips movement under reduce motion.
- **Motion, driven:** trigger each row, then interrupt it (second action, key, scroll); the end state is right and nothing replays on reload or poll. Release `bench` while it runs stays at 5–7 ms p50.
- **Unverified:** smoothness and feel. Stills can't show them.

## Criteria

### A. Tasks open themselves

| Row | How | Test or journey | Evidence |
|---|---|---|---|
| R1.1 | P | `TestAWorkerStartedWithoutATaskHasOneBeforeItsFirstTurn` | log |
| R1.2 | P | `TestASecondWorkerNamingTheTaskIsItsSecondRun` | log |
| R1.3 | P | `TestAScheduleAndAWebhookEachOpenATaskNamingTheAutomation` | log |
| R1.4 | P | `TestABotOpensATaskForItsOwnWorkWithNoWorker` | log |
| R1.5 | P | `TestAPlainAnswerOpensNoTask` | log |
| R1.6 | P | `TestAHandOffWithNoTaskOpensOneForTheSender` | log |
| R1.7 | P | `TestGreetingLookAroundAndTidyUpOpenNoTask` | log |
| R1.8 | P | `TestATicketWakeAndAFiledTicketOpenNoTaskNorDoesTheWokenBotsWorker` | log |
| R1.9 | P | `TestAnOpenRepeatedWithItsRequestIdOpensNothingNew` | log |
| R2.0 | P + D | `TestATaskFromTheOwnerCarriesProjectCriteriaAndFiles`; J-new: bot, description, project, criteria, files; create frame carries all | log, png, frames |
| R2.1 | D | J-new: `drop` a file, listed, removed, dropped again, in the create frame's `fileIds`. System picker: unverified | png, frames |
| R2.2 | P + D | `TestATaskFromTheOwnerIsPlannedOrWorkingAndSurvivesARestart`; J-new | log, png |
| R2.3 | D | J-new: empty can't send (no frame); close, reopen, text kept | frames, layout |
| R2.4 | P | `TestTheFirstTurnHoldsTheDescriptionCriteriaAndFilePaths` (fake `history`) | log |
| R3.1 | P | `TestATaskFromTheListRunsInItsOwnSessionAndItsQuestionLeavesTheChatFree` | log |
| R3.2 | P | `TestACommandNeedingApprovalInATaskSessionAsksOnTheTask` | log |
| R3.3 | P | `TestThreeTasksForAnIdleBotStartTheFirstAndPlanTheRestInOrder` | log |
| R3.4 | P | `TestChatWorkAndSchedulesStartPastTheQueue` | log |
| R3.5 | P + D | `TestPlannedTasksReorderStartNowAndCloseBeforeStarting`; J-list | log, frames |
| R3.6 | P | `TestEveryWayOutOfWorkingStartsTheNextOnce` (table: hand-in, question, failure, stop, close) | log |
| R3.7 | P | `TestAnAnsweredOrSentBackTaskRunsOverTheLimitAndHoldsTheQueue` | log |
| R3.8 | P | `TestPausingStartsNothingAndResumingKeepsTheOrder` | log |
| R3.9 | P | `TestWhilePausedAnAnswerGoesOnAndASendBackWaitsFirstInLine` | log |
| R3.10 | P + D | `TestAnAskFirstBotPlansItsOwnTasksAndStartsMine`; J-list Start button | log, png |
| R4.1 | P | `TestAHandOffPutsTheOtherBotsRunOnTheSameTask` | log |
| R4.2 | P | `TestAHandOffReportLandsOnTheTaskAndGivesTheOwnerBotATurn` | log |
| R4.3 | P | existing hand-off loop test, plus one inside a task | log |

### B. What a task shows

| Row | How | Test or journey | Evidence |
|---|---|---|---|
| R5.0 | D | J-page: section ids appear in the order of R5 (design.md is the source): title; state and request line; latest summary with open points, first image beside or below; checks; what changed; rest of proof; decisions; second opinion; runs; activity; comments | layout, png |
| R5.1 | D | J-page: every section reached with no `agent`/chat open frame | png, frames |
| R5.2 | R + D | `a_section_with_nothing_is_left_out`; J-page empty task, no error ids | log, layout |
| R6.0 | P | `TestATimelineHoldsStartsStepsCommandsFilesAsksHandInsDecisionsAndComments` | log |
| R6.1 | P + D | `TestANewStepReachesAnOpenTaskWithinTwoSeconds`; J-page push knob | log, png |
| R6.2 | P | `TestEveryTimelineEntryNamesItsActor` | log |
| R6.3 | P | `TestARestartKeepsTheTimelineAndItsOrder` | log |
| R6.4 | D | J-scale: count entry ids in layout < 100 | layout |
| R7.0 | P + D | `TestATaskDiffListsFilesWithAddedAndRemovedLines`; a commit the bot makes itself in a project folder is not listed (only its workers' worktrees count); J-page | log, png |
| R7.1 | P | `TestACommitWithNoPullRequestShowsItsFilesCountsAndDiff` | log |
| R7.2 | P + D | `TestTwoWorkersShowTwoBranchesByName`; J-page | log, png |
| R7.3 | P + D | `TestSinceYouSentItBackShowsOnlyLaterCommits`; J-page switch | log, png |
| R7.4 | P | `TestARebasedBranchShowsEverythingAndSaysSo` (also force-push) | log |
| R7.5 | P | `TestARemovedWorktreeStillDiffsFromTheBranch` | log |
| R7.6 | P + D | `TestAGoneBranchKeepsTheCountsSavedAtHandIn`; J-states | log, png |
| R7.7 | P + D | `TestUncommittedEditsAreListedAsUncommitted`; J-page | log, png |
| R7.8 | P + R + D | `TestAPullRequestsNumberStateAndChecksShow` (stub `gh`); `opening_a_pull_request_asks_for_its_url`; J-page. The browser opening: unverified | log, png |
| R8.0 | P | `TestImagesFilesLinksAndOutputAttachToATask` | log |
| R8.1 | P | `TestAWorkersScreenshotFromItsOwnSessionIsOnTheTask` | log |
| R8.2 | D | J-page: inline image, open large, output fixed-width with command | png |
| R8.3 | R + D | `a_saved_proof_is_byte_identical`; J-page: Open and Save send `bottask.file`. System dialog and handler: unverified | log, frames |
| R8.4 | P | `TestASecondRoundsProofLeavesTheFirsts` | log |
| R8.5 | P | `TestProofOutlivesItsWorktree` | log |
| R8.6 | U | `TestProofIsRefusedWithItsReason` (table: too big, missing, login, key, Zoes state, symlink to each) | log |
| R9.0 | P + D | `TestEachCriterionShowsItsStatusHowAndCommit`; J-page | log, png |
| R9.1 | P + D | `TestACriterionNobodyMentionsIsNotChecked`; J-page | log, png |
| R9.2 | P | `TestACheckOlderThanACommitIsOutOfDate` | log |
| R9.3 | P | `TestOnlyAClaudeOrCodexCommandWithTheSameTextAfterTheLastCommitIsSeen` (other text, earlier, other task, ACP → Bot's word) | log |
| R9.4 | D | J-page: label wording and command beside it, no "pass" | png |
| R9.5 | P | `TestAClaudeCommandThatExitsNonZeroIsNotSeenToFinish` (needs fake `exec` with real exit code) | log |
| R9.6 | D | J-page: no score or % with mixed checks | png |
| R10.0 | P + D | `TestTimeWorkedShowsPerTaskAndRun`; J-page | log, png |
| R10.1 | P | `TestTwoACPRunsUsageSumsOnTheTask` (fakeacp 1200 each) | log |
| R10.2 | P | `TestClaudeAndCodexRunsShowExactlyTheUsageReported`. Should: if not built, **failed** | log |
| R10.3 | P + D | `TestARunWithNoUsageSaysNotReportedAndTheTotalSaysSo`; J-page | log, png |

### C. The hand-in

| Row | How | Test or journey | Evidence |
|---|---|---|---|
| R11.0 | P | `TestAHandInKeepsSummaryChecksProofDecisionsAndDoubts` | log |
| R11.1 | P | `TestATaskIsHandingInUntilItsTurnEndsAndKeepsFactsFromTheRestOfIt`; `TestACrashInTheHandingInTurnGoesToReviewWithTheCrashInActivity` | log |
| R11.2 | D | J-page: summary's y is under the title line, above all sections | layout, png |
| R11.3 | P | `TestAHandInWaitingOnCIKeepsItsChecksUpdating` (stub `gh`) | log |
| R11.4 | P | `TestAHandInIsRefusedWhileAnotherRunWorksOrWithNoSummary` | log |
| R11.5 | P + D | `TestZoesGathersBranchCommitsAndFilesAndSaysNoPullRequestFound`; J-page | log, png |
| R11.6 | P | `TestNoBotToolApprovesOrReopens`; `TestNoBotPrincipalMayCallAnOwnerVerb` (iterates the verb registry) | log |
| R12.1 | P | `TestASilentEndIsAskedOncePerRoundThenNeedsYou`; `TestAStoppedRunIsNotAsked` | log |
| R12.2 | P + D | `TestACrashOrFailedStartWithNoHandInThisRoundNeedsYouWithTheErrorAndRetry` (kill → `failed`; a linked computer that dies shows its last copy while away and `failed` once it is back; `--model bogus` → tried again after 5 s, then `start_failed`); J-states | log, png |
| R12.3 | P | `TestAFailedStartIsTriedOnceMoreThenLeftAlone` (also restart, Stop, Close and pause inside the 5 s) | log |
| R12.4 | P | `TestAfterARestartNothingStaysWorkingWithoutARunForAMinute` (runs the restart killed, bot paused or not; R12.5 covers a run that had already ended) | log |
| R12.5 | P + R + D | A paused bot's task whose run ended with no hand-in: stays Working with reason `paused` and is not reminded, past 60 s and across a restart; on resume, asked once (R12.1); a run that fails while paused → Needs you. R and D: the list row and task say "{bot} is paused" in place of the latest step and offer Wake, which resumes the bot. A paused bot with a run still active shows that run's steps, not the paused line | log, png, frames |
| R13.0 | P | `TestAQuietEndClosesWithItsReason` | log |
| R13.1 | P + D | `TestAQuietScheduledRunIsOnlyUnderClosed`; J-list | log, png |
| R13.2 | P | `TestAQuietEndIsRefusedWithSomethingToReview` (table: a worker's commit, its uncommitted edits, PR, proof, question); the bot's own commit in a project folder is not on the task and doesn't block it | log |
| R13.3 | P | `TestAnOwnersTaskCannotEndQuietly` | log |

### D. Your review

| Row | How | Test or journey | Evidence |
|---|---|---|---|
| R14.0 | P + D | `TestTheListFiltersByBotProjectStateAndSearchesTitlesAndDescriptions`, oldest-first/newest-first; J-list | log, png |
| R14.1 | R + D | `one_bots_planned_tasks_read_in_run_order`; J-list move | log, png, frames |
| R14.2 | R + D | `quiet_tasks_show_only_under_closed`; J-list | log, layout |
| R14.3 | R + D | `six_states_group_in_order_across_two_bots`; J-list | log, png |
| R14.4 | R + D | `answering_or_approving_advances_to_the_next_waiting_task`; J-approve | log, png |
| R14.5 | D | J-scale: task row ids < 100 | layout |
| R14.6 | D | J-list from a bot's Tasks: same ids, bot filter set | png |
| R15.0/1 | P | `TestApproveRecordsWhenAndTellsTheNextTurnWithoutStartingOne` | log |
| R15.2 | P + D | `TestApproveLeavesBranchWorktreeAndPullRequestAlone` (refs and `gh` log unchanged); J-approve | log, frames |
| R15.3 | P + D | `TestMergingFromTheTaskApprovesAndMergingOnGitHubDoesNot`; J-approve wording | log, png |
| R15.4 | P + D | `TestADecisionOnAnOldRevisionIsRefused` (table: round, hand-in, state, commit; comment/activity/CI don't); J-approve | log, png |
| R15.5 | P | `TestACommitAfterTheHandInMarksTheTaskChangedAndItsChecksOld` | log |
| R15.6 | D | J-approve: sheet names the failed and unchecked criteria | png |
| R16.0/1 | P + D | `TestASendBackStartsRoundTwoWithCommentNotesAndFailedCriteria`; J-send frame | log, frames |
| R16.2 | P | `TestASentBackTaskKeepsItsBranchWorkerAndWorktree` | log |
| R16.3 | P | `TestAClosedWorkersLeftoverWorktreeTakesTheNewWorkerWithItsUncommittedEdits` | log |
| R16.4 | P | `TestWithWorkerAndWorktreeGoneANewWorktreeOfTheBranchIsMade` | log |
| R16.5 | P | `TestANewWorkerIsToldWhatWasAskedHandedInAndSentBack`, "Continued by a new worker" | log |
| R16.6 | P + D | `TestABranchGoneOrCheckedOutElsewhereCantContinueKeepsTheTextAndRetries` (table); J-send | log, png |
| R16.7 | P | `TestZoesClosesNoWorkerInReviewAndSendBackWorksAfterYouClose` | log |
| R16.8 | P | `TestABotOnlyTaskGoesBackToItsSessionOrANewOne` | log |
| R16.9 | P + D | `TestAnEmptySendBackIsRefused`; J-send button inert | log, frames |
| R16.10 | D | J-send: fills names and links, no frame until Send | png, frames |
| R16.11 | P | `TestFiveSendBacksAllRunWhileTheBotsRetriesStayLimited` | log |
| R16.12 | R + D | `saved_note_drafts_load_back_the_same`; J-send leave and return | log, png |
| R17.0/1 | P | `TestACommentReachesAWorkingBotAtItsNextTurnAndTheAnswerIsOnTheTask` | log |
| R17.2 | P | `TestACommentInReviewGetsAnAnswerAndNewWorkReturnsItToWorking` | log |
| R17.3 | P | `TestACommentApprovesAnswersAndClosesNothing` | log |
| R17.4 | P | `TestCommentsInTheFirstOnesTenSecondsReachTheBotTogether` | log |
| R17.5 | P | `TestACommentSentTwiceIsStoredOnce` | log |
| R18.0 | D | J-ask: questions and permissions with options, answered on the task; an expired one shows what was asked, with nothing to press | png, frames |
| R18.1 | P | `TestAnAnswerOnTheTaskChatOrSessionSettlesAllThree`, for a bot's own run and a worker's | log |
| R18.2 | P + D | `TestOneOfTwoQuestionsAnsweredLeavesNeedsYou` (one from the bot's own run, one from a worker); J-ask | log, png |
| R18.3 | P + D | `TestAnAnsweredOrExpiredQuestionCannotBeAnsweredAgain`, both kinds of run; J-ask | log, png |
| R18.4 | P + T + D | A permission request or question from any run of a bot task, whoever opened the task, waits past 10 minutes and up to 24 hours, then is denied; Activity says it expired the run is failed, not stopped, and the page shows the request as expired and not answerable; a plain chat keeps 10 minutes. A worker whose request expired is failed, "Nobody answered its request within 24 hours", offers Retry, and its bot is told (`TestAWorkerItsExpiredRequestEndedFailedAndItsBotIsToldSo`). The clock is a unit-test clock: end to end, check that the bot's own question and a worker's still answer after 11 minutes and a plain chat's does not; the full 24 hours is the unit test's. Passes with one known gap (contract.md, "Known gaps"): a worker a bot starts on another linked computer than its own still ends a request after 10 minutes, with no "expired" in Activity and no expired request. A bot on a linked computer with its workers there gets the 24 hours | log, png |
| R19.1 | P + D | `TestStopEndsEveryRunAndNeedsYouStopped`; J-life | log, png |
| R19.2 | P + D | `TestCloseFromEveryStateStopsRunsAndKeepsBranchAndWorktree`; J-life asks first | log, png, frames |
| R19.3 | P | `TestReopenReturnsToReviewOnlyWithAHandInThisRound` (table: approved, closed with one, sent back then stopped and closed, ended quietly; the last two give Needs you "Reopened" with Send back and Close) | log |
| R19.4 | P | `TestNoReviewActionRemovesABranchWorktreeOrFile` (snapshot refs and tree around every owner verb) | log |
| R19.5 | P | `TestAStopAfterARequestExpiredAndTheWorkWentOnIsTheOwners`: a Stop after an expiry the agent worked on from leaves Needs you, stopped, not failed | log |
| R20.0 | D | J-page: each run's session and worktree (terminal, changes) open. External editor: unverified | png, frames |
| R20.1 | D | J-page: "Bring into the project" absent, or present and leaves a frame | png, frames |
| R20.2 | D | J-page: opened session id is the run's; "Back to task" and Ctrl+[ give the same task, run and scroll; Back from a worktree returns there too; Cmd+[ on macOS is unverified | layout before/after |
| R21.0 | P | `TestASecondOpinionDefaultsToAnotherAgentAndFindingsHaveFileAndLine` | log |
| R21.1 | P + D | `TestAReviewRunLeavesTheTaskInReview`; J-page | log, png |
| R21.2 | D | J-send: finding becomes a staged note in one press | png |
| R21.3 | P | `TestAReviewRunLeavesTheBranchHeadAndWorktreeStatus` (fake reviewer tries to commit) | log |
| R22.0 | D | J-keys: next, previous, open, approve, send back, comment with no click | png, frames |
| R22.1 | D | J-keys: each shortcut typed into each field changes nothing; key Approve shows the sheet | png, frames |

### E. Hearing from bots

| Row | How | Test or journey | Evidence |
|---|---|---|---|
| R23.1 | R | `notifications_depend_only_on_change_focus_mute_time_and_setting` | log |
| R23.2 | R | `only_needs_you_and_to_review_notify_once_per_change` | log |
| R23.3 | R | `the_first_arrives_at_once_and_the_rest_of_thirty_seconds_as_one` (drops settled ones; none for the focused task) | log |
| R23.4 | R + D | `a_muted_bot_is_silent` (mute is app-side); J-bot toggle | log, layout |
| R24.0 | D | J-chat: card shows title and state, press opens the task | png |
| R24.1 | R + D | `three_runs_make_one_card`; J-chat | log, png |
| R24.2 | D | J-chat: pushed state change redraws the card; question answered on it | png, frames |
| R25.1 | P + R + D | `TestABotsOwnRunAskingOrHandingInMarksItsAttention` (and a worker's); `a_bot_is_highlighted_while_a_task_waits`; J-chat on then off, no number | log, png |

### F. The bot itself

| Row | How | Test or journey | Evidence |
|---|---|---|---|
| R26.0 | D | J-bot: name, look, starter list of six | png |
| R26.1 | D + P | J-bot: type a name, one press, create frame; existing greeting test | png, frames, log |
| R26.2 | P | `TestEachStarterSetsItsPurposeAndASwitchedOffSchedule` | log |
| R26.3 | P | existing bot-draft tests; `verify-draft-acceptance` `check.sh` | log |
| R27.0/1 | P + D | `TestEveryBotSettingSurvivesARestart`, agent change keeps chat, memory, tasks; J-bot | log, frames |
| R27.2 | U | existing guard tests in `internal/bots`, unmodified (`git diff` of `*_test.go`) | log, diff |
| R28.1 | P | `TestADueScheduleAndALocalWebhookOpenATask` | log |
| R28.2 | P | existing proposed-schedule-stays-off test | log |
| R28.3 | P | `TestAFiringIsSkippedAndCountedWhileTheLastTaskIsPlannedWorkingAskingOrStoppedByYou`; closing it, or sending it back and finishing, lets the next firing run | log |
| R28.4 | P | `TestAFiringReplacesAFailedTaskUnlessItHasSomethingToKeep` | log |
| R28.5 | P | `TestATaskInReviewDoesNotBlockTheNextFiring` | log |
| R28.6 | P | `TestAFiringOfABotOnALinkedHostOpensItsTaskThere`; it shows on this computer, and skip and replace go by the last task on that host; an older linked pocketd gets the prompt in Home and no task | log |
| R29.1 | P + D | `TestASuggestionFromASendBackQuotesYouOnTheTaskAndIsInNoPromptUntilAccepted`; J-page | log, png |
| R29.2 | P | `TestTheTurnCarryingFeedbackAsksForASuggestion` | log |
| R29.3 | P | existing memory tests (accept, edit, remove, undo tidy) | log |
| R30.1 | U + P + R | whole suites green; `git diff` shows no weakened assertion | logs, diff |
| R30.2 | P + D | `TestAnAcceptedSuggestionOpensATask` (twice → one); J-bot | log, frames |
| R31.1 | P | `TestALimitOfTwoRunsTwoOfThree` | log |
| R31.2 | P | `TestLoweringTheLimitStopsNothing` | log |

### G. Holding up

| Row | How | Test or journey | Evidence |
|---|---|---|---|
| R32.1 | P | `TestASecondClientSeesEveryChangeWithinTwoSeconds` | log |
| R32.2 | P | `TestARestartKeepsTasksHandInsProofRoundsAndDecisions`; F relaunches the app | log, F dump |
| R32.3 | P + G | `TestAClientWithoutTheCapGetsNoNewMessagesAndUnchangedV1Replies`; existing v1 goldens unmodified. Also old app (built from base) on the new pocketd (F) | log, png |
| R32.4 | D + F | J-states no-cap; new app on a pocketd built from base: no Tasks, chat works. iOS: goldens only | png |
| R32.5 | P | `TestEveryOwnerActionSentTwiceHappensOnce` (table of the nine; also across a restart) | log |
| R32.6 | P | `TestOfTwoDecisionsOnOneRevisionTheFirstCounts` (N callers, one winner, losers told it) | log |
| R33.1 | P | `TestATaskOutlivesItsPrunedSessions` | log |
| R33.2 | P + D | `TestOnlyASettledTaskIsDeletedAndItsBranchStays`; J-life | log, png |
| R33.3 | P | same test: stop pocketd, backdate `sessions.closed_at` 16 days in the scratch `orchestrator.db`, start; a worker run (bot sessions are never pruned); assert `logGone` first, then the task is whole | log |
| R33.4 | P + D | `TestAPrunedRunSaysItsLogIsGone`; J-states | log, png |
| R33.5 | P + D | `TestDeletingABotCountsStopsThenRemovesItsTasksAndKeepsWork`; J-life wording | log, png |
| R34.1 | P | `TestEveryTaskActionWorksOnALinkedHost` (one subtest per action, eleven) | log |
| R34.2 | P + D | `TestAnOfflineHostsTasksStayFromTheLocalCopyAndRefuseActions`, also after a home restart; J-offline "Last updated" | log, png |
| R34.3 | P + D | `TestWhatTheCopyLacksSaysItNeedsThatMachine` (diff, unopened file); J-offline | log, png |
| R34.4 | P | `TestWithinFiveSecondsOfReconnectingTheListIsRealAndUnmarked` (timed from the link, not the drop) | log |
| R34.5 | P | `TestABotsMoveStopsItsTaskWhereItRuns` (off a host, off an offline host, to a host) and `TestABotThatMovesAwayLeavesNothingAtWorkHere`: the running task ends Needs you, stopped, where it ran; an offline host is told once back | log |
| R35.1 | U + P | `TestUpgradingLosesNoBotChatMemoryScheduleOrWorker`, on a database written by the base build | log, row counts |
| R35.2 | P | `TestEndedHomeWorkersBecomeClosedFromBeforeTasksAndNotifyNothing` | log |
| R35.3 | P | `TestUnfinishedHomeWorkersKeepTheirState` | log |
| R35.4 | P | `TestAutomationWorkersStayInHistory` | log |
| R36.1 | gate | Board gate below | gate log |
| R36.2 | P | existing Board and ticket e2e; `TestATaskTouchesNoTicketAndABoardSessionIsNoRun` | log |

### R37, R38

| Row | How | Test or journey | Evidence |
|---|---|---|---|
| R37 Tasks list (7 states) | D | J-states: each state's id present | layout, png |
| R37 Task page (7) | D | J-states | layout, png |
| R37 Send back, Comment, Answer (3) | D | J-states with a refusing fixture; text kept | layout, png |
| R37 Approve … Delete (3) | D | J-states | layout, png |
| R37 New task (3) | D | J-new | layout, png |
| R37 Card in chat (7) | D | J-chat | png |
| R37.1 | D + grep | every screen light and `dark`; added strings have no "Anywhere" or "goal" | png pairs, grep |
| R38.0 | D | Settings row under Experiments, off by default, text names tasks and review | png |
| R38.1 | D + R | J-optin: nothing of a bot listed, announced or opened when off (palette, Activity, tabs, groups, cycling, Inbox, badges, alerts, pending requests); appears without restart, nothing deleted; `off_means_no_bot_notification` | png, log |
| R38.2 | P + D | `TestSchedulesAndQueuesRunWithNoClientShowingBots`; J-optin text | log, png |
| R38.3 | read | first line of the lead's morning note says how to turn Bots on | quote |

## Criteria that couldn't run as written

Sent to the Product designer; all 22 points settled in draft 4.

| Was | Answer |
|---|---|
| R16.12 app restart; R23 delivery; R32.3 old app; R6.4/R14.5 "scrolls"; R26 "under a minute"; R29.1 "can lead to" | My rewrites accepted |
| R10.2 couldn't fail | Claude and Codex usage must equal the fake's; unbuilt = failed |
| R37 "designed state" | Table of screens and states added |
| R8.2, R37, night screenshot (no PNG) | My rewrite **withdrawn** once `cage` + `grim` worked; criteria stand |
| R11.4 self-refusal, R5/R11 order, R3 pause, R15.4 "changed", R17.4 window, R23 batching, R28.3 pile-up, R12.1 Stop, R8.5 folders, R35.2, R33 delete bot, R9 match, idempotency | All settled; the rows above follow draft 4 |

Three follow-ups (crash in the handing-in turn, a schedule after "You stopped it", night step 7) are folded into the current draft 4; see the night test for step 7.

**Will be reported unverified:** notifications arriving and press-to-open on a real desktop; anything on iOS beyond goldens; **everything on macOS**, the app's main platform, and Windows; opening an external editor or browser; system file dialogs and file handlers; real Claude/Codex behaviour (only fakes run); real GitHub; a really remote machine (two local pocketds stand in).

## Risks the PRD misses

| # | Risk | Test that catches it | Must hold |
|---|---|---|---|
| K1 | A bot is not the owner only by convention. A bot session is pocketd's child, not a Terminal, and can read files under Zoes's home | Extend `e2e/redteam`: from a Terminal **and** from a bot's and a worker's shell, call every owner verb over the ops socket and websocket, with every token on disk. Needs fake `exec` | `scope_denied`, task unchanged |
| K2 | A paired device with partial scopes approves tasks or merges. `contract.md` makes every changing verb `Own` | P: each owner verb per scope set | only `Own` changes anything |
| K3 | A bot or worker names another bot's task: hand-in, proof, comment, quiet end | P: table over every bot tool with a foreign task id | refused |
| K4 | Approve arrives while a new hand-in or a comment turn is landing | P: `-race`, 60 rounds of approve vs hand-in | one wins; never Approved on an unseen revision |
| K5 | Send back twice, or send back vs approve, from two clients or two hosts | P: as `drafts_verify_test.go`: N callers, one winner | one round, one worker |
| K6 | Tasks and bots are in two databases, and a send back is several writes (round, delivery, worker) | U: fail the k-th write of each owner action with triggers, as the draft check does | all or nothing; retry works |
| K7 | Restart between: hand-in stored and turn end; send back stored and worker started; inside the 10 s comment window; between queue release and start | P: one restart test per point | nothing lost, nothing sent twice, one run per task |
| K8 | Restart re-asks "please hand in", or recounts "failed twice" | P: restart after the ask and after one failure | once stays once |
| K9 | Two tasks leave Working at once and the next Planned starts twice, or two start over the limit | P: `-count=20` finishing two together | one start per free slot |
| K10 | Request-id dedupe is kept in memory only, or one id reused for another action is swallowed | P: replay after restart; same id, different action | once; the second action is refused, not faked as done |
| K11 | Older pocketd opens a database a newer one migrated (`sqlmigrate` silently accepts a higher version) | P: new, then base build, then new on one home | base build serves chat and sessions; tasks intact after |
| K12 | New app, old linked host (or old home pocketd, new host) | P: linked host running the base build | falls back to v1; new actions off with a reason, never a silent drop |
| K13 | Migration number clashes with `main` by merge time | gate: `git fetch`; compare `migrations/` of both dbs | unique, above 050 / 020 |
| K14 | Upgrade or restart notifies every waiting task at once | R: first snapshot after connect | no notification |
| K15 | Pruning removes a task's goals, comments, proof or baseline commit; `git gc` drops the saved hand-in commit after a rebase | P: prune a To review task, then send back; rebase + `git gc --prune=now` | task works; diff falls back and says so |
| K16 | The owner's checkout takes the branch between the send back and the worker's start; a leftover worktree is mid-rebase or has conflicts | P: both | Needs you with the reason; nothing overwritten |
| K17 | Delete bot or task while its run is mid-hand-in or attaching proof | P: race | no orphan rows or files, no resurrection |
| K18 | A proof link with `file:`, `javascript:` or an app scheme; a file name with `../`; a symlink swapped after the check; huge command output | U: table; D: press the link | http(s) only; copy taken at attach; name sanitised; output capped |
| K19 | A schedule replaces a failed task while you press Retry on it | P: race | one of the two, never both |
| K20 | Notes written on round 1 are sent against round 2 | R + D | marked "Earlier version", not sent silently |
| K22 | A bot moves to another computer mid-queue: Planned tasks are recreated there and closed here | P: move with planned tasks; drop the link mid-move; move back | each task once, none lost |
| K21 | Each new push redraws the window; 66 sessions and many tasks get slow | release `bench`, `FIXTURE_SESSIONS=60 FIXTURE_TASKS=1000`, on base and build | p50 within the 5–7 ms baseline |
| K23 | A reminder turn asks a question, or crashes and is retried, then ends silently: no contract row matches, the task stays Working | U: `Step` over every event sequence up to 4 long, **starting from every state and reason**; no `working` task without an active run lacks a next event | none stranded |
| K24 | A question opened after a hand-in settles to `running`; a permission asked in To review has no row | P: ask after submit; comment turn that asks a permission | ends in To review |
| K25 | Stop during `handing_in` matches two rows; To review offers no Stop for a hung reviewer | P: stop between submit and turn end; stop a second opinion | one stated outcome; the run ends |
| K26 | Stop on a question raised while a hand-in stands drops it to Needs you, with no Approve | U + P: permission from a second opinion, then Stop; answer it while the turn still runs | stays or returns to To review |
| K27 | A sweep or restart inside the 5 s start retry reminds a task that never started | U + P: restart, sweep, Stop inside the window | one retry or none; never a reminder |
| K28 | Every bot page is being redrawn; an existing action (memory, skills, connectors, access, schedules) goes missing | D: list each old page's actions on the saved base build, then find each on the new build | none lost, or named in the report |

## The night test (F)

**Script mode** (`contract.md` §7, being built): a prompt containing `<match>` runs `$HOME/fake-script/<match>` (`put-file`, `exec` with real exit code, `mcp`, `ask`, `await`, `usage`, `say`, `crash`).

`f.sh` covers the app; the poller reads `bottask.list` from the scratch pocketd. Setup: repo `demo` with one commit on `main`, its bare `origin`, stub `gh` (no PR), a PNG at `$HOME/shot.png`. Bots on. Alpha (limit 1), Beta.

| Script | Lines |
|---|---|
| `night-ask` (task A) | `ask Which port?` → after the answer `await never` (stays Working) |
| `night-green` (task B, criteria "tests pass", "docs updated") | `put-file a.txt one`, `exec git add -A && git commit -m one`, `exec true`, attach `shot.png`, hand in with the check on "tests pass" only |
| `night-redo` (task C) | `put-file b.txt two`, commit, hand in |
| `night-fix` (the line note's text) | `put-file c.txt three`, commit, hand in round 2 |
| `night-quiet` (Beta's schedule) | end quietly, "nothing new" |

| # | Step | Expected | Keep |
|---|---|---|---|
| 1 | Create both bots; New task ×3 for Alpha (A, B, C); give Beta a schedule due in 3 minutes, **not yet fired** when the app quits | A starts, B and C Planned in order | `1-planned.png`, layout |
| 2 | Quit the app; poll the scratch pocketd until A asks, B and C are To review and Beta's firing is Closed (≤5 min) | pocketd goes on alone | `2-tasks.json`, `pocketd.log` |
| 3 | Relaunch; open Tasks | Needs you 1 (A), To review 2 (B, C); Beta's run only under Closed | `3-list.png`, `3-closed.png` |
| 4 | Open A; answer "8080" | A → Working; selection moves to B | `4-ask.png`, `4-after.png`, dump |
| 5 | Read B: summary, diff (`a.txt` +1), image opened large, "Zoes saw…" on *tests pass*, *docs updated* Not checked; Approve, confirm | sheet names *docs updated*; B Approved | `5-page.png`, `5-image.png`, `5-sheet.png`, dump |
| 6 | On C press the line gutter, note "night-fix", Add note, Send back | round 2 Working, then To review; "Since you sent it back" shows `c.txt` only; same branch, both commits | `6-note.png`, `6-since.png`, `git log` |
| 7 | Approve C | "nothing waits on you" (A still Working) | `7-empty.png`, dump |
| 8 | Restart pocketd, relaunch | same states, proof opens | `8-after.png`, dump diff |

Also keep: the script files, `desktop.log`, `$E/night/run.sh`.
**If script mode isn't built:** `TestTheNightTest` in e2e, the test itself committing in the worktrees, plus J journeys for the screens. The report then says F was not run.

### Core's scripts for this test

The dry run of 23 December passed all eight steps with these. They are in `$SCRATCH/core` (`T`): copy them, or run them there in a new run directory. They use their own home, port, socket and display.

```sh
T=$SCRATCH/core
FROZEN=hash $T/bins.sh NAME /path/to/pocket-desktop /path/to/pocketd   # stops if the tree isn't FROZEN; with no pocketd path it builds one
nohup setsid $T/dry.sh NAME > $T/NAME.log 2>&1 &   # about 8 minutes; the log ends in "done"
# afterwards
$T/stop.sh        # by recorded pid, never by name: terminals outlive pocketd, and the owner's apps run here
```

`T/NAME/out` keeps the shots, `steps.txt` (every line sent to the app), `failed.txt` (presses that found nothing; must be empty), the `*-tasks.json` dumps, `desktop.log` and `pocketd.log`. `dry.sh` runs, in order:

```sh
for s in night1 night2 extra0 app night3 night5 night6 night7 night8 extra1 extra3 extra6 extra4 extra5 extra7 extra2; do $T/$s.sh; done
```

**How it differs from the table above, and why.** A bot works in its own folder, so its task goes to a worker in a worktree, and the worker's last words name the script the bot runs next. A send back goes straight to that worker. A schedule's prompt starts "You woke on your schedule" and a second opinion's ends "If you find nothing, say so", so those scripts carry these names. Script files, in `$HOME/fake-script`:

| Script | Lines |
|---|---|
| `night-ask` | `await asleep` (made when the app has quit), `ask Which port?`, `await never` |
| `night-green` | `mcp delegate_task` → `night-gwork` |
| `night-gwork` | `put-file a.txt one`, commit, `exec true`, attach `shot.png`, `say Done, night-ghand.` |
| `night-ghand` | hand in, "tests pass" checked with `true`, "docs updated" left out |
| `night-redo` → `night-rwork` → `night-rhand` | the same with `b.txt`; the hand-in is a summary only |
| `night-fix` → `night-fhand` | the worker writes `c.txt` and commits; the bot hands in round 2 |
| `You woke on your schedule` | `mcp bot_task_nothing {"reason":"nothing new"}` |
| `If you find nothing, say so` | `mcp bot_task_findings` with one finding on `b.txt` line 1 |
| `night-pr` → `night-pwork` → `night-phand` | `d.txt` on a branch the fake `gh` has pull request 7 for |

| Script | What it does | Expected | Shots |
|---|---|---|---|
| `night1` | step 1; also New task for a bot with no project, and the wake sheet | A Working, B and C Planned; "No projects available for Beta." with Manage; the sheet names this computer, not "This Mac" | `1-noproject`, `1-wake`, `1-planned` |
| `night2` | step 2 | A Needs you, B and C To review, Beta's run Closed | `2-tasks.json` |
| `extra0` | restarts pocketd with A's question open | one open question, not two | `e0-tasks.json` |
| `night3` | steps 3 and 4 | as the table above | `3-*`, `4-*` |
| `night5` | step 5; also the press on the seen check | Activity opens at that step | `5-*` |
| `night6` | step 6 | as above; `#task-scope-1` shows both files | `6-*` |
| `night7`, `night8` | steps 7 and 8 | the two dumps differ only in A's `workedMs` | `7-*`, `8-*` |
| `extra1` | second opinion by Claude on "Write it down again" | one finding on the diff; the task stays To review | `e1-*` |
| `extra3` | the owner commits on that branch | "Changed since hand-in" by Changes; the finding is out of date | `e3-moved` |
| `extra6` | Codex reviews that branch, and tries to commit | the sheet starts on Codex; its commit asks, and Deny ends it; a second run and finding; the branch's head is the same | `e6-*` |
| `extra4`, `extra5` | Merge and approve against the fake `gh` | `merged` holds a squash of the branch's head; Approved, nothing unmerged | `e4-*`, `e5-*` |
| `extra7` | a hand-in with pull request 8, then the owner closes the worker's session, twice | the branch and Changes stay, Merge is gone and the page says the pull request couldn't be read; Send back brings a worker and Merge back; Approve works with the session closed | `e7-*` |
| `extra2` | `pocketd-fast`: the agent hangs at start, then never reads its prompt, then works | Needs you twice, each with a line in Activity; Retry hands in | `e2-*` |

**When you change a script:** start with `click #bots-switch-0`, since Escape with nothing open leaves the page. Task rows are `#task-row-*-<task id>`; `$T/rows.sh` prints the ids. Every new app start needs `click #sign-in-skip`, which `app.sh` sends. With A Working, Alpha's one slot is taken, so its next task needs `#task-start`. The step's shot is a real frame (`grim`); `impl-<shot>.layout.json` beside it has the ids.

**Not covered:** any real GitHub or model.

## Board gate

Run from the root before every report. Every command but the last block must print nothing.

```sh
export TMPDIR=$SCRATCH/qa; B=$TMPDIR/base
git fetch -q origin
BASE=$(git merge-base origin/main HEAD)                     # 7c19cf84 today
git diff --no-renames --name-only $BASE | grep -i board     # --no-renames: a file moved out of board/ still shows
git status --porcelain -uall | grep -i board                # untracked

P=packages/pocketd I=packages/pocketd/internal
FROZEN="$I/wsserver/botticket.go $I/wsserver/botticket_test.go $I/mcp/tools_tickets.go $I/mcp/tools_tickets_test.go
$I/proto/ticket.go $I/proto/ticket_test.go $I/proto/botticket.go $I/proto/botticket_test.go
$I/botstore/handoffs.go $I/botstore/handoffs_test.go $I/botstore/ticketwakes.go $I/botwake/botwake.go
$I/statedb/migrations/025_bot_tickets.sql $I/statedb/migrations/026_bot_ticket_wakes.sql
$I/statedb/migrations/029_ticket_handoffs.sql $I/bots/rules/tickets.md
$P/e2e/bot_tickets_test.go packages/desktop/crates/agents/src/tickets.rs
packages/desktop/crates/pocket/src/bots/origin.rs
$(git ls-tree -r --name-only $BASE -- $I/proto/testdata/golden | grep ticket)"   # from BASE: a deleted golden still counts
for f in $FROZEN; do git cat-file -e $BASE:$f; done         # catches a mistyped path
git diff --no-renames --name-only $BASE -- $FROZEN
git diff $BASE -- $I/mcp/toolkit.go $I/orchhost/home.go $I/orchhost/orchhost.go   # read: Board, BotProject, WakeBot unchanged
```

No test may disappear (counts hide a deleted ticket test behind new bot tests):

```sh
for p in internal/{board,botwake,wsserver,mcp,botstore,proto,statedb} cmd/pocketd e2e; do
  comm -23 $B/tests-$(basename $p).txt <(cd $P && m go test -list . ./$p | grep ^Test | sort)
done
comm -23 $B/rust-board.txt   <(cd packages/desktop && m cargo test -q -p pocket board:: -- --list | grep ': test$' | sort)
comm -23 $B/rust-tickets.txt <(cd packages/desktop && m cargo test -q -p agents ticket -- --list | grep ': test$' | sort)
```

And they pass:

```sh
(cd $P && m go test -count=1 ./internal/{board,botwake,wsserver,mcp,botstore,proto,statedb} ./cmd/pocketd)
(cd $P && m go test -overlay $TMPDIR/overlay.json -count=1 ./e2e -run 'Ticket|Board|StateDB|Statedb')
(cd packages/desktop && m cargo test -p pocket board:: && m cargo test -p agents ticket)
```

| Baseline at `7c19cf84` | |
|---|---|
| Test names: board / botwake / wsserver / mcp / botstore / proto / statedb / cmd / e2e | 51 / 15 / 387 / 112 / 165 / 103 / 21 / 155 / 452 |
| Ticket, Board and statedb e2e | 15 pass |
| `cargo test -p pocket board::` | 109 pass |
| `cargo test -p agents ticket` | 4 pass |

**Behaviour on screen.** `board.sh` (inside `cage`, `board.sh <root> <out>`), then compare element ids and bounds:

```sh
#!/bin/sh
S=$1/.claude/skills/verify-zoes/scripts
export FIXTURE_BOTS_V2=1 FIXTURE_BOTS=1           # bots filed APP-3, 4, 5
"$S/drive.sh" --serve sessions "$2" > "$2.run.log" 2>&1 &
d=$!
until [ -S "$(cat "$2/ctl.sock" 2>/dev/null)" ]; do sleep 0.3; done
"$S/ctl.sh" "$2" "click #nav-board" "wait 1200" "shot list";      grim "$2/list.png"
"$S/ctl.sh" "$2" "click #ticket-t3" "wait 1200" "shot filed";     grim "$2/filed.png"
"$S/ctl.sh" "$2" quit; wait $d
```

```sh
# layout-norm.py: Board and ticket elements only, scratch paths and entity numbers removed
python3 -I - out/impl-list.layout.json <<'E'
import json, re, sys
for e in json.load(open(sys.argv[1])):
    path = " ".join(map(str, e["path"])).lower()
    if "board" in path or "ticket" in path:
        i = re.sub(r"\S*/verify-zoes\.[^/]+/", "<fx>/", e["id"])
        print(re.sub(r"(view|input)-\d+", r"\1-N", i), *(round(e[k]) for k in "xywh"))
E
```

Two base runs gave identical lines (`list` 51 elements, `filed` 60) in `$B/board-1/*.ids`; PNGs differ run to run (clock), so the final build must match the ids and the PNGs are compared by eye.

`bots/origin.rs` is frozen on the Engineering lead's advice and `contract.md` §7 leaves it out of the desktop slice. A change there needs the Board captures and a note in the report.

## Doctor, 2026-12-22

| Run | Result |
|---|---|
| `doctor.sh` as invoked | exit 0 but **misleading**: `ok bun` with no version; the mise shim fails, so `drive.sh` can't run |
| `m .claude/skills/verify-zoes/scripts/doctor.sh`, after a build existed | **pass**: bun 1.4.5, cargo, fixture, binary with capture and newer than sources; only the expected `POCKETD_SOCK` warning |
| D smoke (`sessions`, `cmd-n`) | pass; PNG via `grim`, `png_error` from capture |
| F smoke (bots on, open Bots) | pass: "No bots yet" from a real scratch pocketd |

No cold build: another session was compiling in this worktree. Once cargo was idle I ran `drive.sh` (which runs `cargo build`) and `cargo test` for `pocket board::` and `agents ticket`, incrementally.

## Decisions

1. Screenshots come from `cage` + `grim`; capture's layout JSON carries the assertions.
2. P runs through a Go overlay rather than a repo change or a shared `/tmp` cleanup. (Engineering uses `bwrap`; either works.)
3. Old/new compatibility is tested against builds made from the base commit, not only a fixture knob.
4. `verify-draft-acceptance`'s method (N callers, a fault at each write) is the model for owner actions.
5. **UI/UX challenge, answered in `design.md`:** keys named; a refused decision closes the sheet, keeps drafts and never advances; offline disables host actions; element-id suffixes listed. Not answered: the next row arriving or leaving while a sheet is open (J-approve checks it).
6. **Order of checking, if time runs short:** Board gate; K1; the loop rows (R1, R5, R7, R8, R11–R19, R32, R33, R35); K4–K7; the night test; then the rest. Anything unreached is reported unverified.

7. **Contract §2 challenge, accepted 2026-12-22:** idle outcome comes from facts; paused send-back starts on resume; only queue tasks count; every state has a schedule rule; one start retry; `stale` before `conflict`. Product: Reopen counts the current round only. Still open with Engineering: K26, K27, Reopen's "standing" hand-in, commit attribution, script lines for a permission and a failed start.
8. **A commit is the owner's unless a run made it.** F1 shows any running turn claims it; asked of Engineering.

## Waiting on

- **Fake-agent script mode** (slice 4, started). R9.5, K1 and the night test need it. Shorter waits are `bottask.Timing`.
- **A tree that builds.** Nothing is checked until then.
- **Harness F** is `contract.md` slice 4, built with Engineering after slices 1–3; `fixture.ts` (D) is slice 0.
