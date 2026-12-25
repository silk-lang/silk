// Module-level Schema definitions, classes, brands, transformations, unions; decoding inside functions.
import { Effect, Option, Schema, SchemaTransformation } from "effect"

export const UserId = Schema.Int.pipe(Schema.brand("UserId"))
export type UserId = typeof UserId.Type

export const Email = Schema.String.check(Schema.isPattern(/^[^@\s]+@[^@\s]+$/))
const CsvTags = Schema.String.pipe(
  Schema.decodeTo(
    Schema.Array(Schema.String),
    SchemaTransformation.transform({
      decode: (s): ReadonlyArray<string> => s.split(",").filter((t) => t.length > 0),
      encode: (tags) => tags.join(",")
    })
  )
)

export class User extends Schema.Class<User>("domain/User")({
  id: UserId,
  name: Schema.NonEmptyString,
  email: Email,
  age: Schema.optionalKey(Schema.Int),
  nickname: Schema.NullOr(Schema.String),
  tags: CsvTags
}) {
  get label() {
    return `${this.name}<${this.email}>`
  }
  withName(name: string): User {
    return new User({ ...this, name })
  }
}

const Circle = Schema.TaggedStruct("Circle", { radius: Schema.Finite })
const Rect = Schema.TaggedStruct("Rect", { width: Schema.Finite, height: Schema.Finite })
const Shape = Schema.Union([Circle, Rect])
type Shape = typeof Shape.Type

interface Tree {
  readonly value: number
  readonly children: ReadonlyArray<Tree>
}
const Tree = Schema.Struct({
  value: Schema.Finite,
  children: Schema.Array(Schema.suspend((): Schema.Codec<Tree> => Tree))
})

export class InvalidPayload extends Schema.TaggedError<InvalidPayload>()("InvalidPayload", {
  source: Schema.String,
  message: Schema.String
}) {}

const decodeUser = Schema.decodeUnknownEffect(User)
const encodeUser = Schema.encodeEffect(User)
const Payload = Schema.fromJsonString(Schema.Struct({ shapes: Schema.Array(Shape), trace: Schema.optional(Schema.Boolean) }))

const parseUser = Effect.fn("parseUser")((source: string, input: unknown) =>
  decodeUser(input).pipe(
    Effect.mapError((error) => new InvalidPayload({ source, message: error.message }))
  )
)

const area = (shape: Shape): number => {
  switch (shape._tag) {
    case "Circle":
      return Math.round(Math.PI * shape.radius ** 2)
    case "Rect":
      return shape.width * shape.height
  }
}

const totalArea = Effect.fnUntraced(function*(json: string) {
  const { shapes, trace = false } = yield* Schema.decodeUnknownEffect(Payload)(json)
  let total = 0
  for (const shape of shapes) total += area(shape)
  return { total, trace }
})

const sum = (tree: Tree): number => tree.children.reduce((acc, child) => acc + sum(child), tree.value)

const good = { id: 1, name: "Ada", email: "ada@acme.dev", nickname: null, tags: "math,code" }
const program = Effect.gen(function*() {
  const ada = yield* parseUser("good", { ...good, extra: true })
  console.log(ada instanceof User, ada.label, ada.tags.join("|"), "age" in ada, ada.withName("Lin").label)
  console.log(JSON.stringify(yield* encodeUser(ada)))
  for (
    const [source, input] of [
      ["missing", { id: 1 }],
      ["bad-id", { ...good, id: 1.5 }],
      ["bad-email", { ...good, email: "nope" }],
      ["not-object", 42]
    ] as const
  ) {
    const message = yield* parseUser(source, input).pipe(
      Effect.map(() => "unexpected"),
      Effect.catchTag("InvalidPayload", (e) => Effect.succeed(`${e.source}: ${e.message.replace(/\s+/g, " ")}`))
    )
    console.log(message)
  }
  console.log(JSON.stringify(yield* totalArea(`{"shapes":[{"_tag":"Circle","radius":2},{"_tag":"Rect","width":3,"height":4}]}`)))
  console.log((yield* Effect.exit(totalArea(`{"shapes":[{"_tag":"Hex"}]}`)))._tag)
  const tree = yield* Schema.decodeUnknownEffect(Tree)({ value: 1, children: [{ value: 2, children: [] }, { value: 3, children: [] }] })
  console.log(sum(tree), Schema.is(Email)("a@b"), Schema.is(Email)("ab"))
  console.log(Option.isNone(Schema.decodeUnknownOption(UserId)("x")), Schema.decodeUnknownSync(UserId)(5))
})

await Effect.runPromise(program)
