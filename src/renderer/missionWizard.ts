import { MISSION_WORKERS, resolveWorkers, workerPreset, type WorkerRole } from '../shared/missionWorkers'
import { analyze, planImpact, sourceText, type Inventory } from '../shared/missionPlanning'
import { allowedPath, validatePlan, type MissionView, type Plan } from '../shared/missions'
import type { Settings } from '../shared/types'
import { api as grid } from './api'
import { confirmDialog } from './components/dialogs'

type Action = () => void | Promise<void>
const split = (text: string) => text.split(/[\n,]/).map(s => s.trim()).filter(Boolean)
const normalized = (path: string) => path.replaceAll('\\','/').replace(/\/$/,'')
const steps = ['Source','Repositories','Analysis','Milestones','Workers','Review']

function node<K extends keyof HTMLElementTagNameMap>(tag: K, text = '', css = '') {
  const el = document.createElement(tag)
  el.className = css
  el.textContent = text
  return el
}

function field(name: string, input: HTMLElement) {
  const el = node('label',name,'mission-field')
  input.setAttribute('aria-label',name)
  el.append(input)
  return el
}

function edit(name: string, value: string, update: (value: string) => void, rows = 0) {
  const input = rows ? node('textarea') : node('input')
  if (input instanceof HTMLTextAreaElement) input.rows = rows
  input.value = value
  input.oninput = () => update(input.value)
  return field(name,input)
}

function numberField(name: string, value: number, max: number, update: (value: number) => void, min = 1) {
  const input = node('input')
  input.type = 'number'
  input.min = String(min)
  input.max = String(max)
  input.value = String(value)
  input.oninput = () => update(input.valueAsNumber)
  return field(name,input)
}

function choice(name: string, options: [string,string][], value: string, update: (value: string) => void) {
  const input = node('select')
  for (const [id,title] of options) input.add(new Option(title,id))
  input.value = value
  input.onchange = () => update(input.value)
  return field(name,input)
}

function toggle(name: string, checked: boolean, update: (checked: boolean) => void) {
  const el = node('label','','mission-row')
  const input = node('input')
  input.type = 'checkbox'
  input.checked = checked
  input.onchange = () => update(input.checked)
  el.append(input,name)
  return el
}

function row(...children: HTMLElement[]) {
  const el = node('div','','mission-row')
  el.append(...children)
  return el
}

const hint = (text: string) => node('p',text,'mission-help')

async function readDocument(file: File) {
  if (file.size > 10_000_000) throw new Error('Choose a document under 10 MB.')
  if (/\.(txt|md|markdown)$/i.test(file.name)) return sourceText(await file.text())
  if (!/\.pdf$/i.test(file.name)) throw new Error('Choose Markdown, text or PDF.')
  const [pdf,worker] = await Promise.all([
    import('pdfjs-dist'), import('pdfjs-dist/build/pdf.worker.min.mjs?url')
  ])
  pdf.GlobalWorkerOptions.workerSrc = worker.default
  const loading = pdf.getDocument({data:await file.arrayBuffer(),disableFontFace:true,useWasm:false})
  try {
    const document = await loading.promise
    if (document.numPages > 150) throw new Error('Split the PDF into fewer than 151 pages.')
    let text = ''
    for (let i=1; i<=document.numPages; i++) {
      const page = await document.getPage(i)
      const content = await page.getTextContent()
      for (const part of content.items) {
        if ('str' in part) text += part.str + (part.hasEOL ? '\n' : '')
      }
      page.cleanup()
      if (text.length > 100_000) throw new Error('Split this PDF into smaller documents.')
      text += '\n'
    }
    if (!text.trim()) throw new Error('No selectable text found. Paste the document text instead.')
    return sourceText(text)
  } finally { await loading.destroy() }
}

