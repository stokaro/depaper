/** The log files of the synthetic server. */

const time = (seconds: number) => {
  const minutes = String(Math.floor(seconds / 60) % 60).padStart(2, '0');
  return `[2026-12-27 10:${minutes}:${String(seconds % 60).padStart(2, '0')},000]`;
};

const importOf = (number: number): string[] => {
  const id = `[${(0x1f0c2d3e + number).toString(16)}]`;
  const at = time(number * 5);
  return [
    `${at} [INFO] [paperless.consumer] ${id} importing a file file="Letter ${number}.pdf"`,
    `${at} [DEBUG] [paperless.matching] ${id} the tag "Garden" fits: the text has "roses"`,
    `${at} [INFO] [paperless.tasks] ${id} a task succeeded seconds=1.2`,
  ];
};

const long = `/consume/${'a folder with a long name/'.repeat(12)}scan.pdf`;
const files: Record<string, string[]> = {
  paperless: [
    '    the end of a message that began in the older file',
    ...Array.from({ length: 200 }, (_, number) => importOf(number)).flat(),
    `${time(1001)} [WARNING] [paperless.auth] Login failed for user \`bert\` from IP \`203.0.113.7\`.`,
    `${time(1002)} [ERROR] [paperless.consumer] [2a3b4c5d] cannot read the file "${long}"`,
    '    the header of the PDF file is missing',
    '    the file has 0 bytes',
    // Only an installation that comes from paperless-ngx has this level.
    `${time(1003)} [CRITICAL] [paperless.db] the disk is full`,
    `${time(1004)} [INFO] [paperless.tasks] waiting for work`,
  ],
  mail: [`${time(300)} [INFO] [paperless.mail] 3 mails wait for their import`],
};

export const logNames = (): string[] => Object.keys(files);

/** Nothing for a log without a file. */
export const linesOf = (name: string, limit: string | null): string[] | undefined =>
  Object.hasOwn(files, name) ? files[name]?.slice(-Number(limit ?? Number.MAX_SAFE_INTEGER)) : undefined;
