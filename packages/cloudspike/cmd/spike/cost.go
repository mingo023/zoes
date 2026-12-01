package main

import (
	"context"
	"errors"
	"fmt"
	"io"
	"text/tabwriter"
	"time"

	"cloudspike/internal/cost"
)

type costOptions struct{ account, token, since, until string }

func runCost(ctx context.Context, w io.Writer, o costOptions) error {
	if o.account == "" || o.token == "" || o.since == "" {
		return errors.New("-account, -since and a token (-token or CLOUDFLARE_API_TOKEN) required")
	}
	since, err := time.Parse(time.RFC3339, o.since)
	if err != nil {
		return fmt.Errorf("-since: %w", err)
	}
	until := time.Now()
	if o.until != "" {
		if until, err = time.Parse(time.RFC3339, o.until); err != nil {
			return fmt.Errorf("-until: %w", err)
		}
	}
	window := until.Sub(since)
	if window <= 0 {
		return errors.New("-until must be after -since")
	}
	objects, err := cost.Fetch(ctx, cost.Endpoint, o.account, o.token, since, until)
	if err != nil {
		return err
	}
	fmt.Fprintf(w, "window %s to %s (%s); USD/month scales it to 30 days, at %.3f GB per object\n",
		since.UTC().Format(time.RFC3339), until.UTC().Format(time.RFC3339), window.Round(time.Second), cost.GBPerObject)
	tw := tabwriter.NewWriter(w, 0, 0, 2, ' ', tabwriter.AlignRight)
	fmt.Fprintln(tw, "name\tobject\tawake s\tGB-s (active×GB)\tGB-s (billed)\tinbound msgs\toutbound msgs\tws events\trequest units\tUSD/mo\tUSD/mo alone, after allowance\t")
	row := func(name, id string, u cost.Usage) {
		fmt.Fprintf(tw, "%s\t%s\t%.0f\t%.1f\t%.1f\t%.0f\t%.0f\t%.0f\t%.0f\t%.2f\t%.2f\t\n",
			name, id, u.AwakeSeconds(), u.GBSeconds(), u.BilledGBSeconds, u.InboundMsgs, u.OutboundMsgs, u.WebSocketEvents, u.RequestUnits(),
			u.Month(window, false), u.Month(window, true))
	}
	var total cost.Usage
	for _, obj := range objects {
		row(obj.Name, obj.ID, obj.Usage)
		total = total.Add(obj.Usage)
	}
	row("total", "", total)
	return tw.Flush()
}
