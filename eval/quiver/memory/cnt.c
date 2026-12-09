#include <stdlib.h>
#include <stdio.h>
#include <malloc/malloc.h>
static size_t n, bytes;
void *my_malloc(size_t s){ n++; bytes+=s; return malloc(s); }
void *my_calloc(size_t a,size_t b){ n++; bytes+=a*b; return calloc(a,b); }
void *my_realloc(void *p,size_t s){ n++; bytes+=s; return realloc(p,s); }
__attribute__((destructor)) static void rep(void){ fprintf(stderr,"[rust allocs] %zu calls, %zu MB requested\n", n, bytes>>20); }
#define INTERPOSE(r,o) __attribute__((used)) static struct{const void*a;const void*b;} _i_##o __attribute__((section("__DATA,__interpose")))={(const void*)r,(const void*)o};
INTERPOSE(my_malloc,malloc) INTERPOSE(my_calloc,calloc) INTERPOSE(my_realloc,realloc)
