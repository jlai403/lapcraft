import { createHash, createPrivateKey, createPublicKey, sign } from 'node:crypto'
import { readFileSync, writeFileSync } from 'node:fs'

const ED25519_PKCS8_PREFIX = Buffer.from('302e020100300506032b657004220420', 'hex')

function argsOf(argv) {
  const values = {}
  for (let index = 0; index < argv.length; index += 2) {
    const name = argv[index]
    const value = argv[index + 1]
    if (name === undefined || !name.startsWith('--') || value === undefined) {
      throw new Error(`invalid argument: ${name}`)
    }
    values[name.slice(2)] = value
  }
  return values
}

function required(args, name) {
  const value = args[name]
  if (value === undefined || value.trim() === '') throw new Error(`missing --${name}`)
  return value
}

function decodeSeed(encoded) {
  const bytes = Buffer.from(encoded.trim(), 'base64')
  if (bytes.length !== 32) throw new Error('update private key must decode to 32 bytes')
  return bytes
}

const args = argsOf(process.argv.slice(2))
const channel = required(args, 'channel')
if (channel !== 'preview' && channel !== 'stable') throw new Error(`invalid channel: ${channel}`)
const version = required(args, 'version')
const build = Number(required(args, 'build'))
if (!Number.isSafeInteger(build) || build < 0) throw new Error('build must be an unsigned integer')
const url = required(args, 'url')
if (!url.startsWith('https://')) throw new Error(`update URL must use HTTPS: ${url}`)
const notes = required(args, 'notes')
const asset = required(args, 'asset')
const privateKey = required(args, 'private-key')
const output = required(args, 'out')
const stagedSha256 = args['staged-sha256']
const expectedPublicKey = args['public-key']

const digest = createHash('sha256').update(readFileSync(asset)).digest('hex')
const manifest = {
  channel,
  version,
  build,
  url,
  notes,
  sha256: digest,
}
if (stagedSha256 !== undefined && stagedSha256.trim() !== '') {
  if (!/^[0-9a-f]{64}$/i.test(stagedSha256.trim())) throw new Error('staged sha256 must be 64 hex characters')
  manifest.staged_sha256 = stagedSha256.trim().toLowerCase()
}

const seed = decodeSeed(privateKey)
const key = createPrivateKey({
  key: Buffer.concat([ED25519_PKCS8_PREFIX, seed]),
  format: 'der',
  type: 'pkcs8',
})
const publicKey = createPublicKey(key).export({ format: 'der', type: 'spki' }).subarray(-32).toString('base64')
if (expectedPublicKey !== undefined && expectedPublicKey.trim() !== '' && expectedPublicKey.trim() !== publicKey) {
  throw new Error(`update private key does not match public key ${expectedPublicKey}`)
}

const canonical = Buffer.from(JSON.stringify(manifest), 'utf8')
const signature = sign(null, canonical, key).toString('base64')
const payload = JSON.stringify({ manifest, signature })
writeFileSync(output, `${payload}\n`)
console.log(`wrote ${output} for ${channel} ${version} build ${build} sha256 ${digest}`)
