package bottask

import (
	"fmt"
	"strings"

	"pocketd/internal/orch"
	"pocketd/internal/proto"
)

// What bots and workers are told about a task.

const handInHint = "When it is ready for your owner to look at, hand it in with bot_task_submit. Attach proof with bot_task_attach: a screenshot, a file, a link or a command's output."

func (s *Tasks) criteria(v *view) []orch.Criterion {
	if g, err := s.store.Goal(v.GoalID); v.GoalID != "" && err == nil && g != nil {
		return g.Criteria
	}
	return nil
}

// brief is what was asked, with its criteria, files and project.
func (s *Tasks) brief(v *view) string {
	var b strings.Builder
	b.WriteString(v.Request)
	if cs := s.criteria(v); len(cs) > 0 {
		b.WriteString("\n\nIt is done when:\n")
		for _, c := range cs {
			fmt.Fprintf(&b, "- %s %s\n", c.ID, c.Text)
		}
	}
	if len(v.Files) > 0 {
		b.WriteString("\n\nFiles that came with it:\n")
		for _, f := range v.Files {
			fmt.Fprintf(&b, "- %s\n", f.Path)
		}
	}
	if p := s.project(v.Project); p.Path != "" {
		fmt.Fprintf(&b, "\n\nProject: %s (%s)", p.Name, p.Path)
	}
	return b.String()
}

// firstText is a new session's first turn on v. In a later round it also says what came before.
func (s *Tasks) firstText(v *view, back *Comment) string {
	text := fmt.Sprintf("Your owner gave you a task, %s:\n\n%s", v.ID, s.brief(v))
	if h := v.lastHandin(); h != nil {
		text += "\n\nYou handed it in with:\n" + h.Summary
	}
	if back != nil {
		return text + "\n\n" + s.backText(v, back, back.Notes)
	}
	return text + "\n\n" + handInHint
}

func (v *view) lastHandin() *Handin {
	if n := len(v.handins); n > 0 {
		return v.handins[n-1]
	}
	return nil
}

// backText is what the owner sent back, with those of its notes that are for the reader. It opens with orch.SentBack, by
// which the wake that follows repeats it.
func (s *Tasks) backText(v *view, back *Comment, notes []proto.WorkNote) string {
	if back == nil {
		return ""
	}
	var b strings.Builder
	fmt.Fprintf(&b, "%s It is task %s, “%s”.", orch.SentBack, v.ID, v.Title)
	if text := strings.TrimSpace(back.Text); text != "" {
		b.WriteString("\n\n" + text)
	}
	for _, n := range notes {
		fmt.Fprintf(&b, "\n\n%s:%d", n.Path, n.Line)
		if n.Snippet != "" {
			b.WriteString("\n> " + strings.ReplaceAll(n.Snippet, "\n", "\n> "))
		}
		b.WriteString("\n" + n.Text)
	}
	if h := v.lastHandin(); h != nil {
		for i, c := range failed(h.Checks) {
			if i == 0 {
				b.WriteString("\n\nThese didn't pass:")
			}
			b.WriteString("\n- " + c.Text)
		}
	}
	b.WriteString("\n\nKeep the commits already on the branch and add to them. If this should hold next time too, suggest a memory for it (memory_suggest), quoting your owner.")
	return b.String()
}

func failed(checks []proto.WorkCheck) []proto.WorkCheck {
	var out []proto.WorkCheck
	for _, c := range checks {
		if c.Status == proto.WorkCheckFailed {
			out = append(out, c)
		}
	}
	return out
}

// continueText is a new worker's brief where another left off. What was sent back comes last, being what to do now.
func (s *Tasks) continueText(v *view, back *Comment, l *line) string {
	var b strings.Builder
	b.WriteString("You go on with another worker's work, on its branch " + l.branch.Name + ". Its commits stay; edits it didn't commit are yours to keep or finish.\n\nWhat was asked:\n" + s.brief(v))
	if h := v.lastHandin(); h != nil {
		b.WriteString("\n\nWhat was handed in last:\n" + h.Summary)
	}
	if back != nil {
		b.WriteString("\n\n" + s.backText(v, back, l.notes))
	}
	return b.String()
}

func retryText(v *view) string {
	return fmt.Sprintf("Your owner asked you to try task %s, “%s”, again. It stopped with: %s\n\n%s", v.ID, v.Title, v.retried(), handInHint)
}

// retried is the error the round's last failed run ended with.
func (v *view) retried() string {
	if r := v.newest(func(r *Run) bool { return r.State == proto.WorkRunFailed }); r != nil {
		return r.Error
	}
	return "it couldn't go on"
}

func startText(t Task) string {
	return fmt.Sprintf("Your owner said Start to task %s, “%s”. Do it now. %s", t.ID, t.Title, handInHint)
}

func remindText(t Task) string {
	return fmt.Sprintf("Nothing works on your task %s, “%s”, and it wasn't handed in. Hand it in with bot_task_submit and say what was done and what stays open. If it came to nothing your owner needs to see, end it with bot_task_nothing.", t.ID, t.Title)
}

func commentText(t Task, cs []Comment) string {
	var b strings.Builder
	fmt.Fprintf(&b, "Your owner commented on task %s, “%s”. Your answer shows on the task. This decides nothing: the task stays as it is unless you start new work.", t.ID, t.Title)
	for _, c := range cs {
		b.WriteString("\n\n" + c.Text)
	}
	b.WriteString("\n\nIf this should hold next time too, suggest a memory for it (memory_suggest), quoting your owner.")
	return b.String()
}

func reviewText(v *view, b Branch, p place) string {
	return fmt.Sprintf("Review another agent's change, as a second opinion for its owner. Read only: change, commit and push nothing.\n\nWhat was asked:\n%s\n\nThe change is `git diff %s %s`, on branch %s, checked out here. Look for bugs, missing cases and what doesn't match the request, and leave style out. Record each finding with bot_task_findings, with its file and line, then end your turn. If you find nothing, say so.",
		v.Request, forkOf(p, b.Base), p.head, b.Name)
}
