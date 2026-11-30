// An independent HTTP peer for the `network` task of ci/src/tasks.silk: Node's own TLS, HTTP/1.1
// and HTTP/2 (nghttp2) servers and client, so a Silk client or server is checked against code
// that shares nothing with it. No system tool on the CI runners serves routed HTTPS, HTTP/2 with
// informational responses and trailers, or a CONNECT proxy, and reports what it saw.
//
// The peer judges nothing. It writes one line for each thing it sees on standard output, as
// tab-separated fields, and the task decides. Its first line is `ready` and the ports it listens
// on. Each line it reads on standard input is a command, answered with `ok` after every line it
// wrote before; `sync` does nothing else. It exits when standard input ends.
//
//   node http.mjs history <directory>   two HTTPS servers and a CONNECT proxy; ports main, asset, proxy
//   node http.mjs client <directory>    HTTP/1.1 main, other and proxy, HTTP/2 TLS main and other
//   node http.mjs http2 <directory>     HTTP/2 cleartext and TLS servers
//   node http.mjs requests <port>       eight multiplexed HTTP/2 requests to 127.0.0.1:<port>
//
// <directory> holds leaf.key and leaf.pem, and for `history` also intermediate.pem.
import { readFileSync } from 'node:fs'
import { createServer as createHttpServer } from 'node:http'
import { createServer as createHttpsServer } from 'node:https'
import http2 from 'node:http2'
import { connect } from 'node:net'
import { once } from 'node:events'
import { createInterface } from 'node:readline'
import { join } from 'node:path'

const [role, argument] = process.argv.slice(2)
const say = (...fields) => process.stdout.write(`${fields.join('\t')}\n`)
const commands = new Map([['sync', () => {}]])
const listen = async (server) => {
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  return server.address().port
}
const file = (name) => readFileSync(join(argument, name))

// `history`: the routes the task sets, every request with the names of the credential headers it
// carried, and every tunnel with its `Proxy-Authorization`.
const history = async () => {
  const routes = new Map()
  commands.set('serve', (path, body) => routes.set(path, { status: 200, body: readFileSync(body) }))
  commands.set('redirect', (path, status, ...locations) =>
    routes.set(path, { status: Number(status), locations }))
  commands.set('forget', (path) => routes.delete(path))
  // The credential headers a request reports by name when it carries them, even empty.
  const credentials = ['authorization', 'cookie']
  const respond = (request, response) => {
    say('request', request.url, ...credentials.filter((name) => name in request.headers))
    const route = routes.get(request.url)
    response.writeHead(route?.status ?? 404, {
      'Content-Type': 'text/plain',
      Connection: 'close',
      ...(route?.locations?.length ? { Location: route.locations } : {}),
    })
    response.end(route?.body ?? (route === undefined ? 'Missing' : 'Redirect'))
  }
  const secure = {
    key: file('leaf.key'),
    cert: Buffer.concat([file('leaf.pem'), file('intermediate.pem')]),
    minVersion: 'TLSv1.3',
    maxVersion: 'TLSv1.3',
    ALPNProtocols: ['http/1.1'],
  }
  const main = createHttpsServer(secure, respond)
  // The main server's certificate chain, from files the task names.
  commands.set('certificate', (...chain) =>
    main.setSecureContext({ key: file('leaf.key'), cert: Buffer.concat(chain.map((path) => readFileSync(path))) }))
  const asset = createHttpsServer(secure, respond)
  const proxy = createHttpServer((request, response) => response.writeHead(405).end())
  proxy.on('connect', (request, client, head) => {
    say('tunnel', request.url, request.headers['proxy-authorization'] ?? '')
    const upstream = connect(Number(request.url.slice(request.url.lastIndexOf(':') + 1)), '127.0.0.1', () => {
      client.write('HTTP/1.1 200 Connection Established\r\n\r\n')
      upstream.write(head)
      upstream.pipe(client)
      client.pipe(upstream)
    })
    upstream.on('error', () => client.destroy())
    client.on('error', () => upstream.destroy())
  })
  return [await listen(main), await listen(asset), await listen(proxy)]
}

