package automation

import (
	"strings"

	"pocketd/internal/proto"
)

// quietWord opens the reply of a run that found nothing to report.
const quietWord = "Quiet"

// QuietAsk is what a wake that reports only when it found something is told besides its prompt.
const QuietAsk = "Report only if you found something. If you found nothing, reply with one line that starts with “" + quietWord + ":” and says why, and nothing else."

// TaskAsk is what a run of a bot's automation is told of the task it is.
const TaskAsk = "This run is a task your owner reviews. Hand it in with bot_task_submit; if it came to nothing they need to see, end it with bot_task_nothing."

// Prompt is what a run of a is told: its prompt, for a bot's how to end its task, and for a wake that reports only
// when it found something, how to say it found nothing.
func Prompt(a proto.Automation) string {
	text := a.Prompt
	if a.BotID != "" {
		text += "\n\n" + TaskAsk
	}
	if a.OnlyWhenFound {
		text += "\n\n" + QuietAsk
	}
	return text
}

// Quiet is whether a run's last reply says it found nothing, and the reason it gives.
func Quiet(reply string) (bool, string) {
	reply = strings.TrimSpace(reply)
	if len(reply) < len(quietWord) || !strings.EqualFold(reply[:len(quietWord)], quietWord) {
		return false, ""
	}
	rest := reply[len(quietWord):]
	if rest != "" && rest[0] != ':' {
		return false, ""
	}
	return true, strings.TrimSpace(strings.TrimPrefix(rest, ":"))
}
