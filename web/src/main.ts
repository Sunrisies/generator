import { createApp } from 'vue'
import App from './App.vue'
// 字体本地打包，不依赖 Google Fonts（国内访问会失败导致回退到系统字体）
import '@fontsource-variable/manrope'
import '@fontsource/dm-mono/400.css'
import '@fontsource/dm-mono/500.css'
import './style.css'

createApp(App).mount('#app')
