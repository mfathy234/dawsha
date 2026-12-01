import { ipcRenderer } from 'electron'
import { AGENT_FEATURES_IPC, type AgentFeaturesApi } from '../shared/agentFeatures'

export function createAgentFeaturesPreload(): AgentFeaturesApi {
  return {
    list: () => ipcRenderer.invoke(AGENT_FEATURES_IPC.list),
    set: (request) => ipcRenderer.invoke(AGENT_FEATURES_IPC.set, request)
  }
}
