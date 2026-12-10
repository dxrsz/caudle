import sys,re
src=open('caudle.db/cache/release.c').read()
def replace_fn(s, head, new):
    i=s.index(head); j=s.index('{',i); d=0; k=j
    while True:
        if s[k]=='{': d+=1
        elif s[k]=='}':
            d-=1
            if d==0: break
        k+=1
    return s[:i]+new+s[k+1:]
open('base.c','w').write(src)
nogc=src.replace('tr_limit = (size_t)64 << 20;','tr_limit = (size_t)1 << 60;',1)
nogc=nogc.replace('tr_limit = tr_live > ((size_t)64 << 20) ? tr_live : (size_t)64 << 20;','tr_limit=(size_t)1<<60;')
open('nogc.c','w').write(nogc)
bump=replace_fn(src,'static void *tr_block_new(size_t n, int kind) {','''
static char *bp_at, *bp_end; static size_t bp_count, bp_bytes, bp_hist[40], bp_histb[40], bp_kindc[2], bp_kindb[2];
static void bp_report(void){ fprintf(stderr,"[alloc] %zu blocks, %zu MB\\n",bp_count,bp_bytes>>20);
  fprintf(stderr,"  words: %zu blocks %zu MB; bytes: %zu blocks %zu MB\\n",bp_kindc[1],bp_kindb[1]>>20,bp_kindc[0],bp_kindb[0]>>20);
  for(int i=0;i<40;i++) if(bp_hist[i]) fprintf(stderr,"  size<=%d: %zu blocks, %zu KB\\n", i<32? i*16 : 1<<(i-22), bp_hist[i], bp_histb[i]>>10);}
static void *tr_block_new(size_t n, int kind) {
  if (!tr_gc_ready) { tr_gc_ready = 1; if (getenv("CAUDLE_ALLOC_STATS")) atexit(bp_report); }
  size_t need = (TR_HEAD + n + TR_PAD + 15) & ~(size_t)15;
  if ((size_t)(bp_end - bp_at) < need) {
    size_t chunk = need > ((size_t)64<<20) ? need : (size_t)64<<20;
    bp_at = calloc(1, chunk); if (!bp_at) tr_die("out of memory"); bp_end = bp_at + chunk;
  }
  tr_block *b = (tr_block *)bp_at; bp_at += need;
  b->size = n; b->kind = (uint8_t)kind;
  bp_count++; bp_bytes += need; bp_kindc[kind]++; bp_kindb[kind]+=need;
  int c = need/16 < 32 ? (int)(need/16) : 32; if (c==32){ size_t x=need; c=22; while(x>1){x>>=1;c++;} if(c>39)c=39; if(c<32)c=32; }
  bp_hist[c]++; bp_histb[c]+=need;
  return (char *)b + TR_HEAD;
}''')
# second definition of tr_release (non-wasm)
i=bump.index('static void tr_release(void *p) {\n  tr_block *b')
bump=bump[:i]+replace_fn(bump[i:],'static void tr_release(void *p) {','static void tr_release(void *p) { (void)p; }')
open('bump.c','w').write(bump)
