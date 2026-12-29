const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

/* ---------- Demo script ----------
   Each session has transcript lines that appear at given times (ms after
   the demo starts) and state changes: working → done | waiting. Lines are
   styled roughly like each agent's own TUI. */

const esc = (s) => s.replace(/[&<>]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;' }[c]));
const user = (t) => `<span class="t-user">❯ ${esc(t)}</span>`;
const tool = (name, arg) => `<span class="t-ok">●</span> <b>${name}</b>(${esc(arg)})`;
const out = (t) => `  <span class="t-dim">⎿</span>  ${t}`;
const say = (t) => `● ${t}`;
const codexUser = (t) => `<span class="t-user">› ${esc(t)}</span>`;
const codex = (t) => `<span class="t-dim">•</span> ${t}`;
const codexOut = (t) => `  <span class="t-dim">└</span> ${t}`;

const SESSIONS = [
  {
    agent: 'claude',
    startedAgo: 0,
    state: 'working',
    lines: [
      [900, tool('Read', 'tests/checkout.test.js')],
      [900, out('Read 24 lines')],
      [2200, say('Checkout treats 1,999 cents as €1,999.')],
      [3300, tool('Update', 'src/price.ts')],
      [3300, out('<span class="t-add">3 additions</span>, <span class="t-del">1 removal</span>')],
      [4600, tool('Bash', 'npm test')],
      [5800, out('48 passed')],
      [6900, say('The total is now €19.99.')],
    ],
    events: [[6900, 'done']],
  },
  {
    agent: 'claude',
    startedAgo: 40,
    state: 'working',
    lines: [
      [0, user('Add an index for orders by customer')],
      [1500, tool('Write', 'migrations/0042_orders_customer_idx.sql')],
      [1500, out('Wrote 3 lines')],
    ],
    events: [[5200, 'waiting']],
    question: '<b>Bash command</b>\n\n  npm run migrate\n\nApply this migration to your local database?',
    afterYes: [
      [300, tool('Bash', 'npm run migrate')],
      [1500, out('Applied 0042_orders_customer_idx (38 ms)')],
      [2300, say('Added the index on orders by customer.')],
    ],
  },
  {
    agent: 'codex',
    startedAgo: 95,
    state: 'working',
    lines: [
      [0, codexUser('Fix N+1 queries in the orders API')],
      [0, codex('Read orders.ts and customers.ts')],
      [1400, codex('<code>listOrders</code> loads each customer separately.')],
      [2600, codex('Edited orders.ts (<span class="t-add">+9</span> <span class="t-del">-4</span>)')],
      [3500, codex('Ran npm test')],
      [3500, codexOut('31 passed')],
      [4200, codex('<code>listOrders</code> now fetches all customers in one query.')],
    ],
    events: [[4200, 'done']],
  },
  {
    agent: 'shell',
    startedAgo: 0,
    state: 'idle',
    lines: [
      [0, '<span class="t-dim">~/docs main $</span> git status'],
      [0, 'On branch main'],
      [0, 'nothing to commit, working tree clean'],
      [0, '<span class="t-dim">~/docs main $</span> <span class="cursor"></span>'],
    ],
    events: [],
  },
];

function setupPreview(demo) {
  const token = demo.querySelector('.image-token');
  const receipt = demo.querySelector('#receipt');
  let pinned = false;

  function show(visible) {
    receipt.hidden = !visible;
    token.setAttribute('aria-expanded', String(visible));
    if (!visible) pinned = false;
  }

  token.addEventListener('pointerenter', (event) => {
    if (event.pointerType === 'mouse') show(true);
  });
  token.parentElement.addEventListener('pointerleave', () => { if (!pinned) show(false); });
  token.addEventListener('click', () => { pinned = !pinned; show(pinned); });
  token.addEventListener('blur', () => show(false));
  document.addEventListener('click', (event) => {
    if (!receipt.hidden && event.target !== token) show(false);
  });
  document.addEventListener('keydown', (event) => {
    if (event.key === 'Escape' && !receipt.hidden) show(false);
  });
}

function setupDemo() {
  const demo = document.querySelector('[data-demo]');
  if (!demo) return;
  const tabs = [...demo.querySelectorAll('[data-session]')];
  const terminal = demo.querySelector('[data-terminal]');
  const checkout = terminal.querySelector('[data-checkout]');
  const output = terminal.querySelector('[data-output]');
  const prompt = terminal.querySelector('[data-input]');
  setupPreview(demo);
  const instant = reducedMotion.matches;

  const sessions = SESSIONS.map((s) => ({ ...s, shown: [], unread: false }));
  let selected = 0;
  let t0 = null;
  let timer;

  const later = (ms, fn) => setTimeout(fn, instant ? 0 : ms);

  function show(i, html) {
    sessions[i].shown.push(html);
    if (i === selected) renderTerminal();
  }

  function setState(i, state) {
    const s = sessions[i];
    s.state = state;
    s.unread = i !== selected && state === 'done';
    renderTabs();
    if (i === selected) renderTerminal();
    updateTimer();
  }

  function updateTimer() {
    if (instant) return;
    if (!sessions.some(s => s.state === 'working')) {
      clearInterval(timer);
      timer = null;
    } else if (!timer) {
      timer = setInterval(() => {
        renderTabs();
        if (sessions[selected].state === 'working') renderTerminal();
      }, 1000);
    }
  }

  function elapsed(s) {
    const seconds = Math.floor(s.startedAgo + (t0 ? (performance.now() - t0) / 1000 : 0));
    return seconds < 60 ? `${seconds}s` : `${Math.floor(seconds / 60)}m`;
  }

  function renderTabs() {
    terminal.setAttribute('aria-labelledby', tabs[selected].id);
    tabs.forEach((tab, i) => {
      const s = sessions[i];
      tab.setAttribute('aria-selected', String(i === selected));
      tab.tabIndex = i === selected ? 0 : -1;
      tab.classList.toggle('is-selected', i === selected);
      tab.classList.toggle('is-unread', s.unread);
      tab.classList.toggle('is-waiting', s.state === 'waiting');
      tab.querySelector('.tile').classList.toggle('is-working', s.state === 'working');
      tab.querySelector('[data-status]').textContent =
        s.state === 'working' ? elapsed(s) : s.state === 'waiting' ? 'Waiting' : '';
      const label = `${tab.querySelector('.s-title').textContent}: ${
        { working: 'working', waiting: 'needs your answer', done: 'done', idle: 'idle' }[s.state]}`;
      tab.setAttribute('aria-label', label);
    });
  }

  function renderTerminal() {
    const s = sessions[selected];
    checkout.hidden = selected !== 0;
    let html = s.shown.map((l) => `<p class="t-line">${l}</p>`).join('');
    if (s.state === 'waiting') {
      html += `<div class="t-line t-ask">${s.question}
<button type="button" class="answer" data-answer="yes">❯ Yes (y)</button><button type="button" class="answer" data-answer="no">  No (n)</button></div>`;
    } else if (s.state === 'working' && s.agent === 'claude') {
      html += `<p class="t-line t-claude">✻ Working… <span class="t-dim">(${elapsed(s)})</span></p>`;
    } else if (s.state === 'working') {
      html += `<p class="t-line"><span class="t-dim">• Working (${elapsed(s)})</span></p>`;
    }
    let input = '';
    if (s.agent === 'claude') {
      input = `<p class="t-line t-input">❯ ${s.state === 'waiting' ? '' : '<span class="cursor"></span>'}</p><p class="t-line t-hint">? for shortcuts</p>`;
    } else if (s.agent === 'codex') {
      input = '<p class="t-line t-input">› <span class="cursor"></span></p><p class="t-line t-hint">⏎ send   ⌃J newline</p>';
    }
    output.innerHTML = html;
    prompt.innerHTML = input;
    output.scrollTop = output.scrollHeight;
  }

  function select(i) {
    selected = i;
    sessions[i].unread = false;
    renderTabs();
    renderTerminal();
  }

  function answer(yes) {
    const i = selected;
    const s = sessions[i];
    if (s.state !== 'waiting') return;
    if (terminal.contains(document.activeElement)) tabs[i].focus({ preventScroll: true });
    if (!yes) {
      s.shown.push(out('<span class="t-dim">Skipped the migration.</span>'));
      setState(i, 'idle');
      return;
    }
    setState(i, 'working');
    s.afterYes.forEach(([ms, line]) => later(ms, () => show(i, line)));
    later(s.afterYes[s.afterYes.length - 1][0], () => setState(i, 'done'));
  }

  function start() {
    t0 = performance.now();
    sessions.forEach((s, i) => {
      s.lines.forEach(([ms, line]) => (ms === 0 ? s.shown.push(line) : later(ms, () => show(i, line))));
      s.events.forEach(([ms, state]) => later(ms, () => setState(i, state)));
    });
    renderTabs();
    renderTerminal();
    updateTimer();
  }

  tabs.forEach((tab, i) => {
    tab.id = `session-${i}`;
    tab.setAttribute('aria-controls', terminal.id);
    tab.addEventListener('click', () => select(i));
  });
  demo.addEventListener('click', (event) => {
    const button = event.target.closest('[data-answer]');
    if (button) answer(button.dataset.answer === 'yes');
  });
  // Inside the demo only: 1–4 switch sessions, arrows move between them,
  // y/n answer a question. Never hijacks keys elsewhere on the page.
  demo.addEventListener('keydown', (event) => {
    if (event.metaKey || event.ctrlKey || event.altKey) return;
    const n = Number(event.key);
    if (n >= 1 && n <= tabs.length) { select(n - 1); tabs[n - 1].focus(); event.preventDefault(); }
    else if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      const next = (selected + (event.key === 'ArrowDown' ? 1 : tabs.length - 1)) % tabs.length;
      select(next); tabs[next].focus(); event.preventDefault();
    } else if (event.key === 'y' || event.key === 'n') answer(event.key === 'y');
  });

  renderTabs();
  renderTerminal();
  if (instant || !('IntersectionObserver' in window)) { start(); return; }
  new IntersectionObserver(([entry], observer) => {
    if (!entry.isIntersecting) return;
    observer.disconnect();
    start();
  }, { threshold: 0.35 }).observe(demo);
}

