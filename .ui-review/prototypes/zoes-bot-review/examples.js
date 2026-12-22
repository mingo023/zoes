export const bots = [
  { name: 'Mira', purpose:'Fixes bugs in the store', body: 'violet', acc: 'glasses', machine: 'Studio' },
  { name: 'Pip', purpose:'Looks after orders and receipts', body: 'orange', acc: 'headphones', machine: 'This Mac' },
  { name: 'Atlas', purpose:'Keeps builds and tests healthy', body: 'mint', acc: 'sprout', machine: 'Dev box' },
]

export const starters = {
  'None': '',
  'Bug fixer': 'Reproduce bugs, fix the cause and add a regression test.',
  'CI watcher': 'Find failing checks, explain the cause and suggest a fix.\nEvery hour · Off',
  'Reviewer': 'Review changes for bugs and missing tests. Cite files and lines.',
  'Dependency updater': 'Check for dependency updates and test compatible upgrades.\nMondays at 09:00 · Off',
  'Docs keeper': 'Find outdated instructions and update them against the code.\nFridays at 09:00 · Off',
  'Release notes': 'Summarize changes since the last release for people using the app.',
}

export function taskActions(t) {
  if (t.offline) return []
  if (t.actions) return t.actions
  const actions=['close']
  switch (t.state) {
    case 'Closed': return ['reopen','delete']
    case 'Planned':
      if (!bots[t.bot].paused) actions.push('start')
      if (t.position) actions.push('move')
      return actions
    case 'Approved': actions.push('reopen','delete'); break
    case 'Working': return ['comment','stop','close']
    case 'Needs you':
      if (t.question && !t.reason) return ['comment','stop','close']
      if (t.blocked || t.error) actions.push('retry')
      actions.push('comment','sendback')
      break
    case 'To review':
      actions.push('approve','sendback','comment')
      if (t.code) actions.push('review')
      break
  }
  if (t.reviewing) actions.push('stop')
  if (t.pr && !t.merged && ['Approved','To review'].includes(t.state)) actions.push('merge')
  return actions
}

export const tasks = [
  {
    id: 'guest', bot: 1, project: 'Store', state: 'Needs you', age: '46m', title: 'Link guest orders to accounts',
    request: 'Let buyers see orders placed before they signed up. Keep other people’s orders private.',
    question: 'Which orders should I link?',
    context: 'Two past orders share this email, but only one has a verified address.',
    choices: ['Only verified orders', 'Ask the buyer to confirm each order'],
    step: 'Linking past orders', branch: 'fix/guest-orders',
  },
  {
    id: 'cart', bot: 0, project: 'Store', state: 'To review', age: '32m', title: 'Keep the cart after sign-in',
    request: 'Keep items added as a guest when the buyer signs in. Test the change and show me the cart.',
    summary: 'Signing in used to replace the guest cart with the saved one. I now combine both carts and clear the guest copy after the save succeeds.',
    branch: 'fix/cart', sha: 'bd20a4f', pr: 184, file: 'src/cart.ts',
    code: [' export async function signIn(user: User) {', '-  return loadCart(user.id)', '+  const saved = await loadCart(user.id)', '+  const cart = merge(saved, guest.items)', '+  await saveCart(user.id, cart)', '+  guest.clear()', '+  return cart', ' }'],
    check: 'Guest items survive sign-in', unchecked: 'Sign-in works with two tabs open',
    decision: 'I added the quantities when both carts contain the same item.',
    open: 'I tested one browser tab. A second tab might still show the old quantity.',
    proof: 'cart.svg', caption: 'Cart after sign-in', command: 'npm test -- cart', output: '4 passed · 0 failed',
  },
  {
    id: 'email', bot: 1, project: 'Store', state: 'To review', age: '18m', title: 'Add totals to email receipts',
    request: 'Show a clear total on each receipt, including the buyer’s currency.',
    summary: 'Receipts now show the total below the order items. I used the currency stored on the order.',
    branch: 'fix/receipt', sha: '210aef6', file: 'mail/receipt.ts',
    code: [' export function receipt(order: Order) {', '-  return items(order)', '+  const total = order.total.toFixed(2)', '+  return items(order) + total + order.currency', ' }'],
    check: 'Receipts include a total', unchecked: 'Currencies with no decimal places', command: 'npm test -- receipt', output: '2 passed · 0 failed',
    open: 'Should amounts in yen have decimal places?',
  },
  {
    id: 'ci', bot: 2, project: 'Studio', state: 'Working', age: '12m', title: 'Find flaky integration tests',
    source: 'Schedule · Nightly checks', request: 'Rerun the failures from last night and isolate flaky tests.',
    step: 'Rerunning the upload suite', branch: 'test/uploads',
  },
  {
    id: 'tax', bot: 2, project: 'Store', state: 'Planned', age: '9m', title: 'Test tax rounding',
    request: 'Cover half-cent values in the checkout tests.', position: 2,
  },
  {
    id: 'build', bot: 2, project: 'Studio', state: 'Planned', age: '21m', title: 'Trim the release build',
    request: 'Remove unused assets from the release build. Compare the bundle size before and after.', position: 1,
  },
  {
    id: 'docs', bot: 0, project: 'Store', state: 'Approved', age: '2h', title: 'Document the import format',
    request: 'Write a concise CSV example for the import guide.',
    summary: 'I added an example with quoted names, a header and two records.', command: 'npm test -- import', output: '5 passed · 0 failed',
    check: 'Both records import correctly',
  },
  {
    id: 'legacy', bot: 1, project: 'Store', state: 'Closed', age: '1d', title: 'Audit the old discount codes',
    request: 'Find discount codes we can retire.', reason: 'From before tasks · Done',
  },
  {
    id: 'quiet', bot: 2, project: 'Studio', state: 'Closed', age: '2d', title: 'Check package updates',
    source: 'Schedule · Dependencies', request: 'Look for new dependency releases.', quiet: true, reason: 'Nothing to review · All packages are current.',
  },
]

