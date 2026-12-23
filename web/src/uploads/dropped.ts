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

async function filesOf(entry: FileSystemEntry): Promise<File[]> {
  if (entry.isDirectory) {
    const entries = await readAll((entry as FileSystemDirectoryEntry).createReader());
    entries.sort((one, other) => one.name.localeCompare(other.name, undefined, { numeric: true }));
    const files: File[] = [];
    for (const inner of entries) files.push(...(await filesOf(inner)));
    return files;
  }
  if (ofTheSystem.includes(entry.name)) return [];
  return [await new Promise<File>((resolve, reject) => (entry as FileSystemFileEntry).file(resolve, reject))];
}

/**
 * All dropped files, also the ones inside of folders. The browser forgets the
 * dropped things after the event, so the first part must not wait.
 */
export function droppedFiles(data: DataTransfer): Promise<File[]> {
  const items = [...data.items].filter(({ kind }) => kind === 'file');
  const reading = items.map((item) => {
    const entry = item.webkitGetAsEntry?.();
    const file = item.getAsFile();
    return entry?.isDirectory ? filesOf(entry) : Promise.resolve(file ? [file] : []);
  });
  return Promise.all(reading).then((files) => files.flat());
}
