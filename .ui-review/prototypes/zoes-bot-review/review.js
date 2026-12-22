import { icon, escapeText as esc } from '../zoes-bot/tasks/ui.js'
import { ACCS, BODIES, ZoeBot } from '../zoes-bot/zoe-bot.js'
import { tasks, bots, starters, scenarios, taskActions } from './examples.js'

const $ = selector => document.querySelector(selector)
const app = $('#app')
const sheet = $('dialog')
const stateIcons = {
  'Needs you': 'task-needs', 'To review': 'task-all', Working: 'task-working',
  Planned: 'task-todo', Approved: 'task-done', Closed: 'task-stopped',
}
const states = Object.keys(stateIcons)
const conversation = [...tasks]
const originalBots = bots.slice()
const offers = (t,action) => taskActions(t).includes(action)
const submitted = t => !!t.summary && (t.handedRound || 1)===(t.round || 1)
const waiting = t => t.state==='Needs you' || t.state==='To review'
const params = new URLSearchParams(location.search)
let examplesLoaded=false
function addExamples() {
  if (examplesLoaded) return
  examplesLoaded=true
  const remote=scenarios.find(t=>t.id==='offline')
  remote.bot=bots.push({name:'Nova', machine:'Office Mac', purpose:'Looks after storefront images', body:'cream', acc:'band'})-1
  tasks.unshift(scenarios.find(t=>t.continued))
  tasks.push(...scenarios.filter(t=>!t.continued))
  conversation.push(...scenarios)
}
if (params.has('examples') || scenarios.some(t=>t.id===params.get('task'))) addExamples()
if (params.has('first')) bots.length=tasks.length=conversation.length=0
const initial = tasks.find(t => t.id === params.get('task'))
const narrow = matchMedia('(max-width: 715px)')
const filters = { bot: '', project: '', state: '', search: '' }
const storeKey = 'zoes-review-demo'
const drafts = JSON.parse(localStorage.getItem(storeKey) || '{}')
const save = () => localStorage.setItem(storeKey, JSON.stringify(drafts))
let task = initial || tasks[0], reading = !!initial, chat = null, editor = '', line = 0, fileOpen = true
let previousRound = false, everything = false, returnTo, look, sheetKind, attachments = []
const draft = () => drafts[task.id + (task.round || 1)] ??= { notes: {} }
const attr = s => esc(s).replaceAll('"', '&quot;')
const button = (label, action, style = 'secondary', glyph = '', disabled = false) =>
  `<button class="btn ${style}" data-do="${action}" ${action==='back'?'title="Back to Tasks"':action==='approve'?'title="Approve · A"':action==='send'?'title="Send back · S"':''} ${action==='comment'?'aria-label="Comment" title="Comment · C"':''} ${disabled ? 'disabled' : ''}>${glyph ? icon(glyph, 15) : ''}${label}</button>`
const ib = (glyph, action, label, disabled = false) =>
  `<button class="ib" data-do="${action}" aria-label="${label}" title="${label}" ${disabled ? 'disabled' : ''}>${icon(glyph)}</button>`
const colors = {cream:'#e5d6bd',cocoa:'#a36c3a',red:'#fa3045',orange:'#fa762b',gold:'#ff9b11',yellow:'#ffd700',green:'#13bc75',mint:'#22bf91',blue:'#1c89fe',violet:'#8763df',pink:'#ff3b98',grey:'#79797c'}
Object.assign(BODIES,colors)
const icons='../../../packages/desktop/crates/theme/assets/icons/'
const accessories={monocle:ACCS.monocle,glasses:ACCS.glasses,band:ACCS.band,sprout:ACCS.sprout,feather:ACCS.feather,
  none:ACCS.none,headphones:ACCS.headphones,crown:'Crown',bow:'Bow',shades:'Sunglasses',cap:'Cap',star:'Star',halo:'Halo'}
customElements.define('review-bot',class extends ZoeBot {
  build() {
    super.build()
    const acc=this.getAttribute('acc')
    if (!acc || ACCS[acc]) return
    this.eyewear=acc==='shades'
    const layers=['bow','shades','cap'].includes(acc)?['','-detail']:['']
    this.$.acc.innerHTML=layers.map(part=>`<image width="200" height="200" href="${icons}mascot-acc-${acc}${part}.svg"/>`).join('')
  }
})
const face = (bot, size) => `<review-bot ${size===100?'':'still'} tight light="${({sprout:'leaf',headphones:'mint',glasses:'lilac',band:'coral',bow:'rose',shades:'sky',cap:'sky'})[bot.acc] || 'amber'}" aria-hidden="true" body="${bot.body}" acc="${bot.acc}" style="width:${size}px"></review-bot>`
const symbol = state => `<i class="stateIcon s${states.indexOf(state)}" aria-hidden="true" style="mask-image:url(${icons}${stateIcons[state]}.svg)"></i>`
const tag = state => `<span class="status s${states.indexOf(state)}">${symbol(state)}${state}</span>`
const options = (values, current) => values.map(value =>
  `<option ${current === value ? 'selected' : ''}>${esc(value)}</option>`).join('')
const projects = ['Store', 'Studio']
const botNames = () => bots.map(b => b.name)
const backHome = () => ib('arrow-left','back-home',`Back to ${attr(bots[returnTo.chat].name)}${returnTo.section==='manage'?' · Manage':' · Chat'}`)
const seal = size => `<span class="seal" style="width:${size}px;height:${size}px">${icon('badge',size)}${icon('check-seal',size)}</span>`
const theme = document.documentElement.dataset
theme.theme = params.get('theme') === 'dark' ? 'dark' : 'light'

let currentBot=1, section='chat', expanded='', rosterQuery=''
const switcher=(items,active)=>`<div class="barSwitch">${items.map(([key,label])=>`<button aria-pressed="${key===active}" data-do="${key}">${label}</button>`).join('')}</div>`
const contextBar=()=>`<div class="hgroup head">${switcher([['tasks','Tasks'],['roster','Bots']],chat===null?'tasks':'roster')}<span class="grow"></span>
  ${chat===null?button('New task','new-task','secondary sm','plus'):button('New bot','new-bot','secondary sm','plus')}</div>`

function botStatus(i) {
  const list=tasks.filter(x=>x.bot===i)
  if (list.some(t=>t.offline)) return 'Offline'
  return states.slice(0,3).find(st=>list.some(x=>x.state===st)) || (bots[i].paused?'Paused':'Available')
}

function roster() {
  return `<aside>${contextBar()}
    <label class="hgroup find">${icon('search',14)}<input type="search" id="findBot" placeholder="Find a bot or thread" aria-label="Find a bot or thread" value="${attr(rosterQuery)}"></label>
    <div id="roster"></div>
    <div class="hgroup bottom"><span class="grow"></span>${tools()}</div></aside>`
}

function renderRoster() {
  const root=$('#roster')
  const ids=bots.map((_,i)=>i).filter(i=>[bots[i].name,bots[i].purpose,...tasks.filter(t=>t.bot===i).map(t=>t.title)]
    .some(text=>text?.toLowerCase().includes(rosterQuery.toLowerCase())))
  const rank=i=>[...states.slice(0,3),'Available','Paused','Offline'].indexOf(botStatus(i))
  ids.sort((a,b)=>rank(a)-rank(b)||bots[a].name.localeCompare(bots[b].name))
  root.innerHTML=ids.length?`<div style="height:${ids.length*62}px;position:relative"></div>`:'<p class="empty">No matches</p>'
  root.onscroll=()=>{
    if(!ids.length) return
    const first=Math.max(0,Math.floor(root.scrollTop/62)-1)
    root.firstChild.innerHTML=ids.slice(first,first+Math.ceil(root.clientHeight/62)+3).map((i,j)=>{
      const b=bots[i], st=botStatus(i)
      const wait=tasks.find(t=>t.bot===i && t.state===st)
      const second=wait?.title || b.purpose || b.machine
      return `<button class="side-row ${chat===i?'on':''}" style="top:${(j+first)*62}px" data-do="chat-${i}" tabindex="${i===(ids.includes(chat)?chat:ids[0])?0:-1}" title="${attr(second)}">
        ${face(b,36)}<span class="two"><b>${esc(b.name)}</b><small>${esc(second)}</small></span>
        <small class="s${rank(i)}">${st}</small></button>`
    }).join('')
  }
  root.onscroll()
}

function tools() {
  const dark = theme.theme === 'dark'
  return `<div class="hgroup utilities">${originalBots.every(b=>bots.includes(b))?button('Examples','examples','ghost sm','list-checks'):''}${ib("appearance","appearance","All themes")}${ib(dark ? 'look-light' : 'look-dark','theme',dark ? 'Light mode' : 'Dark mode')}
    ${ib('keyboard','keys','Review shortcuts')}${ib('reload','reset','Reset demo')}</div>`
}

function rows() {
  const f = filters
  return tasks.filter(t => (!t.quiet || f.state === 'Closed') &&
    (!f.state || t.state === f.state) && (!f.bot || f.bot === bots[t.bot].name) &&
    (!f.project || t.project === f.project) &&
    (t.title + ' ' + t.request).toLowerCase().includes(f.search.trim().toLowerCase()))
    .sort((a,b) => states.indexOf(a.state) - states.indexOf(b.state) ||
      (a.state === 'Planned' && f.bot ? a.position - b.position : 0))
}

function preview(t) {
  switch (t.state) {
    case 'Needs you': return t.blocked ? 'Can’t continue · '+(t.folder?'Branch in use':'Missing branch') : t.reason || t.question
    case 'Planned': return t.position ? `${t.position} in ${bots[t.bot].name}’s queue` : 'Starts when you say so'
    case 'Working': return t.step
    case 'Closed': return t.reason
    default: return t.revised || t.summary
  }
}

function list() {
  if(!tasks.length) return `<aside>${contextBar()}<div id="rows"></div><div class="hgroup bottom"><span class="grow"></span>${tools()}</div></aside>`
  function filter(name,label,values) {
    return `<label class="selector" title="${attr(filters[name] || label)}"><span>${esc(filters[name] || label)}</span>${icon('chevron-down',12)}
      <select aria-label="${label}" data-filter="${name}"><option value="">${label}</option>${options(values,filters[name])}</select></label>`
  }
  return `<aside>
    ${contextBar()}
    <label class="hgroup find">${icon('search',14)}<input type="search" id="search" aria-label="Search tasks" placeholder="Search tasks" value="${attr(filters.search)}"></label>
    <div class="hgroup filters">${returnTo?backHome():""}${filter('bot','All bots',botNames())}${filter('project','All projects',projects)}${filter('state','All states',states)}</div>
    <div id="rows" aria-label="Tasks"></div>
    <div class="hgroup bottom">${button('Clear filters','clear','ghost sm')}<span class="grow"></span>${tools()}</div>
  </aside>`
}

