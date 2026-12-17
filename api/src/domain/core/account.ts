declare const accountIdBrand: unique symbol

export type AccountId = string & { readonly [accountIdBrand]: true }

export function accountId(raw: string): AccountId | null {
  const trimmed = raw.trim()
  return trimmed.length > 0 ? (trimmed as AccountId) : null
}
