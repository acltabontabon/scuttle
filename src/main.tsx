import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'

import { App } from '@/app/App'
import { StoreProvider } from '@/app/store'
import { UpdateProvider } from '@/features/updates/UpdateProvider'

import '@/styles/base.css'

const root = document.getElementById('scuttle-root')
if (!root) throw new Error('No element to draw in')

createRoot(root).render(
  <StrictMode>
    <StoreProvider>
      <UpdateProvider>
        <App />
      </UpdateProvider>
    </StoreProvider>
  </StrictMode>,
)
