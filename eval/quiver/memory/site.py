s=open('bump.c').read()
hook='''  bp_count++; bp_bytes += need;'''
new='''  { void **fp = __builtin_frame_address(0); uintptr_t ra = 0;
    for (int d = 0; d < 8 && fp; d++) { ra = (uintptr_t)fp[1]; if (ra >= bp_lo) break; fp = (void **)fp[0]; }
    size_t h = (ra >> 2) & (BP_N - 1); while (bp_site[h] && bp_site[h] != ra) h = (h + 1) & (BP_N - 1);
    bp_site[h] = ra; bp_sc[h]++; bp_sb[h] += need; }
  bp_count++; bp_bytes += need;'''
assert hook in s
s=s.replace(hook,new,1)
decl='static char *bp_at, *bp_end;'
s=s.replace(decl,'''#include <dlfcn.h>
#define BP_N (1<<16)
static uintptr_t bp_site[BP_N], bp_lo; static size_t bp_sc[BP_N], bp_sb[BP_N];
static void bp_sites(void){ for (size_t i=0;i<BP_N;i++) if (bp_site[i]) { Dl_info d; const char *n="?"; if (dladdr((void*)bp_site[i],&d) && d.dli_sname) n=d.dli_sname; fprintf(stderr,"SITE %s %zu %zu\\n",n,bp_sc[i],bp_sb[i]); } }
'''+decl,1)
s=s.replace('if (getenv("CAUDLE_ALLOC_STATS")) atexit(bp_report);','atexit(bp_sites);',1)
# bp_lo: address of first generated function, set at start of main
import re
m=re.search(r'\nint main\(([^)]*)\)\s*\{',s)
s=s[:m.end()]+' bp_lo = (uintptr_t)&tn_f42;'+s[m.end():]
open('site.c','w').write(s)
