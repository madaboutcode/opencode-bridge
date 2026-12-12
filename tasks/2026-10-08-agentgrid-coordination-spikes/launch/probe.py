"""Bounded disposable CLI probes. Never open auth/config files or print raw runtime output."""
import datetime, json, os, signal, subprocess, sys, time

def run(argv, cwd, deadline=20, kind="help"):
    started = datetime.datetime.now(datetime.timezone.utc).isoformat()
    p = subprocess.Popen(argv, cwd=cwd, stdin=subprocess.PIPE if kind == "rpc" else subprocess.DEVNULL,
                         stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
                         start_new_session=True)
    timed_out = False
    try:
        out, err = p.communicate(input='{"id":"launch-catalog","type":"get_state"}\n' if kind == "rpc" else None, timeout=deadline)
    except subprocess.TimeoutExpired:
        timed_out = True
        os.killpg(p.pid, signal.SIGTERM)
        try:
            out, err = p.communicate(timeout=3)
        except subprocess.TimeoutExpired:
            os.killpg(p.pid, signal.SIGKILL)
            out, err = p.communicate(timeout=3)
    record = dict(timestamp=started, argv=argv, cwd=cwd, pid=p.pid,
                  exit=p.returncode, timeout=timed_out, cleanup="tracked process reaped")
    if kind == "help":
        record["output"] = out
    elif kind == "auth":
        try:
            data = json.loads(out)
            record["metadata"] = {k: data.get(k) for k in
                                  ("loggedIn", "authMethod", "apiProvider", "subscriptionType")}
        except ValueError:
            record["parse"] = "not JSON"
    elif kind == "models":
        try:
            data = json.loads(out)
            record["catalog"] = [{k: m.get(k) for k in ("provider", "id", "name")}
                                 for m in (data if isinstance(data, list) else data.get("models", []))]
        except ValueError:
            record["parse"] = "not JSON"
    else:
        records = []
        for line in out.splitlines():
            try:
                d = json.loads(line)
            except ValueError:
                if line.strip() == "LAUNCH_SELECTION_OK":
                    records.append({"reply": line.strip()})
                continue
            if d.get("type") == "system" and d.get("subtype") == "init":
                records.append({k: d.get(k) for k in ("type", "subtype", "session_id", "model", "agent", "agents", "apiKeySource")})
            if d.get("type") == "assistant":
                msg = d.get("message", {})
                records.append({"type": "assistant", "model": msg.get("model"),
                                "marker": "LAUNCH_SELECTION_OK" in json.dumps(msg.get("content", []))})
            if d.get("type") == "message_end":
                msg = d.get("message", {})
                records.append({"type": "message_end", "role": msg.get("role"),
                                "provider": msg.get("provider"), "model": msg.get("model"),
                                "stopReason": msg.get("stopReason"),
                                "marker": "LAUNCH_SELECTION_OK" in json.dumps(msg.get("content", []))})
            if d.get("type") == "result":
                records.append({k: d.get(k) for k in ("type", "subtype", "is_error", "session_id", "num_turns")})
            if d.get("launch_probe"):
                records.append(d)
            if d.get("type") == "response" and d.get("command") == "get_state":
                state = d.get("data", {})
                task = next((t for t in state.get("dumpTools", []) if t.get("name") == "task"), None)
                records.append({"type":"rpc_state", "success":d.get("success"),
                    "sessionId":state.get("sessionId"),
                    "model":{k:state.get("model", {}).get(k) for k in ("provider","id")},
                    "task_tool_present":task is not None,
                    "custom_agent_in_task_catalog":"launch-probe" in json.dumps(task) if task else False})
        record["events"] = records
        # Fixed diagnostics only: no arbitrary stderr or provider response text.
        combined = (out + err).lower()
        record["diagnostics"] = [s for s in ("unknown option", "unknown flag", "agent not found", "model not found", "no api key", "not logged in", "invalid model", "unrecognized") if s in combined]
        record["stdout_bytes"] = len(out.encode())
        record["stderr_bytes"] = len(err.encode())
    print(json.dumps(record))

if __name__ == "__main__":
    run(json.loads(sys.argv[2]), sys.argv[1], int(sys.argv[3]), sys.argv[4])
