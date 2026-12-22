package proto

import (
	"io/fs"
	"maps"
	"slices"
	"strings"

	"pocketd/internal/providers"
)

// CapBotTasksV2 gates the bottask.* verbs, bot.starters and the bottask.changed push. See
// docs/plans/2026-12-22-zoes-bots/contract.md.
const CapBotTasksV2 = "bot.tasks.v2"

// CodeStale refuses a change made against a revision the task has moved past.
const CodeStale = "stale"

// The states of a task.
const (
	WorkStatePlanned  = "planned"
	WorkStateWorking  = "working"
	WorkStateNeeds    = "needs"
	WorkStateReview   = "review"
	WorkStateApproved = "approved"
	WorkStateClosed   = "closed"
)

// WorkStates are the states, in the order WorkCounts has them.
var WorkStates = []string{WorkStatePlanned, WorkStateWorking, WorkStateNeeds, WorkStateReview, WorkStateApproved, WorkStateClosed}

// Why a task is in its state; "" in review and approved.
const (
	WorkReasonQueued          = "queued"
	WorkReasonStart           = "start"
	WorkReasonPaused          = "paused"
	WorkReasonRunning         = "running"
	WorkReasonHandingIn       = "handing_in"
	WorkReasonReminded        = "reminded"
	WorkReasonQuestion        = "question"
	WorkReasonPermission      = "permission"
	WorkReasonFailed          = "failed"
	WorkReasonStartFailed     = "start_failed"
	WorkReasonNotHandedIn     = "not_handed_in"
	WorkReasonStopped         = "stopped"
	WorkReasonBranchGone      = "branch_gone"
	WorkReasonBranchElsewhere = "branch_elsewhere"
	WorkReasonReopened        = "reopened"
	WorkReasonOwner           = "owner"
	WorkReasonNothing         = "nothing"
	WorkReasonBefore          = "before"
	WorkReasonReplaced        = "replaced"
)

// What a client may offer on a task, as WorkGet.Actions; WorkDecision.Kind shares some of them.
const (
	WorkActionStart    = "start"
	WorkActionMove     = "move"
	WorkActionApprove  = "approve"
	WorkActionSendback = "sendback"
	WorkActionComment  = "comment"
	WorkActionStop     = "stop"
	WorkActionClose    = "close"
	WorkActionReopen   = "reopen"
	WorkActionDelete   = "delete"
	WorkActionRetry    = "retry"
	WorkActionReview   = "review"
	WorkActionMerge    = "merge"
)

// Who opened a task.
const (
	WorkOriginOwner      = "owner"
	WorkOriginBot        = "bot"
	WorkOriginSchedule   = "schedule"
	WorkOriginWebhook    = "webhook"
	WorkOriginSuggestion = "suggestion"
)

// The kinds and states of a WorkRun.
const (
	WorkRunOwn     = "own"
	WorkRunWorker  = "worker"
	WorkRunHandoff = "handoff"
	WorkRunReview  = "review"

	WorkRunStarting = "starting"
	WorkRunWorking  = "working"
	WorkRunAsking   = "asking"
	WorkRunDone     = "done"
	WorkRunFailed   = "failed"
	WorkRunStopped  = "stopped"
)

// The statuses and sources of a WorkCheck; an unchecked one has no source.
const (
	WorkCheckPassed    = "passed"
	WorkCheckFailed    = "failed"
	WorkCheckUnchecked = "unchecked"

	WorkSourceSeen = "seen"
	WorkSourceWord = "word"
)

// The kinds of WorkProof.
const (
	WorkProofImage  = "image"
	WorkProofFile   = "file"
	WorkProofLink   = "link"
	WorkProofOutput = "output"
)

// The kinds of WorkEvent.
const (
	WorkEventOpened     = "opened"
	WorkEventQueued     = "queued"
	WorkEventStarted    = "started"
	WorkEventStep       = "step"
	WorkEventCommand    = "command"
	WorkEventFile       = "file"
	WorkEventQuestion   = "question"
	WorkEventPermission = "permission"
	WorkEventAnswered   = "answered"
	WorkEventHandedIn   = "handed_in"
	WorkEventSentBack   = "sent_back"
	WorkEventCommented  = "commented"
	WorkEventReported   = "reported"
	WorkEventReminded   = "reminded"
	WorkEventSkipped    = "skipped"
	WorkEventApproved   = "approved"
	WorkEventMerged     = "merged"
	WorkEventStopped    = "stopped"
	WorkEventFailed     = "failed"
	WorkEventClosed     = "closed"
	WorkEventReopened   = "reopened"
	WorkEventCrashed    = "crashed"

	WorkActorOwner  = "owner"
	WorkActorBot    = "bot"
	WorkActorWorker = "worker"
	WorkActorZoes   = "zoes"
)

