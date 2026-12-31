const socket = new WebSocket("/ws")
const output = document.querySelector("output")
const button = document.querySelector("button")
socket.onopen = () => {
  output.textContent = "Connected"
  button.disabled = false
}
document.querySelector("form").onsubmit = (event) => {
  event.preventDefault()
  socket.send(document.querySelector("input").value)
}
socket.onmessage = (event) => { output.textContent = "Echo: " + event.data }
socket.onclose = () => {
  button.disabled = true
  output.textContent = "Disconnected. Reload to reconnect."
}