/* ---------- Orbit ----------
   Eight boards on a dotted ring around the player, with a light moving
   from board to board. */

function orbitCells(n) {
  const center = (n - 1) / 2;
  const orbit = n * 0.34;
  const boards = Array.from({ length: 8 }, (_, i) => {
    const angle = i * Math.PI / 4 - Math.PI / 2;
    return [center + orbit * Math.cos(angle), center + orbit * Math.sin(angle)];
  });
  const disc = (distance, radius) => Math.min(1, Math.max(0, radius + 0.5 - distance));
  const cells = new Float32Array(n * n);
  for (let row = 0; row < n; row++) {
    for (let col = 0; col < n; col++) {
      const distance = Math.hypot(col - center, row - center);
      let coverage = Math.abs(distance - orbit) < 0.5 && (row + col) % 2 === 0 ? 0.25 : 0;
      for (const [bx, by] of boards) coverage = Math.max(coverage, disc(Math.hypot(col - bx, row - by), n * 0.065));
      cells[row * n + col] = Math.max(coverage, disc(distance, n * 0.12));
    }
  }
  return cells;
}

// Match the dot colors in src/ui/graphics.rs and the app icon.
function hash(row, col) {
  let x = (Math.imul(row, 73856093) ^ Math.imul(col, 19349663)) >>> 0;
  x = (x ^ (x >>> 13)) >>> 0;
  x = Math.imul(x, 0x5bd1e995) >>> 0;
  x = (x ^ (x >>> 15)) >>> 0;
  return (x % 10000) / 10000;
}

