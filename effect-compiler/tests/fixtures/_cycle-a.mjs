import { Schema } from "effect"
import { Order } from "./_cycle-b.mjs"
export const User = Schema.Struct({ name: Schema.String })
export const decodeOrder = (u) => Schema.decodeUnknownSync(Schema.Struct({ order: Order, by: User }))(u)
