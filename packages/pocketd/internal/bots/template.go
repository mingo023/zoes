package bots

import (
	"errors"

	"pocketd/internal/botstore"
)

// SoftwareHouse is the built-in template a Team is made from.
const SoftwareHouse = "software-house"

// Builtin is a stub until Step 3.
func Builtin(id string) (botstore.Template, error) {
	return botstore.Template{}, errors.New("no templates yet")
}
