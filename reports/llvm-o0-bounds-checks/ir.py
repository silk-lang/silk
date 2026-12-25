"""ir.py N DIR: LLVM IR of a function with N checked reads `s += p.c[u]`, one file per form of the check"""
import sys
N, out = int(sys.argv[1]), sys.argv[2]
H='''target datalayout = "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128"
target triple = "x86_64-unknown-linux-gnu"
declare void @fail(i32, i64, i64) noreturn
declare void @check(i32, i64, i64)
declare preserve_mostcc void @checkpm(i32, i64, i64)
declare void @llvm.trap()
define i32 @h(ptr %p, i64 %u) noinline optnone {
entry:
  %s0 = add i32 0, 0
'''
def load(j): return f"  %a{j} = getelementptr i32, ptr %p, i64 %u\n  %v{j} = load i32, ptr %a{j}\n  %s{j+1} = add i32 %s{j}, %v{j}\n"
def w(n,t): open(f'{out}/{n}.{N}.ll','w').write(t)
w('none',H+''.join(load(j) for j in range(N))+f"  ret i32 %s{N}\n}}\n")
w('own',H+''.join(f"  %c{j} = icmp ult i64 %u, 4\n  br i1 %c{j}, label %ok{j}, label %bad{j}\nbad{j}:\n  call void @fail(i32 {j*8}, i64 %u, i64 4)\n  unreachable\nok{j}:\n"+load(j) for j in range(N))+f"  ret i32 %s{N}\n}}\n")
w('owntrap',H+''.join(f"  %c{j} = icmp ult i64 %u, 4\n  br i1 %c{j}, label %ok{j}, label %bad{j}\nbad{j}:\n  call void @llvm.trap()\n  unreachable\nok{j}:\n"+load(j) for j in range(N))+f"  ret i32 %s{N}\n}}\n")
pre=lambda j:'%entry' if j==0 else f'%ok{j-1}'
w('sharedphi',H+''.join(f"  %c{j} = icmp ult i64 %u, 4\n  br i1 %c{j}, label %ok{j}, label %bad\nok{j}:\n"+load(j) for j in range(N))+f"  ret i32 %s{N}\nbad:\n  %w = phi i32 "+', '.join(f"[ {j*8}, {pre(j)} ]" for j in range(N))+"\n  %i = phi i64 "+', '.join(f"[ %u, {pre(j)} ]" for j in range(N))+"\n  %l = phi i64 "+', '.join(f"[ 4, {pre(j)} ]" for j in range(N))+"\n  call void @fail(i32 %w, i64 %i, i64 %l)\n  unreachable\n}\n")
sl="  %slot = alloca i32\n  %si = alloca i64\n  %sl = alloca i64\n"
w('sharedslot',H+sl+''.join(f"  store i32 {j*8}, ptr %slot\n  store i64 %u, ptr %si\n  store i64 4, ptr %sl\n  %c{j} = icmp ult i64 %u, 4\n  br i1 %c{j}, label %ok{j}, label %bad\nok{j}:\n"+load(j) for j in range(N))+f"  ret i32 %s{N}\nbad:\n  %w = load i32, ptr %slot\n  %i = load i64, ptr %si\n  %l = load i64, ptr %sl\n  call void @fail(i32 %w, i64 %i, i64 %l)\n  unreachable\n}}\n")
w('call',H+''.join(f"  call void @check(i32 {j*8}, i64 %u, i64 4)\n"+load(j) for j in range(N))+f"  ret i32 %s{N}\n}}\n")
w('callpm',H+''.join(f"  call preserve_mostcc void @checkpm(i32 {j*8}, i64 %u, i64 4)\n"+load(j) for j in range(N))+f"  ret i32 %s{N}\n}}\n")
w('asm',H+''.join(f'  call void asm sideeffect "cmp $1, $0; jb 1f; ud2; .long $2; 1:", "r,ri,i,~{{flags}}"(i64 %u, i64 4, i32 {j*8})\n'+load(j) for j in range(N))+f"  ret i32 %s{N}\n}}\n")
D=H.replace("declare void @llvm.trap()","declare void @llvm.trap()\ndeclare void @fail1(i32) noreturn\ndeclare void @failm(i32, ptr) noreturn")
br=lambda j,c:f"  %c{j} = icmp ult i64 %u, 4\n  br i1 %c{j}, label %ok{j}, label %bad{j}\nbad{j}:\n{c}  unreachable\nok{j}:\n"+load(j)
w('ownplace',D+''.join(br(j,f"  call void @fail1(i32 {j*8})\n") for j in range(N))+f"  ret i32 %s{N}\n}}\n")
w('ownslot2',D+"  %si = alloca [2 x i64]\n  %sl = getelementptr i64, ptr %si, i64 1\n"+''.join(br(j,f"  store i64 %u, ptr %si\n  store i64 4, ptr %sl\n  call void @failm(i32 {j*8}, ptr %si)\n") for j in range(N))+f"  ret i32 %s{N}\n}}\n")
