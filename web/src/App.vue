<script setup lang="ts">
import { ref, computed, onMounted } from 'vue'
import { checkSession, login as apiLogin } from './api'
import ImageGenerator from './components/ImageGenerator.vue'
import TtsPanel from './components/TtsPanel.vue'
import LogsPanel from './components/LogsPanel.vue'

type Mode = 'image' | 'voice' | 'logs'

interface Tab {
  key: Mode
  label: string
}

const authenticated = ref(false)
const isAdmin = ref(false)
const password = ref('')
const loginError = ref('')
const loggingIn = ref(false)
const mode = ref<Mode>('image')

const tabs = computed<Tab[]>(() => {
  const list: Tab[] = [
    { key: 'image', label: '影像 IMAGE' },
    { key: 'voice', label: '语音 VOICE' },
  ]
  if (isAdmin.value) list.push({ key: 'logs', label: '日志 LOGS' })
  return list
})

onMounted(async () => {
  const session = await checkSession()
  if (session) {
    authenticated.value = true
    isAdmin.value = session.admin
  }
})

async function login() {
  loggingIn.value = true
  loginError.value = ''
  try {
    const session = await apiLogin(password.value)
    authenticated.value = true
    isAdmin.value = session.admin
    password.value = ''
  } catch (e) {
    loginError.value = (e as Error).message
  } finally {
    loggingIn.value = false
  }
}
</script>

<template>
  <Transition name="fade">
    <div v-if="!authenticated" class="fixed inset-0 z-10 grid place-items-center bg-ink/95 p-5">
      <form @submit.prevent="login" class="w-full max-w-[410px] rounded-[22px] bg-paper p-8 shadow-2xl">
        <div class="mb-5 font-mono text-xs uppercase tracking-[.14em] text-accent">PRIVATE AI LAB</div>
        <h2 class="mb-3 text-4xl font-extrabold tracking-[-.07em]">输入访问密码</h2>
        <p class="mb-7 text-sm leading-6 text-[#6b7b74]">这是一个受保护的 AI 工作台。验证通过后，才可以使用生成服务。</p>
        <input v-model="password" type="password" autocomplete="current-password" placeholder="访问密码" required
          class="w-full rounded-xl border border-[#dce4da] bg-[#fbfcf8] px-4 py-3.5 font-sans">
        <button :disabled="loggingIn"
          class="mt-3.5 w-full rounded-xl bg-ink px-5 py-3.5 font-bold text-white transition hover:bg-accent disabled:cursor-wait disabled:opacity-50">
          {{ loggingIn ? '验证中…' : '进入工作台 →' }}
        </button>
        <p class="mt-3 min-h-5 text-xs text-accent">{{ loginError }}</p>
      </form>
    </div>
  </Transition>

  <main v-if="authenticated" class="mx-auto min-h-screen max-w-[1240px] px-[6vw] py-6 sm:py-8">
    <header class="mb-6 flex items-center justify-between">
      <div class="text-[22px] font-extrabold tracking-[-.06em]">晨光<span class="text-accent">·</span>工坊</div>
      <div class="flex items-center gap-4">
        <nav class="flex rounded-xl border border-[#dce4da] bg-white/60 p-1 font-mono text-[11px] tracking-[.08em]">
          <button v-for="tab in tabs" :key="tab.key" @click="mode = tab.key"
            :class="mode === tab.key ? 'bg-ink text-white' : 'text-[#6b7b74]'"
            class="rounded-lg px-3.5 py-2 transition">{{ tab.label }}</button>
        </nav>
        <div class="font-mono text-[11px] tracking-[.08em] text-[#6b7b74]">PRIVATE / U1.5 LITE + MIMO TTS</div>
      </div>
    </header>

    <ImageGenerator v-if="mode === 'image'" />
    <TtsPanel v-else-if="mode === 'voice'" />
    <LogsPanel v-else-if="mode === 'logs'" />
  </main>
</template>
