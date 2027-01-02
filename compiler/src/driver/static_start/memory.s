# The entry point, the system call stub and the memory functions of the static start-up code.
# See `start.c`. SSE2 is used, which every x86-64 processor has, so nothing has to be detected, except for
# long moves and fills in loops: with AVX they take half the time, which pays for asking the processor once.
# The `rep` forms are the fastest ones for long blocks on processors since 2013 or so.
.intel_syntax noprefix
.section .text._start,"ax",@progbits
.globl _start
.type _start,@function
.p2align 4
_start:
  xor ebp, ebp
  mov rdi, rsp
  and rsp, -16
  call __silk_rt_start
  hlt
.size _start,.-_start

# long __silk_rt_syscall(long a, long b, long c, long d, long e, long f, long number)
.section .text.__silk_rt_syscall,"ax",@progbits
.globl __silk_rt_syscall
.type __silk_rt_syscall,@function
.p2align 4
__silk_rt_syscall:
  mov r10, rcx
  mov rax, [rsp+8]
  syscall
  ret
.size __silk_rt_syscall,.-__silk_rt_syscall

# Whether `memmove` and `memset` can use AVX: 0 is not known yet, 1 no, 2 yes.
.section .bss.memory_wide,"aw",@nobits
.type memory_wide,@object
memory_wide:
  .zero 1
.size memory_wide,1

# The first long move or fill asks and starts again. FMA came together with fast unaligned access to 32 bytes.
.macro ask_wide again
  push rbx
  push rdx
  mov eax, 1
  xor ecx, ecx
  cpuid
  mov r8d, 1
  and ecx, 0x18001000
  cmp ecx, 0x18001000
  jne 42f
  xor ecx, ecx
  xgetbv
  and eax, 6
  cmp eax, 6
  jne 42f
  mov r8d, 2
42:
  mov byte ptr [rip+memory_wide], r8b
  pop rdx
  pop rbx
  jmp \again
.endm

.section .text.memmove,"ax",@progbits
.globl memmove
.globl memcpy
.type memmove,@function
.type memcpy,@function
.p2align 5
memcpy:
memmove:
  mov rax, rdi
  cmp rdx, 16
  jb 1f
  movups xmm0, [rsi]
  movups xmm1, [rsi+rdx-16]
  cmp rdx, 32
  ja 5f
  movups [rdi], xmm0
  movups [rdi+rdx-16], xmm1
  ret
1: # 0..15
  cmp edx, 8
  jb 2f
  mov rcx, [rsi]
  mov rsi, [rsi+rdx-8]
  mov [rdi], rcx
  mov [rdi+rdx-8], rsi
  ret
2: # 0..7
  cmp edx, 4
  jb 3f
  mov ecx, [rsi]
  mov esi, [rsi+rdx-4]
  mov [rdi], ecx
  mov [rdi+rdx-4], esi
  ret
3: # 0..3
  cmp edx, 1
  jb 9f
  movzx ecx, byte ptr [rsi]
  je 4f
  movzx esi, word ptr [rsi+rdx-2]
  mov [rdi+rdx-2], si
4:
  mov [rdi], cl
9:
  ret
5: # above 32
  movups xmm2, [rsi+16]
  movups xmm3, [rsi+rdx-32]
  cmp rdx, 64
  ja 6f
  movups [rdi], xmm0
  movups [rdi+16], xmm2
  movups [rdi+rdx-32], xmm3
  movups [rdi+rdx-16], xmm1
  ret
6: # above 64
  movups xmm4, [rsi+rdx-48]
  movups xmm5, [rsi+rdx-64]
  cmp rdx, 128
  ja 7f
  movups xmm6, [rsi+32]
  movups xmm7, [rsi+48]
  movups [rdi], xmm0
  movups [rdi+16], xmm2
  movups [rdi+32], xmm6
  movups [rdi+48], xmm7
  movups [rdi+rdx-64], xmm5
  movups [rdi+rdx-48], xmm4
  movups [rdi+rdx-32], xmm3
  movups [rdi+rdx-16], xmm1
  ret
7: # above 128: first 16 bytes in xmm0, last 64 in xmm5,4,3,1
  mov rcx, rdi
  sub rcx, rsi
  je 9b
  cmp rcx, rdx
  jb 8f
  cmp rdx, 2048
  jae 10f
11: # upwards
  mov r9, rsi
  sub r9, rdi
  cmp rdx, 512
  jae 20f
14:
  lea r8, [rdi+rdx-64]
  lea rcx, [rdi+16]
  and rcx, -16