// The kinds of WorkComment.
const (
	WorkCommentPlain    = "comment"
	WorkCommentSendback = "sendback"
	WorkCommentReply    = "reply"
)

// The scopes of bottask.changes and bottask.diff: everything, or since the last send back.
const (
	WorkScopeAll   = "all"
	WorkScopeRound = "round"
)

// Where a WorkBranch was read from.
const (
	WorkFromTree   = "tree"
	WorkFromBranch = "branch"
	WorkFromPR     = "pr"
	WorkFromSaved  = "saved"
)

// The states of a linked host in WorkList.Hosts.
const (
	WorkHostOnline     = "online"
	WorkHostConnecting = "connecting"
	WorkHostOffline    = "offline"
	WorkHostOutdated   = "outdated"
)

// The sections bottask.changed names.
const (
	WorkSectionList     = "list"
	WorkSectionGet      = "get"
	WorkSectionActivity = "activity"
	WorkSectionComments = "comments"
	WorkSectionChanges  = "changes"
)

const (
	// MaxWorkText bounds a request, comment, send back, note or snippet, in bytes.
	MaxWorkText     = 8000
	MaxWorkCriteria = 20
	MaxWorkFiles    = 20
	MaxWorkNotes    = 100
	// MaxWorkRows is a list page's most and default; MaxWorkPage and DefaultWorkPage are activity's and comments'.
	MaxWorkRows     = 200
	MaxWorkPage     = 100
	DefaultWorkPage = 50
	// MaxWorkPreview bounds WorkRow.Preview, in bytes; MaxWorkChangedFiles a branch's Files.
	MaxWorkPreview      = 512
	MaxWorkChangedFiles = 2000
	MaxTasksAtOnce      = 20
)

// BotTaskRequest is every bottask.* request and bot.starters. It marshals back to the frame it came from, so a
// pocketd forwards it whole to the bot's host. A verb that changes something has a RequestID.
type BotTaskRequest struct {
	Type      string `json:"type"`
	ID        string `json:"id"`
	BotID     string `json:"botId,omitempty"`
	TaskID    string `json:"taskId,omitempty"`
	RequestID string `json:"requestId,omitempty"`

	// bottask.list's. Limit is 0 for the default.
	BotIDs    []string `json:"botIds,omitempty"`
	TaskIDs   []string `json:"taskIds,omitempty"`
	Projects  []string `json:"projects,omitempty"`
	States    []string `json:"states,omitempty"`
	Query     string   `json:"query,omitempty"`
	Cursor    string   `json:"cursor,omitempty"`
	Limit     int      `json:"limit,omitempty"`
	CountOnly bool     `json:"countOnly,omitempty"`
	Unwatch   bool     `json:"unwatch,omitempty"`

	// Round 0 is the current one. Scope is "" for WorkScopeAll.
	Round       int    `json:"round,omitempty"`
	Scope       string `json:"scope,omitempty"`
	BranchID    string `json:"branchId,omitempty"`
	Path        string `json:"path,omitempty"`
	Uncommitted bool   `json:"uncommitted,omitempty"`
	FileID      string `json:"fileId,omitempty"`

	// bottask.create's; SuggestionID is the suggestion it accepts.
	Project      string   `json:"project,omitempty"`
	Text         string   `json:"text,omitempty"`
	Criteria     []string `json:"criteria,omitempty"`
	FileIDs      []string `json:"fileIds,omitempty"`
	SuggestionID string   `json:"suggestionId,omitempty"`

	// Before is bottask.move's, set on every move: "" for last.
	Before   *string `json:"before,omitempty"`
	Revision string  `json:"revision,omitempty"`
	// RunsRevision is bottask.stop and bottask.close's.
	RunsRevision string     `json:"runsRevision,omitempty"`
	Notes        []WorkNote `json:"notes,omitempty"`
	// Agent is bottask.review's harness; Number and ProofRevision are bottask.merge's.
	Agent         string `json:"agent,omitempty"`
	Number        int    `json:"number,omitempty"`
	ProofRevision string `json:"proofRevision,omitempty"`
}

