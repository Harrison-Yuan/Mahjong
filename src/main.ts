import { createApp } from 'vue'
import App from './App.vue'
import './styles/global.css'

// Android WebView 不实现 env(safe-area-inset-*)，安全区由原生层补成 WebView 内边距，
// 这里关掉 CSS 侧的安全区变量，避免两套机制叠成双份留白。
if (/Android/i.test(navigator.userAgent)) {
  document.documentElement.classList.add('is-android')
}

createApp(App).mount('#app')
