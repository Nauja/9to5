import type { ProgramRecord } from './programs';

const DB_NAME = 'ninetofive';
const STORE = 'programs';

let connection: Promise<IDBDatabase> | null = null;

function open(): Promise<IDBDatabase> {
  connection ??= new Promise((resolve, reject) => {
    const req = indexedDB.open(DB_NAME, 1);
    req.onupgradeneeded = () => {
      req.result.createObjectStore(STORE, { keyPath: 'id' });
    };
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  return connection;
}

function request<T>(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<T>): Promise<T> {
  return open().then(
    (db) =>
      new Promise((resolve, reject) => {
        const req = run(db.transaction(STORE, mode).objectStore(STORE));
        req.onsuccess = () => resolve(req.result);
        req.onerror = () => reject(req.error);
      }),
  );
}

export function listPrograms(): Promise<ProgramRecord[]> {
  return request('readonly', (store) => store.getAll() as IDBRequest<ProgramRecord[]>);
}

export function getProgram(id: string): Promise<ProgramRecord | undefined> {
  return request('readonly', (store) => store.get(id) as IDBRequest<ProgramRecord | undefined>);
}

export function putProgram(record: ProgramRecord): Promise<unknown> {
  return request('readwrite', (store) => store.put(record));
}

export function deleteProgram(id: string): Promise<unknown> {
  return request('readwrite', (store) => store.delete(id));
}
