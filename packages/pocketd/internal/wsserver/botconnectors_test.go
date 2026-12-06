package wsserver

import (
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"testing"

	"pocketd/internal/botstore"
	"pocketd/internal/secrets"
	"pocketd/internal/statedb/dbtest"
)

// memSecrets is a secret store in memory.
type memSecrets map[string]string

func (m memSecrets) Get(item string) (string, error) {
	v, ok := m[item]
	if !ok {
		return "", secrets.ErrNotFound
	}
	return v, nil
}
func (m memSecrets) Set(item, v string) error { m[item] = v; return nil }
func (m memSecrets) Delete(item string) error { delete(m, item); return nil }
func (memSecrets) Encrypted() bool            { return true }

// withSecrets is a server with a bot store, one bot in it and a secret store in memory.
func withSecrets(t *testing.T) (*Server, botstore.Bot, memSecrets) {
	t.Helper()
	db := dbtest.Open(t, filepath.Join(t.TempDir(), "pocketd.db"))
	store := botstore.Open(db, filepath.Join(t.TempDir(), "state"), os.RemoveAll)
	b, err := store.CreateBot(botstore.Bot{Name: "SEO watcher"}, nil, nil, 1)
	if err != nil {
		t.Fatal(err)
	}
	keys := memSecrets{}
	return &Server{Bots: store, Secrets: keys}, b, keys
}

const linearConfig = `{"type":"http","url":"https://mcp.linear.app/mcp","headers":{"Authorization":"{{secret:TOKEN}}"}}`

func connector(name, config string) botstore.Connector {
	return botstore.Connector{Name: name, Config: json.RawMessage(config)}
}

func TestAConnectorKeepsItsSecretInTheStoreAndOnlyAMarkerInItsConfig(t *testing.T) {
	s, b, keys := withSecrets(t)
	if err := s.setConnector(b.ID, connector("linear", linearConfig), map[string]string{"TOKEN": "Bearer lin_123"}); err != nil {
		t.Fatalf("set = %v", err)
	}
	cs, err := s.Bots.Connectors(b.ID)
	if err != nil || len(cs) != 1 || cs[0].Name != "linear" {
		t.Fatalf("connectors = %v, %v", cs, err)
	}
	if got := string(cs[0].Config); got != linearConfig {
		t.Fatalf("stored config = %s, want the markers only", got)
	}
	if keys[botstore.SecretItem(b.ID, "linear", "TOKEN")] != "Bearer lin_123" {
		t.Fatalf("secrets = %v", keys)
	}

	// The same connector with a new url and no secrets keeps its token.
	if err := s.setConnector(b.ID, connector("linear", `{"type":"http","url":"https://mcp.linear.app/sse","headers":{"Authorization":"{{secret:TOKEN}}"}}`), nil); err != nil {
		t.Fatalf("second set = %v", err)
	}
	if keys[botstore.SecretItem(b.ID, "linear", "TOKEN")] != "Bearer lin_123" {
		t.Fatalf("a set with no secrets dropped the token: %v", keys)
	}

	// A config that no longer names TOKEN takes it out of the store.
	if err := s.setConnector(b.ID, connector("linear", `{"type":"http","url":"https://mcp.linear.app/mcp"}`), nil); err != nil {
		t.Fatalf("third set = %v", err)
	}
	if len(keys) != 0 {
		t.Fatalf("a secret the config no longer names is still stored: %v", keys)
	}
}

func TestAConnectorThatWouldLeakOrNeverRunIsRefusedAndWritesNothing(t *testing.T) {
	s, b, keys := withSecrets(t)
	for name, c := range map[string]struct {
		c       botstore.Connector
		secrets map[string]string
	}{
		"pocketd's own name":        {connector("anywhere", `{"command":"npx"}`), nil},
		"a secret in the args":      {connector("x", `{"command":"npx","args":["--token={{secret:T}}"]}`), map[string]string{"T": "t"}},
		"a secret the config lacks": {connector("x", `{"command":"npx"}`), map[string]string{"T": "t"}},
	} {
		if err := s.setConnector(b.ID, c.c, c.secrets); err == nil {
			t.Errorf("%s: set, want an error", name)
		}
	}
	if cs, _ := s.Bots.Connectors(b.ID); len(cs) != 0 || len(keys) != 0 {
		t.Fatalf("a refused set wrote connectors %v, secrets %v", cs, keys)
	}
	if err := s.setConnector("bot_gone", connector("x", `{"command":"npx"}`), nil); !errors.Is(err, botstore.ErrUnknown) {
		t.Fatalf("set on a missing bot = %v, want ErrUnknown", err)
	}
	s.Secrets = nil
	if err := s.setConnector(b.ID, connector("linear", linearConfig), map[string]string{"TOKEN": "t"}); err == nil {
		t.Fatal("a secret was taken with no secret store")
	}
}

func TestRemovingAConnectorRemovesItsSecretsAndTheBotListSaysSo(t *testing.T) {
	s, b, keys := withSecrets(t)
	if err := s.setConnector(b.ID, connector("linear", linearConfig), map[string]string{"TOKEN": "Bearer lin_123"}); err != nil {
		t.Fatal(err)
	}
	names, err := s.Bots.ConnectorNames()
	if err != nil || !reflect.DeepEqual(botInfos([]botstore.Bot{b}, nil, names)[0].Connectors, []string{"linear"}) {
		t.Fatalf("bot.list connectors = %v, %v", names, err)
	}
	if err := s.deleteConnector(b.ID, "linear"); err != nil {
		t.Fatalf("delete = %v", err)
	}
	if cs, _ := s.Bots.Connectors(b.ID); len(cs) != 0 || len(keys) != 0 {
		t.Fatalf("after delete: connectors %v, secrets %v", cs, keys)
	}
	if err := s.deleteConnector(b.ID, "linear"); err == nil || errors.Is(err, botstore.ErrUnknown) {
		t.Fatalf("deleting a connector twice = %v, want an error that is not unknown_bot", err)
	}
}

func TestDeletingABotForgetsItsConnectorSecrets(t *testing.T) {
	s, b, keys := withSecrets(t)
	if err := s.setConnector(b.ID, connector("linear", linearConfig), map[string]string{"TOKEN": "Bearer lin_123"}); err != nil {
		t.Fatal(err)
	}
	s.forgetConnectorSecrets(b.ID)
	if len(keys) != 0 {
		t.Fatalf("secrets = %v", keys)
	}
	if _, err := s.Bots.Bot(b.ID); errors.Is(err, botstore.ErrUnknown) {
		t.Fatal("forgetting secrets deleted the bot")
	}
}
