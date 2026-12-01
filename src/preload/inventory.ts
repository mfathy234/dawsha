import { ipcRenderer } from 'electron'
import { INVENTORY_IPC, type InventoryApi } from '../shared/chatInventory'

export function createInventoryPreload(): InventoryApi {
  return {
    read: (request) => ipcRenderer.invoke(INVENTORY_IPC.read, request)
  }
}
