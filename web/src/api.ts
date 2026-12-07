export interface GenerateImageParams {
  prompt: string
  size: string
  watermark: boolean
}

export interface GenerateSpeechParams {
  text: string
  style: string
  voice: string
}

export interface SpeechResult {
  blob: Blob
  seconds: number
}

export type ProgressCallback = (seconds: number) => void

interface ErrorBody {
  error?: string
}

interface ImageGenerationResponse {
  data?: Array<{ url?: string }>
}

const REQUEST_TIMEOUT_MS = 180_000

async function request(path: string, options: RequestInit = {}): Promise<Response> {
  const controller = new AbortController()
  const timer = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS)
  try {
    return await fetch(path, {
      headers: { 'Content-Type': 'application/json' },
      ...options,
      signal: options.signal ?? controller.signal,
    })
  } catch (e) {
    if ((e as Error).name === 'AbortError') {
      throw new Error('请求超时，请稍后重试')
    }
    throw new Error('网络连接失败，请检查网络')
  } finally {
    clearTimeout(timer)
  }
}

async function readError(res: Response, fallback: string): Promise<never> {
  const body = (await res.json().catch(() => ({}))) as ErrorBody
  if (res.status === 429) throw new Error(body.error || '操作太频繁，请稍后再试')
  throw new Error(body.error || fallback)
}

export interface SessionStatus {
  ok: boolean
  admin: boolean
}

export interface AuditLogEntry {
  time: string
  ip: string
  module: string
  model: string
  detail: string
}

export async function checkSession(): Promise<SessionStatus | null> {
  try {
    const res = await fetch('/api/session')
    if (!res.ok) return null
    return (await res.json()) as SessionStatus
  } catch {
    return null
  }
}

export async function login(password: string): Promise<SessionStatus> {
  const res = await request('/api/login', {
    method: 'POST',
    body: JSON.stringify({ password }),
  })
  if (!res.ok) await readError(res, '密码错误')
  return (await res.json()) as SessionStatus
}

export interface AuditLogsResult {
  logs: AuditLogEntry[]
  total: number
  page: number
  size: number
}

export async function fetchAuditLogs(model: string, page: number, size = 50): Promise<AuditLogsResult> {
  const query = new URLSearchParams({ page: String(page), size: String(size) })
  if (model && model !== '__all__') query.set('model', model)
  const res = await request(`/api/admin/logs?${query.toString()}`)
  if (!res.ok) await readError(res, '获取日志失败')
  const body = (await res.json()) as Partial<AuditLogsResult>
  return {
    logs: body.logs ?? [],
    total: body.total ?? 0,
    page: body.page ?? page,
    size: body.size ?? size,
  }
}

export async function logout(): Promise<void> {
  await request('/api/logout', { method: 'POST' })
}

export async function generateImage(params: GenerateImageParams): Promise<string> {
  const res = await request('/api/generate', {
    method: 'POST',
    body: JSON.stringify({ ...params, n: 1 }),
  })
  const body = (await res.json().catch(() => ({}))) as ImageGenerationResponse & ErrorBody
  if (!res.ok) throw new Error(body.error || '生成失败')
  const url = body.data?.[0]?.url
  if (!url) throw new Error('未收到图片地址')
  // 通过服务端代理加载图片，规避跨域问题（下载按钮可用）
  return `/api/image-proxy?url=${encodeURIComponent(url)}`
}

/**
 * 流式 TTS：返回 { blob, seconds }，onProgress(seconds) 每收到一块音频回调一次。
 */
export async function generateSpeech(
  params: GenerateSpeechParams,
  onProgress?: ProgressCallback,
): Promise<SpeechResult> {
  const res = await request('/api/tts', {
    method: 'POST',
    body: JSON.stringify(params),
  })
  if (!res.ok) await readError(res, '生成失败')
  if (!res.body) throw new Error('浏览器不支持流式读取')

  const sampleRate = Number(res.headers.get('x-audio-sample-rate') || 24000) || 24000
  const reader = res.body.getReader()
  const chunks: Uint8Array[] = []
  let received = 0
  while (true) {
    const { done, value } = await reader.read()
    if (done) break
    if (!value) continue
    chunks.push(value)
    received += value.length
    // PCM int16 / 单声道：字节数 ÷ (采样率 × 2) = 秒
    onProgress?.(received / (sampleRate * 2))
  }
  if (!received) throw new Error('未收到语音数据')
  return { blob: buildWav(chunks, received, sampleRate), seconds: received / (sampleRate * 2) }
}

function buildWav(chunks: Uint8Array[], total: number, rate: number): Blob {
  const pcm = new Uint8Array(total)
  let offset = 0
  for (const chunk of chunks) {
    pcm.set(chunk, offset)
    offset += chunk.length
  }
  const view = new DataView(new ArrayBuffer(44))
  const writeStr = (at: number, str: string): void => {
    for (let i = 0; i < str.length; i++) view.setUint8(at + i, str.charCodeAt(i))
  }
  writeStr(0, 'RIFF')
  view.setUint32(4, 36 + total, true)
  writeStr(8, 'WAVE')
  writeStr(12, 'fmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true) // PCM
  view.setUint16(22, 1, true) // mono
  view.setUint32(24, rate, true)
  view.setUint32(28, rate * 2, true)
  view.setUint16(32, 2, true)
  view.setUint16(34, 16, true)
  writeStr(36, 'data')
  view.setUint32(40, total, true)
  return new Blob([view.buffer, pcm], { type: 'audio/wav' })
}
