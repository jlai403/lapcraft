import type { ObjectStore } from '../../domain/community/ports'

async function sha256Hex(bytes: Uint8Array): Promise<string> {
  const digest = await crypto.subtle.digest('SHA-256', bytes)
  return [...new Uint8Array(digest)].map((byte) => byte.toString(16).padStart(2, '0')).join('')
}

export function r2ObjectStore(bucket: R2Bucket): ObjectStore {
  return {
    async put(key, bytes) {
      const sha256 = await sha256Hex(bytes)
      await bucket.put(key, bytes, {
        httpMetadata: { contentType: 'application/octet-stream' },
        customMetadata: { sha256 },
      })
      return { sha256, bytes: bytes.byteLength }
    },

    async get(key) {
      const object = await bucket.get(key)
      if (object === null) return null
      return {
        bytes: new Uint8Array(await object.arrayBuffer()),
        sha256: object.customMetadata?.sha256 ?? '',
      }
    },

    async delete(key) {
      await bucket.delete(key)
    },
  }
}
