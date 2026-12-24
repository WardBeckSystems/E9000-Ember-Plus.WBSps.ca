/*! Copyright (c) 2016 Tony Kuzub, contributor and maintainer (i@like.audio). Licensed under the Apache License, Version 2.0 (http://www.apache.org/licenses/LICENSE-2.0). Ward-Beck Systems is a trademark (Ward-Beck.com - Ward-Beck.ca). */
/**
 * The face of EMBER+: a tab of the Discovery bay.
 *
 * Why: the user asked for it (user, 2026-12-12: "an ember+ viewer and tester … transmit an ember tree that is
 * all the NMOS-IS12 and connections as well"; "just call it WBS Ember tree"; WBS (Ward-Beck Systems)). The TAP does
 * the work (GET / POST /api/ember, this repository's rust/). This file draws the modules and sends the clicks. Each
 * module has the model number E9000 (the port of the tree); the text at its foot tells them apart.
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

/** The address of the Tap. Why: the Tap runs Ember+ and its API (Application Programming Interface). */
const DAEMON = tapBase();
/** The poll period, in milliseconds. Why: the viewer shows changes in about 1 second, and the poll keeps the provider open. */
const POLL_MILLISECONDS = 1000;
/** The names of the Glow parameter types, by number. Why: the fields show the type by name. */
const TYPES = ['null', 'integer', 'real', 'string', 'boolean', 'trigger', 'enum', 'octets'];
/** The names of the Glow access values, by number. Why: the fields show the access by name. */
const ACCESS = ['none', 'read', 'write', 'read/write'];

