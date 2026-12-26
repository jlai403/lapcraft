import type {
  BoardCursor,
  BoardKind,
  BoardPage,
  BoardQuery,
  BoardRow,
  CommunityQuery,
  OwnLapPage,
} from '../../domain/community/board'

type BoardDbRow = {
  id: string
  lap_time_ms: number
  track_id: string
  track_label: string
  car_name: string
  driver_psn: string
  driver_country: string | null
  captured_at: string
  published_at: string | null
  event_id: string | null
  event_kind: string | null
  event_label: string | null
  event_start_ms: number | null
  event_end_ms: number | null
  clip_key: string | null
}

const SELECT = `select l.id, l.lap_time_ms, l.track_id, l.track_label, l.car_name, l.driver_psn,
       l.driver_country, l.captured_at, l.published_at, l.event_id, l.event_kind, l.event_label,
       l.event_start_ms, l.event_end_ms, l.clip_key
  from laps l`

function likePattern(q: string): string {
  return `%${q.toLowerCase().replace(/[\\%_]/g, (match) => `\\${match}`)}%`
}

function toRow(row: BoardDbRow): BoardRow {
  return {
    id: row.id,
    lapTimeMs: row.lap_time_ms,
    trackId: row.track_id,
    trackLabel: row.track_label,
    carName: row.car_name,
    driverPsnId: row.driver_psn === '' ? null : row.driver_psn,
    driverCountry: row.driver_country,
    capturedAt: row.captured_at,
    publishedAt: row.published_at,
    event:
      row.event_label === null
        ? null
        : {
            id: row.event_id ?? '',
            kind: (row.event_kind ?? 'championship') as BoardKind,
            label: row.event_label,
            startMs: row.event_start_ms,
            endMs: row.event_end_ms,
          },
    hasClip: row.clip_key !== null,
  }
}

function cursorFor(row: BoardDbRow, sort: BoardQuery['sort']): BoardCursor {
  return {
    sort,
    key: sort === 'fastest' ? String(row.lap_time_ms) : (row.published_at ?? ''),
    id: row.id,
  }
}

export function d1CommunityQuery(db: D1Database): CommunityQuery {
  return {
    async browse(query): Promise<BoardPage> {
      const where = [
        "l.state = 'published'",
        'l.deleted_at is null',
        'l.telemetry_key is not null',
        'l.owner_id != ?',
        'not exists (select 1 from account_suspension s where s.account_id = l.owner_id)',
      ]
      const args: unknown[] = [query.viewerId]

      if (query.q !== '') {
        const like = likePattern(query.q)
        where.push(
          `(lower(l.track_label) like ? escape '\\' or lower(l.car_name) like ? escape '\\'
             or lower(l.driver_psn) like ? escape '\\'
             or lower(coalesce(l.event_label, '')) like ? escape '\\')`,
        )
        args.push(like, like, like, like)
      }
      if (query.kind !== null) {
        where.push('l.event_kind = ?')
        args.push(query.kind)
      }
      if (query.trackId !== null) {
        where.push('l.track_id = ?')
        args.push(query.trackId)
      }
      if (query.carName !== null) {
        where.push('l.car_name = ?')
        args.push(query.carName)
      }

      const after = query.after
      if (after !== null) {
        if (query.sort === 'fastest') {
          where.push('(l.lap_time_ms > ? or (l.lap_time_ms = ? and l.id > ?))')
          args.push(Number(after.key), Number(after.key), after.id)
        } else {
          where.push('(l.published_at < ? or (l.published_at = ? and l.id < ?))')
          args.push(after.key, after.key, after.id)
        }
      }

      const order =
        query.sort === 'fastest'
          ? 'order by l.lap_time_ms asc, l.id asc'
          : 'order by l.published_at desc, l.id desc'

      const sql = `${SELECT} where ${where.join(' and ')} ${order} limit ?`
      const result = await db
        .prepare(sql)
        .bind(...args, query.limit + 1)
        .all<BoardDbRow>()

      const rows = result.results ?? []
      const page = rows.slice(0, query.limit).map(toRow)
      const overflow = rows.length > query.limit
      return {
        rows: page,
        next: overflow && rows.length > 0 ? cursorFor(rows[query.limit - 1] as BoardDbRow, query.sort) : null,
      }
    },

    async ownPublished(query): Promise<OwnLapPage> {
      const where = [
        'l.owner_id = ?',
        "l.state = 'published'",
        'l.deleted_at is null',
        'l.telemetry_key is not null',
        'l.published_at is not null',
        'not exists (select 1 from account_suspension s where s.account_id = l.owner_id)',
      ]
      const args: unknown[] = [query.ownerId]

      const after = query.after
      if (after !== null) {
        where.push('(l.published_at < ? or (l.published_at = ? and l.id < ?))')
        args.push(after.publishedAt, after.publishedAt, after.id)
      }

      const sql = `${SELECT} where ${where.join(' and ')} order by l.published_at desc, l.id desc limit ?`
      const result = await db
        .prepare(sql)
        .bind(...args, query.limit + 1)
        .all<BoardDbRow>()

      const rows = result.results ?? []
      const page = rows.slice(0, query.limit).map(toRow)
      const last = page[page.length - 1]
      return {
        rows: page,
        next:
          rows.length > query.limit && last !== undefined && last.publishedAt !== null
            ? { publishedAt: last.publishedAt, id: last.id }
            : null,
      }
    },
  }
}
