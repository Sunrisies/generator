<script setup lang="ts">
import { ref } from 'vue'
import { generateSpeech } from '../api'

interface VoiceGroup {
  label: string
  voices: string[]
}

const voiceGroups: VoiceGroup[] = [
  { label: '中文', voices: ['冰糖', '茉莉', '苏打', '白桦'] },
  { label: '英文', voices: ['Mia', 'Chloe', 'Milo', 'Dean'] },
]

interface TtsPreset {
  key: string
  label: string
  prompt: string
}

const presets: TtsPreset[] = [
  { key: 'natural', label: '自然稳定', prompt: '声音温暖、自然、清晰，语速中等，语气轻松友好，保持连贯稳定的发音和自然停顿。' },
  { key: 'lively', label: '活泼轻快', prompt: '明亮、活泼、带一点轻快的歌唱感。语速自然偏快，但保持吐字清晰、节奏平稳、停顿自然。结尾语调轻微上扬，不要过度夸张。' },
  { key: 'gentle', label: '温柔叙述', prompt: '温柔、平和、亲切的语气，语速稍慢，发音清晰，停顿自然，像在耐心地讲述一个故事。' },
  { key: 'broadcast', label: '新闻播报', prompt: '专业、清晰、稳定的播报语气，语速适中，节奏均匀，吐字准确，避免夸张的情绪变化。' },
]

const style = ref(presets[0].prompt)
const text = ref('如果仍然不行，建议在网关层添加一个简单的 WebSocket 测试端点，但通常不用这么复杂')
const voice = ref('冰糖')
const selectedPreset = ref('')
const speaking = ref(false)
const audioUrl = ref('')
const seconds = ref(0)
const status = ref('READY · 等待你的文字')

function applyPreset(preset: TtsPreset): void {
  style.value = preset.prompt
  selectedPreset.value = preset.key
}

async function speak() {
  speaking.value = true
  if (audioUrl.value) {
    URL.revokeObjectURL(audioUrl.value)
    audioUrl.value = ''
  }
  seconds.value = 0
  status.value = 'GENERATING · 正在酝酿声音…'
  try {
    const result = await generateSpeech(
      { text: text.value, style: style.value, voice: voice.value },
      (s: number) => { seconds.value = s },
    )
    audioUrl.value = URL.createObjectURL(result.blob)
    status.value = `DONE · 语音已生成（${result.seconds.toFixed(1)} 秒）`
  } catch (e) {
    status.value = 'ERROR · ' + (e as Error).message
  } finally {
    speaking.value = false
  }
}

function download() {
  const a = document.createElement('a')
  a.href = audioUrl.value
  a.download = 'mimo-tts.wav'
  a.click()
}
</script>

<template>
  <section class="mb-6 max-w-[820px]">
    <div class="mb-3 font-mono text-xs uppercase tracking-[.14em] text-accent">TEXT TO SPEECH / MIMO V2.5</div>
    <h1 class="mb-3 text-[clamp(30px,4.2vw,56px)] font-extrabold">把文字，<i>说给你听。</i></h1>
    <p class="max-w-[610px] text-sm leading-6 text-[#6b7b74] sm:text-base">描述语气与情绪，输入文字，让声音带上你想要的温度。</p>
  </section>

  <section class="grid items-stretch gap-[18px] lg:grid-cols-[minmax(300px,390px)_1fr]">
    <form @submit.prevent="speak" class="panel p-5">
      <label class="mb-1.5 block font-mono text-[11px] uppercase tracking-[.08em] text-[#6b7b74]">Style / 语气描述</label>
      <div class="mb-2 grid grid-cols-4 gap-1.5">
        <button v-for="preset in presets" :key="preset.key" type="button" @click="applyPreset(preset)"
          :class="selectedPreset === preset.key ? 'border-accent bg-[#fff5f1] text-accent' : 'border-[#dce4da] bg-[#fbfcf8] text-[#6b7b74]'"
          class="rounded-lg border px-1 py-1.5 text-xs font-bold transition hover:border-accent hover:text-accent">
          {{ preset.label }}
        </button>
      </div>
      <textarea v-model="style" @input="selectedPreset = ''" maxlength="1000" placeholder="描述你想要的语气与情绪…"
        class="mb-3 min-h-[56px] w-full resize-y rounded-xl border border-[#dce4da] bg-[#fbfcf8] p-3 text-sm leading-6 text-ink"></textarea>
      <label class="mb-1.5 block font-mono text-[11px] uppercase tracking-[.08em] text-[#6b7b74]">Text / 朗读文本</label>
      <textarea v-model="text" required maxlength="4000"
        class="mb-3 min-h-[84px] w-full resize-y rounded-xl border border-[#dce4da] bg-[#fbfcf8] p-3 text-sm leading-6 text-ink"></textarea>
      <label class="mb-3 block font-mono text-[11px] uppercase tracking-[.08em] text-[#6b7b74]">Voice / 音色
        <select v-model="voice" class="mt-1.5 w-full rounded-xl border border-[#dce4da] bg-[#fbfcf8] px-3 py-2.5 font-sans text-sm normal-case tracking-normal text-ink">
          <option value="mimo_default">MiMo-默认</option>
          <optgroup v-for="group in voiceGroups" :key="group.label" :label="group.label">
            <option v-for="v in group.voices" :key="v">{{ v }}</option>
          </optgroup>
        </select>
      </label>
      <button :disabled="speaking" class="btn-primary w-full px-5 py-3">
        {{ speaking ? '正在生成…' : '生成语音 ↗' }}
      </button>
      <div class="mt-3 min-h-5 font-mono text-xs text-[#6b7b74]">{{ status }}</div>
    </form>

    <div class="preview relative grid h-[clamp(280px,44vh,540px)] place-items-center rounded-[20px] border border-[#dce4da] shadow-[0_18px_50px_#2344370b]">
      <div v-if="!audioUrl" class="relative z-10 w-full px-10 text-center">
        <div class="mx-auto mb-5 grid h-20 w-20 place-items-center rounded-full border border-[#dce4da] bg-white/70 shadow-sm"
          :class="{ breathe: !speaking }">
          <span class="text-3xl leading-none text-accent">{{ speaking ? '✦' : '♪' }}</span>
        </div>
        <template v-if="speaking">
          <div class="relative mx-auto mb-3 h-2 w-full max-w-[420px] overflow-hidden rounded-full bg-[#dce4da]">
            <div class="indeterminate rounded-full"></div>
          </div>
          <p class="font-mono text-[13px] text-[#5c6c65]">已生成 {{ seconds.toFixed(1) }} 秒音频…</p>
        </template>
        <template v-else>
          <p class="text-sm font-medium text-[#5c6c65]">你的声音将在这里响起</p>
          <p class="mt-1.5 text-xs text-[#87968e]">选好语气和音色，点击生成语音</p>
        </template>
      </div>
      <div v-else class="relative z-10 flex w-full flex-col items-center gap-7 px-10">
        <div class="text-6xl leading-none text-accent">♪</div>
        <audio :src="audioUrl" controls autoplay class="w-full max-w-[420px]"></audio>
        <button @click="download"
          class="rounded-xl border border-[#dce4da] bg-white px-4 py-3 text-sm font-bold text-ink shadow-sm transition hover:border-accent hover:text-accent">下载音频 ↓</button>
      </div>
    </div>
  </section>
</template>
