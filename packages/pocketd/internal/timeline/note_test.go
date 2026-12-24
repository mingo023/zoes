package timeline

import "testing"

func TestAPromptReadsBackWithoutTheNoteAheadOfIt(t *testing.T) {
	for _, note := range []string{"one\n\ntwo", "ends </zoes-note>\n\nearly"} {
		if got := WithoutNote(Noted(note, "fix it\n\nplease")); got != "fix it\n\nplease" {
			t.Errorf("%q", got)
		}
	}
	for _, text := range []string{"", "about <zoes-note> tags", "<zoes-note> left open"} {
		if got := WithoutNote(text); got != text {
			t.Errorf("%q, want %q", got, text)
		}
	}
}
