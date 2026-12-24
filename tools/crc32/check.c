/* Checks the block that generate.py assembles against the plain loop, for every path this CPU has: both bit
   orders, tables of random polynomials and tables no polynomial makes, random lengths and starts, with
   unreadable pages around the data and around tables shorter than 256 entries. Then times it.
   Usage: cc -O2 check.c -o check && ./check BLOCK   (BLOCK=file python3 generate.py saves it) */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <sys/mman.h>
#include <stdint.h>
typedef uint32_t F(const uint8_t*,size_t,uint32_t,const uint32_t*,uint8_t*,int);
static uint32_t r32(void){return (uint32_t)rand()<<16^rand();}
__attribute__((noinline)) static uint32_t plain(const uint8_t*p,size_t n,uint32_t c,const uint32_t*t,int low){
 for(size_t i=0;i<n;i++)c=low?(c>>8)^t[(c^p[i])&255]:(c<<8)^t[(c>>24)^p[i]];return c;}
static void table(uint32_t*t,uint32_t p,int low){for(uint32_t i=0;i<256;i++){uint32_t c=low?i:i<<24;for(int k=0;k<8;k++)c=low?(c&1?c>>1^p:c>>1):(c>>31?c<<1^p:c<<1);t[i]=c;}}
int main(int c,char**v){if(c<2)return 2;static char b[1<<16];FILE*f=fopen(v[1],"rb");size_t z=fread(b,1,sizeof b,f);
 char*m=mmap(0,1<<16,7,34,-1,0);memcpy(m+32,b,z);F*fn=(F*)(m+32);
 size_t N=1<<20;uint8_t*g=mmap(0,N+8192,3,34,-1,0);mprotect(g,4096,0);mprotect(g+4096+N,4096,0);uint8_t*d=g+4096;for(size_t i=0;i<N;i++)d[i]=rand()>>7;
 char*tp=mmap(0,16384,3,34,-1,0);mprotect(tp,4096,0);mprotect(tp+12288,4096,0);
 int bad=0;uint8_t st=0;static const uint32_t P[]={0x04C11DB7,0xEDB88320,0x82F63B78,0x1EDC6F41,0,1,0x80000000u,0xffffffffu};
 for(int i=0;i<60000;i++){int low=i&1,kind=rand()%8;size_t n=i&2?512+rand()%700:512+rand()%9000,o=i&4?N-n:rand()%64;
  uint32_t*t=(uint32_t*)(tp+4096+(rand()%4==0?3072+rand()%1024:rand()%7168))
  ;t=(uint32_t*)((uintptr_t)t&~(uintptr_t)(rand()%8?3:0));table(t,rand()&1?P[rand()%8]:r32(),low);
  if(kind==0)t[rand()%256]^=1u<<rand()%32;
  if(kind==1&&(i&6)!=6){for(int k=0;k<256;k++)t[k]=r32();}
  uint32_t h=r32();uint32_t w=plain(d+o,n,h,t,low);
  for(int s=0;s<4;s++){if(s>st&&s)continue;uint8_t e=s;uint32_t got=fn(d+o,n,h,t,&e,low);if(s==0)st=e;if(got!=w&&bad++<5)printf("state %d low %d n %zu kind %d: %x not %x\n",s,low,n,kind,got,w);}}
 /* Data that only leads to the entries that can be read. */
 for(int i=0;i<4000;i++){int low=i&1,end=i>>1&1,k=1+rand()%255;uint32_t*t=(uint32_t*)(end?tp+12288-4*k:tp+4096-4*(256-k));static uint8_t q[4096];size_t n=512+rand()%3000;
  int at=end?0:256-k;for(int j=0;j<k;j++)t[at+j]=low?r32():r32();uint32_t h=r32(),x=h;
  for(size_t j=0;j<n;j++){unsigned want=at+rand()%k;q[j]=low?(x^want)&255:x>>24^want;x=low?(x>>8)^t[want]:(x<<8)^t[want];}
  for(int s=1;s<=st;s++){uint8_t e=s;bad+=fn(q,n,h,t,&e,low)!=x;}}
 printf("bad %d state %d\n",bad,st);uint32_t t[256];table(t,0xEDB88320,1);
 for(int s=1;s<=st;s++)for(size_t n=512;n<=N;n*=n<4096?2:16){double best=1e9;uint8_t e=s;for(int i=0;i<30;i++){struct timespec a,y;clock_gettime(1,&a);volatile uint32_t r=0;for(size_t k=0;k<N/n;k++)r^=fn(d+k*n,n,3,t,&e,1);clock_gettime(1,&y);double u=(y.tv_sec-a.tv_sec)*1e3+(y.tv_nsec-a.tv_nsec)/1e6;if(u<best)best=u;}printf("state %d n=%zu %.4f ms/MiB\n",s,n,best);}return bad!=0;}
