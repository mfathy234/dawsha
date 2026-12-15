import { ipcMain, safeStorage, type BrowserWindow } from 'electron'
import { CRYPTO_IPC, validateCryptoRequest, type SavedKeyData } from '../shared/cryptoTool'
import { generateRsaPair, runCrypto } from './cryptoTool'
import { SavedKeys } from './cryptoKeys'

const str = (value: unknown, limit: number): string => {
  if (typeof value !== 'string' || value.length > limit) throw new Error('The request is not valid.')
  return value
}

function savedData(value: unknown): SavedKeyData {
  if (!value || typeof value !== 'object') throw new Error('The request is not valid.')
  const v = value as Record<string, unknown>
  if (v.keyFormat !== 0 && v.keyFormat !== 1) throw new Error('The request is not valid.')
  return { keyFormat: v.keyFormat, key: str(v.key, 4096), passphrase: str(v.passphrase, 4096), salt: str(v.salt, 4096), iterations: str(v.iterations, 16), publicKey: str(v.publicKey, 16384), privateKey: str(v.privateKey, 16384) }
}

export function registerCryptoToolIpc(getWindow: () => BrowserWindow | null, userData: string): () => Promise<void> {
  const keys = new SavedKeys(userData, {
    available: () => safeStorage.isEncryptionAvailable() && (process.platform !== 'linux' || safeStorage.getSelectedStorageBackend() !== 'basic_text'),
    encrypt: (text) => safeStorage.encryptString(text),
    decrypt: (data) => safeStorage.decryptString(data)
  })
  const handle = (channel: string, run: (...args: unknown[]) => unknown): void => {
    ipcMain.handle(channel, (event, ...args: unknown[]) => {
      const window = getWindow()
      if (!window || window.isDestroyed() || event.sender !== window.webContents || event.senderFrame !== window.webContents.mainFrame) throw new Error('This tool only answers the app window')
      return run(...args)
    })
  }
  handle(CRYPTO_IPC.run, (request) => {
    const valid = validateCryptoRequest(request)
    return typeof valid === 'string' ? { ok: false, error: valid, soft: false } : runCrypto(valid)
  })
  handle(CRYPTO_IPC.keyPair, async () => {
    try {
      return { ok: true, ...(await generateRsaPair()) }
    } catch {
      return { ok: false, error: "Couldn't generate a key pair." }
    }
  })
  handle(CRYPTO_IPC.list, () => keys.list())
  handle(CRYPTO_IPC.load, (name) => keys.load(str(name, 100)))
  handle(CRYPTO_IPC.save, (name, alg, data) => keys.save(str(name, 100), str(alg, 40), savedData(data)))
  handle(CRYPTO_IPC.remove, (name) => keys.remove(str(name, 100)))
  return async () => {
    for (const channel of Object.values(CRYPTO_IPC)) ipcMain.removeHandler(channel)
    await keys.flush()
  }
}
