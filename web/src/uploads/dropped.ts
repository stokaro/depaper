/** Files that the system of the user puts into folders by itself. Nobody wants them in an archive. */
const ofTheSystem = ['.DS_Store', 'Thumbs.db', 'desktop.ini'];

function readAll(folder: FileSystemDirectoryReader): Promise<FileSystemEntry[]> {
  return new Promise((resolve, reject) => {
    const found: FileSystemEntry[] = [];
    // Each call returns only a part of the folder. An empty part is the end.
    const next = () =>
      folder.readEntries((part) => {
        if (part.length === 0) return resolve(found);
        found.push(...part);
        next();
      }, reject);
    next();
  });
}

export interface Dropped {
  files: File[];
  /** The names of files and folders that the browser could not read. */
  unreadable: string[];
}

async function collect(entry: FileSystemEntry, found: Dropped): Promise<void> {
  try {
    if (entry.isDirectory) {
      const entries = await readAll((entry as FileSystemDirectoryEntry).createReader());
      entries.sort((one, other) => one.name.localeCompare(other.name, undefined, { numeric: true }));
      for (const inner of entries) await collect(inner, found);
    } else if (!ofTheSystem.includes(entry.name)) {
      const read = (entry as FileSystemFileEntry).file.bind(entry);
      found.files.push(await new Promise<File>(read));
    }
  } catch {
    // One of them must not stop the others.
    found.unreadable.push(entry.name);
  }
}

/**
 * All dropped files, also the ones inside of folders. The browser forgets the
 * dropped things after the event, so the first part must not wait.
 */
export async function droppedFiles(data: DataTransfer): Promise<Dropped> {
  const items = [...data.items].filter(({ kind }) => kind === 'file');
  const dropped = items.map((item) => ({ entry: item.webkitGetAsEntry?.(), file: item.getAsFile() }));
  const found: Dropped = { files: [], unreadable: [] };
  for (const { entry, file } of dropped) {
    if (entry?.isDirectory) await collect(entry, found);
    else if (file) found.files.push(file);
  }
  return found;
}
