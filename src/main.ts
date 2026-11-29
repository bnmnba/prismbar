import { createApp } from 'vue'
import { listen } from '@tauri-apps/api/event'
import './styles/tokens.css'
import App from './App.vue'
import { setLocale } from './i18n'
import type { Lang } from './i18n'
import { APP_LANGUAGE_CHANGED, getLanguage } from './services/systemService'

/**
 * 语言必须在**第一次渲染之前**定下来（ADR-020 §4）：面板、遮屏、贴图这些页面
 * 都是"一出来就要读字"的，先按默认中文画一帧再换字，会闪一下。
 *
 * 读不到（浏览器里直接开 dev server，没有 Tauri）就按浏览器语言给一个近似值——
 * 那只影响开发观感，真机上这条命令只在存档与系统语言都不可用时才失败。
 */
async function resolveLanguage(): Promise<Lang> {
  try {
    return await getLanguage()
  } catch (error) {
    console.error('[prismbar] 读取界面语言失败，按浏览器语言显示', error)
    return navigator.language.toLowerCase().startsWith('zh') ? 'zh' : 'en'
  }
}

async function start(): Promise<void> {
  setLocale(await resolveLanguage())

  // 语言变了不重开窗口：每个窗口（面板、覆盖层、遮屏、工具窗、贴图）都挂着这一条，
  // 收到就换字——`t()` 读 `locale`，正渲染着的页面自己会重画。
  try {
    await listen<Lang>(APP_LANGUAGE_CHANGED, (event) => setLocale(event.payload))
  } catch (error) {
    console.error('[prismbar] 订阅语言变更失败', error)
  }

  createApp(App).mount('#app')
}

void start()
