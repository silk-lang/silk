#!/usr/bin/env node
/**
 * Core-WASM (`wasm32-unknown-unknown`) TypeScript & Effect 4.x bindings generator for Silk.
 *
 * Subcommands:
 *   glue --interface <path> --export-module <name> --tracing <off|live>
 *        --abi-out <path> --glue-out <path>
 *   ts   --interface <path> --export-module <name> --mode <ts|effect|both>
 *        --error-style <throw|result> --tracing <off|live> --service-id <id>
 *        --emit-docs <true|false> --include-silk-examples <true|false>
 *        --core-out <path> --index-out <path> [--effect-out <path>]
 */

import fs from "node:fs";
import path from "node:path";
import crypto from "node:crypto";

const RESOURCE_CONTRACT = "silk:silk/wasm/bridge.silk.WasmResource";
const OOM_ID = "silk:silk/mem/allocator.silk.OutOfMemoryError";
const STRING_ID = "silk:silk/text/string.silk.String";
const BYTES_ID = "silk:silk/collections/bytes.silk.Bytes";
const OPTION_ID = "silk:silk/core/option.silk.Option";
const LIST_ID = "silk:silk/collections/list.silk.List";
const BOX_ID = "silk:silk/mem/box.silk.Box";
const DICT_ID = "silk:silk/schema/schema.silk.Dictionary";

const ALLOCATOR_ID = "silk:silk/mem/allocator.silk.Allocator";
const SYSTEM_CLOCK_ID = "silk:silk/system/system_clock.silk.SystemClock";
const RANDOM_ID = "silk:silk/system/random.silk.Random";
const MONOTONIC_CLOCK_ID = "silk:silk/system/monotonic_clock.silk.MonotonicClock";
const SCHEDULER_ID = "silk:silk/concurrency/scheduler.silk.Scheduler";
const WASM_DEFERRED_ID = "silk:silk/wasm/bridge.silk.WasmDeferred";
const WASM_STREAM_ID = "silk:silk/wasm/bridge.silk.WasmStream";

const MAX_NON_PRIMITIVE_ARRAY_EXTENT = 64;

const SCALAR_PRIMITIVES = new Set([
  "bool",
  "i8",
  "i16",
  "i32",
  "u8",
  "u16",
  "u32",
  "isize",
  "usize",
  "i64",
  "u64",
  "f32",
  "f64",
]);

const BIGINT_PRIMITIVES = new Set(["i64", "u64"]);

const TAG_OK = 0;
const TAG_GUEST_DEFECT = 1;
const TAG_ERROR_BASE = 2;
const TAG_PENDING = 0xffff0000;
const STREAM_STATUS_ITEM = 0;
const STREAM_STATUS_END = 1;
const STREAM_STATUS_ERROR = 2;
const STREAM_STATUS_BATCH_END = 3;

function fail(message) {
  process.stderr.write(`silk-wasm-bindgen: error: ${message}\n`);
  process.exit(1);
}

function parseArgs(argv) {
  const [subcommand, ...rest] = argv;
  if (!subcommand || (subcommand !== "glue" && subcommand !== "ts")) {
    fail(`expected subcommand 'glue' or 'ts', got '${subcommand ?? ""}'`);
  }
  const flags = {};
  for (let i = 0; i < rest.length; i++) {
    const arg = rest[i];
    if (!arg.startsWith("--")) {
      fail(`unexpected positional argument '${arg}'`);
    }
    const key = arg.slice(2);
    const val = rest[++i];
    if (val === undefined) {
      fail(`missing value for '--${key}'`);
    }
    flags[key] = val;
  }
  return { subcommand, flags };
}

function sanitizeIdent(str) {
  return str.replace(/[^A-Za-z0-9_]/g, "_");
}

function toPascalCase(str) {
  const parts = String(str)
    .split(/[^A-Za-z0-9]+/)
    .filter(Boolean);
  if (parts.length === 0) return "Module";
  const joined = parts.map((p) => p[0].toUpperCase() + p.slice(1)).join("");
  return /^[0-9]/.test(joined) ? `_${joined}` : joined;
}

function moduleImportPath(modPath) {
  let clean = modPath.replace(/\.silk$/, "");
  if (clean.startsWith("src/")) clean = clean.slice(4);
  return clean.replaceAll("/", ".");
}