12:
  movups xmm2, [rcx+r9]
  movups xmm6, [rcx+r9+16]
  movups xmm7, [rcx+r9+32]
  movups xmm8, [rcx+r9+48]
  movaps [rcx], xmm2
  movaps [rcx+16], xmm6
  movaps [rcx+32], xmm7
  movaps [rcx+48], xmm8
  add rcx, 64
  cmp rcx, r8
  jb 12b
  movups [r8], xmm5
  movups [r8+16], xmm4
  movups [r8+32], xmm3
  movups [r8+48], xmm1
  movups [rax], xmm0
  ret
10: # string copy unless the source starts inside the target
  neg rcx
  cmp rcx, rdx
  jb 11b
  movups xmm1, [rsi+16]
  movups xmm2, [rsi+32]
  movups xmm3, [rsi+48]
  add rdi, 64
  and rdi, -64
  mov r8, rax
  sub r8, rdi
  sub rsi, r8
  lea rcx, [rdx+r8]
  rep movsb
  movups [rax], xmm0
  movups [rax+16], xmm1
  movups [rax+32], xmm2
  movups [rax+48], xmm3
  ret
8: # downwards: the target starts inside the source
  movups xmm4, [rsi+32]
  movups xmm5, [rsi+48]
  movups xmm2, [rsi+16]
  mov r9, rsi
  sub r9, rdi
  cmp rdx, 256
  jae 30f
15:
  lea r8, [rdi+64]
  lea rcx, [rdi+rdx-1]
  and rcx, -16
13:
  movups xmm3, [rcx+r9-16]
  movups xmm6, [rcx+r9-32]
  movups xmm7, [rcx+r9-48]
  movups xmm8, [rcx+r9-64]
  movaps [rcx-16], xmm3
  movaps [rcx-32], xmm6
  movaps [rcx-48], xmm7
  movaps [rcx-64], xmm8
  sub rcx, 64
  cmp rcx, r8
  ja 13b
  movups [rdi+rdx-16], xmm1
  movups [rdi], xmm0
  movups [rdi+16], xmm2
  movups [rdi+32], xmm4
  movups [rdi+48], xmm5
  ret
20: # upwards with AVX
  cmp byte ptr [rip+memory_wide], 1
  je 14b
  jb 40f
  vmovups ymm0, [rsi]
  vmovups ymm1, [rsi+rdx-32]
  vmovups ymm3, [rsi+rdx-64]
  lea r8, [rdi+rdx-64]
  lea rcx, [rdi+32]
  and rcx, -32
21:
  vmovups ymm2, [rcx+r9]
  vmovups ymm4, [rcx+r9+32]
  vmovaps [rcx], ymm2
  vmovaps [rcx+32], ymm4
  add rcx, 64
  cmp rcx, r8
  jb 21b
  vmovups [r8], ymm3
  vmovups [r8+32], ymm1
  vmovups [rax], ymm0
  vzeroupper
  ret
30: # downwards with AVX
  cmp byte ptr [rip+memory_wide], 1
  je 15b
  jb 40f
  vmovups ymm0, [rsi]
  vmovups ymm2, [rsi+32]
  vmovups ymm1, [rsi+rdx-32]
  lea r8, [rdi+64]
  lea rcx, [rdi+rdx-1]
  and rcx, -32
31:
  vmovups ymm3, [rcx+r9-32]
  vmovups ymm4, [rcx+r9-64]
  vmovaps [rcx-32], ymm3
  vmovaps [rcx-64], ymm4
  sub rcx, 64
  cmp rcx, r8
  ja 31b
  vmovups [rdi+rdx-32], ymm1
  vmovups [rdi], ymm0
  vmovups [rdi+32], ymm2
  vzeroupper
  ret
40:
  ask_wide memmove
.size memmove,.-memmove
.size memcpy,.-memcpy

.section .text.memset,"ax",@progbits
.globl memset
.type memset,@function
.p2align 5
memset:
  mov rax, rdi
  movzx esi, sil
  mov rcx, 0x0101010101010101
  imul rcx, rsi
  cmp rdx, 16
  jb 1f
  movq xmm0, rcx
  punpcklqdq xmm0, xmm0
  cmp rdx, 32
  ja 4f
  movups [rdi], xmm0
  movups [rdi+rdx-16], xmm0
  ret
1:
  cmp edx, 8
  jb 2f
  mov [rdi], rcx
  mov [rdi+rdx-8], rcx
  ret
2:
  cmp edx, 4
  jb 3f
  mov [rdi], ecx
  mov [rdi+rdx-4], ecx
  ret
3:
  test edx, edx
  je 9f
  mov [rdi], cl
  cmp edx, 1
  je 9f
  mov [rdi+rdx-2], cx
9:
  ret
