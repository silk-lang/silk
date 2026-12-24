/* The bulk step of a byte-at-a-time CRC with a table of 256 words:
     low == 0: crc = (crc << 8) ^ t[(crc >> 24) ^ p[i]]
     low == 1: crc = (crc >> 8) ^ t[(crc ^ p[i]) & 255]
   Nothing is known of the table, so the routine first asks whether it is the one some polynomial
   makes, which the entry of the single bit x^0 gives. Then a message is a polynomial whose
   remainder is wanted, and blocks far apart can be added after multiplying one by the remainder of
   x to their distance. Any other table, and any processor without carry-less products, gets the
   plain loop. The loop reads one entry of the table for certain, and so the page that entry is in;
   the check reads another page only once the data has led there too. */
#include <stddef.h>
#include <stdint.h>
#include <cpuid.h>
#include <immintrin.h>
typedef __m128i X;typedef __m512i Z;
#define IN __attribute__((always_inline)) static inline
#define SSE __attribute__((target("pclmul,ssse3,sse4.1")))
#define AVX __attribute__((target("avx512f,avx512bw,avx512dq,avx512vl,vpclmulqdq,pclmul,sse4.1")))
IN uint32_t step(uint32_t c,uint8_t b,const uint32_t*t,int low){return low?(c>>8)^t[(c^b)&255]:(c<<8)^t[(c>>24)^b];}
IN uint32_t plain(const uint8_t*p,size_t n,uint32_t c,const uint32_t*t,int low){
 if(low)for(;n;n--)c=step(c,*p++,t,1);else for(;n;n--)c=step(c,*p++,t,0);return c;}
/* 1: nothing, 2: carry-less products, 3: also of four pairs at once. */
__attribute__((noinline)) static int probe(uint8_t*state){unsigned a,b,c,d,r=1;
 if(__get_cpuid_max(0,0)>=7){__cpuid(1,a,b,c,d);if((c&(1u<<1|1u<<9|1u<<19))==(1u<<1|1u<<9|1u<<19)){r=2;
  if(c&1u<<27){unsigned lo,hi;__asm__("xgetbv":"=a"(lo),"=d"(hi):"c"(0));__cpuid_count(7,0,a,b,c,d);
   const unsigned B=1u<<16|1u<<17|1u<<30|1u<<31;if((lo&0xe6)==0xe6&&(b&B)==B&&(c&1u<<10))r=3;}}}
 *state=r;return r;}
/* Multiplying by x moves a register one place and takes the polynomial off when a bit falls out. */
IN int made(const uint32_t*t,int low){uint32_t p=t[low?128:1],bad=t[0];
 if(low)for(int i=0;i<128;i++){uint32_t v=t[2*i];bad|=t[i]^(v>>1^(-(v&1)&p));bad|=t[2*i+1]^v^t[1];}
 else for(int i=0;i<128;i++){uint32_t v=t[i];v=v<<1^(-(v>>31)&p);bad|=t[2*i]^v;bad|=t[2*i+1]^v^p;}
 return !bad;}
/* The remainder of a product of two remainders. */
SSE IN uint32_t mul(uint32_t a,uint32_t b,const uint32_t*t,int low){
 uint64_t r=_mm_cvtsi128_si64(_mm_clmulepi64_si128(_mm_cvtsi32_si128(a),_mm_cvtsi32_si128(b),0));
 if(low)r<<=1;uint32_t c=low?r:r>>32;for(int i=0;i<4;i++)c=step(c,0,t,low);return c^(low?r>>32:r);}
/* k[i]: what the half of a block nearer the end is multiplied by, and the other half, to move it 128, 512
   and 2048 bits. With the low bit first, a product comes out one place off and its short factor 32. */
SSE IN void powers(uint32_t k[3][2],const uint32_t*t,int low){
 uint32_t p=t[low?128:1],x64=0,x128,x256,x384,x512,x1536;
 x64=mul(p,p,t,low);x128=mul(x64,x64,t,low);x256=mul(x128,x128,t,low);x384=mul(x256,x128,t,low);
 x512=mul(x256,x256,t,low);x1536=mul(mul(x512,x512,t,low),x512,t,low);
 k[0][0]=low?mul(x64,1,t,1):x128;k[0][1]=mul(k[0][0],x64,t,low);
 k[1][0]=mul(k[0][0],x384,t,low);k[1][1]=mul(k[1][0],x64,t,low);
 k[2][0]=mul(k[1][0],x1536,t,low);k[2][1]=mul(k[2][0],x64,t,low);}