type workDecoder = func(f fields, r *BotTaskRequest) bool

var botTaskVerbs = map[string]workDecoder{
	"bot.starters":     func(fields, *BotTaskRequest) bool { return true },
	"bottask.list":     workList,
	"bottask.get":      func(f fields, r *BotTaskRequest) bool { return workTask(f, r) && workRound(f, r) },
	"bottask.changes":  func(f fields, r *BotTaskRequest) bool { return workTask(f, r) && workRound(f, r) && workScope(f, r) },
	"bottask.diff":     workDiffRef,
	"bottask.activity": workPage,
	"bottask.comments": workPage,
	"bottask.file":     func(f fields, r *BotTaskRequest) bool { return workTask(f, r) && f.text("fileId", &r.FileID) },
	"bottask.pr":       func(f fields, r *BotTaskRequest) bool { return workTask(f, r) && f.text("branchId", &r.BranchID) },

	"bottask.create": workCreate,
	"bottask.start":  workChange,
	"bottask.stop":   workSeenChange,
	"bottask.close":  workSeenChange,
	"bottask.reopen": workChange,
	"bottask.retry":  workChange,
	"bottask.delete": workChange,
	"bottask.move": func(f fields, r *BotTaskRequest) bool {
		r.Before = new(string)
		return workChange(f, r) && f.get("before", r.Before)
	},
	"bottask.approve": func(f fields, r *BotTaskRequest) bool { return workChange(f, r) && f.text("revision", &r.Revision) },
	"bottask.sendback": func(f fields, r *BotTaskRequest) bool {
		return workChange(f, r) && f.text("revision", &r.Revision) && f.optionalString("text", &r.Text) && len(r.Text) <= MaxWorkText &&
			workNotes(f, r) && (strings.TrimSpace(r.Text) != "" || len(r.Notes) > 0)
	},
	"bottask.comment": func(f fields, r *BotTaskRequest) bool {
		return workChange(f, r) && f.get("text", &r.Text) && validWorkText(r.Text)
	},
	"bottask.review": func(f fields, r *BotTaskRequest) bool {
		return workChange(f, r) && f.text("branchId", &r.BranchID) && f.text("agent", &r.Agent) && providers.Get(r.Agent) != nil
	},
	"bottask.merge": func(f fields, r *BotTaskRequest) bool {
		return workChange(f, r) && f.text("revision", &r.Revision) && f.text("branchId", &r.BranchID) &&
			f.integer("number", &r.Number, 1, maxCount) && f.text("proofRevision", &r.ProofRevision)
	},
}

// BotTaskVerbs are the bot.tasks.v2 client verbs, sorted.
func BotTaskVerbs() []string {
	return slices.Sorted(maps.Keys(botTaskVerbs))
}

func botTaskVerb(f fields, m *ClientMessage) (handled, ok bool) {
	decode, handled := botTaskVerbs[m.Type]
	if !handled {
		return false, false
	}
	r := &BotTaskRequest{Type: m.Type, ID: m.ID}
	if !decode(f, r) {
		return true, false
	}
	m.BotTask = r
	return true, true
}

// workStrings reads an optional list of non-empty strings; an empty one is left nil, so the request marshals back to
// what it decodes to.
func workStrings(f fields, key string, dst *[]string) bool {
	if !f.optionalList(key, dst) || slices.Contains(*dst, "") {
		return false
	}
	if len(*dst) == 0 {
		*dst = nil
	}
	return true
}

func validWorkText(text string) bool {
	return strings.TrimSpace(text) != "" && len(text) <= MaxWorkText
}

func workTask(f fields, r *BotTaskRequest) bool {
	return f.text("botId", &r.BotID) && f.text("taskId", &r.TaskID)
}

func workRequestID(f fields, r *BotTaskRequest) bool {
	return f.text("requestId", &r.RequestID) && ValidLocalID(r.RequestID)
}

func workChange(f fields, r *BotTaskRequest) bool { return workTask(f, r) && workRequestID(f, r) }

// workSeenChange takes the revision the owner was looking at, if they sent one.
func workSeenChange(f fields, r *BotTaskRequest) bool {
	return workChange(f, r) && f.optionalString("revision", &r.Revision) && f.optionalString("runsRevision", &r.RunsRevision)
}

func workRound(f fields, r *BotTaskRequest) bool {
	return f.optionalInt("round", &r.Round, 0, maxCount)
}

