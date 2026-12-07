<script setup lang="ts">
import { ref, computed, onMounted, watch } from 'vue'
import { fetchAuditLogs, type AuditLogEntry } from '../api'

const ALL = '__all__'
const PAGE_SIZE = 50
const modelOptions = ['sensenova-u1.6-lite', 'sensenova-u1.5-lite', 'mimo-v2.5-tts']

const logs = ref<AuditLogEntry[]>([])
const total = ref(0)
const page = ref(1)
const loading = ref(false)
const status = ref('')
const modelFilter = ref(ALL)
const expanded = ref<Set<number>>(new Set())
const totalPages = computed(() => Math.max(1, Math.ceil(total.value / PAGE_SIZE)))

// 模块样式：按 module 字段映射颜色
const module_style: Record<string, string> = {
  '影像生成': 'bg-[#fff0ea] text-accent',
  '语音生成': 'bg-[#e7f0e8] text-[#2f6b46]',
  '登录': 'bg-[#eef0ea] text-[#5c6c65]',
}
function moduleClass(m: string): string {
  return module_style[m] ?? 'bg-[#f0f0ec] text-[#6b7b74]'
}
// 模型短名，去掉前缀更好读
function shortModel(m: string): string {
  return m.replace('sensenova-', '').replace('mimo-', '')
}
function toggleDetail(i: number): void {
  const next = new Set(expanded.value)
  if (next.has(i)) next.delete(i)
  else next.add(i)
  expanded.value = next
}

async function refresh() {
  loading.value = true
  status.value = ''
  try {
    const result = await fetchAuditLogs(modelFilter.value, page.value, PAGE_SIZE)
    logs.value = result.logs
    total.value = result.total
    expanded.value = new Set()
    if (page.value > totalPages.value) page.value = totalPages.value
  } catch (e) {
    status.value = 'ERROR · ' + (e as Error).message
  } finally {
    loading.value = false
  }
}

watch(modelFilter, () => {
  page.value = 1
  refresh()
})
watch(page, () => refresh())
onMounted(refresh)
</script>

<template>
  <section class="mb-6 max-w-[820px]">
    <div class="mb-3 font-mono text-xs uppercase tracking-[.14em] text-accent">AUDIT LOG / ADMIN ONLY</div>
    <h1 class="mb-3 text-[clamp(30px,4.2vw,56px)] font-extrabold">调用记录。</h1>
    <p class="max-w-[610px] text-sm leading-6 text-[#6b7b74] sm:text-base">谁在什么时间、从哪里、调用了哪个模块。此页面仅管理员可见。</p>
  </section>

  <section class="panel p-5 sm:p-6">
    <div class="mb-4 flex flex-wrap items-center justify-between gap-3">
      <div class="flex items-center gap-3">
        <span class="rounded-lg bg-[#f0f3ee] px-3 py-1.5 font-mono text-xs text-[#5c6c65]">共 {{ total }} 条</span>
        <span v-if="status" class="font-mono text-xs text-accent">{{ status }}</span>
      </div>
      <div class="flex items-center gap-2.5">
        <select v-model="modelFilter"
          class="rounded-xl border border-[#dce4da] bg-[#fbfcf8] px-3 py-2 font-mono text-xs text-ink">
          <option :value="ALL">全部模型</option>
          <option v-for="m in modelOptions" :key="m" :value="m">{{ m }}</option>
        </select>
        <button @click="refresh" :disabled="loading"
          class="rounded-xl border border-[#dce4da] bg-white px-3.5 py-2 text-sm font-bold text-ink shadow-sm transition hover:border-accent hover:text-accent disabled:cursor-wait disabled:opacity-50">
          {{ loading ? '刷新中…' : '刷新 ↻' }}
        </button>
      </div>
    </div>

    <div class="overflow-x-auto">
      <table class="w-full text-left text-sm">
        <thead>
          <tr class="border-b border-[#dce4da] font-mono text-[11px] uppercase tracking-[.08em] text-[#87968e]">
            <th class="whitespace-nowrap px-2 py-2.5">时间</th>
            <th class="whitespace-nowrap px-2 py-2.5">模块</th>
            <th class="whitespace-nowrap px-2 py-2.5">模型</th>
            <th class="px-2 py-2.5">详情</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(log, i) in logs" :key="i" class="border-b border-[#eef2ec] align-top transition hover:bg-[#fbfcf8]">
            <td class="whitespace-nowrap px-2 py-3 font-mono text-xs text-[#6b7b74]">{{ log.time.slice(5) }}</td>
            <td class="whitespace-nowrap px-2 py-3">
              <span class="rounded-md px-2 py-0.5 text-xs font-bold" :class="moduleClass(log.module)">{{ log.module || '调用' }}</span>
            </td>
            <td class="whitespace-nowrap px-2 py-3">
              <span v-if="log.model" class="rounded-md bg-[#eef2ec] px-2 py-0.5 font-mono text-xs font-bold text-[#4a5a53]">{{ shortModel(log.model) }}</span>
              <span v-else class="text-xs text-[#a8b3ac]">—</span>
            </td>
            <td class="max-w-[460px] px-2 py-3">
              <button type="button" @click="toggleDetail(i)" class="w-full text-left text-xs leading-5 text-[#4a5a53]">
                <span :class="expanded.has(i) ? '' : 'line-clamp-2'">{{ log.detail }}</span>
                <span v-if="log.detail.length > 60" class="ml-1 font-mono text-[11px] text-accent">{{ expanded.has(i) ? '收起' : '展开' }}</span>
              </button>
            </td>
          </tr>
          <tr v-if="!logs.length && !loading">
            <td colspan="4" class="px-3 py-12 text-center text-sm text-[#87968e]">暂无记录</td>
          </tr>
        </tbody>
      </table>
    </div>

    <div class="mt-4 flex items-center justify-between border-t border-[#dce4da] pt-4">
      <button @click="page--" :disabled="loading || page <= 1"
        class="rounded-xl border border-[#dce4da] bg-white px-4 py-2 text-sm font-bold text-ink shadow-sm transition hover:border-accent disabled:cursor-not-allowed disabled:opacity-40">上一页</button>
      <span class="font-mono text-xs text-[#6b7b74]">{{ page }} / {{ totalPages }}</span>
      <button @click="page++" :disabled="loading || page >= totalPages"
        class="rounded-xl border border-[#dce4da] bg-white px-4 py-2 text-sm font-bold text-ink shadow-sm transition hover:border-accent disabled:cursor-not-allowed disabled:opacity-40">下一页</button>
    </div>
  </section>
</template>
