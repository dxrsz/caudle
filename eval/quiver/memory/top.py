import collections,re
names={}
for l in open('caudle.db/index'):
    p=l.rstrip('\n').split('\t')
    if len(p)>=4: names[p[0]]=p[3][:80]
c=collections.Counter(); b=collections.Counter()
for l in open('sites.txt'):
    if l.startswith('SITE'):
        _,n,cnt,by=l.split(); c[n]+=int(cnt); b[n]+=int(by)
tot=sum(c.values()); totb=sum(b.values())
print(tot, totb>>20)
for n,v in b.most_common(22):
    m=re.match(r'_?tn_f(\d+)',n)
    print(f"{100*v/totb:5.1f}% bytes {100*c[n]/tot:5.1f}% blocks  {n:10} {names.get(m.group(1),'') if m else ''}")