func workScope(f fields, r *BotTaskRequest) bool {
	return f.optionalString("scope", &r.Scope) && (r.Scope == "" || r.Scope == WorkScopeAll || r.Scope == WorkScopeRound)
}

func workCursor(f fields, r *BotTaskRequest, most int) bool {
	return f.optionalString("cursor", &r.Cursor) && len(r.Cursor) <= 512 && f.optionalInt("limit", &r.Limit, 1, most)
}

func workPage(f fields, r *BotTaskRequest) bool {
	return workTask(f, r) && workCursor(f, r, MaxWorkPage)
}

func workList(f fields, r *BotTaskRequest) bool {
	return workStrings(f, "botIds", &r.BotIDs) && workStrings(f, "taskIds", &r.TaskIDs) && workStrings(f, "projects", &r.Projects) &&
		workStrings(f, "states", &r.States) && !slices.ContainsFunc(r.States, func(s string) bool { return !slices.Contains(WorkStates, s) }) &&
		f.optionalString("query", &r.Query) && workCursor(f, r, MaxWorkRows) &&
		f.optionalBool("countOnly", &r.CountOnly) && f.optionalBool("unwatch", &r.Unwatch)
}

func workDiffRef(f fields, r *BotTaskRequest) bool {
	return workTask(f, r) && f.text("branchId", &r.BranchID) && f.text("path", &r.Path) && fs.ValidPath(r.Path) && r.Path != "." &&
		workScope(f, r) && f.optionalBool("uncommitted", &r.Uncommitted)
}

func workCreate(f fields, r *BotTaskRequest) bool {
	return f.text("botId", &r.BotID) && workRequestID(f, r) && f.optionalString("project", &r.Project) &&
		f.get("text", &r.Text) && validWorkText(r.Text) &&
		workStrings(f, "criteria", &r.Criteria) && len(r.Criteria) <= MaxWorkCriteria &&
		!slices.ContainsFunc(r.Criteria, func(c string) bool { return !validWorkText(c) }) &&
		workStrings(f, "fileIds", &r.FileIDs) && len(r.FileIDs) <= MaxWorkFiles && distinct(r.FileIDs) &&
		!slices.ContainsFunc(r.FileIDs, func(id string) bool { return !ValidLocalID(id) }) &&
		f.optionalString("suggestionId", &r.SuggestionID)
}

func workNotes(f fields, r *BotTaskRequest) bool {
	if !f.has("notes") {
		return true
	}
	if !f.get("notes", &r.Notes) || len(r.Notes) > MaxWorkNotes {
		return false
	}
	if len(r.Notes) == 0 {
		r.Notes = nil
	}
	return !slices.ContainsFunc(r.Notes, func(n WorkNote) bool {
		return n.BranchID == "" || n.Path == "" || n.Line < 1 || n.Side != "old" && n.Side != "new" ||
			len(n.Snippet) > MaxWorkText || !validWorkText(n.Text)
	})
}

// WorkNote is a comment on one line of a task's diff.
type WorkNote struct {
	BranchID string `json:"branchId"`
	Path     string `json:"path"`
	Side     string `json:"side"` // old new
	Line     int    `json:"line"`
	Head     string `json:"head"`
	Snippet  string `json:"snippet"`
	Text     string `json:"text"`
}

// WorkRow is a task in the list. Project is its project as a bot's projects have it. Host is the linked host its bot
// runs on, "" for this computer; Copy says the row is what that host last said.
type WorkRow struct {
	BotID        string     `json:"botId"`
	TaskID       string     `json:"taskId"`
	Title        string     `json:"title"`
	State        string     `json:"state"`
	Reason       string     `json:"reason"`
	ReasonText   string     `json:"reasonText"`
	ReasonBranch string     `json:"reasonBranch"`
	StateAt      int64      `json:"stateAt"`
	CreatedAt    int64      `json:"createdAt"`
	Origin       string     `json:"origin"`
	OriginName   string     `json:"originName"`
	Project      string     `json:"project"`
	ProjectName  string     `json:"projectName"`
	Round        int        `json:"round"`
	Preview      string     `json:"preview"`
	Queue        *WorkQueue `json:"queue,omitempty"`
	// ChangedSince says a commit from no run landed after the hand-in; Quiet that it ended having found nothing.
	ChangedSince bool   `json:"changedSince"`
	Quiet        bool   `json:"quiet"`
	Host         string `json:"host"`
	Copy         bool   `json:"copy"`
}

