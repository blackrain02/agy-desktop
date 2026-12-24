async function request<T = any>(method: string, url: string, body?: any): Promise<T> {
  const res = await fetch(url, {
    method,
    headers: body !== undefined ? { 'Content-Type': 'application/json' } : undefined,
    body: body !== undefined ? JSON.stringify(body) : undefined,
  })
  const text = await res.text()
  let data: any = null
  try {
    data = text ? JSON.parse(text) : null
  } catch {
    data = null
  }
  if (!res.ok) {
    const msg = data?.error || text || `HTTP ${res.status}`
    throw new Error(msg)
  }
  return data as T
}

export const api = {
  get<T = any>(url: string): Promise<T> {
    return request<T>('GET', url)
  },
  post<T = any>(url: string, body: any = {}): Promise<T> {
    return request<T>('POST', url, body)
  },
  patch<T = any>(url: string, body: any = {}): Promise<T> {
    return request<T>('PATCH', url, body)
  },
}

export function connectEvents(onEvent: (ev: any) => void, onStatus?: (connected: boolean) => void): () => void {
  let closed = false
  let ws: WebSocket | null = null
  let retry: ReturnType<typeof setTimeout> | null = null

  const connect = () => {
    if (closed) return
    const proto = location.protocol === 'https:' ? 'wss:' : 'ws:'
    try {
      ws = new WebSocket(`${proto}//${location.host}/ws`)
    } catch {
      schedule()
      return
    }
    ws.onopen = () => onStatus?.(true)
    ws.onmessage = (e) => {
      try {
        onEvent(JSON.parse(e.data))
      } catch {
        /* ignore malformed event */
      }
    }
    ws.onclose = () => {
      onStatus?.(false)
      schedule()
    }
    ws.onerror = () => {
      try {
        ws?.close()
      } catch {
        /* ignore */
      }
    }
  }
  const schedule = () => {
    if (closed) return
    if (retry) clearTimeout(retry)
    retry = setTimeout(connect, 1200)
  }
  connect()
  return () => {
    closed = true
    if (retry) clearTimeout(retry)
    try {
      ws?.close()
    } catch {
      /* ignore */
    }
  }
}
