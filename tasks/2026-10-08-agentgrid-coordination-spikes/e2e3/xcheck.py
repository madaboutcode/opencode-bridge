import json,re,sys
summ,tx,tag=sys.argv[1:4]
res=json.load(open(summ)); t=open(tx).read()
seen=set(re.findall(r'msg=('+tag+r'\d+)',t))
n=lambda r:r['msgId'].replace('_','')
c=[r for r in res if r['outcome']=='confirmed']; u=[r for r in res if r['outcome']!='confirmed']; f=[r for r in res if r['outcome']=='failed']
print('total',len(res),'confirmed',len(c),'confirmed missing from transcript',[n(r) for r in c if n(r) not in seen])
print('unconfirmed/failed',[(n(r),r['outcome'],r.get('reason'),n(r) in seen) for r in u])
print('transcript ids not in results',seen-{n(r) for r in res})
