import { Schema } from "effect"
import { User } from "./_cycle-a.mjs"
export const Order = Schema.Struct({ id: Schema.Number })
export const decodeUser = (u) => Schema.decodeUnknownSync(Schema.Struct({ user: User }))(u)
