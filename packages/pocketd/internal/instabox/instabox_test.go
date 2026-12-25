package instabox_test

import (
	"context"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"

	"pocketd/internal/instabox"
	"pocketd/internal/instabox/instaboxtest"
)

func fake(t *testing.T) (*instaboxtest.Server, *instabox.Client) {
	t.Helper()
	srv := instaboxtest.New("ibk_k")
	t.Cleanup(srv.Close)
	return srv, instabox.New(srv.URL, "ibk_k")
}

func TestAskingForTheSameSandboxTwiceMakesOne(t *testing.T) {
	srv, c := fake(t)
	first, err := c.Create(context.Background(), "start-1", "fix-login", instabox.Size{VCPUs: 2, MemMiB: 4096})
	if err != nil {
		t.Fatal(err)
	}
	again, err := c.Create(context.Background(), "start-1", "fix-login", instabox.Size{VCPUs: 2, MemMiB: 4096})
	if err != nil || again != first || srv.Count() != 1 {
		t.Fatalf("again = %q, %v; first = %q; sandboxes = %d", again, err, first, srv.Count())
	}
	if sb, _ := srv.Get(first); sb.VCPUs != 2 || sb.MemMiB != 4096 {
		t.Fatalf("size = %+v", sb)
	}
}

func TestTheAccountListsItsSizesWithoutGPUsAndSaysWhetherItIsFree(t *testing.T) {
	srv, c := fake(t)
	a, err := c.Account(context.Background())
	if err != nil || a.Name != "zoes-tester" || a.Free || len(a.Sizes) != 3 || a.Sizes[0] != (instabox.Size{VCPUs: 4, MemMiB: 8192}) {
		t.Fatalf("paid = %+v, %v", a, err)
	}
	srv.Tier = "free"
	if a, err = c.Account(context.Background()); err != nil || !a.Free || len(a.Sizes) != 1 {
		t.Fatalf("free = %+v, %v", a, err)
	}
}

func TestAFullPlanSaysSoInsteadOfACode(t *testing.T) {
	srv, c := fake(t)
	srv.Tier = "free"
	if _, err := c.Create(context.Background(), "a", "a", instabox.Size{}); err != nil {
		t.Fatal(err)
	}
	_, err := c.Create(context.Background(), "b", "b", instabox.Size{})
	if err == nil || !strings.Contains(err.Error(), "no room for another sandbox") {
		t.Fatalf("err = %v", err)
	}
}

func TestARunningSandboxIsStartingUntilItTakesConnections(t *testing.T) {
	var sb instabox.Sandbox
	sb.Raw = "running"
	if sb.State() != instabox.Starting {
		t.Fatalf("not ready = %s", sb.State())
	}
	sb.Runtime.Ready = true
	if sb.State() != instabox.Running {
		t.Fatalf("ready = %s", sb.State())
	}
	for raw, want := range map[string]instabox.State{"suspending": instabox.Paused, "stopped": instabox.Paused, "deleted": instabox.Gone, "error": instabox.Failed, "resuming": instabox.Starting} {
		sb.Raw = raw
		if sb.State() != want {
			t.Errorf("%s = %s, want %s", raw, sb.State(), want)
		}
	}
}

func TestDeletingASandboxAlreadyGoneIsDone(t *testing.T) {
	_, c := fake(t)
	if err := c.Delete(context.Background(), "m_missing"); err != nil {
		t.Fatal(err)
	}
}

func TestAnAnswerEchoingTheKeyNeverReachesTheError(t *testing.T) {
	srv := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		w.WriteHeader(http.StatusBadRequest)
		w.Write([]byte(`{"error":{"code":"bad key ` + r.Header.Get("X-API-Key") + `","message":"ibk_secret"}}`))
	}))
	defer srv.Close()
	_, err := instabox.New(srv.URL, "ibk_secret").Get(context.Background(), "m_1")
	if err == nil || strings.Contains(err.Error(), "ibk_") {
		t.Fatalf("err = %v", err)
	}
}

func TestTheKeyIsNeverSentToWhereARedirectPoints(t *testing.T) {
	asked := false
	other := httptest.NewServer(http.HandlerFunc(func(http.ResponseWriter, *http.Request) { asked = true }))
	defer other.Close()
	srv := httptest.NewServer(http.RedirectHandler(other.URL, http.StatusFound))
	defer srv.Close()
	if _, err := instabox.New(srv.URL, "ibk_secret").Get(context.Background(), "m_1"); err == nil || asked {
		t.Fatalf("err = %v, asked = %v", err, asked)
	}
}

func TestASizeCostsItsRates(t *testing.T) {
	if got := (instabox.Size{VCPUs: 4, MemMiB: 8192}).Hourly(); got < 0.0339 || got > 0.0341 {
		t.Fatalf("hourly = %v", got)
	}
}
