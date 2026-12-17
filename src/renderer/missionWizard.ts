import { MISSION_TEXT_CHARS } from '../shared/missionLimits'
import { MISSION_WORKERS, resolveWorkers, workerPreset, type WorkerRole } from '../shared/missionWorkers'
import { analyze, planImpact, screenText, sourceText, type Inventory } from '../shared/missionPlanning'
import { allowedPath, validatePlan, type MissionTask, type MissionView, type Plan } from '../shared/missions'
import type { Settings } from '../shared/types'
import { api as grid } from './api'
import { confirmDialog } from './components/dialogs'
import { selectMenu } from './components/selectMenu'
import { readDocument } from './missionDocument'

type Action = () => void | Promise<void>
const split = (text: string) => text.split(/[\n,]/).map(s => s.trim()).filter(Boolean)
const lines = (text: string) => text.split('\n').map(s => s.trim()).filter(Boolean)
const normalized = (path: string) => path.replaceAll('\\','/').replace(/\/$/,'')
const firstLine = (text: string) => text.trim().split('\n')[0]
const plural = (count: number, word: string) => `${count} ${word}${count === 1 ? '' : 's'}`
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
  input.dir = 'auto'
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
  input.setAttribute('aria-label',name)
  input.onchange = () => update(input.value)
  const el = node('div','','mission-field')
  el.append(node('span',name),selectMenu(input))
  return el
}

function toggle(name: string, checked: boolean, update: (checked: boolean) => void, detail = '') {
  const el = node('label','','mission-check')
  const input = node('input')
  input.type = 'checkbox'
  input.checked = checked
  input.onchange = () => update(input.checked)
  const text = node('span',name)
  if (detail) {
    input.setAttribute('aria-label',name)
    text.append(node('small',detail))
  }
  el.append(input,text)
  return el
}

function box(css: string, ...children: HTMLElement[]) {
  const el = node('div','',css)
  el.append(...children)
  return el
}
const row = (...children: HTMLElement[]) => box('mission-row',...children)
const hint = (text: string) => node('p',text,'mission-help')

