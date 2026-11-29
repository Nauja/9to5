import { describe, expect, it } from 'vitest';
import {
  dedupeName,
  fromEntries,
  labelsFromEntries,
  labelsToEntries,
  labelTable,
  metaOf,
  sortByUpdated,
  toEntries,
} from './programs';

describe('dedupeName', () => {
  it('keeps the name when free', () => {
    expect(dedupeName('Payroll', [])).toBe('Payroll');
    expect(dedupeName('Payroll', ['Team Building'])).toBe('Payroll');
  });

  it('suffixes on collision, case-insensitively', () => {
    expect(dedupeName('Payroll', ['payroll'])).toBe('Payroll (2)');
    expect(dedupeName('Payroll', ['Payroll', 'Payroll (2)'])).toBe('Payroll (3)');
  });

  it('skips over occupied suffixes', () => {
    expect(dedupeName('Memo', ['Memo', 'Memo (3)'])).toBe('Memo (2)');
    expect(dedupeName('Memo (2)', ['Memo (2)'])).toBe('Memo (2) (2)');
  });
});

describe('entries conversion', () => {
  it('round-trips a calendar', () => {
    const program = new Map([
      [1000, 'busy'],
      [1001, 'halt'],
    ]);
    expect(fromEntries(toEntries(program))).toEqual(program);
  });

  it('drops malformed entries', () => {
    expect(fromEntries([[1000, 'busy'], ['x', 'bad'], [1001], null, 7])).toEqual(
      new Map([[1000, 'busy']]),
    );
    expect(fromEntries('garbage')).toEqual(new Map());
  });
});

describe('label helpers', () => {
  it('round-trips labels and drops malformed entries', () => {
    const labels = new Map([
      [100, 'Mother\'s Day'],
      [101, 'Sprint Demo'],
    ]);
    expect(labelsFromEntries(labelsToEntries(labels))).toEqual(labels);
    expect(labelsFromEntries([[100, 'ok'], ['x', 'bad'], [101], null])).toEqual(
      new Map([[100, 'ok']]),
    );
    expect(labelsFromEntries('garbage')).toEqual(new Map());
  });

  it('builds a lower-cased name -> day table from the given labels', () => {
    const table = labelTable(new Map([[100, "Mother's Day"]]));
    expect(table.get("mother's day")).toBe(100);
  });

  it('lets a later entry win a name collision', () => {
    const table = labelTable(new Map([[7, 'Sprint Demo'], [-30001, 'Sprint Demo']]));
    expect(table.get('sprint demo')).toBe(-30001);
  });
});

describe('meta helpers', () => {
  it('strips entries and sorts by recency', () => {
    const a = { id: 'a', name: 'A', createdAt: 1, updatedAt: 5, entries: [], labels: [] };
    const b = { id: 'b', name: 'B', createdAt: 2, updatedAt: 9, entries: [], labels: [] };
    expect(metaOf(a)).toEqual({ id: 'a', name: 'A', createdAt: 1, updatedAt: 5 });
    expect(sortByUpdated([metaOf(a), metaOf(b)]).map((m) => m.id)).toEqual(['b', 'a']);
  });

  it('carries author and description', () => {
    const r = {
      id: 'a',
      name: 'A',
      author: 'Jeremy',
      description: 'computes pay',
      createdAt: 1,
      updatedAt: 5,
      entries: [],
      labels: [],
    };
    expect(metaOf(r)).toEqual({
      id: 'a',
      name: 'A',
      author: 'Jeremy',
      description: 'computes pay',
      createdAt: 1,
      updatedAt: 5,
    });
  });
});
