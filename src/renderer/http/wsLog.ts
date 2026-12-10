import type { WsEvent } from '../../shared/http/api'

export const WS_LOG_CAP = 1000

export const appendWsLog = (log: readonly WsEvent[], event: WsEvent): WsEvent[] => [...log, event].slice(-WS_LOG_CAP)
