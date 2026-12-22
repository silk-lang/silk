/* Checks the block that generate.py assembles against the plain loop, for every path this CPU has:
   random lengths, starts and seeds, with unreadable pages on both sides. Then times it.
   Usage: cc -O2 check.c -o check && ./check BLOCK   (BLOCK=file python3 generate.py saves it) */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <sys/mman.h>
#include <stdint.h>
#define P 0x100000001b3ull
__attribute__((noinline)) uint64_t plain(uint64_t h,const uint8_t*p,size_t n){for(size_t i=0;i<n;i++)h=(h^p[i])*P;return h;}
typedef uint64_t F(const uint8_t*,size_t,uint64_t,uint8_t*);
int main(int c,char**v){if(c<2)return 2;static char b[1<<16];FILE*f=fopen(v[1],"rb");size_t z=fread(b,1,sizeof b,f);char*m=mmap(0,1<<16,7,34,-1,0);int off=16;memcpy(m+off,b,z);F*fn=(F*)(m+off);
 size_t N=1<<20;uint8_t*g=mmap(0,N+8192,3,34,-1,0);mprotect(g,4096,0);mprotect(g+4096+N,4096,0);uint8_t*d=g+4096;for(size_t i=0;i<N;i++)d[i]=rand()>>7;
 int bad=0;uint8_t st=0;for(int i=0;i<40000;i++){size_t n=i&1?rand()%1500:rand()%9000;size_t o=i&2?N-n:rand()%64;uint64_t h=((uint64_t)rand()<<33)^((uint64_t)rand()<<11)^rand();uint8_t one=1,two=2;uint64_t w=plain(h,d+o,n);bad+=w!=fn(d+o,n,h,&st)||w!=fn(d+o,n,h,&one)||w!=fn(d+o,n,h,&two);}printf("bad %d state %d\n",bad,st);
 for(size_t n=128;n<=N;n*=n<8192?2:128){double best=1e9;for(int i=0;i<200;i++){struct timespec a,c;clock_gettime(1,&a);volatile uint64_t r=0;for(size_t k=0;k<N/n;k++)r^=fn(d+k*n,n,3,&st);clock_gettime(1,&c);double t=(c.tv_sec-a.tv_sec)*1e3+(c.tv_nsec-a.tv_nsec)/1e6;if(t<best)best=t;}printf("n=%zu %.3f ms/MiB\n",n,best);}return bad!=0;}