// WorkQueue is a planned task's place in its bot's queue, from 1.
type WorkQueue struct {
	Position int `json:"position"`
	Of       int `json:"of"`
}

type WorkCounts struct {
	Planned  int `json:"planned"`
	Working  int `json:"working"`
	Needs    int `json:"needs"`
	Review   int `json:"review"`
	Approved int `json:"approved"`
	Closed   int `json:"closed"`
}

// Add counts one more task in state.
func (c *WorkCounts) Add(state string) {
	switch state {
	case WorkStatePlanned:
		c.Planned++
	case WorkStateWorking:
		c.Working++
	case WorkStateNeeds:
		c.Needs++
	case WorkStateReview:
		c.Review++
	case WorkStateApproved:
		c.Approved++
	case WorkStateClosed:
		c.Closed++
	}
}

// WorkHost is a linked host with bots; UpdatedAt is when it last answered, unix ms, 0 when it never has.
type WorkHost struct {
	Host      string `json:"host"`
	Name      string `json:"name"`
	State     string `json:"state"`
	UpdatedAt int64  `json:"updatedAt"`
}

// WorkList answers bottask.list: a page of rows in the list's order (none for countOnly), and the counts of every
// state. Cursor is "" on the last page.
type WorkList struct {
	Type   string     `json:"type"`
	ID     string     `json:"id"`
	Rows   []WorkRow  `json:"rows"`
	Counts WorkCounts `json:"counts"`
	Hosts  []WorkHost `json:"hosts"`
	Cursor string     `json:"cursor"`
}

func NewWorkList(id string, rows []WorkRow, counts WorkCounts, hosts []WorkHost, cursor string) WorkList {
	return WorkList{"bottask.list", id, orEmpty(rows), counts, orEmpty(hosts), cursor}
}

type WorkCriterion struct {
	ID   string `json:"id"`
	Text string `json:"text"`
}

// WorkFile is a file the request came with, kept at Path on the bot's computer.
type WorkFile struct {
	FileID string `json:"fileId"`
	Name   string `json:"name"`
	Path   string `json:"path"`
}

// WorkBrief is what was asked.
type WorkBrief struct {
	Text     string          `json:"text"`
	Criteria []WorkCriterion `json:"criteria"`
	Files    []WorkFile      `json:"files"`
}

type WorkRound struct {
	Round    int    `json:"round"`
	HandinID string `json:"handinId"`
	At       int64  `json:"at"`
	By       string `json:"by"`
}

// WorkCheck is a criterion's result, or a check the bot added. Source is "" for an unchecked one.
type WorkCheck struct {
	Criterion string `json:"criterion"`
	Text      string `json:"text"`
	Status    string `json:"status"`
	How       string `json:"how,omitempty"`
	Command   string `json:"command,omitempty"`
	Commit    string `json:"commit,omitempty"`
	Outdated  bool   `json:"outdated,omitempty"`
	Source    string `json:"source"`
	RunID     string `json:"runId,omitempty"`
	ItemID    string `json:"itemId,omitempty"`
}

type WorkHandin struct {
	ID        string   `json:"id"`
	Round     int      `json:"round"`
	At        int64    `json:"at"`
	By        string   `json:"by"`
	Summary   string   `json:"summary"`
	Decisions []string `json:"decisions"`
	Open      []string `json:"open"`
	// ClaimedPR says the summary speaks of a pull request.
	ClaimedPR bool        `json:"claimedPr"`
	Checks    []WorkCheck `json:"checks"`
}

// WorkProof is one piece of proof: FileID for an image or file, URL for a link, Command and Output for output.
type WorkProof struct {
	ID      string `json:"id"`
	Round   int    `json:"round"`
	Kind    string `json:"kind"`
	Caption string `json:"caption"`
	Name    string `json:"name,omitempty"`
	Size    int64  `json:"size,omitempty"`
	FileID  string `json:"fileId,omitempty"`
	URL     string `json:"url,omitempty"`
	Command string `json:"command,omitempty"`
	Output  string `json:"output,omitempty"`
	By      string `json:"by"`
	At      int64  `json:"at"`
}

// WorkOpenAsk points at a session's open question or permission, answered with permission.resolve.
type WorkOpenAsk struct {
	RequestID string `json:"requestId"`
	AgentID   string `json:"agentId"`
	Actor     string `json:"actor"`
	Kind      string `json:"kind"` // question permission
	At        int64  `json:"at"`
}

