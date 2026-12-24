package timeline

import "strings"

const (
	noteStart = "<zoes-note>"
	noteEnd   = "</zoes-note>"
)

// Noted is text with what pocketd tells the agent ahead of it, marked so that WithoutNote finds it.
func Noted(note, text string) string {
	return noteStart + "\n" + strings.ReplaceAll(note, noteEnd, "</ zoes-note>") + "\n" + noteEnd + "\n\n" + text
}

// WithoutNote is a prompt as the agent recorded it, without the note Noted put ahead of it: no one typed that.
func WithoutNote(text string) string {
	if !strings.HasPrefix(text, noteStart) {
		return text
	}
	if _, rest, ok := strings.Cut(text, noteEnd); ok {
		return strings.TrimLeft(rest, "\n")
	}
	return text
}
