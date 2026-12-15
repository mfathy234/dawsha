import { store } from '../state'
import type { EditorModule } from './editorApi'

type Engine = 'monaco' | 'codemirror'

const modules = new Map<Engine, Promise<EditorModule>>()

const engineSetting = (): Engine => store.state.settings.filesEditor

/** The editor bundle loads the first time a file is opened, so startup stays as fast as before. The one place that picks the implementation. */
export function loadEditorModule(): Promise<EditorModule> {
  const engine = engineSetting()
  let loading = modules.get(engine)
  if (!loading) {
    loading = (engine === 'monaco' ? import('./monaco/module').then((module) => module.loadMonacoModule()) : import('./editor') as Promise<EditorModule>).catch((error: Error) => {
      modules.delete(engine)
      throw error
    })
    modules.set(engine, loading)
  }
  return loading
}