// WorkRun is one session's part in a task. Usage is nil when its agent reported none; EndedAt is 0 while it runs.
type WorkRun struct {
	ID          string     `json:"id"`
	Kind        string     `json:"kind"`
	Actor       string     `json:"actor"` // the bot's id, "" for a worker or review
	Name        string     `json:"name"`
	Agent       string     `json:"agent"`
	State       string     `json:"state"`
	Round       int        `json:"round"`
	SessionID   string     `json:"sessionId"`
	SessionOpen bool       `json:"sessionOpen"`
	Tree        string     `json:"tree"`
	TreeOpen    bool       `json:"treeOpen"`
	Branch      string     `json:"branch"`
	WorkerID    string     `json:"workerId"`
	StartedAt   int64      `json:"startedAt"`
	EndedAt     int64      `json:"endedAt"`
	WorkedMs    int64      `json:"workedMs"`
	Usage       *TurnUsage `json:"usage,omitempty"`
	Report      string     `json:"report"`
	Error       string     `json:"error"`
	Continued   bool       `json:"continued"`
	LogGone     bool       `json:"logGone"`
}

// WorkTotals sums a task's runs. Reported is how many of Runs have a usage; Usage is nil when none has.
type WorkTotals struct {
	WorkedMs int64      `json:"workedMs"`
	Usage    *TurnUsage `json:"usage,omitempty"`
	Reported int        `json:"reported"`
	Runs     int        `json:"runs"`
}

// WorkFinding is one thing a second opinion found.
type WorkFinding struct {
	ID       string `json:"id"`
	RunID    string `json:"runId"`
	Agent    string `json:"agent"`
	BranchID string `json:"branchId"`
	Path     string `json:"path"`
	Line     int    `json:"line"`
	Side     string `json:"side"`
	Text     string `json:"text"`
	Outdated bool   `json:"outdated"`
}

// WorkMemory is a memory draft the bot suggested from the owner's words on this task; ID is the draft's.
type WorkMemory struct {
	ID      string `json:"id"`
	Quote   string `json:"quote"`
	Text    string `json:"text"`
	Project string `json:"project"`
}

type WorkLatest struct {
	Text string `json:"text"`
	At   int64  `json:"at"`
}

// WorkDecision is the owner's last: approve, sendback, merge, close, reopen or stop.
type WorkDecision struct {
	Kind  string `json:"kind"`
	Round int    `json:"round"`
	At    int64  `json:"at"`
}

// WorkGet answers bottask.get.
type WorkGet struct {
	Type         string        `json:"type"`
	ID           string        `json:"id"`
	BotID        string        `json:"botId"`
	TaskID       string        `json:"taskId"`
	Row          WorkRow       `json:"row"`
	Request      WorkBrief     `json:"request"`
	Revision     string        `json:"revision"`
	RunsRevision string        `json:"runsRevision"`
	Rounds       []WorkRound   `json:"rounds"`
	Handin       *WorkHandin   `json:"handin,omitempty"`
	Proof        []WorkProof   `json:"proof"`
	Asks         []WorkOpenAsk `json:"asks,omitempty"`
	Runs         []WorkRun     `json:"runs"`
	Totals       WorkTotals    `json:"totals"`
	Findings     []WorkFinding `json:"findings,omitempty"`
	Memory       []WorkMemory  `json:"memory,omitempty"`
	Latest       *WorkLatest   `json:"latest,omitempty"`
	// LastReply is what the bot last said when it didn't hand in; Skipped how many firings this task held back.
	LastReply    string        `json:"lastReply"`
	Skipped      int           `json:"skipped"`
	Decision     *WorkDecision `json:"decision,omitempty"`
	CommentCount int           `json:"commentCount"`
	// Unmerged is how many commits of its branches are in no base and no merged pull request.
	Unmerged int `json:"unmerged"`
	// UnmergedBranches is Unmerged by branch, those with none left out.
	UnmergedBranches []WorkUnmerged `json:"unmergedBranches"`
	Actions          []string       `json:"actions"`
	Copy             bool           `json:"copy"`
	UpdatedAt        int64          `json:"updatedAt"`
}

type WorkUnmerged struct {
	Branch   string `json:"branch"`
	Unmerged int    `json:"unmerged"`
}

