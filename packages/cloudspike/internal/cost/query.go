package cost

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net/http"
	"time"
)

const Endpoint = "https://api.cloudflare.com/client/v4/graphql"

const Query = `query ($account: String!, $since: Time!, $until: Time!) {
  viewer {
    accounts(filter: {accountTag: $account}) {
      durableObjectsPeriodicGroups(limit: 10000, filter: {datetime_geq: $since, datetime_leq: $until}) {
        dimensions { name objectId }
        sum { activeTime cpuTime duration inboundWebsocketMsgCount outboundWebsocketMsgCount }
      }
      durableObjectsInvocationsAdaptiveGroups(limit: 10000, filter: {datetime_geq: $since, datetime_leq: $until}) {
        dimensions { objectId type }
        sum { requests }
      }
    }
  }
}`

func Fetch(ctx context.Context, endpoint, account, token string, since, until time.Time) ([]Object, error) {
	body, err := json.Marshal(map[string]any{
		"query": Query,
		"variables": map[string]string{
			"account": account,
			"since":   since.UTC().Format(time.RFC3339),
			"until":   until.UTC().Format(time.RFC3339),
		},
	})
	if err != nil {
		return nil, err
	}
	req, err := http.NewRequestWithContext(ctx, http.MethodPost, endpoint, bytes.NewReader(body))
	if err != nil {
		return nil, err
	}
	req.Header.Set("Authorization", "Bearer "+token)
	req.Header.Set("Content-Type", "application/json")
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()
	raw, err := io.ReadAll(io.LimitReader(resp.Body, 32<<20))
	if err != nil {
		return nil, err
	}
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("graphql: %s: %.300s", resp.Status, raw)
	}
	return Parse(raw)
}