function renderRows() {
  const items = rows(), root = $('#rows')
  const lines = []
  let top = 0
  for (const state of states) {
    const group = items.filter(t => t.state === state)
    if (!group.length) continue
    lines.push({ top, state, count: group.length })
    top += 32
    for (const t of group) {
      const third = t.offline ? 'Last updated '+t.updated :
        ['Needs you','Planned','Working'].includes(state) || t.quiet ? preview(t) : ''
      const height = third ? 72 : 54
      lines.push({ top, t, height, third })
      top += height
    }
  }
  root.innerHTML = top ? `<div style="height:${top}px;position:relative"></div>` :
    tasks.length?`<div class="empty"><b>No matching tasks</b></div>`:
    `<div class="empty">No tasks yet<p>Give a bot its first task.</p></div>`
  const clear = $('[data-do="clear"]')
  if (clear) clear.hidden = !Object.values(filters).some(Boolean)
  function draw() {
    if (!top) return
    const start = root.scrollTop, end = start + root.clientHeight
    let first=0, last=lines.length
    while(first<last){
      const middle=(first+last)>>1
      if(lines[middle].top+72<start) first=middle+1
      else last=middle
    }
    while(last<lines.length && lines[last].top<=end+72) last++
    root.firstChild.innerHTML = lines.slice(first,last).map(({top, t, height, third, state, count}) => {
      if (!t) return `<h3 style="top:${top}px" class="hgroup">${symbol(state)}${state}<small>${count}</small></h3>`
      const b = bots[t.bot]
      return `<button class="taskRow" style="top:${top}px;height:${height}px" data-do="open-${t.id}" title="${attr(t.title)}" aria-pressed="${t === task}" tabindex="${t === (task || items[0]) ? 0 : -1}">
        ${face(b,26)}<strong>${esc(t.title)}</strong><small>${t.offline?'Offline':t.age}</small>
        <span>${esc(b.name)} · ${t.project} · ${b.machine}</span>${third?`<span>${esc(third)}</span>`:''}</button>`
    }).join('')
  }
  root.onscroll = () => { $('.leaving')?.remove(); draw() }
  root.draw = draw
  root.show = () => {
    const row = task && lines.find(l => l.t === task)
    if (!row) return
    if (row.top < root.scrollTop) root.scrollTop = row.top
    if (row.top + row.height > root.scrollTop + root.clientHeight) root.scrollTop = row.top + row.height - root.clientHeight
    draw()
  }
  draw()
}

const themes = ['graphite-light','graphite-dark','github-light','solarized-light','dracula','one-dark','rose-pine','tokyo-night']
const palettes = await Promise.all(themes.map(id => fetch(`../../../packages/desktop/themes/${id}.json`).then(r => r.json())))
function lightness(hex) {
  const [r,g,b] = hex.match(/\w\w/g).map(v => parseInt(v,16)/255)
    .map(v => v <= 0.04045 ? v/12.92 : ((v+0.055)/1.055)**2.4)
  return .2126*r + .7152*g + .0722*b
}

function ownerColors(b) {
  let coat = colors[b.body]
  const l = lightness(coat)
  const ink = theme.theme==='dark' || 1.05/(l+.05) > (l+.05)/.05 ? 'white' : 'black'
  while(ink==='white' && lightness(coat) > 1.05/4.5-.05)
    coat = '#'+coat.match(/\w\w/g).map(v=>Math.floor(parseInt(v,16)*247/255).toString(16).padStart(2,'0')).join('')
  return `--coat:${coat};--ink:${ink}`
}

function applyTheme(index) {
  const { appearance, colors, accent } = palettes[index]
  theme.theme = appearance
  theme.preset = themes[index]
  const c = { ...palettes[Number(appearance === 'dark')].colors, ...colors }
  if (accent) {
    const l = lightness(accent)
    c['action.on'] = 1.05/(l+.05) >= (l+.05)/(.05+lightness('#171717')) ? '#ffffff' : '#171717'
    for (const [name,a] of Object.entries({selection:'40','accent.bg':'33','accent.ring':'80','accent.tint':'24','accent.glow':'99',action:'ff'})) c[name] = accent+a
  }
  c.primary = accent || c.text
  c['on.primary'] = accent ? c['action.on'] : c['text.on']
  for (const [key,value] of Object.entries(c)) document.documentElement.style.setProperty('--'+key.replaceAll('.','-'),value)
}
applyTheme(Math.max(0, themes.indexOf(params.get('preset') || 'graphite-'+theme.theme)))

const reduce = matchMedia('(prefers-reduced-motion: reduce)')
const quint = 'linear(' + Array.from({length:251},(_,i) => 1-(1-i/250)**5).join(',') + ')'
document.documentElement.style.setProperty('--ease-quint',quint)
function move(el, duration, x=0, y=0) {
  if (!el || reduce.matches) return
  el.animate([{opacity:0, transform:`translate(${x}px,${y}px)`},{opacity:1,transform:'none'}], { duration, easing:quint })
}
function toast(message, approved=false) {
  $('#notice')?.remove()
  app.insertAdjacentHTML('beforeend', `<div class="hgroup" id="notice" role="status">${approved?`<span class="stamp">${seal(16)}</span>`:''}<span>${esc(message)}</span></div>`)
  const n = $('#notice')
  const paper=$('article')?.getBoundingClientRect()
  if(paper?.width) {
    n.style.left=paper.x+paper.width/2+'px'
    n.style.maxWidth=paper.width-32+'px'
    const footer=$('article footer')?.getBoundingClientRect()
    n.style.bottom=innerHeight-(footer?.top ?? paper.bottom)+12+'px'
  }
  move(n,150,0,8)
  if (approved && !reduce.matches) n.querySelector('.seal').animate(
    [1,1.35,.94,1].map((s,i) => ({transform:`scale(${s})`,offset:[0,.35,.7,1][i]})),420)
  setTimeout(() => n.remove(),1400)
}

function ask(t) {
  if (t.permission) return `<section class="askBox">
    <h2>${esc(t.actor)} wants to run</h2><p>${esc(t.context)}</p>
    <div class="output">${esc(t.permission)}</div>
    <div class="hgroup">${button('Allow','allow-'+t.id,'primary')}${button('Deny','deny-'+t.id,'ghost')}</div>
  </section>`
  const answer = t.answer || ''
  return `<section class="askBox">
    <small>${esc(bots[t.bot].name)} asked</small><h2>${esc(t.question)}</h2><p>${t.context}</p>
    ${t.choices.map(c => `<label class="hgroup choice"><input type="radio" name="answer" value="${c}" ${answer === c?'checked':''}>${c}</label>`).join('')}
    <div class="hgroup"><input id="custom" placeholder="Or just type your answer." aria-label="Your answer" value="${t.choices.includes(answer)?'':attr(answer)}">
    ${button('Continue','answer-'+t.id,'primary','',!answer.trim())}</div>
  </section>`
}

