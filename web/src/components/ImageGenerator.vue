<script setup lang="ts">
import { ref, computed, onMounted } from 'vue'
import { generateImage } from '../api'

type CanvasSize = '1024x1024' | '1536x1024' | '1024x1536'
type Phase = 'idle' | 'drawing' | 'revealing' | 'done'
type Rarity = 'N' | 'R' | 'SR' | 'SSR'

const prompt = ref('一只海獭宝宝漂浮在平静海面上，柔和晨光，写实摄影风格')
const size = ref<CanvasSize>('1024x1024')
const watermark = ref(false)
const phase = ref<Phase>('idle')
const imageUrl = ref('')
const rarity = ref<Rarity>('N')
const status = ref('READY · 等待你的描述')
const elapsed = ref(0)
const history = ref<{ url: string; prompt: string; time: string }[]>([])

const HISTORY_KEY = 'chenguang_image_history'
const MAX_HISTORY = 8

const rarityClass = computed(() => `rarity-${rarity.value.toLowerCase()}`)
const phaseHint = computed(() => {
  if (phase.value === 'drawing') return `正在抽取… ${elapsed.value.toFixed(1)}s`
  if (phase.value === 'revealing') return '揭晓中…'
  return '点击生成，抽取你的影像'
})

function loadHistory(): void {
  try {
    const raw = sessionStorage.getItem(HISTORY_KEY)
    if (raw) history.value = JSON.parse(raw) as typeof history.value
  } catch { /* 坏数据忽略 */ }
}

