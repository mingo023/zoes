// Command spike runs pocketd's link through a Cloudflare Durable Object relay and measures what it costs.
//
//	spike host -relay wss://… -host <id> -token … -target 127.0.0.1:<port>
//	spike dial -relay wss://… -host <id> -token … -listen 127.0.0.1:<port>
//	spike load -relay wss://… -host <id> -token … [-dur 1h] [-idle N]
//	spike cost -account <id> -since <RFC3339> [-until <RFC3339>]
package main

import (
	"cmp"
	"context"
	"flag"
	"fmt"
	"log"
	"net"
	"os"
	"os/signal"
	"syscall"
	"time"

	"cloudspike/internal/tunnel"
)

func main() {
	if len(os.Args) < 2 {
		log.Fatal("usage: spike host|dial|load|cost [flags]")
	}
	ctx, stop := signal.NotifyContext(context.Background(), os.Interrupt, syscall.SIGTERM)
	defer stop()
	fs := flag.NewFlagSet(os.Args[1], flag.ExitOnError)
	var err error
	switch os.Args[1] {
	case "host":
		c := lineFlags(fs)
		target := fs.String("target", "", "TCP address of pocketd's owner port")
		fs.Parse(os.Args[2:])
		if *target == "" {
			log.Fatal("-target required")
		}
		tunnel.RunHost(ctx, c(), tunnel.TCPTarget(*target))
	case "dial":
		c := lineFlags(fs)
		listen := fs.String("listen", "127.0.0.1:0", "where local clients connect")
		fs.Parse(os.Args[2:])
		err = runDial(ctx, c(), *listen)
	case "load":
		c := lineFlags(fs)
		var o loadOptions
		fs.DurationVar(&o.dur, "dur", time.Hour, "how long to run")
		fs.IntVar(&o.down, "down", 16600, "bytes/s host to device (measured 2026-11-25)")
		fs.IntVar(&o.up, "up", 4600, "bytes/s device to host (measured 2026-11-25)")
		fs.IntVar(&o.rate, "rate", 10, "messages/s each way")
		fs.IntVar(&o.idle, "idle", 0, "extra hosts, <host>-idle-<i>, holding only a line")
		fs.Parse(os.Args[2:])
		err = runLoad(ctx, c(), o)
	case "cost":
		var o costOptions
		fs.StringVar(&o.account, "account", "", "Cloudflare account id")
		fs.StringVar(&o.token, "token", os.Getenv("CLOUDFLARE_API_TOKEN"), "Cloudflare API token (or CLOUDFLARE_API_TOKEN)")
		fs.StringVar(&o.since, "since", "", "window start, RFC3339")
		fs.StringVar(&o.until, "until", "", "window end, RFC3339 (default now)")
		fs.Parse(os.Args[2:])
		err = runCost(ctx, os.Stdout, o)
	default:
		err = fmt.Errorf("unknown command %q", os.Args[1])
	}
	if err != nil {
		log.Fatal(err)
	}
}

func lineFlags(fs *flag.FlagSet) func() tunnel.Config {
	relay := fs.String("relay", "", "relay URL, ws:// or wss://")
	host := fs.String("host", "", "hostId")
	token := fs.String("token", os.Getenv("SPIKE_TOKEN"), "relay token (or SPIKE_TOKEN)")
	return func() tunnel.Config {
		if *relay == "" || *host == "" {
			log.Fatal("-relay and -host required")
		}
		return tunnel.Config{Relay: *relay, Host: *host, Token: cmp.Or(*token, "")}
	}
}

func runDial(ctx context.Context, c tunnel.Config, listen string) error {
	ln, err := net.Listen("tcp", listen)
	if err != nil {
		return err
	}
	log.Printf("dial %s: listening on %s", c.Host, ln.Addr())
	return tunnel.Listen(ctx, c, ln)
}