export function missionWizard(
  host: HTMLElement,
  settings: Settings,
  saved: (id: string) => void,
  cancel: () => void,
  existing?: MissionView
) {
  const api = grid.missions
  const wizard = node('section','','mission-wizard')
  const error = node('p','','mission-error')
  error.setAttribute('role','alert')
  host.replaceChildren(wizard)
  const projects = settings.projects
  const ids = new Set(projects.filter(p => existing?.plan.tasks.some(t => normalized(t.repo) === normalized(p.folder))).map(p => p.id))
  const plan: Plan = existing ? structuredClone(existing.plan) : {
    title:'', constraints:'Change only the listed files. Preserve existing behavior outside the goal.',
    tasks:[], workers:[], parallel:1, reserve:20, retries:1, autonomy:'step', allowSwitch:false
  }
  let step = existing ? 1 : 0
  let source = ''
  let analyzed = ''
  let questions: string[] = []
  let repos: Inventory[] = []
  let taskIndex = 0
  let pending = false
  let issueProject = projects[0]?.id ?? ''
  let issueId = 1
  let prior: MissionView[] | undefined
  let importMode = 'document'
  const repoName = (repo: Inventory) => projects.find(p => p.id === [...ids][repos.indexOf(repo)])?.name ?? repo.root

  async function attempt(action: Action) {
    if (pending) return
    pending = true
    wizard.inert = true
    error.textContent = ''
    try { await action() }
    catch (e) {
      error.textContent = e instanceof Error ? e.message : 'Could not complete this step.'
      error.scrollIntoView({block:'nearest'})
    } finally { pending = false; wizard.inert = false }
  }

  function button(title: string, action: Action, primary = false) {
    const el = node('button',title,primary ? 'mission-primary' : '')
    el.type = 'button'
    el.onclick = () => void attempt(action)
    return el
  }

  function go(next: number) {
    step = next
    wizard.replaceChildren()
    const list = node('ol','','mission-steps')
    steps.forEach((name,i) => {
      const item = node('li',name,i === step ? 'active' : '')
      if (step === i) item.setAttribute('aria-current','step')
      list.append(item)
    })
    wizard.append(node('h2',existing ? 'Edit mission' : 'New mission'),list)
    const actions = node('div','','mission-actions')
    actions.append(button('Cancel',cancel))
    if (step > (existing ? 1 : 0)) actions.append(button('Back',() => go(step-1)))
    const nextButton = (title: string, action: Action) => actions.append(button(title,action,true))
    if (step === 0) {
      sourcePage()
      nextButton('Choose repositories',() => { source = sourceText(source); go(1) })
    } else if (step === 1) {
      repositoriesPage()
      nextButton('Analyze',inspect)
    } else if (step === 2) {
      analysisPage()
      nextButton('Edit milestones',() => { sourceText(plan.constraints); go(3) })
    } else if (step === 3) {
      taskPage()
      nextButton('Configure workers',() => {
        const invalid = plan.tasks.findIndex(t => !t.tests.length || !t.paths.length || !t.paths.every(allowedPath) ||
          !t.title.trim() || !t.milestone.trim() || !repos.some(r => t.repo === r.root))
        if (invalid !== -1) {
          taskIndex = invalid
          go(3)
          throw new Error('Provide a title, milestone, repository, relative paths and acceptance tests for this task.')
        }
        go(4)
      })
    } else if (step === 4) {
      workersPage()
      nextButton('Review plan',() => {
        if (plan.workers.length < 2) throw new Error('Choose at least two workers for independent review.')
        if (!plan.allowSwitch && plan.workers.filter(w => w.provider === plan.workers[0].provider).length < 2) {
          throw new Error('Choose two workers from your primary provider or allow provider switching.')
        }
        resolveWorkers(plan.workers,!!plan.allowSwitch)
        validatePlan(plan)
        sourceText(JSON.stringify(plan))
        go(5)
      })
    } else {
      reviewPage()
      nextButton('Save draft',async () => {
        if (existing && !await confirmReset(existing,plan)) return
        saved(await api.save(plan,[...ids],existing?.id,existing?.revision))
      })
    }
    wizard.append(error,actions)
    wizard.scrollTop = 0
  }

  function appendSource(text: string) {
    source = sourceText([source,text].filter(Boolean).join('\n\n'))
    go(0)
  }

  function sourcePage() {
    wizard.append(node('h3','What should this mission deliver?'),
      hint('Paste a goal or import a plan. Headings become milestones and unfinished list items become tasks. Review the extracted text before continuing.'),
      choice('Import from',[['document','Document'],['issue','GitHub issue or Azure work item'],['prior','Previous mission']],importMode,
        mode => { importMode = mode; go(0) }))
    if (importMode === 'document') {
      const file = node('input')
      file.type = 'file'
      file.multiple = true
      file.accept = '.md,.markdown,.txt,.pdf'
      file.onchange = () => void attempt(async () => {
        const files = Array.from(file.files ?? [])
        file.value = ''
        const parts: string[] = []
        for (const doc of files) parts.push(await readDocument(doc))
        if (parts.length) appendSource(parts.join('\n\n'))
      })
      wizard.append(field('Markdown, text or PDF',file))
    } else if (importMode === 'issue') {
      wizard.append(row(choice('Project',projects.map(p => [p.id,p.name]),issueProject,id => { issueProject = id }),
        numberField('Issue number',issueId,2147483647,id => { issueId = id }),
        button('Import issue',async () => {
          if (!issueProject || !Number.isSafeInteger(issueId) || issueId < 1) throw new Error('Select a project and enter an issue number.')
          const result = await grid.devops.workItem(issueProject,issueId)
          if (!result.ok) throw new Error(result.error)
          const item = result.value
          appendSource(['# ' + item.title,item.description,item.criteria].filter(Boolean).join('\n') + (!item.description && !item.criteria ? '\n- ' + item.title : ''))
          ids.add(issueProject)
        })))
    } else if (!prior) {
      wizard.append(button('Load saved missions',async () => { prior = await api.list(); go(0) }))
    } else {
      wizard.append(hint('Import unfinished tasks as a new plan. Previous branch history stays with the original mission.'))
      for (const m of prior) {
        const remaining = m.plan.tasks.filter((_,i) => m.tasks[i].state !== 'done')
        if (!remaining.length) continue
        wizard.append(button(m.plan.title + ' (' + remaining.length + ')',() => {
          appendSource(remaining.map(t => '# ' + t.milestone + '\n- ' + t.title).join('\n'))
        }))
      }
      if (!prior.some(m => m.tasks.some(t => t.state !== 'done'))) wizard.append(hint('No unfinished tasks found.'))
    }
    wizard.append(edit('Goal or plan',source,value => { source = value },10),
      hint('Planning runs locally. After approval, workers receive task details, constraints and committed contents of owned files. Remove credentials and private information.'))
  }

  function repositoriesPage() {
    wizard.append(node('h3','Choose up to ten repositories'),hint('Analysis reads committed filenames at the current HEAD. Uncommitted changes stay in your checkout.'))
    for (const p of projects) {
      const label = toggle(p.name,ids.has(p.id),on => on ? ids.add(p.id) : ids.delete(p.id))
      label.title = p.folder
      wizard.append(label)
    }
    if (!projects.length) wizard.append(hint('Add a Git repository to Dawsha first.'))
    wizard.append(edit('Constraints',plan.constraints,value => { plan.constraints = value },3))
  }

  async function inspect() {
    if (!ids.size || ids.size > 10) throw new Error('Choose one to ten repositories.')
    sourceText(plan.constraints)
    repos = await api.inspect([...ids])
    if (new Set(repos.map(r => r.root)).size !== repos.length) throw new Error('Select each repository only once.')
    const fingerprint = JSON.stringify([source,repos.map(r => [r.root,r.head])])
    if (!existing && fingerprint !== analyzed) {
      const draft = analyze(source,repos)
      plan.tasks = draft.tasks
      questions = draft.questions
      plan.title = source.match(/^#+\s+(.+)$/m)?.[1] ?? plan.tasks[0].title
      taskIndex = 0
      analyzed = fingerprint
    }
    for (const task of plan.tasks) {
      if (!task.repo && repos.length === 1) task.repo = repos[0].root
      if (task.repo && !repos.some(r => r.root === task.repo)) {
        task.repo = ''
        task.paths = []
        task.tests = []
      }
    }
    plan.bases = Object.fromEntries(repos.map(r => [r.root,r.head]))
    if (!plan.workers.length && !existing) {
      plan.workers = ['claude-implementer','claude-reviewer'].flatMap(id => {
        const preset = workerPreset(id)
        return preset ? [{id,provider:preset.provider,model:preset.model}] : []
      })
    }
    plan.workers = plan.workers.filter(w => workerPreset(w.id,w.provider))
    go(2)
  }

  function analysisPage() {
    wizard.append(edit('Mission name',plan.title,value => { plan.title = value }))
    for (const repo of repos) wizard.append(hint(repoName(repo) + ' · ' + repo.files.length + ' tracked files · ' + repo.head.slice(0,9)))
    const matches = plan.tasks.filter(t => t.paths.length && t.repo).length
    wizard.append(node('h3',matches + ' of ' + plan.tasks.length + ' tasks matched files'),
      hint('File suggestions use paths and names. Verify ownership, dependencies and estimates in the next step.'))
    if (questions.length) {
      wizard.append(node('h3','Questions to resolve'))
      for (const q of questions.slice(0,30)) wizard.append(hint(q))
      if (questions.length > 30) wizard.append(hint('Plus ' + (questions.length-30) + ' more. Review the source before proceeding.'))
    }
    wizard.append(edit('Constraints and answers',plan.constraints,value => { plan.constraints = value },4))
  }

  function taskPage() {
    const task = plan.tasks[taskIndex]
    const add = button('Add task',() => {
      if (plan.tasks.length >= 250) throw new Error('Split this mission into smaller plans.')
      let n = plan.tasks.length+1
      while (plan.tasks.some(t => t.id === 't'+n)) n++
      plan.tasks.push({id:'t'+n,title:'',milestone:task.milestone,repo:task.repo,needs:[],paths:[],tests:[],minutes:30,quota:5})
      taskIndex = plan.tasks.length-1
      go(3)
    })
    const remove = button('Remove task',async () => {
      if (plan.tasks.some(t => t.needs.includes(task.id))) throw new Error('Remove dependent links before removing this task.')
      const name = task.title.trim() || task.id
      if (!await confirmDialog({ title: `Remove ${name}?`, body: `${name} and its files, criteria and estimates leave this plan. Nothing in your repository changes.`, confirmLabel: `Remove ${name}` })) return
      plan.tasks.splice(taskIndex,1)
      taskIndex = Math.min(taskIndex,plan.tasks.length-1)
      go(3)
    })
    remove.disabled = plan.tasks.length === 1
    wizard.append(row(choice('Task',plan.tasks.map(t => [t.id,t.id+' · '+t.title]),task.id,id => {
      taskIndex = plan.tasks.findIndex(t => t.id === id)
      go(3)
    }),add,remove))
    wizard.append(edit('Task title',task.title,v => { task.title = v }),
      row(edit('Milestone',task.milestone,v => { task.milestone = v }),
        choice('Repository',[['','Choose a repository'],...repos.map((r):[string,string] => [r.root,repoName(r)])],task.repo,
          v => { if (task.repo && task.repo !== v) task.paths = []; task.repo = v; go(3) })),
      edit('Owned files',task.paths.join('\n'),v => { task.paths = split(v) },2),
      hint('List exact paths relative to the repository, one per line. Include any new files.'),
      edit('Acceptance tests',task.tests.join('\n'),v => { task.tests = v.split('\n').map(line => line.trim()).filter(Boolean) },3),
      hint('Give the reviewer a check per line. These are criteria, not shell commands.'),
      edit('Depends on task IDs',task.needs.join(', '),v => { task.needs = [...new Set(split(v))] }),
      row(numberField('Estimated minutes',task.minutes,10080,v => { task.minutes = v }),
        numberField('Estimated quota (%)',task.quota,100,v => { task.quota = v })))
  }

  function workersPage() {
    wizard.append(node('h3','Who works on this mission'),
      hint('Pick at least two: one to do the work and a different one to review it. Each worker is a Claude or Codex session with a fixed job.'))
    const groups: Array<[string,WorkerRole]> = [['Does the work','implement'],['Reviews it','review']]
    for (const [title,role] of groups) {
      wizard.append(node('h3',title))
      for (const preset of MISSION_WORKERS.filter(p => p.role === role)) {
        const selected = plan.workers.some(w => w.id === preset.id)
        const name = [preset.name,preset.model].filter(Boolean).join(' · ')
        wizard.append(toggle(name,selected,on => {
          plan.workers = on ? [...plan.workers,{id:preset.id,provider:preset.provider,model:preset.model}] :
            plan.workers.filter(w => w.id !== preset.id)
          go(4)
        }))
      }
    }
    const primary = workerPreset(plan.workers[0]?.id ?? '')
    if (primary) wizard.append(hint('Primary worker · '+primary.name))
    wizard.append(row(numberField('Concurrent jobs',plan.parallel,plan.workers.length,v => { plan.parallel = v }),
      numberField('Quota reserve (%)',plan.reserve,99,v => { plan.reserve = v },0),
      numberField('Retries',plan.retries,3,v => { plan.retries = v },0)),
      choice('Execution',[['step','Pause after each assignment'],['continuous','Continue while ready']],plan.autonomy,
        v => { plan.autonomy = v === 'continuous' ? 'continuous' : 'step' }),
      toggle('Allow automatic switching between selected providers',!!plan.allowSwitch,v => { plan.allowSwitch = v }),
      hint('Quota is an estimate. Stale readings prevent assignment. No paid API fallback.'))
  }

  function reviewPage() {
    wizard.append(node('h3',plan.title),hint(plan.constraints))
    const count = plan.tasks.length
    const minutes = plan.tasks.reduce((sum,t) => sum+t.minutes,0)
    const workers = plan.workers.map(w => workerPreset(w.id)?.name ?? w.id)
    wizard.append(hint(count+' tasks · '+minutes+' estimated minutes · '+plan.parallel+' concurrent jobs'),
      hint(workers.join(', ')+' · '+plan.reserve+'% reserve · '+plan.retries+' retries'),
      hint((plan.autonomy === 'step' ? 'Pause after each assignment' : 'Continue while ready')+' · '+
        (plan.allowSwitch ? 'Automatic provider switching' : 'Manual provider switching')))
    if (existing) {
      const changes = planImpact(existing.plan,plan)
      wizard.append(node('h3','Changes to this mission'),
        hint('Saving replaces this plan. Changed tasks and their dependents return to the queue. Unaffected checkpoints are retained. Approval is required again.'),
        hint(changes.length ? 'Changed tasks and dependents · '+changes.join(', ') : 'Task definitions are unchanged.'))
    }
    for (const t of plan.tasks) {
      const card = node('div','','mission-card')
      card.append(node('h4',t.id+' · '+t.milestone+' · '+t.title),hint(t.repo+' · '+t.paths.join(', ')),
        hint('Checks · '+t.tests.join(' / ')),
        hint((t.needs.length ? 'After '+t.needs.join(', ') : 'Ready')+' · '+t.minutes+' min · '+t.quota+'% estimated quota'))
      wizard.append(card)
    }
    wizard.append(hint('Saving a draft starts no workers. Approve separately after reviewing the plan.'))
  }

  go(step)
}

/** Saving an edited plan sends changed tasks and the ones after them back to the queue: ask first when that clears finished work, and name it. */
async function confirmReset(existing: MissionView, plan: Plan): Promise<boolean> {
  const reset = new Set(planImpact(existing.plan,plan))
  const lost = existing.plan.tasks.filter((t,i) => reset.has(t.id) && (existing.tasks[i]?.checkpoint || existing.tasks[i]?.state === 'done'))
  if (!lost.length) return true
  const names = lost.map(t => t.title.trim() || t.id)
  const one = names.length === 1
  return confirmDialog({
    title: one ? `Reset ${names[0]}?` : `Reset ${names.length} finished tasks?`,
    body: `Saving these changes sends ${names.join(', ')} back to the queue and clears ${one ? 'its' : 'their'} checkpoint and review. Branches already created under mission/ stay in your repository.`,
    confirmLabel: one ? `Reset ${names[0]}` : `Reset ${names.length} tasks`
  })
}