function pushHistory(url: string, prompt: string): void {
  history.value.unshift({ url, prompt, time: new Date().toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit' }) })
  history.value = history.value.slice(0, MAX_HISTORY)
  try { sessionStorage.setItem(HISTORY_KEY, JSON.stringify(history.value)) } catch { /* 无痕模式忽略 */ }
}

function restore(item: { url: string; prompt: string }): void {
  imageUrl.value = item.url
  prompt.value = item.prompt
  phase.value = 'done'
  status.value = '已从历史恢复'
}

function rollRarity(): Rarity {
  const n = Math.random()
  if (n < 0.05) return 'SSR'
  if (n < 0.20) return 'SR'
  if (n < 0.50) return 'R'
  return 'N'
}

onMounted(loadHistory)

async function generate() {
  phase.value = 'drawing'
  imageUrl.value = ''
  elapsed.value = 0
  rarity.value = rollRarity()
  status.value = 'GENERATING · 正在抽取…'
  const started = Date.now()
  const timer = setInterval(() => { elapsed.value = (Date.now() - started) / 1000 }, 100)
  try {
    const url = await generateImage({ prompt: prompt.value, size: size.value, watermark: watermark.value })
    imageUrl.value = url
    pushHistory(url, prompt.value)
    status.value = `DONE · 影像已生成（${((Date.now() - started) / 1000).toFixed(1)} 秒）`
    // 图片返回后再播放揭示动画：先翻转，再弹出徽章
    phase.value = 'revealing'
    await new Promise((r) => setTimeout(r, 1000))
    phase.value = 'done'
  } catch (e) {
    status.value = 'ERROR · ' + (e as Error).message
    phase.value = 'idle'
  } finally {
    clearInterval(timer)
  }
}

async function download() {
  try {
    const blob = await fetch(imageUrl.value).then((r) => r.blob())
    const url = URL.createObjectURL(blob)
    const a = document.createElement('a')
    a.href = url
    a.download = 'sensenova-image.png'
    a.click()
    URL.revokeObjectURL(url)
  } catch {
    window.open(imageUrl.value, '_blank', 'noopener')
  }
}
</script>

<template>
  <section class="mb-6 max-w-[820px]">
    <div class="mb-3 font-mono text-xs uppercase tracking-[.14em] text-accent">GENERATIVE PHOTOGRAPHY / 2026</div>
    <h1 class="mb-3 text-[clamp(30px,4.2vw,56px)] font-extrabold">把想象，<i>留在晨光里。</i></h1>
    <p class="max-w-[610px] text-sm leading-6 text-[#6b7b74] sm:text-base">写下一句描述，翻开属于你的那张影像。</p>
  </section>

  <section class="grid items-stretch gap-[18px] lg:grid-cols-[minmax(300px,390px)_1fr]">
    <form @submit.prevent="generate" class="panel p-6">
      <label class="mb-2 block font-mono text-[11px] uppercase tracking-[.08em] text-[#6b7b74]">Prompt / 描述画面</label>
      <textarea v-model="prompt" required maxlength="4000"
        class="mb-4 min-h-[120px] w-full resize-y rounded-xl border border-[#dce4da] bg-[#fbfcf8] p-3.5 leading-6 text-ink"></textarea>
      <div class="mb-4 grid grid-cols-2 gap-2.5">
        <label class="font-mono text-[11px] uppercase tracking-[.08em] text-[#6b7b74]">Canvas / 尺寸
          <select v-model="size" class="mt-2 w-full rounded-xl border border-[#dce4da] bg-[#fbfcf8] px-3 py-3 font-sans text-sm normal-case tracking-normal text-ink">
            <option>1024x1024</option>
            <option>1536x1024</option>
            <option>1024x1536</option>
          </select>
        </label>
        <label class="font-mono text-[11px] uppercase tracking-[.08em] text-[#6b7b74]">Watermark / 水印
          <select v-model="watermark" class="mt-2 w-full rounded-xl border border-[#dce4da] bg-[#fbfcf8] px-3 py-3 font-sans text-sm normal-case tracking-normal text-ink">
            <option :value="false">关闭</option>
            <option :value="true">开启</option>
          </select>
        </label>
      </div>
      <button :disabled="phase === 'drawing' || phase === 'revealing'" class="btn-primary w-full px-5 py-3.5">
        {{ phase === 'drawing' ? '抽取中…' : phase === 'revealing' ? '揭晓中…' : '抽一张影像 ↗' }}
      </button>
      <div class="mt-4 min-h-5 font-mono text-xs text-[#6b7b74]">{{ status }}</div>
      <div v-if="history.length" class="mt-4 border-t border-[#dce4da] pt-3">
        <div class="mb-2 font-mono text-[10px] uppercase tracking-[.08em] text-[#809087]">最近抽取 · 点击恢复</div>
        <div class="flex flex-wrap gap-2">
          <button v-for="(item, i) in history" :key="i" @click="restore(item)" type="button"
            :title="item.prompt"
            class="h-12 w-12 overflow-hidden rounded-lg border border-[#dce4da] bg-white transition hover:border-accent">
            <img :src="item.url" :alt="item.prompt" class="h-full w-full object-cover">
          </button>
        </div>
      </div>
    </form>

    <div class="preview relative grid h-[clamp(300px,46vh,560px)] place-items-center rounded-[20px] border border-[#dce4da] shadow-[0_18px_50px_#2344370b]">
      <!-- 抽卡阶段：卡背 / 翻牌 -->
      <div v-if="phase !== 'done'" class="gacha-stage relative z-10 flex flex-col items-center gap-5">
        <div class="gacha-card" :class="{ 'gacha-shake': phase === 'drawing' }">
          <div class="gacha-card-inner">
            <div class="gacha-face gacha-back">
              <div class="gacha-sheen"></div>
              <div class="gacha-emblem">✦</div>
              <div class="gacha-brand">晨光 · AI 工坊</div>
            </div>
            <div class="gacha-face gacha-front"></div>
          </div>
        </div>
        <p class="font-mono text-[13px] text-[#5c6c65]">{{ phaseHint }}</p>
      </div>

      <!-- 揭示阶段 / 已展示 -->
      <div v-if="phase === 'revealing' || phase === 'done'"
        class="result absolute inset-0 z-10 flex items-center justify-center"
        :class="{ 'result-reveal': phase === 'revealing' }">
        <img :src="imageUrl" alt="生成的影像">
        <div v-if="phase === 'revealing' || phase === 'done'" class="rarity-badge" :class="rarityClass">
          <span class="rarity-star">✦</span><span>{{ rarity }}</span>
        </div>
        <button @click="download"
          class="absolute bottom-4 left-1/2 -translate-x-1/2 rounded-xl border border-[#dce4da] bg-white/95 px-4 py-2.5 text-sm font-bold text-ink shadow-sm transition hover:border-accent hover:text-accent">下载原图 ↓</button>
      </div>
    </div>
  </section>
</template>