4: # above 32
  movups [rdi], xmm0
  movups [rdi+16], xmm0
  cmp rdx, 64
  ja 5f
  movups [rdi+rdx-32], xmm0
  movups [rdi+rdx-16], xmm0
  ret
5: # above 64
  movups [rdi+32], xmm0
  movups [rdi+48], xmm0
  cmp rdx, 2048
  jae 7f
  cmp rdx, 256
  jae 8f
10:
  movups [rdi+rdx-64], xmm0
  movups [rdi+rdx-48], xmm0
  movups [rdi+rdx-32], xmm0
  movups [rdi+rdx-16], xmm0
  cmp rdx, 128
  jbe 9b
  lea r8, [rdi+rdx-64]
  add rdi, 64
  and rdi, -64
6:
  cmp rdi, r8
  jae 9b
  movaps [rdi], xmm0
  movaps [rdi+16], xmm0
  movaps [rdi+32], xmm0
  movaps [rdi+48], xmm0
  add rdi, 64
  jmp 6b
8: # with AVX
  cmp byte ptr [rip+memory_wide], 1
  je 10b
  jb 40f
  vinsertf128 ymm0, ymm0, xmm0, 1
  vmovups [rdi+32], ymm0
  lea r8, [rdi+rdx-64]
  vmovups [r8], ymm0
  vmovups [r8+32], ymm0
  add rdi, 64
  and rdi, -64
11:
  vmovaps [rdi], ymm0
  vmovaps [rdi+32], ymm0
  add rdi, 64
  cmp rdi, r8
  jb 11b
  vzeroupper
  ret
40:
  ask_wide memset
7: # From start to end only, as the kernel maps fresh pages faster in this order
  mov r9, rax
  lea rcx, [rdi+rdx]
  add rdi, 64
  and rdi, -64
  sub rcx, rdi
  mov eax, esi
  rep stosb
  mov rax, r9
  ret
.size memset,.-memset

.section .text.memcmp,"ax",@progbits
.globl memcmp
.globl bcmp
.type memcmp,@function
.type bcmp,@function
.p2align 5
bcmp:
memcmp:
  lea r8, [rdx-16]
  cmp rdx, 16
  jb 4f
  # The first 16 bytes and the next, or the last, 16 at once: which of them differ is hard to predict.
  mov ecx, 16
  cmp r8, rcx
  cmovb rcx, r8
  movups xmm0, [rdi]
  movups xmm1, [rsi]
  movups xmm2, [rdi+rcx]
  movups xmm3, [rsi+rcx]
  pcmpeqb xmm0, xmm1
  pcmpeqb xmm2, xmm3
  pmovmskb eax, xmm0
  pmovmskb r9d, xmm2
  shl r9d, 16
  or eax, r9d
  inc eax
  jz 13f
  bsf eax, eax
  lea ecx, [rax+rcx-16]
  cmp eax, 16
  cmovae eax, ecx
  movzx ecx, byte ptr [rsi+rax]
  movzx eax, byte ptr [rdi+rax]
  sub eax, ecx
  ret
13:
  cmp rdx, 32
  jbe 11f
  mov ecx, 32
  lea r9, [rdx-64]
  cmp rdx, 112
  jae 2f
  cmp rcx, r8
  jb 1f
  jmp 12f
2: # 64 at a time, up to a difference
  movups xmm0, [rdi+rcx]
  movups xmm1, [rdi+rcx+16]
  movups xmm2, [rdi+rcx+32]
  movups xmm3, [rdi+rcx+48]
  movups xmm4, [rsi+rcx]
  movups xmm5, [rsi+rcx+16]
  movups xmm6, [rsi+rcx+32]
  movups xmm7, [rsi+rcx+48]
  pcmpeqb xmm0, xmm4
  pcmpeqb xmm1, xmm5
  pcmpeqb xmm2, xmm6
  pcmpeqb xmm3, xmm7
  pand xmm0, xmm1
  pand xmm2, xmm3
  pand xmm0, xmm2
  pmovmskb eax, xmm0
  cmp eax, 0xffff
  jne 1f
  add rcx, 64
  cmp rcx, r9
  jbe 2b
  cmp rcx, r8
  jae 12f
1:
  movups xmm0, [rdi+rcx]
  movups xmm1, [rsi+rcx]
  pcmpeqb xmm0, xmm1
  pmovmskb eax, xmm0
  sub eax, 0xffff
  jne 3f
  add rcx, 16
  cmp rcx, r8
  jb 1b
12:
  mov rcx, r8
  movups xmm0, [rdi+rcx]
  movups xmm1, [rsi+rcx]
  pcmpeqb xmm0, xmm1
  pmovmskb eax, xmm0
  sub eax, 0xffff
  jne 3f
  ret
