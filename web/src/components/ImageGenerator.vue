<script setup lang="ts">
import { ref } from 'vue'
import { generateImage } from '../api'

type CanvasSize = '1024x1024' | '1536x1024' | '1024x1536'

const prompt = ref('一只海獭宝宝漂浮在平静海面上，柔和晨光，写实摄影风格')
const size = ref<CanvasSize>('1024x1024')
const watermark = ref(false)
const generating = ref(false)
const imageUrl = ref('')
const status = ref('READY · 等待你的描述')

async function generate() {
  generating.value = true
  imageUrl.value = ''
  status.value = 'GENERATING · 正在捕捉晨光…'
  try {
    imageUrl.value = await generateImage({ prompt: prompt.value, size: size.value, watermark: watermark.value })
    status.value = 'DONE · 影像已生成'
  } catch (e) {
    status.value = 'ERROR · ' + (e as Error).message
  } finally {
    generating.value = false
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
    <div class="mb-4 font-mono text-xs uppercase tracking-[.14em] text-accent">GENERATIVE PHOTOGRAPHY / 2026</div>
    <h1 class="mb-5 text-[clamp(42px,5.2vw,72px)] font-extrabold leading-[.95] tracking-[-.085em]">把想象，<i>留在晨光里。</i></h1>
    <p class="max-w-[610px] text-base leading-7 text-[#6b7b74] sm:text-lg">用自然语言构建一幅画面。每一次生成，都是一次温柔而精确的视觉实验。</p>
  </section>

  <section class="grid items-stretch gap-[18px] lg:grid-cols-[minmax(300px,390px)_1fr]">
    <form @submit.prevent="generate" class="rounded-[20px] border border-[#dce4da] bg-white/60 p-6 shadow-[0_18px_50px_#2344370b]">
      <label class="mb-2 block font-mono text-[11px] uppercase tracking-[.08em] text-[#6b7b74]">Prompt / 描述画面</label>
      <textarea v-model="prompt" required maxlength="4000"
        class="mb-5 min-h-[155px] w-full resize-y rounded-xl border border-[#dce4da] bg-[#fbfcf8] p-3.5 leading-6 text-ink"></textarea>
      <div class="mb-5 grid grid-cols-2 gap-2.5">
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
      <button :disabled="generating"
        class="w-full rounded-xl bg-ink px-5 py-3.5 font-bold text-white transition hover:bg-accent disabled:cursor-wait disabled:opacity-50">
        {{ generating ? '正在生成…' : '生成影像 ↗' }}
      </button>
      <div class="mt-4 min-h-5 font-mono text-xs text-[#6b7b74]">{{ status }}</div>
    </form>

    <div class="preview relative grid h-[clamp(360px,50vh,540px)] place-items-center overflow-hidden rounded-[20px] border border-[#dce4da] shadow-[0_18px_50px_#2344370b]">
      <div v-if="!imageUrl" class="text-center text-[#809087]">
        <div class="mb-3 text-6xl leading-none text-sage">{{ generating ? '✦' : '◌' }}</div>
        <p class="text-[13px]">{{ generating ? '正在生成，请稍候' : '你的影像将在这里显现' }}</p>
      </div>
      <div v-else class="result flex h-full w-full items-center justify-center">
        <img :src="imageUrl" alt="生成的影像">
        <button @click="download"
          class="absolute bottom-6 left-6 rounded-xl border border-[#dce4da] bg-white px-4 py-3 text-sm font-bold text-ink shadow-sm transition hover:bg-paper">下载原图 ↓</button>
      </div>
    </div>
  </section>
</template>