function changes(t) {
  const newer = t.revised && !previousRound
  if (t.missing || t.offline) return `<section class="savedStats"><h2>Changes</h2>
    <div class="hgroup branchInfo wrap">${icon('branch',14)}${t.branch} · ${t.sha}</div>
    <p>${t.offline?esc(bots[t.bot].machine)+' needs to be online to show this diff.':'The diff is no longer available.'}</p>
    <div class="hgroup output">${icon('file',14)}${t.file}<span class="grow"></span><b class="positive">+${t.counts[0]}</b><b class="negative">−${t.counts[1]}</b></div></section>`
  const code = newer && !everything ? t.delta : newer ? t.full : t.code
  const count = sign => code.filter(l => l.startsWith(sign)).length
  const notes = previousRound ? {} : draft().notes
  let old = 41, next = 41
  const scope = newer ? `<div class="barSwitch mini" aria-label="Review scope">
    ${['Since you sent it back','Everything'].map((label,i)=>`<button aria-pressed="${i===+everything}" ${i!==+everything?'data-do="scope"':''}>${label}</button>`).join('')}
  </div>` : ''
  return `<section><div class="hgroup wrap changeHead"><h2>Changes</h2>
    <small class="changeSize"><span class="positive">+${count('+')}</span> <span class="negative">−${count('-')}</span> · 1 file</small>
    <span class="grow"></span>${scope}</div>
    ${t.rewritten?'<p class="rewrite s0">Branch history changed. Showing all changes.</p>':''}
    <div class="hgroup branchInfo wrap">${icon('branch',14)}${t.branch}<span>·</span> ${newer && !everything?t.sha:'77aaf03'} → ${newer?'702d02c':t.sha}
    ${t.pr?button(`#${t.pr} · ${t.merged?'Merged':'Open'}`,'pr','ghost sm','pull-request'):''}
    ${!previousRound && offers(t,'merge')?button('Merge','merge','secondary sm','merge'):''}</div>
    <div class="patch"><button data-do="file" class="hgroup" aria-expanded="${fileOpen}">${icon(fileOpen?'chevron-down':'chevron-right',14)}${t.file}<span class="grow"></span>
    ${offers(t,'sendback') && !previousRound ? '<small>Click a line number to add a note</small>':''}</button>
    ${fileOpen?`<div class="diffCode">${code.map((l,i) => {
      const sign = l[0], left = sign==='+'?'':old++, right = sign==='-'?'':next++
      const n = sign==='-'?-left:right
      const editable = !previousRound && offers(t,'sendback')
      return `<div class="line ${sign==='+'?'addition':sign==='-'?'removal':''} ${editor==='note' && n===line?'marked':''}">
        <button class="${notes[n]?'hasNote':''}" ${editable ? `tabindex="${i===0?0:-1}" data-do="note-${n}" title="Add note on ${t.file}, line ${Math.abs(n)}"`:'disabled'} aria-label="${notes[n]?'Edit':'Add'} note on ${t.file}, ${n<0?'old ':''}line ${Math.abs(n)}"><span>${left}</span><span>${right}</span>${editable?icon(notes[n]?'comment':'plus',14):''}</button>
        <span><span class="sign">${sign}</span> ${esc(l.slice(1))}</span></div>`
    }).join('')}</div>`:''}</div></section>`
}

function handIn(t) {
  const latest=!previousRound && t.revised
  return `${!submitted(t)?`<h2>Last hand-in · Round ${t.handedRound||1}</h2>`:''}
    <div class="outcome">
      <div><p class="summaryText">${esc(latest||t.summary)}</p>
      ${t.open && !latest?`<h3>Open point</h3><p>${esc(t.open)}</p>`:''}
      ${t.state==='Approved'?`<p class="hgroup positive">${seal(16)}Approved by you · ${t.age}</p>`:''}</div>
      ${t.proof?`<div class="proof"><button data-do="proof"><img src="${t.proof}" alt="${t.caption}"><small>${t.caption} ${icon('zoom-in',14)}</small></button></div>`:''}
    </div>`
}

function criteria(t) {
  if (t.criteria) return t.criteria
  const revised=t.revised && !previousRound
  const pass=name=>({name,status:'Passed',observed:true})
  const rows=[pass(t.check)]
  if(t.unchecked) revised?rows.push(pass(t.unchecked)):rows.unshift({name:t.unchecked,status:'Not checked'})
  return rows
}

function checks(t) {
  const head=t.revised && !previousRound?'702d02c':t.sha
  const items=criteria(t)
  return `<section><div class="hgroup checkHead"><h2>Checks</h2><small>${items.length}</small></div>${items.map(c=>{
    const failed=c.status==='Failed', passed=c.status==='Passed'
    const mark=passed?seal(16):failed?`<span class="failedMark">${icon('x-bold',10)}</span>`:icon('status-todo')
    const stale=c.sha && c.sha!==head
    const source=c.observed?`<button class="source" data-do="observed"><code>${esc(t.command)}</code> ${head||''} · Zoes saw this command finish without an error</button>`:
      c.method?`${esc(c.method)} · ${stale || !head?'':head+' · '}<span class="claim">Bot’s word</span>`:''
    return `<div class="criterion">
      <div class="hgroup">${mark}<b>${esc(c.name)}</b><span class="grow"></span><span class="${failed?'negative':passed?'positive':''}">${c.status}</span></div>
      ${source?`<small>${source}${stale?`<span class="s0 stale">Out of date · ${c.sha} predates ${head}</span>`:''}</small>`:''}
    </div>`
  }).join('')}</section>`
}

function exceptions(t) {
  return criteria(t).map(c=>{
    const stale=c.sha && c.sha!==t.sha
    const problem=stale?(c.status==='Failed'?'Failed · Out of date':'Out of date'):c.status
    if(problem==='Passed') return ''
    return `<p class="hgroup exception"><span>${esc(c.name)}</span><span class="${c.status==='Failed'?'negative':'s0'}">${problem}</span></p>`
  }).join('')
}

function evidence(t) {
  if (t.attachment) return `<section class="attachment"><h2>Proof</h2><div class="hgroup wrap">${icon('file',14)}${esc(t.attachment)}${button('Open','attachment','secondary sm','',t.offline)}</div>
    ${t.offline?`<small>${esc(bots[t.bot].machine)} needs to be online to show this file.</small>`:''}</section>`
  if (!t.command) return ''
  return `<section><h2>Proof</h2><div class="output"><div class="hgroup">${icon('terminal',15)} ${t.command}</div>${esc(t.output)}</div></section>
    ${t.decision ? `<section><h2>Decisions</h2><p>${t.decision}</p></section>`:''}`
}

function history(t) {
  const b = bots[t.bot]
  const events = [`${t.source || 'You'} opened this task`, `${b.name} started work`]
  if (t.command) events.push(`${t.bot===0 && t.id!=='cart'?'Claude':'Codex'} ran ${t.command}`)
  if (t.question) events.push(t.permission?t.actor+' requested permission':b.name+' asked a question')
  if (t.answer && t.state !== 'Needs you') events.push(`You answered “${t.answer}”`)
  if (t.summary) events.push(`${b.name} handed in round 1`)
  if (t.sent) events.push(t.savedNote?'You sent the task back with one line note':`You sent the task back · ${t.sent}`)
  if (t.continued) events.push('Continued by a new worker · '+t.branch)
  if (t.state==='Working') events.push(`${b.name} · ${t.step}`)
  if (t.revised) events.push(`${b.name} handed in round ${t.handedRound}`)
  if (t.rewritten) events.push('Branch history changed', b.name+' handed in round 2')
  if (t.state==='Approved') events.push('You approved this task')
  if (t.reason) events.push(t.reason==='You stopped it'?'You stopped this task':'Zoes · '+t.reason)
  return `<section><div class="hgroup wrap"><h2>Runs</h2><small>${t.id==='cart'?'14m worked · 12,480 tokens':'8m worked · Tokens not reported'}</small></div>
    ${t.continued?`<div class="hgroup run">${face(b,26)}Original worker<span class="grow"></span><small>6m · Session closed</small></div>`:''}
    <div class="hgroup run">${face(b,26)}${t.continued?'New worker':esc(b.name)} · ${t.bot===0?'Claude':'Codex'}<span class="grow"></span><small>${t.id==='cart'?'4m · 2,400 tokens':t.continued?'2m · Working':'8m · Tokens not reported'}</small></div>
    ${t.id==='cart'?`<div class="hgroup run">${icon('openai',18)}Cart tests · Codex<span class="grow"></span><small>10m · 10,080 tokens</small></div>`:''}</section>
    <section><h2>Activity</h2>${events.map(e=>`<p class="event" ${e.includes(' ran ')?'id="commandEvent" tabindex="-1"':''}>${esc(e)}</p>`).join('')}</section>
    ${t.comments?.length?`<section><h2>Comments</h2>${t.comments.map(c=>`<p><b>You</b> · ${esc(c)}</p>`).join('')}</section>`:''}`
}

function detail(t) {
  if (!t) {
    if (!tasks.length) return `<div class="rest empty"><h2>No tasks yet</h2><p>Give a bot its first task.</p>${button('New task','new-task','primary','plus')}</div>`
    if (!rows().length) return ''
    const away = rows().find(t=>waiting(t) && t.offline)
    if (away) return `<div class="rest empty">${esc(bots[away.bot].machine)} is offline.</div>`
    if (tasks.some(waiting)) return `<div class="rest empty"><h2>Nothing to review here</h2>${button('Clear filters','tasks')}</div>`
    return `<div class="rest empty">${seal(32)}<h2>Nothing to review</h2>${button('New task','new-task','secondary','plus')}</div>`
  }
  const b = bots[t.bot], pos = rows().indexOf(t)
  const planned = t.state==='Planned', working = t.state==='Working'
  const handed = !!t.summary
  t.expanded ??= planned
  return `<header class="hgroup">
      ${!returnTo || returnTo.trigger==='mine'?button('Tasks','back','ghost sm','arrow-left'):''}
      ${returnTo?backHome():''}
      <button class="hgroup owner" title="${attr(b.name)} · ${t.project} · ${b.machine}" data-do="chat-${t.bot}">${face(b,24)}<b>${esc(b.name)}</b></button>
      <span class="location">· &nbsp;${t.project} &nbsp;· &nbsp;${b.machine}</span><span class="grow"></span>
      ${t.revised && submitted(t) ? button(previousRound?'Round 1':'Round '+t.round,'round','secondary sm','clock') : `<small>Round ${t.round||1}</small>`}
      ${ib('chevron-up','prev','Previous task · K',pos<=0)}${ib('chevron-down','next','Next task · J',pos===rows().length-1)}
      ${ib('more','more','More',previousRound || t.offline)}
    </header>
    <div id="reader" class="selectable"><div class="reading">
      ${t.offline?`<section class="hgroup wrap offline well" aria-label="Offline copy"><div class="grow"><b>${esc(b.machine)} is offline. Reconnect to make changes.</b><small>Saved on this computer. <span>Last updated ${esc(t.updated)}</span></small></div>${button('Retry','reconnect','secondary sm')}</section>`:''}
      <h1 tabindex="-1">${esc(t.title)}</h1>
      <div class="hgroup byline">${tag(t.state)}<span>${esc(t.source || 'You')}</span>·
        <button class="hgroup" data-do="request" aria-label="Request" aria-expanded="${!!t.expanded}" title="${attr(t.request)}"><span>${t.expanded?'Request':esc(t.request)}</span>${icon(t.expanded?'chevron-down':'chevron-right',13)}</button></div>
      <small class="origin">${esc(b.name)} · ${t.project} · ${b.machine}</small>
      ${t.expanded?`<p class="original">${esc(t.request)}</p>`:''}
      ${previousRound?'<p>Viewing round 1</p>':''}
      ${planned?`<section class="well"><h2>${esc(preview(t))}</h2><p>${!t.position?"":b.paused?esc(b.name)+" is paused. Active runs can finish.":"Starts when "+esc(b.name)+" has a free slot."}</p>
        ${offers(t,'move')?`<div class="hgroup wrap">${b.paused?button('Wake','wake','secondary sm'):''}${button('Move up','up','secondary sm','chevron-up',t.position===1)}${button('Move down','down','secondary sm','chevron-down',!neighbour(t,1))}${button('View queue','view-queue','ghost sm')}</div>`:''}</section>`:''}
      ${t.continued?`<div class="hgroup wrap continuation">${icon('branch',14)}<b>Continued by a new worker</b><code>${esc(t.branch)}</code></div>`:''}
      ${working?`<p class="hgroup live">${symbol(t.state)}${esc(t.step)}</p>`:''}
      ${t.state==='Needs you' && !t.reason ? ask(t):''}
      ${t.blocked?`<section class="well blocked" role="status"><h2>Can’t continue</h2>
        <p>Branch <code>${esc(t.branch)}</code> ${t.folder?`is checked out in <code>${esc(t.folder)}</code>.`:'is gone.'}</p>
        <p>${t.folder?'Zoes won’t start work in that folder. Retry when the branch is free.':'Restore the branch, then retry.'}</p></section>`:''}
      ${t.reason && !t.blocked ? `<section class="well recovery"><b class="${t.error?'negative':''}">${esc(t.reason)}</b>
        ${t.error?`<p>${esc(t.error)}</p>`:''}${t.lastReply?`<small>Last reply</small><p>${esc(t.lastReply)}</p>`:''}</section>`:''}
      ${t.savedNote ? `<section class="retained"><h2>Your feedback</h2>
        <p>${esc(t.sent)}</p><p><code>${esc(t.savedNote.at)}</code> ${esc(t.savedNote.text)}</p>
        ${t.blocked?'<small>Retry sends this feedback again.</small>':''}</section>`:
        t.sent && working?`<p class="original reply">You · ${esc(t.sent)}</p>`:''}
      ${handed?handIn(t)+checks(t):''}
      ${t.file?changes(t):''}${handed?evidence(t):''}
      ${t.reviewer?`<section><h2>Second opinion</h2><p>${t.reviewer} · ${t.reviewing?'Reviewing changes…':t.reviewResult}</p></section>`:''}
      ${!planned?history(t):''}
    </div></div>
    <footer>${footer(t)}</footer>`
}

const neighbour = (t,delta) => tasks.find(x => x.bot===t.bot && x.state==='Planned' && x.position===t.position+delta)
function footer(t) {
  const d = draft(), notes = Object.entries(d.notes)
  if (previousRound) return button('Latest round','latest')
  if (editor) {
    const note = editor==='note', send = editor==='send'
    const value = (note ? d['line'+line] ?? d.notes[line] : d[editor]) || ''
    const label = note ? (d.notes[line]?'Save note':'Add note') : send?'Send back':'Send comment'
    const prompt = note?'Add a line note…':send?`What should ${bots[t.bot].name} change?`:'Add a comment…'
    return `<div class="edit">
      ${note ? `<b>${t.file} · ${line<0?'Old line':'Line'} ${Math.abs(line)}</b>` : ''}
      ${send ? notes.map(([n,text])=>`<div class="hgroup staged"><button data-do="note-${n}"><b>${t.file}:${Math.abs(n)}</b> ${esc(text)}</button>${ib('x','remove-'+n,'Remove note')}</div>`).join(''):''}
      ${send && t.criteria?.some(c=>c.status==='Failed')?'<small>Failed checks will be included.</small>':''}
      <textarea rows="2" id="editor" aria-label="${label}" placeholder="${attr(prompt)}">${esc(value)}</textarea>
      <div class="hgroup">${note && d.notes[line]?button('Remove note','remove-'+line,'ghost'):''}<span class="grow"></span>
        ${button('Cancel','cancel','ghost')}${button(label,'submit','primary','',!value.trim() && !(send && notes.length))}</div></div>`
  }
  const actions=t.offline?(t.cachedActions||[]):taskActions(t)
  const has=action=>actions.includes(action)
  return `<div class="hgroup wrap actions">
    ${has('comment')?button('<span>Comment</span>','comment','ghost','comment'):''}
    <span class="grow"></span>
    ${has('start')?button(t.position?'Start now':'Start','start','primary','play'):''}
    ${has('stop')?button('Stop','stop','secondary','stop'):''}
    ${has('sendback')?button(`Send back${notes.length?' ('+notes.length+')':''}`,'send',has('approve')||has('retry')?'secondary':'primary'):''}
    ${has('retry')?button('Retry','retry','primary','reload'):''}
    ${has('approve')?button('Approve','approve','primary','check'):''}
    ${has('reopen')?button('Reopen','reopen','primary'):''}
  </div>`
}

function manage(b) {
  const toggle=(key,on,label)=>`<button role="switch" aria-checked="${!!on}" class="controlSwitch" aria-label="${label}" data-do="toggle-${key}"><i></i></button>`
  const setting=(name,value)=>`<div class="hgroup setting"><span>${name}</span><span class="grow"></span>${value}</div>`
  const recent=conversation.filter(t=>t.bot===chat).slice(0,7)
  const library=recent.filter(t=>t.proof||t.attachment)
  const activity=`<h3>Recent</h3>${recent.map(t=>`<button class="hgroup setting" data-do="from-${t.id}">${tag(t.state)}<span class="grow">${esc(t.title)}</span><small>${esc(t.age)}</small></button>`).join('')||'<p>No activity yet</p>'}
    <h3>Library</h3>${library.map(t=>`<button class="hgroup setting" data-do="from-${t.id}">${icon('file',14)}${esc(t.caption||t.attachment)}${icon('chevron-right',14)}</button>`).join('')||'<p>No files or links yet</p>'}
    ${setting('<span>Suggest next steps<br><small>Looks over its failed work once a day.</small></span>',toggle('suggest',b.suggest,'Suggest next steps'))}`
  const groups=[
    ['automations','bolt','Automations',b.schedule?b.schedule+(b.scheduleOn?' · On':' · Off'):'No automations yet',
      setting('Schedule',`<input id="schedule" aria-label="Schedule" value="${attr(b.schedule || '')}" placeholder="Every hour">`)+setting('Enabled',toggle('scheduleOn',b.scheduleOn,'Enabled'))],
    ['memory','file','Memory',b.memory?'1 memory':'No memories yet',
      `<textarea id="memory" aria-label="Memory" placeholder="What should ${esc(b.name)} remember?">${esc(b.memory||'')}</textarea>`],
    ['abilities','layers','Skills and connectors','Installed tools',setting('Skills','No skills of its own yet')+setting('Connectors','No connectors yet')],
    ['access','shield','Agent and access',`${b.agent||'Claude'} · ${b.access||'Ask'} · ${b.machine}`,
      setting('Agent',`<select id="agent" aria-label="Agent">${options(['Claude','Codex'],b.agent)}</select>`)+setting('Model','Agent default')+setting('Permissions',`<select id="access" aria-label="Permissions">${options(['Ask','Edits','Auto','Full'],b.access)}</select>`)+setting('Computer',b.machine)+setting('Projects','Store · Studio')],
    ['settings','list-checks','Task settings',`${b.limit||1} at once`,
      setting(`<span>Ask before starting<br><small>Only for tasks ${esc(b.name)} proposes.</small></span>`,toggle('askFirst',b.askFirst,'Ask before starting'))+setting('Tasks at once',`<input type="number" id="limit" aria-label="Tasks at once" value="${b.limit||1}" min="1" max="20">`)],
    ['activity','activity','Activity',recent.length?'Latest work':'No activity yet',activity],
  ]
  return `<div class="transcript manage"><div>
    <div class="hgroup profile">${face(b,64)}<div class="grow"><h1>${esc(b.name)}</h1><p>${esc(b.purpose||'No purpose set')}</p></div>${button('Edit look','look')}</div>
    ${setting('Purpose',button('Edit','purpose','ghost sm'))}
    ${expanded==='purpose'?`<div class="settingsBody"><textarea id="purposeEdit" rows="4" aria-label="Purpose">${esc(b.purposeDraft??b.purpose??'')}</textarea>
      <div class="hgroup">${button('Cancel','cancel-purpose','ghost sm')}${button('Save','save-purpose','secondary sm')}</div></div>`:''}
    ${setting('Notifications',toggle('notify',b.notify!==false,'Notifications'))}
    ${setting(b.paused?'New work paused':'Accepting new work',button(b.paused?'Wake':'Pause','pause','secondary sm'))}
    <section>${groups.map(([key,glyph,title,hint,content])=>`<div class="groupRow">
       <button class="hgroup" data-do="group-${key}" aria-expanded="${expanded===key}">${icon(glyph,16)}<b>${title}</b><span class="grow"></span><small>${esc(hint)}</small>${icon(expanded===key?'chevron-down':'chevron-right',14)}</button>
       ${expanded===key?`<div class="settingsBody">${content}${['automations','memory','settings','access'].includes(key)?button('Save','save-group','secondary sm'):''}</div>`:''}
     </div>`).join('')}</section>
     <section>${button('Delete bot…','delete-bot','ghost negative')}</section>
    </div></div>`
}

function chatPage() {
  const b=bots[chat], items=conversation.filter(t=>t.bot===chat && !t.quiet)
  const top=`<header class="hgroup">${ib('arrow-left','back','Bots')}
    <button class="hgroup homeIdentity" data-do="manage">${face(b,32)}<span class="two"><b>${esc(b.name)}</b><small>${b.paused?'Paused':botStatus(chat)}</small></span></button>
    <span class="grow"></span>${switcher([['chat','Chat'],['mine','Tasks'],['manage','Manage']],section)}</header>`
  if(section==='manage') return `<div id="chat">${top}${manage(b)}</div>`
  return `<div id="chat">${top}
    <div class="transcript"><div><small class="stamp">Today</small>
    ${items.map(t=>`<div class="bubble" style="${ownerColors(b)}">${esc(t.request)}</div>
      <div class="hgroup message">${face(b,32)}<div class="card">
        <button data-do="from-${t.id}">
          <span class="hgroup">${tag(t.state)}<small>${t.project}</small><span class="grow"></span>${icon('chevron-right')}</span>
          <h2>${esc(t.title)}</h2>${t.offline?`<p>Offline · Last updated ${esc(t.updated)}</p>`:t.state!=='Approved' && (t.state!=='Needs you'||t.reason) && preview(t)?`<p>${esc(preview(t))}</p>`:''}
        </button>
        ${t.state==='Needs you' && !t.reason ? ask(t):''}</div></div>`).join('') ||
        `<div class="hgroup message">${face(b,40)}<div class="card">Hi, I’m ${esc(b.name)}. What should I work on?</div></div>`}
      ${(b.messages || []).map(m=>`<div class="bubble" style="${ownerColors(b)}">${esc(m)}</div>`).join('')}
    </div></div>
    <div class="hgroup typebox">${ib('plus','new-task','New task')}<input id="message" placeholder="Message ${attr(b.name)}" aria-label="Message ${attr(b.name)}" value="${attr(b.message || '')}">${ib('arrow-up','message','Send message')}</div></div>`
}

function paint(effect='') {
  const y = $('#rows')?.scrollTop || 0
  const first = !bots.length
  const welcome = first ? `<div class="welcome empty">
    ${face({body:'mint',acc:'none'},64)}
    <h2>Make your first bot</h2><p>Give a bot a task and review its work here.</p>
    ${button('New bot','new-bot','primary','plus')}</div>${tools()}` : ''
  app.innerHTML = `<div id="rail" class="${tasks.some(waiting)?'attention':''}" aria-hidden="true">${['sidebar-collapse','activity','layout-grid','bolt','bot','settings'].map(name=>'<span>'+icon(name,18)+'</span>').join('')}</div>` + `<div id="surface" class="${reading?'readingTask':''}">
    ${first?welcome:chat===null?list()+`<article>${returnTo && !task?`<header class="hgroup">${backHome()}</header>`:""}${detail(task)}</article>`:roster()+chatPage()}</div>`
  if(first){$('.welcome button').focus({preventScroll:true});return}
  if (chat===null) {
    renderRows()
    if (task?.offline) {
      $('[data-do=reconnect]').setAttribute('aria-label','Retry connection to '+bots[task.bot].machine)
      for (const action of document.querySelectorAll('footer button')) action.disabled=true
    }
    $('#rows').scrollTop = y
    $('#rows').show()
  } else renderRoster()
  if (effect==='next' || effect==='card') move($('#reader') || $('.rest'),160,6)
  if (effect==='open'||effect==='loaded') move($('#reader'),140)
  if (effect==='handoff') move($('.summaryText'),250,0,8)
  if (effect==='work') move($('.live'),160,0,6)
  if (effect==='recovery') move($('.blocked')||$('.recovery'),140)
  if (effect==='question') move($('.askBox'),220,0,-6)
  if (effect && !['loaded','recovery','question','handoff'].includes(effect)) {
    const focus=$('h1') || $('article .rest button') || $('#rows button')
    focus?.focus({preventScroll:true})
  }
  if (task?.state==='Working' && !task.streamed && chat===null) stream(task)
}

function stream(t) {
  setTimeout(()=>{
    const live=$('.live')
    if (task!==t || !live || t.state!=='Working' || t.streamed || t.continued) return
    t.streamed=true
    t.step=t.id==='ci'?'Comparing upload timings':t.sent?'Checking for regressions':'Checking the project files'
    live.innerHTML=symbol(t.state)+t.step
    const event=$('.event:last-child')
    if(event) event.textContent=bots[t.bot].name+' · '+t.step
    if(!reduce.matches) live.animate([{opacity:0},{opacity:1}],240)
    $('#rows').draw()
  },1800)
}

function openTask(t,effect='open') {
  task=t
  chat=null
  reading=!!t
  editor=''
  fileOpen=true
  everything=previousRound=false
  paint(effect)
}

function restoreCaret(field) {
  field.setSelectionRange(field.value.length,field.value.length)
  field.scrollTop=field.scrollHeight
}

function setEditor(mode,n=0) {
  editor=mode
  line=n
  $('footer').innerHTML=footer(task)
  $('.marked')?.classList.remove('marked')
  if (mode==='note') {
    const row = $(`[data-do="note-${line}"]`)?.closest('.line')
    row?.classList.add('marked')
    row?.scrollIntoView({block:'nearest'})
  }
  if (mode) {
    $('#notice')?.remove()
    $('#editor').focus({preventScroll:true})
    restoreCaret($('#editor'))
    move($('.edit'),150,0,8)
  }
}

let pending
function decision(t) {
  const current=rows(), after=current.indexOf(t)+1
  const order=current.slice(after).concat(current.slice(0,after)).filter(x=>x!==t && waiting(x))
  return { task:t, revision:[t.state,t.round,t.sha,t.revised].join(), order:order.map(x=>x.id) }
}

function change(t,state,feedback,advance) {
  const old = $(`[data-do="open-${t.id}"]`)
  const pos = old?.getBoundingClientRect()
  const bounds = $('#rows')?.getBoundingClientRect()
  if (t.state==='Planned') tasks.filter(x=>x.bot===t.bot && x.position>t.position).forEach(x=>x.position--)
  if(t.reviewing){t.reviewing=false;t.reviewResult='Stopped'}
  t.state=state
  t.streamed=false
  t.age='Now'
  tasks.splice(tasks.indexOf(t),1)
  if (waiting(t)) tasks.push(t)
  else tasks.unshift(t)
  if (chat!==null) {
    const y=$('.transcript').scrollTop
    paint()
    $('.transcript').scrollTop=y
    const body=$(`[data-do="from-${t.id}"] p`)
    if(state==='Working' && body && !reduce.matches) body.animate([{opacity:0},{opacity:1}],240)
    if(state==='To review') move(body,250,0,8)
  } else if (advance) {
    const candidates=new Map(rows().filter(x=>waiting(x) && !x.offline).map(x=>[x.id,x]))
    const next=candidates.get(advance.order.find(id=>candidates.has(id))) || candidates.values().next().value
    openTask(next,'next')
    if(!next && narrow.matches) $('#rows').before($('.rest').cloneNode(true))
  } else {
    if (filters.state && filters.state!==state) filters.state=''
    openTask(t,state==='To review'?'handoff':state==='Needs you'?(t.reason?'recovery':'question'):'work')
  }
  const list=$('#rows'), arrival=$(`[data-do="open-${t.id}"]`)
  if (!reduce.matches && bounds?.height && list?.clientHeight) {
    const visible=r=>r && r.bottom>bounds.top && r.top<bounds.bottom
    const destination=arrival?.getBoundingClientRect()
    if (destination && pos && destination.top<pos.bottom && destination.bottom>pos.top) {
      if (feedback) toast(feedback,state==='Approved')
      return
    }
    if (visible(pos)) {
      for (const node of list.querySelectorAll('h3,.taskRow')) {
        const box=node.getBoundingClientRect()
        if (node!==arrival && box.top<pos.bottom && box.bottom>pos.top)
          node.animate([{opacity:0},{opacity:1}],{duration:140,delay:60,easing:quint,fill:'backwards'})
      }
      const ghost=old.cloneNode(true)
      ghost.removeAttribute('data-do')
      ghost.inert=true
      ghost.className='leaving'
      ghost.style.top=pos.top-bounds.top+list.scrollTop+'px'
      list.firstChild.append(ghost)
      ghost.animate([{opacity:1,transform:'none'},{opacity:0,transform:'translateY(-8px)'}],{duration:200,easing:quint}).onfinish=()=>ghost.remove()
    }
    if(visible(arrival?.getBoundingClientRect())) move(arrival,250,0,8)
  }
  if (feedback) toast(feedback,state==='Approved')
}

function modal(kind,title,body,cta='',action='',disabled=false) {
  sheetKind=kind
  sheet.className=kind
  sheet.innerHTML=`<div class="hgroup"><h2 id="sheet-title">${esc(title)}</h2><span class="grow"></span>${ib('x','dismiss','Close')}</div>
    <div class="sheetBody">${body}</div>${cta?`<div class="hgroup endButtons">${button('Cancel','dismiss','ghost')}${button(cta,action,'primary','',disabled)}</div>`:''}`
  if (!sheet.open) sheet.showModal()
  if (kind!=='zoom') move(sheet,200,0,8)
  const target=sheet.querySelector('input:not([type=file]),textarea,.endButtons button')
  target?.focus()
}
function avatarPicker(inline=false) {
  return `${inline?'':`<div id="avatar">${face(look,100)}</div>
    <label>Name<input id="editName" value="${attr(bots[chat].name)}" maxlength="24"></label>`}
    <div class="picker">
    <div class="looks">${Object.entries(accessories).map(([acc,label])=>`<button data-acc="${acc}" aria-pressed="${acc===look.acc}" title="${label}" aria-label="${label}">${face({...look,acc},40)}</button>`).join('')}</div>
    <div class="colors">${Object.entries(colors).map(([body,color])=>`<button data-body="${body}" aria-pressed="${body===look.body}" title="${body}" aria-label="${body}" style="--body:${color}"></button>`).join('')}</div></div>`
}

function newBot() {
  const roles=Object.entries(starters).slice(1)
  modal('newJob','New bot',`<div class="hgroup"><h3>Choose a starter</h3><small>Optional</small></div>
    <div class="roles">${roles.map(([name,description],i)=>`<button data-do="starter-${i}" aria-pressed="false">
      <span class="hgroup">${icon(['code','bolt','eye','package','file','star'][i],16)}<b>${name}</b></span>
      <small>${description.split('\n')[0]}</small></button>`).join('')}</div>
    <small id="purpose" role="status"></small>
    <div class="hgroup identity"><button id="avatar" title="Edit look" aria-label="Edit look" data-do="appearance-picker">${face(look,50)}</button>
      <label>Name<input id="name" placeholder="Name your bot" maxlength="24"></label>${button('Edit look','appearance-picker','ghost sm')}</div>
    <div hidden id="editAppearance">${avatarPicker(true)}</div>`,'Create bot','create-bot',true)
}

function newTask() {
  const d = drafts.form ??= {bot:chat ?? Math.max(botNames().indexOf(filters.bot),0),project:filters.project||projects[0],request:'',criteria:''}
  modal('newTask','New task',`<label><span id="prompt">What should ${esc(bots[d.bot]?.name || bots[0].name)} do?</span>
    <textarea rows="4" id="request" placeholder="Describe the result you want">${esc(d.request)}</textarea></label>
    <div class="hgroup assignment">
      <label>Bot<select id="pickBot">${options(botNames(),bots[d.bot]?.name)}</select></label>
      <label>Project<select id="project">${options(projects,d.project)}</select></label>
    </div>
    <label id="addCriteria" ${d.criteria?'':'hidden'}>Acceptance criteria<textarea rows="2" id="criteria" placeholder="One check per line">${esc(d.criteria)}</textarea></label>
    <input hidden type="file" multiple id="files">
    <div class="hgroup wrap">${button('Add files','files','secondary sm','plus')}<small class="dropHint">or drop them here</small><span class="grow"></span>${d.criteria?'':button('Add criteria','criteria','secondary sm','list-checks')}</div>
    <small id="limits"></small>
    <div id="uploads" aria-live="polite"></div><small class="negative" role="alert" id="paths"></small>`,
    'Create task','create-task',!d.request.trim())
  restoreCaret($('#request'))
  restoreCaret($('#criteria'))
  $('.sheetBody').insertAdjacentHTML('beforebegin','<small id="fileLimit" class="negative" role="alert" hidden>Attach up to 20 files.</small>')
  drawUploads()
}

let nextUpload=0, fileLimit=false
const offlineBot=bot=>tasks.some(t=>t.bot===bot && t.offline)
function addTaskFiles(files) {
  if(!files.length) return
  const start=attachments.length, room=20-start
  for(const {name,size} of files.slice(0,room)) {
    const file={key:++nextUpload,name,size,attempt:0}
    attachments.push(file)
    upload(file)
  }
  fileLimit=files.length>room
  drawUploads()
  $('#uploads').children[start]?.scrollIntoView({block:'nearest'})
}

let dragTimeout
function showFileDrop(active) {
  clearTimeout(dragTimeout)
  // Chromium can cancel an external drag without dispatching dragleave or dragend.
  if(active) dragTimeout=setTimeout(endFileDrag,1000)
  if(sheet.classList.contains('dropping')===active) return
  sheet.classList.toggle('dropping',active)
  if(sheetKind==='newTask') $('#sheet-title').textContent=active?'Drop files here':'New task'
}
const endFileDrag=()=>showFileDrop(false)
function handleFileDrag(e) {
  if(!e.dataTransfer.types.includes('Files')) return
  e.preventDefault()
  const r=sheet.getBoundingClientRect()
  const inside=sheet.open && sheetKind==='newTask' && e.clientX>=r.left && e.clientX<r.right && e.clientY>=r.top && e.clientY<r.bottom
  if(e.type==='drop'){
    endFileDrag()
    if(inside) addTaskFiles([...e.dataTransfer.files])
    return
  }
  e.dataTransfer.dropEffect=inside?'copy':'none'
  showFileDrop(inside)
}
for(const name of ['dragenter','dragover','drop']) document.addEventListener(name,handleFileDrag)
document.addEventListener('dragleave',e=>{if(!e.relatedTarget) endFileDrag()})
document.addEventListener('dragend',endFileDrag)
window.addEventListener('blur',endFileDrag)
sheet.addEventListener('close',endFileDrag)

function upload(file) {
  const attempt=++file.attempt
  if(file.size>(20<<20)){file.status='oversize';return}
  if(offlineBot(drafts.form.bot)){file.status='failed';return}
  file.status='sending'
  setTimeout(()=>{
    if(!attachments.includes(file) || file.attempt!==attempt) return
    file.status='ready'
    if(sheet.open && sheetKind==='newTask') drawUploads()
  },600)
}
function drawUploads() {
  const focus=document.activeElement.dataset.do
  $('#uploads').innerHTML=attachments.map(f=>{
    const failed=f.status==='failed', large=f.status==='oversize'
    const dot=f.name.lastIndexOf('.')
    const split=dot>0 && f.name.length-dot<=10?dot:f.name.length
    const status=failed?'Upload failed. Connection lost.':large?'This file is over 20 MB.':f.status==='sending'?'Uploading…':''
    return `<div class="upload hgroup" data-state="${f.status}">
      ${icon('file',14)}<div class="grow"><b title="${attr(f.name)}"><span>${esc(f.name.slice(0,split))}</span>${esc(f.name.slice(split))}</b>
      ${status?`<small class="${failed||large?'negative':''}">${status}</small>`:''}</div>
      ${failed?button('Retry','upload-'+f.key,'secondary sm','',offlineBot(drafts.form.bot)):''}
      <button class="btn ghost sm detach" data-do="detach-${f.key}" aria-label="Remove file ${attr(f.name)}">Remove</button></div>`
  }).join('')
  validateTask()
  if(focus) $('#uploads [data-do="'+focus+'"]')?.focus({preventScroll:true})
}
function validateTask(){
  const d=drafts.form
  const error=offlineBot(d.bot)?bots[d.bot].machine+' is offline. Reconnect to make changes.':
    new TextEncoder().encode(d.request.trim()).length>8000?'Use up to 8,000 bytes for the description.':
    d.criteria.split('\n').filter(x=>x.trim()).length>20?'Use up to 20 criteria.':''
  $('#limits').textContent='Upload to '+bots[d.bot].machine+' · Up to 20 files · 20\u00a0MB\u00a0each'
  $('#paths').textContent=error
  $('#fileLimit').hidden=!fileLimit
  $('[data-do="create-task"]').disabled=!d.request.trim() || !!error || attachments.some(f=>f.status!=='ready')
}

function proof() {
  const thumb=$('.proof img')
  sheetKind='zoom'
  sheet.className='zoom'
  sheet.innerHTML=`<div class="veil"></div><img src="${thumb.src}" alt="${attr(task.caption)}" draggable="false">
    <div class="lightTools"><div class="hgroup">
      <b id="sheet-title" class="grow">${esc(task.caption)}<code>cart.svg</code></b><output></output>
      <button class="ib" id="fit"></button><a download="cart.svg" href="${thumb.src}">Save as…</a>
      ${ib('x','dismiss','Close preview')}</div><span>Click or Space to zoom · Esc to close</span></div>`
  const image=$('.zoom img'), fit=$('#fit')
  let scale=1, x=0, y=0, origin, closing=false
  const glide='cubic-bezier(.2,.8,.2,1)'
  const transform=()=>`translate(${x}px,${y}px) scale(${scale})`
  function shade(opacity) {
    for(const node of sheet.querySelectorAll('.veil,.lightTools')) {
      const from=opacity ? 0 : getComputedStyle(node).opacity
      node.getAnimations().forEach(a=>a.cancel())
      node.style.opacity=opacity
      if (!reduce.matches) node.animate([{opacity:from},{opacity}],{duration:240,easing:'ease'})
    }
  }
  function zoom(enlarge,opening=false) {
    if (closing) return
    const box=image.getBoundingClientRect()
    const from=opening?thumb.getBoundingClientRect():box
    image.getAnimations().forEach(a=>a.cancel())
    image.style.transform='none'
    const to=image.getBoundingClientRect()
    const ratio=to.width/thumb.naturalWidth
    scale=enlarge ? (ratio<.999?1/ratio:2) : 1
    x=y=0
    image.style.transform=transform()
    image.classList.toggle('enlarged',enlarge)
    fit.innerHTML=icon(enlarge?'zoom-out':'zoom-in',14)
    fit.title=enlarge?'Fit to window':'Zoom in'
    fit.setAttribute('aria-label',fit.title)
    $('.zoom output').textContent=Math.round(ratio*scale*100)+'%'
    $('.lightTools>span').textContent=enlarge?'Drag or scroll to pan · Space to fit':'Click or Space to zoom · Esc to close'
    if (reduce.matches) return
    const start=`translate(${from.x+from.width/2-innerWidth/2}px,${from.y+from.height/2-innerHeight/2-6}px) scale(${from.width/to.width})`
    image.animate([{transform:start},{transform:transform()}],{duration:320,easing:glide})
  }
  function pan(dx,dy) {
    const limit=(size,room)=>size>room?(size-room)/2+24:0
    const mx=limit(image.offsetWidth*scale,innerWidth), my=limit(image.offsetHeight*scale,innerHeight-100)
    x=Math.max(-mx,Math.min(mx,x+dx))
    y=Math.max(-my,Math.min(my,y+dy))
    image.style.transform=transform()
  }
  sheet.closeProof=()=>{
    if (closing) return
    closing=true
    if(reduce.matches) return sheet.close()
    shade(0)
    const to=thumb.getBoundingClientRect()
    const from=getComputedStyle(image).transform
    image.getAnimations().forEach(a=>a.cancel())
    const end=`translate(${to.x+to.width/2-innerWidth/2}px,${to.y+to.height/2-innerHeight/2-6}px) scale(${to.width/image.offsetWidth})`
    const exit=to.width?image.animate([{transform:from},{transform:end}],{duration:260,easing:glide,fill:'forwards'}):
      image.animate([{opacity:1},{opacity:0}],{duration:240,easing:'ease',fill:'forwards'})
    exit.onfinish=()=>sheet.close()
  }
  fit.onclick=()=>zoom(scale===1)
  $('.veil').onclick=sheet.closeProof
  image.onpointerdown=e=>{image.setPointerCapture(e.pointerId);origin=e}
  image.onpointermove=e=>{
    if (!origin || scale===1 || closing) return
    pan(e.movementX,e.movementY)
  }
  image.onpointerup=e=>{
    if (origin && Math.hypot(e.clientX-origin.clientX,e.clientY-origin.clientY)<4) fit.click()
    origin=null
  }
  image.onpointercancel=()=>origin=null
  image.onwheel=e=>{if(scale>1 && !closing) pan(-e.deltaX,-e.deltaY)}
  const resize=()=>zoom(false)
  window.addEventListener('resize',resize)
  sheet.addEventListener('close',()=>{
    window.removeEventListener('resize',resize)
    thumb.style.visibility=''
    thumb.parentElement.focus({preventScroll:true})
  },{once:true})
  sheet.showModal()
  thumb.style.visibility='hidden'
  shade(1)
  zoom(false,true)
}
function dismiss() {
  if (sheetKind==='zoom') sheet.closeProof()
  else sheet.close()
}
function menu(el,items,width=220) {
  const rect=el.getBoundingClientRect()
  const box=document.createElement('div')
  box.className='menu'
  box.innerHTML=items.map(([label,act,glyph,time,selected])=>`<button class="mi" data-do="${act}">
    ${glyph?icon(glyph,15):''}${time?`<span>${esc(label)}<small>${time}</small></span>${selected?icon('check',13):''}`:esc(label)}</button>`).join('')
  box.style.width=width+'px'
  box.style.left=Math.max(8,Math.min(innerWidth-width-8,rect.right-width))+'px'
  box.style.top=rect.bottom+4+'px'
  app.append(box)
  box.querySelector('button').focus()
  move(box,150,0,-4)
}

function clearFilters() {
  for (const key in filters) filters[key]=''
}
function repaintHome() {
  const y=$('.transcript')?.scrollTop || 0
  paint()
  $('.transcript').scrollTop=y
}

function act(action,el) {
  const t=task
  if (!action) return
  const verb={send:'sendback',opinion:'review','delete-task':'delete','deleted-task':'delete',closed:'close',up:'move',down:'move'}[action] || action
  if(['sendback','review','approve','merge','retry','comment','close','delete','move','start','reopen','stop'].includes(verb) && !offers(t,verb)) return
  const [kind, arg] = action.split(/-(.*)/)
  if(kind==='upload' || kind==='detach') {
    const i=attachments.findIndex(f=>f.key===Number(arg))
    if(i<0) return
    if(kind==='upload') upload(attachments[i])
    else { attachments.splice(i,1); fileLimit=false }
    drawUploads()
    const next=attachments[i] || attachments[i-1]
    $(next?'[data-do="detach-'+next.key+'"]':'[data-do=files]').focus()
    return
  }
  if (kind==='example') {
    sheet.close()
    addExamples()
    clearFilters()
    returnTo=null
    openTask(tasks.find(x=>x.id===arg))
    return
  }
  if (['open','from'].includes(kind)) {
    if (kind==='from') {
      returnTo={ chat, section, trigger:action, y:$('.transcript').scrollTop }
      clearFilters()
      filters.bot=bots[chat].name
    }
    openTask(tasks.find(x=>x.id===arg),kind==='from'?'card':'open')
    return
  }
  if (kind==='chat' && arg!==undefined) {
    if(sheet.open) sheet.close()
    editor=''
    returnTo=null
    chat=currentBot=Number(arg)
    section='chat'
    expanded=''
    reading=true
    paint()
    move($('.transcript'),140)
    return
  }
  if (kind==='note' && !previousRound) {
    if (!fileOpen) { fileOpen=true; paint() }
    return setEditor('note',Number(arg))
  }
  if (kind==='remove') {
    delete draft().notes[arg]
    delete draft()['line'+arg]
    const mode=editor==='send'?'send':''
    const y=$('#reader').scrollTop
    editor=mode
    paint()
    $('#reader').scrollTop=y
    return
  }
  if (kind==='allow'||kind==='deny') {
    const target=tasks.find(x=>x.id===arg)
    target.answer=kind==='allow'?'Allow':'Deny'
    target.step=kind==='allow'?'Copying uploads':'Looking for another way to compare files'
    return change(target,'Working',kind==='allow'?'Allowed once':'Denied',decision(target))
  }
  if (kind==='answer') {
    const target=tasks.find(x=>x.id===arg)
    return change(target,'Working','Answer sent',decision(target))
  }
  const b=bots[chat]
  if(kind==='starter'){
    const was=el.getAttribute('aria-pressed')==='true'
    for(const role of sheet.querySelectorAll('.roles button'))role.setAttribute('aria-pressed',!was && el===role)
    const key=Object.keys(starters)[Number(arg)+1]
    const schedule=starters[key].split('\n')[1]
    $('#purpose').textContent=!was && schedule?schedule+'. Turn it on in Automations.':''
    return
  }
  if(kind==='group'){
    expanded=expanded===arg?'':arg
    repaintHome()
    const group=$('.settingsBody')
    if(group){group.scrollIntoView({block:'nearest'});move(group,140)}
    return
  }
  if(kind==='toggle'){
    const on=el.getAttribute('aria-checked')!=='true'
    if(arg==='notify'||arg==='suggest') b[arg]=on
    el.setAttribute('aria-checked',on)
    return
  }
  switch (action) {
    case 'chat': case 'manage':
      if(section!==action){
        section=action
        expanded=''
        paint()
        move($('.transcript'),140)
      }
      break
    case 'pause': b.paused=!b.paused;repaintHome();break
    case 'save-group':
      if($('#limit') && (!$('#limit').value || !$('#limit').reportValidity())) break
      for(const key of ['agent','access','limit','memory','schedule']) if($('#'+key)) b[key]=$('#'+key).value
      for(const key of ['askFirst','scheduleOn']) {
        const toggle=$(`[data-do="toggle-${key}"]`)
        if(toggle)b[key]=toggle.getAttribute('aria-checked')==='true'
      }
      expanded=''
      repaintHome()
      toast('Saved')
      break
    case 'purpose':
      expanded=expanded==='purpose'?'':'purpose'
      repaintHome()
      $('#purposeEdit')?.focus()
      move($('#purposeEdit')?.parentElement,140)
      break
    case 'cancel-purpose':
    case 'save-purpose':
      if(action==='save-purpose') b.purpose=$('#purposeEdit').value.trim()
      delete b.purposeDraft
      expanded=''
      repaintHome()
      $('[data-do=purpose]').focus()
      break
    case 'look':
      look={acc:b.acc,body:b.body}
      modal('newBot','Edit look',avatarPicker(),'Save','save-look')
      sheet.querySelector('[data-acc][aria-pressed=true]').focus({preventScroll:true})
      break
    case 'save-look':
      if (!$('#editName').value.trim()) break
      Object.assign(b,look,{name:$('#editName').value.trim()})
      sheet.close()
      repaintHome()
      break
    case 'delete-bot': {
      const owned=tasks.filter(t=>t.bot===chat)
      const running=owned.filter(t=>t.state==='Working').length
      const total=owned.length===1?'1 task and its files, plus ':owned.length?`${owned.length} tasks and their files, plus `:''
      const warning=running===1?' 1 task is still working. Its runs will stop first.':running?` ${running} tasks are still working. Their runs will stop first.`:''
      modal('confirm',`Delete ${b.name}?`,`<p>This deletes ${total}${esc(b.name)}’s chats, memory, skills and automations.${warning} Branches with commits and worktrees with unsaved changes stay. You can’t undo this.</p>`,'Delete bot','deleted-bot')
      break
    }
    case 'deleted-bot':
      for(const list of [tasks,conversation]) for(let i=list.length-1;i>=0;i--) if(list[i].bot===chat) list.splice(i,1)
      bots.splice(chat,1)
      for (const t of tasks) if(t.bot>chat)t.bot--
      sheet.close()
      section='chat'
      currentBot=0
      if(!bots.length){chat=null;openTask(null);break}
      chat=0
      paint()
      break
    case 'theme':
      applyTheme(themes.indexOf(theme.preset)===1?0:1)
      $('.utilities').outerHTML=tools()
      break
    case 'appearance':
      modal('themes','Theme',palettes.map((p,i)=>button(p.name,'preset-'+i,'ghost',themes[i]===theme.preset?'check':'')).join(''))
      break
    case 'keys':
      modal('keys','Review shortcuts','<p>J / K &nbsp; Next / Previous task</p><p>Enter &nbsp; Open task</p><p>A &nbsp; Approve</p><p>S &nbsp; Send back</p><p>C &nbsp; Comment</p><p>/ &nbsp; Search</p><p>Esc &nbsp; Back</p>')
      break
    case 'reconnect': {
      const y=$('#reader').scrollTop
      t.offline=false
      paint()
      $('#reader').scrollTop=y
      $('h1').focus({preventScroll:true})
      toast(bots[t.bot].machine+' reconnected')
      break
    }
    case 'retry':
      t.reason=''
      t.error=''
      t.step=t.blocked?'Applying your feedback on '+t.branch:'Reading the catalogue'
      t.blocked=false
      change(t,'Working','Retry started')
      break
    case 'examples': {
      const available=scenarios.filter(t=>!examplesLoaded || tasks.includes(t))
      const guest=tasks.find(t=>t.id==='guest')
      const choices=guest?[{id:'guest',example:'Question'},...available]:available
      const uploadDemo=attachments.length || drafts.form?.request || drafts.form?.criteria?'':button('New task · Uploads','sample-uploads','ghost')
      modal('examples','Review examples',choices.map(x=>button(x.example,'example-'+x.id,'ghost')).join('')+uploadDemo)
      break
    }
    case 'sample-uploads': {
      sheet.close()
      drafts.form={bot:0,project:'Store',request:'Check the new receipt against the sample order.',criteria:''}
      attachments=['order.csv','receipt.png','walkthrough.mov'].map((name,i)=>({
        key:++nextUpload,name,size:i===2?24<<20:4096,attempt:0,status:['ready','failed','oversize'][i],
      }))
      newTask()
      break
    }
    case 'reset': localStorage.removeItem(storeKey); location.reload(); break
    case 'roster':
      if(!bots.length){act('new-bot');break}
      chat=currentBot
      reading=false
      returnTo=null
      editor=''
      paint()
      break
    case 'clear':
    case 'tasks':
    case 'mine':
      clearFilters()
      if (action==='mine') filters.bot=bots[chat].name
      returnTo=action==='mine'?{chat,section,trigger:'mine',y:$('.transcript')?.scrollTop || 0}:null
      openTask(rows().find(waiting) || (action==='mine'?rows()[0]:null))
      reading=false
      $('#surface').classList.remove('readingTask')
      $('#rows').draw()
      break
    case 'back-home':
    case 'back':
      if(chat!==null){reading=false;paint();break}
      if (returnTo && !(narrow.matches && reading && returnTo.trigger==='mine')) {
        chat=currentBot=returnTo.chat
        section=returnTo.section || 'chat'
        reading=true
        paint()
        if ($('.transcript')) $('.transcript').scrollTop=returnTo.y
        if(returnTo.trigger) $(`[data-do="${returnTo.trigger}"]`)?.focus({preventScroll:true})
        returnTo=null
      } else {
        reading=false
        $('#surface').classList.remove('readingTask')
        $('#rows').show()
        $('#rows [aria-pressed=true]')?.focus({preventScroll:true})
      }
      break
    case 'prev': case 'next': step(action==='prev'?-1:1,false); break
    case 'round': {
      const by=bots[t.bot].name
      menu(el,[
        [`Round ${t.round} · ${by}`,'latest','clock','22 Dec, 22:39',!previousRound],
        [`Round 1 · ${by}`,'previous','clock','22 Dec, 21:46',previousRound],
      ],260)
      break
    }
    case 'latest':
    case 'previous':
    case 'request':
    case 'scope':
    case 'file': {
      const y=$('#reader').scrollTop
      if(action==='request') t.expanded=!t.expanded
      if(action==='file') fileOpen=!fileOpen
      if(action==='scope') everything=!everything
      if(action==='previous'||action==='latest') {
        previousRound=action==='previous'
        editor=''
        paint()
        $('[data-do="round"]')?.focus()
        break
      }
      paint()
      $('#reader').scrollTop=y
      $(action==='scope'?'.mini [aria-pressed=true]':`[data-do="${action}"]`)?.focus({preventScroll:true})
      break
    }
    case 'comment': case 'send': setEditor(action); break
    case 'cancel': {
      const origin=editor==='note'?'note-'+line:editor
      setEditor('')
      $(`[data-do="${origin}"]`)?.focus()
      break
    }
    case 'submit': {
      if(!offers(t,editor==='comment'?'comment':'sendback')) return
      const d=draft(), value=$('#editor').value.trim()
      if (editor==='send') {
        const failed=t.criteria?.filter(c=>c.status==='Failed').map(c=>'Failed · '+c.name) || []
        t.blocked=false
        delete t.savedNote
        t.sent=[value,...Object.entries(d.notes).map(([n,text])=>`${t.file}:${Math.abs(n)} ${text}`),...failed].filter(Boolean).join(' · ')
        delete drafts[t.id+(t.round||1)]
        t.round=(t.round||1)+1
        const round=t.round
        t.reason=''
        t.step='Applying your feedback'
        change(t,'Working','Sent back · Round '+t.round)
        if (['cart','email'].includes(t.id)) setTimeout(()=>{
          if(t.state!=='Working' || t.round!==round) return
          t.handedRound=round
          const fix=t.id==='email'?'+  return items(order) + formatMoney(order)':'+  notifyTabs(cart)'
          t.delta=[t.code[0],...t.code.slice(1,-1).filter(l=>l.startsWith('+')).map(l=>'-'+l.slice(1)),fix,' }']
          t.full=t.code.filter(l=>!l.startsWith('+')).slice(0,-1).concat(fix,' }')
          if (t.id==='cart') {
            t.delta=['   guest.clear()',fix,'   return cart']
            t.full=[...t.code.slice(0,-2),fix,...t.code.slice(-2)]
          }
          t.revised=t.id==='email'?'Receipts now use the currency’s decimal places. A yen total of ¥1,200 has no trailing zeroes.':'The other tabs now receive the updated cart as soon as the save finishes.'
          if (task===t && chat===null && !editor && !sheet.open && !document.activeElement.matches('input,textarea,select')) change(t,'To review','Round '+t.round+' is ready to review')
          else { t.state='To review'; if ($('#rows')) renderRows() }
        },4500)
      } else {
        const y=$('#reader').scrollTop
        if(editor==='note'){
          d.notes[line]=value
          delete d['line'+line]
        } else {
          t.comments ??= []
          t.comments.push(value)
          d.comment=''
        }
        const saved=editor==='note'
        editor=''
        paint()
        $('#reader').scrollTop=y
        if (saved) $(`[data-do="note-${line}"]`)?.focus({preventScroll:true})
        if (saved) move($('[data-do="send"]'),180,0,2)
        else toast('Comment sent')
      }
      save()
      break
    }
    case 'pr': modal('pr','Store · #184',`<h2>${t.title}</h2><p>${t.branch} → main · ${t.merged?'Merged':'Open'}</p><h3>PR checks</h3><p>Build · Passed</p><p>Unit tests · Passed</p>`); break
    case 'approve': case 'merge': {
      pending=decision(t)
      const merge=action==='merge', signed=t.state==='Approved'
      modal('confirm',merge?`Merge PR #${t.pr}?`:`Approve “${t.title}”?`,
        `<p>${merge?`Squash Store#${t.pr} at ${t.sha} into main. This can’t be undone from Zoes. ${signed?'':'This also approves the task.'}`:`This accepts round ${t.round||1}. Your files, branch and pull request stay as they are.`}</p>
        ${exceptions(t)}
        ${Object.keys(draft().notes).length?'<p>Your notes won’t be sent.</p>':''}`,
        merge?(signed?'Merge pull request':'Merge and approve'):'Approve',merge?'merged':'approved')
      break
    }
    case 'merged': case 'approved':
      sheet.close()
      if (pending.task!==t || !tasks.includes(t) || pending.revision!==decision(t).revision || !offers(t,action==='merged'?'merge':'approve')) {
        const removed=!tasks.includes(t)
        openTask(removed?null:t,'keys')
        const changeReason=t.state==='To review'?`Check round ${t.round||1} again.`:`${t.state} · ${t.age}.`
        const message=removed?'This task was removed.':`This task changed. ${changeReason}`
        const warn=document.createElement('p')
        warn.className='well'
        warn.role='alert'
        warn.tabIndex=-1
        warn.textContent=message
        if (removed) $('article').replaceChildren(warn)
        else $('h1').after(warn)
        warn.focus()
        break
      }
      if (action==='merged') t.merged=true
      change(t,'Approved',action==='merged'?'Pull request merged':'Approved · '+t.title,pending)
      break
    case 'more': {
      const items=[]
      if(offers(t,'stop') && $('[data-do=stop]')?.offsetWidth===0) items.push(['Stop','stop','stop'])
      if(offers(t,'review') && !t.reviewing) items.push(['Second opinion','opinion','eye'])
      if(offers(t,'close')) items.push(['Close','close','x'])
      if(offers(t,'delete')) items.push(['Delete task…','delete-task','trash'])
      if(items.length) menu(el,items)
      break
    }
    case 'opinion': {
      const agents=t.reviewers ?? ['Claude','Codex']
      const author=bots[t.bot].agent || (t.bot===0?'Claude':'Codex')
      const selected=agents.find(name=>name!==author) || agents[0]
      const choices=agents.map(name=>`<button class="hgroup" data-do="reviewer" role="radio" id="task-reviewer-${name.toLowerCase()}" value="${name}"
        aria-checked="${name===selected}" tabindex="${name===selected?0:-1}">${icon(name==='Claude'?'claude':'openai',14)}${name==='Claude'?'Claude Code':name}<span class="grow"></span>${icon('check',13)}</button>`)
      modal('opinion','Second opinion',agents.length?`<p>Read-only review of ${esc(t.branch)} at ${esc(t.sha)}.</p>
        <div id="reviewer" role="radiogroup" aria-label="Agent">${choices.join('')}</div>`:'<p>No agent available for read-only review.</p>','Start review','start-review',!agents.length)
      $('#reviewer [aria-checked=true]')?.focus()
      break
    }
    case 'reviewer':
      for (const row of $('#reviewer').children) {
        row.setAttribute('aria-checked',row===el)
        row.tabIndex=row===el?0:-1
      }
      el.focus()
      break
    case 'start-review':
      sheet.close()
      if (!offers(t,'review')) break
      t.reviewer=$('#reviewer [aria-checked=true]').value
      t.reviewing=true
      paint()
      toast('Reviewing changes…')
      setTimeout(()=>{
        if (!t.reviewing) return
        t.reviewing=false
        t.reviewResult='No findings.'
        if(task===t && chat===null && !editor && !sheet.open) {
          const scroll=$('#reader').scrollTop
          paint()
          $('#reader').scrollTop=scroll
        }
      },4200)
      break
    case 'delete-task':
      modal('confirm',`Delete “${t.title}”?`,'<p>This deletes the task, proof and comments. Your branch, worktree and pull request stay. You can’t undo this.</p>','Delete task','deleted-task')
      break
    case 'deleted-task':
      sheet.close()
      for (const list of [tasks,conversation]) if (list.includes(t)) list.splice(list.indexOf(t),1)
      for(let r=1;r<=(t.round||1);r++) delete drafts[t.id+r]
      save()
      openTask(rows().find(x=>waiting(x) && !x.offline) || rows()[0],'keys')
      toast('Task deleted')
      break
    case 'close':
      if (t.file && !t.merged) modal('confirm',`Close “${t.title}”?`,`<p>1 unmerged commit will stay on ${esc(t.branch)}.${offers(t,'stop')?' Active runs will stop.':''}</p>`,'Close task','closed')
      else act('closed')
      break
    case 'closed': sheet.close(); t.blocked=false; t.reason='Closed by you · Now'; change(t,'Closed','Task closed'); break
    case 'reopen':
      t.reason=submitted(t)?'':'Reopened'
      t.quiet=false
      change(t,submitted(t)?'To review':'Needs you','Reopened')
      break
    case 'stop':
      if(t.reviewing) {
        t.reviewing=false
        t.reviewResult='Stopped'
        paint()
        break
      }
      t.reason='You stopped it'
      change(t,'Needs you','Stopped')
      break
    case 'wake':
      bots[t.bot].paused=false
      paint()
      break
    case 'view-queue':
      clearFilters()
      filters.bot=bots[t.bot].name
      filters.state='Planned'
      paint()
      reading=false
      $('#surface').classList.remove('readingTask')
      $('#rows').draw()
      break
    case 'start': t.step='Reading the request'; change(t,'Working','Started'); break
    case 'up': case 'down': {
      const other=neighbour(t,action==='up'?-1:1)
      const pos=t.position
      t.position=other.position
      other.position=pos
      filters.bot=bots[t.bot].name
      paint()
      break
    }
    case 'observed':
      $('#commandEvent').scrollIntoView({block:'center'})
      $('#commandEvent').focus({preventScroll:true})
      break
    case 'attachment': modal('file',t.attachment,`<div class="output selectable">${esc(t.contents)}</div>`); break
    case 'proof': proof(); break
    case 'dismiss': dismiss(); break
    case 'appearance-picker': {
      const box=$('#editAppearance')
      box.hidden=!box.hidden
      $('.identity .btn').textContent=box.hidden?'Edit look':'Done'
      if(!box.hidden) box.scrollIntoView({block:'nearest'})
      break
    }
    case 'criteria':
      $('#addCriteria').hidden=false
      el.remove()
      $('#criteria').focus()
      break
    case 'new-bot': look={body:'mint',acc:'none'}; newBot(); break
    case 'new-task': bots.length?newTask():act('new-bot'); break
    case 'files': $('#files').click(); break
    case 'create-bot': {
      const job=$('.roles [aria-pressed=true] b')?.textContent || 'None'
      const [purpose,schedule]=starters[job].split('\n')
      if(!bots.length){clearFilters();returnTo=null;task=null;delete drafts.form}
      bots.push({...look,name:$('#name').value.trim(),purpose,schedule:schedule?.split(' · ')[0],machine:'This Mac'})
      chat=currentBot=bots.length-1
      section='chat'
      reading=true
      rosterQuery=''
      expanded=''
      sheet.close()
      paint()
      break
    }
    case 'create-task': {
      validateTask()
      if (el.disabled) break
      const d=drafts.form, bot=$('#pickBot').selectedIndex
      const position=tasks.filter(x=>x.bot===bot && x.state==='Planned').length+1
      const owner=bots[bot]
      const planned=owner.paused || tasks.filter(x=>x.bot===bot && x.state==='Working').length>=(owner.limit||1)
      const created={...d,bot,title:d.request.trim().split('\n')[0],request:[d.request,d.criteria,...attachments.map(f=>f.name)].filter(Boolean).join('\n'),state:planned?'Planned':'Working',id:Date.now().toString(),age:'Now',step:'Reading the request',position}
      tasks.unshift(created)
      conversation.push(created)
      delete drafts.form
      attachments=[]
      fileLimit=false
      save()
      sheet.close()
      clearFilters()
      returnTo=chat===null?null:{chat,section,y:$('.transcript')?.scrollTop||0}
      openTask(created,'work')
      break
    }
    case 'message': {
      const b=bots[chat]
      if (!b.message?.trim()) break
      b.messages ??= []
      b.messages.push(b.message)
      b.message=''
      paint()
      $('.transcript').scrollTop=$('.transcript').scrollHeight
      break
    }
    default:
      if (kind==='preset') {
        applyTheme(Number(arg))
        sheet.close()
        if($('.utilities')) $('.utilities').outerHTML=tools()
      }
  }
}

document.addEventListener('click',e=>{
  const el=e.target.closest('button')
  const active=$('.menu')
  if (active) {
    active.remove()
    if (el===active.trigger) return
  }
  if (!el) return
  for (const key of ['acc','body']) if (el.dataset[key]) {
    look[key]=el.dataset[key]
    $('#avatar').innerHTML=face(look,sheetKind==='newJob'?50:100)
    if (key==='body') for (const tile of sheet.querySelectorAll('[data-acc]')) tile.innerHTML=face({...look,acc:tile.dataset.acc},40)
    for (const b of sheet.querySelectorAll(`[data-${key}]`)) b.setAttribute('aria-pressed',b===el)
    return
  }
  if(e.detail===0 && el.dataset.do?.startsWith('open-'))openTask(tasks.find(t=>t.id===el.dataset.do.slice(5)),'keys')
  else act(el.dataset.do,el)
  if ($('.menu')) $('.menu').trigger=el
})
sheet.addEventListener('cancel',e=>{e.preventDefault();sheet.classList.contains('dropping')?endFileDrag():dismiss()})
document.addEventListener('input',e=>{
  const input=e.target, v=input.value, id=input.id, f=drafts.form
  if (input.dataset.filter || id==='search') {
    filters[input.dataset.filter || 'search']=v
    const pos=input.selectionStart
    openTask(rows().find(waiting) || rows()[0],'keys')
    reading=false
    $('#surface').classList.remove('readingTask')
    $('#rows').draw()
    const next=id?$('#search'):$(`[data-filter="${input.dataset.filter}"]`)
    next.focus()
    if(id) next.setSelectionRange(pos,pos)
  }
  if (id==='findBot') {rosterQuery=v;renderRoster()}
  if (id==='name') $('[data-do="create-bot"]').disabled=!v.trim()
  if (id==='editName') $('[data-do=save-look]').disabled=!v.trim()
  if (id==='purposeEdit') bots[chat].purposeDraft=v
  if (id==='message') bots[chat].message=v
  if (id==='files') {
    addTaskFiles([...input.files])
    input.value=''
  }
  if (id==='pickBot') {
    f.bot=input.selectedIndex
    attachments.forEach(upload)
    drawUploads()
    $('#prompt').textContent=`What should ${v} do?`
    save()
  }
  if (['request','project','criteria'].includes(id)) {
    f[id]=v
    validateTask()
    save()
  }
  if (id==='editor') {
    draft()[editor==='note'?'line'+line:editor]=v
    $('[data-do="submit"]').disabled=!v.trim() && !(editor==='send' && Object.keys(draft().notes).length)
    save()
  }
  if (input.name==='answer' || id==='custom') {
    const box=input.closest('.askBox'), cta=box.querySelector('button')
    tasks.find(x=>'answer-'+x.id===cta.dataset.do).answer=v
    if(id==='custom') box.querySelectorAll('input[type=radio]').forEach(el=>el.checked=false)
    else box.querySelector('#custom').value=''
    cta.disabled=!v.trim()
  }
})
function step(dir,key) {
  const list=rows()
  const other=list[list.indexOf(task)+dir]
  if (other) openTask(other,key?'keys':'open')
}
document.addEventListener('keydown',e=>{
  const el=e.target, k=e.key, menu=$('.menu')
  if (e.isComposing || e.metaKey || e.ctrlKey || e.altKey) return
  if (sheet.open) {
    if (el.matches('[data-do=reviewer]') && ['ArrowUp','ArrowDown'].includes(k)) {
      e.preventDefault()
      const rows=[...el.parentElement.children]
      rows[rows.indexOf(el)+(k==='ArrowDown'?1:-1)]?.click()
    }
    if (sheetKind==='zoom' && k===' ' && el.id==='fit') {
      e.preventDefault()
      if (!e.repeat) el.click()
    }
    if (e.repeat && k==='Enter' && !el.matches('textarea,input')) e.preventDefault()
    return
  }
  if (menu) {
    if (k==='Tab') { menu.trigger.focus(); menu.remove(); return }
    if(k==='Escape'){menu.trigger.focus();menu.remove()}
    if(k==='ArrowDown' || k==='ArrowUp') {
      e.preventDefault()
      const items=[...menu.children], i=items.indexOf(el)
      items[(i+(k==='ArrowDown'?1:-1)+items.length)%items.length].focus()
    }
    return
  }
  if(el.id==='purposeEdit' && k==='Escape'){
    e.preventDefault()
    act('purpose')
    $('[data-do=purpose]').focus()
    return
  }
  if(el.matches('input,textarea,select')) {
    if (k==='Escape') { e.preventDefault(); editor?act('cancel'):el.blur() }
    if (k==='Enter' && el.id==='message') act('message')
    return
  }
  if (!bots.length) return
  if (chat!==null) {
    if (k==='Escape' && narrow.matches) act('back')
    if (k==='/' && $('#findBot').offsetWidth) {e.preventDefault();$('#findBot').focus()}
    if (el.closest('#roster') && ['ArrowUp','ArrowDown'].includes(k)) {
      e.preventDefault()
      const next=k==='ArrowUp'?el.previousElementSibling:el.nextElementSibling
      if(next){el.tabIndex=-1;next.tabIndex=0;next.focus()}
    }
    return
  }
  if (e.repeat && (k==='Enter' || k===' ')) { e.preventDefault(); return }
  if (!editor && el.closest('.line') && k==='Escape') {
    e.preventDefault()
    $('[data-do="file"]').focus()
    return
  }
  if (k==='Escape') { act(editor?'cancel':'back'); return }
  if (editor) return
  if (k==='/' && $('#search')?.offsetWidth) { e.preventDefault(); $('#search').focus(); return }
  if (el.closest('.line') && ['ArrowUp','ArrowDown'].includes(k)) {
    e.preventDefault()
    const row=el.closest('.line')
    const next=(k==='ArrowDown'?row.nextElementSibling:row.previousElementSibling)?.querySelector('button')
    if (next) { el.tabIndex=-1; next.tabIndex=0; next.focus() }
    return
  }
  if (['ArrowUp','ArrowDown','j','k'].includes(k)) {
    e.preventDefault()
    const picking=narrow.matches && !reading
    step(['ArrowUp','k'].includes(k)?-1:1,true)
    if (picking) {
      reading=false
      $('#surface').classList.remove('readingTask')
      $('#rows').show()
      $('#rows [aria-pressed=true]')?.focus({preventScroll:true})
    }
  }
  if(k==='Enter' && !el.closest('button') && task) { e.preventDefault(); openTask(task,'keys') }
  if (!e.repeat && task && (reading || !narrow.matches)) {
    const action={a:'approve',s:'send',c:'comment'}[k]
    if (action && $(`footer [data-do="${action}"]:enabled`)) {
      e.preventDefault()
      act(action)
    }
  }
})
window.addEventListener('resize',()=>chat===null?$('#rows')?.draw():$('#roster')?.onscroll())
paint()
move($('#reader'),140)
