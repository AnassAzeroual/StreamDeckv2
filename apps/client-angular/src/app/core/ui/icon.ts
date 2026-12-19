// Static SVG icon renderer. Uses the generated Lucide icon-node registry; no
// React or icon runtime dependency. Static data is trusted and bypassed through
// DomSanitizer because Angular's HTML sanitizer strips SVG children.

import {
  ChangeDetectionStrategy,
  Component,
  computed,
  inject,
  input,
} from '@angular/core';
import { DomSanitizer, type SafeHtml } from '@angular/platform-browser';
import {
  ICON_NODES,
  PROTOCOL_ICON_MAP,
  type SvgNode,
} from './icon-nodes.generated';

const FALLBACK_ICON = 'command';

function escapeAttr(value: string | number): string {
  return String(value)
    .replaceAll('&', '&amp;')
    .replaceAll('"', '&quot;')
    .replaceAll('<', '&lt;')
    .replaceAll('>', '&gt;');
}

function svgNode(node: SvgNode): string {
  const [tag, attrs, children] = node;
  const attributes = Object.entries(attrs)
    .filter(([key]) => key !== 'key')
    .map(([key, value]) => `${key}="${escapeAttr(value)}"`)
    .join(' ');
  const body = children?.map(svgNode).join('') ?? '';
  return `<${tag}${attributes ? ` ${attributes}` : ''}>${body}</${tag}>`;
}

/** Map a protocol icon name (e.g. `alert-triangle`) or a Lucide key to node data. */
function resolveIconKey(name: string): string {
  return PROTOCOL_ICON_MAP[name] ?? name;
}

@Component({
  selector: 'app-icon',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `<span class="icon" [innerHTML]="html()"></span>`,
  styles: `
    :host {
      display: inline-flex;
      align-items: center;
      justify-content: center;
      line-height: 0;
      flex: 0 0 auto;
      vertical-align: middle;
    }

    .icon {
      display: inline-flex;
      line-height: 0;
    }
  `,
})
export class Icon {
  readonly name = input.required<string>();
  readonly size = input(22);
  readonly strokeWidth = input(2);

  private readonly sanitizer = inject(DomSanitizer);

  protected readonly html = computed<SafeHtml>(() => {
    const key = resolveIconKey(this.name());
    const nodes =
      ICON_NODES[key] ?? ICON_NODES[FALLBACK_ICON] ?? [];
    const body = nodes.map(svgNode).join('');
    const svg =
      `<svg xmlns="http://www.w3.org/2000/svg" width="${this.size()}" height="${this.size()}" ` +
      `viewBox="0 0 24 24" fill="none" stroke="currentColor" ` +
      `stroke-width="${this.strokeWidth()}" stroke-linecap="round" stroke-linejoin="round" ` +
      `aria-hidden="true" focusable="false">${body}</svg>`;
    return this.sanitizer.bypassSecurityTrustHtml(svg);
  });
}
