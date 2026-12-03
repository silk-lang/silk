---
bump: patch
---

Allow `Reflect.typeId`, `Reflect.typeName`, `Reflect.declarationName`, `Reflect.typeOf`, `Reflect.typeKind`, `Reflect.typeDoc`, and `Reflect.privateField` on concrete nominal types whose fields contain `&any I`, while keeping structural field/variant reflection and direct reflection on erased types rejected with `SEM0262`.
