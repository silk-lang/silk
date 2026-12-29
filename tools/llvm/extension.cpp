// What the compiler needs of LLVM that the C interface of LLVM 18 does not have.
#include "llvm/Target/TargetMachine.h"

// Whether every function that `machine` compiles, with its jump tables, gets sections of its own.
extern "C" __attribute__((visibility("default"))) void LLVMSilkFunctionSections(void *machine, int value) {
  static_cast<llvm::TargetMachine *>(machine)->Options.FunctionSections = value != 0;
}

// Where the code that carries exceptions asks for the tables of a function. Nothing in LLVM throws and its
// functions have no such tables, but the static library of GCC wants this of glibc 2.35.
extern "C" int _dl_find_object(void *, void *) { return -1; }
