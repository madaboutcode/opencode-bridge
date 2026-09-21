# T01 pre-fix red evidence

- **Command:** `make e2e-historical`
- **Started:** `2026-09-18T19:15:21+0530`
- **Exit status:** `3`
- **Failure category:** `timeout`
- **Result:** `timed out waiting for SSE/list/detail barriers and fresh detail PTY marker
 ↪ sessions  0 projects · 0 sessions                                                                            ● 0 need you   ▶ 0 running   ◐ opencode-degraded   ○ claude-off 
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                    No sessions updated in last 15m — 0 older sessions hidden — press ] or a                                                    
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
 j/k move   ] window   a all   x close   ? help   q quit                                                                                           window 15m · 0 live · 0 idle 
`
- **Expected current-binary result:** nonzero semantic assertion because historical detail observation makes the old session visible/count as live
- **Production binary:** `target/debug/agentgrid`
- **PTY:** tmux fixed size `120x30`
- **Isolation:** temporary HOME/XDG directories, temporary fixture port, generated pair shim

## Literal fixture inventory

The two source timestamps are authored as fixture facts. The oracle does not derive expected visibility from them or from any production helper.

```text
[
  {
    "created": 1789739111896,
    "detail_title": "FRESH-DETAIL-TITLE",
    "id": "ses_fresh",
    "list_title": "FRESH-LIST-TITLE",
    "outcome": "open",
    "updated": 1789739119896
  },
  {
    "created": 1789731911896,
    "detail_title": "HISTORICAL-DETAIL-TITLE",
    "id": "ses_historical",
    "list_title": "HISTORICAL-LIST-TITLE",
    "outcome": "open",
    "updated": 1789731921896
  }
]
```

## Barriers

- `/api/event` startup stream connected: True
- exactly one `/api/session?limit=500` response: True
- detail responses: `{"ses_fresh": 0, "ses_historical": 0}`
- fresh detail marker observed in PTY before oracle: False

## Independent oracle

The oracle uses only literal expected titles and the rendered `1 live` marker; it does not import or reproduce production freshness, mapping, or reduction logic.

| Assertion | Observed |
|---|---|
| `fresh detail title` | `False` |
| `historical detail title absent` | `True` |
| `live count 1` | `False` |

## Request ledger

```text
[
  {
    "at_monotonic": 2295116.713,
    "expected": true,
    "method": "GET",
    "path": "/api/health",
    "status": 200
  },
  {
    "at_monotonic": 2295116.726,
    "expected": true,
    "method": "GET",
    "path": "/api/session?limit=500",
    "status": 200
  },
  {
    "at_monotonic": 2295116.727,
    "expected": true,
    "method": "GET",
    "path": "/api/event",
    "status": 200
  },
  {
    "at_monotonic": 2295116.728,
    "expected": true,
    "method": "GET",
    "path": "/api/session/ses_fresh/permission",
    "status": 200
  },
  {
    "at_monotonic": 2295116.729,
    "expected": true,
    "method": "GET",
    "path": "/api/session/ses_historical/permission",
    "status": 200
  }
]
```

## PTY capture

```text
 ↪ sessions  0 projects · 0 sessions                                                                            ● 0 need you   ▶ 0 running   ◐ opencode-degraded   ○ claude-off 
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                    No sessions updated in last 15m — 0 older sessions hidden — press ] or a                                                    
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
 j/k move   ] window   a all   x close   ? help   q quit                                                                                           window 15m · 0 live · 0 idle
```

## Cleanup

```text
{
  "fixture_port": 55069,
  "fixture_thread_alive": false,
  "passed": true,
  "temporary_state_remaining": false,
  "tmux_session_remaining": false
}
```

## Diagnostic trace

```text
Traceback (most recent call last):
  File "/Users/ajeesh/projects/madaboutcode/opencode-mcp/dev/e2e/historical_session.py", line 593, in run_gate
    screen = wait_for(
  File "/Users/ajeesh/projects/madaboutcode/opencode-mcp/dev/e2e/historical_session.py", line 373, in wait_for
    raise TimeoutFailure(f"timed out waiting for {description}\n{last_screen}")
TimeoutFailure: timed out waiting for SSE/list/detail barriers and fresh detail PTY marker
 ↪ sessions  0 projects · 0 sessions                                                                            ● 0 need you   ▶ 0 running   ◐ opencode-degraded   ○ claude-off 
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                    No sessions updated in last 15m — 0 older sessions hidden — press ] or a                                                    
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
                                                                                                                                                                                
 j/k move   ] window   a all   x close   ? help   q quit                                                                                           window 15m · 0 live · 0 idle
```
