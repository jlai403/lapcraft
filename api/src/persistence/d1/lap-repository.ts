import type { Lap } from '../../domain/community/lap'
import type { LapRepository } from '../../domain/community/ports'
import { LAP_COLUMNS, toColumns, toLap, type LapColumn, type LapRow } from './row'

const INSERT = `insert or ignore into laps (${LAP_COLUMNS.join(', ')}) values (${LAP_COLUMNS.map(() => '?').join(', ')})`

const MUTABLE = LAP_COLUMNS.filter(
  (column) => column !== 'id' && column !== 'owner_id' && column !== 'created_at',
)

const UPDATE = `update laps set ${MUTABLE.map((column) => `${column} = ?`).join(', ')}
 where id = ? and owner_id = ? and state = ?`

function values(lap: Lap, columns: readonly LapColumn[]): unknown[] {
  const row = toColumns(lap)
  return columns.map((column) => row[column])
}

export function d1LapRepository(db: D1Database): LapRepository {
  return {
    async findById(id) {
      const row = await db.prepare('select * from laps where id = ?').bind(id).first<LapRow>()
      return row === null ? null : toLap(row)
    },

    async insert(lap) {
      const result = await db
        .prepare(INSERT)
        .bind(...values(lap, LAP_COLUMNS))
        .run()
      return result.meta.changes === 1
    },

    async update(lap, expectedState) {
      const result = await db
        .prepare(UPDATE)
        .bind(...values(lap, MUTABLE), lap.id, lap.ownerId, expectedState)
        .run()
      return result.meta.changes === 1
    },

    async sumClipBytes(ownerId) {
      const row = await db
        .prepare(
          'select coalesce(sum(clip_bytes), 0) as total from laps where owner_id = ? and clip_key is not null',
        )
        .bind(ownerId)
        .first<{ total: number }>()
      return row?.total ?? 0
    },
  }
}