function setupOrbit() {
  const canvas = document.querySelector('[data-orbit]');
  if (!canvas) return;
  const n = 36;
  const cells = orbitCells(n);
  const center = (n - 1) / 2;
  const context = canvas.getContext('2d');

  function draw(time) {
    const size = canvas.width;
    const cell = size / n;
    const dot = cell * 0.62;
    context.clearRect(0, 0, size, size);
    for (let row = 0; row < n; row++) {
      for (let col = 0; col < n; col++) {
        const coverage = cells[row * n + col];
        if (coverage <= 0.12) continue;
        const noise = hash(row, col);
        const angle = Math.atan2(row - center, col - center);
        const sweep = Math.pow(Math.max(0, Math.cos(angle - time * 1.6)), 10) * 0.55;
        const brightness = Math.min(1, 0.22 + 0.6 * coverage * (0.55 + 0.45 * noise) + sweep);
        context.fillStyle = noise < 0.07 ? `rgba(115, 189, 219, ${brightness})` : `rgba(255, 255, 255, ${brightness})`;
        context.beginPath();
        context.roundRect(col * cell + (cell - dot) / 2, row * cell + (cell - dot) / 2, dot, dot, dot * 0.2);
        context.fill();
      }
    }
  }

  // The app makes one sweep when the new-session page opens.
  const duration = 2 * Math.PI / 1.6;
  let start;
  let time = 0;
  function frame(now) {
    start ??= now;
    const next = Math.min(duration, (now - start) / 1000);
    if (next - time >= 1 / 24 || next === duration) {
      time = next;
      draw(time);
    }
    if (time < duration && !reducedMotion.matches) requestAnimationFrame(frame);
  }

  function resize() {
    const px = Math.round(canvas.clientWidth * devicePixelRatio);
    if (canvas.width !== px) { canvas.width = canvas.height = px; }
    draw(time);
  }
  new ResizeObserver(resize).observe(canvas);
  if (!reducedMotion.matches) requestAnimationFrame(frame);
}

