<script setup lang="ts">
import { ref, computed, onMounted, watch } from 'vue'
import { fetchAuditLogs, type AuditLogEntry } from '../api'

const ALL = '__all__'
const PAGE_SIZE = 50
const modelOptions = ['sensenova-u1.5-lite', 'mimo-v2.5-tts']

const logs = ref<AuditLogEntry[]>([])
const total = ref(0)
const page = ref(1)
const loading = ref(false)
const status = ref('')
const modelFilter = ref(ALL)
const totalPages = computed(() => Math.max(1, Math.ceil(total.value / PAGE_SIZE)))

async function refresh() {
  loading.value = true
  status.value = ''
  try {
    const result = await fetchAuditLogs(modelFilter.value, page.value, PAGE_SIZE)
    logs.value = result.logs
    total.value = result.total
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
    <div class="mb-4 font-mono text-xs uppercase tracking-[.14em] text-accent">AUDIT LOG / ADMIN ONLY</div>
    <h1 class="mb-5 text-[clamp(42px,5.2vw,72px)] font-extrabold leading-[.95] tracking-[-.085em]">调用记录。</h1>
    <p class="max-w-[610px] text-base leading-7 text-[#6b7b74] sm:text-lg">谁在什么时间、从哪里、调用了哪个模块。此页面仅管理员可见。</p>
  </section>

  <section class="rounded-[20px] border border-[#dce4da] bg-white/60 p-6 shadow-[0_18px_50px_#2344370b]">
    <div class="mb-4 flex items-center justify-between gap-3">
      <div class="min-h-5 font-mono text-xs text-[#6b7b74]">
        {{ status || `共 ${total} 条记录 · 第 ${page} / ${totalPages} 页` }}
      </div>
      <div class="flex items-center gap-2.5">
        <select v-model="modelFilter"
          class="rounded-xl border border-[#dce4da] bg-[#fbfcf8] px-3 py-2.5 font-mono text-xs text-ink">
          <option :value="ALL">全部模型</option>
          <option v-for="m in modelOptions" :key="m" :value="m">{{ m }}</option>
        </select>
        <button @click="refresh" :disabled="loading"
          class="rounded-xl border border-[#dce4da] bg-white px-4 py-2.5 text-sm font-bold text-ink shadow-sm transition hover:bg-paper disabled:cursor-wait disabled:opacity-50">
          {{ loading ? '刷新中…' : '刷新 ↻' }}
        </button>
      </div>
    </div>
    <div class="overflow-x-auto">
      <table class="w-full text-left text-sm">
        <thead>
          <tr class="border-b border-[#dce4da] font-mono text-[11px] uppercase tracking-[.08em] text-[#6b7b74]">
            <th class="whitespace-nowrap px-3 py-2.5">时间</th>
            <th class="whitespace-nowrap px-3 py-2.5">IP 地址</th>
            <th class="whitespace-nowrap px-3 py-2.5">调用模型</th>
            <th class="px-3 py-2.5">详情</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(log, i) in logs" :key="i" class="border-b border-[#eef2ec] align-top last:border-0 hover:bg-[#fbfcf8]">
            <td class="whitespace-nowrap px-3 py-2.5 font-mono text-xs text-[#6b7b74]">{{ log.time }}</td>
            <td class="whitespace-nowrap px-3 py-2.5 font-mono text-xs">{{ log.ip }}</td>
            <td class="whitespace-nowrap px-3 py-2.5">
              <span class="rounded-md bg-sage/40 px-2 py-0.5 font-mono text-xs font-bold">{{ log.model || '-' }}</span>
            </td>
            <td class="max-w-[420px] break-all px-3 py-2.5 text-xs leading-5 text-[#4a5a53]">{{ log.detail }}</td>
          </tr>
          <tr v-if="!logs.length && !loading">
            <td colspan="4" class="px-3 py-10 text-center text-[#809087]">{{ total ? '该页暂无记录' : '暂无记录' }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <div class="mt-4 flex items-center justify-between border-t border-[#dce4da] pt-4">
      <button @click="page--" :disabled="loading || page <= 1"
        class="rounded-xl border border-[#dce4da] bg-white px-4 py-2.5 text-sm font-bold text-ink shadow-sm transition hover:bg-paper disabled:cursor-not-allowed disabled:opacity-40">上一页</button>
      <span class="font-mono text-xs text-[#6b7b74]">{{ page }} / {{ totalPages }}</span>
      <button @click="page++" :disabled="loading || page >= totalPages"
        class="rounded-xl border border-[#dce4da] bg-white px-4 py-2.5 text-sm font-bold text-ink shadow-sm transition hover:bg-paper disabled:cursor-not-allowed disabled:opacity-40">下一页</button>
    </div>
  </section>
</template>
