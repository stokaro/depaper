/** Saves the entries of an open document, also of one that is not on the screen. */

import { beginSave, endSave } from './updates.ts';

type Saver = (id: number) => Promise<boolean>;

let saver: Saver | undefined;

/** The way to the server needs the rights and the preferences of the user, so a component brings it. */
export const setSaver = (next: Saver | undefined): void => {
  saver = next;
};

/** Tells whether the server has everything. If not, the user has read why. */
export async function saveKept(id: number): Promise<boolean> {
  beginSave(id);
  try {
    return (await saver?.(id)) ?? false;
  } finally {
    endSave(id);
  }
}