/* The first bytes of the message are the highest powers: the high half, or with the low bit first the low one. */
SSE IN X pair(const uint32_t*k,int low){return low?_mm_set_epi64x(k[0],k[1]):_mm_set_epi64x(k[1],k[0]);}
SSE IN X fold(X a,X k,X b){return _mm_xor_si128(_mm_xor_si128(_mm_clmulepi64_si128(a,k,0x00),_mm_clmulepi64_si128(a,k,0x11)),b);}
SSE IN X turn(X a,int low){return low?a:_mm_shuffle_epi8(a,_mm_set_epi64x(0x0001020304050607ll,0x08090a0b0c0d0e0fll));}
SSE IN X load(const uint8_t*p,int low){return turn(_mm_loadu_si128((const X*)p),low);}
SSE IN X first(uint32_t c,int low){return low?_mm_cvtsi32_si128(c):_mm_slli_si128(_mm_cvtsi32_si128(c),12);}
SSE IN uint32_t last(X a,X k,const uint8_t*p,size_t n,const uint32_t*t,int low){
 for(;n>=16;n-=16,p+=16)a=fold(a,k,load(p,low));
 uint8_t b[16];_mm_storeu_si128((X*)b,turn(a,low));return plain(p,n,plain(b,16,0,t,low),t,low);}
SSE IN uint32_t narrow(const uint8_t*p,size_t n,uint32_t c,const uint32_t*t,int low){
 uint32_t k[3][2];powers(k,t,low);const X far=pair(k[1],low),near=pair(k[0],low);
 X a=_mm_xor_si128(load(p,low),first(c,low)),b=load(p+16,low),d=load(p+32,low),e=load(p+48,low);
 for(p+=64,n-=64;n>=64;p+=64,n-=64){a=fold(a,far,load(p,low));b=fold(b,far,load(p+16,low));d=fold(d,far,load(p+32,low));e=fold(e,far,load(p+48,low));}
 return last(fold(fold(fold(a,near,b),near,d),near,e),near,p,n,t,low);}
AVX IN Z fold4(Z a,Z k,Z b){return _mm512_ternarylogic_epi64(_mm512_clmulepi64_epi128(a,k,0x00),_mm512_clmulepi64_epi128(a,k,0x11),b,0x96);}
AVX IN Z load4(const uint8_t*p,int low){Z v=_mm512_loadu_si512(p);
 return low?v:_mm512_shuffle_epi8(v,_mm512_broadcast_i32x4(_mm_set_epi64x(0x0001020304050607ll,0x08090a0b0c0d0e0fll)));}
AVX IN uint32_t wide(const uint8_t*p,size_t n,uint32_t c,const uint32_t*t,int low){
 uint32_t k[3][2];powers(k,t,low);const Z far=_mm512_broadcast_i32x4(pair(k[2],low)),mid=_mm512_broadcast_i32x4(pair(k[1],low));const X near=pair(k[0],low);
 Z a=_mm512_xor_si512(load4(p,low),_mm512_zextsi128_si512(first(c,low))),b=load4(p+64,low),d=load4(p+128,low),e=load4(p+192,low);
 for(p+=256,n-=256;n>=256;p+=256,n-=256){a=fold4(a,far,load4(p,low));b=fold4(b,far,load4(p+64,low));d=fold4(d,far,load4(p+128,low));e=fold4(e,far,load4(p+192,low));}
 a=fold4(fold4(fold4(a,mid,b),mid,d),mid,e);
 for(;n>=64;p+=64,n-=64)a=fold4(a,mid,load4(p,low));
 X r=fold(_mm512_castsi512_si128(a),near,_mm512_extracti32x4_epi32(a,1));r=fold(r,near,_mm512_extracti32x4_epi32(a,2));r=fold(r,near,_mm512_extracti32x4_epi32(a,3));
 _mm256_zeroupper();return last(r,near,p,n,t,low);}
__attribute__((noinline)) SSE static uint32_t narrow0(const uint8_t*p,size_t n,uint32_t c,const uint32_t*t){return narrow(p,n,c,t,0);}
__attribute__((noinline)) SSE static uint32_t narrow1(const uint8_t*p,size_t n,uint32_t c,const uint32_t*t){return narrow(p,n,c,t,1);}
__attribute__((noinline)) AVX static uint32_t wide0(const uint8_t*p,size_t n,uint32_t c,const uint32_t*t){return wide(p,n,c,t,0);}
__attribute__((noinline)) AVX static uint32_t wide1(const uint8_t*p,size_t n,uint32_t c,const uint32_t*t){return wide(p,n,c,t,1);}
/* n is 512 or more. */
uint32_t entry(const uint8_t*p,size_t n,uint32_t c,const uint32_t*t,uint8_t*state,int low){
 int s=*(volatile uint8_t*)state;if(!s)s=probe(state);if(s==1)return plain(p,n,c,t,low);
 uintptr_t edge=((uintptr_t)t|4095)+1;
 if(edge<(uintptr_t)(t+256)){int seen=0;
  while(n&&seen!=3){unsigned i=low?(c^*p)&255:c>>24^*p;seen|=(uintptr_t)(t+i+1)>edge?2:1;if((uintptr_t)(t+i)<edge)seen|=1;c=step(c,*p,t,low);p++;n--;}}
 if(n<256||!made(t,low))return plain(p,n,c,t,low);
 if(s==3)return low?wide1(p,n,c,t):wide0(p,n,c,t);
 return low?narrow1(p,n,c,t):narrow0(p,n,c,t);}