3:
  bsf eax, eax
  add rcx, rax
  movzx eax, byte ptr [rdi+rcx]
  movzx edx, byte ptr [rsi+rcx]
  sub eax, edx
  ret
4:
  cmp edx, 8
  jb 6f
  mov rax, [rdi]
  mov rcx, [rsi]
  cmp rax, rcx
  jne 5f
  mov rax, [rdi+rdx-8]
  mov rcx, [rsi+rdx-8]
  cmp rax, rcx
  jne 5f
  xor eax, eax
  ret
5:
  bswap rax
  bswap rcx
  cmp rax, rcx
  sbb eax, eax
  or eax, 1
  ret
6: # Below 8 bytes in one comparison, since where such keys differ is hard to predict.
  cmp edx, 4
  jb 7f
  mov eax, [rdi]
  mov ecx, [rsi]
  mov r8d, [rdi+rdx-4]
  mov r9d, [rsi+rdx-4]
  shl r8, 32
  shl r9, 32
  or rax, r8
  or rcx, r9
  bswap rax
  bswap rcx
  cmp rax, rcx
  seta al
  sbb al, 0
  movsx eax, al
  ret
7: # The first, the middle and the last of up to three bytes
  test edx, edx
  je 11f
  movzx eax, byte ptr [rdi]
  movzx ecx, byte ptr [rsi]
  movzx r8d, byte ptr [rdi+rdx-1]
  movzx r9d, byte ptr [rsi+rdx-1]
  shl eax, 16
  shl ecx, 16
  or eax, r8d
  or ecx, r9d
  shr edx, 1
  movzx r8d, byte ptr [rdi+rdx]
  movzx r9d, byte ptr [rsi+rdx]
  shl r8d, 8
  shl r9d, 8
  or eax, r8d
  or ecx, r9d
  sub eax, ecx
  ret
11:
  xor eax, eax
  ret
.size memcmp,.-memcmp
.size bcmp,.-bcmp

.section .text.strlen,"ax",@progbits
.globl strlen
.type strlen,@function
.p2align 5
strlen:
  mov rax, rdi
  mov ecx, edi
  and rax, -16
  and ecx, 15
  pxor xmm0, xmm0
  pcmpeqb xmm0, [rax]
  pmovmskb edx, xmm0
  shr edx, cl
  test edx, edx
  je 1f
  bsf eax, edx
  ret
1:
  add rax, 16
  pxor xmm0, xmm0
  pcmpeqb xmm0, [rax]
  pmovmskb edx, xmm0
  test edx, edx
  je 1b
  bsf edx, edx
  add rax, rdx
  sub rax, rdi
  ret
.size strlen,.-strlen

.section .text.memchr,"ax",@progbits
.globl memchr
.type memchr,@function
.p2align 5
memchr:
  test rdx, rdx
  je 9f
  movzx esi, sil
  movd xmm1, esi
  punpcklbw xmm1, xmm1
  pshuflw xmm1, xmm1, 0
  punpcklqdq xmm1, xmm1
  mov rax, rdi
  mov ecx, edi
  and rax, -16
  and ecx, 15
  # r8 = one past the last byte, saturated
  mov r8, -1
  add rdx, rdi
  cmovae r8, rdx
  movaps xmm0, [rax]
  pcmpeqb xmm0, xmm1
  pmovmskb edx, xmm0
  shr edx, cl
  shl edx, cl
  test edx, edx
  jne 3f
1:
  add rax, 16
  cmp rax, r8
  jae 9f
  test al, 63
  je 4f
2:
  movaps xmm0, [rax]
  pcmpeqb xmm0, xmm1
  pmovmskb edx, xmm0
  test edx, edx
  je 1b
3:
  bsf edx, edx
  add rax, rdx
  cmp rax, r8
  jae 9f
  ret
4: # whole aligned blocks of 64, which cannot reach into another page
  movaps xmm2, [rax]
  movaps xmm3, [rax+16]
  movaps xmm4, [rax+32]
  movaps xmm5, [rax+48]
  pcmpeqb xmm2, xmm1
  pcmpeqb xmm3, xmm1
  pcmpeqb xmm4, xmm1
  pcmpeqb xmm5, xmm1
  por xmm2, xmm3
  por xmm4, xmm5
  por xmm2, xmm4
  pmovmskb edx, xmm2
  test edx, edx
  jne 2b
  add rax, 64
  jc 9f
  cmp rax, r8
  jb 4b
9:
  xor eax, eax
  ret
.size memchr,.-memchr
.section .note.GNU-stack,"",@progbits