function matchExportModule(manifest, exportModule) {
  const modules = manifest.modules ?? [];
  if (modules.length === 0) {
    fail("interface manifest contains no modules");
  }
  if (!exportModule || exportModule.trim() === "") {
    const found = modules.find((m) => m.path === manifest.rootModule);
    return found ?? modules[0];
  }
  const normalized = exportModule.replace(/^\.\//, "").replace(/^src\//, "");
  const withExt = normalized.endsWith(".silk") ? normalized : `${normalized}.silk`;
  const dotToSlash = normalized.replaceAll(".", "/") + (normalized.endsWith(".silk") ? "" : ".silk");
  const found = modules.find(
    (m) =>
      m.path === exportModule ||
      m.path === normalized ||
      m.path === withExt ||
      m.path === dotToSlash ||
      moduleImportPath(m.path) === exportModule ||
      m.path.endsWith(`/${withExt}`) ||
      m.path.endsWith(`/${dotToSlash}`),
  );
  if (!found) {
    const available = modules.map((m) => m.path).join(", ");
    fail(`exportModule '${exportModule}' not found in interface manifest (available: ${available})`);
  }
  return found;
}

function findConformance(nominal, contractId) {
  return (nominal.conformances ?? []).find((c) => c.contract === contractId);
}

function isResourceNominal(nominal) {
  return Boolean(nominal && nominal.kind === "struct" && findConformance(nominal, RESOURCE_CONTRACT));
}

function isUnitStruct(nominal) {
  return Boolean(nominal && nominal.kind === "struct" && (nominal.fields ?? []).length === 0);
}

function isPayloadBearingUnion(nominal) {
  if (!nominal || nominal.kind !== "union") return false;
  return (nominal.variants ?? []).some((v) => (v.fields ?? []).length > 0);
}

function parseArrayExtent(extent, context) {
  if (typeof extent === "number" && Number.isSafeInteger(extent) && extent >= 0) {
    return extent;
  }
  if (typeof extent === "string" && /^\d+$/.test(extent)) {
    const n = Number(extent);
    if (Number.isSafeInteger(n) && n >= 0) return n;
  }
  fail(`${context}: unsupported fixed array extent '${String(extent)}'`);
}

function flattenFailureVariants(failureType) {
  if (!failureType || failureType.kind === "never") return [];
  if (failureType.kind === "union") {
    const out = [];
    for (const m of failureType.members ?? []) {
      out.push(...flattenFailureVariants(m));
    }
    return out;
  }
  return [failureType];
}

function typeKey(ty) {
  return JSON.stringify(ty);
}

/**
 * Analyzes `interface.json`, validates all Milestone 1 rules recursively, and builds a canonical
 * binding model + deterministic semantic ABI representation.
 */
function analyzeInterface(manifest, exportModule, tracing) {
  if (manifest.schema !== "silk-interface" || manifest.version !== 1) {
    fail(`unsupported interface manifest schema '${manifest.schema}' v${manifest.version}`);
  }
  const targetModule = matchExportModule(manifest, exportModule);
  const nominalsById = new Map();
  for (const nom of manifest.nominals ?? []) {
    nominalsById.set(nom.id, nom);
  }

  // Track reachable user/stdlib value nominals for binary codec generation and TS type emission.
  const reachableValueIds = new Set();
  const validatedValueIds = new Set();
  const exportedResources = new Map(); // id -> nominal

  function validateValueType(ty, context, insideOption = false) {
    if (!ty) fail(`${context}: missing type`);
    switch (ty.kind) {
      case "unit":
        return;
      case "primitive":
        if (!SCALAR_PRIMITIVES.has(ty.name)) {
          fail(`${context}: unsupported primitive '${ty.name}'`);
        }
        return;
      case "string":
        return;
      case "array": {
        const n = parseArrayExtent(ty.extent, context);
        validateValueType(ty.element, `${context} -> [${n}]`, false);
        if (n > MAX_NON_PRIMITIVE_ARRAY_EXTENT && ty.element?.kind !== "primitive") {
          fail(
            `${context}: fixed array of length ${n} with non-primitive elements exceeds limit (${MAX_NON_PRIMITIVE_ARRAY_EXTENT}); use List<T> instead`,
          );
        }
        return;
      }
      case "nominal": {
        const id = ty.id;
        const args = ty.args ?? [];
        if (id === STRING_ID || id === BYTES_ID) {
          return;
        }
        if (id === OPTION_ID) {
          if (insideOption) {
            fail(`${context}: nested Option<Option<T>> is not supported in v1`);
          }
          if (args.length !== 1) fail(`${context}: Option requires 1 type argument`);
          validateValueType(args[0], `${context} -> Option`, true);
          return;
        }
        if (id === LIST_ID) {
          if (args.length !== 1) fail(`${context}: List requires 1 type argument`);
          validateValueType(args[0], `${context} -> List`, false);
          return;
        }
        if (id === BOX_ID) {
          if (args.length !== 1) fail(`${context}: Box requires 1 type argument`);
          validateValueType(args[0], `${context} -> Box`, false);
          return;
        }
        if (id === DICT_ID) {
          if (args.length !== 1) fail(`${context}: Dictionary requires 1 type argument`);
          validateValueType(args[0], `${context} -> Dictionary`, false);
          return;
        }
        if (id === OOM_ID) {
          fail(`${context}: OutOfMemoryError is only valid in failure unions, not as a value payload`);
        }
        const nom = nominalsById.get(id);
        if (!nom) {
          fail(`${context}: nominal type '${id}' missing from interface manifest`);
        }
        if (isResourceNominal(nom)) {
          fail(
            `${context}: WasmResource '${nom.name}' cannot appear inside a value struct, union, or collection`,
          );
        }
        if (nom.typeParameters > 0) {
          fail(`${context}: generic value type '${nom.name}' is not supported in v1`);
        }
        reachableValueIds.add(id);
        if (validatedValueIds.has(id)) return;
        validatedValueIds.add(id);
        if (nom.kind === "struct") {
          for (const field of nom.fields ?? []) {
            if (!field.isPublic) {
              fail(
                `${context}: struct '${nom.name}' has non-public field '${field.name}'; make all fields 'pub' to pass by value or implement 'WasmResource' to export as an opaque handle`,
              );
            }
            validateValueType(field.type, `${nom.name}.${field.name}`, false);
          }
        } else if (nom.kind === "union") {
          for (const variant of nom.variants ?? []) {
            for (const field of variant.fields ?? []) {
              if (field.isPublic === false) {
                fail(
                  `${context}: union '${nom.name}.${variant.name}' has non-public field '${field.name}'; make all fields 'pub' to pass by value`,
                );
              }
              validateValueType(field.type, `${nom.name}.${variant.name}.${field.name}`, false);
            }
          }
        } else if (nom.kind === "enum") {
          // Scalar enum: transferred as positional discriminant.
        } else {
          fail(`${context}: unsupported nominal kind '${nom.kind}' for '${nom.name}'`);
        }
        return;
      }
      case "reference":
      case "slice":
        fail(`${context}: references/slices cannot appear inside a binary value payload`);
        return;
      default:
        fail(`${context}: unsupported type kind '${ty.kind}' in binary value payload`);
    }
  }

  const allocCache = new Map();
  function typeNeedsAllocator(ty, visiting = new Set()) {
    if (!ty) return false;
    switch (ty.kind) {
      case "unit":
      case "primitive":
        return false;
      case "string":
        return true;
      case "array":
        return typeNeedsAllocator(ty.element, visiting);
      case "nominal": {
        const id = ty.id;
        if (id === STRING_ID || id === BYTES_ID || id === LIST_ID || id === BOX_ID || id === DICT_ID) {
          return true;
        }
        if (id === OPTION_ID) {
          return typeNeedsAllocator((ty.args ?? [])[0], visiting);
        }
        if (allocCache.has(id)) return allocCache.get(id);
        const nom = nominalsById.get(id);
        if (!nom) return true;
        if (nom.kind === "enum") {
          allocCache.set(id, false);
          return false;
        }
        if (visiting.has(id)) return true;
        visiting.add(id);
        let needs = false;
        if (nom.kind === "struct") {
          needs = (nom.fields ?? []).some((f) => typeNeedsAllocator(f.type, visiting));
        } else if (nom.kind === "union") {
          needs = (nom.variants ?? []).some((v) =>
            (v.fields ?? []).some((f) => typeNeedsAllocator(f.type, visiting)),
          );
        }
        visiting.delete(id);
        if (visiting.size === 0) {
          allocCache.set(id, needs);
        }
        return needs;
      }
      default:
        return true;
    }
  }

  function classifyParam(param, context) {
    const ty = param.type;
    if (ty.kind === "primitive") {
      if (!SCALAR_PRIMITIVES.has(ty.name)) {
        fail(`${context}: unsupported primitive parameter '${param.name}: ${ty.name}'`);
      }
      return { lane: "scalar", primitive: ty.name, type: ty };
    }
    if (ty.kind === "string") {
      return { lane: "string_ref", type: ty };
    }
    if (ty.kind === "slice") {
      if (ty.access === "shared" && ty.element?.kind === "primitive" && ty.element.name === "u8") {
        return { lane: "bytes_ref", type: ty };
      }
      fail(`${context}: unsupported slice parameter '${param.name}' (only '&[u8]' is supported)`);
    }
    if (ty.kind === "array") {
      validateValueType(ty, `${context} parameter '${param.name}'`, false);
      return { lane: "wire", type: ty, needsAllocator: typeNeedsAllocator(ty) };
    }
    if (ty.kind === "reference") {
      const ref = ty.referent;
      if (ref?.kind === "nominal") {
        const nom = nominalsById.get(ref.id);
        if (nom && isResourceNominal(nom)) {
          exportedResources.set(nom.id, nom);
          return {
            lane: "resource_handle",
            resourceId: nom.id,
            resourceName: nom.name,
            mode: ty.access === "mut" ? "mut" : "shared",
            type: ty,
          };
        }
      }
      fail(
        `${context}: borrowed parameter '${param.name}' must reference a 'WasmResource' struct`,
      );
    }
    if (ty.kind === "nominal") {
      if (ty.id === STRING_ID) {
        return { lane: "string_owned", type: ty };
      }
      if (ty.id === BYTES_ID) {
        return { lane: "bytes_owned", type: ty };
      }
      const nom = nominalsById.get(ty.id);
      if (nom && isResourceNominal(nom)) {
        exportedResources.set(nom.id, nom);
        return {
          lane: "resource_handle",
          resourceId: nom.id,
          resourceName: nom.name,
          mode: "owned",
          type: ty,
        };
      }
      validateValueType(ty, `${context} parameter '${param.name}'`, false);
      return { lane: "wire", type: ty, needsAllocator: typeNeedsAllocator(ty) };
    }
    fail(`${context}: unsupported parameter type kind '${ty.kind}' for '${param.name}'`);
  }

  function classifyReturn(ty, context) {
    if (ty.kind === "unit") {
      return { lane: "unit", type: ty };
    }
    if (ty.kind === "primitive") {
      if (!SCALAR_PRIMITIVES.has(ty.name)) {
        fail(`${context}: unsupported primitive return '${ty.name}'`);
      }
      return { lane: "scalar", primitive: ty.name, type: ty };
    }
    if (ty.kind === "string") {
      return { lane: "string_ref", type: ty };
    }
    if (ty.kind === "array") {
      validateValueType(ty, `${context} return`, false);
      return { lane: "wire", type: ty };
    }
    if (ty.kind === "nominal") {
      if (ty.id === STRING_ID) {
        return { lane: "string_owned", type: ty };
      }
      if (ty.id === BYTES_ID) {
        return { lane: "bytes_owned", type: ty };
      }
      const nom = nominalsById.get(ty.id);
      if (nom && isResourceNominal(nom)) {
        exportedResources.set(nom.id, nom);
        return {
          lane: "resource_handle",
          resourceId: nom.id,
          resourceName: nom.name,
          type: ty,
        };
      }
      validateValueType(ty, `${context} return`, false);
      return { lane: "wire", type: ty };
    }
    fail(`${context}: unsupported return type kind '${ty.kind}'`);
  }

  function classifyErrors(failureType, context) {
    const raw = flattenFailureVariants(failureType);
    const seen = new Set();
    const variants = [];
    for (const member of raw) {
      if (member.kind !== "nominal") {
        fail(`${context}: failure union member must be a nominal error type (got '${member.kind}')`);
      }
      if (seen.has(member.id)) continue;
      seen.add(member.id);
      if (member.id === OOM_ID) {
        variants.push({
          tag: TAG_ERROR_BASE + variants.length,
          id: OOM_ID,
          name: "OutOfMemoryError",
          isOom: true,
          payloadFree: true,
          type: member,
        });
        continue;
      }
      const nom = nominalsById.get(member.id);
      if (!nom) {
        fail(`${context}: error nominal '${member.id}' missing from interface manifest`);
      }
      validateValueType(member, `${context} error '${nom.name}'`, false);
      variants.push({
        tag: TAG_ERROR_BASE + variants.length,
        id: nom.id,
        name: nom.name,
        isOom: false,
        payloadFree: isUnitStruct(nom),
        type: member,
      });
    }
    return variants;
  }

  function classifyRequirements(reqs, context) {
    const services = {
      allocator: false,
      systemClock: false,
      random: false,
      monotonicClock: false,
      scheduler: false,
    };
    for (const req of reqs ?? []) {
      const cap = req.capability;
      if (cap?.kind !== "nominal") {
        fail(`${context}: unsupported service requirement '${JSON.stringify(cap)}'`);
      }
      if (cap.id === ALLOCATOR_ID) {
        services.allocator = true;
      } else if (cap.id === SYSTEM_CLOCK_ID) {
        services.systemClock = true;
      } else if (cap.id === RANDOM_ID) {
        services.random = true;
      } else if (cap.id === MONOTONIC_CLOCK_ID) {
        services.monotonicClock = true;
      } else if (cap.id === SCHEDULER_ID) {
        services.scheduler = true;
      } else {
        fail(
          `${context}: unsupported service requirement '${cap.id}' (WASM exports auto-provide only Allocator, SystemClock, Random, MonotonicClock, and Scheduler)`,
        );
      }
    }
    return services;
  }

  function mergeErrors(primary, secondary) {
    const merged = [];
    const tagById = new Map();
    for (const e of [...primary, ...secondary]) {
      if (tagById.has(e.id)) continue;
      const tag = TAG_ERROR_BASE + merged.length;
      tagById.set(e.id, tag);
      merged.push({ ...e, tag });
    }
    const remap = (list) => list.map((e) => ({ ...e, tag: tagById.get(e.id) }));
    return {
      merged,
      primaryMapped: remap(primary),
      secondaryMapped: remap(secondary),
    };
  }

  function analyzeCallable(fn, ownerNominal) {
    const context = ownerNominal ? `${ownerNominal.name}.${fn.name}` : fn.name;
    if (fn.typeParameters > 0) {
      fail(`${context}: generic exported functions/methods are not supported in v1`);
    }
    if (fn.isUnsafe) {
      fail(`${context}: unsafe functions cannot be auto-exported`);
    }
    const params = (fn.parameters ?? []).map((p) => ({
      name: p.name,
      ...classifyParam(p, context),
    }));
    const services = classifyRequirements(fn.requirements, context);
    const wasmName = ownerNominal
      ? `silk_wb_m_${sanitizeIdent(ownerNominal.name)}_${sanitizeIdent(fn.name)}`
      : `silk_wb_fn_${sanitizeIdent(fn.name)}`;

    // 1. Explicit `WasmDeferred<A, E>` return
    if (fn.result?.kind === "nominal" && fn.result.id === WASM_DEFERRED_ID) {
      if (services.scheduler) {
        fail(`${context}: a function returning WasmDeferred<A, E> constructs its task synchronously and should not require '? &mut Scheduler'`);
      }
      const args = fn.result.args ?? [];
      if (args.length !== 2) fail(`${context}: WasmDeferred requires 2 type arguments`);
      const ret = classifyReturn(args[0], `${context} WasmDeferred<A>`);
      const factoryErrorsRaw = classifyErrors(fn.failure, context);
      const deferredErrorsRaw = classifyErrors(args[1], `${context} WasmDeferred<E>`);
      const { merged, primaryMapped, secondaryMapped } = mergeErrors(factoryErrorsRaw, deferredErrorsRaw);
      return {
        name: fn.name,
        wasmName,
        ownerId: ownerNominal ? ownerNominal.id : null,
        ownerName: ownerNominal ? ownerNominal.name : null,
        receiver: fn.receiver ?? "none",
        isEffect: Boolean(fn.isEffect),
        asyncKind: "deferred",
        rawResultType: fn.result,
        deferredErrorType: args[1],
        params,
        ret,
        errors: merged,
        factoryErrors: primaryMapped,
        asyncErrors: secondaryMapped,
        services,
        usesResultHeader: true,
      };
    }

    // 2. Explicit `WasmStream<A, E>` return
    if (fn.result?.kind === "nominal" && fn.result.id === WASM_STREAM_ID) {
      if (services.scheduler) {
        fail(`${context}: a function returning WasmStream<A, E> constructs its stream synchronously (use WasmStream.fromTask for producers) and should not require '? &mut Scheduler'`);
      }
      const args = fn.result.args ?? [];
      if (args.length !== 2) fail(`${context}: WasmStream requires 2 type arguments`);
      const ret = classifyReturn(args[0], `${context} WasmStream<A>`);
      if (ret.lane === "resource_handle") {
        fail(`${context}: WasmStream<A, E> items cannot be WasmResource handles in v1`);
      }
      const factoryErrorsRaw = classifyErrors(fn.failure, context);
      const streamErrorsRaw = classifyErrors(args[1], `${context} WasmStream<E>`);
      const { merged, primaryMapped, secondaryMapped } = mergeErrors(factoryErrorsRaw, streamErrorsRaw);
      return {
        name: fn.name,
        wasmName,
        ownerId: ownerNominal ? ownerNominal.id : null,
        ownerName: ownerNominal ? ownerNominal.name : null,
        receiver: fn.receiver ?? "none",
        isEffect: Boolean(fn.isEffect),
        asyncKind: "stream",
        rawResultType: fn.result,
        streamErrorType: args[1],
        params,
        ret,
        errors: merged,
        factoryErrors: primaryMapped,
        streamErrors: secondaryMapped,
        services,
        usesResultHeader: true,
      };
    }

    // 3. Direct async `effect fn` requiring `? &mut Scheduler`
    if (services.scheduler) {
      for (const p of params) {
        if (p.lane === "string_ref" || p.lane === "bytes_ref") {
          fail(`${context}: async '? &mut Scheduler' parameter '${p.name}' must be owned ('String' or 'Bytes'), not borrowed`);
        }
        if (p.lane === "resource_handle" && p.mode !== "owned") {
          fail(`${context}: async '? &mut Scheduler' parameter '${p.name}' cannot borrow a WasmResource across suspension; return WasmDeferred<A, E> from a method instead`);
        }
      }
      const ret = classifyReturn(fn.result, context);
      const errors = classifyErrors(fn.failure, context);
      return {
        name: fn.name,
        wasmName,
        ownerId: ownerNominal ? ownerNominal.id : null,
        ownerName: ownerNominal ? ownerNominal.name : null,
        receiver: fn.receiver ?? "none",
        isEffect: Boolean(fn.isEffect),
        asyncKind: "deferred_effect",
        params,
        ret,
        errors,
        factoryErrors: [],
        asyncErrors: errors,
        services,
        usesResultHeader: true,
      };
    }

    // 4. Synchronous callable
    const ret = classifyReturn(fn.result, context);
    const errors = classifyErrors(fn.failure, context);
    const hasOwnedAllocParam = params.some(
      (p) =>
        p.lane === "string_owned" ||
        p.lane === "bytes_owned" ||
        (p.lane === "wire" && p.needsAllocator) ||
        (p.lane === "resource_handle" && p.mode === "owned"),
    );
    const usesResultHeader =
      errors.length > 0 ||
      hasOwnedAllocParam ||
      (ret.lane !== "unit" && ret.lane !== "scalar");

    return {
      name: fn.name,
      wasmName,
      ownerId: ownerNominal ? ownerNominal.id : null,
      ownerName: ownerNominal ? ownerNominal.name : null,
      receiver: fn.receiver ?? "none",
      isEffect: Boolean(fn.isEffect),
      asyncKind: "sync",
      params,
      ret,
      errors,
      factoryErrors: errors,
      asyncErrors: [],
      services,
      usesResultHeader,
    };
  }

  // First collect all `WasmResource` structs declared in the export module.
  for (const typeId of targetModule.types ?? []) {
    const nom = nominalsById.get(typeId);
    if (!nom) continue;
    if (isResourceNominal(nom)) {
      exportedResources.set(nom.id, nom);
    }
  }

  // Analyze exported top-level functions (excluding `main`).
  const functions = [];
  for (const fn of targetModule.functions ?? []) {
    if (fn.name === "main") continue;
    functions.push(analyzeCallable(fn, null));
  }

  // Analyze inherent methods on all exported resources (including ones discovered via signatures).
  const resourceList = [];
  const processedResources = new Set();
  let changed = true;
  while (changed) {
    changed = false;
    for (const [resId, resNom] of [...exportedResources.entries()]) {
      if (processedResources.has(resId)) continue;
      processedResources.add(resId);
      changed = true;
      const methods = [];
      for (const m of resNom.methods ?? []) {
        methods.push(analyzeCallable(m, resNom));
      }
      resourceList.push({
        id: resNom.id,
        name: resNom.name,
        module: resNom.module,
        dropWasmName: `silk_wb_drop_${sanitizeIdent(resNom.name)}`,
        methods,
      });
    }
  }

  // Build deterministic topologically sorted list of referenced value nominals
  // (dependencies emitted before dependents so convenience Schema definitions initialize cleanly).
  function collectValueDeps(ty, out) {
    if (!ty) return;
    if (ty.kind === "nominal") {
      if (reachableValueIds.has(ty.id)) out.add(ty.id);
      for (const a of ty.args ?? []) collectValueDeps(a, out);
    } else if (ty.kind === "reference") {
      collectValueDeps(ty.referent, out);
    } else if (ty.kind === "slice" || ty.kind === "array") {
      collectValueDeps(ty.element, out);
    } else if (ty.kind === "union") {
      for (const m of ty.members ?? []) collectValueDeps(m, out);
    }
  }
  const topoVisited = new Set();
  const valueNominals = [];
  function visitValue(id) {
    if (topoVisited.has(id)) return;
    topoVisited.add(id);
    const nom = nominalsById.get(id);
    if (!nom) return;
    const deps = new Set();
    if (nom.kind === "struct") {
      for (const f of nom.fields ?? []) collectValueDeps(f.type, deps);
    } else if (nom.kind === "union") {
      for (const v of nom.variants ?? []) {
        for (const f of v.fields ?? []) collectValueDeps(f.type, deps);
      }
    }
    for (const depId of [...deps].sort()) {
      visitValue(depId);
    }
    valueNominals.push(nom);
  }
  for (const id of [...reachableValueIds].sort()) {
    visitValue(id);
  }

  const allCallables = [...functions, ...resourceList.flatMap((r) => r.methods)];
  const hasDeferred = allCallables.some((c) => c.asyncKind === "deferred" || c.asyncKind === "deferred_effect");
  const hasStream = allCallables.some((c) => c.asyncKind === "stream");
  const hasAsync = hasDeferred || hasStream;

  // Build semantic ABI object (ZERO docs, ZERO TS-only options!).
  const semanticAbi = {
    version: 3,
    wireFormat: "binary-le-v1",
    target: manifest.target,
    exportModule: targetModule.path,
    tracing,
    hasAsync,
    functions: functions.map((f) => ({
      name: f.name,
      wasmName: f.wasmName,
      asyncKind: f.asyncKind,
      usesResultHeader: f.usesResultHeader,
      params: f.params.map((p) => ({ name: p.name, lane: p.lane, mode: p.mode, type: p.type })),
      ret: { lane: f.ret.lane, type: f.ret.type },
      errors: f.errors.map((e) => ({ tag: e.tag, id: e.id, payloadFree: e.payloadFree })),
    })),
    resources: resourceList.map((r) => ({
      id: r.id,
      name: r.name,
      dropWasmName: r.dropWasmName,
      methods: r.methods.map((m) => ({
        name: m.name,
        wasmName: m.wasmName,
        asyncKind: m.asyncKind,
        receiver: m.receiver,
        usesResultHeader: m.usesResultHeader,
        params: m.params.map((p) => ({ name: p.name, lane: p.lane, mode: p.mode, type: p.type })),
        ret: { lane: m.ret.lane, type: m.ret.type },
        errors: m.errors.map((e) => ({ tag: e.tag, id: e.id, payloadFree: e.payloadFree })),
      })),
    })),
    values: valueNominals.map((n) => ({
      id: n.id,
      name: n.name,
      kind: n.kind,
      fields: n.fields,
      cases: n.cases,
      variants: n.variants,
    })),
  };

  const digest = crypto.createHash("sha256").update(JSON.stringify(semanticAbi)).digest();
  const abiHash = digest.readBigUInt64LE(0);

  return {
    manifest,
    targetModule,
    nominalsById,
    functions,
    resources: resourceList,
    valueNominals,
    typeNeedsAllocator,
    hasAsync,
    hasDeferred,
    hasStream,
    tracingLive: tracing === "live",
    semanticAbi,
    abiHash,
  };
}

// ============================================================================
// Phase 2a: Silk Glue Generator (`__silk_wasm_glue.silk`)
// ============================================================================

function generateSilkGlue(model) {
  const { targetModule, nominalsById, functions, resources, valueNominals, typeNeedsAllocator, hasAsync, tracingLive, abiHash } = model;

  const exportImportPath = moduleImportPath(targetModule.path);
  const nominalAliasById = new Map(); // nomId -> "__wb_tN"
  const importedTypesByMod = new Map(); // modulePath -> Map<name, alias>

  function ensureModuleNominal(nomId) {
    if (nomId === STRING_ID) {
      usedStd.string = true;
      return "String";
    }
    if (nomId === BYTES_ID) {
      usedStd.bytes = true;
      return "Bytes";
    }
    if (nomId === OOM_ID) {
      usedStd.oom = true;
      return "OutOfMemoryError";
    }
    if (nomId === OPTION_ID) {
      usedStd.option = true;
      return "Option";
    }
    if (nomId === LIST_ID) {
      usedStd.list = true;
      return "List";
    }
    if (nomId === BOX_ID) {
      usedStd.box = true;
      return "Box";
    }
    if (nomId === DICT_ID) {
      usedStd.dict = true;
      return "Dictionary";
    }
    if (nomId === WASM_DEFERRED_ID) return "WasmDeferred";
    if (nomId === WASM_STREAM_ID) return "WasmStream";
    const nom = nominalsById.get(nomId);
    if (!nom) return null;
    let alias = nominalAliasById.get(nomId);
    if (!alias) {
      alias = `__wb_t${nominalAliasById.size}`;
      nominalAliasById.set(nomId, alias);
      const modPath = nom.module;
      if (!importedTypesByMod.has(modPath)) {
        importedTypesByMod.set(modPath, new Map());
      }
      importedTypesByMod.get(modPath).set(nom.name, alias);
    }
    return alias;
  }

  function silkTypeExpr(ty) {
    switch (ty.kind) {
      case "unit":
        return "()";
      case "primitive":
        return ty.name;
      case "string":
        return "string";
      case "array":
        return `[${silkTypeExpr(ty.element)}; ${parseArrayExtent(ty.extent, "silkTypeExpr")}]`;
      case "reference":
        return ty.access === "mut" ? `&mut ${silkTypeExpr(ty.referent)}` : `&${silkTypeExpr(ty.referent)}`;
      case "slice":
        return ty.access === "mut" ? `&mut [${silkTypeExpr(ty.element)}]` : `&[${silkTypeExpr(ty.element)}]`;
      case "nominal": {
        const base = ensureModuleNominal(ty.id);
        const args = ty.args ?? [];
        if (args.length === 0) return base;
        return `${base}<${args.map(silkTypeExpr).join(", ")}>`;
      }
      case "union":
        return (ty.members ?? []).map(silkTypeExpr).join(" | ");
      default:
        fail(`cannot spell Silk type for kind '${ty.kind}'`);
    }
  }

  // Track which stdlib imports are actually used to guarantee zero MOD0007 warnings.
  const usedStd = {
    effect: false,
    result: false,
    option: false,
    list: false,
    box: false,
    bytes: false,
    string: false,
    dict: false,
    issue: false,
    allocator: false,
    oom: false,
    pointer: false,
    wireReader: false,
    wireWriter: false,
    handleRef: false,
    resultHeader: false,
    tagOk: false,
    tagDefect: false,
    tagErrorBase: false,
    tableRuntime: false,
    nonWaitingClock: false,
    sysClock: false,
    random: false,
    monoClock: false,
    u32: false,
    i32: false,
    u64: false,
    i64: false,
    f32: false,
    f64: false,
    i8: false,
    i16: false,
    u8: false,
    u16: false,
    isize: false,
    usize: false,
    scheduler: false,
    channel: false,
    receiver: false,
    asyncRuntime: false,
    deferredHeaderRunner: false,
    streamEncoder: false,
    driveStreamForwarder: false,
    takeOption: false,
    asyncTaskRunner: false,
    wasmDeferred: false,
    wasmStream: false,
    wasmStreamParts: false,
    streamItem: false,
    parentTraceContext: false,
  };

  let wireTmpCounter = 0;
  function nextTmp(prefix) {
    return `${prefix}_${wireTmpCounter++}`;
  }

  const PRIM_READ_FN = {
    bool: "readBool",
    i8: "readI8",
    u8: "readU8",
    i16: "readI16",
    u16: "readU16",
    i32: "readI32",
    u32: "readU32",
    isize: "readIsize",
    usize: "readUsize",
    i64: "readI64",
    u64: "readU64",
    f32: "readF32",
    f64: "readF64",
  };

  const PRIM_WRITE_FN = {
    bool: "writeBool",
    i8: "writeI8",
    u8: "writeU8",
    i16: "writeI16",
    u16: "writeU16",
    i32: "writeI32",
    u32: "writeU32",
    isize: "writeIsize",
    usize: "writeUsize",
    i64: "writeI64",
    u64: "writeU64",
    f32: "writeF32",
    f64: "writeF64",
  };

  const PRIM_ZERO_LITERAL = {
    bool: "false",
    i8: "0",
    u8: "0",
    i16: "0",
    u16: "0",
    i32: "0",
    u32: "0",
    isize: "0",
    usize: "0",
    i64: "0",
    u64: "0",
    f32: "0.0",
    f64: "0.0",
  };

  function discReadExpr(count, readerVar) {
    return count <= 255 ? `${readerVar}.readU8()` : `${readerVar}.readU32()`;
  }

  function discWriteStmt(count, writerVar, idx) {
    return count <= 255 ? `${writerVar}.writeU8(${idx})` : `${writerVar}.writeU32(${idx})`;
  }

  function moveExpr(ty, varName) {
    return ty.kind === "primitive" ? varName : `move ${varName}`;
  }

  function emitSilkReadToVar(indent, ty, readerVar, readerArg, targetVar, outLines) {
    usedStd.wireReader = true;
    if (ty.kind === "primitive") {
      outLines.push(`${indent}let ${targetVar}: ${ty.name} = ${readerVar}.${PRIM_READ_FN[ty.name]}()`);
      return;
    }
    if (ty.kind === "string" || (ty.kind === "nominal" && ty.id === STRING_ID)) {
      usedStd.oom = true;
      usedStd.allocator = true;
      outLines.push(`${indent}let ${targetVar} = run ${readerVar}.readString()`);
      return;
    }
    if (ty.kind === "array") {
      const n = parseArrayExtent(ty.extent, "glue array read");
      const elemTy = silkTypeExpr(ty.element);
      if (n === 0) {
        outLines.push(`${indent}let ${targetVar}: [${elemTy}; 0] = []`);
        return;
      }
      if (n <= MAX_NON_PRIMITIVE_ARRAY_EXTENT) {
        const elemVars = [];
        for (let i = 0; i < n; i++) {
          const ev = nextTmp("__ae");
          elemVars.push(ev);
          emitSilkReadToVar(indent, ty.element, readerVar, readerArg, ev, outLines);
        }
        outLines.push(
          `${indent}let ${targetVar}: [${elemTy}; ${n}] = [${elemVars.map((v) => moveExpr(ty.element, v)).join(", ")}]`,
        );
        return;
      }
      const idxVar = nextTmp("__ai");
      outLines.push(`${indent}let mut ${targetVar}: [${elemTy}; ${n}] = [${PRIM_ZERO_LITERAL[ty.element.name]}; ${n}]`);
      outLines.push(`${indent}let mut ${idxVar}: usize = 0`);
      outLines.push(`${indent}while ${idxVar} < ${n} {`);
      outLines.push(`${indent}  ${targetVar}[${idxVar}] = ${readerVar}.${PRIM_READ_FN[ty.element.name]}()`);
      outLines.push(`${indent}  ${idxVar} = ${idxVar} + 1`);
      outLines.push(`${indent}}`);
      return;
    }
    if (ty.kind === "nominal") {
      if (ty.id === BYTES_ID) {
        usedStd.oom = true;
        usedStd.allocator = true;
        outLines.push(`${indent}let ${targetVar} = run ${readerVar}.readBytes()`);
        return;
      }
      if (ty.id === OPTION_ID) {
        usedStd.option = true;
        const inner = ty.args[0];
        const innerSilkTy = silkTypeExpr(inner);
        const ov = nextTmp("__ov");
        outLines.push(`${indent}let ${targetVar} = if ${readerVar}.readOptionTag() {`);
        emitSilkReadToVar(`${indent}  `, inner, readerVar, readerArg, ov, outLines);
        outLines.push(`${indent}  Option<${innerSilkTy}>.some(${moveExpr(inner, ov)})`);
        outLines.push(`${indent}} else {`);
        outLines.push(`${indent}  Option<${innerSilkTy}>.none()`);
        outLines.push(`${indent}}`);
        return;
      }
      if (ty.id === BOX_ID) {
        usedStd.box = true;
        usedStd.oom = true;
        usedStd.allocator = true;
        const inner = ty.args[0];
        const innerSilkTy = silkTypeExpr(inner);
        const bv = nextTmp("__bv");
        emitSilkReadToVar(indent, inner, readerVar, readerArg, bv, outLines);
        outLines.push(`${indent}let ${targetVar} = run Box<${innerSilkTy}>.make(${moveExpr(inner, bv)})`);
        return;
      }
      if (ty.id === LIST_ID) {
        usedStd.list = true;
        usedStd.u32 = true;
        usedStd.oom = true;
        usedStd.allocator = true;
        const inner = ty.args[0];
        const innerSilkTy = silkTypeExpr(inner);
        const lenVar = nextTmp("__llen");
        const idxVar = nextTmp("__li");
        const elVar = nextTmp("__lel");
        outLines.push(`${indent}let ${lenVar} = u32.toUsize(${readerVar}.readU32())`);
        outLines.push(`${indent}let mut ${targetVar} = run List<${innerSilkTy}>.makeWithCapacity(${lenVar})`);
        outLines.push(`${indent}let mut ${idxVar}: usize = 0`);
        outLines.push(`${indent}while ${idxVar} < ${lenVar} {`);
        emitSilkReadToVar(`${indent}  `, inner, readerVar, readerArg, elVar, outLines);
        outLines.push(`${indent}  run ${targetVar}.append(${moveExpr(inner, elVar)})`);
        outLines.push(`${indent}  ${idxVar} = ${idxVar} + 1`);
        outLines.push(`${indent}}`);
        return;
      }
      if (ty.id === DICT_ID) {
        usedStd.dict = true;
        usedStd.issue = true;
        usedStd.effect = true;
        usedStd.result = true;
        usedStd.oom = true;
        usedStd.allocator = true;
        usedStd.u32 = true;
        const inner = ty.args[0];
        const innerSilkTy = silkTypeExpr(inner);
        const lenVar = nextTmp("__dlen");
        const idxVar = nextTmp("__di");
        const keyVar = nextTmp("__dk");
        const valVar = nextTmp("__dv");
        const errVar = nextTmp("__de");
        outLines.push(`${indent}let ${lenVar} = u32.toUsize(${readerVar}.readU32())`);
        outLines.push(`${indent}let mut ${targetVar} = Dictionary<${innerSilkTy}>.make()`);
        outLines.push(`${indent}let mut ${idxVar}: usize = 0`);
        outLines.push(`${indent}while ${idxVar} < ${lenVar} {`);
        outLines.push(`${indent}  let ${keyVar} = run ${readerVar}.readString()`);
        emitSilkReadToVar(`${indent}  `, inner, readerVar, readerArg, valVar, outLines);
        outLines.push(
          `${indent}  match move run Effect.result(${targetVar}.insert(move ${keyVar}, ${moveExpr(inner, valVar)})) {`,
        );
        outLines.push(`${indent}    Result<(), Issue | OutOfMemoryError>.Success { .. } => ()`);
        outLines.push(`${indent}    Result<(), Issue | OutOfMemoryError>.Failure { error: ${errVar} } => match move ${errVar} {`);
        outLines.push(`${indent}      Issue _ => Intrinsic.trap("wasm.bridge: duplicate dictionary key")`);
        outLines.push(`${indent}      OutOfMemoryError {} => { fail OutOfMemoryError {} }`);
        outLines.push(`${indent}    }`);
        outLines.push(`${indent}  }`);
        outLines.push(`${indent}  ${idxVar} = ${idxVar} + 1`);
        outLines.push(`${indent}}`);
        return;
      }
      const nom = nominalsById.get(ty.id);
      if (nom) {
        const fnName = `__wb_read_${sanitizeIdent(nom.name)}`;
        const runPrefix = typeNeedsAllocator(ty) ? "run " : "";
        outLines.push(`${indent}let ${targetVar} = ${runPrefix}${fnName}(${readerArg})`);
        return;
      }
    }
    fail(`glue binary reader: unsupported type ${JSON.stringify(ty)}`);
  }

  function emitSilkWriteLines(indent, ty, expr, isRef, writerVar, writerArg, outLines) {
    usedStd.wireWriter = true;
    if (ty.kind === "unit") {
      return;
    }
    if (ty.kind === "primitive") {
      outLines.push(`${indent}${writerVar}.${PRIM_WRITE_FN[ty.name]}(${isRef ? `${expr}.*` : expr})`);
      return;
    }
    if (ty.kind === "string") {
      outLines.push(`${indent}${writerVar}.writeString(${isRef ? `${expr}.*` : expr})`);
      return;
    }
    if (ty.kind === "array") {
      const n = parseArrayExtent(ty.extent, "glue array write");
      if (n === 0) return;
      const idxVar = nextTmp("__wi");
      outLines.push(`${indent}let mut ${idxVar}: usize = 0`);
      outLines.push(`${indent}while ${idxVar} < ${n} {`);
      emitSilkWriteLines(`${indent}  `, ty.element, `${expr}[${idxVar}]`, false, writerVar, writerArg, outLines);
      outLines.push(`${indent}  ${idxVar} = ${idxVar} + 1`);
      outLines.push(`${indent}}`);
      return;
    }
    if (ty.kind === "nominal") {
      if (ty.id === STRING_ID) {
        outLines.push(`${indent}${writerVar}.writeString(${expr}.view())`);
        return;
      }
      if (ty.id === BYTES_ID) {
        outLines.push(`${indent}${writerVar}.writeBytes(${expr}.asSlice())`);
        return;
      }
      if (ty.id === OPTION_ID) {
        usedStd.option = true;
        const inner = ty.args[0];
        const innerSilkTy = silkTypeExpr(inner);
        const matchSubject = isRef ? `&${expr}.*` : `&${expr}`;
        const optVar = nextTmp("__wopt");
        outLines.push(`${indent}match ${matchSubject} {`);
        outLines.push(`${indent}  Option<${innerSilkTy}>.None => ${writerVar}.writeU8(0)`);
        outLines.push(`${indent}  Option<${innerSilkTy}>.Some { value: ${optVar} } => {`);
        outLines.push(`${indent}    ${writerVar}.writeU8(1)`);
        emitSilkWriteLines(`${indent}    `, inner, optVar, false, writerVar, writerArg, outLines);
        outLines.push(`${indent}  }`);
        outLines.push(`${indent}}`);
        return;
      }
      if (ty.id === BOX_ID) {
        usedStd.box = true;
        const inner = ty.args[0];
        const innerSilkTy = silkTypeExpr(inner);
        const bxVar = nextTmp("__wbx");
        const boxRef = isRef ? expr : `&${expr}`;
        outLines.push(`${indent}let ${bxVar} = Box<${innerSilkTy}>.get(${boxRef})`);
        emitSilkWriteLines(indent, inner, `${bxVar}[0]`, false, writerVar, writerArg, outLines);
        return;
      }
      if (ty.id === LIST_ID) {
        usedStd.usize = true;
        const inner = ty.args[0];
        const slVar = nextTmp("__wsl");
        const idxVar = nextTmp("__wli");
        outLines.push(`${indent}let ${slVar} = ${expr}.asSlice()`);
        outLines.push(`${indent}${writerVar}.writeU32(usize.toU32(${slVar}.length))`);
        outLines.push(`${indent}let mut ${idxVar}: usize = 0`);
        outLines.push(`${indent}while ${idxVar} < ${slVar}.length {`);
        emitSilkWriteLines(`${indent}  `, inner, `${slVar}[${idxVar}]`, false, writerVar, writerArg, outLines);
        outLines.push(`${indent}  ${idxVar} = ${idxVar} + 1`);
        outLines.push(`${indent}}`);
        return;
      }
      if (ty.id === DICT_ID) {
        usedStd.usize = true;
        const inner = ty.args[0];
        const enVar = nextTmp("__wen");
        const idxVar = nextTmp("__wdi");
        outLines.push(`${indent}let ${enVar} = ${expr}.entries()`);
        outLines.push(`${indent}${writerVar}.writeU32(usize.toU32(${enVar}.length))`);
        outLines.push(`${indent}let mut ${idxVar}: usize = 0`);
        outLines.push(`${indent}while ${idxVar} < ${enVar}.length {`);
        outLines.push(`${indent}  ${writerVar}.writeString(${enVar}[${idxVar}].key.view())`);
        emitSilkWriteLines(`${indent}  `, inner, `${enVar}[${idxVar}].value`, false, writerVar, writerArg, outLines);
        outLines.push(`${indent}  ${idxVar} = ${idxVar} + 1`);
        outLines.push(`${indent}}`);
        return;
      }
      const nom = nominalsById.get(ty.id);
      if (nom) {
        const fnName = `__wb_write_${sanitizeIdent(nom.name)}`;
        const argRef = isRef ? expr : `&${expr}`;
        outLines.push(`${indent}${fnName}(${writerArg}, ${argRef})`);
        return;
      }
    }
    fail(`glue binary writer: unsupported type ${JSON.stringify(ty)}`);
  }

  // Determine exact reader/writer codec functions needed across all exported signatures.
  const readReachableIds = new Set();
  const writeReachableIds = new Set();
  function markCodecDeps(ty, targetSet) {
    if (!ty) return;
    if (ty.kind === "array") {
      markCodecDeps(ty.element, targetSet);
      return;
    }
    if (ty.kind !== "nominal") return;
    if (ty.id === OPTION_ID || ty.id === LIST_ID || ty.id === BOX_ID || ty.id === DICT_ID) {
      for (const a of ty.args ?? []) markCodecDeps(a, targetSet);
      return;
    }
    if (ty.id === STRING_ID || ty.id === BYTES_ID || ty.id === OOM_ID) return;
    const nom = nominalsById.get(ty.id);
    if (!nom || isResourceNominal(nom)) return;
    if (targetSet.has(ty.id)) return;
    targetSet.add(ty.id);
    if (nom.kind === "struct") {
      for (const f of nom.fields ?? []) markCodecDeps(f.type, targetSet);
    } else if (nom.kind === "union") {
      for (const v of nom.variants ?? []) {
        for (const f of v.fields ?? []) markCodecDeps(f.type, targetSet);
      }
    }
  }
  for (const c of [...functions, ...resources.flatMap((r) => r.methods)]) {
    for (const p of c.params) {
      if (p.lane === "wire") markCodecDeps(p.type, readReachableIds);
    }
    if (c.ret.lane === "wire") markCodecDeps(c.ret.type, writeReachableIds);
    for (const e of c.errors) {
      if (!e.payloadFree) markCodecDeps(e.type, writeReachableIds);
    }
  }

  const codecBlocks = [];
  for (const nom of valueNominals) {
    const alias = ensureModuleNominal(nom.id);
    const readName = `__wb_read_${sanitizeIdent(nom.name)}`;
    const writeName = `__wb_write_${sanitizeIdent(nom.name)}`;
    const nomTypeRef = { kind: "nominal", id: nom.id, args: [] };

    if (readReachableIds.has(nom.id)) {
      usedStd.wireReader = true;
      const needsAlloc = typeNeedsAllocator(nomTypeRef);
      const isUnit = nom.kind === "struct" && (nom.fields ?? []).length === 0;
      const rParam = isUnit ? "_r: &mut WireReader" : "r: &mut WireReader";
      const sig = needsAlloc
        ? `effect fn ${readName}(${rParam}) -> ${alias} ! OutOfMemoryError ? &mut Allocator {`
        : `fn ${readName}(${rParam}) -> ${alias} {`;
      if (needsAlloc) {
        usedStd.oom = true;
        usedStd.allocator = true;
      }
      const body = [];
      if (nom.kind === "enum") {
        const cases = nom.cases ?? [];
        body.push(`  let __tag = ${discReadExpr(cases.length, "r")}`);
        body.push(`  return match __tag {`);
        for (let idx = 0; idx < cases.length; idx++) {
          body.push(`    ${idx} => ${alias}.${cases[idx].name}`);
        }
        body.push(`    _ => Intrinsic.trap(${JSON.stringify(`wasm.bridge: invalid ${nom.name} enum discriminant`)})`);
        body.push(`  }`);
      } else if (nom.kind === "struct") {
        const fields = nom.fields ?? [];
        if (fields.length === 0) {
          body.push(`  return ${alias} {}`);
        } else {
          const fVars = [];
          for (let i = 0; i < fields.length; i++) {
            const f = fields[i];
            const fv = `__f_${i}`;
            fVars.push({ name: f.name, varName: fv, type: f.type });
            emitSilkReadToVar(`  `, f.type, "r", "&mut r.*", fv, body);
          }
          body.push(
            `  return ${alias} { ${fVars.map((f) => `${f.name}: ${moveExpr(f.type, f.varName)}`).join(", ")} }`,
          );
        }
      } else if (nom.kind === "union") {
        const variants = nom.variants ?? [];
        body.push(`  let __tag = ${discReadExpr(variants.length, "r")}`);
        body.push(`  return match __tag {`);
        for (let vi = 0; vi < variants.length; vi++) {
          const v = variants[vi];
          const vFields = v.fields ?? [];
          if (vFields.length === 0) {
            body.push(`    ${vi} => ${alias}.${v.name}`);
          } else {
            body.push(`    ${vi} => {`);
            const vfVars = [];
            for (let fi = 0; fi < vFields.length; fi++) {
              const vf = vFields[fi];
              const vfv = `__vf_${fi}`;
              vfVars.push({ name: vf.name, varName: vfv, type: vf.type });
              emitSilkReadToVar(`      `, vf.type, "r", "&mut r.*", vfv, body);
            }
            body.push(
              `      ${alias}.${v.name} { ${vfVars.map((f) => `${f.name}: ${moveExpr(f.type, f.varName)}`).join(", ")} }`,
            );
            body.push(`    }`);
          }
        }
        body.push(`    _ => Intrinsic.trap(${JSON.stringify(`wasm.bridge: invalid ${nom.name} union discriminant`)})`);
        body.push(`  }`);
      }
      codecBlocks.push([sig, ...body, `}`].join("\n"));
    }

    if (writeReachableIds.has(nom.id)) {
      usedStd.wireWriter = true;
      const isUnit = nom.kind === "struct" && (nom.fields ?? []).length === 0;
      const wSig = isUnit
        ? `fn ${writeName}(_w: &mut WireWriter, _v: &${alias}) -> () {`
        : `fn ${writeName}(w: &mut WireWriter, v: &${alias}) -> () {`;
      const body = [];
      if (nom.kind === "enum") {
        const cases = nom.cases ?? [];
        body.push(`  match v.* {`);
        for (let idx = 0; idx < cases.length; idx++) {
          body.push(`    ${alias}.${cases[idx].name} => ${discWriteStmt(cases.length, "w", idx)}`);
        }
        body.push(`  }`);
      } else if (nom.kind === "struct") {
        for (const f of nom.fields ?? []) {
          emitSilkWriteLines(`  `, f.type, `v.${f.name}`, false, "w", "&mut w.*", body);
        }
      } else if (nom.kind === "union") {
        const variants = nom.variants ?? [];
        body.push(`  match &v.* {`);
        for (let vi = 0; vi < variants.length; vi++) {
          const v = variants[vi];
          const vFields = v.fields ?? [];
          if (vFields.length === 0) {
            body.push(`    ${alias}.${v.name} => ${discWriteStmt(variants.length, "w", vi)}`);
          } else {
            const bindings = vFields.map((f, fi) => `${f.name}: __vf_${fi}`).join(", ");
            body.push(`    ${alias}.${v.name} { ${bindings} } => {`);
            body.push(`      ${discWriteStmt(variants.length, "w", vi)}`);
            for (let fi = 0; fi < vFields.length; fi++) {
              emitSilkWriteLines(`      `, vFields[fi].type, `__vf_${fi}`, false, "w", "&mut w.*", body);
            }
            body.push(`    }`);
          }
        }
        body.push(`  }`);
      }
      body.push(`  return ()`);
      codecBlocks.push([wSig, ...body, `}`].join("\n"));
    }
  }

  function cParamType(prim) {
    switch (prim) {
      case "bool":
        return "u32";
      case "i8":
      case "i16":
      case "i32":
      case "isize":
        return "i32";
      case "u8":
      case "u16":
      case "u32":
      case "usize":
        return "u32";
      case "i64":
        return "i64";
      case "u64":
        return "u64";
      case "f32":
        return "f32";
      case "f64":
        return "f64";
      default:
        fail(`unsupported C ABI scalar '${prim}'`);
    }
  }

  function convertFromC(prim, expr) {
    switch (prim) {
      case "bool":
        return `(${expr} != 0)`;
      case "i8":
        usedStd.i32 = true;
        return `i32.wrappingToI8(${expr})`;
      case "i16":
        usedStd.i32 = true;
        return `i32.wrappingToI16(${expr})`;
      case "i32":
        return expr;
      case "isize":
        usedStd.i32 = true;
        return `i32.toIsize(${expr})`;
      case "u8":
        usedStd.u32 = true;
        return `u32.wrappingToU8(${expr})`;
      case "u16":
        usedStd.u32 = true;
        return `u32.wrappingToU16(${expr})`;
      case "u32":
        return expr;
      case "usize":
        usedStd.u32 = true;
        return `u32.toUsize(${expr})`;
      case "i64":
      case "u64":
      case "f32":
      case "f64":
        return expr;
      default:
        fail(`unsupported scalar conversion from C: '${prim}'`);
    }
  }

  function convertToC(prim, expr) {
    switch (prim) {
      case "bool":
        return `(if ${expr} { 1 } else { 0 })`;
      case "i8":
        usedStd.i8 = true;
        return `i8.toI32(${expr})`;
      case "i16":
        usedStd.i16 = true;
        return `i16.toI32(${expr})`;
      case "i32":
        return expr;
      case "isize":
        usedStd.isize = true;
        return `isize.toI32(${expr})`;
      case "u8":
        usedStd.u8 = true;
        return `u8.toU32(${expr})`;
      case "u16":
        usedStd.u16 = true;
        return `u16.toU32(${expr})`;
      case "u32":
        return expr;
      case "usize":
        usedStd.usize = true;
        return `usize.toU32(${expr})`;
      case "i64":
      case "u64":
      case "f32":
      case "f64":
        return expr;
      default:
        fail(`unsupported scalar conversion to C: '${prim}'`);
    }
  }

  function emitScalarBits(prim, expr) {
    switch (prim) {
      case "bool":
        return { kind: "32", expr: `(if ${expr} { 1 } else { 0 })` };
      case "u8":
      case "u16":
      case "u32":
      case "usize":
        return { kind: "32", expr: convertToC(prim, expr) };
      case "i8":
      case "i16":
      case "i32":
      case "isize":
        usedStd.i32 = true;
        return { kind: "32", expr: `i32.wrappingToU32(${convertToC(prim, expr)})` };
      case "f32":
        usedStd.f32 = true;
        return { kind: "32", expr: `f32.toBits(${expr})` };
      case "u64":
        return { kind: "64", expr };
      case "i64":
        usedStd.i64 = true;
        return { kind: "64", expr: `i64.wrappingToU64(${expr})` };
      case "f64":
        usedStd.f64 = true;
        return { kind: "64", expr: `f64.toBits(${expr})` };
      default:
        fail(`unsupported scalar return primitive: '${prim}'`);
    }
  }

  function emitWriteOkLinesForRet(indent, ret, valVar) {
    if (ret.lane === "scalar") {
      usedStd.tagOk = true;
      const bits = emitScalarBits(ret.primitive, valVar);
      if (bits.kind === "32") {
        return [`${indent}BridgeRuntime.writeScalar32(outPtr, TAG_OK, ${bits.expr})`];
      }
      return [`${indent}BridgeRuntime.writeScalar64(outPtr, TAG_OK, ${bits.expr})`];
    }
    if (ret.lane === "unit") {
      return [`${indent}drop ${valVar}`, `${indent}BridgeRuntime.writeUnit(outPtr, TAG_OK)`];
    }
    if (ret.lane === "resource_handle") {
      return [`${indent}BridgeRuntime.writeHandle(outPtr, TAG_OK, ${valVar})`];
    }
    if (ret.lane === "string_owned" || ret.lane === "string_ref") {
      return [
        `${indent}BridgeRuntime.writeString(outPtr, TAG_OK, ${valVar}.view())`,
        `${indent}drop ${valVar}`,
      ];
    }
    if (ret.lane === "bytes_owned") {
      return [
        `${indent}BridgeRuntime.writePayload(outPtr, TAG_OK, ${valVar}.asSlice())`,
        `${indent}drop ${valVar}`,
      ];
    }
    usedStd.wireWriter = true;
    const out = [`${indent}let mut __w = WireWriter.make()`];
    emitSilkWriteLines(indent, ret.type, valVar, false, "__w", "&mut __w", out);
    out.push(`${indent}__w.writeInto(outPtr, TAG_OK)`, `${indent}drop ${valVar}`);
    return out;
  }

  const thunkBlocks = [];

  function emitMakeHeaderLines(indent, ret, valVar) {
    usedStd.resultHeader = true;
    usedStd.tagOk = true;
    if (ret.lane === "unit") {
      return [`${indent}drop ${valVar}`, `${indent}return ResultHeader { tag: TAG_OK, ptr: 0, len: 0, cap: 0 }`];
    }
    if (ret.lane === "scalar") {
      const bits = emitScalarBits(ret.primitive, valVar);
      if (bits.kind === "32") {
        return [`${indent}return BridgeRuntime.makeScalar32Header(TAG_OK, ${bits.expr})`];
      }
      return [`${indent}return BridgeRuntime.makeScalar64Header(TAG_OK, ${bits.expr})`];
    }
    if (ret.lane === "resource_handle") {
      usedStd.allocator = true;
      usedStd.effect = true;
      usedStd.result = true;
      usedStd.oom = true;
      usedStd.tableRuntime = true;
      usedStd.handleRef = true;
      usedStd.tagDefect = true;
      const resTy = ensureModuleNominal(ret.resourceId);
      return [
        `${indent}let mut __hAlloc = Allocator.systemAllocatorProvider()`,
        `${indent}let __ins = run Effect.result(TableRuntime.insert<${resTy}>(move ${valVar})) |> Effect.provideMut<Allocator>(&mut __hAlloc)`,
        `${indent}return match move __ins {`,
        `${indent}  Result<HandleRef, OutOfMemoryError>.Success { value: __h } => ResultHeader { tag: TAG_OK, ptr: __h.slot, len: __h.gen, cap: 0 }`,
        `${indent}  Result<HandleRef, OutOfMemoryError>.Failure { .. } => ResultHeader { tag: TAG_GUEST_DEFECT, ptr: 0, len: 0, cap: 0 }`,
        `${indent}}`,
      ];
    }
    if (ret.lane === "string_owned") {
      usedStd.string = true;
      return [
        `${indent}let __hdr = BridgeRuntime.makePayloadHeader(TAG_OK, String.utf8Bytes(${valVar}.view()))`,
        `${indent}drop ${valVar}`,
        `${indent}return __hdr`,
      ];
    }
    if (ret.lane === "string_ref") {
      usedStd.string = true;
      return [`${indent}return BridgeRuntime.makePayloadHeader(TAG_OK, String.utf8Bytes(${valVar}))`];
    }
    if (ret.lane === "bytes_owned") {
      return [
        `${indent}let __hdr = BridgeRuntime.makePayloadHeader(TAG_OK, ${valVar}.asSlice())`,
        `${indent}drop ${valVar}`,
        `${indent}return __hdr`,
      ];
    }
    usedStd.wireWriter = true;
    const out = [`${indent}let mut __w = WireWriter.make()`];
    emitSilkWriteLines(indent, ret.type, valVar, false, "__w", "&mut __w", out);
    out.push(`${indent}let __hdr = __w.intoHeader(TAG_OK)`, `${indent}drop ${valVar}`, `${indent}return __hdr`);
    return out;
  }

  function emitErrorHeaderMatchLines(indent, errors, errVar) {
    usedStd.resultHeader = true;
    if (errors.length === 0) {
      usedStd.tagDefect = true;
      return [`${indent}drop ${errVar}`, `${indent}return ResultHeader { tag: TAG_GUEST_DEFECT, ptr: 0, len: 0, cap: 0 }`];
    }
    if (errors.length === 1) {
      const only = errors[0];
      if (only.payloadFree) {
        return [`${indent}drop ${errVar}`, `${indent}return ResultHeader { tag: ${only.tag}, ptr: 0, len: 0, cap: 0 }`];
      }
      usedStd.wireWriter = true;
      const out = [`${indent}let mut __w = WireWriter.make()`];
      emitSilkWriteLines(indent, only.type, errVar, false, "__w", "&mut __w", out);
      out.push(`${indent}let __eh = __w.intoHeader(${only.tag})`, `${indent}drop ${errVar}`, `${indent}return __eh`);
      return out;
    }
    const out = [`${indent}return match move ${errVar} {`];
    for (const e of errors) {
      const eTy = e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type);
      if (e.payloadFree) {
        out.push(`${indent}  ${eTy} __v => {`);
        out.push(`${indent}    drop __v`);
        out.push(`${indent}    ResultHeader { tag: ${e.tag}, ptr: 0, len: 0, cap: 0 }`);
        out.push(`${indent}  }`);
      } else {
        usedStd.wireWriter = true;
        out.push(`${indent}  ${eTy} __v => {`);
        out.push(`${indent}    let mut __w = WireWriter.make()`);
        emitSilkWriteLines(`${indent}    `, e.type, "__v", false, "__w", "&mut __w", out);
        out.push(`${indent}    let __eh = __w.intoHeader(${e.tag})`);
        out.push(`${indent}    drop __v`);
        out.push(`${indent}    __eh`);
        out.push(`${indent}  }`);
      }
    }
    out.push(`${indent}}`);
    return out;
  }

  function emitAsyncCallable(callable) {
    usedStd.asyncRuntime = true;
    usedStd.resultHeader = true;
    usedStd.tagOk = true;
    usedStd.scheduler = true;
    usedStd.monoClock = true;
    usedStd.option = true;
    usedStd.takeOption = true;

    const tagId = sanitizeIdent(callable.wasmName);
    const cParams = [];
    const argPrepLines = [];
    const argExprs = [];
    const postReleaseLines = [];
    let needsAllocator = callable.services.allocator;
    let needsOomCatch = false;

    for (let i = 0; i < callable.params.length; i++) {
      const p = callable.params[i];
      const local = `__arg_${i}`;
      if (p.lane === "scalar") {
        cParams.push(`p_${i}: ${cParamType(p.primitive)}`);
        argExprs.push(convertFromC(p.primitive, `p_${i}`));
      } else if (p.lane === "string_ref") {
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let __anc_${i}: u8 = 0`);
        argPrepLines.push(`let ${local} = unsafe BridgeRuntime.borrowString<u8>(&__anc_${i}, p_${i}_ptr, p_${i}_len)`);
        argExprs.push(local);
      } else if (p.lane === "bytes_ref") {
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let __anc_${i}: u8 = 0`);
        argPrepLines.push(`let ${local} = unsafe BridgeRuntime.borrowBytes<u8>(&__anc_${i}, p_${i}_ptr, p_${i}_len)`);
        argExprs.push(local);
      } else if (p.lane === "string_owned") {
        needsAllocator = true;
        needsOomCatch = true;
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let ${local} = run BridgeRuntime.readOwnedString(p_${i}_ptr, p_${i}_len)`);
        argExprs.push(`move ${local}`);
      } else if (p.lane === "bytes_owned") {
        needsAllocator = true;
        needsOomCatch = true;
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let ${local} = run BridgeRuntime.readOwnedBytes(p_${i}_ptr, p_${i}_len)`);
        argExprs.push(`move ${local}`);
      } else if (p.lane === "wire") {
        if (p.needsAllocator) {
          needsAllocator = true;
          needsOomCatch = true;
        }
        usedStd.wireReader = true;
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let mut __r_${i} = WireReader.make(p_${i}_ptr, p_${i}_len)`);
        emitSilkReadToVar("", p.type, `__r_${i}`, `&mut __r_${i}`, local, argPrepLines);
        argPrepLines.push(`__r_${i}.finish()`);
        argExprs.push(moveExpr(p.type, local));
      } else if (p.lane === "resource_handle") {
        usedStd.tableRuntime = true;
        const resTy = ensureModuleNominal(p.resourceId);
        cParams.push(`p_${i}_slot: u32`, `p_${i}_gen: u32`);
        if (p.mode === "shared") {
          usedStd.pointer = true;
          argPrepLines.push(`let __ptr_${i} = TableRuntime.acquireShared<${resTy}>(p_${i}_slot, p_${i}_gen)`);
          argPrepLines.push(`let __hanc_${i}: u8 = 0`);
          argPrepLines.push(`let ${local} = unsafe Pointer.borrow<u8, ${resTy}>(&__hanc_${i}, __ptr_${i})`);
          argExprs.push(local);
          postReleaseLines.push(`TableRuntime.releaseShared<${resTy}>(p_${i}_slot, p_${i}_gen)`);
        } else if (p.mode === "mut") {
          usedStd.pointer = true;
          argPrepLines.push(`let __ptr_${i} = TableRuntime.acquireMut<${resTy}>(p_${i}_slot, p_${i}_gen)`);
          argPrepLines.push(`let mut __hanc_${i}: u8 = 0`);
          argPrepLines.push(`let ${local} = unsafe Pointer.borrowMut<u8, ${resTy}>(&mut __hanc_${i}, __ptr_${i})`);
          argExprs.push(`move ${local}`);
          postReleaseLines.push(`TableRuntime.releaseMut<${resTy}>(p_${i}_slot, p_${i}_gen)`);
        } else {
          needsAllocator = true;
          needsOomCatch = true;
          argPrepLines.push(`let ${local} = run TableRuntime.takeOwned<${resTy}>(p_${i}_slot, p_${i}_gen)`);
          argExprs.push(`move ${local}`);
        }
      }
    }
    cParams.push(`outPtr: *mut ResultHeader`);

    const callTarget = callable.ownerId
      ? `${ensureModuleNominal(callable.ownerId)}.${callable.name}`
      : `__wb_mod.${callable.name}`;

    // ---- Case A: Direct async `effect fn` requiring `? &mut Scheduler` ----
    if (callable.asyncKind === "deferred_effect") {
      usedStd.deferredHeaderRunner = true;
      const taskStruct = `__wb_dt_${tagId}`;
      const fieldDecls = [];
      const fieldInits = [];
      const fieldUnpacks = [];
      const taskArgs = [];
      for (let i = 0; i < callable.params.length; i++) {
        const p = callable.params[i];
        const pTy = silkTypeExpr(p.type);
        if (p.lane === "scalar") {
          fieldDecls.push(`  p_${i}: ${pTy},`);
          fieldInits.push(`p_${i}: ${argExprs[i]}`);
          taskArgs.push(`self.p_${i}`);
        } else {
          fieldDecls.push(`  p_${i}: Option<${pTy}>,`);
          fieldInits.push(`p_${i}: Option<${pTy}>.some(${argExprs[i]})`);
          fieldUnpacks.push(
            `    let __tp_${i} = match move takeOption<${pTy}>(&mut self.p_${i}) { Option<${pTy}>.Some { value: __v } => move __v Option<${pTy}>.None => Intrinsic.trap("wasm.bridge: task already consumed") }`,
          );
          taskArgs.push(`move __tp_${i}`);
        }
      }

      const taskProviders = [];
      const taskPipes = [];
      if (callable.services.allocator) {
        usedStd.allocator = true;
        usedStd.effect = true;
        taskProviders.push(`    let mut __tAlloc = Allocator.systemAllocatorProvider()`);
        taskPipes.push(`|> Effect.provideMut<Allocator>(&mut __tAlloc)`);
      }
      if (callable.services.systemClock) {
        usedStd.sysClock = true;
        usedStd.effect = true;
        taskProviders.push(`    let mut __tClock = OsSystemClock.make()`);
        taskPipes.push(`|> Effect.provideMut<SystemClock>(&mut __tClock)`);
      }
      if (callable.services.random) {
        usedStd.random = true;
        usedStd.effect = true;
        taskProviders.push(`    let mut __tRng = OsRandom.make()`);
        taskPipes.push(`|> Effect.provideMut<Random>(&mut __tRng)`);
      }

      if (tracingLive) {
        usedStd.parentTraceContext = true;
        fieldDecls.push(`  traceParent: ParentTraceContext,`);
        fieldInits.push(`traceParent: TraceRuntime.captureEntry()`);
      }

      const taskLines = [
        `struct ${taskStruct} {`,
        ...fieldDecls,
        `}`,
        `impl DeferredHeaderRunner for ${taskStruct} {`,
        `  effect fn runHeader(self: &mut Self) -> ResultHeader ? &mut Scheduler | &mut MonotonicClock {`,
        ...(tracingLive ? [`    return run TraceRuntime.withParent(self.traceParent, effect {`] : []),
        ...fieldUnpacks,
        ...taskProviders,
      ];

      const retTy = silkTypeExpr(callable.ret.type);
      const rawUserCall = `${callTarget}(${taskArgs.join(", ")})`;
      if (callable.asyncErrors.length === 0) {
        taskLines.push(`    let __val = run ${rawUserCall} ${taskPipes.join(" ")}`);
        taskLines.push(...emitMakeHeaderLines("    ", callable.ret, "__val"));
      } else {
        usedStd.effect = true;
        usedStd.result = true;
        const errUnion = callable.asyncErrors.map((e) => (e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type))).join(" | ");
        taskLines.push(`    let __res = run Effect.result(${rawUserCall}) ${taskPipes.join(" ")}`);
        taskLines.push(`    match move __res {`);
        taskLines.push(`      Result<${retTy}, ${errUnion}>.Success { value: __val } => {`);
        taskLines.push(...emitMakeHeaderLines("        ", callable.ret, "__val"));
        taskLines.push(`      }`);
        taskLines.push(`      Result<${retTy}, ${errUnion}>.Failure { error: __err } => {`);
        taskLines.push(...emitErrorHeaderMatchLines("        ", callable.asyncErrors, "__err"));
        taskLines.push(`      }`);
        taskLines.push(`    }`);
      }
      if (tracingLive) taskLines.push(`    })`);
      taskLines.push(`  }`);
      taskLines.push(`}`);
      thunkBlocks.push(taskLines.join("\n"));

      const exportLines = [`export "C" fn ${callable.wasmName}(${cParams.join(", ")}) -> () {`];
      exportLines.push(`  BridgeRuntime.observeSync(`);
      if (tracingLive) exportLines.push(`    TraceRuntime.withEntry(`);
      exportLines.push(`    effect {`);
      if (needsOomCatch) {
        usedStd.allocator = true;
        usedStd.effect = true;
        usedStd.result = true;
        usedStd.oom = true;
        usedStd.tagDefect = true;
        exportLines.push(`      let mut __alloc = Allocator.systemAllocatorProvider()`);
        exportLines.push(`      let __prep = run Effect.result(effect {`);
        for (const l of argPrepLines) exportLines.push(`        ${l}`);
        exportLines.push(`        return ${taskStruct} { ${fieldInits.join(", ")} }`);
        exportLines.push(`      }) |> Effect.provideMut<Allocator>(&mut __alloc)`);
        exportLines.push(`      match move __prep {`);
        exportLines.push(`        Result<${taskStruct}, OutOfMemoryError>.Success { value: __task } => {`);
        exportLines.push(`          AsyncRuntime.startDeferred<${taskStruct}>(move __task, outPtr)`);
        exportLines.push(`        }`);
        exportLines.push(`        Result<${taskStruct}, OutOfMemoryError>.Failure { .. } => {`);
        exportLines.push(`          BridgeRuntime.writeUnit(outPtr, TAG_GUEST_DEFECT)`);
        exportLines.push(`        }`);
        exportLines.push(`      }`);
      } else {
        for (const l of argPrepLines) exportLines.push(`      ${l}`);
        exportLines.push(`      AsyncRuntime.startDeferred<${taskStruct}>(${taskStruct} { ${fieldInits.join(", ")} }, outPtr)`);
      }
      exportLines.push(`      return ()`);
      exportLines.push(`    },`);
      if (tracingLive) exportLines.push(`    ),`);
      exportLines.push(`  )`);
      exportLines.push(`}`);
      thunkBlocks.push(exportLines.join("\n"));
      return;
    }

    // ---- Case B: Factory returning `WasmDeferred<A, E>` ----
    if (callable.asyncKind === "deferred") {
      usedStd.deferredHeaderRunner = true;
      usedStd.wasmDeferred = true;
      if (tracingLive) usedStd.parentTraceContext = true;
      const defTy = silkTypeExpr(callable.rawResultType);
      const taskStruct = `__wb_dt_${tagId}`;
      const retTy = silkTypeExpr(callable.ret.type);
      const taskLines = [
        `struct ${taskStruct} {`,
        `  def: Option<${defTy}>,`,
        ...(tracingLive ? [`  traceParent: ParentTraceContext,`] : []),
        `}`,
        `impl DeferredHeaderRunner for ${taskStruct} {`,
        `  effect fn runHeader(self: &mut Self) -> ResultHeader ? &mut Scheduler | &mut MonotonicClock {`,
        ...(tracingLive ? [`    return run TraceRuntime.withParent(self.traceParent, effect {`] : []),
        `    let __d = match move takeOption<${defTy}>(&mut self.def) {`,
        `      Option<${defTy}>.Some { value: __v } => move __v`,
        `      Option<${defTy}>.None => Intrinsic.trap("wasm.bridge: WasmDeferred already executed")`,
        `    }`,
      ];
      if (callable.asyncErrors.length === 0) {
        taskLines.push(`    let __val = run __d.execute()`);
        taskLines.push(...emitMakeHeaderLines("    ", callable.ret, "__val"));
      } else {
        usedStd.effect = true;
        usedStd.result = true;
        const errUnion = callable.asyncErrors.map((e) => (e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type))).join(" | ");
        taskLines.push(`    let __res = run Effect.result(__d.execute())`);
        taskLines.push(`    match move __res {`);
        taskLines.push(`      Result<${retTy}, ${errUnion}>.Success { value: __val } => {`);
        taskLines.push(...emitMakeHeaderLines("        ", callable.ret, "__val"));
        taskLines.push(`      }`);
        taskLines.push(`      Result<${retTy}, ${errUnion}>.Failure { error: __err } => {`);
        taskLines.push(...emitErrorHeaderMatchLines("        ", callable.asyncErrors, "__err"));
        taskLines.push(`      }`);
        taskLines.push(`    }`);
      }
      if (tracingLive) taskLines.push(`    })`);
      taskLines.push(`  }`);
      taskLines.push(`}`);
      thunkBlocks.push(taskLines.join("\n"));

      emitFactoryExport(callable, cParams, argPrepLines, argExprs, postReleaseLines, needsAllocator, needsOomCatch, callTarget, defTy, (okVar) => [
        tracingLive
          ? `AsyncRuntime.startDeferred<${taskStruct}>(${taskStruct} { def: Option<${defTy}>.some(move ${okVar}), traceParent: TraceRuntime.captureEntry() }, outPtr)`
          : `AsyncRuntime.startDeferred<${taskStruct}>(${taskStruct} { def: Option<${defTy}>.some(move ${okVar}) }, outPtr)`,
      ]);
      return;
    }

    // ---- Case C: Factory returning `WasmStream<A, E>` ----
    if (callable.asyncKind === "stream") {
      usedStd.streamEncoder = true;
      usedStd.driveStreamForwarder = true;
      usedStd.asyncTaskRunner = true;
      usedStd.wasmStream = true;
      usedStd.wasmStreamParts = true;
      usedStd.streamItem = true;
      usedStd.channel = true;
      usedStd.receiver = true;
      usedStd.handleRef = true;
      usedStd.allocator = true;
      usedStd.effect = true;
      usedStd.result = true;
      usedStd.oom = true;
      usedStd.tagDefect = true;

      const streamTy = silkTypeExpr(callable.rawResultType);
      const itemTy = silkTypeExpr(callable.ret.type);
      const errTy =
        callable.streamErrors.length === 0
          ? "never"
          : callable.streamErrors.map((e) => (e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type))).join(" | ");
      const encStruct = `__wb_se_${tagId}`;
      const fwdStruct = `__wb_sf_${tagId}`;

      const itemEncLines = (() => {
        if (callable.ret.lane === "unit") {
          return [`    return ResultHeader { tag: TAG_OK, ptr: 0, len: 0, cap: 0 }`];
        }
        if (callable.ret.lane === "string_owned") {
          usedStd.string = true;
          return [`    return BridgeRuntime.makePayloadHeader(TAG_OK, String.utf8Bytes(item.view()))`];
        }
        if (callable.ret.lane === "bytes_owned") {
          return [`    return BridgeRuntime.makePayloadHeader(TAG_OK, item.asSlice())`];
        }
        usedStd.wireWriter = true;
        const out = [`    let mut __w = WireWriter.make()`];
        emitSilkWriteLines("    ", callable.ret.type, "item", true, "__w", "&mut __w", out);
        out.push(`    return __w.intoHeader(TAG_OK)`);
        return out;
      })();

      const errEncLines = (() => {
        if (callable.streamErrors.length === 0) {
          return [`    return ResultHeader { tag: TAG_GUEST_DEFECT, ptr: 0, len: 0, cap: 0 }`];
        }
        if (callable.streamErrors.length === 1) {
          const e = callable.streamErrors[0];
          if (e.payloadFree) {
            return [`    return ResultHeader { tag: ${e.tag}, ptr: 0, len: 0, cap: 0 }`];
          }
          usedStd.wireWriter = true;
          const out = [`    let mut __w = WireWriter.make()`];
          emitSilkWriteLines("    ", e.type, "error", true, "__w", "&mut __w", out);
          out.push(`    return __w.intoHeader(${e.tag})`);
          return out;
        }
        const out = [`    return match error {`];
        for (const e of callable.streamErrors) {
          const eTy = e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type);
          if (e.payloadFree) {
            out.push(`      ${eTy} _ => ResultHeader { tag: ${e.tag}, ptr: 0, len: 0, cap: 0 }`);
          } else {
            usedStd.wireWriter = true;
            out.push(`      ${eTy} __ev => {`);
            out.push(`        let mut __w = WireWriter.make()`);
            emitSilkWriteLines(`        `, e.type, "__ev", false, "__w", "&mut __w", out);
            out.push(`        __w.intoHeader(${e.tag})`);
            out.push(`      }`);
          }
        }
        out.push(`    }`);
        return out;
      })();

      thunkBlocks.push(
        [
          `struct ${encStruct} {}`,
          `impl StreamEncoder<${itemTy}, ${errTy}> for ${encStruct} {`,
          `  fn encodeItem(self: &Self, item: &${itemTy}) -> ResultHeader {`,
          ...itemEncLines,
          `  }`,
          `  fn encodeError(self: &Self, error: &${errTy}) -> ResultHeader {`,
          ...errEncLines,
          `  }`,
          `}`,
          `struct ${fwdStruct} {`,
          `  slot: u32,`,
          `  gen: u32,`,
          `  creditReceiver: Option<Receiver<u32>>,`,
          `  dataReceiver: Option<Receiver<StreamItem<${itemTy}, ${errTy}>>>,`,
          `}`,
          `impl AsyncTaskRunner for ${fwdStruct} {`,
          `  effect fn runTask(self: &mut Self) -> () ? &mut Scheduler | &mut MonotonicClock {`,
          `    if let Option<Receiver<u32>>.Some { value: __cr } = move takeOption<Receiver<u32>>(&mut self.creditReceiver) {`,
          `      if let Option<Receiver<StreamItem<${itemTy}, ${errTy}>>>.Some { value: __dr } = move takeOption<Receiver<StreamItem<${itemTy}, ${errTy}>>>(&mut self.dataReceiver) {`,
          `        run driveStreamForwarder<${itemTy}, ${errTy}, ${encStruct}>(self.slot, self.gen, move __cr, move __dr, ${encStruct} {})`,
          `      }`,
          `    }`,
          `    return ()`,
          `  }`,
          `}`,
        ].join("\n"),
      );

      emitFactoryExport(callable, cParams, argPrepLines, argExprs, postReleaseLines, true, needsOomCatch, callTarget, streamTy, (okVar) => [
        `let WasmStreamParts<${itemTy}, ${errTy}> { receiver: __dr, producer: __prod } = ${okVar}.intoParts()`,
        `let mut __cAlloc = Allocator.systemAllocatorProvider()`,
        `let __cChRes = run Effect.result(Channel<u32>.make(16)) |> Effect.provideMut<Allocator>(&mut __cAlloc)`,
        `match move __cChRes {`,
        `  Result<Channel<u32>, OutOfMemoryError>.Success { value: __cch } => {`,
        `    let Channel<u32> { sender: __cs, receiver: __cr } = move __cch`,
        `    match AsyncRuntime.openStreamSlot(move __cs) {`,
        `      Option<HandleRef>.Some { value: __sh } => {`,
        `        AsyncRuntime.launchStream<${fwdStruct}>(__sh.slot, __sh.gen, ${fwdStruct} { slot: __sh.slot, gen: __sh.gen, creditReceiver: Option<Receiver<u32>>.some(move __cr), dataReceiver: Option<Receiver<StreamItem<${itemTy}, ${errTy}>>>.some(move __dr) }, move __prod, outPtr)`,
        `      }`,
        `      Option<HandleRef>.None => {`,
        `        drop __cr`,
        `        drop __dr`,
        `        drop __prod`,
        `        BridgeRuntime.writeUnit(outPtr, TAG_GUEST_DEFECT)`,
        `      }`,
        `    }`,
        `  }`,
        `  Result<Channel<u32>, OutOfMemoryError>.Failure { .. } => {`,
        `    drop __dr`,
        `    drop __prod`,
        `    BridgeRuntime.writeUnit(outPtr, TAG_GUEST_DEFECT)`,
        `  }`,
        `}`,
      ]);
      return;
    }
  }

  function emitFactoryExport(
    callable,
    cParams,
    argPrepLines,
    argExprs,
    postReleaseLines,
    needsAllocator,
    needsOomCatch,
    callTarget,
    factoryRetTy,
    onSuccessLinesFn,
  ) {
    const callPrefix = callable.isEffect ? "run " : "";
    const rawCall = `${callPrefix}${callTarget}(${argExprs.join(", ")})`;
    const providerSetup = [];
    const pipeChain = [];
    if (needsAllocator) {
      usedStd.allocator = true;
      usedStd.effect = true;
      providerSetup.push(`let mut __alloc = Allocator.systemAllocatorProvider()`);
      pipeChain.push(`|> Effect.provideMut<Allocator>(&mut __alloc)`);
    }
    if (callable.services.systemClock) {
      usedStd.sysClock = true;
      usedStd.effect = true;
      providerSetup.push(`let mut __sysClock = OsSystemClock.make()`);
      pipeChain.push(`|> Effect.provideMut<SystemClock>(&mut __sysClock)`);
    }
    if (callable.services.random) {
      usedStd.random = true;
      usedStd.effect = true;
      providerSetup.push(`let mut __rng = OsRandom.make()`);
      pipeChain.push(`|> Effect.provideMut<Random>(&mut __rng)`);
    }
    if (callable.services.monotonicClock) {
      usedStd.monoClock = true;
      usedStd.nonWaitingClock = true;
      usedStd.effect = true;
      providerSetup.push(`let mut __monoClock = NonWaitingClock.make()`);
      pipeChain.push(`|> Effect.provideMut<MonotonicClock>(&mut __monoClock)`);
    }

    const factoryErrors = callable.factoryErrors ?? [];
    const oomDeclared = factoryErrors.find((e) => e.isOom);
    if (needsOomCatch) usedStd.oom = true;
    const innerErrTypes = factoryErrors.map((e) => (e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type)));
    if (needsOomCatch && !oomDeclared) innerErrTypes.push("OutOfMemoryError");

    const lines = [`export "C" fn ${callable.wasmName}(${cParams.join(", ")}) -> () {`];
    lines.push(`  BridgeRuntime.observeSync(`);
    if (tracingLive) lines.push(`    TraceRuntime.withEntry(`);
    lines.push(`    effect {`);
    for (const s of providerSetup) lines.push(`      ${s}`);

    const innerBodyLines = [];
    for (const l of argPrepLines) innerBodyLines.push(`        ${l}`);
    if (postReleaseLines.length > 0 && factoryErrors.length > 0) {
      usedStd.effect = true;
      usedStd.result = true;
      const userErrUnion = factoryErrors.map((e) => (e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type))).join(" | ");
      innerBodyLines.push(`        let __callRes = run Effect.result(effect { return ${rawCall} })`);
      for (const l of postReleaseLines) innerBodyLines.push(`        ${l}`);
      innerBodyLines.push(`        return match move __callRes {`);
      innerBodyLines.push(`          Result<${factoryRetTy}, ${userErrUnion}>.Success { value: __v } => move __v`);
      innerBodyLines.push(`          Result<${factoryRetTy}, ${userErrUnion}>.Failure { error: __e } => { fail move __e }`);
      innerBodyLines.push(`        }`);
    } else {
      innerBodyLines.push(`        let __okVal = ${rawCall}`);
      for (const l of postReleaseLines) innerBodyLines.push(`        ${l}`);
      innerBodyLines.push(`        return move __okVal`);
    }

    const innerExpr = `effect {\n${innerBodyLines.join("\n")}\n      }`;
    if (innerErrTypes.length === 0) {
      lines.push(`      let __val = run ${innerExpr} ${pipeChain.join(" ")}`);
      for (const l of onSuccessLinesFn("__val")) lines.push(`      ${l}`);
    } else {
      usedStd.effect = true;
      usedStd.result = true;
      const innerErrStr = innerErrTypes.join(" | ");
      lines.push(`      let __outcome = run Effect.result(${innerExpr}) ${pipeChain.join(" ")}`);
      lines.push(`      match move __outcome {`);
      lines.push(`        Result<${factoryRetTy}, ${innerErrStr}>.Success { value: __val } => {`);
      for (const l of onSuccessLinesFn("__val")) lines.push(`          ${l}`);
      lines.push(`        }`);
      lines.push(`        Result<${factoryRetTy}, ${innerErrStr}>.Failure { error: __err } => {`);
      if (innerErrTypes.length === 1) {
        const onlyErr = factoryErrors[0];
        if (!onlyErr) {
          usedStd.tagDefect = true;
          lines.push(`          drop __err`);
          lines.push(`          BridgeRuntime.writeUnit(outPtr, TAG_GUEST_DEFECT)`);
        } else if (onlyErr.payloadFree) {
          lines.push(`          drop __err`);
          lines.push(`          BridgeRuntime.writeUnit(outPtr, ${onlyErr.tag})`);
        } else {
          usedStd.wireWriter = true;
          lines.push(`          let mut __w = WireWriter.make()`);
          emitSilkWriteLines(`          `, onlyErr.type, "__err", false, "__w", "&mut __w", lines);
          lines.push(`          __w.writeInto(outPtr, ${onlyErr.tag})`);
          lines.push(`          drop __err`);
        }
      } else {
        lines.push(`          match move __err {`);
        for (const e of factoryErrors) {
          const eTy = e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type);
          if (e.payloadFree) {
            lines.push(`            ${eTy} __v => {`);
            lines.push(`              drop __v`);
            lines.push(`              BridgeRuntime.writeUnit(outPtr, ${e.tag})`);
            lines.push(`            }`);
          } else {
            usedStd.wireWriter = true;
            lines.push(`            ${eTy} __v => {`);
            lines.push(`              let mut __w = WireWriter.make()`);
            emitSilkWriteLines(`              `, e.type, "__v", false, "__w", "&mut __w", lines);
            lines.push(`              __w.writeInto(outPtr, ${e.tag})`);
            lines.push(`              drop __v`);
            lines.push(`            }`);
          }
        }
        if (needsOomCatch && !oomDeclared) {
          usedStd.tagDefect = true;
          lines.push(`            OutOfMemoryError __v => {`);
          lines.push(`              drop __v`);
          lines.push(`              BridgeRuntime.writeUnit(outPtr, TAG_GUEST_DEFECT)`);
          lines.push(`            }`);
        }
        lines.push(`          }`);
      }
      lines.push(`        }`);
      lines.push(`      }`);
    }
    lines.push(`      return ()`);
    lines.push(`    },`);
    if (tracingLive) lines.push(`    ),`);
    lines.push(`  )`);
    lines.push(`}`);
    thunkBlocks.push(lines.join("\n"));
  }

  function emitCallable(callable) {
    if (callable.asyncKind !== "sync") {
      emitAsyncCallable(callable);
      return;
    }
    const cParams = [];
    const argPrepLines = [];
    const argExprs = [];
    const postReleaseLines = [];
    let needsAllocator = callable.services.allocator;
    let needsOomCatch = false;

    for (let i = 0; i < callable.params.length; i++) {
      const p = callable.params[i];
      const local = `__arg_${i}`;
      if (p.lane === "scalar") {
        cParams.push(`p_${i}: ${cParamType(p.primitive)}`);
        argExprs.push(convertFromC(p.primitive, `p_${i}`));
      } else if (p.lane === "string_ref") {
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let __anc_${i}: u8 = 0`);
        argPrepLines.push(`let ${local} = unsafe BridgeRuntime.borrowString<u8>(&__anc_${i}, p_${i}_ptr, p_${i}_len)`);
        argExprs.push(local);
      } else if (p.lane === "bytes_ref") {
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let __anc_${i}: u8 = 0`);
        argPrepLines.push(`let ${local} = unsafe BridgeRuntime.borrowBytes<u8>(&__anc_${i}, p_${i}_ptr, p_${i}_len)`);
        argExprs.push(local);
      } else if (p.lane === "string_owned") {
        needsAllocator = true;
        needsOomCatch = true;
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let ${local} = run BridgeRuntime.readOwnedString(p_${i}_ptr, p_${i}_len)`);
        argExprs.push(`move ${local}`);
      } else if (p.lane === "bytes_owned") {
        needsAllocator = true;
        needsOomCatch = true;
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let ${local} = run BridgeRuntime.readOwnedBytes(p_${i}_ptr, p_${i}_len)`);
        argExprs.push(`move ${local}`);
      } else if (p.lane === "wire") {
        if (p.needsAllocator) {
          needsAllocator = true;
          needsOomCatch = true;
        }
        usedStd.wireReader = true;
        cParams.push(`p_${i}_ptr: ?[*]const u8`, `p_${i}_len: usize`);
        argPrepLines.push(`let mut __r_${i} = WireReader.make(p_${i}_ptr, p_${i}_len)`);
        emitSilkReadToVar("", p.type, `__r_${i}`, `&mut __r_${i}`, local, argPrepLines);
        argPrepLines.push(`__r_${i}.finish()`);
        argExprs.push(moveExpr(p.type, local));
      } else if (p.lane === "resource_handle") {
        usedStd.tableRuntime = true;
        const resTy = ensureModuleNominal(p.resourceId);
        cParams.push(`p_${i}_slot: u32`, `p_${i}_gen: u32`);
        if (p.mode === "shared") {
          usedStd.pointer = true;
          argPrepLines.push(`let __ptr_${i} = TableRuntime.acquireShared<${resTy}>(p_${i}_slot, p_${i}_gen)`);
          argPrepLines.push(`let __hanc_${i}: u8 = 0`);
          argPrepLines.push(`let ${local} = unsafe Pointer.borrow<u8, ${resTy}>(&__hanc_${i}, __ptr_${i})`);
          argExprs.push(local);
          postReleaseLines.push(`TableRuntime.releaseShared<${resTy}>(p_${i}_slot, p_${i}_gen)`);
        } else if (p.mode === "mut") {
          usedStd.pointer = true;
          argPrepLines.push(`let __ptr_${i} = TableRuntime.acquireMut<${resTy}>(p_${i}_slot, p_${i}_gen)`);
          argPrepLines.push(`let mut __hanc_${i}: u8 = 0`);
          argPrepLines.push(`let ${local} = unsafe Pointer.borrowMut<u8, ${resTy}>(&mut __hanc_${i}, __ptr_${i})`);
          argExprs.push(`move ${local}`);
          postReleaseLines.push(`TableRuntime.releaseMut<${resTy}>(p_${i}_slot, p_${i}_gen)`);
        } else {
          needsAllocator = true;
          needsOomCatch = true;
          argPrepLines.push(`let ${local} = run TableRuntime.takeOwned<${resTy}>(p_${i}_slot, p_${i}_gen)`);
          argExprs.push(`move ${local}`);
        }
      }
    }

    if (callable.ret.lane === "resource_handle") {
      needsAllocator = true;
      needsOomCatch = true;
      usedStd.tableRuntime = true;
      usedStd.handleRef = true;
    }

    if (callable.usesResultHeader) {
      usedStd.resultHeader = true;
      usedStd.tagOk = true;
      cParams.push(`outPtr: *mut ResultHeader`);
    }

    const callTarget = callable.ownerId
      ? `${ensureModuleNominal(callable.ownerId)}.${callable.name}`
      : `__wb_mod.${callable.name}`;
    const callPrefix = callable.isEffect ? "run " : "";
    const rawCall = `${callPrefix}${callTarget}(${argExprs.join(", ")})`;

    // Build provider chain for services.
    const providerSetup = [];
    const pipeChain = [];
    if (needsAllocator) {
      usedStd.allocator = true;
      usedStd.effect = true;
      providerSetup.push(`let mut __alloc = Allocator.systemAllocatorProvider()`);
      pipeChain.push(`|> Effect.provideMut<Allocator>(&mut __alloc)`);
    }
    if (callable.services.systemClock) {
      usedStd.sysClock = true;
      usedStd.effect = true;
      providerSetup.push(`let mut __sysClock = OsSystemClock.make()`);
      pipeChain.push(`|> Effect.provideMut<SystemClock>(&mut __sysClock)`);
    }
    if (callable.services.random) {
      usedStd.random = true;
      usedStd.effect = true;
      providerSetup.push(`let mut __rng = OsRandom.make()`);
      pipeChain.push(`|> Effect.provideMut<Random>(&mut __rng)`);
    }
    if (callable.services.monotonicClock) {
      usedStd.monoClock = true;
      usedStd.nonWaitingClock = true;
      usedStd.effect = true;
      providerSetup.push(`let mut __monoClock = NonWaitingClock.make()`);
      pipeChain.push(`|> Effect.provideMut<MonotonicClock>(&mut __monoClock)`);
    }

    if (!callable.usesResultHeader) {
      // Direct fast path: `! never`, returns `()` or scalar, no owned-alloc params.
      const cRet = callable.ret.lane === "unit" ? "()" : cParamType(callable.ret.primitive);
      const lines = [];
      lines.push(`export "C" fn ${callable.wasmName}(${cParams.join(", ")}) -> ${cRet} {`);
      lines.push(`  return BridgeRuntime.observeSync(`);
      if (tracingLive) lines.push(`    TraceRuntime.withEntry(`);
      lines.push(`    effect {`);
      for (const s of providerSetup) lines.push(`      ${s}`);
      if (pipeChain.length > 0) {
        lines.push(`      let __val = run effect {`);
        for (const l of argPrepLines) lines.push(`        ${l}`);
        lines.push(`        let __r = ${rawCall}`);
        for (const l of postReleaseLines) lines.push(`        ${l}`);
        lines.push(`        return __r`);
        lines.push(`      } ${pipeChain.join(" ")}`);
      } else {
        for (const l of argPrepLines) lines.push(`      ${l}`);
        lines.push(`      let __val = ${rawCall}`);
        for (const l of postReleaseLines) lines.push(`      ${l}`);
      }
      if (callable.ret.lane === "unit") {
        lines.push(`      drop __val`);
        lines.push(`      return ()`);
      } else {
        lines.push(`      return ${convertToC(callable.ret.primitive, "__val")}`);
      }
      lines.push(`    },`);
      if (tracingLive) lines.push(`    ),`);
      lines.push(`  )`);
      lines.push(`}`);
      thunkBlocks.push(lines.join("\n"));
      return;
    }

    // General path: writes outcome into `outPtr: *mut ResultHeader`.
    // Build inner effect that prepares owned args, calls user fn, releases borrows, and inserts handle if needed.
    usedStd.effect = true;
    usedStd.result = true;
    const oomDeclared = callable.errors.find((e) => e.isOom);
    if (needsOomCatch) usedStd.oom = true;

    // Collect combined error union of inner effect.
    const innerErrTypes = [];
    for (const e of callable.errors) {
      innerErrTypes.push(e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type));
    }
    if (needsOomCatch && !oomDeclared) {
      innerErrTypes.push("OutOfMemoryError");
    }
    const innerOkType =
      callable.ret.lane === "resource_handle"
        ? "HandleRef"
        : callable.ret.lane === "string_ref"
          ? "String"
          : silkTypeExpr(callable.ret.type);
    if (callable.ret.lane === "string_ref") {
      usedStd.string = true;
      needsAllocator = true;
      if (!needsOomCatch) {
        needsOomCatch = true;
        usedStd.oom = true;
        if (!oomDeclared) innerErrTypes.push("OutOfMemoryError");
      }
      if (!providerSetup.some((s) => s.includes("__alloc"))) {
        usedStd.allocator = true;
        providerSetup.unshift(`let mut __alloc = Allocator.systemAllocatorProvider()`);
        pipeChain.unshift(`|> Effect.provideMut<Allocator>(&mut __alloc)`);
      }
    }

    const lines = [];
    lines.push(`export "C" fn ${callable.wasmName}(${cParams.join(", ")}) -> () {`);
    lines.push(`  BridgeRuntime.observeSync(`);
    if (tracingLive) lines.push(`    TraceRuntime.withEntry(`);
    lines.push(`    effect {`);
    for (const s of providerSetup) lines.push(`      ${s}`);

    // Note: borrow releases MUST run even if user call fails with a typed error!
    const hasPostRelease = postReleaseLines.length > 0;
    const userErrUnion = callable.errors.map((e) => (e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type))).join(" | ");
    const userRetType = silkTypeExpr(callable.ret.type);

    const innerBodyLines = [];
    for (const l of argPrepLines) innerBodyLines.push(`        ${l}`);
    if (hasPostRelease && callable.errors.length > 0) {
      innerBodyLines.push(`        let __callRes = run Effect.result(effect { return ${rawCall} })`);
      for (const l of postReleaseLines) innerBodyLines.push(`        ${l}`);
      innerBodyLines.push(`        let __okVal = match move __callRes {`);
      innerBodyLines.push(`          Result<${userRetType}, ${userErrUnion}>.Success { value: __v } => move __v`);
      innerBodyLines.push(`          Result<${userRetType}, ${userErrUnion}>.Failure { error: __e } => { fail move __e }`);
      innerBodyLines.push(`        }`);
    } else {
      innerBodyLines.push(`        let __okVal = ${rawCall}`);
      for (const l of postReleaseLines) innerBodyLines.push(`        ${l}`);
    }

    if (callable.ret.lane === "resource_handle") {
      const resTy = ensureModuleNominal(callable.ret.resourceId);
      innerBodyLines.push(`        return run TableRuntime.insert<${resTy}>(move __okVal)`);
    } else if (callable.ret.lane === "string_ref") {
      innerBodyLines.push(`        return run String.copy(__okVal)`);
    } else {
      innerBodyLines.push(`        return move __okVal`);
    }

    const innerExpr = `effect {\n${innerBodyLines.join("\n")}\n      }`;

    if (innerErrTypes.length === 0) {
      // No failure possible inside inner block.
      lines.push(`      let __val = run ${innerExpr} ${pipeChain.join(" ")}`);
      lines.push(...emitWriteOkLinesForRet("      ", callable.ret, "__val"));
    } else {
      const innerErrStr = innerErrTypes.join(" | ");
      lines.push(`      let __outcome = run Effect.result(${innerExpr}) ${pipeChain.join(" ")}`);
      lines.push(`      match move __outcome {`);
      lines.push(`        Result<${innerOkType}, ${innerErrStr}>.Success { value: __val } => {`);
      lines.push(...emitWriteOkLinesForRet("          ", callable.ret, "__val"));
      lines.push(`        }`);
      lines.push(`        Result<${innerOkType}, ${innerErrStr}>.Failure { error: __err } => {`);
      if (innerErrTypes.length === 1) {
        const onlyErr = callable.errors[0];
        if (!onlyErr) {
          // Only undeclared OOM!
          usedStd.tagDefect = true;
          lines.push(`          drop __err`);
          lines.push(`          BridgeRuntime.writeUnit(outPtr, TAG_GUEST_DEFECT)`);
        } else if (onlyErr.payloadFree) {
          lines.push(`          drop __err`);
          lines.push(`          BridgeRuntime.writeUnit(outPtr, ${onlyErr.tag})`);
        } else {
          usedStd.wireWriter = true;
          lines.push(`          let mut __w = WireWriter.make()`);
          emitSilkWriteLines(`          `, onlyErr.type, "__err", false, "__w", "&mut __w", lines);
          lines.push(`          __w.writeInto(outPtr, ${onlyErr.tag})`);
          lines.push(`          drop __err`);
        }
      } else {
        lines.push(`          match move __err {`);
        for (const e of callable.errors) {
          const eTy = e.isOom ? "OutOfMemoryError" : silkTypeExpr(e.type);
          if (e.payloadFree) {
            lines.push(`            ${eTy} __v => {`);
            lines.push(`              drop __v`);
            lines.push(`              BridgeRuntime.writeUnit(outPtr, ${e.tag})`);
            lines.push(`            }`);
          } else {
            usedStd.wireWriter = true;
            lines.push(`            ${eTy} __v => {`);
            lines.push(`              let mut __w = WireWriter.make()`);
            emitSilkWriteLines(`              `, e.type, "__v", false, "__w", "&mut __w", lines);
            lines.push(`              __w.writeInto(outPtr, ${e.tag})`);
            lines.push(`              drop __v`);
            lines.push(`            }`);
          }
        }
        if (needsOomCatch && !oomDeclared) {
          usedStd.tagDefect = true;
          lines.push(`            OutOfMemoryError __v => {`);
          lines.push(`              drop __v`);
          lines.push(`              BridgeRuntime.writeUnit(outPtr, TAG_GUEST_DEFECT)`);
          lines.push(`            }`);
        }
        lines.push(`          }`);
      }
      lines.push(`        }`);
      lines.push(`      }`);
    }

    lines.push(`      return ()`);
    lines.push(`    },`);
    if (tracingLive) lines.push(`    ),`);
    lines.push(`  )`);
    lines.push(`}`);
    thunkBlocks.push(lines.join("\n"));
  }

  for (const fn of functions) emitCallable(fn);
  for (const res of resources) {
    ensureModuleNominal(res.id);
    usedStd.tableRuntime = true;
    usedStd.allocator = true;
    usedStd.effect = true;
    usedStd.result = true;
    usedStd.oom = true;
    for (const m of res.methods) emitCallable(m);

    const resTy = ensureModuleNominal(res.id);
    thunkBlocks.push(
      [
        `export "C" fn ${res.dropWasmName}(slot: u32, gen: u32) -> () {`,
        `  BridgeRuntime.observeSync(`,
        `    effect {`,
        `      let mut __alloc = Allocator.systemAllocatorProvider()`,
        `      let __dropped = run Effect.result(TableRuntime.dropHandle<${resTy}>(slot, gen))`,
        `        |> Effect.provideMut<Allocator>(&mut __alloc)`,
        `      match move __dropped {`,
        `        Result<(), OutOfMemoryError>.Success { .. } => ()`,
        `        Result<(), OutOfMemoryError>.Failure { .. } => Intrinsic.trap("wasm.bridge: OOM recycling handle slot")`,
        `      }`,
        `      return ()`,
        `    },`,
        `  )`,
        `}`,
      ].join("\n"),
    );
  }

  // Assemble imports (strictly only what's used -> zero warnings!).
  const imports = [];
  if (functions.length > 0) {
    imports.push(`import ${exportImportPath} as __wb_mod`);
  }
  for (const [modPath, typeMap] of importedTypesByMod.entries()) {
    const spec = [...typeMap.entries()].map(([name, alias]) => `${name} as ${alias}`).join(", ");
    imports.push(`import ${moduleImportPath(modPath)} { ${spec} }`);
  }
  if (usedStd.bytes) imports.push(`import silk.collections.bytes { Bytes }`);
  if (usedStd.list) imports.push(`import silk.collections.list { List }`);
  if (usedStd.channel || usedStd.receiver) {
    const chItems = [];
    if (usedStd.channel) chItems.push("Channel");
    if (usedStd.receiver) chItems.push("Receiver");
    imports.push(`import silk.concurrency.channel { ${chItems.join(", ")} }`);
  }
  if (usedStd.scheduler) imports.push(`import silk.concurrency.scheduler { Scheduler }`);
  if (usedStd.effect) imports.push(`import silk.core.effect { Effect }`);
  if (usedStd.option) imports.push(`import silk.core.option { Option }`);
  if (usedStd.result) imports.push(`import silk.core.result { Result }`);
  if (usedStd.allocator || usedStd.oom) {
    const items = [];
    if (usedStd.allocator) items.push("Allocator");
    if (usedStd.oom) items.push("OutOfMemoryError");
    imports.push(`import silk.mem.allocator { ${items.join(", ")} }`);
  }
  if (usedStd.box) imports.push(`import silk.mem.box { Box }`);
  if (usedStd.pointer) imports.push(`import silk.mem.pointer { Pointer }`);
  if (usedStd.i8) imports.push(`import silk.num.i8`);
  if (usedStd.i16) imports.push(`import silk.num.i16`);
  if (usedStd.i32) imports.push(`import silk.num.i32`);
  if (usedStd.isize) imports.push(`import silk.num.isize`);
  if (usedStd.u8) imports.push(`import silk.num.u8`);
  if (usedStd.u16) imports.push(`import silk.num.u16`);
  if (usedStd.u32) imports.push(`import silk.num.u32`);
  if (usedStd.u64) imports.push(`import silk.num.u64`);
  if (usedStd.i64) imports.push(`import silk.num.i64`);
  if (usedStd.f32) imports.push(`import silk.num.f32`);
  if (usedStd.f64) imports.push(`import silk.num.f64`);
  if (usedStd.usize) imports.push(`import silk.num.usize`);
  if (usedStd.issue) imports.push(`import silk.schema.issue { Issue }`);
  if (usedStd.dict) imports.push(`import silk.schema.schema { Dictionary }`);
  if (usedStd.monoClock) imports.push(`import silk.system.monotonic_clock { MonotonicClock }`);
  if (usedStd.random) {
    imports.push(`import silk.system.random { Random }`);
    imports.push(`import silk.system.random_native { OsRandom }`);
  }
  if (usedStd.sysClock) {
    imports.push(`import silk.system.system_clock { SystemClock }`);
    imports.push(`import silk.system.system_clock_native { OsSystemClock }`);
  }
  if (usedStd.string) imports.push(`import silk.text.string { String }`);

  if (hasAsync) {
    const abItems = ["AsyncRuntime"];
    if (usedStd.deferredHeaderRunner) abItems.push("DeferredHeaderRunner");
    if (usedStd.streamEncoder) abItems.push("StreamEncoder");
    if (usedStd.driveStreamForwarder) abItems.push("driveStreamForwarder");
    if (usedStd.takeOption) abItems.push("takeOption");
    imports.push(`import silk.wasm.async_bridge { ${abItems.join(", ")} }`);
  }

  const bridgeItems = ["BridgeRuntime"];
  if (usedStd.asyncTaskRunner) bridgeItems.push("AsyncTaskRunner");
  if (usedStd.handleRef) bridgeItems.push("HandleRef");
  if (usedStd.nonWaitingClock) bridgeItems.push("NonWaitingClock");
  if (usedStd.resultHeader) bridgeItems.push("ResultHeader");
  if (usedStd.streamItem) bridgeItems.push("StreamItem");
  if (usedStd.tagOk) bridgeItems.push("TAG_OK");
  if (usedStd.tagDefect) bridgeItems.push("TAG_GUEST_DEFECT");
  if (usedStd.tableRuntime) bridgeItems.push("TableRuntime");
  if (usedStd.wasmDeferred) bridgeItems.push("WasmDeferred");
  if (usedStd.wasmStream) bridgeItems.push("WasmStream");
  if (usedStd.wasmStreamParts) bridgeItems.push("WasmStreamParts");
  if (usedStd.wireReader) bridgeItems.push("WireReader");
  if (usedStd.wireWriter) bridgeItems.push("WireWriter");
  imports.push(`import silk.wasm.bridge { ${bridgeItems.join(", ")} }`);

  if (tracingLive) {
    const tbItems = ["TraceRuntime"];
    if (usedStd.parentTraceContext) tbItems.unshift("ParentTraceContext");
    imports.push(`import silk.wasm.trace_bridge { ${tbItems.join(", ")} }`);
  }

  const shutdownBody = [
    ...(hasAsync ? [`  AsyncRuntime.shutdown()`] : []),
    ...resources.map((r) => `  TableRuntime.dropAll<${ensureModuleNominal(r.id)}>()`),
    ...(tracingLive ? [`  TraceRuntime.shutdown()`] : []),
  ];

  const traceFixedExports = tracingLive
    ? [
        `export "C" fn silk_wb_trace_set_entry(hasParent: u32, traceHi: u64, traceLo: u64, spanId: u64, flags: u32) -> () {`,
        `  TraceRuntime.setEntry(hasParent, traceHi, traceLo, spanId, flags)`,
        `}`,
        ``,
        `export "C" fn silk_wb_trace_current(outPtr: *mut u64) -> u32 {`,
        `  return TraceRuntime.current(outPtr)`,
        `}`,
        ``,
      ]
    : [];

  const asyncFixedExports = hasAsync
    ? [
        `export "C" fn silk_wb_pump(budget: u32) -> i32 {`,
        `  return AsyncRuntime.pump(budget)`,
        `}`,
        ``,
        `export "C" fn silk_wb_deferred_cancel(slot: u32, gen: u32) -> () {`,
        `  AsyncRuntime.cancelDeferred(slot, gen)`,
        `}`,
        ``,
        `export "C" fn silk_wb_stream_pull(slot: u32, gen: u32, maxItems: u32) -> () {`,
        `  AsyncRuntime.pullStream(slot, gen, maxItems)`,
        `}`,
        ``,
        `export "C" fn silk_wb_stream_drop(slot: u32, gen: u32) -> () {`,
        `  AsyncRuntime.dropStream(slot, gen)`,
        `}`,
        ``,
      ]
    : [];

  const out = [
    `//! Auto-generated WebAssembly glue module (silk.wasm.bindgen).`,
    `//! Do not edit by hand.`,
    ``,
    ...imports,
    ``,
    `export "C" fn silk_wb_abi_hash() -> u64 {`,
    `  return ${abiHash.toString()}`,
    `}`,
    ``,
    `export "C" fn silk_wb_alloc(size: usize, align: usize) -> ?[*]mut u8 {`,
    `  return BridgeRuntime.alloc(size, align)`,
    `}`,
    ``,
    `export "C" fn silk_wb_free(ptr: ?[*]mut u8, size: usize, align: usize) -> () {`,
    `  BridgeRuntime.free(ptr, size, align)`,
    `}`,
    ``,
    `export "C" fn silk_wb_result_free(ptr: ?[*]mut u8, cap: usize) -> () {`,
    `  BridgeRuntime.resultFree(ptr, cap)`,
    `}`,
    ``,
    `export "C" fn silk_wb_slab_reserve(minBytes: usize) -> ?[*]mut u8 {`,
    `  return BridgeRuntime.slabReserve(minBytes)`,
    `}`,
    ``,
    ...traceFixedExports,
    ...asyncFixedExports,
    `export "C" fn silk_wb_shutdown() -> () {`,
    ...(shutdownBody.length > 0 ? shutdownBody : [`  return ()`]),
    ...(shutdownBody.length > 0 ? [`  return ()`] : []),
    `}`,
    ``,
    ...codecBlocks.flatMap((b) => [b, ``]),
    ...thunkBlocks.flatMap((b) => [b, ``]),
    `pub fn main() -> i32 {`,
    `  return 0`,
    `}`,
    ``,
  ];

  return out.join("\n");
}