func NewWorkGet(id string, g WorkGet) WorkGet {
	g.Type, g.ID, g.BotID, g.TaskID = "bottask.get", id, g.Row.BotID, g.Row.TaskID
	g.Request.Criteria, g.Request.Files = orEmpty(g.Request.Criteria), orEmpty(g.Request.Files)
	g.Rounds, g.Proof, g.Runs, g.Actions = orEmpty(g.Rounds), orEmpty(g.Proof), orEmpty(g.Runs), orEmpty(g.Actions)
	g.UnmergedBranches = orEmpty(g.UnmergedBranches)
	if g.Handin != nil {
		h := *g.Handin
		h.Decisions, h.Open, h.Checks = orEmpty(h.Decisions), orEmpty(h.Open), orEmpty(h.Checks)
		g.Handin = &h
	}
	return g
}

// WorkFileChange is a file a branch changed; Status is git's letter.
type WorkFileChange struct {
	Path    string `json:"path"`
	Status  string `json:"status"`
	Added   int    `json:"added"`
	Removed int    `json:"removed"`
}

type WorkDirtyFile struct {
	Path   string `json:"path"`
	Status string `json:"status"`
}

// WorkPRState is a branch's pull request. Problem is as BotProof's.
type WorkPRState struct {
	Repo    string     `json:"repo"`
	Number  int        `json:"number"`
	URL     string     `json:"url"`
	State   string     `json:"state"`
	Draft   bool       `json:"draft"`
	Runs    []CheckRun `json:"runs"`
	Problem string     `json:"problem"`
}

// WorkBranch is one branch's changes. A commit's At is unix seconds, as git.log's. More says Files was cut at
// MaxWorkChangedFiles.
type WorkBranch struct {
	ID          string           `json:"id"`
	Branch      string           `json:"branch"`
	Base        string           `json:"base"`
	Head        string           `json:"head"`
	Source      string           `json:"source"`
	Commits     []LogCommit      `json:"commits"`
	Files       []WorkFileChange `json:"files"`
	Uncommitted []WorkDirtyFile  `json:"uncommitted"`
	PR          *WorkPRState     `json:"pr,omitempty"`
	More        bool             `json:"more,omitempty"`
}

// WorkChanges answers bottask.changes. Rewritten says the send back point is gone from the branch, so everything is
// shown; NoPR that the hand-in speaks of a pull request and there is none.
type WorkChanges struct {
	Type      string       `json:"type"`
	ID        string       `json:"id"`
	BotID     string       `json:"botId"`
	TaskID    string       `json:"taskId"`
	Scope     string       `json:"scope"`
	Rewritten bool         `json:"rewritten"`
	Added     int          `json:"added"`
	Removed   int          `json:"removed"`
	Branches  []WorkBranch `json:"branches"`
	NoPR      bool         `json:"noPr"`
	Copy      bool         `json:"copy"`
}

func NewWorkChanges(id string, c WorkChanges) WorkChanges {
	c.Type, c.ID = "bottask.changes", id
	if c.Scope == "" {
		c.Scope = WorkScopeAll
	}
	c.Branches = slices.Clone(orEmpty(c.Branches))
	for i := range c.Branches {
		b := &c.Branches[i]
		b.Commits, b.Files, b.Uncommitted = slices.Clone(orEmpty(b.Commits)), orEmpty(b.Files), orEmpty(b.Uncommitted)
		for n := range b.Commits {
			b.Commits[n].Parents = orEmpty(b.Commits[n].Parents)
		}
		if b.PR != nil {
			pr := *b.PR
			pr.Runs = orEmpty(pr.Runs)
			b.PR = &pr
		}
	}
	return c
}

// WorkPatch answers bottask.diff with one file's diff.
type WorkPatch struct {
	Type     string  `json:"type"`
	ID       string  `json:"id"`
	BotID    string  `json:"botId"`
	TaskID   string  `json:"taskId"`
	BranchID string  `json:"branchId"`
	Diff     GitDiff `json:"diff"`
}

func NewWorkPatch(id, botID, taskID, branchID string, diff GitDiff) WorkPatch {
	diff.ID = id
	return WorkPatch{"bottask.diff", id, botID, taskID, branchID, NewGitDiff(diff)}
}

type WorkActor struct {
	Kind string `json:"kind"`
	Name string `json:"name"`
}