// `client`: echoes and routes for silk.http.client, every connection, and each request's HTTP
// version and the streams then open on its connection.
const client = async () => {
  const echo = (name) => (request, response, body) => {
    // An absent header is `null`, so a present but empty one stays distinct.
    const header = (key) => request.headers[key] ?? null
    response.writeHead(200, { 'content-type': 'application/json', 'x-echo': 'yes' })
    response.end(JSON.stringify({
      server: name,
      method: request.method,
      target: request.url,
      userAgent: header('user-agent'),
      acceptEncoding: header('accept-encoding'),
      authorization: header('authorization'),
      proxyAuthorization: header('proxy-authorization'),
      cookie: header('cookie'),
      xDefault: header('x-default'),
      contentType: header('content-type'),
      body,
    }))
  }
  const handle = (name, routes) => (request, response) => {
    const session = request.stream?.session
    if (session) {
      session.open = (session.open ?? 0) + 1
      response.on('close', () => { session.open -= 1 })
    }
    say('request', name, request.httpVersion, String(session?.open ?? 0))
    const chunks = []
    request.on('data', (chunk) => chunks.push(chunk))
    request.on('end', () => {
      const body = Buffer.concat(chunks).toString('utf8')
      const path = new URL(request.url, 'http://127.0.0.1').pathname
      for (const [pattern, route] of routes) {
        const match = path.match(pattern)
        if (match) return route(request, response, body, match)
      }
      response.writeHead(500).end(`no route for ${request.url}`)
    })
  }
  const redirect = (status, location) => (request, response) => response.writeHead(status, { location }).end()
  const serve = async (create, scheme, host, prefix) => {
    const other = create(handle(`${prefix}-other`, [[/^\/echo$/, echo('other')]]))
    const otherPort = await listen(other)
    const otherOrigin = `${scheme}://${host}:${otherPort}`
    let origin
    const main = create(handle(`${prefix}-main`, [
      [/^\/echo$/, echo('main')],
      [/^\/status\/(\d+)$/, (request, response, body, [, code]) =>
        response.writeHead(Number(code)).end(`status ${code}`)],
      [/^\/redirect\/(\d+)$/, (request, response, body, [, hops]) =>
        redirect(302, hops === '0' ? '/echo' : `/redirect/${Number(hops) - 1}`)(request, response)],
      [/^\/absolute$/, (request, response) => redirect(302, `${origin}/echo`)(request, response)],
      [/^\/see-other$/, redirect(303, '/echo')],
      [/^\/temporary$/, redirect(307, '/echo')],
      [/^\/cross$/, redirect(302, `${otherOrigin}/echo`)],
      [/^\/large$/, (request, response) => response.writeHead(200).end('x'.repeat(4096))],
      [/^\/big$/, (request, response) => response.writeHead(200).end('b'.repeat(100000))],
      [/^\/length$/, (request, response, body) => response.writeHead(200).end(String(body.length))],
      [/^\/json-string$/, (request, response) =>
        response.writeHead(200, { 'content-type': 'application/json' }).end('"hello"')],
      [/^\/slow$/, (request, response) => setTimeout(() => response.writeHead(200).end('late'), 5_000).unref()],
    ]))
    const mainPort = await listen(main)
    origin = `${scheme}://${host}:${mainPort}`
    const event = scheme === 'https' ? 'session' : 'connection'
    main.on(event, () => say('connection', `${prefix}-main`))
    other.on(event, () => say('connection', `${prefix}-other`))
    return [mainPort, otherPort]
  }
  const [h1Main, h1Other] = await serve(createHttpServer, 'http', '127.0.0.1', 'h1')
  // A forward proxy answers itself, so the echo shows the absolute target it received.
  const proxy = await listen(createHttpServer(handle('proxy', [[/^\/echo$/, echo('proxy')]])))
  // Two streams at once per connection, fewer than the client puts on one.
  const tls = { key: file('leaf.key'), cert: file('leaf.pem'), settings: { maxConcurrentStreams: 2 } }
  const [h2Main, h2Other] = await serve((handler) => http2.createSecureServer(tls, handler), 'https', 'localhost', 'h2')
  return [h1Main, h1Other, proxy, h2Main, h2Other]
}

// `http2`: every stream gets a 103 informational response, a body chosen by its path (`/alpha`,
// `/beta`, or 100 KB), and an `x-finished: yes` trailer.
const servers = async () => {
  const respond = (stream, headers) => {
    stream.on('error', () => {})
    const path = headers[':path']
    const body = path === '/alpha' ? 'alpha' : path === '/beta' ? 'beta' : 'x'.repeat(100000)
    stream.additionalHeaders({ ':status': 103, link: '</a>; rel=preload' })
    stream.respond(
      { ':status': 200, 'content-length': String(body.length), 'x-huffman': 'www.example.com' },
      { waitForTrailers: true },
    )
    stream.on('wantTrailers', () => stream.sendTrailers({ 'x-finished': 'yes' }))
    stream.end(body)
  }
  const track = (server) => {
    server.on('session', (session) => session.on('error', () => {}))
    server.on('stream', respond)
    return server
  }
  const plain = await listen(track(http2.createServer()))
  const secure = await listen(track(http2.createSecureServer({
    key: file('leaf.key'),
    cert: file('leaf.pem'),
    minVersion: 'TLSv1.3',
    maxVersion: 'TLSv1.3',
    ecdhCurve: 'X25519',
  })))
  return [plain, secure]
}

// `requests`: one line for each response of eight requests on one connection: its index, status,
// `x-silk` field, body and `x-finished` trailer.
const requests = async () => {
  const session = http2.connect(`http://127.0.0.1:${argument}`)
  session.on('error', (error) => say('error', error.message))
  await Promise.all(Array.from({ length: 8 }, (_, index) => new Promise((resolve) => {
    const request = session.request({ ':path': `/request/${index}`, 'x-repeated': 'hello compressed world' })
    let status = ''
    let silk = ''
    let body = ''
    let trailer = ''
    request.setEncoding('utf8')
    request.on('response', (headers) => {
      status = String(headers[':status'])
      silk = headers['x-silk'] ?? ''
    })
    request.on('data', (chunk) => { body += chunk })
    request.on('trailers', (headers) => { trailer = headers['x-finished'] ?? '' })
    request.on('error', (error) => {
      say('error', String(index), error.message)
      resolve()
    })
    request.on('end', () => {
      say('response', String(index), status, silk, body, trailer)
      resolve()
    })
    request.end()
  })))
  session.close()
}

if (role === 'requests') {
  await requests()
} else {
  const roles = { history, client, http2: servers }
  if (!(role in roles)) {
    process.stderr.write(`unknown role ${role}\n`)
    process.exit(2)
  }
  say('ready', ...(await roles[role]()).map(String))
  const input = createInterface({ input: process.stdin })
  input.on('line', (line) => {
    const [name, ...fields] = line.split('\t')
    commands.get(name)(...fields)
    say('ok')
  })
  input.on('close', () => process.exit(0))
}
