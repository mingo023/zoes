// Package bottask is the work bots answer for. See docs/plans/2026-12-22-zoes-bots/contract.md.
package bottask

import (
	"context"
	"crypto/rand"
	"encoding/hex"

	"pocketd/internal/botstore"
	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

type Task struct {
	ID, BotID, Title, Request string
	Files                     []proto.WorkFile
	ProjectID                 string
	Origin                    string
	OriginID, OriginName      string
	GoalID                    string
	State, Reason, ReasonText string
	ReasonBranch              string
	Round                     int
	RemindedRound             int
	StartFailsInARow          int
	// Standing says the last hand-in stands: nothing was sent back, no worker started and no run committed since.
	Standing     bool
	Skipped      int
	ChangedSince bool
	// 0: the queue doesn't hold it.
	QueueOrd                      int64
	Owes                          string
	LastReply                     string
	Decision                      *proto.WorkDecision
	CreatedAt, StateAt, UpdatedAt int64
}

func (t Task) Open() bool {
	return t.State != proto.WorkStateApproved && t.State != proto.WorkStateClosed
}

func (t Task) Queued() bool {
	return t.Origin == proto.WorkOriginOwner || t.Origin == proto.WorkOriginSuggestion
}

type Run struct {
	ID, TaskID         string
	Round              int
	Kind               string
	Actor              string // the bot's id for own and handoff, else the worker's title
	ActorName          string
	Agent              string
	Session            string
	DelegationID       string
	BranchID           string
	State              string
	Report, Error      string
	WorkedMs           int64
	Usage              *proto.TurnUsage
	LastTurn           int64 // the last turn WorkedMs and Usage count
	Turn               int64 // the turn of a Home chat that named the task
	Told               bool  // the bot knows how this worker ended
	Continued          bool  // it goes on with another worker's branch
	Counted            bool  // how it ended is part of the task's state
	StartedAt, EndedAt int64
}

// A second opinion is apart from the task's own work: callers leave its kind out.
func (r Run) Active() bool {
	return r.State == proto.WorkRunStarting || r.State == proto.WorkRunWorking || r.State == proto.WorkRunAsking
}

// The bot's session for r came up and never took a prompt.
func (r Run) deaf() bool {
	return r.Kind == proto.WorkRunOwn && r.State == proto.WorkRunFailed && r.Session != "" && r.LastTurn == 0
}

// Project is the main checkout, read once Tree is gone.
type Branch struct {
	ID, TaskID, Project, Tree, Name string
	Base                            string
	Returned                        string
	PR                              proto.PRRef
}

// Facts is nil until the turn that made it ends.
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

// A bot of a linked host is not_found here: its requests are forwarded. Errors are *orch.Failure, with orch's codes,
// proto.CodeStale or proto.CodeBotPaused.
type Service interface {
	// Hosts are left to the caller.
	List(r proto.BotTaskRequest) (proto.WorkList, error)
	Get(ctx context.Context, r proto.BotTaskRequest) (proto.WorkGet, error)
	Changes(ctx context.Context, r proto.BotTaskRequest) (proto.WorkChanges, error)
	Diff(ctx context.Context, r proto.BotTaskRequest) (proto.WorkPatch, error)
	Activity(r proto.BotTaskRequest) (proto.WorkActivity, error)
	Comments(r proto.BotTaskRequest) (proto.WorkComments, error)
	File(r proto.BotTaskRequest) (proto.WorkBlob, error)
	PR(ctx context.Context, r proto.BotTaskRequest) (proto.WorkPR, error)
	// Once per RequestID.
	Do(ctx context.Context, r proto.BotTaskRequest) (proto.WorkDone, error)
	// Attention is needs or review when a task of the bot waits on its owner, else "".
	Attention(botID string) string

	// Turn, Worked and Changed return at once.
	Turn(c orch.TurnChange)
	Worked(session string)
	Changed(c orch.Change)
	Keep(session string) bool
	BotChanged(botID string)
	// Call it before the bot goes.
	DropBot(ctx context.Context, botID string) error
	Run(ctx context.Context)
}

type Host interface {
	// While the session a Key opened is open, that Key opens no other.
	StartSession(ctx context.Context, s Start) (session string, err error)
	// Home is the bot's Home chat, opened when it has none.
	Home(botID string) (session string, err error)
	SessionOpen(session string) bool
	CloseSession(session string)
	ProjectList() []Project
	PR(ctx context.Context, tree string) *proto.PR
	PRFiles(ctx context.Context, project string, ref proto.PRRef) ([]proto.ProofFile, error)
	Prove(ctx context.Context, bot botstore.Bot, tree, branch string) (proto.BotProof, error)
	// ref's head must still be commit.
	Merge(ctx context.Context, tree string, ref proto.PRRef, commit string) error
}

type Project struct{ ID, Name, Path string }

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
