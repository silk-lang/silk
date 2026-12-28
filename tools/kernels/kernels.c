#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <stdint.h>
#define N 256
#define NI __attribute__((noinline))
typedef uint8_t u8; typedef uint32_t u32; typedef uint64_t u64;
static double A[N][N],B[N][N],C_[N][N],V[N*N],W[N*N]; static float F[N*N],G[N*N],H[N*N]; static u8 S[N*N*4],T[N*N*4],U[N*N*4]; static int I[N*N],J[N*N],K[N*N]; static u64 rs=88172645463325252ull;
static u32 rnd(void){rs^=rs<<13;rs^=rs>>7;rs^=rs<<17;return (u32)(rs>>16);}
static void fill(void){for(int i=0;i<N*N;i++){V[i]=rnd()%1000/7.0;W[i]=rnd()%1000/9.0;F[i]=rnd()%100/3.0f;G[i]=rnd()%100/5.0f;I[i]=rnd()%100000;J[i]=rnd()%(N*N);}for(int i=0;i<N;i++)for(int j=0;j<N;j++){A[i][j]=rnd()%10;B[i][j]=rnd()%10;}for(int i=0;i<N*N*4;i++)S[i]=rnd()%97?rnd()%64+32:'\n';}
NI double k0(int n){for(int i=0;i<n;i++)for(int j=0;j<n;j++){double s=0;for(int k=0;k<n;k++)s+=A[i][k]*B[k][j];C_[i][j]=s;}return C_[n/2][n/3];}
NI double k1(int n){for(int i=0;i<n;i++)for(int k=0;k<n;k++){double x=A[i][k];for(int j=0;j<n;j++)C_[i][j]+=x*B[k][j];}return C_[n/2][n/3];}
NI double k2(const double*restrict a,const double*restrict b,int n){double s=0;for(int i=0;i<n;i++)s+=a[i]*b[i];return s;}
NI void k3(const u8*s,u8*d,int w,int h){static const int kx[3][3]={{1,2,1},{2,4,2},{1,2,1}};for(int y=1;y<h-1;y++)for(int x=1;x<w-1;x++){int a=0;for(int j=0;j<3;j++)for(int i=0;i<3;i++)a+=kx[j][i]*s[(y+j-1)*w+x+i-1];d[y*w+x]=(u8)(a>>4);}}
NI void k4(const u8*s,u8*d,int n){for(int i=0;i<n;i++){int r=s[4*i],g=s[4*i+1],b=s[4*i+2];int y=(r*77+g*150+b*29+128)>>8;d[4*i]=d[4*i+1]=d[4*i+2]=(u8)y;d[4*i+3]=s[4*i+3];}}
NI void k5(const u8*s,const u8*o,u8*d,int n){for(int i=0;i<n;i++){int a=o[4*i+3];for(int c=0;c<4;c++)d[4*i+c]=(u8)((o[4*i+c]*a+s[4*i+c]*(255-a)+127)/255);}}
NI void k6(int*a,int n){for(int i=1;i<n;i++){int x=a[i],j=i-1;while(j>=0&&a[j]>x){a[j+1]=a[j];j--;}a[j+1]=x;}}
NI void k7(int*a,int l,int r){while(l<r){int p=a[(l+r)/2],i=l,j=r;while(i<=j){while(a[i]<p)i++;while(a[j]>p)j--;if(i<=j){int t=a[i];a[i]=a[j];a[j]=t;i++;j--;}}if(j-l<r-i){k7(a,l,j);l=i;}else{k7(a,i,r);r=j;}}}
NI void k8(int*a,int n){for(int s=n/2-1;s>=0;s--)for(int i=s;;){int c=2*i+1;if(c>=n)break;if(c+1<n&&a[c+1]>a[c])c++;if(a[i]>=a[c])break;int t=a[i];a[i]=a[c];a[c]=t;i=c;}for(int e=n-1;e>0;e--){int t=a[0];a[0]=a[e];a[e]=t;for(int i=0;;){int c=2*i+1;if(c>=e)break;if(c+1<e&&a[c+1]>a[c])c++;if(a[i]>=a[c])break;t=a[i];a[i]=a[c];a[c]=t;i=c;}}}
NI u32 k9(const u8*s,int n){u32 h=2166136261u;for(int i=0;i<n;i++){h^=s[i];h*=16777619;}return h;}
NI u32 k10(const u8*s,int n){static u32 t[256];if(!t[1])for(u32 i=0;i<256;i++){u32 c=i;for(int k=0;k<8;k++)c=c&1?0xEDB88320u^(c>>1):c>>1;t[i]=c;}u32 c=~0u;for(int i=0;i<n;i++)c=t[(c^s[i])&255]^(c>>8);return ~c;}
NI u32 k11(const u8*s,int n){u32 a=1,b=0;for(int i=0;i<n;i++){a=(a+s[i])%65521;b=(b+a)%65521;}return b<<16|a;}
NI int k12(const u8*s,int n){int w=0,l=0,in=0;for(int i=0;i<n;i++){if(s[i]=='\n')l++;if(s[i]==' '||s[i]=='\n'||s[i]=='\t')in=0;else if(!in){in=1;w++;}}return w*1000+l;}
NI int k13(const u8*s,int n,const u8*p,int m){int c=0;for(int i=0;i+m<=n;i++){int j=0;while(j<m&&s[i+j]==p[j])j++;if(j==m)c++;}return c;}
NI void k14(const u8*s,u8*d,int n){for(int i=0;i<n;i++){u8 c=s[i];if(c>='a'&&c<='z')c-=32;d[i]=c;}}
NI void k15(int*h,const u8*s,int n){for(int i=0;i<256;i++)h[i]=0;for(int i=0;i<n;i++)h[s[i]]++;for(int i=1;i<256;i++)h[i]+=h[i-1];}
NI int k16(u8*f,int n){int c=0;memset(f,1,n);for(int i=2;i<n;i++){if(!f[i])continue;c++;for(long j=(long)i*i;j<n;j+=i)f[j]=0;}return c;}
NI void k17(const double*s,double*d,int n){for(int y=1;y<n-1;y++)for(int x=1;x<n-1;x++)d[y*n+x]=0.25*(s[(y-1)*n+x]+s[(y+1)*n+x]+s[y*n+x-1]+s[y*n+x+1]);}
NI void k18(const double*s,double*d,int n){for(int y=0;y<n;y++)for(int x=0;x<n;x++)d[x*n+y]=s[y*n+x];}
NI float k19(const float*a,const float*b,float*c,int n){float m=-1e9f;for(int i=0;i<n;i++){float x=a[i]*b[i]+1.5f;c[i]=x;if(x>m)m=x;}return m;}
NI int k20(const char*a,const char*b,int n,int m){static int d[2][1024];int*p=d[0],*q=d[1];for(int j=0;j<=m;j++)p[j]=j;for(int i=1;i<=n;i++){q[0]=i;for(int j=1;j<=m;j++){int x=p[j-1]+(a[i-1]!=b[j-1]);if(p[j]+1<x)x=p[j]+1;if(q[j-1]+1<x)x=q[j-1]+1;q[j]=x;}int*t=p;p=q;q=t;}return p[m];}
NI long k21(const int*n,int s,int c){long r=0;for(int i=0;i<c;i++){s=n[s];r+=s;}return r;}
typedef struct{float p[3],v[3];}P; static P Q[4096];
NI void k22(P*q,int n,float t){for(int i=0;i<n;i++){float d=0;for(int k=0;k<3;k++){q[i].p[k]+=q[i].v[k]*t;d+=q[i].p[k]*q[i].p[k];}if(d>100.0f)for(int k=0;k<3;k++)q[i].v[k]=-q[i].v[k];}}
NI void k23(const u8*k,int kn,u8*d,int n){u8 s[256];for(int i=0;i<256;i++)s[i]=(u8)i;for(int i=0,j=0;i<256;i++){j=(j+s[i]+k[i%kn])&255;u8 t=s[i];s[i]=s[j];s[j]=t;}for(int c=0,i=0,j=0;c<n;c++){i=(i+1)&255;j=(j+s[i])&255;u8 t=s[i];s[i]=s[j];s[j]=t;d[c]^=s[(s[i]+s[j])&255];}}
NI u32 k24(u32*b,const u8*p,int n){u32 r=0;for(;n>=64;n-=64,p+=64){u32 w[64];for(int i=0;i<16;i++)w[i]=(u32)p[4*i]<<24|p[4*i+1]<<16|p[4*i+2]<<8|p[4*i+3];for(int i=16;i<64;i++){u32 a=w[i-15],c=w[i-2];w[i]=w[i-16]+w[i-7]+((a>>7|a<<25)^(a>>18|a<<14)^a>>3)+((c>>17|c<<15)^(c>>19|c<<13)^c>>10);}for(int i=0;i<64;i++)r=(r<<5|r>>27)+w[i]+b[i&7];b[r&7]^=r;}return r;}
NI int k25(const int*a,int n,const int*x,int m){int s=0;for(int i=0;i<m;i++){int l=0,h=n;while(l<h){int c=(l+h)>>1;if(a[c]<x[i])l=c+1;else h=c;}s+=l;}return s;}
NI int k26(const u8*s,int n,u8*d){int o=0;for(int i=0;i<n;){int r=1;while(i+r<n&&r<255&&s[i+r]==s[i])r++;d[o++]=(u8)r;d[o++]=s[i];i+=r;}return o;}
NI void k27(double*re,double*im,int n){for(int l=n/2;l>=1;l/=2)for(int s=0;s<n;s+=2*l)for(int i=0;i<l;i++){double a=re[s+i],b=im[s+i],c=re[s+i+l],e=im[s+i+l];re[s+i]=a+c;im[s+i]=b+e;re[s+i+l]=a-c;im[s+i+l]=(b-e)*0.5;}}
NI int k28(const int*w,const int*v,int n,int c){static int b[5000];memset(b,0,sizeof b);for(int i=0;i<n;i++)for(int j=c;j>=w[i];j--){int x=b[j-w[i]]+v[i];if(x>b[j])b[j]=x;}return b[c];}
NI void k29(int*g,int n){for(int k=0;k<n;k++)for(int i=0;i<n;i++)for(int j=0;j<n;j++){int d=g[i*n+k]+g[k*n+j];if(d<g[i*n+j])g[i*n+j]=d;}}
NI int k30(const u8*s,int n,char*d){static const char t[]="0123456789abcdef";int o=0;for(int i=0;i<n;i++){d[o++]=t[s[i]>>4];d[o++]=t[s[i]&15];if(i%16==15)d[o++]='\n';}return o;}
NI void k31(const u8*s,u8*d,int n){int a[4]={0};for(int c=0;c<4;c++)a[c]=s[c]*5;for(int i=2;i<n-3;i++){for(int c=0;c<4;c++){a[c]+=s[4*(i+3)+c]-s[4*(i-2)+c];d[4*i+c]=(u8)((unsigned)a[c]/5);}}}
int main(int c,char**v){int k=atoi(v[1]);double r=0;fill();int n=N*N;for(int i=0;i<4096;i++)for(int j=0;j<3;j++){Q[i].p[j]=F[3*i+j];Q[i].v[j]=G[3*i+j]-9;}
switch(k){case 0:r=k0(100);break;case 1:r=k1(110);break;case 2:for(int i=0;i<20;i++)r+=k2(V,W,n);break;case 3:for(int i=0;i<3;i++)k3(S,T,N,N);r=T[777];break;case 4:for(int i=0;i<10;i++)k4(S,T,n);break;case 5:for(int i=0;i<3;i++)k5(S,S+4,T,n-1);break;case 6:k6(I,1500);break;case 7:k7(I,0,n-1);break;case 8:k8(I,20000);break;case 9:r=k9(S,4*n);break;case 10:r=k10(S,4*n);break;case 11:r=k11(S,4*n);break;case 12:r=k12(S,4*n);break;case 13:r=k13(S,4*n,(u8*)"AB",2);break;case 14:k14(S,T,4*n);break;case 15:k15(K,S,4*n);break;case 16:r=k16(T,4*n);break;case 17:for(int i=0;i<10;i++)k17(V,W,N);break;case 18:for(int i=0;i<10;i++)k18(V,W,N);break;case 19:for(int i=0;i<10;i++)r+=k19(F,G,H,n);break;case 20:r=k20((char*)S,(char*)S+3000,900,900);break;case 21:r=k21(J,1,500000);break;case 22:for(int i=0;i<30;i++)k22(Q,4096,0.01f);r=Q[5].p[1];break;case 23:k23(S,16,T,4*n);break;case 24:{u32 b[8]={1,2,3,4,5,6,7,8};r=k24(b,S,4*n);}break;case 25:k7(I,0,n-1);r=k25(I,n,J,30000);break;case 26:r=k26(S,4*n,(u8*)malloc(8*n));break;case 27:for(int i=0;i<3;i++)k27(V,W,16384);break;case 28:{for(int i=0;i<300;i++){I[i]=I[i]%200+1;J[i]%=500;}r=k28(I,J,300,4000);}break;case 29:k29(I,110);break;case 30:r=k30(S,3*n,(char*)malloc(8*n));break;case 31:for(int i=0;i<4;i++)k31(S,T,n);break;}
u64 h=0;for(int i=0;i<4*n;i++)h=h*31+T[i];for(int i=0;i<n;i++)h=h*31+(u32)I[i]+(u32)K[i]+(u32)(long)(W[i]*64)+(u32)(long)(V[i]*64)+(u32)(long)H[i];for(int i=0;i<N;i++)for(int j=0;j<N;j++)h=h*31+(u32)(long)C_[i][j];
printf("%d %.6g %llx\n",k,r,(unsigned long long)h);return 0;}
