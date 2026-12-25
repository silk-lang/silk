// Services as Context.Service classes, Layer.effect, Effect.fn("name"), tagged errors, layer composition.
import { Context, Effect, Layer, Option, Ref, Schema } from "effect"

export class ProductNotFound extends Schema.TaggedError<ProductNotFound>()("ProductNotFound", {
  sku: Schema.String
}) {}

export class OutOfStock extends Schema.TaggedError<OutOfStock>()("OutOfStock", {
  sku: Schema.String,
  requested: Schema.Int,
  available: Schema.Int
}) {}

export class PaymentDeclined extends Schema.TaggedError<PaymentDeclined>()("PaymentDeclined", {
  amount: Schema.Int
}) {}

interface Product {
  readonly sku: string
  readonly price: number
  readonly stock: number
}

interface Line {
  readonly sku: string
  readonly quantity: number
}

export class Inventory extends Context.Service<Inventory, {
  find(sku: string): Effect.Effect<Product, ProductNotFound>
  reserve(sku: string, quantity: number): Effect.Effect<number, ProductNotFound | OutOfStock>
  readonly snapshot: Effect.Effect<ReadonlyArray<Product>>
}>()("shop/Inventory") {
  static readonly layer = (seed: ReadonlyArray<Product>) =>
    Layer.effect(
      Inventory,
      Effect.gen(function*() {
        const state = yield* Ref.make(new Map(seed.map((p) => [p.sku, p] as const)))

        const find = Effect.fn("Inventory.find")(function*(sku: string) {
          const products = yield* Ref.get(state)
          const product = products.get(sku)
          if (product === undefined) {
            return yield* new ProductNotFound({ sku })
          }
          return product
        })

        const reserve = Effect.fn("Inventory.reserve")(function*(sku: string, quantity: number) {
          const product = yield* find(sku)
          if (product.stock < quantity) {
            return yield* new OutOfStock({ sku, requested: quantity, available: product.stock })
          }
          yield* Ref.update(state, (m) => new Map(m).set(sku, { ...product, stock: product.stock - quantity }))
          return product.price * quantity
        })

        return Inventory.of({
          find,
          reserve,
          snapshot: Ref.get(state).pipe(Effect.map((m) => [...m.values()]))
        })
      })
    )
}

export class Payments extends Context.Service<Payments, {
  charge(amount: number): Effect.Effect<string, PaymentDeclined>
}>()("shop/Payments") {
  static readonly layer = Layer.sync(Payments, () => {
    let next = 1
    return Payments.of({
      charge: (amount) =>
        amount > 500
          ? Effect.fail(new PaymentDeclined({ amount }))
          : Effect.sync(() => `pay_${next++}`)
    })
  })
}

export class Orders extends Context.Service<Orders, {
  place(lines: ReadonlyArray<Line>, coupon?: string): Effect.Effect<
    { readonly id: string; readonly total: number },
    ProductNotFound | OutOfStock | PaymentDeclined
  >
}>()("shop/Orders") {
  static readonly layerNoDeps = Layer.effect(
    Orders,
    Effect.gen(function*() {
      const inventory = yield* Inventory
      const payments = yield* Payments
      const coupons: Record<string, number> = { HALF: 0.5 }

      const place = Effect.fn("Orders.place")(function*(lines: ReadonlyArray<Line>, coupon?: string) {
        let total = 0
        for (const { quantity, sku } of lines) {
          total += yield* inventory.reserve(sku, quantity)
        }
        const factor = Option.fromUndefinedOr(coupon).pipe(
          Option.flatMap((c) => Option.fromUndefinedOr(coupons[c])),
          Option.getOrElse(() => 1)
        )
        const amount = Math.round(total * factor)
        const id = yield* payments.charge(amount)
        return { id, total: amount }
      })

      return { place }
    })
  )

  static readonly layer = this.layerNoDeps.pipe(
    Layer.provide(Payments.layer),
    Layer.provideMerge(Inventory.layer([
      { sku: "apple", price: 3, stock: 10 },
      { sku: "pear", price: 5, stock: 2 },
      { sku: "gold", price: 1000, stock: 1 }
    ]))
  )
}

const attempt = (label: string, lines: ReadonlyArray<Line>, coupon?: string) =>
  Effect.gen(function*() {
    const orders = yield* Orders
    const order = yield* orders.place(lines, coupon)
    return `${label}: ok ${order.id} total=${order.total}`
  }).pipe(
    Effect.catchTag("ProductNotFound", (e) => Effect.succeed(`${label}: no such product ${e.sku}`)),
    Effect.catchTag(["OutOfStock"], (e) => Effect.succeed(`${label}: ${e.sku} ${e.available}/${e.requested}`)),
    Effect.catchTags({
      PaymentDeclined: (e) => Effect.succeed(`${label}: declined ${e.amount}`)
    })
  )

const program = Effect.gen(function*() {
  const inventory = yield* Inventory
  const lines = [
    yield* attempt("a", [{ sku: "apple", quantity: 2 }, { sku: "pear", quantity: 1 }]),
    yield* attempt("b", [{ sku: "apple", quantity: 4 }], "HALF"),
    yield* attempt("c", [{ sku: "kiwi", quantity: 1 }]),
    yield* attempt("d", [{ sku: "pear", quantity: 5 }]),
    yield* attempt("e", [{ sku: "gold", quantity: 1 }], "NOPE")
  ]
  for (const line of lines) console.log(line)
  const left = yield* inventory.snapshot
  console.log(left.map((p) => `${p.sku}=${p.stock}`).join(" "))
})

await Effect.runPromise(program.pipe(Effect.provide(Orders.layer)))
