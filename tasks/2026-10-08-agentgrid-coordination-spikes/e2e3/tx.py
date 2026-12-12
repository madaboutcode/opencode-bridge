# usage: python3 tx.py <jsonl> -> compact transcript of messages and tool calls (Claude Code or OMP format)
import json,sys
def short(x,n=400):
    s=x if isinstance(x,str) else json.dumps(x,ensure_ascii=False)
    return s.replace('\n',' | ')[:n]
for l in open(sys.argv[1]):
    try:o=json.loads(l)
    except: continue
    m=o.get('message') or {}
    role=m.get('role') or o.get('type')
    c=m.get('content')
    ts=o.get('timestamp','')[11:23]
    if isinstance(c,str):
        print(ts,role.upper(),short(c)); continue
    for b in (c or []):
        t=b.get('type')
        if t=='text': print(ts,role.upper(),short(b['text']))
        elif t in('toolCall','tool_use'): print(ts,'CALL',b.get('name'),short(b.get('arguments') or b.get('input')))
        elif t=='tool_result': print(ts,'RESULT',short(b.get('content')))
    if role=='toolResult': print(ts,'RESULT',short(c))
