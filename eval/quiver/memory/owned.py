import sys
ring=int(sys.argv[1])
s=open('bump.c').read()
a='API int64_t tr_alloc(int64_t words) { return (int64_t)tr_mem((size_t)words * 8); }'
assert a in s
s=s.replace(a,'API int64_t tr_alloc(int64_t words) { bp_inline = 1; int64_t r = (int64_t)tr_mem((size_t)words * 8); bp_inline = 0; return r; }',1)
s=s.replace('static char *bp_at, *bp_end;','static int bp_inline; static void *bp_ring[%d]; static size_t bp_ri, bp_ni, bp_nc, bp_bi, bp_bc;\nstatic char *bp_at, *bp_end;'%ring,1)
hook='  bp_count++; bp_bytes += need;'
s=s.replace(hook,'''  if (bp_inline) { bp_ni++; bp_bi += need; } else { bp_nc++; bp_bc += need;
    void *sh = malloc(need); *(volatile char *)sh = 1; size_t k = bp_ri++ %% %d; if (bp_ring[k]) free(bp_ring[k]); bp_ring[k] = sh; }
'''%ring+hook,1)
s=s.replace('static void bp_report(void){','static void bp_report(void){ fprintf(stderr,"[split] struct-like: %zu blocks %zu MB; containers: %zu blocks %zu MB\\n",bp_ni,bp_bi>>20,bp_nc,bp_bc>>20);',1)
open('owned%d.c'%ring,'w').write(s)
