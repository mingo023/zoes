package proto

import (
	"maps"
	"slices"
)

// CapBoat gates the Boat account and machine verbs, for owner conns only.
const CapBoat = "boat.v1"

const (
	// CodeBoatKey is a key Boat refused.
	CodeBoatKey = "boat_key"
	// CodeNoBoat is a verb that needs the Boat account before one is connected.
	CodeNoBoat = "boat_not_connected"
)

// BoatSizes are the machine sizes Boat sells; large and xlarge need a bigger plan.
var BoatSizes = []string{"small", "default", "large", "xlarge"}

var boatVerbs = map[string]verbDecoder{
	"boat.status":     func(fields, *ClientMessage) bool { return true },
	"boat.connect":    func(f fields, m *ClientMessage) bool { return f.text("key", &m.Key) },
	"boat.disconnect": func(fields, *ClientMessage) bool { return true },
	"boat.create": func(f fields, m *ClientMessage) bool {
		return f.text("name", &m.Name) && f.optionalString("size", &m.Size) && (m.Size == "" || slices.Contains(BoatSizes, m.Size))
	},
	"host.wake":  func(f fields, m *ClientMessage) bool { return f.text("hostId", &m.HostID) },
	"host.sleep": func(f fields, m *ClientMessage) bool { return f.text("hostId", &m.HostID) },
}

// BoatAccount answers boat.status, boat.connect and boat.disconnect; Plan and Balance are set while connected.
type BoatAccount struct {
	Type      string   `json:"type"`
	ID        string   `json:"id,omitempty"`
	Connected bool     `json:"connected"`
	Plan      string   `json:"plan,omitempty"`
	Balance   *float64 `json:"balance,omitempty"`
}

func NewBoatAccount(id string, connected bool, plan string, balance *float64) BoatAccount {
	return BoatAccount{"boat.account", id, connected, plan, balance}
}

// BoatVerbs are the verbs boat.v1 adds, all owner only.
func BoatVerbs() []string {
	return slices.Sorted(maps.Keys(boatVerbs))
}
