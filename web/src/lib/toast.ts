export type ToastTone = 'success' | 'info' | 'error'

export interface ToastPayload {
  title: string
  subtitle?: string
  tone?: ToastTone
  actionLabel?: string
  onAction?: () => void
}

type Listener = (toast: ToastPayload) => void

const listeners = new Set<Listener>()

export function subscribeToast(listener: Listener): () => void {
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
  }
}

export function notifyToast(payload: ToastPayload) {
  for (const listener of listeners) {
    listener(payload)
  }
}