export function missionWizard(
  host: HTMLElement,
  settings: Settings,
  saved: (id: string) => void,
  cancel: () => void,
  existing?: MissionView
) {
  const api = grid.missions
  const wizard = node('section','','mission-wizard')
  const body = node('div','','mission-body')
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
  let importedFiles = ''
  let importedLimits = ''
  let analyzed = ''
  let filter = ''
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
    } finally { pending = false; wizard.inert = false }
  }

  function button(title: string, action: Action, primary = false, css = '') {
    const el = node('button',title,`btn ${primary ? 'primary' : css}`)
    el.type = 'button'
    el.onclick = () => void attempt(action)
    return el
  }

  function stepList() {
    const list = node('ol','','mission-steps')
    steps.forEach((name,i) => {
      const item = node('li','',i === step ? 'active' : i < step ? 'done' : '')
      const number = node('span',String(i+1),'mission-step-number')
      number.setAttribute('aria-hidden','true')
      if (i === step) item.setAttribute('aria-current','step')
      if (i < step && i >= (existing ? 1 : 0)) {
        const back = node('button','')
        back.type = 'button'
        back.onclick = () => void attempt(() => go(i))
        back.append(number,name)
        item.append(back)
      } else item.append(number,name)
      list.append(item)
    })
    return list
  }

  function go(next: number) {
    const scroll = next === step ? body.scrollTop : 0
    step = next
    body.replaceChildren()
    const actions = node('div','','mission-actions')
    actions.append(button('Cancel',cancel,false,'ghost'))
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
      nextButton('Edit milestones',() => { screenText(plan.constraints); go(3) })
    } else if (step === 3) {
      taskPage()
      nextButton('Configure workers',checkTasks)
    } else if (step === 4) {
      workersPage()
      nextButton('Review plan',checkWorkers)
    } else {
      reviewPage()
      nextButton('Save draft',async () => {
        if (existing && !await confirmReset(existing,plan)) return
        saved(await api.save(plan,[...ids],existing?.id,existing?.revision))
      })
    }
    const header = box('mission-head',node('h2',existing ? 'Edit mission' : 'New mission'),stepList())
    wizard.replaceChildren(header,body,box('mission-foot',error,actions))
    body.scrollTop = scroll
  }

  function checkTasks() {
    const invalid = plan.tasks.findIndex(t => !complete(t))
    if (invalid !== -1) {
      taskIndex = invalid
      go(3)
      throw new Error('Provide a description, milestone, repository, relative paths and acceptance tests for this task.')
    }
    go(4)
  }

  function complete(t: MissionTask) {
    return !!t.tests.length && !!t.paths.length && t.paths.every(allowedPath) &&
      !!t.title.trim() && !!t.milestone.trim() && repos.some(r => t.repo === r.root)
  }

  function checkWorkers() {
    if (plan.workers.length < 2) throw new Error('Choose at least two workers for independent review.')
    if (!plan.allowSwitch && plan.workers.filter(w => w.provider === plan.workers[0].provider).length < 2) {
      throw new Error('Choose two workers from your primary provider or allow provider switching.')
    }
    resolveWorkers(plan.workers,!!plan.allowSwitch)
    validatePlan(plan)
    screenText(JSON.stringify(plan))
    go(5)
  }

  function appendSource(text: string) {
    source = sourceText([source,text].filter(Boolean).join('\n\n'))
  }

  /** What the text will turn into, so an import is visibly successful before moving on. */
  function summarize(target: HTMLElement) {
    target.replaceChildren()
    if (!source.trim()) return
    try {
      const {tasks} = analyze(source,[{root:'',head:'',files:[]}])
      const checks = tasks.reduce((sum,t) => sum+t.tests.length,0)
      const prefix = importedFiles ? `Imported ${importedFiles} · ` : ''
      const list = node('ul')
      for (const t of tasks.slice(0,5)) {
        const item = node('li',firstLine(t.title))
        item.dir = 'auto'
        list.append(item)
      }
      if (tasks.length > 5) list.append(node('li',`and ${tasks.length-5} more`))
      target.append(node('strong',`${prefix}${plural(tasks.length,'task')} · ${plural(checks,'acceptance check')}`),list)
    } catch (e) {
      target.append(hint(e instanceof Error ? e.message : 'No tasks found yet.'))
    }
  }

  function documentImport() {
    const file = node('input','','sr-only')
    file.type = 'file'
    file.multiple = true
    file.accept = '.md,.markdown,.txt,.pdf'
    file.tabIndex = -1
    file.setAttribute('aria-label','Markdown, text or PDF')
    file.onchange = () => void attempt(async () => {
      const files = Array.from(file.files ?? [])
      file.value = ''
      if (!files.length) return
      const parts: string[] = []
      for (const doc of files) parts.push(await readDocument(doc))
      appendSource(parts.join('\n\n'))
      importedFiles = files.map(f => f.name).join(', ')
      go(0)
    })
    const pick = node('button','Choose document','btn')
    pick.type = 'button'
    pick.onclick = () => file.click()
    return box('mission-row',pick,file,node('small','Markdown, text or PDF, under 10 MB'))
  }

  function issueImport() {
    return row(choice('Project',projects.map(p => [p.id,p.name]),issueProject,id => { issueProject = id }),
      numberField('Issue number',issueId,2147483647,id => { issueId = id }),
      button('Import issue',async () => {
        if (!issueProject || !Number.isSafeInteger(issueId) || issueId < 1) throw new Error('Select a project and enter an issue number.')
        const result = await grid.devops.workItem(issueProject,issueId)
        if (!result.ok) throw new Error(result.error)
        const item = result.value
        appendSource(['# ' + item.title,item.description || '- ' + item.title,
          item.criteria && '## Acceptance criteria\n' + item.criteria].filter(Boolean).join('\n\n'))
        importedFiles = 'issue ' + issueId
        ids.add(issueProject)
        go(0)
      }))
  }

  function priorImport() {
    if (!prior) return button('Load saved missions',async () => { prior = await api.list(); go(0) })
    const el = box('mission-group',hint('Import unfinished tasks as a new plan. Previous branch history stays with the original mission.'))
    for (const m of prior) {
      const remaining = m.plan.tasks.filter((_,i) => m.tasks[i].state !== 'done')
      if (!remaining.length) continue
      el.append(button(m.plan.title + ' (' + remaining.length + ')',() => {
        appendSource(remaining.map(taskMarkdown).join('\n\n'))
        importedFiles = m.plan.title
        go(0)
      }))
    }
    if (!prior.some(m => m.tasks.some(t => t.state !== 'done'))) el.append(hint('No unfinished tasks found.'))
    return el
  }

  function sourcePage() {
    const summary = node('div','','mission-summary')
    summary.setAttribute('role','status')
    const goal = edit('Goal or plan',source,value => { source = value; importedFiles = ''; summarize(summary) },12)
    body.append(node('h3','What should this mission deliver?'),
      hint('Paste a goal or import a plan. Headings become milestones, list items become tasks, and acceptance criteria and scope sections are read with them.'),
      choice('Import from',[['document','Document'],['issue','GitHub issue or Azure work item'],['prior','Previous mission']],importMode,
        mode => { importMode = mode; go(0) }),
      importMode === 'document' ? documentImport() : importMode === 'issue' ? issueImport() : priorImport(),
      summary, goal,
      hint('Planning runs locally. After approval, workers receive task details, constraints and committed contents of owned files. Remove credentials and private information.'))
    summarize(summary)
  }

  function repositoriesPage() {
    const count = node('small')
    const list = node('div','','mission-repos')
    const empty = hint('No repository matches that search.')
    const recount = () => { count.textContent = `${ids.size} of 10 selected` }
    const rows = projects.map(p => {
      const el = toggle(p.name,ids.has(p.id),on => { if (on) ids.add(p.id); else ids.delete(p.id); recount() },p.folder)
      el.title = p.folder
      return {el,text:(p.name+' '+p.folder).toLowerCase()}
    })
    const apply = () => {
      for (const r of rows) r.el.hidden = !r.text.includes(filter.toLowerCase())
      empty.hidden = !rows.length || rows.some(r => !r.el.hidden)
    }
    list.append(...rows.map(r => r.el),empty)
    const search = edit('Search repositories',filter,value => { filter = value; apply() })
    body.append(node('h3','Choose up to ten repositories'),
      hint('Analysis reads committed filenames at the current HEAD. Uncommitted changes stay in your checkout.'),
      search, count, list)
    if (!projects.length) body.append(hint('Add a Git repository to Dawsha first.'))
    body.append(edit('Constraints',plan.constraints,value => { plan.constraints = value },3))
    recount()
    apply()
  }

  async function inspect() {
    if (!ids.size || ids.size > 10) throw new Error('Choose one to ten repositories.')
    screenText(plan.constraints)
    repos = await api.inspect([...ids])
    if (new Set(repos.map(r => r.root)).size !== repos.length) throw new Error('Select each repository only once.')
    const fingerprint = JSON.stringify([source,repos.map(r => [r.root,r.head])])
    if (!existing && fingerprint !== analyzed) {
      const draft = analyze(source,repos)
      plan.tasks = draft.tasks
      questions = draft.questions
      plan.title = draft.title
      addLimits(draft.constraints)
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

  /** Scope and background from the document travel to the workers as constraints (16,000 characters at most). */
  function addLimits(found: string) {
    const own = importedLimits ? plan.constraints.replace('\n' + importedLimits,'') : plan.constraints
    const merged = [own,found].filter(Boolean).join('\n')
    const fits = merged.length <= MISSION_TEXT_CHARS
    plan.constraints = fits ? merged : own
    importedLimits = fits ? found : ''
    if (!fits) questions = [...questions,'The document scope is too long to copy. Summarize it in the constraints.']
  }

  function analysisPage() {
    body.append(edit('Mission name',plan.title,value => { plan.title = value }))
    for (const repo of repos) body.append(hint(repoName(repo) + ' · ' + repo.files.length + ' tracked files · ' + repo.head.slice(0,9)))
    const matches = plan.tasks.filter(t => t.paths.length && t.repo).length
    body.append(node('h3',matches + ' of ' + plan.tasks.length + ' tasks matched files'),
      hint('File suggestions use paths and names. Verify ownership, dependencies and estimates in the next step.'))
    if (questions.length) {
      body.append(node('h3','Questions to resolve'))
      for (const q of questions.slice(0,30)) body.append(hint(q))
      if (questions.length > 30) body.append(hint('Plus ' + (questions.length-30) + ' more. Review the source before proceeding.'))
    }
    body.append(edit('Constraints and answers',plan.constraints,value => { plan.constraints = value },5))
  }

  function taskPage() {
    const task = plan.tasks[taskIndex]
    const list = node('nav','','mission-tasks')
    list.setAttribute('aria-label','Tasks')
    let current: HTMLElement | undefined
    plan.tasks.forEach((t,i) => {
      const el = node('button','',i === taskIndex ? 'selected' : '')
      el.type = 'button'
      el.setAttribute('aria-current',String(i === taskIndex))
      const name = node('span',firstLine(t.title) || 'Untitled task')
      name.dir = 'auto'
      el.append(node('code',t.id),name,node('small',complete(t) ? t.milestone : 'Needs details'))
      el.onclick = () => void attempt(() => { taskIndex = i; go(3) })
      if (i === taskIndex) current = name
      list.append(el)
    })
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
      const name = firstLine(task.title) || task.id
      if (!await confirmDialog({ title: `Remove ${name}?`, body: `${name} and its files, criteria and estimates leave this plan. Nothing in your repository changes.`, confirmLabel: `Remove ${name}` })) return
      plan.tasks.splice(taskIndex,1)
      taskIndex = Math.min(taskIndex,plan.tasks.length-1)
      go(3)
    },false,'ghost')
    remove.disabled = plan.tasks.length === 1
    body.append(box('mission-split',box('mission-group',list,row(add,remove)),taskEditor(task,value => {
      if (current) current.textContent = firstLine(value) || 'Untitled task'
    })))
  }

  function taskEditor(task: MissionTask, renamed: (value: string) => void) {
    return box('mission-group',
      edit('Task description',task.title,v => { task.title = v; renamed(v) },5),
      row(edit('Milestone',task.milestone,v => { task.milestone = v }),
        choice('Repository',[['','Choose a repository'],...repos.map((r):[string,string] => [r.root,repoName(r)])],task.repo,
          v => { if (task.repo && task.repo !== v) task.paths = []; task.repo = v; go(3) })),
      edit('Owned files',task.paths.join('\n'),v => { task.paths = split(v) },3),
      hint('List exact paths relative to the repository, one per line. Include any new files.'),
      edit('Acceptance tests',task.tests.join('\n'),v => { task.tests = lines(v) },4),
      hint('Give the reviewer a check per line. These are criteria, not shell commands.'),
      edit('Verification command (optional)',task.verifyCommand ?? '',v => { setVerifyCommand(task,v) }),
      hint('Runs on this computer after the worker saves its result, in a clean checkout of that result without installed dependencies. If it fails, the worker sees the output and tries again. 60 second limit.'),
      edit('Depends on task IDs',task.needs.join(', '),v => { task.needs = [...new Set(split(v))] }),
      row(numberField('Estimated minutes',task.minutes,10080,v => { task.minutes = v }),
        numberField('Estimated quota (%)',task.quota,100,v => { task.quota = v })))
  }

  function workersPage() {
    body.append(node('h3','Who works on this mission'),
      hint('Pick at least two: one to do the work and a different one to review it. Each worker is a Claude, Codex or Antigravity session with a fixed job.'))
    const groups: Array<[string,WorkerRole]> = [['Does the work','implement'],['Reviews it','review']]
    for (const [title,role] of groups) {
      body.append(node('h3',title))
      for (const preset of MISSION_WORKERS.filter(p => p.role === role)) {
        const selected = plan.workers.some(w => w.id === preset.id)
        const name = [preset.name,preset.model].filter(Boolean).join(' · ')
        body.append(toggle(name,selected,on => {
          plan.workers = on ? [...plan.workers,{id:preset.id,provider:preset.provider,model:preset.model}] :
            plan.workers.filter(w => w.id !== preset.id)
          go(4)
        }))
      }
    }
    const primary = workerPreset(plan.workers[0]?.id ?? '')
    if (primary) body.append(hint('Primary worker · '+primary.name))
    body.append(row(numberField('Concurrent jobs',plan.parallel,plan.workers.length,v => { plan.parallel = v }),
      numberField('Quota reserve (%)',plan.reserve,99,v => { plan.reserve = v },0),
      numberField('Retries',plan.retries,3,v => { plan.retries = v },0)),
      choice('Execution',[['step','Pause after each assignment'],['continuous','Continue while ready']],plan.autonomy,
        v => { plan.autonomy = v === 'continuous' ? 'continuous' : 'step' }),
      toggle('Allow automatic switching between selected providers',!!plan.allowSwitch,v => { plan.allowSwitch = v }),
      hint('Quota is an estimate. Stale readings prevent assignment. No paid API fallback.'))
  }

  function reviewPage() {
    body.append(node('h3',plan.title),hint(plan.constraints))
    const count = plan.tasks.length
    const minutes = plan.tasks.reduce((sum,t) => sum+t.minutes,0)
    const workers = plan.workers.map(w => workerPreset(w.id)?.name ?? w.id)
    body.append(hint(count+' tasks · '+minutes+' estimated minutes · '+plan.parallel+' concurrent jobs'),
      hint(workers.join(', ')+' · '+plan.reserve+'% reserve · '+plan.retries+' retries'),
      hint((plan.autonomy === 'step' ? 'Pause after each assignment' : 'Continue while ready')+' · '+
        (plan.allowSwitch ? 'Automatic provider switching' : 'Manual provider switching')))
    if (existing) {
      const changes = planImpact(existing.plan,plan)
      body.append(node('h3','Changes to this mission'),
        hint('Saving replaces this plan. Changed tasks and their dependents return to the queue. Unaffected checkpoints are retained. Approval is required again.'),
        hint(changes.length ? 'Changed tasks and dependents · '+changes.join(', ') : 'Task definitions are unchanged.'))
    }
    for (const t of plan.tasks) {
      body.append(box('mission-card',node('h4',t.id+' · '+t.milestone),hint(t.title),hint(t.repo+' · '+t.paths.join(', ')),
        hint('Checks · '+t.tests.join(' / ')),
        ...(t.verifyCommand ? [hint('Verification command · '+t.verifyCommand)] : []),
        hint((t.needs.length ? 'After '+t.needs.join(', ') : 'Ready')+' · '+t.minutes+' min · '+t.quota+'% estimated quota')))
    }
    body.append(hint('Saving a draft starts no workers. Approve separately after reviewing the plan.'))
  }

  go(step)
}

