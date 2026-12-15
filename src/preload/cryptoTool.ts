import { ipcRenderer } from 'electron'
import { CRYPTO_IPC, type CryptoToolApi } from '../shared/cryptoTool'

export function createCryptoToolPreload(): CryptoToolApi {
  return {
    run: (request) => ipcRenderer.invoke(CRYPTO_IPC.run, request),
    keyPair: () => ipcRenderer.invoke(CRYPTO_IPC.keyPair),
    listKeys: () => ipcRenderer.invoke(CRYPTO_IPC.list),
    loadKey: (name) => ipcRenderer.invoke(CRYPTO_IPC.load, name),
    saveKey: (name, alg, data) => ipcRenderer.invoke(CRYPTO_IPC.save, name, alg, data),
    deleteKey: (name) => ipcRenderer.invoke(CRYPTO_IPC.remove, name)
  }
}
