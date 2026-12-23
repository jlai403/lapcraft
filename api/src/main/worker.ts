import type { Hono } from 'hono'
import type { Env } from '../config/env'
import type { AppEnv } from '../http/context'
import { problem } from '../http/problem'
import { createApp } from './app'

const WEB_HOSTS = new Set(['app.lapcraft.jlai.ca', 'preview.app.lapcraft.jlai.ca'])
const API_HOSTS = new Set(['api.lapcraft.jlai.ca', 'preview.api.lapcraft.jlai.ca', 'localhost', '127.0.0.1'])

function isApiPath(pathname: string): boolean {
  return pathname === '/v1' || pathname.startsWith('/v1/') || pathname === '/api' || pathname.startsWith('/api/')
}

export async function routeRequest(
  request: Request,
  env: Env['Bindings'],
  app: Hono<AppEnv>,
): Promise<Response> {
  const url = new URL(request.url)
  if (WEB_HOSTS.has(url.hostname)) {
    if (isApiPath(url.pathname)) return problem({ code: 'not_found' })
    return env.ASSETS.fetch(request)
  }
  if (API_HOSTS.has(url.hostname)) return app.fetch(request, env)
  return problem({ code: 'not_found' })
}

const app = createApp()

export default {
  fetch(request: Request, env: Env['Bindings']): Promise<Response> {
    return routeRequest(request, env, app)
  },
}
