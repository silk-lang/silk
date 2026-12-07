/* At -O2, jump threading sends several switch cases (and both arms of a branch) straight into
   one block with different constants; each edge needs its own phi input, or the token kinds
   come out wrong and the default arm sees "=". Reduced from SQLite FTS5's fts5ExprGetToken. */
#include <string.h>
#include <stdio.h>
typedef unsigned char u8;
typedef struct { const char *p; int n; } Tok;
static int errs;
__attribute__((noinline)) static void perr(void *p, const char *fmt, const char *z) { (void)p; errs++; printf(fmt, z); printf("\n"); }
static int isBare(char t){
  u8 a[128] = {
    0,0,0,0,0,0,0,0, 0,0,0,0,0,0,0,0, 0,0,0,0,0,0,0,0, 0,0,1,0,0,0,0,0,
    0,0,0,0,0,0,0,0, 0,0,0,0,0,0,0,0, 1,1,1,1,1,1,1,1, 1,1,0,0,0,0,0,0,
    0,1,1,1,1,1,1,1, 1,1,1,1,1,1,1,1, 1,1,1,1,1,1,1,1, 1,1,1,0,0,0,0,1,
    0,1,1,1,1,1,1,1, 1,1,1,1,1,1,1,1, 1,1,1,1,1,1,1,1, 1,1,1,0,0,0,0,0 };
  return (t & 0x80) || a[(int)t];
}
static int isSp(char t){ return t==' '||t=='\t'||t=='\n'||t=='\r'; }
__attribute__((noinline)) int getTok(void *pParse, const char **pz, Tok *pToken){
  const char *z = *pz; int tok;
  while( isSp(*z) ) z++;
  pToken->p = z; pToken->n = 1;
  switch( *z ){
    case '(': tok = 10; break; case ')': tok = 11; break; case '{': tok = 12; break;
    case '}': tok = 13; break; case ':': tok = 5; break; case ',': tok = 14; break;
    case '+': tok = 7; break; case '*': tok = 15; break; case '-': tok = 4; break;
    case '^': tok = 8; break; case '\0': tok = 0; break;
    case '"': {
      const char *z2; tok = 9;
      for(z2=&z[1]; 1; z2++){
        if( z2[0]=='"' ){ z2++; if( z2[0]!='"' ) break; }
        if( z2[0]=='\0' ){ perr(pParse, "unterminated string", ""); return 0; }
      }
      pToken->n = (z2 - z); break;
    }
    default: {
      const char *z2;
      if( isBare(z[0])==0 ){ perr(pParse, "fts5: syntax error near \"%.1s\"", z); return 0; }
      tok = 9;
      for(z2=&z[1]; isBare(*z2); z2++);
      pToken->n = (z2 - z);
      if( pToken->n==2 && memcmp(pToken->p, "OR", 2)==0 )  tok = 1;
      if( pToken->n==3 && memcmp(pToken->p, "NOT", 3)==0 ) tok = 3;
      if( pToken->n==3 && memcmp(pToken->p, "AND", 3)==0 ) tok = 2;
      break;
    }
  }
  *pz = &pToken->p[pToken->n];
  return tok;
}
int main(void){
  const char *in[] = {"quick", "  quick AND fox", "\"a b\" OR c", "(x) NOT y*", "^a:b,c+d-e{f}"};
  int sum = 0;
  for (int i = 0; i < 5; i++) {
    const char *z = in[i]; Tok t; int k;
    do { k = getTok(0, &z, &t); sum = sum * 31 + k * 7 + t.n; } while (k != 0 && !errs);
  }
  if (errs) return 1;
  if (sum != 1054686182) return 2;
  return 42;
}