// WorkEvent is one thing in a task's activity; At is unix ms.
type WorkEvent struct {
	ID        string    `json:"id"`
	At        int64     `json:"at"`
	Kind      string    `json:"kind"`
	Actor     WorkActor `json:"actor"`
	RunID     string    `json:"runId"`
	Round     int       `json:"round"`
	Text      string    `json:"text"`
	File      string    `json:"file"`
	Result    string    `json:"result"`
	RequestID string    `json:"requestId"`
}

// WorkActivity answers bottask.activity: a page of events, newest first.
type WorkActivity struct {
	Type   string      `json:"type"`
	ID     string      `json:"id"`
	BotID  string      `json:"botId"`
	TaskID string      `json:"taskId"`
	Cursor string      `json:"cursor"`
	Events []WorkEvent `json:"events"`
}

func NewWorkActivity(id, botID, taskID string, events []WorkEvent, cursor string) WorkActivity {
	return WorkActivity{"bottask.activity", id, botID, taskID, cursor, orEmpty(events)}
}

// WorkComment is a comment, send back or reply. Author is "owner" or a bot's id.
type WorkComment struct {
	ID     string     `json:"id"`
	Round  int        `json:"round"`
	Kind   string     `json:"kind"`
	Author string     `json:"author"`
	Name   string     `json:"name"`
	At     int64      `json:"at"`
	Text   string     `json:"text"`
	Notes  []WorkNote `json:"notes,omitempty"`
}

// WorkComments answers bottask.comments: a page of comments, newest first.
type WorkComments struct {
	Type     string        `json:"type"`
	ID       string        `json:"id"`
	BotID    string        `json:"botId"`
	TaskID   string        `json:"taskId"`
	Cursor   string        `json:"cursor"`
	Comments []WorkComment `json:"comments"`
}

func NewWorkComments(id, botID, taskID string, comments []WorkComment, cursor string) WorkComments {
	return WorkComments{"bottask.comments", id, botID, taskID, cursor, orEmpty(comments)}
}

// WorkBlob answers bottask.file with a proof or request file.
type WorkBlob struct {
	Type   string `json:"type"`
	ID     string `json:"id"`
	BotID  string `json:"botId"`
	TaskID string `json:"taskId"`
	FileID string `json:"fileId"`
	Name   string `json:"name"`
	Data   []byte `json:"data"`
}

func NewWorkBlob(id, botID, taskID, fileID, name string, data []byte) WorkBlob {
	return WorkBlob{"bottask.file", id, botID, taskID, fileID, name, orEmpty(data)}
}

// WorkPR answers bottask.pr with what to check before merging a branch's pull request.
type WorkPR struct {
	Type     string   `json:"type"`
	ID       string   `json:"id"`
	BotID    string   `json:"botId"`
	TaskID   string   `json:"taskId"`
	BranchID string   `json:"branchId"`
	Proof    BotProof `json:"proof"`
}

func NewWorkPR(id, botID, taskID, branchID string, proof BotProof) WorkPR {
	return WorkPR{"bottask.pr", id, botID, taskID, branchID, NewBotProof(id, botID, taskID, proof)}
}

// BotStarter is a ready-made purpose for a new bot, as bot.create's starter names it.
type BotStarter struct {
	Key      string `json:"key"`
	Name     string `json:"name"`
	Purpose  string `json:"purpose"`
	Schedule string `json:"schedule,omitempty"`
}

type BotStarters struct {
	Type     string       `json:"type"`
	ID       string       `json:"id"`
	Starters []BotStarter `json:"starters"`
}

func NewBotStarters(id string, starters []BotStarter) BotStarters {
	return BotStarters{"bot.starters", id, orEmpty(starters)}
}

// WorkDone answers every verb that changes something. Row is nil after a delete.
type WorkDone struct {
	Type   string   `json:"type"`
	ID     string   `json:"id"`
	BotID  string   `json:"botId"`
	TaskID string   `json:"taskId"`
	Row    *WorkRow `json:"row,omitempty"`
}

func NewWorkDone(id, botID, taskID string, row *WorkRow) WorkDone {
	return WorkDone{"bottask.done", id, botID, taskID, row}
}

// WorkChanged tells a watching client what to read again; an empty BotID or TaskID means everything.
type WorkChanged struct {
	Type     string   `json:"type"`
	BotID    string   `json:"botId"`
	TaskID   string   `json:"taskId"`
	Sections []string `json:"sections"`
}

func NewWorkChanged(botID, taskID string, sections []string) WorkChanged {
	return WorkChanged{"bottask.changed", botID, taskID, orEmpty(sections)}
}