function setVerifyCommand(task: MissionTask, value: string) {
  const command = value.trim()
  if (command) task.verifyCommand = command
  else delete task.verifyCommand
}

/** An unfinished task written back as a list item that the importer reads whole. */
function taskMarkdown(task: MissionTask) {
  const nested = (label: string, values: string[]) => values.length ? [`  ${label}:`,...values.map(v => '  - ' + v)] : []
  return ['# ' + task.milestone,'- ' + task.title.replaceAll('\n','\n  '),
    ...nested('Files',task.paths),...nested('Acceptance',task.tests)].join('\n')
}

/** Saving an edited plan sends changed tasks and the ones after them back to the queue: ask first when that clears finished work, and name it. */
async function confirmReset(existing: MissionView, plan: Plan): Promise<boolean> {
  const reset = new Set(planImpact(existing.plan,plan))
  const lost = existing.plan.tasks.filter((t,i) => reset.has(t.id) && (existing.tasks[i]?.checkpoint || existing.tasks[i]?.state === 'done'))
  if (!lost.length) return true
  const names = lost.map(t => firstLine(t.title) || t.id)
  const one = names.length === 1
  return confirmDialog({
    title: one ? `Reset ${names[0]}?` : `Reset ${names.length} finished tasks?`,
    body: `Saving these changes sends ${names.join(', ')} back to the queue and clears ${one ? 'its' : 'their'} checkpoint and review. Branches already created under mission/ stay in your repository.`,
    confirmLabel: one ? `Reset ${names[0]}` : `Reset ${names.length} tasks`
  })
}
