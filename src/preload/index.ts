import { createApi, type ApiTransport } from '@shared/api'
import { contextBridge, ipcRenderer, webFrame } from 'electron'

const transport: ApiTransport = {
    async invoke<T>(channel: string, ...args: unknown[]): Promise<T> {
        const res = await ipcRenderer.invoke(channel, ...args)
        if (res && typeof res === 'object' && '__error' in res) throw new Error((res as { __error: string }).__error)
        return res as T
    },
    send: (channel, ...args) => ipcRenderer.send(channel, ...args),
    on(channel, listener) {
        const wrapped = (_event: Electron.IpcRendererEvent, ...args: unknown[]) => (listener as (...a: unknown[]) => void)(...args)
        ipcRenderer.on(channel, wrapped)
        return () => ipcRenderer.removeListener(channel, wrapped)
    },
    setZoomFactor: factor => webFrame.setZoomFactor(factor),
}

const api = createApi(transport)

export type { Api } from '@shared/api'

contextBridge.exposeInMainWorld('api', api)
