declare const accountIdBrand: unique symbol

/** The signed-in identity. Branded so it cannot be passed where a lap id is expected. */
export type AccountId = string & { readonly [accountIdBrand]: true }

/** Trims and rejects a blank id. An auth adapter only calls this with an id Better Auth issued. */
export function accountId(raw: string): AccountId | null {
  const trimmed = raw.trim()
  return trimmed.length > 0 ? (trimmed as AccountId) : null
}