/* ---------- Tour ----------
   The step in the middle of the screen sets the tour's scene: its parts of
   the app (data-area) stay sharp, the rest blurs, and the terminal shows what
   the step is about. Only beside the app; on narrow screens it sits above. */

function tourSidebar() {
  const sidebar = document.querySelector('[data-demo] .sidebar').cloneNode(true);
  const [checkout, orders, review, shell] = sidebar.querySelectorAll('.session');
  shell.remove();
  sidebar.querySelector('.cards').inert = true;
  sidebar.querySelectorAll('.slot').forEach(slot => { slot.dataset.key = slot.textContent; });
  checkout.classList.remove('is-selected');
  checkout.classList.add('is-unread');
  review.classList.add('is-unread');
  orders.querySelector('.tile').classList.add('is-working');
  orders.querySelector('[data-status]').textContent = '1m';
  return sidebar;
}

function setupTour() {
  const root = document.querySelector('[data-tour-steps]');
  if (!root || !('IntersectionObserver' in window)) return;
  const tour = root.querySelector('[data-tour]');
  tour.querySelector('.mini').prepend(tourSidebar());
  const steps = [...root.querySelectorAll('[data-step]')];
  const areas = [...tour.querySelectorAll('[data-area]')];
  const panes = [...tour.querySelectorAll('[data-tp]')];
  const wide = window.matchMedia('(min-width: 861px)');
  let current = steps[0];

  function show(step) {
    current = step;
    const on = wide.matches;
    root.classList.toggle('is-live', on);
    steps.forEach((s) => s.classList.toggle('is-on', on && s === step));
    const id = step.dataset.step;
    if (on) tour.dataset.scene = id; else delete tour.dataset.scene;
    areas.forEach((a) => a.classList.toggle('lit', on && a.dataset.area.split(' ').includes(id)));
    const pane = on && (id === 'terminals' || id === 'data') ? id : 'resume';
    panes.forEach((p) => p.classList.toggle('is-on', p.dataset.tp === pane));
  }

  const observer = new IntersectionObserver((entries) => entries.forEach((e) => e.isIntersecting && show(e.target)),
    { rootMargin: '-45% 0px -45% 0px' });
  steps.forEach((s) => {
    observer.observe(s);
    s.addEventListener('click', () => {
      if (wide.matches) s.scrollIntoView({ behavior: reducedMotion.matches ? 'auto' : 'smooth', block: 'center' });
    });
  });
  wide.addEventListener('change', () => show(current));
  show(current);
}

function setupCopy() {
  const button = document.querySelector('[data-copy]');
  const code = document.querySelector('.commands code');
  if (!navigator.clipboard) return;
  const label = button.textContent;
  let reset;
  button.hidden = false;
  button.addEventListener('click', async () => {
    clearTimeout(reset);
    try {
      await navigator.clipboard.writeText(code.textContent);
      button.textContent = 'Copied';
    } catch {
      window.getSelection().selectAllChildren(code);
      button.textContent = 'Selected';
    }
    reset = setTimeout(() => { button.textContent = label; }, 2500);
  });
}

setupTour();
setupDemo();
setupOrbit();
setupCopy();
