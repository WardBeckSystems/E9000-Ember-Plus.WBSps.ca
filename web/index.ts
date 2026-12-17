/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of EMBER+: a tab of the Discovery bay.
 *
 * Why: the user asked for it (user, 2026-12-12: "an ember+ viewer and tester … transmit an ember tree that is
 * all the NMOS-IS12 and connections as well"; "just call it WBS Ember tree"). The TAP does the work (GET / POST
 * /api/ember, this repo's rust/). This file draws the modules and sends the clicks. Each module has the model number
 * E9000 (the port of the tree); the text at its foot tells them apart.
 *
 *   NODE       the WBS Ember tree that this TAP serves: CONTROL (consumers can set, connect and invoke; off: read
 *              only), ADVERTISE (on Bonjour as _ember._tcp), its address and its consumers. A form adds a provider.
 *   PROVIDERS  this TAP's tree, the providers heard, the providers added. Click one to open it in the viewer. It is
 *              lit while open.
 *   VIEWER     the tree of the open provider. Click a node to open it (its directory is walked). Click an element to
 *              see its fields. Set a parameter, invoke a function, or click the crosspoints of a matrix.
 *   TEST       the open provider, walked whole on a connection of its own and checked: one lamp for each check.
 */

import { ShownTimer } from '../../src/modules/visible-loop';
import { registerApiHover, type ApiTarget } from '../../src/app/api-hover';
import { tapBase } from '../../src/core/tap-base';

/** The address of the Tap. Why: the Tap runs Ember+ and its API. */
const DAEMON = tapBase();
/** The poll period, in ms. Why: the viewer shows changes in approx. 1 s, and the poll keeps the provider open. */
const POLL_MS = 1000;
/** The names of the Glow parameter types, by number. Why: the fields show the type by name. */
const TYPES = ['null', 'integer', 'real', 'string', 'boolean', 'trigger', 'enum', 'octets'];
/** The names of the Glow access values, by number. Why: the fields show the access by name. */
const ACCESS = ['none', 'read', 'write', 'read/write'];

/** Escapes text for HTML. Why: names and values come from the network and go into innerHTML. */
const esc = (v: unknown) =>
  String(v ?? '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]!));
/** Gives a path as "1.2.3". Why: the API and the data attributes use paths so. */
const dot = (p: number[]) => p.join('.');
/** Gives a value as short text (JSON text in one line, — for none). Why: API blocks hold JSON text. */
const show = (v: unknown): string => {
  if (v === null || v === undefined) return '—';
  if (typeof v === 'string') {
    const t = v.trim();
    if ((t.startsWith('{') || t.startsWith('[')) && t.length > 2) { try { return JSON.stringify(JSON.parse(t)); } catch { /* text */ } }
    return v;
  }
  return JSON.stringify(v);
};

/** The view of the EMBER+ tab. Why: src/views/discovery-view.ts mounts it (rack page "EMBER+"). */
export class EmberView {
  private d: any = null;
  private online: boolean | null = null;
  private addr = '';
  private expand = new Set<string>();
  private pick = '';
  private editing = false;
  private key = '';

  constructor(private el: HTMLElement) {}

  /** Draws the NODE, VIEWER and TEST modules, connects the events and the API hover, and starts the poll. */
  build(): this {
    this.el.innerHTML = `
      <section class="dv-m498 em-node" data-rack-break="page" data-rack-group="EMBER+" aria-label="WBS Ember tree">
        <div class="dv-m498-top"><span>WBS</span><i class="dv-screw"></i><span>E9000</span></div><div class="wbs-mod-does">EMBER+ NODE</div>
        <div class="em-keys">
          <button type="button" class="dv-key" data-em="control" title="Consumers may set, connect and invoke (off: read only)">CONTROL</button>
          <button type="button" class="dv-key" data-em="advertise" title="The WBS Ember tree on Bonjour (_ember._tcp)">ADVERTISE</button>
          <button type="button" class="dv-key" data-em-act="test" title="Walk the open provider whole and check it">TEST</button>
        </div>
        <div class="em-mode" data-em-mode></div>
        <div class="dv-add">
          <textarea rows="2" spellcheck="false" data-em-addr placeholder="host:port" aria-label="Ember+ provider to add"></textarea>
          <div class="dv-add-row"><button type="button" class="dv-btn" data-em-act="add">Add</button></div>
        </div>
        <i class="dv-screw dv-screw-bottom"></i>
      </section>
      <div class="dv-rack em-rack" data-em-list></div>
      <section class="dv-m498 em-viewer" data-rack-units="2" style="--rack-units:2" aria-label="The open Ember+ provider">
        <div class="dv-m498-top"><span>WBS</span><i class="dv-screw"></i><span>E9000</span></div><div class="wbs-mod-does" data-em-title>EMBER+ VIEWER</div>
        <div class="em-tree" data-em-tree></div>
        <div class="em-props" data-em-props></div>
        <i class="dv-screw dv-screw-bottom"></i>
      </section>
      <section class="dv-m498 em-test" aria-label="Ember+ test">
        <div class="dv-m498-top"><span>WBS</span><i class="dv-screw"></i><span>E9000</span></div><div class="wbs-mod-does" data-em-verdict>EMBER+ TEST</div>
        <div class="em-checks" data-em-checks></div>
        <i class="dv-screw dv-screw-bottom"></i>
      </section>`;
    this.el.addEventListener('click', (e) => this.click(e));
    this.el.addEventListener('keydown', (e) => this.keydown(e as KeyboardEvent));
    this.el.addEventListener('change', (e) => { const s = e.target as HTMLSelectElement; if (s.tagName === 'SELECT' && s.classList.contains('em-edit')) this.commit(s.value); });
    registerApiHover((el) => this.apiOf(el));
    const timer = new ShownTimer(POLL_MS, () => this.poll());
    this.el.querySelectorAll('.em-node, .em-viewer, .em-test').forEach((m) => timer.watch(m));
    return this;
  }

  /** Reads GET /api/ember (with the open provider and its expanded paths). With no reply, it shows NO TAP. */
  private poll(): void {
    const q = this.addr ? `?open=${encodeURIComponent(this.addr)}&expand=${encodeURIComponent([...this.expand].join(','))}` : '';
    fetch(`${DAEMON}/api/ember${q}`, { cache: 'no-store' })
      .then((r) => (r.ok ? r.json() : Promise.reject(r.status)))
      .then((d) => { this.online = true; this.d = d; this.render(); })
      .catch(() => { this.online = false; this.d = null; this.render(); });
  }

  /** Sends a POST /api/ember, shows an error, or draws the reply. Why: each key and form changes the Tap's state. */
  private post(body: unknown): Promise<any> {
    return fetch(`${DAEMON}/api/ember`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
      .then((r) => r.json())
      .then((d) => {
        if (d?.error) this.say(d.error, true);
        else if (d?.transmit) { this.d = d; this.key = ''; this.render(); }
        return d;
      });
  }

  /** Shows a short message under the fields (red when `bad`). Why: the result of a set or an invoke. */
  private say(msg: string, bad = false): void {
    const s = this.el.querySelector<HTMLElement>('[data-em-msg]');
    if (s) { s.textContent = msg; s.classList.toggle('dv-bad', bad); }
  }

  /** Gives the elements of the open provider. */
  private els(): any[] { return this.d?.receive?.open?.elements ?? []; }
  /** Gives the element at path `p`. */
  private at(p: string): any { return this.els().find((e) => dot(e.path) === p); }

  /** Does a click: CONTROL, ADVERTISE, add, test, remove, open, an element, a set, a crosspoint, connect or invoke. */
  private click(e: Event): void {
    const t = e.target as HTMLElement;
    const k = t.closest<HTMLElement>('[data-em]')?.dataset.em;
    if (k && this.d) { this.post({ [k]: !this.d.transmit?.[k] }); return; }
    const act = t.closest<HTMLElement>('[data-em-act]')?.dataset.emAct;
    if (act === 'add') {
      const box = this.el.querySelector<HTMLTextAreaElement>('[data-em-addr]')!;
      const v = box.value.trim();
      if (!v) return;
      this.post({ add: v }).then((d) => { if (!d?.error) this.open(v.includes(':') ? v : `${v}:9000`); });
      box.value = '';
      return;
    }
    if (act === 'test') {
      const a = this.addr || this.d?.receive?.providers?.find((p: any) => p.mine)?.addr;
      if (a) this.post({ test: a });
      return;
    }
    const rm = t.closest<HTMLElement>('[data-em-rm]')?.dataset.emRm;
    if (rm) { e.stopPropagation(); this.post({ remove: rm }); if (this.addr === rm) this.open(''); return; }
    const row = t.closest<HTMLElement>('[data-em-open]')?.dataset.emOpen;
    if (row !== undefined) { this.open(this.addr === row ? '' : row); return; }
    const el = t.closest<HTMLElement>('[data-em-path]')?.dataset.emPath;
    if (el !== undefined) {
      const x = this.at(el);
      if (x?.kind === 'node') { if (this.expand.has(el) && this.pick === el) this.collapse(el); else this.expand.add(el); }
      if (x?.kind === 'matrix') this.labelsOf(x).forEach((b) => { this.expand.add(b); this.expand.add(`${b}.1`); this.expand.add(`${b}.2`); });
      this.pick = el; this.editing = false; this.key = ''; this.poll();
      return;
    }
    if (t.closest('[data-em-set]') && !this.editing) {
      this.editing = true; this.key = ''; this.render();
      this.el.querySelector<HTMLInputElement | HTMLSelectElement>('.em-edit')?.focus();
      return;
    }
    const xp = t.closest<HTMLElement>('[data-em-xp]')?.dataset.emXp;
    if (xp) {
      const [tg, src] = xp.split(':').map(Number);
      const m = this.at(this.pick);
      const on = (m?.connections ?? []).some((c: any) => c.target === tg && (c.sources ?? []).includes(src));
      const one = m?.matrixType !== 2; // oneToN / oneToOne: a target takes one source.
      this.post({ connect: { addr: this.addr, path: this.pick, target: tg, sources: [src], operation: on ? 'disconnect' : one ? 'absolute' : 'connect' } });
      return;
    }
    if (act === 'xconnect') {
      const tg = Number(this.el.querySelector<HTMLSelectElement>('[data-em-xt]')?.value), src = Number(this.el.querySelector<HTMLSelectElement>('[data-em-xs]')?.value);
      const one = this.at(this.pick)?.matrixType !== 2;
      this.post({ connect: { addr: this.addr, path: this.pick, target: tg, sources: [src], operation: one ? 'absolute' : 'connect' } });
      return;
    }
    if (act === 'invoke') {
      const x = this.at(this.pick);
      const args = [...this.el.querySelectorAll<HTMLInputElement>('[data-em-arg]')].map((i) => i.value);
      if (x) this.post({ invoke: { addr: this.addr, path: this.pick, arguments: args } }).then((d) => { if (!d?.error) this.say('invoked'); });
    }
  }

  /** Closes node `p` and each node below it. Why: a second click on an open node closes it. */
  private collapse(p: string): void {
    [...this.expand].forEach((x) => { if (x === p || x.startsWith(`${p}.`)) this.expand.delete(x); });
  }

  /** Gives the base paths of a matrix's labels. Why: the grid shows the names of the targets and sources. */
  private labelsOf(m: any): string[] {
    return (m?.labels ?? []).map((l: any) => dot(l.basePath));
  }

  /** Enter sends the typed value, Escape stops the edit. Why: a parameter is set by typing. */
  private keydown(e: KeyboardEvent): void {
    const inp = e.target as HTMLInputElement;
    if (!inp.classList?.contains('em-edit')) return;
    if (e.key === 'Escape') { this.editing = false; this.key = ''; this.render(); return; }
    if (e.key !== 'Enter') return;
    this.commit(inp.value);
  }

  /** Sends a typed value in the parameter's type (boolean, number, or text). Why: the API sets the parameter. */
  private commit(raw: string): void {
    const x = this.at(this.pick);
    if (!x) return;
    let value: unknown = raw;
    if (x.type === 4) value = /^(1|true|on|yes)$/i.test(raw.trim());
    else if (x.type === 1 || x.type === 2 || x.type === 6) value = raw.trim() === '' ? null : Number(raw);
    this.post({ set: { addr: this.addr, path: this.pick, value } }).then((d) => { if (!d?.error) this.say('sent'); });
    this.editing = false;
  }

  /** Opens the provider `addr` in the viewer (empty: closes it). Why: a click on a provider. */
  private open(addr: string): void {
    this.addr = addr;
    this.expand.clear();
    this.pick = '';
    this.editing = false;
    this.key = '';
    this.poll();
  }

  /** Gives modules of rows, 8 rows in each module (the rack lays them out). Why: the providers list can be long. */
  private m498(label: string, rows: string[], empty: string): string {
    const chunks: string[][] = [];
    for (let i = 0; i < Math.max(1, rows.length); i += 8) chunks.push(rows.slice(i, i + 8));
    return chunks.map((c, i) => `<div class="dv-m498">
      <div class="dv-m498-top"><span>WBS</span><i class="dv-screw"></i><span>E9000</span></div><div class="wbs-mod-does">${label}${chunks.length > 1 ? ` ${i + 1}` : ''}</div>
      <div class="dv-m498-body">${c.length ? c.join('') : `<div class="dv-empty">${empty}</div>`}</div>
      <i class="dv-screw dv-screw-bottom"></i>
    </div>`).join('');
  }

  /** Draws the state, the providers, the test and the viewer, only when they changed. Why: a redraw resets the input. */
  private render(): void {
    const mode = this.el.querySelector<HTMLElement>('[data-em-mode]')!;
    if (this.online === false) {
      mode.textContent = 'NO TAP';
      this.el.querySelector<HTMLElement>('[data-em-list]')!.innerHTML = '';
      return;
    }
    const d = this.d;
    if (!d) return;
    // Do not redraw while the user picks or types.
    const f = document.activeElement;
    if (f && this.el.contains(f) && /^(SELECT|INPUT|TEXTAREA)$/.test(f.tagName)) return;
    const tx = d.transmit ?? {}, rx = d.receive ?? {}, open = rx.open, test = d.test;
    const key = JSON.stringify([tx, rx.providers, this.addr, [...this.expand], this.pick, this.editing, open?.state, open?.error, open?.elements, open?.results?.length, test]);
    if (key === this.key) return;
    this.key = key;

    this.el.querySelectorAll<HTMLElement>('[data-em]').forEach((b) => {
      const on = !!tx[b.dataset.em!];
      b.classList.toggle('dv-on', on);
      b.classList.toggle('em-warn', on && b.dataset.em === 'control');
      b.setAttribute('aria-pressed', String(on));
    });
    const n = tx.consumers?.length ?? 0;
    mode.textContent = !tx.port ? 'PORT TAKEN' : `${tx.local_only ? 'LOCAL' : tx.announced ? 'ON BONJOUR' : 'SERVED'} · :${tx.port}${n ? ` · ${n} CONSUMER${n > 1 ? 'S' : ''}` : ''}`;
    mode.title = (tx.consumers ?? []).map((c: any) => `${c.peer} · ${c.watched} watched`).join('\n');
    const testKey = this.el.querySelector<HTMLElement>('[data-em-act="test"]')!;
    testKey.classList.toggle('dv-on', !!test?.running);

    const KEY = '<span class="dv-sq" aria-hidden="true"></span>';
    const rows = (rx.providers ?? []).map((p: any) => {
      const sel = this.addr === p.addr;
      const live = sel && open?.state === 'live';
      const rm = p.manual ? `<button type="button" class="dv-x" data-em-rm="${esc(p.addr)}" aria-label="Forget ${esc(p.addr)}">×</button>` : '';
      return `<div class="dv-row${sel ? ' dv-open' : ''}${live ? ' dv-live' : ''}" data-em-open="${esc(p.addr)}" title="${esc(p.addr)}"><span class="dv-strip">
        <span class="dv-name">${esc(p.name)}</span>${rm}<span class="dv-sub">${esc(p.addr)}</span></span>${KEY}</div>`;
    });
    this.el.querySelector('[data-em-list]')!.innerHTML = this.m498('EMBER+ PROVIDERS', rows, 'Listening…');

    this.renderTest(test);

    const title = this.el.querySelector<HTMLElement>('[data-em-title]')!;
    const tree = this.el.querySelector<HTMLElement>('[data-em-tree]')!, props = this.el.querySelector<HTMLElement>('[data-em-props]')!;
    if (!this.addr) {
      this.foot(title, 'EMBER+ VIEWER');
      tree.innerHTML = '<div class="em-hint">Click a provider: its tree, live</div>';
      props.innerHTML = '';
      return;
    }
    const name = (rx.providers ?? []).find((p: any) => p.addr === this.addr)?.name ?? this.addr;
    const st = open?.state ?? 'connecting';
    this.foot(title, st === 'live' ? String(name).split(' · ')[0] : `${name} · ${String(st).toUpperCase()}`);
    if (open?.error) { tree.innerHTML = `<div class="dv-err">${esc(open.error)}</div>`; props.innerHTML = ''; return; }
    // The tree in order: each element after its parent.
    const all: any[] = (open?.elements ?? []).slice().sort((a: any, b: any) => {
      for (let i = 0; i < Math.min(a.path.length, b.path.length); i++) if (a.path[i] !== b.path[i]) return a.path[i] - b.path[i];
      return a.path.length - b.path.length;
    });
    const mark: Record<string, string> = { node: '', parameter: '=', matrix: '#', function: 'ƒ' };
    tree.innerHTML = all.map((x) => {
      const p = dot(x.path), isNode = x.kind === 'node';
      const caret = isNode ? (this.expand.has(p) ? '▾' : '▸') : mark[x.kind] ?? '';
      const val = x.kind === 'parameter' ? `<span class="em-val">${esc(this.valueText(x))}</span>` : '';
      return `<div class="em-el em-k-${x.kind}${p === this.pick ? ' em-on' : ''}" data-em-path="${p}" style="--em-depth:${x.path.length - 1}" title="${esc(`${p} · ${x.kind}${x.description ? ` · ${x.description}` : ''}`)}">
        <span class="em-caret">${caret}</span><span class="em-id">${esc(x.identifier ?? `#${x.path.at(-1)}`)}</span>${val}</div>`;
    }).join('') || '<div class="em-hint">Walking…</div>';
    props.innerHTML = this.renderProps(this.at(this.pick), open);
  }

  /** Gives a parameter's value as text: an enum by name, a real with 2 decimals. Why: the tree and the fields show it. */
  private valueText(x: any): string {
    if (x.enum && typeof x.value === 'number') return x.enum.find((e: any) => e[1] === x.value)?.[0] ?? String(x.value);
    if (typeof x.value === 'number' && x.type === 2) return String(Math.round(x.value * 100) / 100);
    return show(x.value);
  }

  /** Writes the text at the foot of a module. Why: a title in two halves (foot-title.ts) keeps its whole text in `data-does`. */
  private foot(el: HTMLElement, s: string): void {
    if ((el.dataset.does ?? el.textContent) === s) return;
    el.classList.remove('does-split');
    el.dataset.does = s;
    el.textContent = s;
  }

  /** Draws the TEST module: the verdict and one lamp for each check. Why: the user asked for an Ember+ tester. */
  private renderTest(test: any): void {
    const v = this.el.querySelector<HTMLElement>('[data-em-verdict]')!;
    const box = this.el.querySelector<HTMLElement>('[data-em-checks]')!;
    if (!test) { this.foot(v, 'EMBER+ TEST'); box.innerHTML = '<div class="em-hint">TEST walks the open provider (or this TAP\'s tree) whole and checks it</div>'; return; }
    this.foot(v, test.running ? 'EMBER+ TESTING…' : `EMBER+ TEST · ${String(test.verdict).toUpperCase()}`);
    v.title = test.addr;
    box.innerHTML = `<div class="em-head">${esc(test.addr)}${test.running ? '' : ` · ${test.elements} elements · ${test.took_ms} ms`}</div>` + (test.checks ?? []).map((c: any) =>
      `<div class="em-check em-g-${c.grade}" title="${esc(c.detail)}"><span class="em-lamp" aria-label="${c.grade}"></span><span class="em-cname">${esc(c.name)}</span><span class="em-detail">${esc(c.detail)}</span></div>`).join('');
  }

  /** Gives the fields of the picked element, with the tools to set, invoke or connect it. Why: the viewer's right side. */
  private renderProps(x: any, open: any): string {
    if (!x) return `<div class="em-hint">${open?.known ?? 0} elements known</div><div class="em-msg" data-em-msg></div>`;
    const rows: [string, string][] = [['path', dot(x.path)], ['kind', x.kind]];
    if (x.description) rows.push(['description', x.description]);
    let tools = '';
    if (x.kind === 'parameter') {
      const rw = x.access === 2 || x.access === 3;
      const val = this.editing && rw
        ? (x.enum ? `<select class="em-edit" aria-label="${esc(x.identifier)}">${x.enum.map((e: any) => `<option value="${e[1]}"${e[1] === x.value ? ' selected' : ''}>${esc(e[0])}</option>`).join('')}</select>`
          : `<input class="em-edit" value="${esc(typeof x.value === 'string' ? x.value : x.value ?? '')}" aria-label="${esc(x.identifier)}">`)
        : `<span class="em-v">${esc(this.valueText(x))}</span>`;
      tools = `<div class="em-prop${rw ? ' em-rw' : ''}"${rw ? ' data-em-set' : ''} title="${rw ? 'click to set' : 'read only'}"><span class="em-pname">value</span>${val}</div>`;
      rows.push(['type', TYPES[x.type] ?? String(x.type ?? '—')], ['access', ACCESS[x.access] ?? '—']);
      if (x.minimum !== undefined || x.maximum !== undefined) rows.push(['range', `${show(x.minimum)} … ${show(x.maximum)}${x.step ? ` · step ${x.step}` : ''}`]);
      if (x.format) rows.push(['format', x.format]);
    } else if (x.kind === 'function') {
      const args = (x.arguments ?? []).map((a: any) => `<input data-em-arg placeholder="${esc(a.name)} (${TYPES[a.type] ?? a.type})" aria-label="${esc(a.name)}">`).join('');
      tools = `<div class="dv-add">${args}<div class="dv-add-row"><button type="button" class="dv-btn" data-em-act="invoke">INVOKE</button></div></div>`;
      const res = (this.d?.receive?.open?.results ?? []).filter((r: any) => r.path === dot(x.path)).at(-1);
      if (res) rows.push(['result', `${res.success ? 'OK' : 'FAILED'} · ${res.result.map(show).join(', ')}`]);
    } else if (x.kind === 'matrix') {
      rows.push(['type', ['oneToN', 'oneToOne', 'nToN'][x.matrixType] ?? '—'], ['size', `${x.targetCount ?? x.targets?.length ?? '?'} × ${x.sourceCount ?? x.sources?.length ?? '?'}`]);
      tools = this.grid(x);
    }
    return `${tools}${rows.map(([k, v]) => `<div class="em-prop"><span class="em-pname">${esc(k)}</span><span class="em-v">${esc(v)}</span></div>`).join('')}<div class="em-msg" data-em-msg></div>`;
  }

  /**
   * Gives a matrix: one lamp for each crosspoint, lit where connected; click to connect or disconnect. A matrix that is
   * too big for that (the router's hundreds of flows) shows each target with its sources (× removes one) and a bar to
   * connect one more. Why: the user changes the router's connections from the viewer.
   */
  private grid(m: any): string {
    const ts: number[] = m.targets ?? Array.from({ length: m.targetCount ?? 0 }, (_, i) => i);
    const ss: number[] = m.sources ?? Array.from({ length: m.sourceCount ?? 0 }, (_, i) => i);
    if (!ts.length || !ss.length) return '';
    const base = this.labelsOf(m)[0];
    const name = (side: 1 | 2, n: number) => (base ? this.at(`${base}.${side}.${n}`)?.value : '') || `${side === 1 ? 'T' : 'S'}${n}`;
    const on = new Set<string>();
    (m.connections ?? []).forEach((c: any) => (c.sources ?? []).forEach((s: number) => on.add(`${c.target}:${s}`)));
    if (ts.length * ss.length <= 2500) {
      const head = ss.map((s) => `<th title="${esc(name(2, s))}"><span>${esc(name(2, s))}</span></th>`).join('');
      const body = ts.map((t) => `<tr><th title="${esc(name(1, t))}">${esc(name(1, t))}</th>${ss.map((s) => {
        const k = `${t}:${s}`;
        return `<td class="${on.has(k) ? 'em-xp-on' : ''}" data-em-xp="${k}" title="${esc(`${name(1, t)} ← ${name(2, s)}`)}"></td>`;
      }).join('')}</tr>`).join('');
      return `<div class="em-grid"><table><thead><tr><th></th>${head}</tr></thead><tbody>${body}</tbody></table></div>`;
    }
    const opt = (side: 1 | 2, list: number[]) => list.map((n) => `<option value="${n}">${esc(name(side, n))}</option>`).join('');
    const bar = `<div class="em-xbar"><select data-em-xt aria-label="Target">${opt(1, ts)}</select><select data-em-xs aria-label="Source">${opt(2, ss)}</select>
      <button type="button" class="dv-btn" data-em-act="xconnect">CONNECT</button></div>`;
    const rows = ts.map((t) => {
      const got = (m.connections ?? []).find((c: any) => c.target === t)?.sources ?? [];
      return `<div class="em-xrow${got.length ? ' em-xrow-on' : ''}"><span class="em-xt">${esc(name(1, t))}</span><span class="em-xs">${got.length
        ? got.map((s: number) => `<span class="em-xchip">${esc(name(2, s))}<button type="button" class="dv-x" data-em-xp="${t}:${s}" aria-label="Disconnect ${esc(name(2, s))}">×</button></span>`).join('')
        : '—'}</span></div>`;
    }).join('');
    return `${bar}<div class="em-xlist">${rows}</div>`;
  }

  /** Gives the API of a control, for the card that a resting pointer opens. Why: the API hover shows the call of each key. */
  private apiOf(el: Element): ApiTarget | null {
    if (!this.el.contains(el)) return null;
    const h = el as HTMLElement, d = h.dataset, D = this.d ?? {};
    const module = 'EMBER+';
    const does = 'The WBS Ember tree (every module\'s NMOS IS-12 device and the connections), an Ember+ viewer and tester';
    if (d.em) {
      const on = !!D.transmit?.[d.em];
      return { module, does, control: d.em.toUpperCase(), value: on ? 'on' : 'off', range: 'true | false', method: 'POST', path: '/api/ember', body: { [d.em]: !on }, read: `/api/ember → transmit.${d.em}` };
    }
    if (d.emOpen !== undefined) {
      return { module, does, control: h.querySelector('.dv-name')?.textContent ?? '', value: d.emOpen, method: 'GET', path: `/api/ember?open=${d.emOpen}`, read: '/api/ember → receive.open' };
    }
    if (d.emAct === 'test') {
      return { module, does, control: 'TEST', value: D.test?.verdict ?? '—', method: 'POST', path: '/api/ember', body: { test: this.addr || '127.0.0.1:9000' }, read: '/api/ember → test' };
    }
    if (d.emXp) {
      const [target, src] = d.emXp.split(':').map(Number);
      return { module, does, control: `crosspoint ${d.emXp}`, value: h.classList.contains('em-xp-on') ? 'connected' : 'open', method: 'POST', path: '/api/ember',
        body: { connect: { addr: this.addr, path: this.pick, target, sources: [src], operation: 'connect' } }, read: '/api/ember → receive.open.elements[].connections' };
    }
    return null;
  }
}
