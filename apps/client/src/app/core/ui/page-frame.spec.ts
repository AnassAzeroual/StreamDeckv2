import { Component } from '@angular/core';
import { ComponentFixture, TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';
import { PageFrame } from './page-frame';

@Component({
  imports: [PageFrame],
  template: `
    <app-page-frame title="Settings" subtitle="Appearance and connection" (close)="closed = true">
      <p data-testid="page-body">Settings content</p>
    </app-page-frame>
  `,
})
class SettingsHost {
  closed = false;
}

@Component({
  imports: [PageFrame],
  template: `
    <app-page-frame
      title="New key"
      subtitle="Pick an action"
      [headerInline]="true"
      [headerSearch]="true"
    >
      <input pageHeaderSearch data-testid="header-search" placeholder="Search" />
      <p data-testid="page-body">Chooser content</p>
    </app-page-frame>
  `,
})
class SearchHost {}

@Component({
  imports: [PageFrame],
  template: `
    <app-page-frame title="Settings" [headerCollapsible]="false">
      <p data-testid="page-body">Settings content</p>
    </app-page-frame>
  `,
})
class FixedHeaderHost {}

describe('PageFrame', () => {
  let fixture: ComponentFixture<SettingsHost>;

  beforeEach(async () => {
    await TestBed.configureTestingModule({
      imports: [SettingsHost, SearchHost, FixedHeaderHost],
    }).compileComponents();
    fixture = TestBed.createComponent(SettingsHost);
    fixture.detectChanges();
  });

  afterEach(() => {
    TestBed.resetTestingModule();
  });

  it('collapses and reopens the mobile header while keeping page content', () => {
    const root = fixture.nativeElement as HTMLElement;
    const header = root.querySelector<HTMLElement>('.page-header')!;
    const toggle = root.querySelector<HTMLButtonElement>('[data-testid="page-header-toggle"]')!;

    expect(header.classList.contains('header-collapsed')).toBe(false);
    expect(root.querySelector('main.page-body')).not.toBeNull();
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
    expect(toggle.getAttribute('aria-label')).toBe('Collapse page header');
    expect(root.querySelector('h1')?.textContent).toContain('Settings');
    expect(root.querySelector('.page-subtitle')?.textContent).toContain(
      'Appearance and connection',
    );

    toggle.click();
    fixture.detectChanges();
    expect(header.classList.contains('header-collapsed')).toBe(true);
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(toggle.getAttribute('aria-label')).toBe('Expand page header');
    expect(root.querySelector('h1')?.textContent).toContain('Settings');
    expect(root.querySelector('[data-testid="page-body"]')?.textContent).toContain(
      'Settings content',
    );

    toggle.click();
    fixture.detectChanges();
    expect(header.classList.contains('header-collapsed')).toBe(false);
    expect(toggle.getAttribute('aria-expanded')).toBe('true');
  });

  it('keeps the close action working and supports inline headers with search', async () => {
    const root = fixture.nativeElement as HTMLElement;
    root.querySelector<HTMLButtonElement>('.page-close')!.click();
    fixture.detectChanges();
    expect(fixture.componentInstance.closed).toBe(true);

    const searchFixture = TestBed.createComponent(SearchHost);
    searchFixture.detectChanges();
    const searchRoot = searchFixture.nativeElement as HTMLElement;
    const header = searchRoot.querySelector<HTMLElement>('.page-header')!;
    const toggle = searchRoot.querySelector<HTMLButtonElement>(
      '[data-testid="page-header-toggle"]',
    )!;

    expect(header.classList.contains('has-header-search')).toBe(true);
    expect(searchRoot.querySelector('[data-testid="header-search"]')).not.toBeNull();
    expect(toggle.getAttribute('aria-controls')).toBe('page-header-content');

    toggle.click();
    searchFixture.detectChanges();
    expect(header.classList.contains('header-collapsed')).toBe(true);
    expect(searchRoot.querySelector('[data-testid="page-body"]')?.textContent).toContain(
      'Chooser content',
    );
  });

  it('renders only the title and close button when the header is not collapsible', () => {
    const fixedFixture = TestBed.createComponent(FixedHeaderHost);
    fixedFixture.detectChanges();
    const fixedRoot = fixedFixture.nativeElement as HTMLElement;
    const header = fixedRoot.querySelector<HTMLElement>('.page-header')!;

    expect(header.querySelector('h1')?.textContent).toContain('Settings');
    expect(header.querySelector('.page-subtitle')).toBeNull();
    expect(header.querySelector('[data-testid="page-header-toggle"]')).toBeNull();
    expect(header.querySelector('.page-close')).not.toBeNull();
  });
});
