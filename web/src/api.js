async function request(path, options = {}) {
  const res = await fetch(path, {
    headers: { 'Content-Type': 'application/json' },
    ...options,
  })
  return res
}

async function readError(res, fallback) {
  const body = await res.json().catch(() => ({}))
  throw new Error(body.error || fallback)
}

export function checkSession() {
  return fetch('/api/session')
}

export async function login(password) {
  const res = await request('/api/login', {
    method: 'POST',
    body: JSON.stringify({ password }),
  })
  if (!res.ok) await readError(res, '密码错误')
}

export async function logout() {
  await request('/api/logout', { method: 'POST' })
}

export async function generateImage({ prompt, size, watermark }) {
  const res = await request('/api/generate', {
    method: 'POST',
    body: JSON.stringify({ prompt, size, watermark, n: 1 }),
  })
  const body = await res.json().catch(() => ({}))
  if (!res.ok) throw new Error(body.error || '生成失败')
  const url = body.data?.[0]?.url
  if (!url) throw new Error('未收到图片地址')
  return url
}

/**
 * 流式 TTS：返回 { blob, seconds }，onProgress(seconds) 每收到一块音频回调一次。
 */
export async function generateSpeech({ text, style, voice }, onProgress) {
  const res = await request('/api/tts', {
    method: 'POST',
    body: JSON.stringify({ text, style, voice }),
  })
  if (!res.ok) await readError(res, '生成失败')

  const reader = res.body.getReader()
  const chunks = []
  let received = 0
  while (true) {
    const { done, value } = await reader.read()
    if (done) break
    chunks.push(value)
    received += value.length
    // PCM int16 / 单声道 / 24000Hz：字节数 ÷ 48000 = 秒
    onProgress?.(received / 48000)
  }
  if (!received) throw new Error('未收到语音数据')
  return { blob: buildWav(chunks, received), seconds: received / 48000 }
}

function buildWav(chunks, total) {
  const rate = 24000
  const pcm = new Uint8Array(total)
  let offset = 0
  for (const chunk of chunks) {
    pcm.set(chunk, offset)
    offset += chunk.length
  }
  const view = new DataView(new ArrayBuffer(44))
  const writeStr = (offset, str) => {
    for (let i = 0; i < str.length; i++) view.setUint8(offset + i, str.charCodeAt(i))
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