// ============================================================================
// Documentation -> TSDoc helpers
// ============================================================================

function buildDocIndex(manifest, targetModule) {
  const index = {
    moduleDoc: null,
    items: new Map(), // "Name" or "Parent.Name" -> { markdown, links }
  };
  const docModel = manifest.documentation;
  if (!docModel || !Array.isArray(docModel.modules)) return index;

  const targetBase = targetModule.path.replace(/\.silk$/, "").replace(/^src\//, "");
  for (const mod of docModel.modules) {
    const isTarget =
      mod.name === targetBase ||
      mod.name === path.basename(targetBase) ||
      (typeof mod.sourcePath === "string" && mod.sourcePath.endsWith(targetModule.path));
    if (isTarget && mod.documentation?.markdown) {
      index.moduleDoc = mod.documentation;
    }
    const items = mod.items ?? [];
    for (const item of items) {
      if (!item.documentation?.markdown) continue;
      if (typeof item.parent === "number" && items[item.parent]) {
        const parentName = items[item.parent].name;
        index.items.set(`${parentName}.${item.name}`, item.documentation);
      } else {
        index.items.set(item.name, item.documentation);
      }
    }
  }
  return index;
}

function formatTsDoc(doc, opts, indent = "") {
  if (!opts.emitDocs || !doc || !doc.markdown) return "";
  let md = doc.markdown.trim();
  if (!md) return "";

  // Convert resolved Silk backtick links [`Foo.bar`] -> {@link Foo.bar}
  md = md.replace(/\[`([^`]+)`\]/g, "{@link $1}");

  // Split into sections on `# Heading`
  const sections = [];
  let current = { heading: null, body: [] };
  for (const line of md.split(/\r?\n/)) {
    const m = /^#\s+(.+)$/.exec(line.trim());
    if (m) {
      sections.push(current);
      current = { heading: m[1].trim(), body: [] };
    } else {
      current.body.push(line);
    }
  }
  sections.push(current);

  const outLines = [];
  const remarksParts = [];
  const throwsParts = [];

  for (const sec of sections) {
    const bodyText = sec.body.join("\n").trim();
    if (!bodyText) continue;
    if (sec.heading === null) {
      outLines.push(...bodyText.split("\n"));
    } else if (/^Examples?$/i.test(sec.heading)) {
      if (opts.includeSilkExamples) {
        remarksParts.push(`**Examples**\n${bodyText}`);
      }
    } else if (/^Errors?$/i.test(sec.heading)) {
      if (opts.useThrowsTag) {
        for (const l of bodyText.split("\n")) {
          const cleaned = l.replace(/^[-*]\s+/, "").trim();
          if (cleaned) throwsParts.push(`@throws ${cleaned}`);
        }
      } else {
        remarksParts.push(`**Errors**\n${bodyText}`);
      }
    } else {
      remarksParts.push(`**${sec.heading}**\n${bodyText}`);
    }
  }

  if (remarksParts.length > 0) {
    if (outLines.length > 0) outLines.push("");
    outLines.push("@remarks");
    outLines.push(...remarksParts.join("\n\n").split("\n"));
  }
  if (throwsParts.length > 0) {
    if (outLines.length > 0) outLines.push("");
    outLines.push(...throwsParts);
  }

  if (outLines.length === 0) return "";
  const escaped = outLines.map((l) => l.replace(/\*\//g, "*\\/"));
  return (
    `${indent}/**\n` +
    escaped.map((l) => (l === "" ? `${indent} *` : `${indent} * ${l}`)).join("\n") +
    `\n${indent} */\n`
  );
}

// ============================================================================
// Phase 2b: TypeScript & Effect Code Generators (`_core.ts`, `index.ts`, `effect.ts`)
// ============================================================================

function tsTypeFor(ty, nominalsById, resourceNameOverride) {
  switch (ty.kind) {
    case "unit":
      return "void";
    case "primitive":
      return BIGINT_PRIMITIVES.has(ty.name) ? "bigint" : ty.name === "bool" ? "boolean" : "number";
    case "string":
      return "string";
    case "array":
      return `readonly (${tsTypeFor(ty.element, nominalsById, resourceNameOverride)})[]`;
    case "reference":
      return tsTypeFor(ty.referent, nominalsById, resourceNameOverride);
    case "slice":
      return "Uint8Array";
    case "nominal": {
      if (ty.id === STRING_ID) return "string";
      if (ty.id === BYTES_ID) return "Uint8Array";
      if (ty.id === OOM_ID) return "OutOfMemoryError";
      if (ty.id === OPTION_ID) {
        return `${tsTypeFor(ty.args[0], nominalsById, resourceNameOverride)} | undefined`;
      }
      if (ty.id === LIST_ID) {
        return `readonly (${tsTypeFor(ty.args[0], nominalsById, resourceNameOverride)})[]`;
      }
      if (ty.id === BOX_ID) {
        return tsTypeFor(ty.args[0], nominalsById, resourceNameOverride);
      }
      if (ty.id === DICT_ID) {
        return `{ readonly [key: string]: ${tsTypeFor(ty.args[0], nominalsById, resourceNameOverride)} }`;
      }
      const nom = nominalsById.get(ty.id);
      if (!nom) return "unknown";
      if (isResourceNominal(nom) && resourceNameOverride) {
        return resourceNameOverride(nom.name);
      }
      return nom.name;
    }
    default:
      return "unknown";
  }
}

function generateCoreTs(model) {
  const { nominalsById, functions, resources, valueNominals, abiHash, hasAsync, hasDeferred, hasStream, tracingLive } = model;
  const needsOutSlot =
    functions.some((f) => f.usesResultHeader) ||
    resources.some((r) => r.methods.some((m) => m.usesResultHeader));

  const typeDecls = [];
  const codecDecls = [];

  // Emit shared TS value types in `_core.ts` so both `index.ts` and `effect.ts` can re-export them.
  for (const nom of valueNominals) {
    if (nom.kind === "enum") {
      const members = (nom.cases ?? []).map((c) => JSON.stringify(c.name)).join(" | ");
      typeDecls.push(`export type ${nom.name} = ${members || "never"};`);
    } else if (nom.kind === "struct") {
      const fields = (nom.fields ?? []).map((f) => {
        const isOpt = f.type.kind === "nominal" && f.type.id === OPTION_ID;
        if (isOpt) {
          return `  readonly ${f.name}?: ${tsTypeFor(f.type.args[0], nominalsById)} | undefined;`;
        }
        return `  readonly ${f.name}: ${tsTypeFor(f.type, nominalsById)};`;
      });
      typeDecls.push(`export interface ${nom.name} {\n${fields.join("\n")}\n}`);
    } else if (nom.kind === "union") {
      if (isPayloadBearingUnion(nom)) {
        const variants = (nom.variants ?? []).map((v) => {
          const fields = [`readonly _tag: ${JSON.stringify(v.name)}`];
          for (const f of v.fields ?? []) {
            const isOpt = f.type.kind === "nominal" && f.type.id === OPTION_ID;
            if (isOpt) {
              fields.push(`readonly ${f.name}?: ${tsTypeFor(f.type.args[0], nominalsById)} | undefined`);
            } else {
              fields.push(`readonly ${f.name}: ${tsTypeFor(f.type, nominalsById)}`);
            }
          }
          return `  | { ${fields.join("; ")} }`;
        });
        typeDecls.push(`export type ${nom.name} =\n${variants.join("\n")};`);
      } else {
        const variants = (nom.variants ?? []).map((v) => JSON.stringify(v.name)).join(" | ");
        typeDecls.push(`export type ${nom.name} = ${variants || "never"};`);
      }
    }
  }

  // Positional little-endian binary codec helpers per type expression.
  function codecIdForNominal(nom) {
    return sanitizeIdent(nom.name);
  }

  const PRIM_TS_WRITE = {
    bool: "writeBool",
    i8: "writeI8",
    u8: "writeU8",
    i16: "writeI16",
    u16: "writeU16",
    i32: "writeI32",
    u32: "writeU32",
    isize: "writeI32",
    usize: "writeU32",
    i64: "writeI64",
    u64: "writeU64",
    f32: "writeF32",
    f64: "writeF64",
  };

  const PRIM_TS_READ = {
    bool: "readBool",
    i8: "readI8",
    u8: "readU8",
    i16: "readI16",
    u16: "readU16",
    i32: "readI32",
    u32: "readU32",
    isize: "readI32",
    usize: "readU32",
    i64: "readI64",
    u64: "readU64",
    f32: "readF32",
    f64: "readF64",
  };

  function encodeExpr(ty, valExpr, encVar = "enc") {
    if (ty.kind === "primitive") {
      const m = PRIM_TS_WRITE[ty.name];
      if (!m) fail(`no binary encoder for primitive '${ty.name}'`);
      return `${encVar}.${m}(${valExpr})`;
    }
    if (ty.kind === "string") return `${encVar}.writeStr(${valExpr})`;
    if (ty.kind === "array") {
      const n = parseArrayExtent(ty.extent, "ts array encode");
      return `((arr) => { if (arr.length !== ${n}) throw new SilkDefectError("expected fixed array of length ${n}, got " + String(arr.length)); for (let i = 0; i < ${n}; i++) { ${encodeExpr(ty.element, "arr[i]!", encVar)}; } })(${valExpr})`;
    }
    if (ty.kind === "nominal") {
      if (ty.id === STRING_ID) return `${encVar}.writeStr(${valExpr})`;
      if (ty.id === BYTES_ID) return `${encVar}.writeBin(${valExpr})`;
      if (ty.id === OPTION_ID) {
        return `((opt) => { if (opt === undefined) { ${encVar}.writeU8(0); } else { ${encVar}.writeU8(1); ${encodeExpr(ty.args[0], "opt", encVar)}; } })(${valExpr})`;
      }
      if (ty.id === LIST_ID) {
        return `((arr) => { ${encVar}.writeU32(arr.length); for (let i = 0; i < arr.length; i++) { ${encodeExpr(ty.args[0], "arr[i]!", encVar)}; } })(${valExpr})`;
      }
      if (ty.id === BOX_ID) {
        return encodeExpr(ty.args[0], valExpr, encVar);
      }
      if (ty.id === DICT_ID) {
        return `((rec) => { const ks = Object.keys(rec); ${encVar}.writeU32(ks.length); for (let i = 0; i < ks.length; i++) { const k = ks[i]!; ${encVar}.writeStr(k); ${encodeExpr(ty.args[0], "rec[k]!", encVar)}; } })(${valExpr})`;
      }
      const nom = nominalsById.get(ty.id);
      if (nom) return `encode_${codecIdForNominal(nom)}(${encVar}, ${valExpr})`;
    }
    fail(`no binary encoder for type ${JSON.stringify(ty)}`);
  }

  function decodeExpr(ty, decVar = "dec") {
    if (ty.kind === "primitive") {
      const m = PRIM_TS_READ[ty.name];
      if (!m) fail(`no binary decoder for primitive '${ty.name}'`);
      return `${decVar}.${m}()`;
    }
    if (ty.kind === "string") return `${decVar}.readStr()`;
    if (ty.kind === "array") {
      const n = parseArrayExtent(ty.extent, "ts array decode");
      const elemTs = tsTypeFor(ty.element, nominalsById);
      return `(() => { const out = new Array<${elemTs}>(${n}); for (let i = 0; i < ${n}; i++) out[i] = ${decodeExpr(ty.element, decVar)}; return out; })()`;
    }
    if (ty.kind === "nominal") {
      if (ty.id === STRING_ID) return `${decVar}.readStr()`;
      if (ty.id === BYTES_ID) return `${decVar}.readBin()`;
      if (ty.id === OPTION_ID) {
        return `(${decVar}.readOptionTag() ? ${decodeExpr(ty.args[0], decVar)} : undefined)`;
      }
      if (ty.id === LIST_ID) {
        const elemTs = tsTypeFor(ty.args[0], nominalsById);
        return `(() => { const n = ${decVar}.readU32(); const out = new Array<${elemTs}>(n); for (let i = 0; i < n; i++) out[i] = ${decodeExpr(ty.args[0], decVar)}; return out; })()`;
      }
      if (ty.id === BOX_ID) {
        return decodeExpr(ty.args[0], decVar);
      }
      if (ty.id === DICT_ID) {
        return `(() => { const n = ${decVar}.readU32(); const out: { [key: string]: ${tsTypeFor(ty.args[0], nominalsById)} } = {}; for (let i = 0; i < n; i++) { const k = ${decVar}.readStr(); out[k] = ${decodeExpr(ty.args[0], decVar)}; } return out; })()`;
      }
      const nom = nominalsById.get(ty.id);
      if (nom) return `decode_${codecIdForNominal(nom)}(${decVar})`;
    }
    fail(`no binary decoder for type ${JSON.stringify(ty)}`);
  }

  function emitStructObjectDecode(indent, fields, prefixProps = []) {
    const out = [];
    const hasOpt = fields.some((f) => f.type.kind === "nominal" && f.type.id === OPTION_ID);
    if (!hasOpt) {
      const entries = [...prefixProps, ...fields.map((f) => `${f.name}: ${decodeExpr(f.type)}`)];
      out.push(`${indent}return { ${entries.join(", ")} };`);
      return out;
    }
    const localNames = fields.map((f, idx) => `f_${idx}`);
    for (let i = 0; i < fields.length; i++) {
      out.push(`${indent}const ${localNames[i]} = ${decodeExpr(fields[i].type)};`);
    }
    const parts = [...prefixProps];
    for (let i = 0; i < fields.length; i++) {
      const f = fields[i];
      const ln = localNames[i];
      if (f.type.kind === "nominal" && f.type.id === OPTION_ID) {
        parts.push(`...(${ln} !== undefined ? { ${f.name}: ${ln} } : {})`);
      } else {
        parts.push(`${f.name}: ${ln}`);
      }
    }
    out.push(`${indent}return { ${parts.join(", ")} };`);
    return out;
  }

  for (const nom of valueNominals) {
    const cid = codecIdForNominal(nom);
    if (nom.kind === "enum") {
      const cases = nom.cases ?? [];
      const writeTag = (idx) => (cases.length <= 255 ? `enc.writeU8(${idx})` : `enc.writeU32(${idx})`);
      const readTag = cases.length <= 255 ? `dec.readU8()` : `dec.readU32()`;
      codecDecls.push(
        `const ENUM_${cid} = [${cases.map((c) => JSON.stringify(c.name)).join(", ")}] as const;`,
        [
          `export function encode_${cid}(enc: BinaryWriter, v: ${nom.name}): void {`,
          `  switch (v) {`,
          ...cases.map((c, idx) => `    case ${JSON.stringify(c.name)}: ${writeTag(idx)}; break;`),
          `    default: throw new SilkDefectError("unknown ${nom.name} variant: " + String(v));`,
          `  }`,
          `}`,
        ].join("\n"),
        [
          `export function decode_${cid}(dec: BinaryReader): ${nom.name} {`,
          `  const v = ENUM_${cid}[${readTag}];`,
          `  if (v === undefined) throw new SilkDefectError("invalid ${nom.name} discriminant");`,
          `  return v;`,
          `}`,
        ].join("\n"),
      );
    } else if (nom.kind === "struct") {
      const fields = nom.fields ?? [];
      const encLines =
        fields.length === 0
          ? [`export function encode_${cid}(_enc: BinaryWriter, _v: ${nom.name}): void {}`]
          : [
              `export function encode_${cid}(enc: BinaryWriter, v: ${nom.name}): void {`,
              ...fields.map((f) => {
                if (f.type.kind === "nominal" && f.type.id === OPTION_ID) {
                  return `  if (v.${f.name} === undefined) { enc.writeU8(0); } else { enc.writeU8(1); ${encodeExpr(f.type.args[0], `v.${f.name}`)}; }`;
                }
                return `  ${encodeExpr(f.type, `v.${f.name}`)};`;
              }),
              `}`,
            ];
      const decLines =
        fields.length === 0
          ? [`export function decode_${cid}(_dec: BinaryReader): ${nom.name} { return {}; }`]
          : [
              `export function decode_${cid}(dec: BinaryReader): ${nom.name} {`,
              ...emitStructObjectDecode("  ", fields),
              `}`,
            ];
      codecDecls.push(encLines.join("\n"), decLines.join("\n"));
    } else if (nom.kind === "union") {
      const variants = nom.variants ?? [];
      const writeTag = (idx) => (variants.length <= 255 ? `enc.writeU8(${idx})` : `enc.writeU32(${idx})`);
      const readTag = variants.length <= 255 ? `dec.readU8()` : `dec.readU32()`;
      if (!isPayloadBearingUnion(nom)) {
        codecDecls.push(
          `const UNION_${cid} = [${variants.map((v) => JSON.stringify(v.name)).join(", ")}] as const;`,
          [
            `export function encode_${cid}(enc: BinaryWriter, v: ${nom.name}): void {`,
            `  switch (v) {`,
            ...variants.map((v, idx) => `    case ${JSON.stringify(v.name)}: ${writeTag(idx)}; break;`),
            `    default: throw new SilkDefectError("unknown ${nom.name} variant: " + String(v));`,
            `  }`,
            `}`,
          ].join("\n"),
          [
            `export function decode_${cid}(dec: BinaryReader): ${nom.name} {`,
            `  const v = UNION_${cid}[${readTag}];`,
            `  if (v === undefined) throw new SilkDefectError("invalid ${nom.name} discriminant");`,
            `  return v;`,
            `}`,
          ].join("\n"),
        );
      } else {
        const encCases = variants.map((v, idx) => {
          const fields = v.fields ?? [];
          const fieldWrites = fields.map((f) => {
            if (f.type.kind === "nominal" && f.type.id === OPTION_ID) {
              return `      if (v.${f.name} === undefined) { enc.writeU8(0); } else { enc.writeU8(1); ${encodeExpr(f.type.args[0], `v.${f.name}`)}; }`;
            }
            return `      ${encodeExpr(f.type, `v.${f.name}`)};`;
          });
          return [
            `    case ${JSON.stringify(v.name)}: {`,
            `      ${writeTag(idx)};`,
            ...fieldWrites,
            `      break;`,
            `    }`,
          ].join("\n");
        });
        const decCases = variants.map((v, idx) => {
          const fields = v.fields ?? [];
          return [
            `    case ${idx}: {`,
            ...emitStructObjectDecode("      ", fields, [`_tag: ${JSON.stringify(v.name)}`]),
            `    }`,
          ].join("\n");
        });
        codecDecls.push(
          [
            `export function encode_${cid}(enc: BinaryWriter, v: ${nom.name}): void {`,
            `  switch (v._tag) {`,
            ...encCases,
            `  }`,
            `}`,
          ].join("\n"),
          [
            `export function decode_${cid}(dec: BinaryReader): ${nom.name} {`,
            `  const tag = ${readTag};`,
            `  switch (tag) {`,
            ...decCases,
            `    default: throw new SilkDefectError("invalid ${nom.name} union discriminant: " + String(tag));`,
            `  }`,
            `}`,
          ].join("\n"),
        );
      }
    }
  }

  // Generate low-level call wrappers on `WasmRuntime` for every function & resource method.
  const runtimeCallMethods = [];
  function decodeOkExprFor(ret, ptrVar, lenVar, payloadVar, inlineScalar = true) {
    if (ret.lane === "unit") return "undefined";
    if (ret.lane === "resource_handle") return `{ slot: ${ptrVar}, gen: ${lenVar} }`;
    if (ret.lane === "string_owned" || ret.lane === "string_ref") return `UTF8_DECODER.decode(${payloadVar})`;
    if (ret.lane === "bytes_owned") return payloadVar;
    if (inlineScalar && ret.lane === "scalar") {
      switch (ret.primitive) {
        case "bool":
          return `(${ptrVar} !== 0)`;
        case "i8":
        case "i16":
        case "i32":
        case "isize":
          return `(${ptrVar} | 0)`;
        case "u8":
        case "u16":
        case "u32":
        case "usize":
          return `(${ptrVar} >>> 0)`;
        case "f32":
          return `u32ToF32(${ptrVar})`;
        case "u64":
          return `((BigInt(${lenVar} >>> 0) << 32n) | BigInt(${ptrVar} >>> 0))`;
        case "i64":
          return `BigInt.asIntN(64, (BigInt(${lenVar} >>> 0) << 32n) | BigInt(${ptrVar} >>> 0))`;
        case "f64":
          return `u32PairToF64(${ptrVar}, ${lenVar})`;
        default:
          break;
      }
    }
    return `(() => { const dec = new BinaryReader(${payloadVar}); const v = ${decodeExpr(ret.type, "dec")}; dec.finish(); return v; })()`;
  }

  function emitRuntimeMethod(c) {
    const baseId = c.ownerName ? `${sanitizeIdent(c.ownerName)}_${sanitizeIdent(c.name)}` : sanitizeIdent(c.name);
    const tsParams = c.params.map((p, i) => {
      if (p.lane === "resource_handle") return `p${i}: HandleCell`;
      return `p${i}: ${tsTypeFor(p.type, nominalsById)}`;
    });

    const isDeferred = c.asyncKind === "deferred" || c.asyncKind === "deferred_effect";
    const isStream = c.asyncKind === "stream";
    const methodName = isDeferred ? `start_${baseId}` : isStream ? `open_${baseId}` : `call_${baseId}`;

    const okValTs = c.ret.lane === "resource_handle" ? "RawHandle" : tsTypeFor(c.ret.type, nominalsById);
    const outcomeTs = `{ readonly ok: true; readonly value: ${okValTs} } | { readonly ok: false; readonly tag: number; readonly payload: Uint8Array }`;
    const retShape = isDeferred
      ? `DeferredStartResult<${okValTs}>`
      : isStream
        ? `{ readonly ok: true; readonly value: RawHandle } | { readonly ok: false; readonly tag: number; readonly payload: Uint8Array }`
        : c.usesResultHeader
          ? outcomeTs
          : tsTypeFor(c.ret.type, nominalsById);

    const lines = [];
    lines.push(`  ${methodName}(${tsParams.join(", ")}): ${retShape} {`);

    // 1. Validate handles BEFORE entering WASM (so foreign/disposed errors NEVER poison the instance!).
    for (let i = 0; i < c.params.length; i++) {
      const p = c.params[i];
      if (p.lane === "resource_handle") {
        lines.push(`    this.assertHandle(p${i}, ${JSON.stringify(p.resourceName)});`);
      }
    }

    // Check instance liveness before mutating owned handle cells!
    lines.push(`    this.assertAlive();`);

    // 2. Capture handle (slot, gen) and zero `#gen` for consuming moves.
    for (let i = 0; i < c.params.length; i++) {
      const p = c.params[i];
      if (p.lane === "resource_handle") {
        lines.push(`    const h${i}Slot = p${i}.slot;`);
        lines.push(`    const h${i}Gen = p${i}.gen;`);
        if (p.mode === "owned") {
          lines.push(`    p${i}.gen = 0;`);
        }
      }
    }

    // 3. Encode input buffers outside WASM before allocating linear memory.
    const wireParamCount = c.params.filter((p) => p.lane === "wire").length;
    const bufParams = [];
    for (let i = 0; i < c.params.length; i++) {
      const p = c.params[i];
      if (p.lane === "string_ref" || p.lane === "string_owned") {
        lines.push(`    const buf${i} = UTF8_ENCODER.encode(p${i});`);
        bufParams.push(i);
      } else if (p.lane === "bytes_ref" || p.lane === "bytes_owned") {
        lines.push(`    const buf${i} = p${i};`);
        bufParams.push(i);
      } else if (p.lane === "wire") {
        if (wireParamCount === 1) {
          lines.push(`    const enc${i} = this.#depth === 0 ? (this.#wireWriter.reset(), this.#wireWriter) : new BinaryWriter();`);
        } else {
          lines.push(`    const enc${i} = new BinaryWriter();`);
        }
        lines.push(`    ${encodeExpr(p.type, `p${i}`, `enc${i}`)}; const buf${i} = enc${i}.finish();`);
        bufParams.push(i);
      }
    }

    // 4. Enter call depth, allocate input buffers (zero-copy for memory-resident &[u8], slab at depth 0, alloc/free at depth > 0), invoke WASM.
    lines.push(`    const isTopLevel = this.#depth === 0;`);
    lines.push(`    const tempAllocs: [number, number, number][] = [];`);
    lines.push(`    this.#depth++;`);
    lines.push(`    try {`);
    if (c.usesResultHeader) {
      lines.push(`      let outPtr = 0;`);
      lines.push(`      if (isTopLevel) {`);
      lines.push(`        outPtr = this.#outSlotPtr;`);
      lines.push(`      } else {`);
      lines.push(`        outPtr = this.#alloc(16, 4);`);
      lines.push(`        tempAllocs.push([outPtr, 16, 4]);`);
      lines.push(`      }`);
    }
    if (bufParams.length === 1 && c.params[bufParams[0]].lane === "bytes_ref") {
      const idx = bufParams[0];
      lines.push(`      let ptr${idx} = 0;`);
      lines.push(`      if (buf${idx}.byteLength > 0) {`);
      lines.push(`        if (buf${idx}.buffer === this.#memory.buffer) {`);
      lines.push(`          ptr${idx} = buf${idx}.byteOffset;`);
      lines.push(`        } else {`);
      lines.push(`          if (isTopLevel) {`);
      lines.push(`            ptr${idx} = this.#reserveSlab(buf${idx}.byteLength);`);
      lines.push(`          } else {`);
      lines.push(`            ptr${idx} = this.#alloc(buf${idx}.byteLength, 4);`);
      lines.push(`            tempAllocs.push([ptr${idx}, buf${idx}.byteLength, 4]);`);
      lines.push(`          }`);
      lines.push(`          this.#memU8().set(buf${idx}, ptr${idx});`);
      lines.push(`        }`);
      lines.push(`      }`);
    } else if (bufParams.length > 0) {
      const hasBytesRef = bufParams.some((i) => c.params[i].lane === "bytes_ref");
      if (hasBytesRef) {
        lines.push(`      const curMemBuf = this.#memory.buffer;`);
        lines.push(`      let anyDirect = false;`);
        lines.push(`      let totalIn = 0;`);
        for (const i of bufParams) {
          if (c.params[i].lane === "bytes_ref") {
            lines.push(`      let direct${i} = false;`);
            lines.push(`      let ptr${i} = 0;`);
            lines.push(`      if (buf${i}.byteLength > 0 && buf${i}.buffer === curMemBuf) {`);
            lines.push(`        direct${i} = true;`);
            lines.push(`        anyDirect = true;`);
            lines.push(`        ptr${i} = buf${i}.byteOffset;`);
            lines.push(`      } else {`);
            lines.push(`        totalIn += buf${i}.byteLength;`);
            lines.push(`      }`);
          } else {
            lines.push(`      let ptr${i} = 0;`);
            lines.push(`      totalIn += buf${i}.byteLength;`);
          }
        }
        lines.push(`      let basePtr = 0;`);
        lines.push(`      if (totalIn > 0) {`);
        lines.push(`        if (isTopLevel && !anyDirect) {`);
        lines.push(`          basePtr = this.#reserveSlab(totalIn);`);
        lines.push(`        } else {`);
        lines.push(`          basePtr = this.#alloc(totalIn, 4);`);
        lines.push(`          tempAllocs.push([basePtr, totalIn, 4]);`);
        lines.push(`        }`);
        lines.push(`      }`);
        lines.push(`      let cursor = basePtr;`);
        for (const i of bufParams) {
          if (c.params[i].lane === "bytes_ref") {
            lines.push(`      if (!direct${i} && buf${i}.byteLength > 0) { ptr${i} = cursor; this.#memU8().set(buf${i}, ptr${i}); cursor += buf${i}.byteLength; }`);
          } else {
            lines.push(`      if (buf${i}.byteLength > 0) { ptr${i} = cursor; this.#memU8().set(buf${i}, ptr${i}); cursor += buf${i}.byteLength; }`);
          }
        }
      } else {
        lines.push(`      let totalIn = 0;`);
        for (const i of bufParams) {
          lines.push(`      totalIn += buf${i}.byteLength;`);
        }
        lines.push(`      let basePtr = 0;`);
        lines.push(`      if (isTopLevel) {`);
        lines.push(`        basePtr = this.#reserveSlab(totalIn);`);
        lines.push(`      } else if (totalIn > 0) {`);
        lines.push(`        basePtr = this.#alloc(totalIn, 4);`);
        lines.push(`        tempAllocs.push([basePtr, totalIn, 4]);`);
        lines.push(`      }`);
        lines.push(`      let cursor = basePtr;`);
        for (const i of bufParams) {
          lines.push(`      const ptr${i} = cursor;`);
          lines.push(`      if (buf${i}.byteLength > 0) { this.#memU8().set(buf${i}, ptr${i}); cursor += buf${i}.byteLength; }`);
        }
      }
    }

    const wasmArgs = [];
    for (let i = 0; i < c.params.length; i++) {
      const p = c.params[i];
      if (p.lane === "scalar") {
        wasmArgs.push(p.primitive === "bool" ? `(p${i} ? 1 : 0)` : `p${i}`);
      } else if (p.lane === "resource_handle") {
        wasmArgs.push(`h${i}Slot`, `h${i}Gen`);
      } else {
        wasmArgs.push(`ptr${i}`, `buf${i}.byteLength`);
      }
    }
    if (c.usesResultHeader) wasmArgs.push(`outPtr`);

    if (!c.usesResultHeader) {
      lines.push(`      const raw = (this.#exports[${JSON.stringify(c.wasmName)}] as Function)(${wasmArgs.join(", ")});`);
      if (c.ret.lane === "unit") {
        lines.push(`      return undefined;`);
      } else if (c.ret.primitive === "bool") {
        lines.push(`      return raw !== 0;`);
      } else if (c.ret.primitive === "u8" || c.ret.primitive === "u16" || c.ret.primitive === "u32" || c.ret.primitive === "usize") {
        lines.push(`      return (raw >>> 0);`);
      } else if (c.ret.primitive === "u64") {
        lines.push(`      return BigInt.asUintN(64, raw);`);
      } else {
        lines.push(`      return raw;`);
      }
    } else if (isDeferred) {
      lines.push(`      (this.#exports[${JSON.stringify(c.wasmName)}] as Function)(${wasmArgs.join(", ")});`);
      lines.push(`      const view = this.#memView();`);
      lines.push(`      const tag = view.getUint32(outPtr, true);`);
      lines.push(`      const resPtr = view.getUint32(outPtr + 4, true);`);
      lines.push(`      const resLen = view.getUint32(outPtr + 8, true);`);
      lines.push(`      const resCap = view.getUint32(outPtr + 12, true);`);
      lines.push(`      if (tag === ${TAG_PENDING}) {`);
      lines.push(`        const promise = this.#registerDeferred<${okValTs}>(resPtr, resLen, (p, l, b) => ${decodeOkExprFor(c.ret, "p", "l", "b")});`);
      lines.push(`        return { immediate: false, slot: resPtr, gen: resLen, promise };`);
      lines.push(`      }`);
      lines.push(`      let payload: Uint8Array = EMPTY_U8;`);
      lines.push(`      if (resCap > 0) {`);
      lines.push(`        try {`);
      lines.push(`          payload = this.#memU8().slice(resPtr, resPtr + resLen);`);
      lines.push(`        } finally {`);
      lines.push(`          if (!this.#poisoned) this.#resultFree(resPtr, resCap);`);
      lines.push(`        }`);
      lines.push(`      }`);
      lines.push(`      if (tag === ${TAG_GUEST_DEFECT}) {`);
      lines.push(`        const msg = payload.byteLength > 0 ? UTF8_DECODER.decode(payload) : "guest defect or out of memory";`);
      lines.push(`        throw new SilkDefectError(msg);`);
      lines.push(`      }`);
      lines.push(`      if (tag !== ${TAG_OK}) {`);
      lines.push(`        return { immediate: true, result: { ok: false, tag, payload } };`);
      lines.push(`      }`);
      lines.push(`      return { immediate: true, result: { ok: true, value: ${decodeOkExprFor(c.ret, "resPtr", "resLen", "payload")} } };`);
    } else if (isStream) {
      lines.push(`      (this.#exports[${JSON.stringify(c.wasmName)}] as Function)(${wasmArgs.join(", ")});`);
      lines.push(`      const view = this.#memView();`);
      lines.push(`      const tag = view.getUint32(outPtr, true);`);
      lines.push(`      const resPtr = view.getUint32(outPtr + 4, true);`);
      lines.push(`      const resLen = view.getUint32(outPtr + 8, true);`);
      lines.push(`      const resCap = view.getUint32(outPtr + 12, true);`);
      lines.push(`      let payload: Uint8Array = EMPTY_U8;`);
      lines.push(`      if (resCap > 0) {`);
      lines.push(`        try {`);
      lines.push(`          payload = this.#memU8().slice(resPtr, resPtr + resLen);`);
      lines.push(`        } finally {`);
      lines.push(`          if (!this.#poisoned) this.#resultFree(resPtr, resCap);`);
      lines.push(`        }`);
      lines.push(`      }`);
      lines.push(`      if (tag === ${TAG_GUEST_DEFECT}) {`);
      lines.push(`        const msg = payload.byteLength > 0 ? UTF8_DECODER.decode(payload) : "guest defect or out of memory";`);
      lines.push(`        throw new SilkDefectError(msg);`);
      lines.push(`      }`);
      lines.push(`      if (tag !== ${TAG_OK}) {`);
      lines.push(`        return { ok: false, tag, payload };`);
      lines.push(`      }`);
      lines.push(`      this.#registerStream(resPtr, resLen);`);
      lines.push(`      return { ok: true, value: { slot: resPtr, gen: resLen } };`);
    } else {
      lines.push(`      (this.#exports[${JSON.stringify(c.wasmName)}] as Function)(${wasmArgs.join(", ")});`);
      lines.push(`      const view = this.#memView();`);
      lines.push(`      const tag = view.getUint32(outPtr, true);`);
      lines.push(`      const resPtr = view.getUint32(outPtr + 4, true);`);
      lines.push(`      const resLen = view.getUint32(outPtr + 8, true);`);
      lines.push(`      const resCap = view.getUint32(outPtr + 12, true);`);
      lines.push(`      let payload: Uint8Array = EMPTY_U8;`);
      lines.push(`      if (resCap > 0) {`);
      lines.push(`        try {`);
      lines.push(`          payload = this.#memU8().slice(resPtr, resPtr + resLen);`);
      lines.push(`        } finally {`);
      lines.push(`          if (!this.#poisoned) this.#resultFree(resPtr, resCap);`);
      lines.push(`        }`);
      lines.push(`      }`);
      lines.push(`      if (tag === ${TAG_GUEST_DEFECT}) {`);
      lines.push(`        const msg = payload.byteLength > 0 ? UTF8_DECODER.decode(payload) : "guest defect or out of memory";`);
      lines.push(`        throw new SilkDefectError(msg);`);
      lines.push(`      }`);
      lines.push(`      if (tag !== ${TAG_OK}) {`);
      lines.push(`        return { ok: false, tag, payload };`);
      lines.push(`      }`);
      lines.push(`      return { ok: true, value: ${decodeOkExprFor(c.ret, "resPtr", "resLen", "payload")} };`);
    }

    lines.push(`    } catch (err) {`);
    lines.push(`      if (err instanceof SilkDefectError) throw err;`);
    lines.push(`      throw this.#markPoisoned(err);`);
    lines.push(`    } finally {`);
    lines.push(`      if (!this.#poisoned) {`);
    lines.push(`        for (let i = tempAllocs.length - 1; i >= 0; i--) {`);
    lines.push(`          const [p, s, a] = tempAllocs[i]!;`);
    lines.push(`          this.#free(p, s, a);`);
    lines.push(`        }`);
    lines.push(`      }`);
    lines.push(`      this.#depth--;`);
    lines.push(`      if (this.#depth === 0 && this.#closing && !this.#disposed) {`);
    lines.push(`        this.#finalizeDispose();`);
    lines.push(`      }`);
    lines.push(`    }`);
    lines.push(`  }`);
    runtimeCallMethods.push(lines.join("\n"));

    if (isStream) {
      const itemTs = tsTypeFor(c.ret.type, nominalsById);
      const itemDecExpr = decodeOkExprFor(c.ret, "0", "0", "raw", false);
      runtimeCallMethods.push(
        [
          `  async pull_${baseId}(slot: number, gen: number, maxItems = 16): Promise<StreamPullResult<${itemTs}>> {`,
          `    const chunk = await this.pullStreamRaw(slot, gen, maxItems);`,
          `    if (chunk.kind === "end") return { kind: "end" };`,
          `    if (chunk.kind === "error") return chunk;`,
          `    const items: ${itemTs}[] = [];`,
          `    for (let i = 0; i < chunk.items.length; i++) {`,
          `      const raw = chunk.items[i]!;`,
          `      items.push(${itemDecExpr});`,
          `    }`,
          `    return { kind: "items", items };`,
          `  }`,
        ].join("\n"),
      );
    }
  }

  for (const fn of functions) emitRuntimeMethod(fn);
  for (const res of resources) {
    for (const m of res.methods) emitRuntimeMethod(m);
  }

  const asyncTypesBlock = hasAsync
    ? `
export type DeferredResult<T> =
  | { readonly ok: true; readonly value: T }
  | { readonly ok: false; readonly tag: number; readonly payload: Uint8Array };

export type DeferredStartResult<T> =
  | { readonly immediate: true; readonly result: DeferredResult<T> }
  | { readonly immediate: false; readonly slot: number; readonly gen: number; readonly promise: Promise<DeferredResult<T>> };

export type StreamPullResult<T> =
  | { readonly kind: "items"; readonly items: readonly T[] }
  | { readonly kind: "end" }
  | { readonly kind: "error"; readonly tag: number; readonly payload: Uint8Array };

interface DeferredEntry {
  readonly gen: number;
  readonly onOk: (ptr: number, len: number, payload: Uint8Array) => void;
  readonly onErr: (tag: number, payload: Uint8Array) => void;
  readonly onReject: (err: unknown) => void;
}

type StreamTerminal =
  | { readonly kind: "end" }
  | { readonly kind: "error"; readonly tag: number; readonly payload: Uint8Array }
  | { readonly kind: "defect"; readonly message: string }
  | { readonly kind: "fatal"; readonly error: Error };

interface StreamEntry {
  readonly gen: number;
  readonly items: Uint8Array[];
  terminal: StreamTerminal | null;
  waiter: { resolve: () => void; reject: (err: unknown) => void } | null;
}
`
    : "";

  const asyncFieldsBlock = hasAsync
    ? `  #microtaskScheduled = false;
  #timerId: ReturnType<typeof setTimeout> | null = null;
  #timerDueMs = Infinity;
  #deferreds = new Map<number, DeferredEntry>();
  #streams = new Map<number, StreamEntry>();`
    : "";

  const asyncBridgeImportsBlock = hasAsync
    ? `    imports.silk_bridge = {
      schedule_pump: (delayMs: number): void => {
        rt.#schedulePump(delayMs);
      },
      deferred_settle: (slot: number, gen: number, tag: number, ptr: number, len: number, cap: number): void => {
        rt.#onDeferredSettle(slot >>> 0, gen >>> 0, tag >>> 0, ptr >>> 0, len >>> 0, cap >>> 0);
      },
      stream_deliver: (slot: number, gen: number, status: number, tag: number, ptr: number, len: number, cap: number): void => {
        rt.#onStreamDeliver(slot >>> 0, gen >>> 0, status >>> 0, tag >>> 0, ptr >>> 0, len >>> 0, cap >>> 0);
      },
    };`
    : "";

  const asyncFailPendingCall = hasAsync ? `    this.#failAllAsync(trapErr);` : "";
  const asyncDisposePendingCall = hasAsync
    ? `    this.#failAllAsync(new SilkDisposedInstanceError("WASM instance has been disposed"));`
    : "";

  const asyncRuntimeMethodsBlock = hasAsync
    ? `
  #clearPumpTimer(): void {
    if (this.#timerId !== null) {
      clearTimeout(this.#timerId);
      this.#timerId = null;
      this.#timerDueMs = Infinity;
    }
  }

  #failAllAsync(err: Error): void {
    this.#clearPumpTimer();
    const defs = [...this.#deferreds.values()];
    this.#deferreds.clear();
    for (const d of defs) {
      d.onReject(err);
    }
    const strms = [...this.#streams.values()];
    this.#streams.clear();
    for (const s of strms) {
      s.terminal = { kind: "fatal", error: err };
      if (s.waiter) {
        const w = s.waiter;
        s.waiter = null;
        w.reject(err);
      }
    }
  }

  #schedulePump(delayMs: number): void {
    if (this.#poisoned || this.#closing || this.#disposed) return;
    if (delayMs <= 0) {
      if (this.#microtaskScheduled) return;
      this.#microtaskScheduled = true;
      queueMicrotask(() => {
        this.#microtaskScheduled = false;
        this.#runPump();
      });
      return;
    }
    const due = performance.now() + delayMs;
    if (this.#timerId !== null && this.#timerDueMs <= due) return;
    this.#clearPumpTimer();
    this.#timerDueMs = due;
    const waitMs = Math.max(1, Math.ceil(delayMs));
    this.#timerId = setTimeout(() => {
      this.#timerId = null;
      this.#timerDueMs = Infinity;
      this.#runPump();
    }, waitMs);
  }

  #runPump(): void {
    if (this.#poisoned || this.#closing || this.#disposed) return;
    if (this.#depth > 0) {
      this.#schedulePump(0);
      return;
    }
    this.#depth++;
    try {
      (this.#exports.silk_wb_pump as (budget: number) => number)(64);
    } catch (err) {
      this.#markPoisoned(err);
    } finally {
      this.#depth--;
      if (this.#depth === 0 && this.#closing && !this.#disposed) {
        this.#finalizeDispose();
      }
    }
  }

  #registerDeferred<T>(
    slot: number,
    gen: number,
    decodeOk: (ptr: number, len: number, payload: Uint8Array) => T,
  ): Promise<DeferredResult<T>> {
    return new Promise<DeferredResult<T>>((resolve, reject) => {
      this.#deferreds.set(slot, {
        gen,
        onOk: (ptr, len, payload) => {
          try {
            resolve({ ok: true, value: decodeOk(ptr, len, payload) });
          } catch (err) {
            reject(err);
          }
        },
        onErr: (tag, payload) => {
          resolve({ ok: false, tag, payload });
        },
        onReject: (err) => {
          reject(err);
        },
      });
    });
  }

  #onDeferredSettle(slot: number, gen: number, tag: number, ptr: number, len: number, cap: number): void {
    let payload: Uint8Array = EMPTY_U8;
    if (cap > 0) {
      try {
        payload = this.#memU8().slice(ptr, ptr + len);
      } finally {
        if (!this.#poisoned) this.#resultFree(ptr, cap);
      }
    }
    const entry = this.#deferreds.get(slot);
    if (!entry || entry.gen !== gen) return;
    this.#deferreds.delete(slot);
    if (tag === ${TAG_GUEST_DEFECT}) {
      const msg = payload.byteLength > 0 ? UTF8_DECODER.decode(payload) : "guest defect or out of memory";
      entry.onReject(new SilkDefectError(msg));
    } else if (tag === ${TAG_OK}) {
      entry.onOk(ptr, len, payload);
    } else {
      entry.onErr(tag, payload);
    }
  }

  cancelDeferred(slot: number, gen: number): void {
    const entry = this.#deferreds.get(slot);
    if (!entry || entry.gen !== gen) return;
    this.#deferreds.delete(slot);
    if (this.#poisoned || this.#closing || this.#disposed) return;
    this.#depth++;
    try {
      (this.#exports.silk_wb_deferred_cancel as (s: number, g: number) => void)(slot, gen);
    } catch (err) {
      throw this.#markPoisoned(err);
    } finally {
      this.#depth--;
      if (this.#depth === 0 && this.#closing && !this.#disposed) {
        this.#finalizeDispose();
      }
    }
  }

  #registerStream(slot: number, gen: number): void {
    this.#streams.set(slot, { gen, items: [], terminal: null, waiter: null });
  }

  #onStreamDeliver(slot: number, gen: number, status: number, tag: number, ptr: number, len: number, cap: number): void {
    let payload: Uint8Array = EMPTY_U8;
    if (cap > 0) {
      try {
        payload = this.#memU8().slice(ptr, ptr + len);
      } finally {
        if (!this.#poisoned) this.#resultFree(ptr, cap);
      }
    }
    const entry = this.#streams.get(slot);
    if (!entry || entry.gen !== gen) return;
    if (status === ${STREAM_STATUS_ITEM}) {
      if (tag === ${TAG_GUEST_DEFECT}) {
        const msg = payload.byteLength > 0 ? UTF8_DECODER.decode(payload) : "guest defect or out of memory";
        entry.terminal = { kind: "defect", message: msg };
        if (entry.waiter) {
          const w = entry.waiter;
          entry.waiter = null;
          w.resolve();
        }
      } else {
        entry.items.push(payload);
      }
      return;
    }
    if (status === ${STREAM_STATUS_BATCH_END}) {
      if (entry.waiter) {
        const w = entry.waiter;
        entry.waiter = null;
        w.resolve();
      }
      return;
    }
    if (status === ${STREAM_STATUS_END}) {
      entry.terminal = { kind: "end" };
      if (entry.waiter) {
        const w = entry.waiter;
        entry.waiter = null;
        w.resolve();
      }
      return;
    }
    if (status === ${STREAM_STATUS_ERROR}) {
      if (tag === ${TAG_GUEST_DEFECT}) {
        const msg = payload.byteLength > 0 ? UTF8_DECODER.decode(payload) : "guest defect or out of memory";
        entry.terminal = { kind: "defect", message: msg };
      } else {
        entry.terminal = { kind: "error", tag, payload };
      }
      if (entry.waiter) {
        const w = entry.waiter;
        entry.waiter = null;
        w.resolve();
      }
    }
  }

  async pullStreamRaw(slot: number, gen: number, maxItems = 16): Promise<StreamPullResult<Uint8Array>> {
    while (true) {
      const entry = this.#streams.get(slot);
      if (!entry || entry.gen !== gen) {
        return { kind: "end" };
      }
      if (entry.items.length > 0) {
        return { kind: "items", items: entry.items.splice(0) };
      }
      if (entry.terminal !== null) {
        this.#streams.delete(slot);
        const term = entry.terminal;
        if (term.kind === "end") return { kind: "end" };
        if (term.kind === "error") return { kind: "error", tag: term.tag, payload: term.payload };
        if (term.kind === "defect") throw new SilkDefectError(term.message);
        throw term.error;
      }
      this.assertAlive();
      this.#depth++;
      try {
        (this.#exports.silk_wb_stream_pull as (s: number, g: number, m: number) => void)(slot, gen, maxItems);
      } catch (err) {
        throw this.#markPoisoned(err);
      } finally {
        this.#depth--;
        if (this.#depth === 0 && this.#closing && !this.#disposed) {
          this.#finalizeDispose();
        }
      }
      if (entry.items.length > 0 || entry.terminal !== null) {
        continue;
      }
      await new Promise<void>((resolve, reject) => {
        entry.waiter = { resolve, reject };
      });
    }
  }

  dropStream(slot: number, gen: number): void {
    const entry = this.#streams.get(slot);
    if (entry && entry.gen === gen) {
      this.#streams.delete(slot);
      entry.waiter = null;
    }
    if (this.#poisoned || this.#closing || this.#disposed) return;
    this.#depth++;
    try {
      (this.#exports.silk_wb_stream_drop as (s: number, g: number) => void)(slot, gen);
    } catch (err) {
      throw this.#markPoisoned(err);
    } finally {
      this.#depth--;
      if (this.#depth === 0 && this.#closing && !this.#disposed) {
        this.#finalizeDispose();
      }
    }
  }
`
    : "";

  const traceTypesBlock = tracingLive
    ? `
export type TraceSpanKind = "internal" | "server" | "client" | "producer" | "consumer";

export interface TraceContextData {
  readonly traceId: string;
  readonly spanId: string;
  readonly sampled: boolean;
}

export interface HostTraceSpan {
  readonly traceId: string;
  readonly spanId: string;
  readonly sampled: boolean;
  readonly raw?: unknown;
  attribute(key: string, value: unknown): void;
  event(name: string, attributes?: { [key: string]: unknown }): void;
  link(traceId: string, spanId: string, sampled: boolean): void;
  end(failedMsg: string | null, cancelled: boolean): void;
}

export interface HostTraceBackend {
  startSpan(
    name: string,
    kind: TraceSpanKind,
    parent: (TraceContextData & { readonly existingSpan?: unknown }) | null,
    sampled: boolean,
  ): HostTraceSpan;
}

interface OpenSpanEntry {
  readonly span: HostTraceSpan;
  failedMsg: string | null;
  readonly traceHi: bigint;
  readonly traceLo: bigint;
  readonly spanId: bigint;
  readonly flags: bigint;
  readonly traceIdStr: string;
  readonly spanIdStr: string;
}

const HEX_32 = /^[0-9a-f]{32}$/;
const HEX_16 = /^[0-9a-f]{16}$/;
const TRACE_KINDS: readonly TraceSpanKind[] = ["internal", "server", "client", "producer", "consumer"];

function formatHex64(v: bigint): string {
  return BigInt.asUintN(64, v).toString(16).padStart(16, "0");
}

function formatHex128(hi: bigint, lo: bigint): string {
  return formatHex64(hi) + formatHex64(lo);
}
`
    : "";

  const traceFieldsBlock = tracingLive
    ? `  #defaultTracer: HostTraceBackend | null = null;
  #activeTracer: HostTraceBackend | null = null;
  #lastTracer: HostTraceBackend | null = null;
  #activeParent: (TraceContextData & { readonly existingSpan?: unknown }) | null = null;
  #hasActiveTraceEntry = false;
  #inTraceContext = false;
  #openSpans = new Map<bigint, OpenSpanEntry>();
  #nextSpanHandle = 1n;
  #pendingEventAttrs: { [key: string]: unknown } | null = null;
  #strToTraceU128 = new Map<string, readonly [bigint, bigint]>();
  #traceU128ToStr = new Map<string, string>();
  #strToSpanU64 = new Map<string, bigint>();
  #spanU64ToStr = new Map<bigint, string>();
  #synthSeq = 1n;`
    : "";

  const traceInitBlock = tracingLive
    ? `    rt.#defaultTracer = options?.tracer ?? null;
    imports.silk_trace = {
      span_start: (
        namePtr: number,
        nameLen: number,
        kindCode: number,
        hasParent: number,
        pHi: bigint,
        pLo: bigint,
        pSpan: bigint,
        pFlags: number,
        outPtr: number,
      ): void => {
        rt.#onTraceSpanStart(
          namePtr >>> 0,
          nameLen >>> 0,
          kindCode >>> 0,
          hasParent >>> 0,
          BigInt.asUintN(64, pHi),
          BigInt.asUintN(64, pLo),
          BigInt.asUintN(64, pSpan),
          pFlags >>> 0,
          outPtr >>> 0,
        );
      },
      span_end: (handle: bigint, cancelled: number): void => {
        rt.#onTraceSpanEnd(BigInt.asUintN(64, handle), cancelled !== 0);
      },
      span_fail: (handle: bigint, errPtr: number, errLen: number): void => {
        rt.#onTraceSpanFail(BigInt.asUintN(64, handle), errPtr >>> 0, errLen >>> 0);
      },
      span_attr: (
        handle: bigint,
        keyPtr: number,
        keyLen: number,
        valKind: number,
        i64Val: bigint,
        u64Val: bigint,
        f64Val: number,
        strPtr: number,
        strLen: number,
      ): void => {
        rt.#onTraceSpanAttr(
          BigInt.asUintN(64, handle),
          keyPtr >>> 0,
          keyLen >>> 0,
          valKind >>> 0,
          i64Val,
          BigInt.asUintN(64, u64Val),
          f64Val,
          strPtr >>> 0,
          strLen >>> 0,
        );
      },
      span_event_attr: (
        keyPtr: number,
        keyLen: number,
        valKind: number,
        i64Val: bigint,
        u64Val: bigint,
        f64Val: number,
        strPtr: number,
        strLen: number,
      ): void => {
        rt.#onTraceEventAttr(
          keyPtr >>> 0,
          keyLen >>> 0,
          valKind >>> 0,
          i64Val,
          BigInt.asUintN(64, u64Val),
          f64Val,
          strPtr >>> 0,
          strLen >>> 0,
        );
      },
      span_event: (handle: bigint, namePtr: number, nameLen: number): void => {
        rt.#onTraceSpanEvent(BigInt.asUintN(64, handle), namePtr >>> 0, nameLen >>> 0);
      },
      span_record_error: (
        handle: bigint,
        valKind: number,
        i64Val: bigint,
        u64Val: bigint,
        f64Val: number,
        strPtr: number,
        strLen: number,
      ): void => {
        rt.#onTraceSpanRecordError(
          BigInt.asUintN(64, handle),
          valKind >>> 0,
          i64Val,
          BigInt.asUintN(64, u64Val),
          f64Val,
          strPtr >>> 0,
          strLen >>> 0,
        );
      },
      span_link: (handle: bigint, traceHi: bigint, traceLo: bigint, spanId: bigint, flags: number): void => {
        rt.#onTraceSpanLink(
          BigInt.asUintN(64, handle),
          BigInt.asUintN(64, traceHi),
          BigInt.asUintN(64, traceLo),
          BigInt.asUintN(64, spanId),
          flags >>> 0,
        );
      },
    };`
    : "";

  const traceClosePoisonCall = tracingLive ? `    this.#closeOpenSpans("WASM instance trapped", false);` : "";
  const traceCloseDisposeCall = tracingLive ? `    this.#closeOpenSpans(null, true);` : "";

  const traceRuntimeMethodsBlock = tracingLive
    ? `
  #traceIdToU128(id: string): readonly [bigint, bigint] {
    if (HEX_32.test(id)) {
      const hi = BigInt("0x" + id.slice(0, 16));
      const lo = BigInt("0x" + id.slice(16));
      if (hi !== 0n || lo !== 0n) {
        this.#traceU128ToStr.set(formatHex128(hi, lo), id);
        return [hi, lo];
      }
    }
    const cached = this.#strToTraceU128.get(id);
    if (cached) return cached;
    const hi = 0x53494c4b54524300n;
    const lo = this.#synthSeq++;
    const pair: readonly [bigint, bigint] = [hi, lo];
    this.#strToTraceU128.set(id, pair);
    this.#traceU128ToStr.set(formatHex128(hi, lo), id);
    return pair;
  }

  #spanIdToU64(id: string): bigint {
    if (HEX_16.test(id)) {
      const v = BigInt("0x" + id);
      if (v !== 0n) {
        this.#spanU64ToStr.set(v, id);
        return v;
      }
    }
    const cached = this.#strToSpanU64.get(id);
    if (cached !== undefined) return cached;
    const v = 0x5350414e00000000n | (this.#synthSeq++ & 0xffffffffn);
    this.#strToSpanU64.set(id, v);
    this.#spanU64ToStr.set(v, id);
    return v;
  }

  #u128ToTraceId(hi: bigint, lo: bigint): string {
    const key = formatHex128(hi, lo);
    return this.#traceU128ToStr.get(key) ?? key;
  }

  #u64ToSpanId(sid: bigint): string {
    return this.#spanU64ToStr.get(sid) ?? formatHex64(sid);
  }

  #decodeTraceValue(
    valKind: number,
    i64Val: bigint,
    u64Val: bigint,
    f64Val: number,
    strPtr: number,
    strLen: number,
  ): unknown {
    switch (valKind) {
      case 0: return i64Val !== 0n;
      case 1: return Number.isSafeInteger(Number(i64Val)) ? Number(i64Val) : i64Val;
      case 2: return Number.isSafeInteger(Number(u64Val)) ? Number(u64Val) : u64Val;
      case 3: return f64Val;
      case 4: return strLen === 0 ? "" : UTF8_DECODER.decode(this.#memU8().subarray(strPtr, strPtr + strLen));
      default: return undefined;
    }
  }

  #closeOpenSpans(failedMsg: string | null, cancelled: boolean): void {
    const open = [...this.#openSpans.values()];
    this.#openSpans.clear();
    this.#pendingEventAttrs = null;
    for (let i = open.length - 1; i >= 0; i--) {
      try {
        open[i]!.span.end(failedMsg ?? open[i]!.failedMsg, cancelled);
      } catch {
        // best-effort span cleanup on poison/dispose
      }
    }
  }

  #setTraceEntry(parent: (TraceContextData & { readonly existingSpan?: unknown }) | null): void {
    if (this.#poisoned || this.#closing || this.#disposed) return;
    if (!parent && !this.#hasActiveTraceEntry) return;
    const fn = this.#exports.silk_wb_trace_set_entry as
      | ((hasParent: number, hi: bigint, lo: bigint, span: bigint, flags: number) => void)
      | undefined;
    if (typeof fn !== "function") return;
    if (!parent) {
      this.#hasActiveTraceEntry = false;
      fn(0, 0n, 0n, 0n, 0);
      return;
    }
    const [hi, lo] = this.#traceIdToU128(parent.traceId);
    const sid = this.#spanIdToU64(parent.spanId);
    this.#hasActiveTraceEntry = true;
    fn(1, hi, lo, sid, parent.sampled ? 1 : 0);
  }

  withTraceContext<T>(
    backend: HostTraceBackend | null,
    parent: (TraceContextData & { readonly existingSpan?: unknown }) | null,
    fn: () => T,
  ): T {
    if (
      backend === null &&
      parent === null &&
      !this.#hasActiveTraceEntry &&
      this.#activeTracer === null &&
      this.#activeParent === null
    ) {
      const prevInTrace = this.#inTraceContext;
      this.#inTraceContext = true;
      try {
        return fn();
      } finally {
        this.#inTraceContext = prevInTrace;
      }
    }
    const prevTracer = this.#activeTracer;
    const prevParent = this.#activeParent;
    const prevInTrace = this.#inTraceContext;
    this.#activeTracer = backend ?? this.#defaultTracer;
    if (backend !== null) this.#lastTracer = backend;
    this.#activeParent = parent;
    this.#inTraceContext = true;
    this.#setTraceEntry(parent);
    try {
      return fn();
    } finally {
      this.#activeTracer = prevTracer;
      this.#activeParent = prevParent;
      this.#inTraceContext = prevInTrace;
      this.#setTraceEntry(prevParent);
    }
  }

  currentTraceContext(): TraceContextData | null {
    if (this.#poisoned || this.#closing || this.#disposed) return null;
    const fn = this.#exports.silk_wb_trace_current as ((outPtr: number) => number) | undefined;
    if (typeof fn !== "function") return null;
    const ptr = this.#alloc(32, 8);
    try {
      const ok = fn(ptr) >>> 0;
      if (ok === 0) return null;
      const view = this.#memView();
      const hi = view.getBigUint64(ptr, true);
      const lo = view.getBigUint64(ptr + 8, true);
      const sid = view.getBigUint64(ptr + 16, true);
      const flags = view.getBigUint64(ptr + 24, true);
      if (sid === 0n) return null;
      return {
        traceId: this.#u128ToTraceId(hi, lo),
        spanId: this.#u64ToSpanId(sid),
        sampled: (flags & 1n) !== 0n,
      };
    } finally {
      if (!this.#poisoned) this.#free(ptr, 32, 8);
    }
  }

  #onTraceSpanStart(
    namePtr: number,
    nameLen: number,
    kindCode: number,
    hasParent: number,
    pHi: bigint,
    pLo: bigint,
    pSpan: bigint,
    pFlags: number,
    outPtr: number,
  ): void {
    const name = nameLen === 0 ? "" : UTF8_DECODER.decode(this.#memU8().subarray(namePtr, namePtr + nameLen));
    const kind = TRACE_KINDS[kindCode] ?? "internal";
    let parent: (TraceContextData & { readonly existingSpan?: unknown }) | null = null;
    if (hasParent !== 0 && pSpan !== 0n) {
      let existingSpan: unknown = undefined;
      for (const entry of this.#openSpans.values()) {
        if (entry.traceHi === pHi && entry.traceLo === pLo && entry.spanId === pSpan) {
          existingSpan = entry.span.raw;
          break;
        }
      }
      if (existingSpan === undefined && this.#activeParent) {
        const [aHi, aLo] = this.#traceIdToU128(this.#activeParent.traceId);
        const aSid = this.#spanIdToU64(this.#activeParent.spanId);
        if (aHi === pHi && aLo === pLo && aSid === pSpan) {
          existingSpan = this.#activeParent.existingSpan;
        }
      }
      parent = {
        traceId: this.#u128ToTraceId(pHi, pLo),
        spanId: this.#u64ToSpanId(pSpan),
        sampled: (pFlags & 1) !== 0,
        existingSpan,
      };
    }
    const sampled = parent ? parent.sampled : true;
    const backend = this.#inTraceContext
      ? (this.#activeTracer ?? this.#defaultTracer)
      : (this.#lastTracer ?? this.#defaultTracer);
    const view = this.#memView();
    if (backend) {
      const span = backend.startSpan(name, kind, parent, sampled);
      const [hi, lo] = this.#traceIdToU128(span.traceId);
      const sid = this.#spanIdToU64(span.spanId);
      const handle = this.#nextSpanHandle++;
      const flags = span.sampled ? 1n : 0n;
      this.#openSpans.set(handle, {
        span,
        failedMsg: null,
        traceHi: hi,
        traceLo: lo,
        spanId: sid,
        flags,
        traceIdStr: span.traceId,
        spanIdStr: span.spanId,
      });
      const outView = this.#memView();
      outView.setBigUint64(outPtr, hi, true);
      outView.setBigUint64(outPtr + 8, lo, true);
      outView.setBigUint64(outPtr + 16, sid, true);
      outView.setBigUint64(outPtr + 24, flags, true);
      outView.setBigUint64(outPtr + 32, handle, true);
      return;
    }
    const hi = hasParent !== 0 && (pHi !== 0n || pLo !== 0n) ? pHi : 0x53494c4b54524300n;
    const lo = hasParent !== 0 && (pHi !== 0n || pLo !== 0n) ? pLo : this.#synthSeq++;
    const sid = 0x5350414e00000000n | (this.#synthSeq++ & 0xffffffffn);
    view.setBigUint64(outPtr, hi, true);
    view.setBigUint64(outPtr + 8, lo, true);
    view.setBigUint64(outPtr + 16, sid, true);
    view.setBigUint64(outPtr + 24, sampled ? 1n : 0n, true);
    view.setBigUint64(outPtr + 32, 0n, true);
  }

  #onTraceSpanEnd(handle: bigint, cancelled: boolean): void {
    const entry = this.#openSpans.get(handle);
    if (!entry) return;
    this.#openSpans.delete(handle);
    entry.span.end(entry.failedMsg, cancelled);
  }

  #onTraceSpanFail(handle: bigint, errPtr: number, errLen: number): void {
    const entry = this.#openSpans.get(handle);
    if (!entry) return;
    const msg = errLen === 0 ? "failed" : UTF8_DECODER.decode(this.#memU8().subarray(errPtr, errPtr + errLen));
    entry.failedMsg = msg;
  }

  #onTraceSpanAttr(
    handle: bigint,
    keyPtr: number,
    keyLen: number,
    valKind: number,
    i64Val: bigint,
    u64Val: bigint,
    f64Val: number,
    strPtr: number,
    strLen: number,
  ): void {
    const entry = this.#openSpans.get(handle);
    if (!entry) return;
    const key = keyLen === 0 ? "" : UTF8_DECODER.decode(this.#memU8().subarray(keyPtr, keyPtr + keyLen));
    const val = this.#decodeTraceValue(valKind, i64Val, u64Val, f64Val, strPtr, strLen);
    entry.span.attribute(key, val);
  }

  #onTraceEventAttr(
    keyPtr: number,
    keyLen: number,
    valKind: number,
    i64Val: bigint,
    u64Val: bigint,
    f64Val: number,
    strPtr: number,
    strLen: number,
  ): void {
    const key = keyLen === 0 ? "" : UTF8_DECODER.decode(this.#memU8().subarray(keyPtr, keyPtr + keyLen));
    const val = this.#decodeTraceValue(valKind, i64Val, u64Val, f64Val, strPtr, strLen);
    if (this.#pendingEventAttrs === null) this.#pendingEventAttrs = {};
    this.#pendingEventAttrs[key] = val;
  }

  #onTraceSpanEvent(handle: bigint, namePtr: number, nameLen: number): void {
    const attrs = this.#pendingEventAttrs;
    this.#pendingEventAttrs = null;
    const entry = this.#openSpans.get(handle);
    if (!entry) return;
    const name = nameLen === 0 ? "" : UTF8_DECODER.decode(this.#memU8().subarray(namePtr, namePtr + nameLen));
    entry.span.event(name, attrs ?? undefined);
  }

  #onTraceSpanRecordError(
    handle: bigint,
    valKind: number,
    i64Val: bigint,
    u64Val: bigint,
    f64Val: number,
    strPtr: number,
    strLen: number,
  ): void {
    const entry = this.#openSpans.get(handle);
    if (!entry) return;
    const val = this.#decodeTraceValue(valKind, i64Val, u64Val, f64Val, strPtr, strLen);
    const msg = String(val ?? "error");
    entry.span.attribute("exception.message", msg);
    entry.failedMsg = msg;
  }

  #onTraceSpanLink(handle: bigint, traceHi: bigint, traceLo: bigint, spanId: bigint, flags: number): void {
    const entry = this.#openSpans.get(handle);
    if (!entry) return;
    entry.span.link(this.#u128ToTraceId(traceHi, traceLo), this.#u64ToSpanId(spanId), (flags & 1) !== 0);
  }
`
    : "";

  return `// Auto-generated shared WebAssembly core runtime (silk.wasm.bindgen).
// Do not edit by hand.

export const ABI_HASH = ${abiHash.toString()}n;

export const UTF8_ENCODER = new TextEncoder();
export const UTF8_DECODER = new TextDecoder("utf-8", { fatal: true });
const EMPTY_U8 = new Uint8Array(0);
const SCALAR_SCRATCH = new DataView(new ArrayBuffer(8));

function u32ToF32(bits: number): number {
  SCALAR_SCRATCH.setUint32(0, bits >>> 0, true);
  return SCALAR_SCRATCH.getFloat32(0, true);
}

function u32PairToF64(lo: number, hi: number): number {
  SCALAR_SCRATCH.setUint32(0, lo >>> 0, true);
  SCALAR_SCRATCH.setUint32(4, hi >>> 0, true);
  return SCALAR_SCRATCH.getFloat64(0, true);
}

export class SilkWasmError extends Error {
  constructor(message: string, options?: ErrorOptions) {
    super(message, options);
    this.name = new.target.name;
  }
}

export class SilkAbiMismatchError extends SilkWasmError {
  readonly expected: bigint;
  readonly actual: bigint;
  constructor(expected: bigint, actual: bigint) {
    super(\`WASM ABI hash mismatch: expected 0x\${expected.toString(16)}, got 0x\${actual.toString(16)}\`);
    this.expected = expected;
    this.actual = actual;
  }
}

export class SilkTrapError extends SilkWasmError {
  readonly report: string;
  constructor(message: string, report: string, cause?: unknown) {
    super(report ? \`\${message}: \${report}\` : message, cause !== undefined ? { cause } : undefined);
    this.report = report;
  }
}

export class SilkDefectError extends SilkWasmError {}
export class SilkDisposedInstanceError extends SilkWasmError {}
export class SilkCancelledError extends SilkWasmError {}
export class DisposedHandleError extends SilkWasmError {}
export class ForeignHandleError extends SilkWasmError {}

export interface InstantiateOptions {
  readonly extraImports?: WebAssembly.Imports;
  readonly onInstantiate?: (instance: WebAssembly.Instance) => void;${tracingLive ? "\n  readonly tracer?: HostTraceBackend | undefined;" : ""}
}

export type WasmSource =
  | WebAssembly.Module
  | BufferSource
  | Response
  | PromiseLike<Response>;

export interface RawHandle {
  readonly slot: number;
  readonly gen: number;
}

export interface HandleCell {
  readonly rt: WasmRuntime;
  readonly typeName: string;
  readonly slot: number;
  gen: number;
}
${asyncTypesBlock}${traceTypesBlock}

${typeDecls.join("\n\n")}

// ============================================================================
// Positional Little-Endian Binary Writer & Reader
// ============================================================================

export class BinaryWriter {
  #buf: Uint8Array = new Uint8Array(256);
  #view: DataView = new DataView(this.#buf.buffer);
  #pos = 0;

  reset(): void {
    this.#pos = 0;
  }

  #ensure(extra: number): void {
    const need = this.#pos + extra;
    if (need <= this.#buf.byteLength) return;
    let next = this.#buf.byteLength * 2;
    while (next < need) next *= 2;
    const grown = new Uint8Array(next);
    grown.set(this.#buf.subarray(0, this.#pos), 0);
    this.#buf = grown;
    this.#view = new DataView(grown.buffer);
  }

  finish(): Uint8Array {
    return this.#buf.subarray(0, this.#pos);
  }

  writeBool(v: boolean): void {
    this.#ensure(1);
    this.#buf[this.#pos++] = v ? 1 : 0;
  }

  writeU8(v: number): void {
    if (!Number.isInteger(v) || v < 0 || v > 0xff) {
      throw new SilkDefectError("expected u8, got " + String(v));
    }
    this.#ensure(1);
    this.#buf[this.#pos++] = v;
  }

  writeI8(v: number): void {
    if (!Number.isInteger(v) || v < -128 || v > 127) {
      throw new SilkDefectError("expected i8, got " + String(v));
    }
    this.#ensure(1);
    this.#view.setInt8(this.#pos++, v);
  }

  writeU16(v: number): void {
    if (!Number.isInteger(v) || v < 0 || v > 0xffff) {
      throw new SilkDefectError("expected u16, got " + String(v));
    }
    this.#ensure(2);
    this.#view.setUint16(this.#pos, v, true);
    this.#pos += 2;
  }

  writeI16(v: number): void {
    if (!Number.isInteger(v) || v < -32768 || v > 32767) {
      throw new SilkDefectError("expected i16, got " + String(v));
    }
    this.#ensure(2);
    this.#view.setInt16(this.#pos, v, true);
    this.#pos += 2;
  }

  writeU32(v: number): void {
    if (!Number.isInteger(v) || v < 0 || v > 0xffffffff) {
      throw new SilkDefectError("expected u32, got " + String(v));
    }
    this.#ensure(4);
    this.#view.setUint32(this.#pos, v, true);
    this.#pos += 4;
  }

  writeI32(v: number): void {
    if (!Number.isInteger(v) || v < -2147483648 || v > 2147483647) {
      throw new SilkDefectError("expected i32, got " + String(v));
    }
    this.#ensure(4);
    this.#view.setInt32(this.#pos, v, true);
    this.#pos += 4;
  }

  writeU64(v: bigint): void {
    if (v < 0n || v > 0xffffffffffffffffn) {
      throw new SilkDefectError("u64 out of range: " + v.toString());
    }
    this.#ensure(8);
    this.#view.setBigUint64(this.#pos, v, true);
    this.#pos += 8;
  }

  writeI64(v: bigint): void {
    if (v < -0x8000000000000000n || v > 0x7fffffffffffffffn) {
      throw new SilkDefectError("i64 out of range: " + v.toString());
    }
    this.#ensure(8);
    this.#view.setBigInt64(this.#pos, v, true);
    this.#pos += 8;
  }

  writeF32(v: number): void {
    this.#ensure(4);
    this.#view.setFloat32(this.#pos, v, true);
    this.#pos += 4;
  }

  writeF64(v: number): void {
    this.#ensure(8);
    this.#view.setFloat64(this.#pos, v, true);
    this.#pos += 8;
  }

  writeStr(v: string): void {
    const maxBytes = v.length * 3;
    this.#ensure(4 + maxBytes);
    const lenPos = this.#pos;
    const start = lenPos + 4;
    const res = UTF8_ENCODER.encodeInto(v, this.#buf.subarray(start));
    const written = res.written ?? 0;
    this.#view.setUint32(lenPos, written, true);
    this.#pos = start + written;
  }

  writeBin(bytes: Uint8Array): void {
    const len = bytes.byteLength;
    this.#ensure(4 + len);
    this.#view.setUint32(this.#pos, len, true);
    this.#pos += 4;
    this.#buf.set(bytes, this.#pos);
    this.#pos += len;
  }
}

export class BinaryReader {
  #buf: Uint8Array;
  #view: DataView;
  #pos = 0;

  constructor(buf: Uint8Array) {
    this.#buf = buf;
    this.#view = new DataView(buf.buffer, buf.byteOffset, buf.byteLength);
  }

  #ensure(n: number): void {
    if (n < 0 || this.#buf.byteLength - this.#pos < n) {
      throw new SilkDefectError("unexpected EOF in binary wire payload");
    }
  }

  finish(): void {
    if (this.#pos !== this.#buf.byteLength) {
      throw new SilkDefectError("trailing bytes in binary wire payload");
    }
  }

  readU8(): number {
    this.#ensure(1);
    return this.#buf[this.#pos++]!;
  }

  readI8(): number {
    this.#ensure(1);
    return this.#view.getInt8(this.#pos++);
  }

  readBool(): boolean {
    const b = this.readU8();
    if (b === 0) return false;
    if (b === 1) return true;
    throw new SilkDefectError("invalid boolean byte in binary wire payload: " + String(b));
  }

  readOptionTag(): boolean {
    const b = this.readU8();
    if (b === 0) return false;
    if (b === 1) return true;
    throw new SilkDefectError("invalid option tag in binary wire payload: " + String(b));
  }

  readU16(): number {
    this.#ensure(2);
    const v = this.#view.getUint16(this.#pos, true);
    this.#pos += 2;
    return v;
  }

  readI16(): number {
    this.#ensure(2);
    const v = this.#view.getInt16(this.#pos, true);
    this.#pos += 2;
    return v;
  }

  readU32(): number {
    this.#ensure(4);
    const v = this.#view.getUint32(this.#pos, true);
    this.#pos += 4;
    return v;
  }

  readI32(): number {
    this.#ensure(4);
    const v = this.#view.getInt32(this.#pos, true);
    this.#pos += 4;
    return v;
  }

  readU64(): bigint {
    this.#ensure(8);
    const v = this.#view.getBigUint64(this.#pos, true);
    this.#pos += 8;
    return v;
  }

  readI64(): bigint {
    this.#ensure(8);
    const v = this.#view.getBigInt64(this.#pos, true);
    this.#pos += 8;
    return v;
  }

  readF32(): number {
    this.#ensure(4);
    const v = this.#view.getFloat32(this.#pos, true);
    this.#pos += 4;
    return v;
  }

  readF64(): number {
    this.#ensure(8);
    const v = this.#view.getFloat64(this.#pos, true);
    this.#pos += 8;
    return v;
  }

  readStr(): string {
    const len = this.readU32();
    this.#ensure(len);
    const slice = this.#buf.subarray(this.#pos, this.#pos + len);
    this.#pos += len;
    return len === 0 ? "" : UTF8_DECODER.decode(slice);
  }

  readBin(): Uint8Array {
    const len = this.readU32();
    this.#ensure(len);
    const slice = this.#buf.slice(this.#pos, this.#pos + len);
    this.#pos += len;
    return slice;
  }
}

${codecDecls.join("\n\n")}

// ============================================================================
// Shared WASM Runtime Instance
// ============================================================================

export class WasmRuntime {
  #instance!: WebAssembly.Instance;
  #exports!: WebAssembly.Exports;
  #memory!: WebAssembly.Memory;
  #buf: ArrayBuffer | null = null;
  #u8: Uint8Array | null = null;
  #view: DataView | null = null;
  #outSlotPtr = 0;
  #slabPtr = 0;
  #slabCap = 0;
  #slabBuf: ArrayBuffer | null = null;
  #wireWriter = new BinaryWriter();
  #depth = 0;
  #closing = false;
  #disposed = false;
  #poisoned = false;
  #poisonReport = "";
  #poisonCause: unknown = undefined;
${asyncFieldsBlock}
${traceFieldsBlock}

  static async instantiate(source: WasmSource, options?: InstantiateOptions): Promise<WasmRuntime> {
    const rt = new WasmRuntime();
    const baseSilkImports: { [key: string]: WebAssembly.ImportValue } = {
      random: (ptr: number, len: number): void => {
        if (len === 0) return;
        const u8 = rt.#memU8();
        let offset = 0;
        while (offset < len) {
          const chunk = Math.min(65536, len - offset);
          crypto.getRandomValues(u8.subarray(ptr + offset, ptr + offset + chunk) as Uint8Array<ArrayBuffer>);
          offset += chunk;
        }
      },
      clock: (monotonic: number): number => {
        return monotonic !== 0 ? performance.now() : Date.now();
      },
      "time-zone": (ptr: number, cap: number): number => {
        const tz = Intl.DateTimeFormat().resolvedOptions().timeZone ?? "";
        if (!tz) return 0;
        const encoded = UTF8_ENCODER.encode(tz);
        if (encoded.byteLength > cap) return 0;
        rt.#memU8().set(encoded, ptr);
        return encoded.byteLength;
      },
    };

    const imports: WebAssembly.Imports = { ...(options?.extraImports ?? {}) };
    imports.silk = {
      ...baseSilkImports,
      ...((options?.extraImports?.silk as { [key: string]: WebAssembly.ImportValue } | undefined) ?? {}),
    };
${asyncBridgeImportsBlock}
${traceInitBlock}

    let instance: WebAssembly.Instance;
    if (source instanceof WebAssembly.Module) {
      instance = await WebAssembly.instantiate(source, imports);
    } else if (typeof Response !== "undefined" && (source instanceof Response || "then" in source)) {
      const resp = await source;
      if (typeof WebAssembly.instantiateStreaming === "function") {
        const res = await WebAssembly.instantiateStreaming(resp, imports);
        instance = res.instance;
      } else {
        const bytes = await resp.arrayBuffer();
        const res = (await WebAssembly.instantiate(bytes, imports)) as WebAssembly.WebAssemblyInstantiatedSource | WebAssembly.Instance;
        instance = "instance" in res ? res.instance : res;
      }
    } else {
      const res = (await WebAssembly.instantiate(source as BufferSource, imports)) as WebAssembly.WebAssemblyInstantiatedSource | WebAssembly.Instance;
      instance = "instance" in res ? res.instance : res;
    }

    rt.#instance = instance;
    rt.#exports = instance.exports;
    const mem = instance.exports.memory;
    if (!(mem instanceof WebAssembly.Memory)) {
      throw new SilkDefectError("WASM module does not export linear memory");
    }
    rt.#memory = mem;

    const hashFn = instance.exports.silk_wb_abi_hash;
    if (typeof hashFn !== "function") {
      throw new SilkDefectError("WASM module missing silk_wb_abi_hash export");
    }
    const actualHash = BigInt.asUintN(64, (hashFn as () => bigint)());
    if (actualHash !== ABI_HASH) {
      throw new SilkAbiMismatchError(ABI_HASH, actualHash);
    }

${needsOutSlot ? `    rt.#outSlotPtr = rt.#alloc(16, 4);\n    if (rt.#outSlotPtr === 0) throw new SilkDefectError("failed to allocate WASM result header slot");` : ""}
    options?.onInstantiate?.(instance);

    return rt;
  }

  get instance(): WebAssembly.Instance { return this.#instance; }
  get memory(): WebAssembly.Memory { return this.#memory; }
  get exports(): WebAssembly.Exports { return this.#exports; }
  get isPoisoned(): boolean { return this.#poisoned; }
  get isDisposed(): boolean { return this.#disposed || this.#closing; }

  slabView(byteLength: number): Uint8Array {
    this.assertAlive();
    const size = byteLength >>> 0;
    if (size === 0) return this.#memU8().subarray(0, 0);
    if (this.#depth !== 0) {
      throw new SilkDefectError("slabView() cannot be called re-entrantly while a WASM call is active");
    }
    const ptr = this.#reserveSlab(size);
    return this.#memU8().subarray(ptr, ptr + size);
  }

  #refreshMemory(): void {
    const cur = this.#memory.buffer;
    if (cur !== this.#buf) {
      this.#buf = cur;
      this.#u8 = new Uint8Array(cur);
      this.#view = new DataView(cur);
    }
  }

  #memU8(): Uint8Array {
    this.#refreshMemory();
    return this.#u8!;
  }

  #memView(): DataView {
    this.#refreshMemory();
    return this.#view!;
  }

  #alloc(size: number, align: number): number {
    return ((this.#exports.silk_wb_alloc as (s: number, a: number) => number)(size, align)) >>> 0;
  }

  #free(ptr: number, size: number, align: number): void {
    (this.#exports.silk_wb_free as (p: number, s: number, a: number) => void)(ptr, size, align);
  }

  #resultFree(ptr: number, cap: number): void {
    (this.#exports.silk_wb_result_free as (p: number, c: number) => void)(ptr, cap);
  }

  #reserveSlab(minBytes: number): number {
    const cur = this.#memory.buffer;
    if (this.#slabPtr !== 0 && minBytes <= this.#slabCap && this.#slabBuf === cur) {
      return this.#slabPtr;
    }
    const ptr = ((this.#exports.silk_wb_slab_reserve as (m: number) => number)(minBytes)) >>> 0;
    if (minBytes > 0 && ptr === 0) {
      throw new SilkDefectError("WASM failed to reserve input slab of " + String(minBytes) + " bytes");
    }
    this.#slabPtr = ptr;
    this.#slabCap = minBytes;
    this.#slabBuf = this.#memory.buffer;
    return ptr;
  }

  #readReport(): string {
    try {
      const reportPtrFn = this.#exports.silk_report as (() => number) | undefined;
      const reportLenFn = this.#exports.silk_report_length as (() => number) | undefined;
      if (typeof reportPtrFn !== "function" || typeof reportLenFn !== "function") return "";
      const len = reportLenFn() >>> 0;
      if (len === 0) return "";
      const ptr = reportPtrFn() >>> 0;
      return UTF8_DECODER.decode(this.#memU8().subarray(ptr, ptr + len)).trim();
    } catch {
      return "";
    }
  }

  #markPoisoned(err: unknown): SilkTrapError {
    if (!this.#poisoned) {
      this.#poisoned = true;
      this.#poisonReport = this.#readReport();
      this.#poisonCause = err;
    }
    const trapErr =
      err instanceof SilkTrapError
        ? err
        : new SilkTrapError(
            (err instanceof Error ? err.message : String(err)) || "WASM guest trapped",
            this.#poisonReport,
            err,
          );
${asyncFailPendingCall}
${traceClosePoisonCall}
    return trapErr;
  }

  assertAlive(): void {
    if (this.#poisoned) {
      throw new SilkTrapError("WASM instance is poisoned", this.#poisonReport, this.#poisonCause);
    }
    if (this.#closing || this.#disposed) {
      throw new SilkDisposedInstanceError("WASM instance has been disposed");
    }
  }

  assertHandle(cell: HandleCell, expectedType: string): void {
    if (cell.rt !== this) {
      throw new ForeignHandleError(\`\${expectedType} handle belongs to a different WASM instance\`);
    }
    if (cell.gen === 0) {
      throw new DisposedHandleError(\`\${expectedType} handle has already been disposed or moved\`);
    }
  }

  dropHandle(dropExportName: string, cell: HandleCell): void {
    if (cell.gen === 0) return;
    if (cell.rt !== this) {
      throw new ForeignHandleError(\`\${cell.typeName} handle belongs to a different WASM instance\`);
    }
    const slot = cell.slot;
    const gen = cell.gen;
    cell.gen = 0;
    if (this.#closing || this.#disposed || this.#poisoned) {
      return;
    }
    this.#depth++;
    try {
      (this.#exports[dropExportName] as (s: number, g: number) => void)(slot, gen);
    } catch (err) {
      throw this.#markPoisoned(err);
    } finally {
      this.#depth--;
      if (this.#depth === 0 && this.#closing && !this.#disposed) {
        this.#finalizeDispose();
      }
    }
  }

  dispose(): void {
    if (this.#disposed || this.#closing) return;
    this.#closing = true;
${asyncDisposePendingCall}
${traceCloseDisposeCall}
    if (this.#depth === 0) {
      this.#finalizeDispose();
    }
  }

  #finalizeDispose(): void {
    this.#disposed = true;
    this.#slabPtr = 0;
    this.#slabCap = 0;
    this.#slabBuf = null;
    const outPtr = this.#outSlotPtr;
    this.#outSlotPtr = 0;
    if (this.#poisoned) return;
    if (outPtr !== 0) {
      try {
        this.#free(outPtr, 16, 4);
      } catch {
        // best-effort slot cleanup
      }
    }
    const shutdown = this.#exports.silk_wb_shutdown as (() => void) | undefined;
    if (typeof shutdown === "function") {
      try {
        shutdown();
      } catch (err) {
        this.#markPoisoned(err);
      }
    }
  }
${asyncRuntimeMethodsBlock}
${traceRuntimeMethodsBlock}
${runtimeCallMethods.join("\n\n")}
}
`;
}

function generatePlainTsFacade(model, opts) {
  const { nominalsById, functions, resources, valueNominals, targetModule } = model;
  const docs = buildDocIndex(model.manifest, targetModule);
  const docOpts = {
    emitDocs: opts.emitDocs,
    includeSilkExamples: opts.includeSilkExamples,
    useThrowsTag: opts.errorStyle === "throw",
  };

  // Collect all declared error types across all functions & methods.
  const errorMap = new Map(); // id -> { id, name, isOom, payloadFree, nominal }
  for (const f of [...functions, ...resources.flatMap((r) => r.methods)]) {
    for (const e of f.errors) {
      if (!errorMap.has(e.id)) {
        errorMap.set(e.id, {
          ...e,
          nominal: nominalsById.get(e.id) ?? null,
        });
      }
    }
  }

  const coreImports = [
    "ABI_HASH",
    "DisposedHandleError",
    "ForeignHandleError",
    "SilkAbiMismatchError",
    "SilkCancelledError",
    "SilkDefectError",
    "SilkDisposedInstanceError",
    "SilkTrapError",
    "SilkWasmError",
    "WasmRuntime",
  ];
  if ([...errorMap.values()].some((e) => !e.payloadFree)) {
    coreImports.push("BinaryReader");
  }
  const coreTypeImports = ["HandleCell", "InstantiateOptions", "WasmSource"];
  if (model.tracingLive) {
    coreTypeImports.push("HostTraceBackend", "HostTraceSpan", "TraceContextData", "TraceSpanKind");
  }
  for (const nom of valueNominals) {
    coreTypeImports.push(nom.name);
    if (errorMap.has(nom.id) && !isUnitStruct(nom)) {
      coreImports.push(`decode_${sanitizeIdent(nom.name)}`);
    }
  }

  const lines = [];
  if (docs.moduleDoc) {
    lines.push(formatTsDoc(docs.moduleDoc, docOpts).trimEnd());
  }
  lines.push(`// Auto-generated TypeScript WASM bindings (silk.wasm.bindgen).`);
  lines.push(`// Do not edit by hand.`);
  lines.push(``);
  lines.push(`import { ${coreImports.sort().join(", ")} } from "./_core.ts";`);
  lines.push(`import type { ${coreTypeImports.sort().join(", ")} } from "./_core.ts";`);
  lines.push(``);
  lines.push(`export {`);
  lines.push(`  ABI_HASH,`);
  lines.push(`  DisposedHandleError,`);
  lines.push(`  ForeignHandleError,`);
  lines.push(`  SilkAbiMismatchError,`);
  lines.push(`  SilkCancelledError,`);
  lines.push(`  SilkDefectError,`);
  lines.push(`  SilkDisposedInstanceError,`);
  lines.push(`  SilkTrapError,`);
  lines.push(`  SilkWasmError,`);
  lines.push(`};`);
  const plainTraceTypeReexports = model.tracingLive
    ? ", HostTraceBackend, HostTraceSpan, TraceContextData, TraceSpanKind"
    : "";
  lines.push(`export type { InstantiateOptions, WasmSource${plainTraceTypeReexports}${valueNominals.length > 0 ? ", " + valueNominals.map((n) => n.name).join(", ") : ""} };`);
  lines.push(``);

  if (model.hasDeferred) {
    lines.push(`export interface CallOptions {`);
    lines.push(`  readonly signal?: AbortSignal | undefined;`);
    lines.push(`}`);
    lines.push(``);
  }

  if (opts.errorStyle === "result") {
    lines.push(`export type Result<A, E> = { readonly ok: true; readonly value: A } | { readonly ok: false; readonly error: E };`);
    lines.push(``);
  }

  // Emit typed Error subclasses for every declared error type!
  for (const err of errorMap.values()) {
    const className = `${err.name}Error`;
    const doc = formatTsDoc(docs.items.get(err.name), docOpts);
    if (doc) lines.push(doc.trimEnd());
    if (err.payloadFree) {
      lines.push(`export class ${className} extends SilkWasmError {`);
      lines.push(`  readonly _tag = ${JSON.stringify(err.name)} as const;`);
      lines.push(`  constructor() { super(${JSON.stringify(err.name)}); }`);
      lines.push(`}`);
    } else {
      lines.push(`export class ${className} extends SilkWasmError {`);
      lines.push(`  readonly _tag = ${JSON.stringify(err.name)} as const;`);
      lines.push(`  readonly data: ${err.name};`);
      lines.push(`  constructor(data: ${err.name}) { super(${JSON.stringify(err.name)}); this.data = data; }`);
      lines.push(`}`);
    }
    lines.push(``);
  }

  function decodeErrorExpr(e, payloadVar = "res.payload") {
    const className = `${e.name}Error`;
    if (e.payloadFree) return `new ${className}()`;
    return `(() => { const r = new BinaryReader(${payloadVar}); const v = decode_${sanitizeIdent(e.name)}(r); r.finish(); return new ${className}(v); })()`;
  }

  function emitErrorDecodeSwitch(indent, errors, tagVar, payloadVar, asResult) {
    const out = [];
    if (errors.length === 0) {
      out.push(`${indent}throw new SilkDefectError("unexpected error tag: " + String(${tagVar}));`);
      return out;
    }
    out.push(`${indent}let err: unknown;`);
    out.push(`${indent}switch (${tagVar}) {`);
    for (const e of errors) {
      out.push(`${indent}  case ${e.tag}: err = ${decodeErrorExpr(e, payloadVar)}; break;`);
    }
    out.push(`${indent}  default: throw new SilkDefectError("unknown error tag: " + String(${tagVar}));`);
    out.push(`${indent}}`);
    if (asResult) {
      out.push(`${indent}return { ok: false, error: err as never };`);
    } else {
      out.push(`${indent}throw err;`);
    }
    return out;
  }

  function emitMethodBody(c, indent, argNames, isMethodOnHandle) {
    const baseId = c.ownerName
      ? `${sanitizeIdent(c.ownerName)}_${sanitizeIdent(c.name)}`
      : sanitizeIdent(c.name);
    const rtRef = isMethodOnHandle ? `this.#cell.rt` : `this.#rt`;
    const callArgs = [];
    for (let i = 0; i < c.params.length; i++) {
      const p = c.params[i];
      if (isMethodOnHandle && i === 0 && c.receiver !== "none") {
        callArgs.push(c.asyncKind === "stream" ? `selfCell` : `this.#cell`);
      } else if (p.lane === "resource_handle") {
        callArgs.push(`${argNames[i]}._cell`);
      } else {
        callArgs.push(argNames[i]);
      }
    }
    const out = [];

    // Deferred async method -> Promise<A> or Promise<Result<A, E>>
    if (c.asyncKind === "deferred" || c.asyncKind === "deferred_effect") {
      const asResult = opts.errorStyle === "result" && c.errors.length > 0;
      out.push(`${indent}const signal = callOptions?.signal;`);
      out.push(`${indent}if (signal?.aborted) {`);
      out.push(`${indent}  throw signal.reason ?? new SilkCancelledError("operation aborted");`);
      out.push(`${indent}}`);
      out.push(`${indent}const rt = ${rtRef};`);
      out.push(`${indent}const started = rt.start_${baseId}(${callArgs.join(", ")});`);
      out.push(`${indent}let res;`);
      out.push(`${indent}if (started.immediate) {`);
      out.push(`${indent}  res = started.result;`);
      out.push(`${indent}} else if (signal) {`);
      out.push(`${indent}  let onAbort: (() => void) | null = null;`);
      out.push(`${indent}  try {`);
      out.push(`${indent}    res = await new Promise<Awaited<typeof started.promise>>((resolve, reject) => {`);
      out.push(`${indent}      onAbort = () => {`);
      out.push(`${indent}        rt.cancelDeferred(started.slot, started.gen);`);
      out.push(`${indent}        reject(signal.reason ?? new SilkCancelledError("operation aborted"));`);
      out.push(`${indent}      };`);
      out.push(`${indent}      signal.addEventListener("abort", onAbort, { once: true });`);
      out.push(`${indent}      started.promise.then(resolve, reject);`);
      out.push(`${indent}    });`);
      out.push(`${indent}  } finally {`);
      out.push(`${indent}    if (onAbort) signal.removeEventListener("abort", onAbort);`);
      out.push(`${indent}  }`);
      out.push(`${indent}} else {`);
      out.push(`${indent}  res = await started.promise;`);
      out.push(`${indent}}`);
      out.push(`${indent}if (!res.ok) {`);
      out.push(...emitErrorDecodeSwitch(`${indent}  `, c.errors, "res.tag", "res.payload", asResult));
      out.push(`${indent}}`);
      let okExpr = `res.value`;
      if (c.ret.lane === "resource_handle") {
        okExpr = `${c.ret.resourceName}._fromRaw(rt, res.value.slot, res.value.gen)`;
      }
      if (asResult) {
        out.push(`${indent}return { ok: true, value: ${okExpr} };`);
      } else {
        out.push(`${indent}return ${okExpr};`);
      }
      return out;
    }

    // Stream method -> AsyncIterable<A>
    if (c.asyncKind === "stream") {
      const itemTs = tsTypeFor(c.ret.type, nominalsById);
      out.push(`${indent}const rt = ${rtRef};`);
      if (isMethodOnHandle) {
        out.push(`${indent}const selfCell = this.#cell;`);
      }
      out.push(`${indent}return {`);
      out.push(`${indent}  async *[Symbol.asyncIterator](): AsyncGenerator<${itemTs}, void, undefined> {`);
      out.push(`${indent}    const opened = rt.open_${baseId}(${callArgs.join(", ")});`);
      out.push(`${indent}    if (!opened.ok) {`);
      out.push(...emitErrorDecodeSwitch(`${indent}      `, c.factoryErrors ?? [], "opened.tag", "opened.payload", false));
      out.push(`${indent}    }`);
      out.push(`${indent}    const handle = opened.value;`);
      out.push(`${indent}    try {`);
      out.push(`${indent}      while (true) {`);
      out.push(`${indent}        const chunk = await rt.pull_${baseId}(handle.slot, handle.gen, 16);`);
      out.push(`${indent}        if (chunk.kind === "end") break;`);
      out.push(`${indent}        if (chunk.kind === "error") {`);
      out.push(...emitErrorDecodeSwitch(`${indent}          `, c.streamErrors ?? [], "chunk.tag", "chunk.payload", false));
      out.push(`${indent}        }`);
      out.push(`${indent}        for (const item of chunk.items) {`);
      out.push(`${indent}          yield item;`);
      out.push(`${indent}        }`);
      out.push(`${indent}      }`);
      out.push(`${indent}    } finally {`);
      out.push(`${indent}      rt.dropStream(handle.slot, handle.gen);`);
      out.push(`${indent}    }`);
      out.push(`${indent}  },`);
      out.push(`${indent}};`);
      return out;
    }

    // Sync method
    const runtimeCall = `call_${baseId}`;
    if (!c.usesResultHeader) {
      out.push(`${indent}return ${rtRef}.${runtimeCall}(${callArgs.join(", ")});`);
      return out;
    }
    out.push(`${indent}const res = ${rtRef}.${runtimeCall}(${callArgs.join(", ")});`);
    out.push(`${indent}if (!res.ok) {`);
    out.push(
      ...emitErrorDecodeSwitch(
        `${indent}  `,
        c.errors,
        "res.tag",
        "res.payload",
        opts.errorStyle === "result" && c.errors.length > 0,
      ),
    );
    out.push(`${indent}}`);
    let okExpr = `res.value`;
    if (c.ret.lane === "resource_handle") {
      okExpr = `${c.ret.resourceName}._fromRaw(${rtRef}, res.value.slot, res.value.gen)`;
    }
    if (opts.errorStyle === "result" && c.errors.length > 0) {
      out.push(`${indent}return { ok: true, value: ${okExpr} };`);
    } else {
      out.push(`${indent}return ${okExpr};`);
    }
    return out;
  }

  function returnTypeFor(c) {
    const okTy = tsTypeFor(c.ret.type, nominalsById);
    if (c.asyncKind === "stream") {
      return `AsyncIterable<${okTy}>`;
    }
    const base =
      opts.errorStyle === "result" && c.errors.length > 0
        ? `Result<${okTy}, ${c.errors.map((e) => `${e.name}Error`).join(" | ")}>`
        : okTy;
    if (c.asyncKind === "deferred" || c.asyncKind === "deferred_effect") {
      return `Promise<${base}>`;
    }
    return base;
  }

  function sigParamsWithOpts(c, baseSig) {
    if (c.asyncKind === "deferred" || c.asyncKind === "deferred_effect") {
      return baseSig ? `${baseSig}, callOptions?: CallOptions` : `callOptions?: CallOptions`;
    }
    return baseSig;
  }

  function asyncPrefix(c) {
    return c.asyncKind === "deferred" || c.asyncKind === "deferred_effect" ? "async " : "";
  }

  // Emit resource handle classes
  for (const res of resources) {
    const rDoc = formatTsDoc(docs.items.get(res.name), docOpts);
    if (rDoc) lines.push(rDoc.trimEnd());
    lines.push(`export class ${res.name} {`);
    lines.push(`  readonly #cell: HandleCell;`);
    lines.push(`  private constructor(cell: HandleCell) { this.#cell = cell; }`);
    lines.push(`  /** @internal */`);
    lines.push(`  get _cell(): HandleCell { return this.#cell; }`);
    lines.push(`  /** @internal */`);
    lines.push(`  static _fromRaw(rt: WasmRuntime, slot: number, gen: number): ${res.name} {`);
    lines.push(`    return new ${res.name}({ rt, typeName: ${JSON.stringify(res.name)}, slot, gen });`);
    lines.push(`  }`);
    lines.push(`  dispose(): void {`);
    lines.push(`    this.#cell.rt.dropHandle(${JSON.stringify(res.dropWasmName)}, this.#cell);`);
    lines.push(`  }`);
    lines.push(`  [Symbol.dispose](): void {`);
    lines.push(`    this.dispose();`);
    lines.push(`  }`);

    for (const m of res.methods) {
      if (m.receiver === "none") continue; // static constructors live on module namespace
      const mDoc = formatTsDoc(docs.items.get(`${res.name}.${m.name}`), docOpts, "  ");
      if (mDoc) lines.push(mDoc.trimEnd());
      const userParams = m.params.slice(1);
      const argNames = ["self", ...userParams.map((p, i) => p.name || `arg${i}`)];
      const baseSig = userParams.map((p, i) => `${argNames[i + 1]}: ${tsTypeFor(p.type, nominalsById)}`).join(", ");
      lines.push(`  ${asyncPrefix(m)}${m.name}(${sigParamsWithOpts(m, baseSig)}): ${returnTypeFor(m)} {`);
      lines.push(...emitMethodBody(m, "    ", argNames, true));
      lines.push(`  }`);
    }
    lines.push(`}`);
    lines.push(``);
  }

  // Emit module instance class
  const moduleClassName = `${toPascalCase(path.basename(targetModule.path, ".silk"))}Module`;
  lines.push(`export class ${moduleClassName} {`);
  lines.push(`  readonly #rt: WasmRuntime;`);
  lines.push(`  private constructor(rt: WasmRuntime) { this.#rt = rt; }`);
  lines.push(`  static async instantiate(source: WasmSource, options?: InstantiateOptions): Promise<${moduleClassName}> {`);
  lines.push(`    const rt = await WasmRuntime.instantiate(source, options);`);
  lines.push(`    return new ${moduleClassName}(rt);`);
  lines.push(`  }`);
  lines.push(`  get instance(): WebAssembly.Instance { return this.#rt.instance; }`);
  lines.push(`  get memory(): WebAssembly.Memory { return this.#rt.memory; }`);
  lines.push(`  get exports(): WebAssembly.Exports { return this.#rt.exports; }`);
  lines.push(`  get isPoisoned(): boolean { return this.#rt.isPoisoned; }`);
  lines.push(`  get isDisposed(): boolean { return this.#rt.isDisposed; }`);
  lines.push(`  slabView(byteLength: number): Uint8Array { return this.#rt.slabView(byteLength); }`);
  if (model.tracingLive) {
    lines.push(`  currentTraceContext(): TraceContextData | null { return this.#rt.currentTraceContext(); }`);
  }
  lines.push(`  dispose(): void { this.#rt.dispose(); }`);
  lines.push(`  [Symbol.dispose](): void { this.#rt.dispose(); }`);

  for (const fn of functions) {
    const fDoc = formatTsDoc(docs.items.get(fn.name), docOpts, "  ");
    if (fDoc) lines.push(fDoc.trimEnd());
    const argNames = fn.params.map((p, i) => p.name || `arg${i}`);
    const baseSig = fn.params.map((p, i) => `${argNames[i]}: ${tsTypeFor(p.type, nominalsById)}`).join(", ");
    lines.push(`  ${asyncPrefix(fn)}${fn.name}(${sigParamsWithOpts(fn, baseSig)}): ${returnTypeFor(fn)} {`);
    lines.push(...emitMethodBody(fn, "    ", argNames, false));
    lines.push(`  }`);
  }

  for (const res of resources) {
    const statics = res.methods.filter((m) => m.receiver === "none");
    if (statics.length === 0) continue;
    lines.push(`  readonly ${res.name} = {`);
    for (const m of statics) {
      const mDoc = formatTsDoc(docs.items.get(`${res.name}.${m.name}`), docOpts, "    ");
      if (mDoc) lines.push(mDoc.trimEnd());
      const argNames = m.params.map((p, i) => p.name || `arg${i}`);
      const baseSig = m.params.map((p, i) => `${argNames[i]}: ${tsTypeFor(p.type, nominalsById)}`).join(", ");
      lines.push(`    ${m.name}: ${asyncPrefix(m)}(${sigParamsWithOpts(m, baseSig)}): ${returnTypeFor(m)} => {`);
      lines.push(...emitMethodBody(m, "      ", argNames, false));
      lines.push(`    },`);
    }
    lines.push(`  };`);
  }

  lines.push(`}`);
  lines.push(``);
  lines.push(`export function instantiate(source: WasmSource, options?: InstantiateOptions): Promise<${moduleClassName}> {`);
  lines.push(`  return ${moduleClassName}.instantiate(source, options);`);
  lines.push(`}`);
  lines.push(``);
  return lines.join("\n");
}

function generateEffectFacade(model, opts) {
  const { nominalsById, functions, resources, valueNominals, targetModule } = model;
  const docs = buildDocIndex(model.manifest, targetModule);
  const docOpts = {
    emitDocs: opts.emitDocs,
    includeSilkExamples: opts.includeSilkExamples,
    useThrowsTag: false,
  };

  const errorMap = new Map();
  for (const f of [...functions, ...resources.flatMap((r) => r.methods)]) {
    for (const e of f.errors) {
      if (!errorMap.has(e.id)) {
        errorMap.set(e.id, { ...e, nominal: nominalsById.get(e.id) ?? null });
      }
    }
  }

  const coreImports = [
    "ABI_HASH",
    "DisposedHandleError",
    "ForeignHandleError",
    "SilkAbiMismatchError",
    "SilkCancelledError",
    "SilkDefectError",
    "SilkDisposedInstanceError",
    "SilkTrapError",
    "SilkWasmError",
    "WasmRuntime",
  ];
  if ([...errorMap.values()].some((e) => !e.payloadFree)) {
    coreImports.push("BinaryReader");
  }
  const coreTypeImports = ["HandleCell", "InstantiateOptions", "WasmSource"];
  if (model.hasDeferred) coreTypeImports.push("DeferredResult");
  if (model.hasStream) coreTypeImports.push("RawHandle");
  if (model.tracingLive) coreTypeImports.push("HostTraceBackend", "TraceContextData");
  const reExportedValueNames = [];
  for (const nom of valueNominals) {
    if (errorMap.has(nom.id)) {
      const errEntry = errorMap.get(nom.id);
      if (!isUnitStruct(nom)) {
        coreImports.push(`decode_${sanitizeIdent(nom.name)}`);
      }
      if (!errEntry.payloadFree && nom.kind !== "struct") {
        coreTypeImports.push(`${nom.name} as ${nom.name}Data`);
      }
    } else {
      coreTypeImports.push(nom.name);
      reExportedValueNames.push(nom.name);
    }
  }

  const emittedSchemaIds = new Set();
  function effectSchemaFor(ty, inStructField = false) {
    switch (ty.kind) {
      case "unit":
        return "Schema.Void";
      case "primitive":
        if (ty.name === "bool") return "Schema.Boolean";
        if (BIGINT_PRIMITIVES.has(ty.name)) return "Schema.BigInt";
        return "Schema.Number";
      case "string":
        return "Schema.String";
      case "array":
        return `Schema.Array(${effectSchemaFor(ty.element, false)})`;
      case "nominal": {
        if (ty.id === STRING_ID) return "Schema.String";
        if (ty.id === BYTES_ID) return "Schema.Uint8Array";
        if (ty.id === OPTION_ID) {
          const inner = effectSchemaFor(ty.args[0], false);
          return inStructField ? `Schema.optional(${inner})` : `Schema.UndefinedOr(${inner})`;
        }
        if (ty.id === LIST_ID) {
          return `Schema.Array(${effectSchemaFor(ty.args[0], false)})`;
        }
        if (ty.id === BOX_ID) {
          return effectSchemaFor(ty.args[0], inStructField);
        }
        if (ty.id === DICT_ID) {
          return `Schema.Record(Schema.String, ${effectSchemaFor(ty.args[0], false)})`;
        }
        const nom = nominalsById.get(ty.id);
        if (!nom) return "Schema.Unknown";
        return emittedSchemaIds.has(nom.id)
          ? `${nom.name}Schema`
          : `Schema.suspend((): Schema.Codec<${nom.name}> => ${nom.name}Schema as Schema.Codec<${nom.name}>)`;
      }
      default:
        return "Schema.Unknown";
    }
  }

  const serviceName = `${toPascalCase(path.basename(targetModule.path, ".silk"))}Service`;
  const serviceId = opts.serviceId || `@silk/wasm/${serviceName}`;

  const effectValueImports = ["Context", "Effect", "Layer"];
  if (errorMap.size > 0) {
    effectValueImports.push("Data");
  }
  if (valueNominals.length > 0) {
    effectValueImports.push("Schema");
  }
  if (model.hasStream) {
    effectValueImports.push("Cause", "Stream");
  }
  if (model.tracingLive) {
    effectValueImports.push("Exit", "Option", "Tracer");
  }
  effectValueImports.sort();

  const lines = [];
  if (docs.moduleDoc) {
    lines.push(formatTsDoc(docs.moduleDoc, docOpts).trimEnd());
  }
  lines.push(`// Auto-generated Effect 4.x WASM bindings (silk.wasm.bindgen).`);
  lines.push(`// Do not edit by hand.`);
  lines.push(``);
  lines.push(`import { ${effectValueImports.join(", ")} } from "effect";`);
  lines.push(`import type { Scope } from "effect";`);
  lines.push(`import { ${coreImports.sort().join(", ")} } from "./_core.ts";`);
  lines.push(`import type { ${coreTypeImports.sort().join(", ")} } from "./_core.ts";`);
  lines.push(``);
  lines.push(`export {`);
  lines.push(`  ABI_HASH,`);
  lines.push(`  DisposedHandleError,`);
  lines.push(`  ForeignHandleError,`);
  lines.push(`  SilkAbiMismatchError,`);
  lines.push(`  SilkCancelledError,`);
  lines.push(`  SilkDefectError,`);
  lines.push(`  SilkDisposedInstanceError,`);
  lines.push(`  SilkTrapError,`);
  lines.push(`  SilkWasmError,`);
  lines.push(`};`);
  lines.push(`export type { InstantiateOptions, WasmSource${reExportedValueNames.length > 0 ? ", " + reExportedValueNames.join(", ") : ""} };`);
  lines.push(``);

  if (model.tracingLive) {
    lines.push(`function nowNanos(): bigint {`);
    lines.push(`  return BigInt(Math.round(performance.now() * 1_000_000));`);
    lines.push(`}`);
    lines.push(``);
    lines.push(`const EFFECT_TRACER_BACKENDS = new WeakMap<Tracer.Tracer, HostTraceBackend>();`);
    lines.push(``);
    lines.push(`function makeEffectTraceBackend(tracer: Tracer.Tracer): HostTraceBackend {`);
    lines.push(`  return {`);
    lines.push(`    startSpan(name, kind, parent, sampled) {`);
    lines.push(`      const parentOpt: Option.Option<Tracer.AnySpan> = parent`);
    lines.push(`        ? Option.some(`);
    lines.push(`            parent.existingSpan`);
    lines.push(`              ? (parent.existingSpan as Tracer.AnySpan)`);
    lines.push(`              : Tracer.externalSpan({ traceId: parent.traceId, spanId: parent.spanId, sampled: parent.sampled }),`);
    lines.push(`          )`);
    lines.push(`        : Option.none();`);
    lines.push(`      const span = tracer.span({`);
    lines.push(`        name,`);
    lines.push(`        parent: parentOpt,`);
    lines.push(`        annotations: Context.empty(),`);
    lines.push(`        links: [],`);
    lines.push(`        startTime: nowNanos(),`);
    lines.push(`        kind,`);
    lines.push(`        root: parent === null,`);
    lines.push(`        sampled,`);
    lines.push(`      });`);
    lines.push(`      return {`);
    lines.push(`        traceId: span.traceId,`);
    lines.push(`        spanId: span.spanId,`);
    lines.push(`        sampled: span.sampled,`);
    lines.push(`        raw: span,`);
    lines.push(`        attribute(k, v) { span.attribute(k, v); },`);
    lines.push(`        event(n, attrs) { span.event(n, nowNanos(), attrs); },`);
    lines.push(`        link(traceId, spanId, isSampled) {`);
    lines.push(`          span.addLinks([{ span: Tracer.externalSpan({ traceId, spanId, sampled: isSampled }), attributes: {} }]);`);
    lines.push(`        },`);
    lines.push(`        end(failedMsg, cancelled) {`);
    lines.push(`          const exit = cancelled`);
    lines.push(`            ? Exit.interrupt()`);
    lines.push(`            : failedMsg !== null`);
    lines.push(`              ? Exit.fail(new SilkWasmError(failedMsg))`);
    lines.push(`              : Exit.void;`);
    lines.push(`          span.end(nowNanos(), exit);`);
    lines.push(`        },`);
    lines.push(`      };`);
    lines.push(`    },`);
    lines.push(`  };`);
    lines.push(`}`);
    lines.push(``);
    lines.push(`function getEffectTraceBackend(tracer: Tracer.Tracer): HostTraceBackend {`);
    lines.push(`  let backend = EFFECT_TRACER_BACKENDS.get(tracer);`);
    lines.push(`  if (backend === undefined) {`);
    lines.push(`    backend = makeEffectTraceBackend(tracer);`);
    lines.push(`    EFFECT_TRACER_BACKENDS.set(tracer, backend);`);
    lines.push(`  }`);
    lines.push(`  return backend;`);
    lines.push(`}`);
    lines.push(``);
    lines.push(`function readEffectParent(s: Tracer.AnySpan | undefined): (TraceContextData & { readonly existingSpan?: unknown }) | null {`);
    lines.push(`  if (s === undefined) return null;`);
    lines.push(`  return { traceId: s.traceId, spanId: s.spanId, sampled: s.sampled, existingSpan: s };`);
    lines.push(`}`);
    lines.push(``);
    lines.push(`function withLiveTrace<A, E, R>(`);
    lines.push(`  fn: (`);
    lines.push(`    backend: HostTraceBackend | null,`);
    lines.push(`    parent: (TraceContextData & { readonly existingSpan?: unknown }) | null,`);
    lines.push(`  ) => Effect.Effect<A, E, R>,`);
    lines.push(`): Effect.Effect<A, E, R> {`);
    lines.push(`  return Effect.flatMap(Effect.context(), (ctx) => {`);
    lines.push(`    const tr = Context.getOrUndefined(ctx, Tracer.Tracer);`);
    lines.push(`    const parent = Context.getOrUndefined(ctx, Tracer.ParentSpan);`);
    lines.push(`    if (tr !== undefined) {`);
    lines.push(`      return fn(getEffectTraceBackend(tr), readEffectParent(parent));`);
    lines.push(`    }`);
    lines.push(`    if (parent !== undefined) {`);
    lines.push(`      return Effect.flatMap(Effect.tracer, (fallbackTr) =>`);
    lines.push(`        fn(getEffectTraceBackend(fallbackTr), readEffectParent(parent)),`);
    lines.push(`      );`);
    lines.push(`    }`);
    lines.push(`    return fn(null, null);`);
    lines.push(`  });`);
    lines.push(`}`);
    lines.push(``);
  }

  // Emit convenience Effect Schema definitions for value types (never used on the JS<->WASM wire).
  for (const nom of valueNominals) {
    if (nom.kind === "enum") {
      const lits = (nom.cases ?? []).map((c) => JSON.stringify(c.name)).join(", ");
      lines.push(`export const ${nom.name}Schema = Schema.Literals([${lits}]);`);
    } else if (nom.kind === "struct") {
      const fields = (nom.fields ?? []).map((f) => `  ${f.name}: ${effectSchemaFor(f.type, true)},`);
      lines.push(`export const ${nom.name}Schema = Schema.Struct({\n${fields.join("\n")}\n});`);
    } else if (nom.kind === "union") {
      if (!isPayloadBearingUnion(nom)) {
        const lits = (nom.variants ?? []).map((v) => JSON.stringify(v.name)).join(", ");
        lines.push(`export const ${nom.name}Schema = Schema.Literals([${lits}]);`);
      } else {
        const members = (nom.variants ?? []).map((v) => {
          const fs = [`_tag: Schema.Literal(${JSON.stringify(v.name)})`, ...(v.fields ?? []).map((f) => `${f.name}: ${effectSchemaFor(f.type, true)}`)];
          return `  Schema.Struct({ ${fs.join(", ")} })`;
        });
        lines.push(`export const ${nom.name}Schema = Schema.Union([\n${members.join(",\n")}\n]);`);
      }
    }
    emittedSchemaIds.add(nom.id);
  }
  if (valueNominals.length > 0) lines.push(``);

  // Emit Data.TaggedError classes for every declared Silk error!
  for (const err of errorMap.values()) {
    const doc = formatTsDoc(docs.items.get(err.name), docOpts);
    if (doc) lines.push(doc.trimEnd());
    if (err.payloadFree) {
      lines.push(`export class ${err.name} extends Data.TaggedError(${JSON.stringify(err.name)})<{}> {}`);
    } else if (err.nominal?.kind === "struct") {
      const fields = (err.nominal.fields ?? []).map((f) => {
        const isOpt = f.type.kind === "nominal" && f.type.id === OPTION_ID;
        if (isOpt) {
          return `  readonly ${f.name}?: ${tsTypeFor(f.type.args[0], nominalsById)} | undefined;`;
        }
        return `  readonly ${f.name}: ${tsTypeFor(f.type, nominalsById)};`;
      });
      lines.push(`export class ${err.name} extends Data.TaggedError(${JSON.stringify(err.name)})<{\n${fields.join("\n")}\n}> {}`);
    } else {
      lines.push(`export class ${err.name} extends Data.TaggedError(${JSON.stringify(err.name)})<{ readonly value: ${err.name}Data }> {}`);
    }
    lines.push(``);
  }

  function decodeEffectErrorExpr(e, payloadVar = "res.payload") {
    if (e.payloadFree) return `new ${e.name}()`;
    const nom = nominalsById.get(e.id);
    if (nom?.kind === "struct") {
      return `(() => { const r = new BinaryReader(${payloadVar}); const v = decode_${sanitizeIdent(e.name)}(r); r.finish(); return new ${e.name}(v); })()`;
    }
    return `(() => { const r = new BinaryReader(${payloadVar}); const v = decode_${sanitizeIdent(e.name)}(r); r.finish(); return new ${e.name}({ value: v }); })()`;
  }

  function effectHandleName(resName) {
    return `${resName}Handle`;
  }

  function effectReturnType(c) {
    const okTy = tsTypeFor(c.ret.type, nominalsById, effectHandleName);
    const errUnion = c.errors.length > 0 ? c.errors.map((e) => e.name).join(" | ") : "never";
    if (c.asyncKind === "stream") {
      return `Stream.Stream<${okTy}, ${errUnion}>`;
    }
    if (c.ret.lane === "resource_handle") {
      return `Effect.Effect<${okTy}, ${errUnion}, Scope.Scope>`;
    }
    return `Effect.Effect<${okTy}, ${errUnion}>`;
  }

  // Emit resource handle interfaces + wrap helpers
  for (const res of resources) {
    const hName = effectHandleName(res.name);
    const rDoc = formatTsDoc(docs.items.get(res.name), docOpts);
    if (rDoc) lines.push(rDoc.trimEnd());
    lines.push(`export interface ${hName} {`);
    lines.push(`  /** @internal */`);
    lines.push(`  readonly _cell: HandleCell;`);
    for (const m of res.methods) {
      if (m.receiver === "none") continue;
      const mDoc = formatTsDoc(docs.items.get(`${res.name}.${m.name}`), docOpts, "  ");
      if (mDoc) lines.push(mDoc.trimEnd());
      const userParams = m.params.slice(1);
      const sigParams = userParams.map((p, i) => `${p.name || `arg${i}`}: ${tsTypeFor(p.type, nominalsById, effectHandleName)}`).join(", ");
      lines.push(`  readonly ${m.name}: (${sigParams}) => ${effectReturnType(m)};`);
    }
    lines.push(`}`);
    lines.push(``);

    lines.push(`function wrap${res.name}(__rt: WasmRuntime, __slot: number, __gen: number): ${hName} {`);
    lines.push(`  const __cell: HandleCell = { rt: __rt, typeName: ${JSON.stringify(res.name)}, slot: __slot, gen: __gen };`);
    lines.push(`  return {`);
    lines.push(`    _cell: __cell,`);
    for (const m of res.methods) {
      if (m.receiver === "none") continue;
      const userParams = m.params.slice(1);
      const argNames = ["self", ...userParams.map((p, i) => p.name || `arg${i}`)];
      const sigParams = userParams.map((p, i) => `${argNames[i + 1]}: ${tsTypeFor(p.type, nominalsById, effectHandleName)}`).join(", ");
      lines.push(`    ${m.name}: (${sigParams}): ${effectReturnType(m)} => ${emitEffectCallExpr(m, "__rt", argNames, "__cell")},`);
    }
    lines.push(`  };`);
    lines.push(`}`);
    lines.push(``);
  }

  function emitEffectCallExpr(c, rtVar, argNames, selfCellVar) {
    const baseId = c.ownerName
      ? `${sanitizeIdent(c.ownerName)}_${sanitizeIdent(c.name)}`
      : sanitizeIdent(c.name);
    const callArgs = [];
    for (let i = 0; i < c.params.length; i++) {
      const p = c.params[i];
      if (selfCellVar && i === 0 && c.receiver !== "none") {
        callArgs.push(selfCellVar);
      } else if (p.lane === "resource_handle") {
        callArgs.push(`${argNames[i]}._cell`);
      } else {
        callArgs.push(argNames[i]);
      }
    }

    const okTy = tsTypeFor(c.ret.type, nominalsById, effectHandleName);
    const errUnion = c.errors.length > 0 ? c.errors.map((e) => e.name).join(" | ") : "never";

    const wrapTraced = (innerExpr) => {
      if (!model.tracingLive) return innerExpr;
      return `withLiveTrace((__tb, __tp) => ${innerExpr})`;
    };
    const invokeCall = (callExpr) => {
      if (!model.tracingLive) return callExpr;
      return `${rtVar}.withTraceContext(__tb, __tp, () => ${callExpr})`;
    };

    // Deferred async Effect with cooperative interruption cancellation
    if (c.asyncKind === "deferred" || c.asyncKind === "deferred_effect") {
      const rawOkTy = c.ret.lane === "resource_handle" ? "RawHandle" : tsTypeFor(c.ret.type, nominalsById);
      const switchArms = c.errors
        .map((e) => `case ${e.tag}: resume(Effect.fail(${decodeEffectErrorExpr(e, "res.payload")})); return;`)
        .join(" ");
      const okExpr =
        c.ret.lane === "resource_handle"
          ? `wrap${c.ret.resourceName}(${rtVar}, res.value.slot, res.value.gen)`
          : `res.value`;
      const cbEffect = [
        `Effect.callback<${okTy}, ${errUnion}>((resume) => {`,
        `      try {`,
        `        const started = ${invokeCall(`${rtVar}.start_${baseId}(${callArgs.join(", ")})`)};`,
        `        const finish = (res: DeferredResult<${rawOkTy}>): void => {`,
        `          if (!res.ok) { switch (res.tag) { ${switchArms} default: resume(Effect.die(new SilkDefectError("unknown error tag: " + String(res.tag)))); return; } }`,
        `          resume(Effect.succeed(${okExpr}));`,
        `        };`,
        `        if (started.immediate) { finish(started.result); return; }`,
        `        started.promise.then(finish, (err) => resume(Effect.die(err)));`,
        `        return Effect.sync(() => { ${rtVar}.cancelDeferred(started.slot, started.gen); });`,
        `      } catch (err) {`,
        `        resume(Effect.die(err));`,
        `        return;`,
        `      }`,
        `    })`,
      ].join("\n");
      const rawEffect = wrapTraced(cbEffect);
      if (c.ret.lane === "resource_handle") {
        const resObj = resources.find((r) => r.id === c.ret.resourceId);
        return `Effect.acquireRelease(${rawEffect}, (h) => Effect.sync(() => ${rtVar}.dropHandle(${JSON.stringify(resObj.dropWasmName)}, h._cell)))`;
      }
      return rawEffect;
    }

    // Backpressured pull-driven Effect Stream (zero Scope in R via Stream.scoped)
    if (c.asyncKind === "stream") {
      const fErrs = c.factoryErrors ?? [];
      const sErrs = c.streamErrors ?? [];
      const fErrUnion = fErrs.length > 0 ? fErrs.map((e) => e.name).join(" | ") : "never";
      const sErrUnion = sErrs.length > 0 ? sErrs.map((e) => e.name).join(" | ") : "never";
      const pullErrUnion = sErrUnion === "never" ? "Cause.Done<void>" : `${sErrUnion} | Cause.Done<void>`;
      const fSwitch = fErrs
        .map((e) => `case ${e.tag}: return Effect.fail(${decodeEffectErrorExpr(e, "opened.payload")});`)
        .join(" ");
      const sSwitch = sErrs
        .map((e) => `case ${e.tag}: resume(Effect.fail(${decodeEffectErrorExpr(e, "chunk.payload")})); return;`)
        .join(" ");
      const openSuspend = [
        `Effect.suspend((): Effect.Effect<RawHandle, ${fErrUnion}> => {`,
        `              const opened = ${invokeCall(`${rtVar}.open_${baseId}(${callArgs.join(", ")})`)};`,
        `              if (!opened.ok) { switch (opened.tag) { ${fSwitch} default: return Effect.die(new SilkDefectError("unknown error tag: " + String(opened.tag))); } }`,
        `              return Effect.succeed(opened.value);`,
        `            })`,
      ].join("\n");
      return [
        `Stream.scoped(`,
        `      Stream.fromPull(`,
        `        Effect.map(`,
        `          Effect.acquireRelease(`,
        `            ${wrapTraced(openSuspend)},`,
        `            (h) => Effect.sync(() => ${rtVar}.dropStream(h.slot, h.gen)),`,
        `          ),`,
        `          (h): Effect.Effect<readonly [${okTy}, ...${okTy}[]], ${pullErrUnion}> =>`,
        `            Effect.callback<readonly [${okTy}, ...${okTy}[]], ${pullErrUnion}>((resume) => {`,
        `              ${rtVar}.pull_${baseId}(h.slot, h.gen, 16).then(`,
        `                (chunk) => {`,
        `                  if (chunk.kind === "end") { resume(Cause.done()); return; }`,
        `                  if (chunk.kind === "error") {`,
        `                    switch (chunk.tag) { ${sSwitch} default: resume(Effect.die(new SilkDefectError("unknown error tag: " + String(chunk.tag)))); return; }`,
        `                  }`,
        `                  if (chunk.items.length === 0) { resume(Cause.done()); return; }`,
        `                  resume(Effect.succeed(chunk.items as unknown as readonly [${okTy}, ...${okTy}[]]));`,
        `                },`,
        `                (err) => resume(Effect.die(err)),`,
        `              );`,
        `            }),`,
        `        ),`,
        `      ),`,
        `    )`,
      ].join("\n");
    }

    // Synchronous Effect
    const runtimeCall = `call_${baseId}`;
    if (!c.usesResultHeader) {
      return wrapTraced(`Effect.sync(() => ${invokeCall(`${rtVar}.${runtimeCall}(${callArgs.join(", ")})`)})`);
    }

    const switchArms = c.errors
      .map((e) => `case ${e.tag}: return Effect.fail(${decodeEffectErrorExpr(e, "res.payload")});`)
      .join(" ");

    const rawEffect = wrapTraced(
      [
        `Effect.suspend((): Effect.Effect<${okTy}, ${errUnion}> => {`,
        `      const res = ${invokeCall(`${rtVar}.${runtimeCall}(${callArgs.join(", ")})`)};`,
        `      if (!res.ok) { switch (res.tag) { ${switchArms} default: return Effect.die(new SilkDefectError("unknown error tag: " + String(res.tag))); } }`,
        c.ret.lane === "resource_handle"
          ? `      return Effect.succeed(wrap${c.ret.resourceName}(${rtVar}, res.value.slot, res.value.gen));`
          : `      return Effect.succeed(res.value);`,
        `    })`,
      ].join("\n"),
    );

    if (c.ret.lane === "resource_handle") {
      const resObj = resources.find((r) => r.id === c.ret.resourceId);
      return `Effect.acquireRelease(${rawEffect}, (h) => Effect.sync(() => ${rtVar}.dropHandle(${JSON.stringify(resObj.dropWasmName)}, h._cell)))`;
    }
    return rawEffect;
  }

  // Emit Service shape + Context.Service + scoped make + Layer.effect
  lines.push(`export interface ${serviceName}Shape {`);
  lines.push(`  readonly instance: WebAssembly.Instance;`);
  lines.push(`  readonly memory: WebAssembly.Memory;`);
  lines.push(`  readonly exports: WebAssembly.Exports;`);
  lines.push(`  readonly isPoisoned: Effect.Effect<boolean>;`);
  lines.push(`  readonly dispose: Effect.Effect<void>;`);
  lines.push(`  readonly slabView: (byteLength: number) => Uint8Array;`);
  if (model.tracingLive) {
    lines.push(`  readonly getCurrentExternalSpan: () => Tracer.ExternalSpan | undefined;`);
    lines.push(`  readonly currentExternalSpan: Effect.Effect<Option.Option<Tracer.ExternalSpan>>;`);
  }
  for (const fn of functions) {
    const fDoc = formatTsDoc(docs.items.get(fn.name), docOpts, "  ");
    if (fDoc) lines.push(fDoc.trimEnd());
    const sigParams = fn.params.map((p, i) => `${p.name || `arg${i}`}: ${tsTypeFor(p.type, nominalsById, effectHandleName)}`).join(", ");
    lines.push(`  readonly ${fn.name}: (${sigParams}) => ${effectReturnType(fn)};`);
  }
  for (const res of resources) {
    const statics = res.methods.filter((m) => m.receiver === "none");
    if (statics.length === 0) continue;
    lines.push(`  readonly ${res.name}: {`);
    for (const m of statics) {
      const mDoc = formatTsDoc(docs.items.get(`${res.name}.${m.name}`), docOpts, "    ");
      if (mDoc) lines.push(mDoc.trimEnd());
      const sigParams = m.params.map((p, i) => `${p.name || `arg${i}`}: ${tsTypeFor(p.type, nominalsById, effectHandleName)}`).join(", ");
      lines.push(`    readonly ${m.name}: (${sigParams}) => ${effectReturnType(m)};`);
    }
    lines.push(`  };`);
  }
  lines.push(`}`);
  lines.push(``);

  lines.push(`export class ${serviceName} extends Context.Service<${serviceName}, ${serviceName}Shape>()(${JSON.stringify(serviceId)}) {`);
  lines.push(`  static make(source: WasmSource, options?: InstantiateOptions): Effect.Effect<${serviceName}Shape, SilkWasmError, Scope.Scope> {`);
  lines.push(`    return Effect.map(`);
  lines.push(`      Effect.acquireRelease(`);
  lines.push(`        Effect.tryPromise({`);
  lines.push(`          try: () => WasmRuntime.instantiate(source, options),`);
  lines.push(`          catch: (cause) => (cause instanceof SilkWasmError ? cause : new SilkDefectError("WASM instantiation failed", { cause })),`);
  lines.push(`        }),`);
  lines.push(`        (rt) => Effect.sync(() => rt.dispose()),`);
  lines.push(`      ),`);
  lines.push(`      (rt): ${serviceName}Shape => ({`);
  lines.push(`        instance: rt.instance,`);
  lines.push(`        memory: rt.memory,`);
  lines.push(`        exports: rt.exports,`);
  lines.push(`        isPoisoned: Effect.sync(() => rt.isPoisoned),`);
  lines.push(`        dispose: Effect.sync(() => rt.dispose()),`);
  lines.push(`        slabView: (byteLength: number) => rt.slabView(byteLength),`);
  if (model.tracingLive) {
    lines.push(`        getCurrentExternalSpan: () => {`);
    lines.push(`          const ctx = rt.currentTraceContext();`);
    lines.push(`          return ctx ? Tracer.externalSpan({ traceId: ctx.traceId, spanId: ctx.spanId, sampled: ctx.sampled }) : undefined;`);
    lines.push(`        },`);
    lines.push(`        currentExternalSpan: Effect.sync(() => {`);
    lines.push(`          const ctx = rt.currentTraceContext();`);
    lines.push(`          return ctx ? Option.some(Tracer.externalSpan({ traceId: ctx.traceId, spanId: ctx.spanId, sampled: ctx.sampled })) : Option.none();`);
    lines.push(`        }),`);
  }
  for (const fn of functions) {
    const argNames = fn.params.map((p, i) => p.name || `arg${i}`);
    const sigParams = fn.params.map((p, i) => `${argNames[i]}: ${tsTypeFor(p.type, nominalsById, effectHandleName)}`).join(", ");
    lines.push(`        ${fn.name}: (${sigParams}) => ${emitEffectCallExpr(fn, "rt", argNames, null)},`);
  }
  for (const res of resources) {
    const statics = res.methods.filter((m) => m.receiver === "none");
    if (statics.length === 0) continue;
    lines.push(`        ${res.name}: {`);
    for (const m of statics) {
      const argNames = m.params.map((p, i) => p.name || `arg${i}`);
      const sigParams = m.params.map((p, i) => `${argNames[i]}: ${tsTypeFor(p.type, nominalsById, effectHandleName)}`).join(", ");
      lines.push(`          ${m.name}: (${sigParams}) => ${emitEffectCallExpr(m, "rt", argNames, null)},`);
    }
    lines.push(`        },`);
  }
  lines.push(`      }),`);
  lines.push(`    );`);
  lines.push(`  }`);
  lines.push(``);
  lines.push(`  static layer(source: WasmSource, options?: InstantiateOptions): Layer.Layer<${serviceName}, SilkWasmError> {`);
  lines.push(`    return Layer.effect(${serviceName}, ${serviceName}.make(source, options));`);
  lines.push(`  }`);
  lines.push(`}`);
  lines.push(``);

  return lines.join("\n");
}

// ============================================================================
// Main CLI Entry
// ============================================================================

function writeFileEnsureDir(filePath, content) {
  fs.mkdirSync(path.dirname(filePath), { recursive: true });
  fs.writeFileSync(filePath, content, "utf8");
}

function main() {
  const { subcommand, flags } = parseArgs(process.argv.slice(2));
  const ifacePath = flags["interface"];
  if (!ifacePath) fail("missing --interface <path>");
  const raw = fs.readFileSync(ifacePath, "utf8");
  const manifest = JSON.parse(raw);

  const exportModule = flags["export-module"] ?? "";
  const tracing = flags["tracing"] ?? "off";
  if (tracing !== "off" && tracing !== "live") {
    fail(`invalid --tracing '${tracing}' (expected 'off' or 'live')`);
  }

  const model = analyzeInterface(manifest, exportModule, tracing);

  if (subcommand === "glue") {
    const abiOut = flags["abi-out"];
    const glueOut = flags["glue-out"];
    if (!abiOut || !glueOut) fail("glue requires --abi-out and --glue-out");
    writeFileEnsureDir(abiOut, JSON.stringify({ abiHash: model.abiHash.toString(), ...model.semanticAbi }, null, 2) + "\n");
    writeFileEnsureDir(glueOut, generateSilkGlue(model));
    return;
  }

  // subcommand === "ts"
  const mode = flags["mode"] ?? "both";
  const errorStyle = flags["error-style"] ?? "throw";
  const serviceId = flags["service-id"] ?? "";
  const emitDocs = (flags["emit-docs"] ?? "true") !== "false";
  const includeSilkExamples = (flags["include-silk-examples"] ?? "false") === "true";
  const coreOut = flags["core-out"];
  const indexOut = flags["index-out"];
  const effectOut = flags["effect-out"];

  if (!coreOut || !indexOut) fail("ts requires --core-out and --index-out");
  if (mode !== "ts" && mode !== "effect" && mode !== "both") {
    fail(`invalid --mode '${mode}' (expected 'ts', 'effect', or 'both')`);
  }
  if (errorStyle !== "throw" && errorStyle !== "result") {
    fail(`invalid --error-style '${errorStyle}' (expected 'throw' or 'result')`);
  }

  const tsOpts = { mode, errorStyle, serviceId, emitDocs, includeSilkExamples };
  writeFileEnsureDir(coreOut, generateCoreTs(model));

  if (mode === "ts") {
    writeFileEnsureDir(indexOut, generatePlainTsFacade(model, tsOpts));
  } else if (mode === "effect") {
    writeFileEnsureDir(indexOut, generateEffectFacade(model, tsOpts));
  } else {
    if (!effectOut) fail("ts with --mode both requires --effect-out");
    writeFileEnsureDir(indexOut, generatePlainTsFacade(model, tsOpts));
    writeFileEnsureDir(effectOut, generateEffectFacade(model, tsOpts));
  }
}

main();
