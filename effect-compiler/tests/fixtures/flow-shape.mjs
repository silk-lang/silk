// A flow() value has length 0 and forwards all arguments.
import { flow } from "effect"
const add = (a, b = 0) => a + b
const f = flow(add, (n) => n * 10)
console.log(f.length, [1, 1, 1].map(f).join())
