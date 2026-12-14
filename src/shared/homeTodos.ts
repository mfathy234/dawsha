/** The owner's own to-dos on Home, kept on this PC next to the plans the agents work through. */
export interface HomeTodo {
  id: string
  text: string
  done: boolean
  /** The project it belongs to, or null for a general one. */
  projectId: string | null
  createdAt: number
}

const MAX_TODOS = 300
const MAX_TEXT = 300

export function sanitizeHomeTodos(value: unknown, projectIds: ReadonlySet<string>): HomeTodo[] {
  if (!Array.isArray(value)) return []
  const seen = new Set<string>()
  const todos: HomeTodo[] = []
  for (const item of value) {
    if (typeof item !== 'object' || item === null) continue
    const raw = item as Record<string, unknown>
    const id = typeof raw.id === 'string' ? raw.id.slice(0, 64) : ''
    const text = typeof raw.text === 'string' ? raw.text.trim().slice(0, MAX_TEXT) : ''
    if (!id || !text || seen.has(id)) continue
    seen.add(id)
    const projectId = typeof raw.projectId === 'string' && projectIds.has(raw.projectId) ? raw.projectId : null
    const createdAt = typeof raw.createdAt === 'number' && Number.isFinite(raw.createdAt) ? raw.createdAt : 0
    todos.push({ id, text, done: raw.done === true, projectId, createdAt })
    if (todos.length >= MAX_TODOS) break
  }
  return todos
}

/** Adds a to-do at the top; blank text adds nothing. */
export function addHomeTodo(todos: readonly HomeTodo[], text: string, projectId: string | null, id: string, now: number): HomeTodo[] {
  const clean = text.trim().slice(0, MAX_TEXT)
  return clean ? [{ id, text: clean, done: false, projectId, createdAt: now }, ...todos].slice(0, MAX_TODOS) : [...todos]
}

export const toggleHomeTodo = (todos: readonly HomeTodo[], id: string): HomeTodo[] => todos.map(todo => todo.id === id ? { ...todo, done: !todo.done } : todo)

export const removeHomeTodo = (todos: readonly HomeTodo[], id: string): HomeTodo[] => todos.filter(todo => todo.id !== id)

export const clearDoneHomeTodos = (todos: readonly HomeTodo[]): HomeTodo[] => todos.filter(todo => !todo.done)

/** Moves a to-do to `index` in the final order, clamped to the list (dragging onto a row takes its place). */
export function moveHomeTodo(todos: readonly HomeTodo[], id: string, index: number): HomeTodo[] {
  const from = todos.findIndex(todo => todo.id === id)
  const to = Math.max(0, Math.min(todos.length - 1, index))
  if (from < 0 || to === from) return [...todos]
  const next = [...todos]
  const [moved] = next.splice(from, 1)
  next.splice(to, 0, moved)
  return next
}
