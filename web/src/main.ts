import { mount } from 'svelte'
import './app.css'
import { registerSW } from 'virtual:pwa-register'
import App from './App.svelte'
import { update } from './lib/update.svelte'

const app = mount(App, {
  target: document.getElementById('app')!,
})

// Offline support (O2, O3). An update waits until the user reloads.
const updateSW = registerSW({
  onNeedRefresh() {
    update.apply = () => void updateSW(true)
    update.ready = true
  },
})

export default app
