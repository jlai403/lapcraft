import type { APIRoute } from 'astro'
import { releases } from '../lib/releases'
import { renderReleasesXml } from '../lib/release-markup'

const SITE = 'https://lapcraft.jlai.ca'

export const GET: APIRoute = () => {
  return new Response(renderReleasesXml(releases, SITE), {
    headers: { 'Content-Type': 'application/xml; charset=utf-8' },
  })
}
