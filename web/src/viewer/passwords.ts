import { useEffect } from 'react';

/**
 * The passwords of protected files that the user has typed. They stay in the memory of this page, only as long
 * as a part of it belongs to the document. Nothing sends or stores them.
 */
const kept = new Map<number, { users: number; password?: string }>();

export const passwordOf = (id: number): string | undefined => kept.get(id)?.password;

/** Without a password, it forgets the old one. */
export function keepPassword(id: number, password?: string): void {
  const entry = kept.get(id);
  if (!entry) return;
  if (password === undefined) delete entry.password;
  else entry.password = password;
}

/** Keeps the password of the document until the last component that calls this is gone. */
export function usePasswordMemory(id: number): void {
  useEffect(() => {
    const entry = kept.get(id) ?? { users: 0 };
    entry.users += 1;
    kept.set(id, entry);
    return () => {
      entry.users -= 1;
      if (!entry.users) kept.delete(id);
    };
  }, [id]);
}
