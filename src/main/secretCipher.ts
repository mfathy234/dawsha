import { safeStorage } from 'electron'

export const secretCipher = {
  encryptString(value: string): Buffer {
    if (!safeStorage.isEncryptionAvailable() || (process.platform === 'linux' && safeStorage.getSelectedStorageBackend() === 'basic_text')) {
      throw new Error('Secure OS credential storage is unavailable.')
    }
    return safeStorage.encryptString(value)
  },
  decryptString(value: Buffer): string { return safeStorage.decryptString(value) }
}