export const scenarios = [
  {
    id:'permission', example:'Permission', bot:2, project:'Studio', state:'Needs you', age:'38m',
    title:'Move uploads to the new bucket', request:'Copy the uploads and compare the file counts. Keep the original files.',
    question:'Allow the copy to the new bucket?', actor:'Copy uploads',
    permission:'rclone copy store-old:uploads store-new:uploads', context:'Copy files from store-old to store-new. This request covers one command.',
    step:'Copying uploads',
  },
  {
    id:'failed', example:'Failed', bot:0, project:'Store', state:'Needs you', age:'35m',
    title:'Import the supplier catalogue', request:'Import the new prices and flag any missing product IDs.',
    reason:'Failed', error:'Claude exited with status 1. API error 529 · Overloaded.',
  },
  {
    id:'nohandin', example:'Stopped without handing in', bot:2, project:'Studio', state:'Needs you', age:'28m',
    title:'Profile the slow build', request:'Find which build step takes the most time and suggest one change.',
    reason:'Stopped without handing in', lastReply:'The linker takes most of the time. I still need to compare the cached build.',
  },
  {
    id:'stopped', example:'Stopped by you', bot:0, project:'Store', state:'Needs you', age:'21m',
    title:'Rewrite the search filters', request:'Make size and colour filters work together on mobile.',
    reason:'You stopped it', lastReply:'I found two filters that reset each other when the size changes.',
  },
  {
    id:'gonebranch', example:'Can’t continue · Missing branch', bot:0, project:'Store', state:'Needs you', age:'19m',
    title:'Keep gift cards on returned orders', request:'Restore the gift card balance after a return.',
    reason:'Can’t continue', branch:'fix/gift-card-refunds', blocked:true, round:2,
    sent:'Please cover a partial return as well.', savedNote:{at:'src/refunds.ts:42',text:'Credit only the returned items.'},
    summary:'I restored the full gift card balance when an order is returned.',
    criteria:[{name:'A full return restores the original balance',status:'Passed',method:'Compared the balances before and after a return'}],
  },
  {
    id:'elsewhere', example:'Can’t continue · Branch in use', bot:1, project:'Store', state:'Needs you', age:'17m',
    title:'Keep the delivery date after checkout', request:'Show the expected delivery date on the order page.',
    reason:'Can’t continue', branch:'fix/delivery-date', blocked:true, folder:'/Users/dev/Projects/store', round:2,
    sent:'Please check orders placed just before midnight.', savedNote:{at:'src/delivery.ts:68',text:'Use the buyer’s time zone here.'},
    summary:'I added the estimated delivery date to each order.',
    criteria:[{name:'The order shows the date at checkout',status:'Passed',method:'Compared the order page with the confirmation email'}],
  },
  {
    id:'checks', example:'Mixed check results', bot:1, project:'Store', state:'To review', age:'16m',
    title:'Prevent duplicate orders on retry', request:'Make checkout safe to retry, even on a slow connection.',
    summary:'Retries reuse the order number. Two tabs can still create a duplicate.',
    sha:'92ce5f7', branch:'fix/retry', file:'src/checkout.ts', code:[' export function pay(cart: Cart) {','-  return createOrder(cart)','+  return createOrder(cart, cart.orderId)',' }'],
    command:'npm test -- retry || true', output:'1 failed · 3 passed\nTwo tabs created two orders. Expected 1, received 2.',
    criteria:[
      {name:'Two tabs place only one order',status:'Failed',observed:true},
      {name:'An offline retry preserves the order number',status:'Not checked'},
      {name:'A double click creates one order',status:'Passed',method:'Clicked Pay twice in Safari',sha:'8de722a'},
      {name:'The receipt shows the original order number',status:'Passed',method:'Compared the receipt with the order'},
    ],
  },
  {
    id:'rewrite', example:'Rewritten branch history', bot:0, project:'Store', state:'To review', age:'11m',
    title:'Show stock on the product page', request:'Show how many items are left when stock is low.',
    summary:'The product page shows the remaining quantity below five items. I rebased the change onto main.',
    round:2, handedRound:2, rewritten:true, sha:'bc20af8', branch:'fix/stock', file:'src/product.ts',
    code:[' export function label(count: number) {',"-  return 'In stock'", "+  if (!count) return 'Sold out'", "+  return count < 5 ? count + ' left' : 'In stock'",' }'],
    check:'Low stock shows the exact quantity', command:'npm test -- product', output:'6 passed · 0 failed',
  },
  {
    id:'offline', example:'Offline machine', project:'Store', state:'To review', age:'7m',
    title:'Resize the hero images', request:'Serve the right image width for every display.',
    summary:'The store now serves three image widths. A phone downloads the smallest image.',
    criteria:[{name:'Images fit at 360 px',status:'Passed',method:'Checked the narrow layout in Safari'}],
    offline:true, cachedActions:['approve','sendback','comment','close'], updated:'22 Dec, 19:46', attachment:'image-sizes.txt',
    contents:'Image widths in pixels\n\nPhone     360\nTablet    768\nDesktop  1440',
    branch:'fix/images', sha:'c2e878b', file:'src/images.ts', counts:[3,1],
    code:[' export function width(screen: number) {','-  return 1440','+  if (screen <= 360) return 360','+  if (screen <= 768) return 768','+  return 1440', ' }'],
  },
  {
    id:'continued', example:'Continued by a new worker', bot:2, project:'Studio', state:'Working', age:'5m',
    title:'Keep uploads resumable', request:'Continue an upload after the connection drops.',
    round:2, continued:true, branch:'fix/resume', step:'Testing a second interruption',
    sent:'Keep the first upload ID after a second interruption.',
    summary:'The upload resumes at the last saved chunk after a connection drops.',
    check:'One interrupted upload resumes', command:'npm test -- uploads', output:'4 passed · 0 failed', sha:'2c4bf9d',
  },
  {
    id:'missing', example:'Unavailable diff', bot:0, project:'Store', state:'Approved', age:'5h',
    title:'Update the returns guide', request:'Explain the 30-day return policy and link to the return form.',
    summary:'The guide now lists the return window and links directly to the form.',
    criteria:[{name:'The return form opens',status:'Passed',method:'Followed the link from the guide'}],
    branch:'docs/returns', sha:'3147eaf', file:'docs/returns.md', counts:[8,3], missing:true,
  },
]
