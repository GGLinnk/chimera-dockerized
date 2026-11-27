import { randomUUID } from 'node:crypto';
import { writeFileSync } from 'node:fs';
import { createServer } from 'node:http';

const token = 'local-smoke-test';

function reply(response, status, payload) {
  if (payload === undefined) {
    response.writeHead(status).end();
    return;
  }
  response.writeHead(status, { 'content-type': 'application/json' });
  response.end(JSON.stringify(payload));
}

const server = createServer((request, response) => {
  const path = request.url.split('?')[0];
  request.resume();
  if (request.method === 'POST' && path === '/token') {
    reply(response, 200, { access_token: token, expires_in: 3600 });
    return;
  }
  if (request.headers.authorization !== `Bearer ${token}`) {
    reply(response, 401);
    return;
  }
  if (request.method === 'POST' && path === '/session') {
    reply(response, 200, { sessionId: randomUUID() });
  } else if (request.method === 'GET' && path === '/message') {
    setTimeout(() => reply(response, 202), 500);
  } else if (request.method === 'DELETE' && path === '/session') {
    console.log('session deleted');
    reply(response, 204);
  } else {
    reply(response, 404);
  }
});

server.listen(0, '127.0.0.1', () => {
  writeFileSync(process.argv[2], `http://127.0.0.1:${server.address().port}`);
});
