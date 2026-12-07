<script setup lang="ts">
import { ref, computed, onMounted } from 'vue'
import { checkSession, login as apiLogin, logout as apiLogout } from './api'
import ImageGenerator from './components/ImageGenerator.vue'
import TtsPanel from './components/TtsPanel.vue'
import LogsPanel from './components/LogsPanel.vue'

type Mode = 'image' | 'voice' | 'logs'

interface Tab {
  key: Mode
  label: string
}

const authenticated = ref(false)
// 初始为 true：会话检查完成前既不渲染登录页也不渲染工作台，避免登录页闪一下
const checking = ref(true)
const isAdmin = ref(false)
const password = ref('')
const loginError = ref('')
const loggingIn = ref(false)
const showPassword = ref(false)
const mode = ref<Mode>('image')
const MODE_KEY = 'chenguang_active_mode'

const tabs = computed<Tab[]>(() => {
  const list: Tab[] = [
    { key: 'image', label: '影像 IMAGE' },
    { key: 'voice', label: '语音 VOICE' },
  ]
  if (isAdmin.value) list.push({ key: 'logs', label: '日志 LOGS' })
  return list
})

function switchMode(next: Mode): void {
  mode.value = next
  try { sessionStorage.setItem(MODE_KEY, next) } catch { /* 忽略 */ }
}

async function doLogout(): Promise<void> {
  try { await apiLogout() } catch { /* 忽略 */ }
  authenticated.value = false
  isAdmin.value = false
  password.value = ''
  mode.value = 'image'
}

onMounted(async () => {
  try {
    const saved = sessionStorage.getItem(MODE_KEY) as Mode | null
    if (saved && ['image', 'voice', 'logs'].includes(saved)) mode.value = saved
  } catch { /* 忽略 */ }
  try {
    const session = await checkSession()
    if (session) {
      authenticated.value = true
      isAdmin.value = session.admin
      if (mode.value === 'logs' && !session.admin) mode.value = 'image'
    }
  } finally {
    checking.value = false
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
    showPassword.value = false
  } catch (e) {
    loginError.value = (e as Error).message
  } finally {
    loggingIn.value = false
  }
}
</script>

<template>
  <Transition name="fade">
    <div v-if="!checking && !authenticated" class="fixed inset-0 z-10 grid place-items-center bg-ink/95 p-5">
      <form @submit.prevent="login" class="w-full max-w-[410px] rounded-[22px] border border-[#dce4da] bg-paper p-8 shadow-[0_30px_80px_#00000040]">
        <div class="mb-5 font-mono text-xs uppercase tracking-[.14em] text-accent">PRIVATE AI LAB</div>
        <h2 class="mb-3 text-3xl font-extrabold">输入访问密码</h2>
        <p class="mb-7 text-sm leading-6 text-[#6b7b74]">这是一个受保护的 AI 工作台。验证通过后，才可以使用生成服务。</p>
        <div class="relative">
          <input v-model="password" :type="showPassword ? 'text' : 'password'" autocomplete="current-password" placeholder="访问密码" required
            class="w-full rounded-xl border border-[#dce4da] bg-[#fbfcf8] px-4 py-3.5 pr-12 font-sans">
          <button type="button" @click="showPassword = !showPassword" :title="showPassword ? '隐藏密码' : '显示密码'"
            class="absolute right-2 top-1/2 -translate-y-1/2 rounded-lg px-2.5 py-1.5 font-mono text-[11px] text-[#6b7b74] transition hover:bg-[#eef2ec] hover:text-accent">
            {{ showPassword ? '隐藏' : '显示' }}
          </button>
        </div>
        <button :disabled="loggingIn" class="btn-primary mt-3.5 w-full px-5 py-3.5">
          {{ loggingIn ? '验证中…' : '进入工作台 →' }}
        </button>
        <p class="mt-3 min-h-5 text-xs text-accent">{{ loginError }}</p>
      </form>
    </div>
  </Transition>

  <main v-if="!checking && authenticated" class="mx-auto max-w-[1240px] px-[6vw] pt-5 pb-6 sm:pt-6">
    <header class="mb-5 flex items-center justify-between">
      <div class="text-[22px] font-extrabold tracking-[-.06em]">晨光<span class="text-accent">·</span>工坊</div>
      <div class="flex items-center gap-4">
        <nav class="flex rounded-xl border border-[#dce4da] bg-white/60 p-1 font-mono text-[11px] tracking-[.08em]">
          <button v-for="tab in tabs" :key="tab.key" @click="switchMode(tab.key)"
            :class="mode === tab.key ? 'bg-ink text-white' : 'text-[#6b7b74]'"
            class="rounded-lg px-3.5 py-2 transition">{{ tab.label }}</button>
        </nav>
        <div class="hidden font-mono text-[11px] tracking-[.08em] text-[#6b7b74] sm:block">PRIVATE / U1.6 LITE + MIMO TTS</div>
        <button @click="doLogout" title="退出登录"
          class="rounded-lg border border-[#dce4da] bg-white/60 px-3 py-2 font-mono text-[11px] text-[#6b7b74] transition hover:border-accent hover:text-accent">退出</button>
      </div>
    </header>

    <ImageGenerator v-if="mode === 'image'" />
    <TtsPanel v-else-if="mode === 'voice'" />
    <LogsPanel v-else-if="mode === 'logs'" />
  </main>
</template>
