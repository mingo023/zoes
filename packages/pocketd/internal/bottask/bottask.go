// Package bottask is the work bots answer for: each task with its runs, branches, hand-ins and the owner's decisions,
// kept in orchestrator.db beside the delegations it follows. See docs/plans/2026-12-22-zoes-bots/contract.md.
package bottask

import (
	"context"
	"crypto/rand"
	"encoding/hex"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// Task is a row of bot_tasks. Criteria are its goal's.
type Task struct {
	ID, BotID, Title, Request string
	Files                     []proto.WorkFile
	Project                   string // a project id, "" for none
	Origin                    string
	OriginID, OriginName      string // the automation or suggestion
	GoalID                    string
	State, Reason, ReasonText string
	ReasonBranch              string
	Round                     int
	Reminded                  int // the round it was last asked to hand in
	StartFails                int // in a row
	// Standing says the last hand-in stands: nothing was sent back, no worker started and no run committed since.
	Standing     bool
	Skipped      int
	ChangedSince bool
	// QueueOrd is its place among its bot's planned tasks; 0 for one the queue doesn't hold.
	QueueOrd int64
	// Owes is what a step left to do and its key, kept until it is done; see owed.
	Owes                          string
	LastReply                     string
	Decision                      *proto.WorkDecision
	CreatedAt, StateAt, UpdatedAt int64
}

// Open says the task still has work or a decision ahead.
func (t Task) Open() bool {
	return t.State != proto.WorkStateApproved && t.State != proto.WorkStateClosed
}

// Queued says the owner put the task in its bot's queue, which the limit of tasks at once is about.
func (t Task) Queued() bool {
	return t.Origin == proto.WorkOriginOwner || t.Origin == proto.WorkOriginSuggestion
}

// Run is one session's part in a task: for a worker, one delegation of it. A bot's own session has one per round.
type Run struct {
	ID, TaskID         string
	Round              int
	Kind               string
	Actor              string // the bot's id for own and handoff, else the worker's title
	ActorName          string
	Agent              string
	Session            string
	Worker             string // the delegation's id
	BranchID           string
	State              string
	Report, Error      string
	WorkedMs           int64
	Usage              *proto.TurnUsage // nil when none was reported
	LastTurn           int64            // the last turn WorkedMs and Usage count
	Turn               int64            // the turn of a Home chat that named the task
	Told               bool             // the bot knows how this worker ended
	Continued          bool             // it goes on with another worker's branch
	Counted            bool             // how it ended is part of the task's state
	StartedAt, EndedAt int64
}

// Active says the run works; a second opinion is apart from the task's own work, so callers leave its kind out.
func (r Run) Active() bool {
	return r.State == proto.WorkRunStarting || r.State == proto.WorkRunWorking || r.State == proto.WorkRunAsking
}

// deaf says the bot's session for r came up and never took a prompt, so the next one goes to another.
func (r Run) deaf() bool {
	return r.Kind == proto.WorkRunOwn && r.State == proto.WorkRunFailed && r.Session != "" && r.LastTurn == 0
}

// Branch is a branch a worker of the task made. Project is the main checkout, read once Tree is gone.
type Branch struct {
	ID, TaskID, Project, Host, Tree, Name string
	Base                                  string // the commit it started from
	Returned                              string // its head at the last send back
	PR                                    proto.PRRef
}

// Handin is one bot_task_submit. Facts is nil until the turn that made it ends.
type Handin struct {
	ID, TaskID      string
	Round           int
	RunID           string
	Summary         string
	Decisions, Open []string
	Checks          []proto.WorkCheck
	Facts           *Facts
	CreatedAt       int64
}

// Facts is what pocketd saw of the task's branches when it was handed in, for when they are gone.
type Facts struct {
	Branches []proto.WorkBranch `json:"branches"`
}

type Proof struct {
	proto.WorkProof
	TaskID, RunID string
}

// Comment's SentAt is when it reached the bot's queue; 0 for one that waits.
type Comment struct {
	proto.WorkComment
	TaskID string
	SentAt int64
}

type Finding struct {
	proto.WorkFinding
	TaskID, Head string
	CreatedAt    int64
}

// Service is what clients and the rest of pocketd ask of the tasks of this computer's bots. A bot of a linked host is
// not_found here: its requests are forwarded. Errors are *orch.Failure, with orch's codes, proto.CodeStale or
// proto.CodeBotPaused.
type Service interface {
	// List answers bottask.list for the bots r names, or every bot of this computer; its Hosts are left to the caller.
	List(r proto.BotTaskRequest) (proto.WorkList, error)
	Get(ctx context.Context, r proto.BotTaskRequest) (proto.WorkGet, error)
	Changes(ctx context.Context, r proto.BotTaskRequest) (proto.WorkChanges, error)
	Diff(ctx context.Context, r proto.BotTaskRequest) (proto.WorkPatch, error)
	Activity(r proto.BotTaskRequest) (proto.WorkActivity, error)
	Comments(r proto.BotTaskRequest) (proto.WorkComments, error)
	File(r proto.BotTaskRequest) (proto.WorkBlob, error)
	PR(ctx context.Context, r proto.BotTaskRequest) (proto.WorkPR, error)
	// Do runs a verb that changes something, bottask.create to bottask.merge, once per RequestID.
	Do(ctx context.Context, r proto.BotTaskRequest) (proto.WorkDone, error)
	// Attention is needs or review when a task of the bot waits on its owner, else "".
	Attention(botID string) string

	// Turn, Worked and Changed hear orch's Sink.OnTurn and OnWork and Engine.OnChange, and return at once.
	Turn(c orch.TurnChange)
	Worked(session string)
	Changed(c orch.Change)
	// Keep is Engine.Keep: session works for a task its owner isn't done with.
	Keep(session string) bool
	// BotChanged hears a bot was paused, resumed or given another limit.
	BotChanged(botID string)
	// DropBot stops the bot's runs, then removes its tasks with their files; call it before the bot goes.
	DropBot(ctx context.Context, botID string) error
	// Run follows the tasks until ctx ends. It first makes the tasks of the workers from before there were any.
	Run(ctx context.Context)
}

// Host is what a task needs of the running pocketd.
type Host interface {
	// StartSession opens a session of its own for a bot and prompts it, and returns its id. While the one a Key opened
	// is open, that Key opens no other.
	StartSession(ctx context.Context, s Start) (session string, err error)
	// Home is the bot's Home chat, opened when it has none.
	Home(botID string) (session string, err error)
	// SessionOpen says the session still takes prompts.
	SessionOpen(session string) bool
	// CloseSession ends a session StartSession opened.
	CloseSession(session string)
	// ProjectList is this computer's projects.
	ProjectList() []Project
	// PR is the pull request of tree's branch as GitHub last said, or nil.
	PR(ctx context.Context, tree string) *proto.PR
	// PRFiles are the files pull request ref changes, with their patches, read in project.
	PRFiles(ctx context.Context, project string, ref proto.PRRef) ([]proto.ProofFile, error)
	// Prove is what to check before merging the pull request of branch, checked out at tree.
	Prove(ctx context.Context, bot botstore.Bot, tree, branch string) (proto.BotProof, error)
	// Merge squashes ref, whose head must still be commit.
	Merge(ctx context.Context, tree string, ref proto.PRRef, commit string) error
}

// Project is a project of this computer; Path is its main checkout.
type Project struct{ ID, Name, Path string }

// Start is a session of a bot's own to open.
type Start struct {
	Bot    botstore.Bot
	Key    string
	Prompt string
	// Agent is the harness, "" for the bot's own. ReviewOf, for a second opinion, is the commit of Project it reads, in
	// a worktree of its own.
	Agent, Project, ReviewOf string
}

func newID(prefix string) string {
	b := make([]byte, 8)
	rand.Read(b)
	return prefix + hex.EncodeToString(b)
}

func refuse(code, message string) error { return &orch.Failure{Code: code, Message: message} }
