// Package cost turns Cloudflare's Durable Object analytics into what a host's object costs each month, at the
// prices in docs/plans/2026-11-25-zoes-cloud.md.
package cost

import (
	"encoding/json"
	"fmt"
	"sort"
	"time"
)

const (
	// The plan bills 128 MB for each object. Cloudflare's own examples may round a GB to 1000 MB (0.128).
	GBPerObject = 0.125

	USDPerMillionGBSeconds = 12.50
	USDPerMillionRequests  = 0.15
	IncludedGBSeconds      = 400_000
	IncludedRequests       = 1_000_000

	MessagesPerRequest = 20

	MonthLength = 30 * 24 * time.Hour

	microsPerSecond = 1e6
)

type Usage struct {
	ActiveMicros float64
	// BilledGBSeconds is Cloudflare's own `duration`, which it bills; ActiveMicros × GBPerObject is a cross-check.
	BilledGBSeconds float64
	CPUMicros       float64
	InboundMsgs     float64
	OutboundMsgs    float64
	Requests        float64
	// WebSocketEvents are the object's hibernation invocations, one for each message a socket delivers to it.
	WebSocketEvents float64
}

func (u Usage) AwakeSeconds() float64 { return u.ActiveMicros / microsPerSecond }

func (u Usage) GBSeconds() float64 { return u.AwakeSeconds() * GBPerObject }

func (u Usage) RequestUnits() float64 { return u.Requests + u.WebSocketEvents/MessagesPerRequest }

func (u Usage) Add(o Usage) Usage {
	return Usage{
		u.ActiveMicros + o.ActiveMicros, u.BilledGBSeconds + o.BilledGBSeconds, u.CPUMicros + o.CPUMicros,
		u.InboundMsgs + o.InboundMsgs, u.OutboundMsgs + o.OutboundMsgs, u.Requests + o.Requests,
		u.WebSocketEvents + o.WebSocketEvents,
	}
}

// Month is what u, measured over window, costs in USD over a 30-day month. Without included it is the
// price before the monthly allowances; with it, one host alone using them.
func (u Usage) Month(window time.Duration, included bool) float64 {
	scale := float64(MonthLength) / float64(window)
	gbs, reqs := u.BilledGBSeconds*scale, u.RequestUnits()*scale
	if included {
		gbs, reqs = max(0, gbs-IncludedGBSeconds), max(0, reqs-IncludedRequests)
	}
	return gbs/1e6*USDPerMillionGBSeconds + reqs/1e6*USDPerMillionRequests
}

// Object is one Durable Object: Name is the hostId given to idFromName.
type Object struct {
	Name, ID string
	Usage
}

type group struct {
	Dimensions struct {
		Name     string `json:"name"`
		ObjectID string `json:"objectId"`
		Type     string `json:"type"`
	} `json:"dimensions"`
	Sum map[string]float64 `json:"sum"`
}

// Parse merges the two datasets of Query's response into one row per object, biggest awake time first.
func Parse(raw []byte) ([]Object, error) {
	var r struct {
		Data struct {
			Viewer struct {
				Accounts []struct {
					Periodic    []group `json:"durableObjectsPeriodicGroups"`
					Invocations []group `json:"durableObjectsInvocationsAdaptiveGroups"`
				} `json:"accounts"`
			} `json:"viewer"`
		} `json:"data"`
		Errors []struct {
			Message string `json:"message"`
		} `json:"errors"`
	}
	if err := json.Unmarshal(raw, &r); err != nil {
		return nil, err
	}
	if len(r.Errors) > 0 {
		return nil, fmt.Errorf("graphql: %s", r.Errors[0].Message)
	}
	if len(r.Data.Viewer.Accounts) == 0 {
		return nil, fmt.Errorf("graphql: no such account")
	}
	byID := map[string]*Object{}
	row := func(g group) *Object {
		o := byID[g.Dimensions.ObjectID]
		if o == nil {
			o = &Object{ID: g.Dimensions.ObjectID}
			byID[o.ID] = o
		}
		if g.Dimensions.Name != "" {
			o.Name = g.Dimensions.Name
		}
		return o
	}
	acct := r.Data.Viewer.Accounts[0]
	for _, g := range acct.Periodic {
		o := row(g)
		o.Usage = o.Usage.Add(Usage{
			ActiveMicros: g.Sum["activeTime"], BilledGBSeconds: g.Sum["duration"], CPUMicros: g.Sum["cpuTime"],
			InboundMsgs: g.Sum["inboundWebsocketMsgCount"], OutboundMsgs: g.Sum["outboundWebsocketMsgCount"],
		})
	}
	for _, g := range acct.Invocations {
		o := row(g)
		if g.Dimensions.Type == "hibernation" {
			o.WebSocketEvents += g.Sum["requests"]
		} else {
			o.Requests += g.Sum["requests"]
		}
	}
	out := make([]Object, 0, len(byID))
	for _, o := range byID {
		out = append(out, *o)
	}
	sort.Slice(out, func(i, j int) bool { return out[i].ActiveMicros > out[j].ActiveMicros })
	return out, nil
}