/** Escapes text for HTML (HyperText Markup Language). Why: names and values come from the network and go into innerHTML. */
const escapeHtml = (value: unknown) =>
  String(value ?? '').replace(/[&<>"]/g, (character) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[character]!));
/** Gives a path as "1.2.3". Why: the API and the data attributes use paths so. */
const dot = (path: number[]) => path.join('.');
/** Gives a value as short text (JSON (JavaScript Object Notation) text in one line, — for none). Why: API blocks hold JSON text. */
const show = (value: unknown): string => {
  if (value === null || value === undefined) return '—';
  if (typeof value === 'string') {
    const trimmed = value.trim();
    if ((trimmed.startsWith('{') || trimmed.startsWith('[')) && trimmed.length > 2) { try { return JSON.stringify(JSON.parse(trimmed)); } catch { /* text */ } }
    return value;
  }
  return JSON.stringify(value);
};

/** The view of the EMBER+ tab. Why: src/views/discovery-view.ts mounts it (rack page "EMBER+"). */
export class EmberView {
  private reply: any = null;
  private online: boolean | null = null;
  private address = '';
  private expand = new Set<string>();
  private pick = '';
  private editing = false;
  private key = '';

  constructor(private host: HTMLElement) {}

  /** Draws the NODE, VIEWER and TEST modules, connects the events and the API hover, and starts the poll. */
  build(): this {
    this.host.innerHTML = `
      <section class="dv-m498 em-node" data-rack-break="page" data-rack-group="EMBER+" aria-label="WBS Ember tree">
        <div class="dv-m498-top"><span>WBS</span><i class="dv-screw"></i><span>E9000</span></div><div class="wbs-mod-does">EMBER+ NODE</div>
        <div class="em-keys">
          <button type="button" class="wbs-key dv-key" data-em="control" title="Consumers may set, connect and invoke (off: read only)">CONTROL</button>
          <button type="button" class="wbs-key dv-key" data-em="advertise" title="The WBS Ember tree on Bonjour (_ember._tcp)">ADVERTISE</button>
          <button type="button" class="wbs-key dv-key" data-em-act="test" title="Walk the open provider whole and check it">TEST</button>
        </div>
        <div class="em-mode" data-em-mode></div>
        <div class="dv-add">
          <textarea rows="2" spellcheck="false" data-em-addr placeholder="host:port" aria-label="Ember+ provider to add"></textarea>
          <div class="dv-add-row"><button type="button" class="wbs-key dv-btn" data-em-act="add">Add</button></div>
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
    this.host.addEventListener('click', (clickEvent) => this.click(clickEvent));
    this.host.addEventListener('keydown', (keyEvent) => this.keydown(keyEvent as KeyboardEvent));
    this.host.addEventListener('change', (changeEvent) => { const select = changeEvent.target as HTMLSelectElement; if (select.tagName === 'SELECT' && select.classList.contains('em-edit')) this.commit(select.value); });
    registerApiHover((target) => this.apiOf(target));
    const timer = new ShownTimer(POLL_MILLISECONDS, () => this.poll());
    this.host.querySelectorAll('.em-node, .em-viewer, .em-test').forEach((section) => timer.watch(section));
    return this;
  }

  /** Reads GET /api/ember (with the open provider and its expanded paths). With no reply, it shows NO TAP. */
  private poll(): void {
    const query = this.address ? `?open=${encodeURIComponent(this.address)}&expand=${encodeURIComponent([...this.expand].join(','))}` : '';
    fetch(`${DAEMON}/api/ember${query}`, { cache: 'no-store' })
      .then((response) => (response.ok ? response.json() : Promise.reject(response.status)))
      .then((reply) => { this.online = true; this.reply = reply; this.render(); })
      .catch(() => { this.online = false; this.reply = null; this.render(); });
  }

  /** Sends a POST /api/ember, shows an error, or draws the reply. Why: each key and form changes the Tap's state. */
  private post(body: unknown): Promise<any> {
    return fetch(`${DAEMON}/api/ember`, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) })
      .then((response) => response.json())
      .then((reply) => {
        if (reply?.error) this.say(reply.error, true);
        else if (reply?.transmit) { this.reply = reply; this.key = ''; this.render(); }
        return reply;
      });
  }

  /** Shows a short message under the fields (red when `bad`). Why: the result of a set or an invoke. */
  private say(message: string, bad = false): void {
    const line = this.host.querySelector<HTMLElement>('[data-em-msg]');
    if (line) { line.textContent = message; line.classList.toggle('dv-bad', bad); }
  }

  /** Gives the elements of the open provider. */
  private elements(): any[] { return this.reply?.receive?.open?.elements ?? []; }
  /** Gives the element at path `p`. */
  private at(path: string): any { return this.elements().find((element) => dot(element.path) === path); }

  /** Does a click: CONTROL, ADVERTISE, add, test, remove, open, an element, a set, a crosspoint, connect or invoke. */
  private click(clickEvent: Event): void {
    const target = clickEvent.target as HTMLElement;
    const settingKey = target.closest<HTMLElement>('[data-em]')?.dataset.em;
    if (settingKey && this.reply) { this.post({ [settingKey]: !this.reply.transmit?.[settingKey] }); return; }
    const act = target.closest<HTMLElement>('[data-em-act]')?.dataset.emAct;
    if (act === 'add') {
      const box = this.host.querySelector<HTMLTextAreaElement>('[data-em-addr]')!;
      const typed = box.value.trim();
      if (!typed) return;
      this.post({ add: typed }).then((reply) => { if (!reply?.error) this.open(typed.includes(':') ? typed : `${typed}:9000`); });
      box.value = '';
      return;
    }
    if (act === 'test') {
      const address = this.address || this.reply?.receive?.providers?.find((provider: any) => provider.mine)?.addr;
      if (address) this.post({ test: address });
      return;
    }
    const removed = target.closest<HTMLElement>('[data-em-rm]')?.dataset.emRm;
    if (removed) { clickEvent.stopPropagation(); this.post({ remove: removed }); if (this.address === removed) this.open(''); return; }
    const row = target.closest<HTMLElement>('[data-em-open]')?.dataset.emOpen;
    if (row !== undefined) { this.open(this.address === row ? '' : row); return; }
    const clickedPath = target.closest<HTMLElement>('[data-em-path]')?.dataset.emPath;
    if (clickedPath !== undefined) {
      const element = this.at(clickedPath);
      if (element?.kind === 'node') { if (this.expand.has(clickedPath) && this.pick === clickedPath) this.collapse(clickedPath); else this.expand.add(clickedPath); }
      if (element?.kind === 'matrix') this.labelsOf(element).forEach((base) => { this.expand.add(base); this.expand.add(`${base}.1`); this.expand.add(`${base}.2`); });
      this.pick = clickedPath; this.editing = false; this.key = ''; this.poll();
      return;
    }
    if (target.closest('[data-em-set]') && !this.editing) {
      this.editing = true; this.key = ''; this.render();
      this.host.querySelector<HTMLInputElement | HTMLSelectElement>('.em-edit')?.focus();
      return;
    }
    const crosspoint = target.closest<HTMLElement>('[data-em-xp]')?.dataset.emXp;
    if (crosspoint) {
      const [target, source] = crosspoint.split(':').map(Number);
      const matrix = this.at(this.pick);
      const on = (matrix?.connections ?? []).some((connection: any) => connection.target === target && (connection.sources ?? []).includes(source));
      const one = matrix?.matrixType !== 2; // oneToN / oneToOne: a target takes one source.
      this.post({ connect: { addr: this.address, path: this.pick, target: target, sources: [source], operation: on ? 'disconnect' : one ? 'absolute' : 'connect' } });
      return;
    }
    if (act === 'xconnect') {
      const target = Number(this.host.querySelector<HTMLSelectElement>('[data-em-xt]')?.value), source = Number(this.host.querySelector<HTMLSelectElement>('[data-em-xs]')?.value);
      const one = this.at(this.pick)?.matrixType !== 2;
      this.post({ connect: { addr: this.address, path: this.pick, target: target, sources: [source], operation: one ? 'absolute' : 'connect' } });
      return;
    }
    if (act === 'invoke') {
      const element = this.at(this.pick);
      const argumentValues = [...this.host.querySelectorAll<HTMLInputElement>('[data-em-arg]')].map((input) => input.value);
      if (element) this.post({ invoke: { addr: this.address, path: this.pick, arguments: argumentValues } }).then((reply) => { if (!reply?.error) this.say('invoked'); });
    }
  }

  /** Closes node `p` and each node below it. Why: a second click on an open node closes it. */
  private collapse(path: string): void {
    [...this.expand].forEach((expanded) => { if (expanded === path || expanded.startsWith(`${path}.`)) this.expand.delete(expanded); });
  }

  /** Gives the base paths of a matrix's labels. Why: the grid shows the names of the targets and sources. */
  private labelsOf(matrix: any): string[] {
    return (matrix?.labels ?? []).map((label: any) => dot(label.basePath));
  }

  /** Enter sends the typed value, Escape stops the edit. Why: a parameter is set by typing. */
  private keydown(keyEvent: KeyboardEvent): void {
    const input = keyEvent.target as HTMLInputElement;
    if (!input.classList?.contains('em-edit')) return;
    if (keyEvent.key === 'Escape') { this.editing = false; this.key = ''; this.render(); return; }
    if (keyEvent.key !== 'Enter') return;
    this.commit(input.value);
  }

  /** Sends a typed value in the parameter's type (boolean, number, or text). Why: the API sets the parameter. */
  private commit(raw: string): void {
    const element = this.at(this.pick);
    if (!element) return;
    let value: unknown = raw;
    // Text that is not a number goes as it is typed: the Tap refuses it, and the value stays.
    const number = raw.trim() === '' ? NaN : Number(raw);
    if (Number.isFinite(number) && (element.type === 1 || element.type === 2 || element.type === 6)) value = number;
    // The user types the value shown; the parameter takes it times its factor.
    const factor = this.factorOf(element);
    if (factor !== 1 && Number.isFinite(number)) value = element.type === 2 ? number * factor : Math.round(number * factor);
    this.post({ set: { addr: this.address, path: this.pick, value } }).then((reply) => { if (!reply?.error) this.say('sent'); });
    this.editing = false;
  }

  /** Opens the provider `addr` in the viewer (empty: closes it). Why: a click on a provider. */
  private open(address: string): void {
    this.address = address;
    this.expand.clear();
    this.pick = '';
    this.editing = false;
    this.key = '';
    this.poll();
  }

  /** Gives modules of rows, 8 rows in each module (the rack lays them out). Why: the providers list can be long. */
  private rowModules(label: string, rows: string[], empty: string): string {
    const chunks: string[][] = [];
    for (let rowIndex = 0; rowIndex < Math.max(1, rows.length); rowIndex += 8) chunks.push(rows.slice(rowIndex, rowIndex + 8));
    return chunks.map((chunk, chunkIndex) => `<div class="dv-m498">
      <div class="dv-m498-top"><span>WBS</span><i class="dv-screw"></i><span>E9000</span></div><div class="wbs-mod-does">${label}${chunks.length > 1 ? ` ${chunkIndex + 1}` : ''}</div>
      <div class="dv-m498-body">${chunk.length ? chunk.join('') : `<div class="dv-empty">${empty}</div>`}</div>
      <i class="dv-screw dv-screw-bottom"></i>
    </div>`).join('');
  }

  /** Draws the state, the providers, the test and the viewer, only when they changed. Why: a redraw resets the input. */
  private render(): void {
    const mode = this.host.querySelector<HTMLElement>('[data-em-mode]')!;
    if (this.online === false) {
      mode.textContent = 'NO TAP';
      this.host.querySelector<HTMLElement>('[data-em-list]')!.innerHTML = '';
      return;
    }
    const reply = this.reply;
    if (!reply) return;
    // Do not redraw while the user picks or types.
    const focused = document.activeElement;
    if (focused && this.host.contains(focused) && /^(SELECT|INPUT|TEXTAREA)$/.test(focused.tagName)) return;
    const transmit = reply.transmit ?? {}, receive = reply.receive ?? {}, open = receive.open, test = reply.test;
    const key = JSON.stringify([transmit, receive.providers, this.address, [...this.expand], this.pick, this.editing, open?.state, open?.error, open?.elements, open?.results?.length, open?.results?.at(-1)?.t, test]);
    if (key === this.key) return;
    this.key = key;

    this.host.querySelectorAll<HTMLElement>('[data-em]').forEach((button) => {
      const on = !!transmit[button.dataset.em!];
      button.classList.toggle('dv-on', on);
      button.classList.toggle('em-warn', on && button.dataset.em === 'control');
      button.setAttribute('aria-pressed', String(on));
    });
    const consumerCount = transmit.consumers?.length ?? 0;
    mode.textContent = !transmit.port ? 'PORT TAKEN' : `${transmit.local_only ? 'LOCAL' : transmit.announced ? 'ON BONJOUR' : 'SERVED'} · :${transmit.port}${consumerCount ? ` · ${consumerCount} CONSUMER${consumerCount > 1 ? 'S' : ''}` : ''}`;
    mode.title = (transmit.consumers ?? []).map((consumer: any) => `${consumer.peer} · ${consumer.watched} watched`).join('\n');
    const testKey = this.host.querySelector<HTMLElement>('[data-em-act="test"]')!;
    testKey.classList.toggle('dv-on', !!test?.running);
    testKey.setAttribute('aria-pressed', String(!!test?.running));

    const KEY = '<span class="dv-sq" aria-hidden="true"></span>';
    const rows = (receive.providers ?? []).map((provider: any) => {
      const selected = this.address === provider.addr;
      const live = selected && open?.state === 'live';
      const removeButton = provider.manual ? `<button type="button" class="dv-x" data-em-rm="${escapeHtml(provider.addr)}" aria-label="Forget ${escapeHtml(provider.addr)}">×</button>` : '';
      return `<div class="dv-row${selected ? ' dv-open' : ''}${live ? ' dv-live' : ''}" data-em-open="${escapeHtml(provider.addr)}" title="${escapeHtml(provider.addr)}"><span class="dv-strip">
        <span class="dv-name">${escapeHtml(provider.name)}</span>${removeButton}<span class="dv-sub">${escapeHtml(provider.addr)}</span></span>${KEY}</div>`;
    });
    this.host.querySelector('[data-em-list]')!.innerHTML = this.rowModules('EMBER+ PROVIDERS', rows, 'Listening…');

    this.renderTest(test);

    const title = this.host.querySelector<HTMLElement>('[data-em-title]')!;
    const tree = this.host.querySelector<HTMLElement>('[data-em-tree]')!, properties = this.host.querySelector<HTMLElement>('[data-em-props]')!;
    if (!this.address) {
      this.foot(title, 'EMBER+ VIEWER');
      tree.innerHTML = '<div class="em-hint">Click a provider: its tree, live</div>';
      properties.innerHTML = '';
      return;
    }
    const name = (receive.providers ?? []).find((provider: any) => provider.addr === this.address)?.name ?? this.address;
    const state = open?.state ?? 'connecting';
    this.foot(title, state === 'live' ? String(name).split(' · ')[0] : `${name} · ${String(state).toUpperCase()}`);
    if (open?.error) { tree.innerHTML = `<div class="dv-err">${escapeHtml(open.error)}</div>`; properties.innerHTML = ''; return; }
    // The tree in order: each element after its parent.
    const all: any[] = (open?.elements ?? []).slice().sort((first: any, second: any) => {
      for (let index = 0; index < Math.min(first.path.length, second.path.length); index++) if (first.path[index] !== second.path[index]) return first.path[index] - second.path[index];
      return first.path.length - second.path.length;
    });
    const mark: Record<string, string> = { node: '', parameter: '=', matrix: '#', function: 'ƒ', template: 'T' };
    tree.innerHTML = all.map((element) => {
      const path = dot(element.path), isNode = element.kind === 'node';
      const caret = isNode ? (this.expand.has(path) ? '▾' : '▸') : mark[element.kind] ?? '';
      const valueHtml = element.kind === 'parameter' ? `<span class="em-val">${escapeHtml(this.valueText(element))}</span>` : '';
      return `<div class="em-el em-k-${element.kind}${path === this.pick ? ' em-on' : ''}" data-em-path="${path}" style="--em-depth:${element.path.length - 1}" title="${escapeHtml(`${path} · ${element.kind}${element.description ? ` · ${element.description}` : ''}`)}">
        <span class="em-caret">${caret}</span><span class="em-id">${escapeHtml(element.identifier ?? `#${element.path.at(-1)}`)}</span>${valueHtml}</div>`;
    }).join('') || '<div class="em-hint">Walking…</div>';
    properties.innerHTML = this.renderProperties(this.at(this.pick), open);
  }

  /** Gives the factor of a parameter (1 when it has none). Why: an enum, a text and a flag are not scaled. */
  private factorOf(element: any): number {
    return element.factor && !element.enum && (element.type === undefined || element.type === 1 || element.type === 2) ? element.factor : 1;
  }

  /** Gives a number of a parameter as it is shown: divided by the factor. Why: the value, minimum, maximum, step and default are in device units. */
  private scaled(element: any, raw: unknown): unknown {
    const factor = this.factorOf(element);
    return factor !== 1 && typeof raw === 'number' ? Number((raw / factor).toFixed(6)) : raw;
  }

  /** Gives a parameter's value as text: an enum by name, a real with 2 decimals. Why: the tree and the fields show it. */
  private valueText(element: any): string {
    if (element.enum && typeof element.value === 'number') return element.enum.find((entry: any) => entry[1] === element.value)?.[0] ?? String(element.value);
    if (this.factorOf(element) !== 1) return show(this.scaled(element, element.value));
    if (typeof element.value === 'number' && element.type === 2) return String(Math.round(element.value * 100) / 100);
    return show(element.value);
  }

  /** Writes the text at the foot of a module. Why: a title in two halves (foot-title.ts) keeps its whole text in `data-does`. */
  private foot(footElement: HTMLElement, text: string): void {
    if ((footElement.dataset.does ?? footElement.textContent) === text) return;
    footElement.classList.remove('does-split');
    footElement.dataset.does = text;
    footElement.textContent = text;
  }

  /** Draws the TEST module: the verdict and one lamp for each check. Why: the user asked for an Ember+ tester. */
  private renderTest(test: any): void {
    const verdict = this.host.querySelector<HTMLElement>('[data-em-verdict]')!;
    const box = this.host.querySelector<HTMLElement>('[data-em-checks]')!;
    if (!test) { this.foot(verdict, 'EMBER+ TEST'); box.innerHTML = '<div class="em-hint">TEST walks the open provider (or this TAP\'s tree) whole and checks it</div>'; return; }
    this.foot(verdict, test.running ? 'EMBER+ TESTING…' : `EMBER+ TEST · ${String(test.verdict).toUpperCase()}`);
    verdict.title = test.addr;
    box.innerHTML = `<div class="em-head">${escapeHtml(test.addr)}${test.running ? '' : ` · ${test.elements} elements · ${test.took_ms} ms`}</div>` + (test.checks ?? []).map((check: any) =>
      `<div class="em-check em-g-${check.grade}" title="${escapeHtml(check.detail)}"><span class="em-lamp" aria-label="${check.grade}"></span><span class="em-cname">${escapeHtml(check.name)}</span><span class="em-detail">${escapeHtml(check.detail)}</span></div>`).join('');
  }

  /** Gives the fields of the picked element, with the tools to set, invoke or connect it. Why: the viewer's right side. */
  private renderProperties(element: any, open: any): string {
    if (!element) return `<div class="em-hint">${open?.known ?? 0} elements known</div><div class="em-msg" data-em-msg></div>`;
    const rows: [string, string][] = [['path', dot(element.path)], ['kind', element.kind]];
    if (element.description) rows.push(['description', element.description]);
    let tools = '';
    if (element.kind === 'parameter') {
      const writable = element.access === 2 || element.access === 3;
      const valueHtml = this.editing && writable
        ? (element.enum ? `<select class="em-edit" aria-label="${escapeHtml(element.identifier)}">${element.enum.map((entry: any) => `<option value="${entry[1]}"${entry[1] === element.value ? ' selected' : ''}>${escapeHtml(entry[0])}</option>`).join('')}</select>`
          : `<input class="em-edit" value="${escapeHtml(this.scaled(element, element.value) ?? '')}" aria-label="${escapeHtml(element.identifier)}">`)
        : `<span class="em-v">${escapeHtml(this.valueText(element))}</span>`;
      tools = `<div class="em-prop${writable ? ' em-rw' : ''}"${writable ? ' data-em-set' : ''} title="${writable ? 'click to set' : 'read only'}"><span class="em-pname">value</span>${valueHtml}</div>`;
      rows.push(['type', TYPES[element.type] ?? String(element.type ?? '—')], ['access', ACCESS[element.access] ?? '—']);
      const shown = (raw: unknown) => show(this.scaled(element, raw));
      if (element.minimum !== undefined || element.maximum !== undefined) rows.push(['range', `${shown(element.minimum)} … ${shown(element.maximum)}${element.step ? ` · step ${shown(element.step)}` : ''}`]);
      if (element.default !== undefined) rows.push(['default', shown(element.default)]);
      if (element.factor !== undefined) rows.push(['factor', String(element.factor)]);
      if (element.formula) rows.push(['formula', element.formula.split('\n').join(' · ')]);
      if (element.format) rows.push(['format', element.format]);
      const refused = (this.reply?.receive?.open?.results ?? []).filter((result: any) => result.id === null && result.path === dot(element.path)).at(-1);
      if (refused) rows.push(['refused', refused.result.map(show).join(', ')]);
      if (element.streamIdentifier !== undefined) rows.push(['stream', `${element.streamIdentifier}${element.streamDescriptor ? ` · format ${element.streamDescriptor.format} at byte ${element.streamDescriptor.offset}` : ''}`]);
    } else if (element.kind === 'function') {
      const argumentInputs = (element.arguments ?? []).map((argument: any) => `<input data-em-arg placeholder="${escapeHtml(argument.name)} (${TYPES[argument.type] ?? argument.type})" aria-label="${escapeHtml(argument.name)}">`).join('');
      tools = `<div class="dv-add">${argumentInputs}<div class="dv-add-row"><button type="button" class="wbs-key dv-btn" data-em-act="invoke">INVOKE</button></div></div>`;
      const lastResult = (this.reply?.receive?.open?.results ?? []).filter((result: any) => result.path === dot(element.path)).at(-1);
      if (lastResult) rows.push(['result', `${lastResult.success ? 'OK' : 'FAILED'} · ${lastResult.result.map(show).join(', ')}`]);
    } else if (element.kind === 'matrix') {
      rows.push(['type', ['oneToN', 'oneToOne', 'nToN'][element.matrixType] ?? '—'], ['size', `${element.targetCount ?? element.targets?.length ?? '?'} × ${element.sourceCount ?? element.sources?.length ?? '?'}`]);
      tools = this.grid(element);
      if (element.parametersLocation !== undefined) rows.push(['parameters at', Array.isArray(element.parametersLocation) ? dot(element.parametersLocation) : `${dot(element.path)}.${element.parametersLocation}`]);
      if (element.gainParameterNumber !== undefined) rows.push(['gain parameter', String(element.gainParameterNumber)]);
    }
    if (element.schemaIdentifiers) rows.push(['schema', element.schemaIdentifiers.split('\n').join(', ')]);
    if (element.templateReference) rows.push(['template', dot(element.templateReference)]);
    return `${tools}${rows.map(([fieldName, fieldValue]) => `<div class="em-prop"><span class="em-pname">${escapeHtml(fieldName)}</span><span class="em-v">${escapeHtml(fieldValue)}</span></div>`).join('')}<div class="em-msg" data-em-msg></div>`;
  }

  /**
   * Gives a matrix: one lamp for each crosspoint, lit where connected; click to connect or disconnect. A matrix that is
   * too big for that (the router's hundreds of flows) shows each target with its sources (× removes one) and a bar to
   * connect one more. Why: the user changes the router's connections from the viewer.
   */
  private grid(matrix: any): string {
    const targets: number[] = matrix.targets ?? Array.from({ length: matrix.targetCount ?? 0 }, (_, index) => index);
    const sources: number[] = matrix.sources ?? Array.from({ length: matrix.sourceCount ?? 0 }, (_, index) => index);
    if (!targets.length || !sources.length) return '';
    const base = this.labelsOf(matrix)[0];
    const name = (side: 1 | 2, number: number) => (base ? this.at(`${base}.${side}.${number}`)?.value : '') || `${side === 1 ? 'T' : 'S'}${number}`;
    const on = new Set<string>();
    (matrix.connections ?? []).forEach((connection: any) => (connection.sources ?? []).forEach((source: number) => on.add(`${connection.target}:${source}`)));
    if (targets.length * sources.length <= 2500) {
      const head = sources.map((source) => `<th title="${escapeHtml(name(2, source))}"><span>${escapeHtml(name(2, source))}</span></th>`).join('');
      const body = targets.map((target) => `<tr><th title="${escapeHtml(name(1, target))}">${escapeHtml(name(1, target))}</th>${sources.map((source) => {
        const crosspointKey = `${target}:${source}`;
        return `<td class="${on.has(crosspointKey) ? 'em-xp-on' : ''}" data-em-xp="${crosspointKey}" title="${escapeHtml(`${name(1, target)} ← ${name(2, source)}`)}"></td>`;
      }).join('')}</tr>`).join('');
      return `<div class="em-grid"><table><thead><tr><th></th>${head}</tr></thead><tbody>${body}</tbody></table></div>`;
    }
    const options = (side: 1 | 2, list: number[]) => list.map((number) => `<option value="${number}">${escapeHtml(name(side, number))}</option>`).join('');
    const bar = `<div class="em-xbar"><select data-em-xt aria-label="Target">${options(1, targets)}</select><select data-em-xs aria-label="Source">${options(2, sources)}</select>
      <button type="button" class="wbs-key dv-btn" data-em-act="xconnect">CONNECT</button></div>`;
    const rows = targets.map((target) => {
      const got = (matrix.connections ?? []).find((connection: any) => connection.target === target)?.sources ?? [];
      return `<div class="em-xrow${got.length ? ' em-xrow-on' : ''}"><span class="em-xt">${escapeHtml(name(1, target))}</span><span class="em-xs">${got.length
        ? got.map((source: number) => `<span class="em-xchip">${escapeHtml(name(2, source))}<button type="button" class="dv-x" data-em-xp="${target}:${source}" aria-label="Disconnect ${escapeHtml(name(2, source))}">×</button></span>`).join('')
        : '—'}</span></div>`;
    }).join('');
    return `${bar}<div class="em-xlist">${rows}</div>`;
  }

  /** Gives the API of a control, for the card that a resting pointer opens. Why: the API hover shows the call of each key. */
  private apiOf(element: Element): ApiTarget | null {
    if (!this.host.contains(element)) return null;
    const host = element as HTMLElement, data = host.dataset, reply = this.reply ?? {};
    const module = 'EMBER+';
    const does = 'The WBS Ember tree (every module\'s NMOS IS-12 device and the connections), an Ember+ viewer and tester';
    if (data.em) {
      const on = !!reply.transmit?.[data.em];
      return { module, does, control: data.em.toUpperCase(), value: on ? 'on' : 'off', range: 'true | false', method: 'POST', path: '/api/ember', body: { [data.em]: !on }, read: `/api/ember → transmit.${data.em}` };
    }
    if (data.emOpen !== undefined) {
      return { module, does, control: host.querySelector('.dv-name')?.textContent ?? '', value: data.emOpen, method: 'GET', path: `/api/ember?open=${data.emOpen}`, read: '/api/ember → receive.open' };
    }
    if (data.emAct === 'test') {
      return { module, does, control: 'TEST', value: reply.test?.verdict ?? '—', method: 'POST', path: '/api/ember', body: { test: this.address || '127.0.0.1:9000' }, read: '/api/ember → test' };
    }
    if (data.emXp) {
      const [target, source] = data.emXp.split(':').map(Number);
      return { module, does, control: `crosspoint ${data.emXp}`, value: host.classList.contains('em-xp-on') ? 'connected' : 'open', method: 'POST', path: '/api/ember',
        body: { connect: { addr: this.address, path: this.pick, target, sources: [source], operation: 'connect' } }, read: '/api/ember → receive.open.elements[].connections' };
    }
    return null;
  }
}
