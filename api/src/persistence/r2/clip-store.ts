import type { ClipStore, ClipUpload } from '../../domain/community/ports'

function upload(bucket: R2Bucket, key: string, uploadId: string): ClipUpload {
  const resume = () => bucket.resumeMultipartUpload(key, uploadId)
  return {
    uploadId,
    async putPart(partNumber, bytes) {
      const part = await resume().uploadPart(partNumber, bytes)
      return { partNumber: part.partNumber, etag: part.etag }
    },
    async complete(parts) {
      const object = await resume().complete(parts)
      return { bytes: object.size }
    },
    async abort() {
      await resume().abort()
    },
  }
}

/** R2 multipart, because a clip is past the zone's single-request limit. */
export function r2ClipStore(bucket: R2Bucket): ClipStore {
  return {
    async begin(key) {
      const started = await bucket.createMultipartUpload(key, {
        httpMetadata: { contentType: 'video/mp4' },
      })
      return upload(bucket, key, started.uploadId)
    },

    async resume(key, uploadId) {
      return upload(bucket, key, uploadId)
    },

    async head(key, bytes) {
      const object = await bucket.get(key, { range: { offset: 0, length: bytes } })
      if (object === null) return null
      return new Uint8Array(await object.arrayBuffer())
    },

    async stream(key) {
      const object = await bucket.get(key)
      if (object === null) return null
      return { body: object.body as ReadableStream, bytes: object.size }
    },

    async delete(key) {
      await bucket.delete(key)
    },
  }
}
