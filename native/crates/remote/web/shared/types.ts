export type AgentKind = 'claude' | 'codex' | 'agy'
export type TabAgent = AgentKind | 'shell'

/** What a tool call in a chat did. */
export type ToolKind = 'agent' | 'shell' | 'edit' | 'create' | 'read' | 'search' | 'web' | 'todo' | 'mcp' | 'question' | 'other'
