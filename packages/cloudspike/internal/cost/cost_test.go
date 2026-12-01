package cost

import (
	"context"
	"encoding/json"
	"io"
	"math"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"
)

func near(t *testing.T, what string, got, want float64) {
	t.Helper()
	if math.Abs(got-want) > 1e-6*max(1, math.Abs(want)) {
		t.Fatalf("%s: got %v, want %v", what, got, want)
	}
}

func TestAnObjectAwakeAllMonthUsesThePlansGBSeconds(t *testing.T) {
	u := Usage{ActiveMicros: float64(MonthLength.Microseconds()), BilledGBSeconds: 324_000}
	near(t, "GB-s", u.GBSeconds(), 324_000)
	near(t, "USD before the allowance", u.Month(MonthLength, false), 4.05)
}

func TestTheAllowanceCoversTheFirstHostAwakeAllMonth(t *testing.T) {
	u := Usage{BilledGBSeconds: 324_000}
	near(t, "USD after the allowance", u.Month(MonthLength, true), 0)
}

func TestAnAllowanceOnlyTakesWhatItCovers(t *testing.T) {
	gbSeconds := 2 * float64(MonthLength.Seconds()) * GBPerObject
	u := Usage{BilledGBSeconds: gbSeconds, WebSocketEvents: 40_000_000}
	requests := float64(40_000_000 / MessagesPerRequest)
	want := (gbSeconds-IncludedGBSeconds)/1e6*USDPerMillionGBSeconds + (requests-IncludedRequests)/1e6*USDPerMillionRequests
	near(t, "USD", u.Month(MonthLength, true), want)
}

func TestIncomingMessagesCountOneRequestForEveryTwenty(t *testing.T) {
	near(t, "request units", Usage{Requests: 3, WebSocketEvents: 100}.RequestUnits(), 8)
}

func TestAShortWindowIsScaledUpToAThirtyDayMonth(t *testing.T) {
	u := Usage{BilledGBSeconds: 3600 * GBPerObject}
	near(t, "USD", u.Month(time.Hour, false), 3600*GBPerObject*720/1e6*12.5)
}

func TestTheMonthIsPricedFromTheBilledDurationNotTheEstimate(t *testing.T) {
	u := Usage{ActiveMicros: 3600e6, BilledGBSeconds: 100}
	near(t, "USD", u.Month(time.Hour, false), 100*720/1e6*12.5)
}

func TestTwoObjectsAddUp(t *testing.T) {
	a := Usage{ActiveMicros: 1, InboundMsgs: 2, Requests: 3, BilledGBSeconds: 4, WebSocketEvents: 5}
	if got := a.Add(a); got != (Usage{ActiveMicros: 2, InboundMsgs: 4, Requests: 6, BilledGBSeconds: 8, WebSocketEvents: 10}) {
		t.Fatalf("got %+v", got)
	}
}

const response = `{"data":{"viewer":{"accounts":[{
  "durableObjectsPeriodicGroups":[
    {"dimensions":{"name":"host-a","objectId":"aa"},"sum":{"activeTime":5000000,"duration":0.625,"cpuTime":10,"inboundWebsocketMsgCount":400,"outboundWebsocketMsgCount":900}},
    {"dimensions":{"name":"host-a","objectId":"aa"},"sum":{"activeTime":1000000,"duration":0.125,"cpuTime":5,"inboundWebsocketMsgCount":100,"outboundWebsocketMsgCount":100}},
    {"dimensions":{"name":"host-b","objectId":"bb"},"sum":{"activeTime":9000000}}],
  "durableObjectsInvocationsAdaptiveGroups":[
    {"dimensions":{"objectId":"aa","type":"http"},"sum":{"requests":7}},
    {"dimensions":{"objectId":"aa","type":"hibernation"},"sum":{"requests":600}}]}]}}}`

func TestTheTwoDatasetsMergeIntoOneRowForEachObject(t *testing.T) {
	got, err := Parse([]byte(response))
	if err != nil || len(got) != 2 {
		t.Fatalf("got %+v, %v", got, err)
	}
	b, a := got[0], got[1]
	if b.Name != "host-b" || a.Name != "host-a" {
		t.Fatalf("rows are not biggest-first: %+v", got)
	}
	near(t, "awake seconds", a.AwakeSeconds(), 6)
	near(t, "billed GB-s", a.BilledGBSeconds, 0.75)
	near(t, "inbound", a.InboundMsgs, 500)
	near(t, "outbound", a.OutboundMsgs, 1000)
	near(t, "request units", a.RequestUnits(), 7+600.0/20)
}

func TestTheQuerySplitsInvocationsByType(t *testing.T) {
	if !strings.Contains(Query, "dimensions { objectId type }") {
		t.Fatal("without type, every WebSocket message prices as a full request")
	}
}

func TestAGraphQLErrorIsReportedNotParsedAsEmpty(t *testing.T) {
	_, err := Parse([]byte(`{"data":null,"errors":[{"message":"unknown field activeTime"}]}`))
	if err == nil || !strings.Contains(err.Error(), "unknown field activeTime") {
		t.Fatalf("got %v", err)
	}
}

func TestFetchSendsTheTokenAndTheWindowAndReadsTheRows(t *testing.T) {
	var auth string
	var vars map[string]string
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		auth = r.Header.Get("Authorization")
		var body struct{ Variables map[string]string }
		json.NewDecoder(r.Body).Decode(&body)
		vars = body.Variables
		io.WriteString(w, response)
	}))
	defer srv.Close()
	since := time.Date(2026, 12, 1, 0, 0, 0, 0, time.UTC)
	got, err := Fetch(context.Background(), srv.URL, "acct", "tok", since, since.Add(time.Hour))
	if err != nil || len(got) != 2 {
		t.Fatalf("got %+v, %v", got, err)
	}
	if auth != "Bearer tok" || vars["account"] != "acct" || vars["since"] != "2026-12-01T00:00:00Z" || vars["until"] != "2026-12-01T01:00:00Z" {
		t.Fatalf("auth %q, variables %v", auth, vars)
	}
}
