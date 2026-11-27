const { generateKeyPairSync } = require('node:crypto');
const { mkdirSync, writeFileSync } = require('node:fs');

const broker = process.argv[2];
const names = ['smoke-1', 'smoke-2'];
process.umask(0o077);

writeFileSync('config.toml', `runners = ${JSON.stringify(names)}\n\n[cache]\ncache_port = 0\n`);

for (const [index, name] of names.entries()) {
  const directory = `runners/${name}`;
  mkdirSync(directory, { recursive: true });
  const { privateKey } = generateKeyPairSync('rsa', { modulusLength: 2048 });
  const key = privateKey.export({ format: 'jwk' });
  const parameters = {
    d: key.d,
    dp: key.dp,
    dq: key.dq,
    exponent: key.e,
    inverseQ: key.qi,
    modulus: key.n,
    p: key.p,
    q: key.q,
  };
  for (const [field, value] of Object.entries(parameters)) {
    parameters[field] = Buffer.from(value, 'base64url').toString('base64');
  }
  writeFileSync(`${directory}/rsa_params.json`, JSON.stringify(parameters));
  writeFileSync(`${directory}/credentials.json`, JSON.stringify({
    scheme: 'OAuth',
    clientId: `mock-client-${index}`,
    authorizationUrl: `${broker}/token`,
  }));
  writeFileSync(`${directory}/runner.json`, JSON.stringify({
    agentId: index + 1,
    agentName: name,
    poolId: 1,
    serverUrl: broker,
    serverUrlV2: broker,
    gitHubUrl: 'https://github.com/example/local-smoke-test',
    workFolder: 'work',
  }));
}
